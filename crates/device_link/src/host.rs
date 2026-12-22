// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The host's session: the listener, the codes, the one guest, and the thread
//! that keeps the session's limits.
//!
//! [`HostSession::open`] binds a listener on each address the policy gives (at most
//! [`MAX_ADDRESSES`], the likeliest first), or on those of the addresses the caller
//! allows that are this computer's ([`HostConfig::allowed`], in the caller's order),
//! all on one port the system picks, and
//! starts the session's thread. That thread takes connections and answers each on an
//! attempt thread of its own, up to [`MAX_ATTEMPTS_AT_ONCE`] side by side: a device
//! that connects and stalls holds one attempt, for [`HANDSHAKE_LIMIT`](crate::HANDSHAKE_LIMIT) at most, and
//! the real guest gets in beside it. An attempt that fails counts once the other
//! device has sent a whole first frame or held the connection past that limit; the
//! [`MAX_FAILED_ATTEMPTS`]th ends the session, and so does the
//! [`MAX_CONNECTIONS`]th connection of any kind.
//!
//! The session's own limits are looked at every [`POLL`], whatever its attempts or
//! its exchange are doing, and each one, once reached, stops them all:
//!
//! - listening, no guest in: [`HostConfig::listen_for`] from the opening;
//! - a guest in, its writer deciding whether it goes on with this host:
//!   [`HostConfig::guest_confirm_limit`] from the handshake's end;
//! - a guest that said yes, not yet answered: [`HostConfig::confirm_limit`] from
//!   its yes;
//! - once the writer said yes: [`HostConfig::review_limit`] from the yes, for the
//!   exchange and the review of a merge.
//!
//! Every listener is dropped as soon as one guest is in: a connection that comes
//! after finds nothing listening. The guest speaks first: its writer's answer about
//! this host ([`Message::Answer`]), read on a thread of its own and taken only with
//! this session's handshake hash, so an answer of another session, replayed or out
//! of its place, counts for nothing. A no, a guest gone, an answer that is not one,
//! or no answer within its limit ends the session; nothing was sent either way. Only
//! after a yes is the guest offered to the caller ([`HostSession::wait_for_peer`]).
//! The guest is then held until the caller takes it,
//! naming it by its key ([`HostSession::take_confirmed`]): that is the writer's yes,
//! and nothing is sent to the guest before it. A session is used for one exchange;
//! once it ends its thread and its attempts have returned, no socket of it is
//! open, and its codes are wiped.

use crate::address::AddressPolicy;
use crate::channel::{Channel, PeerIdentity};
use crate::clock::Clock;
use crate::code::{Psk, Secret, TypedCode};
use crate::handshake::{self, Failed, HostSide};
use crate::message::{Decision, Message};
use crate::payload::{MAX_ADDRESSES, Payload};
use crate::qr::QrMatrix;
use crate::state::DeviceKeys;
use crate::wire::{Conn, POLL};
use crate::{
    CONFIRM_LIMIT, GUEST_CONFIRM_LIMIT, LISTEN_FOR, LinkError, MAX_ATTEMPTS_AT_ONCE,
    MAX_CONNECTIONS, MAX_FAILED_ATTEMPTS, REVIEW_LIMIT,
};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// How many times a port is drawn when another program takes it on one of the
/// addresses meanwhile.
const BIND_TRIES: usize = 8;

/// The name of a session's thread.
pub const SESSION_THREAD: &str = "skrib-link-host";

/// The name of an attempt's thread.
pub const ATTEMPT_THREAD: &str = "skrib-link-try";

/// The name of the thread that reads the guest's answer (at most 15 bytes, as
/// Linux keeps a thread's name).
pub const ANSWER_THREAD: &str = "skrib-link-ans";

/// What a session is opened with.
pub struct HostConfig {
    /// What this computer is called on the other device (cleaned with
    /// [`crate::clean_label`]).
    pub label: String,
    pub keys: DeviceKeys,
    pub policy: AddressPolicy,
    pub clock: Arc<dyn Clock>,
    /// How long it listens with no guest in; [`LISTEN_FOR`] in the program.
    pub listen_for: Duration,
    /// How long a guest that is in waits for the writer's yes; [`CONFIRM_LIMIT`].
    pub confirm_limit: Duration,
    /// How long the guest's writer is given to say whether it goes on with this
    /// host, from the handshake's end; [`GUEST_CONFIRM_LIMIT`].
    pub guest_confirm_limit: Duration,
    /// How long the session lives after the yes; [`REVIEW_LIMIT`].
    pub review_limit: Duration,
    /// The addresses the caller allows it to listen on
    /// ([`crate::address::parse_allowed`]); `None` for the program's own choice
    /// ([`AddressPolicy::listen_addresses`]). When given, only those of them that
    /// are addresses of this computer are listened on and named in the code, in
    /// their order ([`AddressPolicy::allowed_listen_addresses`]).
    pub allowed: Option<Vec<IpAddr>>,
    /// For tests: addresses written first in the QR code, where this session does not
    /// listen (a device pretending to be the host stands there).
    #[cfg(any(test, feature = "test-support"))]
    pub advertise_first: Vec<IpAddr>,
    /// For tests: the version of the exchange this host speaks, to stand for a
    /// build of another version.
    #[cfg(any(test, feature = "test-support"))]
    pub version: u8,
}

