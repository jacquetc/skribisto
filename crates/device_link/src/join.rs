// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The guest's side: reach the host and open its session.
//!
//! The address comes from the QR code, which names the host's likeliest address
//! first, or is typed with the code. Each must be one the policy allows, or nothing
//! is sent to any ([`LinkError::NotPrivate`]). All are tried side by side, each a
//! quarter of a second after the one before, each for [`CONNECT_LIMIT`] in tries of
//! half a second; the first that answers is taken, the others stop, and the cancel
//! flag is looked at all along. On Windows a try lasts three seconds
//! ([`CONNECT_TRY`]): an address that stays silent is given up after twelve seconds
//! rather than ten, and a try under way when the others stop ends by itself, closing
//! a connection it made. When none answers:
//!
//! - [`LinkError::SessionClosed`] only when every address refused the connection:
//!   something answered at each, and nothing listens there (the session ended, or
//!   the code is another session's);
//! - otherwise [`LinkError::Unreachable`], naming an address that gave no answer:
//!   the network, or this program's permission to use the local network. One
//!   address refused while another stayed silent proves nothing about the session:
//!   the silent one may be where it listens. A system that withholds the permission
//!   makes a connection wait and fail, as a network that drops it does, so the two
//!   cannot be told apart, and neither is ever said to be a wrong code.
//!
//! An address that answers and then fails the handshake before the code is used
//! (`handshake`, "What the guest concludes") proves nothing about the session, and
//! the host's other addresses are tried in turn. One that fails from the code's own
//! message on ends the join.

use crate::address::AddressPolicy;
use crate::channel::Channel;
use crate::clock::Clock;
use crate::code::{Psk, TypedCode};
use crate::handshake::{self, GuestSide, Mode};
use crate::payload::Payload;
use crate::state::DeviceKeys;
use crate::wire::Conn;
use crate::{CONNECT_LIMIT, LinkError};
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// One try at reaching an address.
///
/// Windows asks a computer that refuses twice more, half a second apart, before it
/// says so: a shorter try there would take every refusal for silence.
const CONNECT_TRY: Duration = if cfg!(windows) {
    Duration::from_secs(3)
} else {
    Duration::from_millis(500)
};

/// How long after one address the next is tried, while the first is still tried.
const CONNECT_STAGGER: Duration = Duration::from_millis(250);

/// What the guest opens the session with.
#[derive(Debug, Clone)]
pub enum JoinTarget {
    /// The text of the host's QR code.
    Payload(Payload),
    /// An address (`host:port`) and the code typed.
    Typed {
        address: SocketAddr,
        code: TypedCode,
    },
}

impl JoinTarget {
    /// The target of a scanned QR code's text.
    pub fn scanned(text: &str) -> Result<Self, LinkError> {
        Ok(JoinTarget::Payload(Payload::parse(text)?))
    }

    /// The target of a typed address (`192.168.1.20:41234`, `[fd12::5]:41234`) and a
    /// typed code.
    pub fn typed(address: &str, code: &str) -> Result<Self, LinkError> {
        let address: SocketAddr = address.trim().parse().map_err(|_| LinkError::NotACode {
            why: "the address is not an address and a port",
        })?;
        if address.port() == 0 {
            return Err(LinkError::NotACode {
                why: "the address is not an address and a port",
            });
        }
        Ok(JoinTarget::Typed {
            address,
            code: TypedCode::parse(code)?,
        })
    }

    fn addresses(&self) -> Vec<SocketAddr> {
        match self {
            JoinTarget::Payload(p) => p
                .addresses
                .iter()
                .map(|ip| SocketAddr::new(*ip, p.port))
                .collect(),
            JoinTarget::Typed { address, .. } => vec![*address],
        }
    }
}

/// What the guest joins with.
pub struct JoinConfig<'a> {
    pub target: &'a JoinTarget,
    pub keys: &'a DeviceKeys,
    /// What this device is called on the host (cleaned with
    /// [`crate::clean_label`]).
    pub label: &'a str,
    pub policy: AddressPolicy,
    pub clock: Arc<dyn Clock>,
}

/// Reach the host and open its session. The channel's peer is the host, as the
/// handshake proved it.
pub fn join(config: &JoinConfig<'_>, cancel: &AtomicBool) -> Result<Channel, LinkError> {
    join_as(config, cancel, handshake::VERSION)
}

/// For tests: [`join`], the hello saying `version`, as a build of another version
/// of the exchange would.
#[cfg(any(test, feature = "test-support"))]
pub fn join_speaking(
    config: &JoinConfig<'_>,
    cancel: &AtomicBool,
    version: u8,
) -> Result<Channel, LinkError> {
    join_as(config, cancel, version)
}

pub(crate) fn join_as(
    config: &JoinConfig<'_>,
    cancel: &AtomicBool,
    version: u8,
) -> Result<Channel, LinkError> {
    let addresses = config.target.addresses();
    if let Some(refused) = addresses.iter().find(|a| !config.policy.allows(a.ip())) {
        return Err(LinkError::NotPrivate {
            address: refused.ip().to_string(),
        });
    }
    let (mode, psk, binding): (Mode, Psk, Zeroizing<Vec<u8>>) = match config.target {
        JoinTarget::Payload(p) => (
            Mode::Qr,
            p.secret.key(),
            Zeroizing::new(p.binding().to_vec()),
        ),
        JoinTarget::Typed { address, code } => (
            Mode::Typed,
            code.key()?,
            Zeroizing::new(handshake::typed_binding(address.port())),
        ),
    };
    let label = crate::clean_label(config.label);
    // An address whose handshake fails before the code is used says nothing about
    // the code or the session: the next one is tried. One that fails from the code's
    // message on ends the join, so a wrong code is not tried at each address.
    let mut remaining = addresses;
    let mut before_key: Option<LinkError> = None;
    loop {
        let (address, stream) = match connect(&remaining, cancel, &config.clock) {
            Ok(found) => found,
            // An earlier address answered and failed the handshake: that says more
            // than the silence or the refusal of the ones left.
            Err(e) => return Err(before_key.unwrap_or(e)),
        };
        let conn = Conn::new(
            stream,
            config.clock.clone(),
            Arc::new(AtomicBool::new(false)),
        )?;
        let attempt = handshake::initiate_as(
            conn,
            &GuestSide {
                keys: config.keys,
                mode,
                psk: &psk,
                binding: &binding,
                label: &label,
            },
            cancel,
            version,
        );
        match attempt {
            Ok(channel) => return Ok(channel),
            Err(failed) if failed.before_key => {
                before_key.get_or_insert(failed.error);
                remaining.retain(|a| *a != address);
                if remaining.is_empty() {
                    return Err(before_key.unwrap_or(LinkError::SessionClosed));
                }
            }
            Err(failed) => return Err(failed.error),
        }
    }
}