impl HostConfig {
    /// The program's limits, under `policy`, on `clock`.
    pub fn new(
        label: &str,
        keys: DeviceKeys,
        policy: AddressPolicy,
        clock: Arc<dyn Clock>,
    ) -> Self {
        HostConfig {
            label: crate::clean_label(label),
            keys,
            policy,
            clock,
            listen_for: LISTEN_FOR,
            confirm_limit: CONFIRM_LIMIT,
            guest_confirm_limit: GUEST_CONFIRM_LIMIT,
            review_limit: REVIEW_LIMIT,
            allowed: None,
            #[cfg(any(test, feature = "test-support"))]
            advertise_first: Vec::new(),
            #[cfg(any(test, feature = "test-support"))]
            version: handshake::VERSION,
        }
    }
}

/// Where a session stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostStage {
    /// Listening; no guest in yet.
    Listening,
    /// A guest is in, and its writer decides whether it goes on with this host.
    PeerDeciding,
    /// A guest is in, said yes, and waits for the writer's answer.
    PeerArrived,
    /// The caller holds the guest's channel: an exchange is under way.
    InUse,
    /// The exchange waits for the writer's decision on a merge; the guest waits for
    /// the reply.
    Parked,
    Ended(EndReason),
}

/// Why a session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    /// [`HostSession::close`].
    Closed,
    /// No guest came while it listened.
    Expired,
    /// [`MAX_FAILED_ATTEMPTS`] attempts failed.
    TooManyAttempts,
    /// [`MAX_CONNECTIONS`] connections came.
    TooManyConnections,
    /// A guest came, and the writer did not answer in time.
    Unanswered,
    /// The guest's writer said no: it does not go on with this host.
    PeerDeclined,
    /// The guest's writer did not answer within [`HostConfig::guest_confirm_limit`].
    PeerUnanswered,
    /// The guest went away before its writer answered.
    PeerLeft,
    /// The guest's first message was not its answer for this session: another
    /// message, an answer that does not read, or one bound to another handshake.
    PeerAnsweredWrong,
    /// Its exchange is over ([`HostSession::finish`]).
    Finished,
    /// The exchange, or the review, went past its limit.
    TimeLimit,
}

enum State {
    Listening,
    /// The guest's channel is with the thread that reads its answer.
    Deciding,
    /// The guest said yes: who it is. Its channel is with the thread that keeps it
    /// alive ([`Shared::keep`]) until the caller takes it.
    Arrived(PeerIdentity),
    InUse,
    Parked(Box<Channel>),
    Ended(EndReason),
}

impl State {
    fn stage(&self) -> HostStage {
        match self {
            State::Listening => HostStage::Listening,
            State::Deciding => HostStage::PeerDeciding,
            State::Arrived(_) => HostStage::PeerArrived,
            State::InUse => HostStage::InUse,
            State::Parked(_) => HostStage::Parked,
            State::Ended(r) => HostStage::Ended(*r),
        }
    }
}

/// The codes as they are shown, kept until the session ends.
struct Codes {
    payload: Zeroizing<String>,
    typed: Zeroizing<String>,
}

struct Shared {
    state: Mutex<State>,
    /// The listeners, while the session listens. Held here, not by the session's
    /// thread alone, so that an attempt that ends the session drops them before its
    /// refusal leaves.
    listeners: Mutex<Vec<TcpListener>>,
    changed: Condvar,
    /// Set as the session ends, for whatever reason: every connection of it, and
    /// its threads, stop at their next look.
    closed: Arc<AtomicBool>,
    /// Set as listening ends (a guest in, or the session's end): the attempts still
    /// under way stop at their next look.
    attempts_over: Arc<AtomicBool>,
    listening: AtomicBool,
    failures: AtomicU32,
    connections: AtomicU32,
    /// How many times the session's thread has looked at its limits and its
    /// listeners: what a test waits on to know it has looked since a change.
    looks: std::sync::atomic::AtomicU64,
    /// Attempts started whose end the session's thread has not yet taken.
    attempts_open: std::sync::atomic::AtomicUsize,
    clock: Arc<dyn Clock>,
    /// When the guest's handshake ended: the time its writer has to answer runs
    /// from here.
    deciding_since: Mutex<Option<Instant>>,
    /// When the guest said yes: the time this side's writer has to answer runs
    /// from here.
    arrived_at: Mutex<Option<Instant>>,
    confirmed_at: Mutex<Option<Instant>>,
    codes: Mutex<Option<Codes>>,
    /// A device of another version of the exchange tried to join, and no wait for
    /// a guest has said so yet.
    other_version: AtomicBool,
    /// The guest's channel while it waits for this side's writer: the thread that
    /// read its answer keeps it alive there ([`Channel::keep_alive`]) until
    /// [`HostSession::take_confirmed`] or the session's end takes it.
    keep: Mutex<Option<Channel>>,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        held(&self.state)
    }

    fn stop_listening(&self) {
        held(&self.listeners).clear();
        self.listening.store(false, Ordering::Relaxed);
        self.attempts_over.store(true, Ordering::Relaxed);
    }

    /// Count a refused attempt; at the last one, end the session, its listeners
    /// dropped, before the caller sends the refusal. `true` when it was the last.
    fn count_refusal(&self) -> bool {
        // Once a guest is in (or the session is over), a refusal of an attempt that
        // was still under way counts for nothing: it cannot end the session of a
        // guest that proved the code.
        //
        // The look, the count and the end are one step under the state lock: the
        // session's thread, which takes a guest in under that lock, cannot do so
        // between the look and the end.
        let state = self.lock();
        if !matches!(*state, State::Listening) {
            return false;
        }
        #[cfg(test)]
        before_count();
        let failures = self.failures.fetch_add(1, Ordering::Relaxed) + 1;
        if failures < MAX_FAILED_ATTEMPTS {
            return false;
        }
        // It was listening: it holds no channel.
        if let Some(held_channel) = self.end_from(state, EndReason::TooManyAttempts) {
            held_channel.end();
        }
        true
    }

    /// End the session for `reason` unless it has ended. Whatever channel the state
    /// holds is handed back, to be ended outside the lock, with whether its guest
    /// still waits for the writer's answer. The codes are wiped.
    fn end(&self, reason: EndReason) -> Option<Held> {
        self.end_from(self.lock(), reason)
    }

    /// [`Shared::end`], from a state the caller already holds locked: what it saw
    /// there and the end are one step.
    fn end_from(&self, mut state: MutexGuard<'_, State>, reason: EndReason) -> Option<Held> {
        let mut held_channel = match std::mem::replace(&mut *state, State::Ended(reason)) {
            State::Parked(channel) => Some(Held {
                channel: *channel,
                unanswered: false,
            }),
            State::Ended(was) => {
                *state = State::Ended(was);
                None
            }
            State::Listening | State::Deciding | State::Arrived(_) | State::InUse => None,
        };
        self.closed.store(true, Ordering::Relaxed);
        self.stop_listening();
        drop(state);
        // A guest that said yes, kept alive meanwhile, waits for this side's writer:
        // it is told no. The keeping thread lets go of it within a poll of the
        // closed flag.
        if let Some(channel) = held(&self.keep).take() {
            held_channel = Some(Held {
                channel,
                unanswered: true,
            });
        }
        *held(&self.codes) = None;
        self.changed.notify_all();
        held_channel
    }
}

/// For tests: what runs inside [`Shared::count_refusal`] between its look at the
/// state and its count. It must not look at the session's state itself (the count
/// holds it locked).
#[cfg(test)]
pub(crate) static BEFORE_COUNT: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

#[cfg(test)]
fn before_count() {
    if let Some(hook) = held(&BEFORE_COUNT).as_ref() {
        hook();
    }
}

/// A channel the state held when the session ended.
struct Held {
    channel: Channel,
    /// Its guest waits for the writer's answer: it is told no.
    unanswered: bool,
}

impl Held {
    fn end(mut self) {
        self.channel.detach();
        if self.unanswered {
            let never = AtomicBool::new(false);
            if let Err(e) = self
                .channel
                .send(&Message::Decision(Decision::Decline), &never)
            {
                eprintln!("skrib: telling a guest no: {e}");
            }
        }
        self.channel.finish();
    }
}

/// The host's side of one session.
pub struct HostSession {
    shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<()>>>,
    addresses: Vec<IpAddr>,
    port: u16,
    label: String,
    qr: QrMatrix,
    /// For tests: where an attempt's end is handed to the session's thread.
    #[cfg(test)]
    results_to: Sender<Result<Channel, Failed>>,
}

impl std::fmt::Debug for HostSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostSession")
            .field("addresses", &self.addresses)
            .field("port", &self.port)
            .field("stage", &self.stage())
            .finish_non_exhaustive()
    }
}