/// How each address fared.
enum Reach {
    Connected(TcpStream),
    /// Something answered, and refused: nothing listens there.
    Refused,
    /// Nothing answered, or the system would not let a connection out.
    NoAnswer(std::io::Error),
}

/// The first of `addresses` that answers (see the module note).
pub(crate) fn connect(
    addresses: &[SocketAddr],
    cancel: &AtomicBool,
    clock: &Arc<dyn Clock>,
) -> Result<(SocketAddr, TcpStream), LinkError> {
    let stop = Arc::new(AtomicBool::new(false));
    let (said, hear) = std::sync::mpsc::channel::<(SocketAddr, Reach)>();
    let mut tries = Vec::new();
    for (i, address) in addresses.iter().copied().enumerate() {
        let stop_here = stop.clone();
        let clock = clock.clone();
        let said = said.clone();
        let delay = CONNECT_STAGGER * i as u32;
        let started = std::thread::Builder::new()
            .name("skrib-link-reach".into())
            .spawn(move || {
                let reach = reach(address, delay, &stop_here, clock.as_ref());
                if let Err(unheard) = said.send((address, reach)) {
                    // Another address answered first and nobody listens any more:
                    // a connection made here is closed as it is dropped.
                    drop(unheard);
                }
            });
        match started {
            Ok(handle) => tries.push(handle),
            Err(e) => {
                stop.store(true, Ordering::Relaxed);
                join_all(tries);
                return Err(LinkError::io("starting a connection", e));
            }
        }
    }
    drop(said);
    let mut refused = 0usize;
    let mut no_answer: Option<(SocketAddr, std::io::Error)> = None;
    let mut found = None;
    let mut heard = 0usize;
    while heard < addresses.len() {
        if cancel.load(Ordering::Relaxed) {
            stop.store(true, Ordering::Relaxed);
            join_all(tries);
            return Err(LinkError::Cancelled);
        }
        match hear.recv_timeout(crate::POLL) {
            Ok((address, outcome)) => {
                heard += 1;
                match outcome {
                    Reach::Connected(stream) => {
                        found = Some((address, stream));
                        break;
                    }
                    Reach::Refused => refused += 1,
                    Reach::NoAnswer(e) => {
                        no_answer.get_or_insert((address, e));
                    }
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    stop.store(true, Ordering::Relaxed);
    join_all(tries);
    // Connections made by the other tries meanwhile are closed as they are dropped.
    drop(hear);
    if let Some(found) = found {
        return Ok(found);
    }
    // A refusal proves the session closed only where every address refused: an
    // address that did not answer may be the one the session listens on.
    match no_answer {
        Some((address, source)) => Err(LinkError::Unreachable {
            address: address.to_string(),
            source: Some(source),
        }),
        None if refused > 0 && refused == addresses.len() => Err(LinkError::SessionClosed),
        None => Err(LinkError::Unreachable {
            address: addresses.first().map(|a| a.to_string()).unwrap_or_default(),
            source: None,
        }),
    }
}

/// Try `address`, after `delay`, for [`CONNECT_LIMIT`], in tries of
/// [`CONNECT_TRY`], until `stop`.
fn reach(address: SocketAddr, delay: Duration, stop: &AtomicBool, clock: &dyn Clock) -> Reach {
    let begin = Instant::now();
    while begin.elapsed() < delay {
        if stop.load(Ordering::Relaxed) {
            return Reach::NoAnswer(std::io::Error::from(ErrorKind::Interrupted));
        }
        std::thread::sleep(crate::POLL);
    }
    // The limit on the session's clock, as every other limit.
    let give_up = clock.now() + CONNECT_LIMIT;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Reach::NoAnswer(std::io::Error::from(ErrorKind::Interrupted));
        }
        match TcpStream::connect_timeout(&address, CONNECT_TRY) {
            Ok(stream) => return Reach::Connected(stream),
            Err(e) if e.kind() == ErrorKind::ConnectionRefused => return Reach::Refused,
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted
                ) =>
            {
                if clock.now() >= give_up {
                    return Reach::NoAnswer(e);
                }
                // A try that failed at once (no route yet, an interface coming
                // up) is not tried again at once.
                std::thread::sleep(crate::POLL);
            }
            Err(e) => return Reach::NoAnswer(e),
        }
    }
}

/// Wait for the tries, told to stop, to end. Not on Windows, where one can take
/// [`CONNECT_TRY`] to look: it ends by itself, and closes a connection it made.
fn join_all(tries: Vec<std::thread::JoinHandle<()>>) {
    if cfg!(windows) {
        return;
    }
    for t in tries {
        if t.join().is_err() {
            eprintln!("skrib: a connection's thread ended in a panic");
        }
    }
}