impl HostSession {
    /// Listen, and start the session's thread (see the module note).
    pub fn open(config: HostConfig) -> Result<Self, LinkError> {
        let candidates = match &config.allowed {
            Some(allowed) => config.policy.allowed_listen_addresses(allowed)?,
            None => config.policy.listen_addresses()?,
        };
        // The first MAX_ADDRESSES that bind are kept and the rest not tried: an
        // address that cannot be bound does not keep a later one out.
        let (listeners, addresses, port) = match (bind_first(&candidates), &config.allowed) {
            (Ok(bound), _) => bound,
            // Not one of the addresses the caller named could be bound.
            (Err(e), Some(_)) => {
                return Err(LinkError::NoAllowedAddress { why: e.to_string() });
            }
            (Err(e), None) => return Err(e),
        };
        let secret = Secret::generate()?;
        let typed = TypedCode::generate()?;
        #[cfg(any(test, feature = "test-support"))]
        let addresses = {
            let mut all = config.advertise_first.clone();
            all.extend(addresses);
            all
        };
        let described = Payload::new(addresses.clone(), port, secret.clone(), &config.label)?;
        let label = described.label.clone();
        let payload = described.to_text();
        let qr = QrMatrix::of(&payload)?;
        let secrets = Arc::new(HostSecrets {
            qr_psk: secret.key(),
            typed_psk: typed.key()?,
            qr_binding: described.binding().to_vec(),
            port,
            label: label.clone(),
            keys: config.keys,
            #[cfg(any(test, feature = "test-support"))]
            version: config.version,
            #[cfg(not(any(test, feature = "test-support")))]
            version: handshake::VERSION,
        });

        let shared = Arc::new(Shared {
            state: Mutex::new(State::Listening),
            listeners: Mutex::new(listeners),
            changed: Condvar::new(),
            closed: Arc::new(AtomicBool::new(false)),
            attempts_over: Arc::new(AtomicBool::new(false)),
            listening: AtomicBool::new(true),
            failures: AtomicU32::new(0),
            connections: AtomicU32::new(0),
            looks: std::sync::atomic::AtomicU64::new(0),
            attempts_open: std::sync::atomic::AtomicUsize::new(0),
            clock: config.clock.clone(),
            deciding_since: Mutex::new(None),
            arrived_at: Mutex::new(None),
            confirmed_at: Mutex::new(None),
            codes: Mutex::new(Some(Codes {
                payload,
                typed: typed.shown(),
            })),
            other_version: AtomicBool::new(false),
            keep: Mutex::new(None),
        });
        let (results_to, results) = channel();
        #[cfg(test)]
        let late_results_to = results_to.clone();
        let (answers_to, answers) = channel();
        let worker = Worker {
            shared: shared.clone(),
            secrets,
            listen_until: config.clock.now() + config.listen_for,
            confirm_limit: config.confirm_limit,
            guest_confirm_limit: config.guest_confirm_limit,
            review_limit: config.review_limit,
            attempts: Vec::new(),
            results_to,
            results,
            answer: None,
            answers_to,
            answers,
        };
        let thread = std::thread::Builder::new()
            .name(SESSION_THREAD.into())
            .spawn(move || worker.run())
            .map_err(|e| LinkError::io("starting the session's thread", e))?;
        Ok(HostSession {
            shared,
            thread: Mutex::new(Some(thread)),
            addresses,
            port,
            label,
            qr,
            #[cfg(test)]
            results_to: late_results_to,
        })
    }

    /// For tests: an attempt that ends with `error` now, as one under way would
    /// (counted, as one that spoke), handed to the session's thread.
    #[cfg(test)]
    pub(crate) fn attempt_ends(&self, error: LinkError) {
        self.shared.attempts_open.fetch_add(1, Ordering::SeqCst);
        let _ = self.results_to.send(Err(Failed {
            error,
            counted: true,
            already_counted: false,
        }));
    }

    /// For tests: a refusal counted as an attempt's own thread counts it.
    #[cfg(test)]
    pub(crate) fn refusal_counted(&self) -> bool {
        self.shared.count_refusal()
    }

    /// The text of the QR code; empty once the session has ended.
    pub fn payload(&self) -> Zeroizing<String> {
        match &*held(&self.shared.codes) {
            Some(codes) => codes.payload.clone(),
            None => Zeroizing::new(String::new()),
        }
    }

    /// The code to type, as shown; empty once the session has ended.
    pub fn typed_code(&self) -> Zeroizing<String> {
        match &*held(&self.shared.codes) {
            Some(codes) => codes.typed.clone(),
            None => Zeroizing::new(String::new()),
        }
    }

    pub fn addresses(&self) -> &[IpAddr] {
        &self.addresses
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn qr(&self) -> &QrMatrix {
        &self.qr
    }

    pub fn stage(&self) -> HostStage {
        self.shared.lock().stage()
    }

    /// Whether the session still listens.
    pub fn listening(&self) -> bool {
        self.shared.listening.load(Ordering::Relaxed)
    }

    /// How many attempts failed so far, as counted (see the module note).
    pub fn failed_attempts(&self) -> u32 {
        self.shared.failures.load(Ordering::Relaxed)
    }

    /// How many connections came so far.
    pub fn connections(&self) -> u32 {
        self.shared.connections.load(Ordering::Relaxed)
    }

    /// For tests: how many times the session's thread has looked at its limits, its
    /// attempts and its listeners. A test that must know the thread has looked since
    /// it moved the clock waits for this to grow, not for time to pass.
    #[cfg(any(test, feature = "test-support"))]
    pub fn looks(&self) -> u64 {
        self.shared.looks.load(Ordering::SeqCst)
    }

    /// For tests: attempts started whose end the session has not yet taken (and
    /// counted, if it counts).
    #[cfg(any(test, feature = "test-support"))]
    pub fn attempts_running(&self) -> usize {
        self.shared.attempts_open.load(Ordering::SeqCst)
    }

    /// Wait until a guest is in and its writer said yes to this host, and say who
    /// it is. `deciding` is called once a guest is in and its writer decides (each
    /// time the wait sees that stage after another). Looks at `cancel` every
    /// [`POLL`]: a cancel stops the wait and nothing else.
    ///
    /// A device of another version that tried to join since the last wait ends this
    /// one with [`LinkError::OtherVersion`]; the session listens on (the attempt was
    /// counted as any failed one), so the caller may tell its writer and wait again.
    /// The ends of the guest's decision are the session's ends: its no is
    /// [`LinkError::PeerDeclined`].
    pub fn wait_for_peer(
        &self,
        cancel: &AtomicBool,
        deciding: &dyn Fn(),
    ) -> Result<PeerIdentity, LinkError> {
        let mut state = self.shared.lock();
        let mut said_deciding = false;
        loop {
            // Only while listening: once a guest is in, that is what the wait says.
            if matches!(*state, State::Listening)
                && self.shared.other_version.swap(false, Ordering::SeqCst)
            {
                return Err(LinkError::OtherVersion);
            }
            match &*state {
                State::Arrived(peer) => return Ok(peer.clone()),
                State::Deciding => {
                    if !said_deciding {
                        said_deciding = true;
                        drop(state);
                        deciding();
                        state = self.shared.lock();
                        continue;
                    }
                }
                State::InUse | State::Parked(_) => {
                    return Err(LinkError::WrongStep {
                        why: "the guest is already taken",
                    });
                }
                State::Ended(reason) => return Err(ended(*reason)),
                State::Listening => {}
            }
            if cancel.load(Ordering::Relaxed) {
                return Err(LinkError::Cancelled);
            }
            state = self
                .shared
                .changed
                .wait_timeout(state, POLL)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
    }

    /// The guest's channel, for the exchange: the writer said yes to the guest of
    /// key `peer_key` (hex), which must be the one that came. From now on the
    /// session lives at most [`HostConfig::review_limit`].
    pub fn take_confirmed(&self, peer_key: &str) -> Result<Channel, LinkError> {
        let mut state = self.shared.lock();
        match std::mem::replace(&mut *state, State::Listening) {
            State::Arrived(peer) => {
                if !peer.key_hex().eq_ignore_ascii_case(peer_key.trim()) {
                    *state = State::Arrived(peer);
                    return Err(LinkError::NotConfirmed);
                }
                // The keeping thread lets go of it within one of its looks.
                let Some(ch) = held(&self.shared.keep).take() else {
                    // It found the guest gone a moment ago; the session ends so.
                    *state = State::Arrived(peer);
                    return Err(LinkError::PeerGone);
                };
                *state = State::InUse;
                *held(&self.shared.confirmed_at) = Some(self.shared.clock.now());
                Ok(ch)
            }
            other => {
                let error = match &other {
                    State::Listening => LinkError::WrongStep {
                        why: "no guest has come yet",
                    },
                    State::Deciding => LinkError::WrongStep {
                        why: "the guest has not said yet whether it goes on",
                    },
                    State::InUse | State::Parked(_) => LinkError::WrongStep {
                        why: "the guest is already taken",
                    },
                    State::Ended(reason) => ended(*reason),
                    State::Arrived(_) => LinkError::NotConfirmed,
                };
                *state = other;
                Err(error)
            }
        }
    }

    /// Hold `channel` while the writer decides on a merge. A session that ended
    /// meanwhile ends the channel too.
    pub fn park(&self, channel: Channel) -> Result<(), LinkError> {
        let mut state = self.shared.lock();
        match &*state {
            State::InUse => {
                *state = State::Parked(Box::new(channel));
                Ok(())
            }
            State::Ended(reason) => {
                let error = ended(*reason);
                drop(state);
                channel.finish();
                Err(error)
            }
            _ => {
                drop(state);
                channel.finish();
                Err(LinkError::WrongStep {
                    why: "no exchange is under way",
                })
            }
        }
    }

    /// The channel held by [`HostSession::park`], for the reply.
    pub fn take_parked(&self) -> Result<Channel, LinkError> {
        let mut state = self.shared.lock();
        match std::mem::replace(&mut *state, State::Listening) {
            State::Parked(ch) => {
                *state = State::InUse;
                Ok(*ch)
            }
            other => {
                let error = match &other {
                    State::Ended(reason) => ended(*reason),
                    _ => LinkError::WrongStep {
                        why: "no guest waits for a reply",
                    },
                };
                *state = other;
                Err(error)
            }
        }
    }

    /// The exchange is over: the session ends, `channel` with a goodbye.
    pub fn finish(&self, channel: Option<Channel>) {
        if let Some(held) = self.shared.end(EndReason::Finished) {
            held.end();
        }
        if let Some(ch) = channel {
            ch.finish();
        }
        self.join();
    }

    /// End the session now: a guest waiting for the writer's answer is told no, a
    /// guest waiting for a reply is told goodbye, an exchange under way stops at its
    /// next look. Returns once the session's thread, and its attempts, have: at once
    /// when the other side closes its end too, and after about two seconds when it
    /// does not (a second for the goodbye to leave, a second for the other side to
    /// close: [`Channel::finish`]).
    /// Nothing happens to a session that has already ended.
    pub fn close(&self) {
        if let Some(held) = self.shared.end(EndReason::Closed) {
            held.end();
        }
        self.join();
    }

    fn join(&self) {
        let handle = held(&self.thread).take();
        if let Some(handle) = handle
            && handle.join().is_err()
        {
            eprintln!("skrib: the session's thread ended in a panic");
        }
    }
}

impl Drop for HostSession {
    fn drop(&mut self) {
        self.close();
    }
}

impl EndReason {
    /// The error a step asked of a session that ended so says.
    pub fn error(self) -> LinkError {
        ended(self)
    }
}

fn ended(reason: EndReason) -> LinkError {
    match reason {
        EndReason::Expired => LinkError::Expired,
        EndReason::TooManyAttempts => LinkError::TooManyAttempts,
        EndReason::TooManyConnections => LinkError::TooManyConnections,
        EndReason::Closed | EndReason::Finished | EndReason::TimeLimit | EndReason::Unanswered => {
            LinkError::SessionClosed
        }
        EndReason::PeerDeclined => LinkError::PeerDeclined,
        EndReason::PeerUnanswered => LinkError::PeerUnanswered,
        EndReason::PeerLeft => LinkError::PeerGone,
        EndReason::PeerAnsweredWrong => {
            LinkError::damaged("the guest's first message was not its answer for this session")
        }
    }
}

/// Bind one listener per address, all on one port the system picks. An address that
/// cannot be bound is left out; a port another program holds on one of them is
/// drawn again.
pub(crate) fn bind_first(
    candidates: &[IpAddr],
) -> Result<(Vec<TcpListener>, Vec<IpAddr>, u16), LinkError> {
    bind_all(candidates, MAX_ADDRESSES)
}

/// Bind the candidates in order, on one port the system picks, until `max` are
/// held: an address that cannot be bound is left out, and one past the `max`th
/// bound is not tried (its conflicts cannot cost the others their port).
fn bind_all(
    candidates: &[IpAddr],
    max: usize,
) -> Result<(Vec<TcpListener>, Vec<IpAddr>, u16), LinkError> {
    let mut last_error = None;
    for _ in 0..BIND_TRIES {
        let mut listeners = Vec::new();
        let mut bound = Vec::new();
        let mut port = 0u16;
        let mut retry = false;
        for &ip in candidates {
            if listeners.len() >= max {
                break;
            }
            match TcpListener::bind(SocketAddr::new(ip, port)) {
                Ok(listener) => {
                    if port == 0 {
                        port = listener
                            .local_addr()
                            .map_err(|e| LinkError::io("reading the port listened on", e))?
                            .port();
                    }
                    listener
                        .set_nonblocking(true)
                        .map_err(|e| LinkError::io("setting up the listener", e))?;
                    listeners.push(listener);
                    bound.push(ip);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && port != 0 => {
                    retry = true;
                    last_error = Some(e);
                    break;
                }
                Err(e) => last_error = Some(e),
            }
        }
        if !retry && !listeners.is_empty() {
            return Ok((listeners, bound, port));
        }
        if !retry {
            break;
        }
    }
    Err(match last_error {
        Some(e) => LinkError::io("listening on this computer's addresses", e),
        None => LinkError::NoPrivateAddress,
    })
}

/// Counts an attempt's end as taken when dropped.
struct DecrementOnDrop<'a>(&'a std::sync::atomic::AtomicUsize);

impl Drop for DecrementOnDrop<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What an attempt answers a guest with.
struct HostSecrets {
    keys: DeviceKeys,
    qr_psk: Psk,
    typed_psk: Psk,
    qr_binding: Vec<u8>,
    port: u16,
    label: String,
    version: u8,
}

/// The thread that reads the guest's answer (see [`Worker::start_answer`]).
fn keep_guest(
    mut channel: Channel,
    since: Instant,
    until: Instant,
    shared: &Shared,
    answers_to: &Sender<Answered>,
) {
    let never = AtomicBool::new(false);
    // Counted from the moment the guest came in, not from whenever this thread got
    // to run: its keep-alives fall due from there.
    let read = channel.recv_keeping_alive_since(&never, since, until, "the guest's answer");
    let ends = |mut channel: Channel, reason: EndReason| {
        channel.detach();
        channel.finish();
        let _ = answers_to.send(Answered::Ends(reason));
    };
    match read {
        // Taken only with this session's handshake hash: an answer given in another
        // session, or replayed, is not this one.
        Ok(Message::Answer { send, transcript }) if transcript == channel.transcript() => {
            if !send {
                return ends(channel, EndReason::PeerDeclined);
            }
        }
        Ok(Message::Bye) | Err(LinkError::PeerGone | LinkError::ConnectionLost) => {
            return ends(channel, EndReason::PeerLeft);
        }
        Err(LinkError::TimedOut { .. }) => return ends(channel, EndReason::PeerUnanswered),
        // The session ended meanwhile: the guest is told goodbye.
        Err(LinkError::SessionClosed) => return ends(channel, EndReason::Closed),
        Ok(_) | Err(_) => return ends(channel, EndReason::PeerAnsweredWrong),
    }
    // Yes: the guest waits for this side's writer, kept alive meanwhile.
    let peer = channel.peer().clone();
    let mut state = crate::channel::KeepAlive::from(channel_now(&channel));
    *held(&shared.keep) = Some(channel);
    if answers_to.send(Answered::Yes(peer)).is_err() {
        if let Some(channel) = held(&shared.keep).take() {
            channel.finish();
        }
        return;
    }
    loop {
        let mut slot = held(&shared.keep);
        // Taken by the caller, or by the session's end.
        let Some(channel) = slot.as_mut() else {
            return;
        };
        let gone = match channel.keep_alive(&mut state, &never) {
            Ok(None) => None,
            // The session ended: its end takes the channel and tells the guest no.
            Err(LinkError::SessionClosed) => return,
            Ok(Some(Message::Bye)) | Err(_) => Some(EndReason::PeerLeft),
            // Nothing else is said by a guest that waits.
            Ok(Some(_)) => Some(EndReason::PeerAnsweredWrong),
        };
        if let Some(reason) = gone {
            if let Some(channel) = slot.take() {
                drop(slot);
                ends(channel, reason);
            }
            return;
        }
        drop(slot);
        std::thread::sleep(POLL);
    }
}

/// The session's clock as `channel` reads it.
fn channel_now(channel: &Channel) -> Instant {
    channel.deadline_in(Duration::ZERO)
}

/// What the thread that reads the guest's answer found.
enum Answered {
    /// Yes, for this session: who the guest is; its channel is in [`Shared::keep`].
    Yes(PeerIdentity),
    /// The session ends, for this reason (its channel already ended).
    Ends(EndReason),
}

/// The session's thread.
struct Worker {
    shared: Arc<Shared>,
    secrets: Arc<HostSecrets>,
    listen_until: Instant,
    confirm_limit: Duration,
    guest_confirm_limit: Duration,
    review_limit: Duration,
    attempts: Vec<JoinHandle<()>>,
    results_to: Sender<Result<Channel, Failed>>,
    results: Receiver<Result<Channel, Failed>>,
    /// The thread that reads the guest's answer, once a guest is in.
    answer: Option<JoinHandle<()>>,
    answers_to: Sender<Answered>,
    answers: Receiver<Answered>,
}

impl Worker {
    fn run(mut self) {
        loop {
            self.reap();
            self.take_results();
            self.take_answer();
            if self.shared.closed.load(Ordering::Relaxed) {
                break;
            }
            let now = self.shared.clock.now();
            if let Some(reason) = self.past_a_limit(now) {
                self.end(reason);
                break;
            }
            if self.shared.listening.load(Ordering::Relaxed) {
                self.take_connections();
            }
            // One whole look done: results taken, limits read, connections taken.
            self.shared.looks.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(POLL);
        }
        // Nothing listens, no attempt is left, and a guest that came in at the very
        // end is let go.
        self.shared.stop_listening();
        for attempt in self.attempts.drain(..) {
            if attempt.join().is_err() {
                eprintln!("skrib: an attempt's thread ended in a panic");
            }
        }
        if let Some(answer) = self.answer.take()
            && answer.join().is_err()
        {
            eprintln!("skrib: the thread reading a guest's answer ended in a panic");
        }
        while let Ok(result) = self.results.try_recv() {
            if let Ok(channel) = result {
                channel.finish();
            }
        }
        // What the answer said comes too late to matter; a guest still kept is let
        // go.
        while self.answers.try_recv().is_ok() {}
        if let Some(channel) = held(&self.shared.keep).take() {
            channel.finish();
        }
    }

    /// What the guest answered, once it has.
    fn take_answer(&mut self) {
        while let Ok(answered) = self.answers.try_recv() {
            match answered {
                Answered::Yes(peer) => {
                    let mut state = self.shared.lock();
                    if matches!(*state, State::Deciding) {
                        // This side's writer's time to answer runs from the yes, and
                        // is set before anyone can see the guest.
                        *held(&self.shared.arrived_at) = Some(self.shared.clock.now());
                        *state = State::Arrived(peer);
                        drop(state);
                        self.shared.changed.notify_all();
                    }
                }
                Answered::Ends(reason) => self.end(reason),
            }
        }
    }

    /// Read the guest's answer on a thread of its own, then keep the guest alive
    /// while this side's writer decides: the session's thread keeps looking at the
    /// limits meanwhile, and its end stops the thread at once.
    ///
    /// Both waits are on writers, so each side says it is still there every
    /// `KEEPALIVE_EVERY` ([`Channel::keep_alive`]): a guest whose connection was lost
    /// on the way is seen in seconds and ends the session as gone
    /// ([`EndReason::PeerLeft`]), not as a writer that did not answer.
    fn start_answer(&mut self, channel: Channel, since: Instant, until: Instant) {
        let answers_to = self.answers_to.clone();
        let shared = self.shared.clone();
        let started = std::thread::Builder::new()
            .name(ANSWER_THREAD.into())
            .spawn(move || keep_guest(channel, since, until, &shared, &answers_to));
        match started {
            Ok(handle) => self.answer = Some(handle),
            Err(e) => {
                eprintln!("skrib: starting the thread that reads a guest's answer: {e}");
                self.end(EndReason::PeerLeft);
            }
        }
    }

    /// The limit of the stage the session is at, if `now` is past it.
    fn past_a_limit(&self, now: Instant) -> Option<EndReason> {
        match self.shared.lock().stage() {
            HostStage::Listening => (now >= self.listen_until).then_some(EndReason::Expired),
            HostStage::PeerDeciding => held(&self.shared.deciding_since)
                .is_some_and(|at| now >= at + self.guest_confirm_limit)
                .then_some(EndReason::PeerUnanswered),
            HostStage::PeerArrived => held(&self.shared.arrived_at)
                .is_some_and(|at| now >= at + self.confirm_limit)
                .then_some(EndReason::Unanswered),
            HostStage::InUse | HostStage::Parked => held(&self.shared.confirmed_at)
                .is_some_and(|at| now >= at + self.review_limit)
                .then_some(EndReason::TimeLimit),
            HostStage::Ended(_) => None,
        }
    }

    /// End the session for `reason`, from its own thread.
    fn end(&mut self, reason: EndReason) {
        if let Some(held) = self.shared.end(reason) {
            held.end();
        }
    }

    /// Join the attempts that have returned.
    fn reap(&mut self) {
        let (done, running): (Vec<_>, Vec<_>) = self
            .attempts
            .drain(..)
            .partition(|attempt| attempt.is_finished());
        self.attempts = running;
        for attempt in done {
            if attempt.join().is_err() {
                eprintln!("skrib: an attempt's thread ended in a panic");
            }
        }
    }

    /// What the attempts that ended say: a guest in, or a failure to count.
    fn take_results(&mut self) {
        while let Ok(result) = self.results.try_recv() {
            // Counted down once its end is taken below: after the count, if any.
            let shared = self.shared.clone();
            let taken = DecrementOnDrop(&shared.attempts_open);
            match result {
                Ok(mut channel) => {
                    let mut state = self.shared.lock();
                    if matches!(*state, State::Listening) {
                        channel.follow(self.shared.closed.clone());
                        // When the guest came is known before anyone can see it came:
                        // the limit for its writer to answer runs from here.
                        let now = self.shared.clock.now();
                        *held(&self.shared.deciding_since) = Some(now);
                        *state = State::Deciding;
                        // A word of another version, not yet said, is no longer
                        // news: a guest of this version is in.
                        self.shared.other_version.store(false, Ordering::SeqCst);
                        drop(state);
                        // One guest: nothing listens any more, and the other attempts
                        // stop.
                        self.shared.stop_listening();
                        self.shared.changed.notify_all();
                        self.start_answer(channel, now, now + self.guest_confirm_limit);
                    } else {
                        drop(state);
                        channel.finish();
                    }
                }
                Err(Failed {
                    error,
                    counted,
                    already_counted,
                }) => {
                    // An attempt that ends once a guest is in (or the session is over)
                    // counts for nothing: no failure, no word of another version. It
                    // was under way when the guest got in, and cannot end the session
                    // of a guest that proved the code.
                    if !matches!(*self.shared.lock(), State::Listening) {
                        drop(taken);
                        continue;
                    }
                    // Said to the caller waiting for a guest: a device of another
                    // version tried, and both need updating.
                    if matches!(error, LinkError::OtherVersion) {
                        self.shared.other_version.store(true, Ordering::SeqCst);
                        self.shared.changed.notify_all();
                    }
                    // An attempt stopped because the session moved on is not the
                    // other device's failure; one refused was counted as it was.
                    if counted && !already_counted && !matches!(error, LinkError::SessionClosed) {
                        let failures = self.shared.failures.fetch_add(1, Ordering::Relaxed) + 1;
                        if failures >= MAX_FAILED_ATTEMPTS {
                            self.end(EndReason::TooManyAttempts);
                        }
                    }
                }
            }
            drop(taken);
        }
    }

    /// Take every connection waiting, and answer each on an attempt of its own.
    fn take_connections(&mut self) {
        loop {
            let mut accepted = None;
            for listener in held(&self.shared.listeners).iter() {
                match listener.accept() {
                    Ok((stream, _)) => {
                        accepted = Some(stream);
                        break;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(e) => eprintln!("skrib: taking a connection from another device: {e}"),
                }
            }
            let Some(stream) = accepted else {
                return;
            };
            // The attempt's limit runs from now, the moment the connection is taken.
            let taken_at = self.shared.clock.now();
            let connections = self.shared.connections.fetch_add(1, Ordering::Relaxed) + 1;
            if connections >= MAX_CONNECTIONS {
                drop(stream);
                self.end(EndReason::TooManyConnections);
                return;
            }
            if self.attempts.len() >= MAX_ATTEMPTS_AT_ONCE {
                // Every attempt is taken: this connection is closed at once, and
                // counted among the connections only.
                drop(stream);
                continue;
            }
            self.start_attempt(stream, taken_at);
        }
    }

    fn start_attempt(&mut self, stream: TcpStream, taken_at: Instant) {
        let secrets = self.secrets.clone();
        let shared = self.shared.clone();
        let results_to = self.results_to.clone();
        let started = std::thread::Builder::new()
            .name(ATTEMPT_THREAD.into())
            .spawn(move || {
                let result = Conn::new(stream, shared.clock.clone(), shared.attempts_over.clone())
                    .map_err(|error| Failed {
                        error,
                        counted: false,
                        already_counted: false,
                    })
                    .and_then(|conn| {
                        handshake::respond(
                            conn,
                            &HostSide {
                                keys: &secrets.keys,
                                qr_psk: &secrets.qr_psk,
                                typed_psk: &secrets.typed_psk,
                                qr_binding: &secrets.qr_binding,
                                port: secrets.port,
                                label: &secrets.label,
                                on_refusal: &|| shared.count_refusal(),
                                version: secrets.version,
                            },
                            taken_at,
                        )
                    });
                // The session's thread may have stopped listening for results; the
                // attempt is over either way.
                if let Err(unread) = results_to.send(result)
                    && let Ok(channel) = unread.0
                {
                    channel.finish();
                }
            });
        match started {
            Ok(handle) => {
                self.shared.attempts_open.fetch_add(1, Ordering::SeqCst);
                self.attempts.push(handle);
            }
            Err(e) => eprintln!("skrib: starting an attempt's thread: {e}"),
        }
    }
}
