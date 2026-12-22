// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! One exchange of a project with another device, step by step: what the use cases
//! of this feature do, as plain functions.
//!
//! The host's steps: [`prepare`] opens a session (`device_link::HostSession`) and
//! keeps it in this process's list of sessions, under an id; [`await_peer`] waits for
//! a guest and says who it is; [`serve`] runs the exchange once the writer has said
//! yes to that guest; [`reply`] sends the result of a merge; [`close`] ends the
//! session at any step. The guest's steps: [`reach`] opens the host's session and
//! says who answered; [`join`] runs the exchange once the guest's writer has said
//! yes to that host; [`close`] on the guest's session is its no. [`list_paired`] and
//! [`forget_paired`] read and change the devices remembered.
//!
//! # The writers' yes
//!
//! No byte of the project leaves either side before both writers have said yes to
//! the other device by name. The guest's comes first: [`join`] takes the host's key,
//! which only [`reach`] gives, and goes ahead only if it is the key of the host
//! reached (`[link-not-confirmed]` otherwise, with nothing said to the host); it then
//! tells the host, bound to the session's handshake (`device_link::Message::Answer`).
//! Meanwhile the host's [`await_peer`] reports that the guest decides
//! ([`PHASE_PEER_DECIDING`]) and offers no guest: a no ends the session there
//! (`[link-peer-declined]`), and so does no answer in time (`[link-unanswered]`).
//! Then the host's: [`serve`] takes the guest's key, which only [`await_peer`] gives,
//! and goes ahead only if it is the key of the guest that came (`[link-not-confirmed]`
//! otherwise, with nothing sent). A caller that forgets either question has no key
//! to give.
//!
//! # Sizes
//!
//! Every copy is announced with its size, and its receiver says whether it takes
//! that size before a byte of it moves: at most `skrib_format::MAX_PROJECT_BYTES`.
//! A copy over it is refused there, said on both sides (`[link-copy-too-large]`);
//! the size announced is handed back (`peer_copy_size`).
//!
//! # What is exchanged
//!
//! Each side offers a single-file copy written by `write_shared_copy`. They first
//! say what their copies are (size, state, project). Copies of the same state, or
//! of two projects, are not sent. Otherwise the guest's copy goes to the host, the
//! host compares the two (`copy_management::copies::compare`, which reads the copy
//! that came as any project from elsewhere: the archive guard, the version gate,
//! then the reading itself, before anything else looks at it), and says what comes
//! next: its own copy when the guest's is older or the guest had none; nothing when
//! the guest's is newer or the two are the same; and, when both changed, a reply
//! once the writer has merged ([`reply`]). A copy that does not read as a project is
//! removed and never handed over. Nothing here replaces or merges a project: the
//! caller does that with `replace_with_copy`, `analyze_copy_merge` and
//! `apply_copy_merge`, on the paths handed back.
//!
//! # How a refusal is told
//!
//! As the copies' are (`common::refusal_tags`): an error whose own text opens with a
//! tag, a name in square brackets, followed by nothing or by a JSON string (a path,
//! an address, a session id). The tags are listed in `common::refusal_tags`.
//!
//! # Cancelling
//!
//! A cancel stops a step at its next look (every `device_link::POLL`), and the
//! session with it ([`serve`], [`reply`], [`join`]): an exchange cut in the middle
//! cannot go on. The look is made while this side waits on the other, while bytes
//! move, and while this side compares a copy that came: the cancel reaches that
//! comparison (`Channel::recv_file` hands it a stop flag, which
//! `copy_management::copies::compare` and `skrib_format::read_bundle_until` look
//! at), and a comparison stopped sends no receipt and keeps nothing. The private
//! copy of this side's own file, taken at the start of a step before anything is
//! sent or the guest is taken, stops at a cancel between two blocks of its copy
//! (the one read of it that follows is not cut), and the cancel ends the host's
//! session there as it does later in the step: the guest that waits is told.
//! [`await_peer`] is the exception: a cancel stops the wait only, and the session
//! listens on. Once this side's copy has gone whole to the other device,
//! something was done that a cancel does not undo: an error after that point is
//! marked (`common::long_operation::past_no_return`), and the operation fails rather
//! than says it was cancelled.

use crate::{
    AwaitLinkPeerDto, CloseLinkDto, CloseLinkOutcome, ForgetPairedDeviceDto,
    ForgetPairedDeviceOutcome, JoinLinkDto, JoinLinkOutcome, JoinRelation, LinkClosedDto,
    LinkJoinedDto, LinkPeerDto, LinkReachedDto, LinkRelation, LinkRepliedDto, LinkServedDto,
    ListPairedDevicesDto, PairedDeviceForgottenDto, PairedDevicesDto, PrepareLinkDto,
    PreparedLinkDto, ReachLinkDto, ReplyLinkDto, ReplyLinkOutcome, ServeLinkDto, ServeLinkOutcome,
};
use anyhow::Result;
use common::long_operation::{OperationProgress, past_no_return};
use common::refusal_tags::with_path;
use copy_management::{CompareCopiesDto, CopyComparisonDto, CopyRelation};
use device_link::{
    AddressPolicy, Channel, Clock, CopyFacts, Decision, HostConfig, HostSession, HostStage,
    JoinConfig, JoinTarget, LinkError, Message, Next, Offer, ReceiptSays, SystemClock, Verdict,
    Wait, WireRelation, state::DeviceKeys,
};
use skrib_format::{SkribShape, lineage};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

// ── tags ─────────────────────────────────────────────────────────────────────

/// The step was cancelled, and nothing of this side's copy had reached the other
/// device. No path.
pub const CANCELLED_TAG: &str = "[link-cancelled]";
/// The step was cancelled after the host had received this device's copy whole and
/// said in its receipt that it takes it (it is newer there, or both changed). That
/// is all that is known: what the host does with it after is the host's (its writer
/// may still cancel or close). The rest of the exchange did not happen. No path. The
/// operation fails rather than says it was cancelled.
pub const CANCELLED_AFTER_SENT_TAG: &str = "[link-cancelled-after-sent]";
/// This side's copy was sent whole and the other device's receipt of it did not
/// come (it went away, it stopped answering, or the step was cancelled while waiting):
/// the copy may or may not be there. No path. The operation fails.
pub const RECEIPT_UNCONFIRMED_TAG: &str = "[link-receipt-unconfirmed]";
/// The other device declined: its writer chose not to go on (on the host, the
/// guest's writer said no to this host before anything was sent). Nothing was sent
/// either way. No path. The session ended.
pub const PEER_DECLINED_TAG: &str = "[link-peer-declined]";
/// A writer did not answer within the time the other side waits: on the host, the
/// guest's writer did not say whether it goes on within
/// `device_link::GUEST_CONFIRM_LIMIT`; on the guest, this device's writer did not,
/// and the host stopped waiting. Nothing was sent either way. No path. The session
/// ended.
pub const UNANSWERED_TAG: &str = "[link-unanswered]";
/// No session of that id is open in this process (never prepared, or closed):
/// the id follows.
pub const NO_SESSION_TAG: &str = "[link-no-session]";
/// Another session is open: its id follows. One session at a time.
pub const BUSY_TAG: &str = "[link-busy]";
/// The session is no longer open: closed, over, or past its time limit; seen from
/// the guest, nothing listens at the address (the session ended, or the code is of
/// another one). No path.
pub const SESSION_CLOSED_TAG: &str = "[link-session-closed]";
/// Three attempts that did not open the session closed it: a new code is needed.
/// No path.
pub const TOO_MANY_ATTEMPTS_TAG: &str = "[link-too-many-attempts]";
/// So many connections came, of any kind, that the session ended: a new code is
/// needed. No path.
pub const TOO_MANY_CONNECTIONS_TAG: &str = "[link-too-many-connections]";
/// The device answering at the host's address did not complete the handshake
/// before the code was used: it is not a host showing this code, or its answer was
/// changed on the way. Every address of the host was tried. Nothing says the code
/// is wrong. No path.
pub const HANDSHAKE_REFUSED_TAG: &str = "[link-handshake-refused]";
/// The copy this side offered changed while it was being taken: written again
/// meanwhile. Its path follows. Nothing was sent; it is offered again.
pub const COPY_CHANGED_TAG: &str = "[link-copy-changed]";
/// The host ended the exchange while this device waited for its decision on a
/// merge: it closed the session, its reply was cancelled, or the review ran past
/// its limit. The host had received this device's copy whole and said it takes it;
/// nothing came back. No path. The operation fails.
pub const ENDED_WITHOUT_RESULT_TAG: &str = "[link-ended-without-result]";
/// The result handed to reply_link is a copy of another project than the guest's:
/// its path follows. Nothing was sent; the guest still waits.
pub const OTHER_PROJECT_TAG: &str = "[link-other-project]";
/// A file or a socket of this computer failed, or its random source: what failed
/// follows in the cause. No path.
pub const LOCAL_ERROR_TAG: &str = "[link-local-error]";
/// No device came in the ten minutes the session listened. No path.
pub const EXPIRED_TAG: &str = "[link-expired]";
/// After this device had sent the message its code is proved by, whatever answered
/// at that address said it refused the code: a typing mistake, the QR code of
/// another session, or a device on the path that took the connection (on the typed
/// path it can, see `device_link`'s handshake notes). No path. Nothing more is
/// established: not that the code is wrong, not that the host's session closed. The
/// host's session, if it was not the one that answered, is untouched and its
/// attempts unspent: trying again is the writer's answer.
pub const WRONG_CODE_TAG: &str = "[link-wrong-code]";
/// No answer at all from the host's address, which follows: the local network (not
/// the same network, a firewall, a network that keeps its devices apart) or this
/// program's permission to use the local network. Never a wrong code.
pub const UNREACHABLE_TAG: &str = "[link-unreachable]";
/// The other device stopped answering during the exchange, for longer than this
/// side waits. No path.
pub const TIMED_OUT_TAG: &str = "[link-timed-out]";
/// The connection ended in the middle of the exchange, without a goodbye, or was
/// lost while a writer decided (the other side stopped saying it is still there).
/// No path.
pub const PEER_GONE_TAG: &str = "[link-peer-gone]";
/// A frame announced more than any frame may hold; nothing of it was read. No path.
pub const FRAME_TOO_LARGE_TAG: &str = "[link-frame-too-large]";
/// What came does not hold together: a frame that does not decrypt, a copy cut
/// short or longer than announced, a digest that does not match. Nothing of it was
/// kept. No path.
pub const TRANSFER_DAMAGED_TAG: &str = "[link-transfer-damaged]";
/// The other device sent something the exchange does not expect at that step. No
/// path.
pub const UNEXPECTED_MESSAGE_TAG: &str = "[link-unexpected-message]";
/// An address that is not on a private local network, where only one is taken: the
/// address follows. Nothing was sent to it.
pub const NOT_PRIVATE_TAG: &str = "[link-not-private-address]";
/// This computer has no address on a private local network to listen on. No path.
pub const NO_PRIVATE_ADDRESS_TAG: &str = "[link-no-private-address]";
/// An entry of prepare_link's allowed_addresses is not one address to listen on:
/// it does not read as an IP address, or it is the unspecified, a multicast or the
/// broadcast address. The entry follows, as given. Nothing was opened.
pub const NOT_AN_ADDRESS_TAG: &str = "[link-not-an-address]";
/// None of prepare_link's allowed_addresses can be listened on: none is an address
/// of this computer, or none could be bound. No path. Nothing was opened.
pub const NO_ALLOWED_ADDRESS_TAG: &str = "[link-no-allowed-address]";
/// The text scanned, the address or the code typed does not read as one. No path:
/// a code is never quoted.
pub const NOT_A_CODE_TAG: &str = "[link-not-a-code]";
/// The other device speaks another version of the exchange. No path.
pub const OTHER_VERSION_TAG: &str = "[link-other-version]";
/// A copy announced over the size any project may unpack to
/// (`skrib_format::MAX_PROJECT_BYTES`), refused by its receiver before a byte of
/// it moved: said on both sides, the size and the limit in the cause. Also a copy
/// that came whole over that size. No path.
pub const COPY_TOO_LARGE_TAG: &str = "[link-copy-too-large]";
/// The copy this side was to offer (offered_path, mine_path, result_path) does not
/// read as a single-file project: its path follows. Nothing was sent.
pub const COPY_UNREADABLE_TAG: &str = "[link-copy-unreadable]";
/// This program's private state does not read (its key file is damaged): the
/// file's path follows.
pub const STATE_UNREADABLE_TAG: &str = "[link-state-unreadable]";
/// A required place was not given (state_dir, scratch_dir, offered_path), or the
/// folder given is not one. The field's name follows, as a JSON string.
pub const NO_PLACE_TAG: &str = "[link-no-place]";
/// The key handed to serve_link is not the key of the guest that came: the session
/// id follows. Nothing was sent; the guest still waits.
pub const NOT_CONFIRMED_TAG: &str = "[link-not-confirmed]";
/// The session is not at the step asked for (an exchange before a guest came, a
/// second exchange, a reply nobody waits for): the session id follows.
pub const WRONG_STEP_TAG: &str = "[link-wrong-step]";

/// Every tag of this feature.
pub const TAGS: &[&str] = &[
    CANCELLED_TAG,
    CANCELLED_AFTER_SENT_TAG,
    RECEIPT_UNCONFIRMED_TAG,
    PEER_DECLINED_TAG,
    UNANSWERED_TAG,
    NO_SESSION_TAG,
    BUSY_TAG,
    SESSION_CLOSED_TAG,
    TOO_MANY_ATTEMPTS_TAG,
    TOO_MANY_CONNECTIONS_TAG,
    HANDSHAKE_REFUSED_TAG,
    COPY_CHANGED_TAG,
    ENDED_WITHOUT_RESULT_TAG,
    LOCAL_ERROR_TAG,
    OTHER_PROJECT_TAG,
    EXPIRED_TAG,
    WRONG_CODE_TAG,
    UNREACHABLE_TAG,
    TIMED_OUT_TAG,
    PEER_GONE_TAG,
    FRAME_TOO_LARGE_TAG,
    TRANSFER_DAMAGED_TAG,
    UNEXPECTED_MESSAGE_TAG,
    NOT_PRIVATE_TAG,
    NO_PRIVATE_ADDRESS_TAG,
    NOT_AN_ADDRESS_TAG,
    NO_ALLOWED_ADDRESS_TAG,
    NOT_A_CODE_TAG,
    OTHER_VERSION_TAG,
    COPY_TOO_LARGE_TAG,
    COPY_UNREADABLE_TAG,
    STATE_UNREADABLE_TAG,
    NO_PLACE_TAG,
    NOT_CONFIRMED_TAG,
    WRONG_STEP_TAG,
];

// ── phases ───────────────────────────────────────────────────────────────────

/// Reported while waiting for the other device: a guest, the host's writer.
pub const PHASE_WAITING: &str = "link.waiting";
/// Reported while this side's copy is sent.
pub const PHASE_SENDING: &str = "link.sending";
/// Reported while the other side's copy comes in.
pub const PHASE_RECEIVING: &str = "link.receiving";
/// Reported while the two copies are compared.
pub const PHASE_COMPARING: &str = "link.comparing";
/// Reported by await_link_peer while a guest is in and its writer decides whether
/// it goes on with this host.
pub const PHASE_PEER_DECIDING: &str = "link.peer_deciding";

/// How long the guest waits for the host's writer's yes when the caller gives no
/// time: longer than the host gives its writer to answer
/// (`device_link::CONFIRM_LIMIT`), so a guest at the default never gives up while
/// the host may still say yes.
pub const DEFAULT_WAIT: Duration = Duration::from_secs(11 * 60);

/// How long the guest waits, when the caller gives no time, for each answer that
/// comes once its copy was taken (the host's verdict, the result of a merge): the
/// host's whole review (`device_link::REVIEW_LIMIT`), so a guest at the default
/// never gives up while the host's writer may still be merging.
pub const DEFAULT_REVIEW_WAIT: Duration = device_link::REVIEW_LIMIT;

/// The largest copy this side takes from another device: the size a project may
/// unpack to. A copy announced over it is refused before a byte of it moves.
const _: () = assert!(device_link::MAX_COPY_BYTES == skrib_format::MAX_PROJECT_BYTES);

fn copy_limit() -> u64 {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(limit) = *lock(copy_limit_override()) {
        return limit;
    }
    skrib_format::MAX_PROJECT_BYTES
}

/// For tests: the largest copy every receiver in this process takes, instead of
/// `skrib_format::MAX_PROJECT_BYTES` (a test cannot write 8 GiB).
#[cfg(any(test, feature = "test-support"))]
pub fn set_copy_limit(limit: Option<u64>) {
    *lock(copy_limit_override()) = limit;
}

/// For tests: the version of the exchange every host this process opens speaks,
/// instead of `device_link::VERSION` (a build of another version).
#[cfg(any(test, feature = "test-support"))]
pub fn set_host_version(version: Option<u8>) {
    *lock(host_version()) = version;
}

#[cfg(any(test, feature = "test-support"))]
fn host_version() -> &'static Mutex<Option<u8>> {
    static VERSION: OnceLock<Mutex<Option<u8>>> = OnceLock::new();
    VERSION.get_or_init(|| Mutex::new(None))
}

/// For tests: the version of the exchange every guest this process sends speaks.
#[cfg(any(test, feature = "test-support"))]
pub fn set_guest_version(version: Option<u8>) {
    *lock(guest_version()) = version;
}

#[cfg(any(test, feature = "test-support"))]
fn guest_version() -> &'static Mutex<Option<u8>> {
    static VERSION: OnceLock<Mutex<Option<u8>>> = OnceLock::new();
    VERSION.get_or_init(|| Mutex::new(None))
}

#[cfg(any(test, feature = "test-support"))]
fn copy_limit_override() -> &'static Mutex<Option<u64>> {
    static LIMIT: OnceLock<Mutex<Option<u64>>> = OnceLock::new();
    LIMIT.get_or_init(|| Mutex::new(None))
}

type Progress<'a> = &'a (dyn Fn(OperationProgress) + Send);

fn report(progress: Progress<'_>, percent: f32, phase: &str) {
    progress(OperationProgress::new(percent, Some(phase.to_string())));
}

// ── how a refusal is said ────────────────────────────────────────────────────

/// A refusal told by `tag` alone; `why` is its cause.
fn refused_alone(tag: &str, why: impl std::fmt::Display) -> anyhow::Error {
    anyhow::Error::msg(why.to_string()).context(tag.to_string())
}

/// A refusal told by `tag` about `subject` (a path, an address, an id, written as
/// a JSON string); `why` is its cause.
fn refused(tag: &str, subject: &str, why: impl std::fmt::Display) -> anyhow::Error {
    anyhow::Error::msg(why.to_string()).context(with_path(tag, subject))
}

/// `e` as the error of a step on session `session` (empty for none).
fn told(e: LinkError, session: &str) -> anyhow::Error {
    let why = e.to_string();
    match e {
        LinkError::Cancelled => refused_alone(CANCELLED_TAG, why),
        LinkError::WrongCode { .. } => refused_alone(WRONG_CODE_TAG, why),
        LinkError::SessionClosed => refused_alone(SESSION_CLOSED_TAG, why),
        LinkError::TooManyAttempts => refused_alone(TOO_MANY_ATTEMPTS_TAG, why),
        LinkError::TooManyConnections => refused_alone(TOO_MANY_CONNECTIONS_TAG, why),
        LinkError::HandshakeRefused { .. } => refused_alone(HANDSHAKE_REFUSED_TAG, why),
        LinkError::Expired => refused_alone(EXPIRED_TAG, why),
        LinkError::Unreachable {
            ref address,
            ref source,
        } => {
            let cause = match source {
                Some(s) => format!("{why} ({s})"),
                None => why.clone(),
            };
            refused(UNREACHABLE_TAG, address, cause)
        }
        LinkError::TimedOut { .. } => refused_alone(TIMED_OUT_TAG, why),
        LinkError::PeerGone | LinkError::ConnectionLost => refused_alone(PEER_GONE_TAG, why),
        LinkError::FrameTooLarge { .. } => refused_alone(FRAME_TOO_LARGE_TAG, why),
        LinkError::TransferDamaged { .. } => refused_alone(TRANSFER_DAMAGED_TAG, why),
        LinkError::UnexpectedMessage { .. } => refused_alone(UNEXPECTED_MESSAGE_TAG, why),
        // The copy left whole: something was done that a cancel does not undo.
        LinkError::ReceiptUnconfirmed { .. } => {
            past_no_return(refused_alone(RECEIPT_UNCONFIRMED_TAG, why))
        }
        LinkError::NotPrivate { ref address } => refused(NOT_PRIVATE_TAG, address, why),
        LinkError::NoPrivateAddress => refused_alone(NO_PRIVATE_ADDRESS_TAG, why),
        LinkError::NotAnAddress { ref text, .. } => refused(NOT_AN_ADDRESS_TAG, text, why),
        LinkError::NoAllowedAddress { .. } => refused_alone(NO_ALLOWED_ADDRESS_TAG, why),
        LinkError::NotACode { .. } => refused_alone(NOT_A_CODE_TAG, why),
        LinkError::OtherVersion => refused_alone(OTHER_VERSION_TAG, why),
        LinkError::CopyTooLarge { .. } | LinkError::CopyRefusedTooLarge { .. } => {
            refused_alone(COPY_TOO_LARGE_TAG, why)
        }
        LinkError::PeerDeclined => refused_alone(PEER_DECLINED_TAG, why),
        LinkError::PeerUnanswered => refused_alone(UNANSWERED_TAG, why),
        LinkError::StateUnreadable { ref path, .. } => {
            refused(STATE_UNREADABLE_TAG, &path.to_string_lossy(), why)
        }
        LinkError::WrongStep { .. } => refused(WRONG_STEP_TAG, session, why),
        LinkError::NotConfirmed => refused(NOT_CONFIRMED_TAG, session, why),
        LinkError::Random(_)
        | LinkError::Noise(_)
        | LinkError::Io { .. }
        | LinkError::NotJudged => {
            refused_alone(LOCAL_ERROR_TAG, format!("{:#}", anyhow::Error::new(e)))
        }
    }
}

fn no_place(field: &str) -> anyhow::Error {
    refused(
        NO_PLACE_TAG,
        field,
        format!("no {field} was given, or it is not a folder"),
    )
}

/// `path` as a folder that must be given and be there.
fn folder(path: &str, field: &str) -> Result<PathBuf> {
    if path.trim().is_empty() || !Path::new(path).is_dir() {
        return Err(no_place(field));
    }
    Ok(PathBuf::from(path))
}

/// `path` as the state folder: it must be given; it is made when it is not there.
fn state_folder(path: &str) -> Result<PathBuf> {
    if path.trim().is_empty() {
        return Err(no_place("state_dir"));
    }
    Ok(PathBuf::from(path))
}

// ── the sessions of this process ─────────────────────────────────────────────

/// What a test sets a session up with: where it may listen and connect, and the
/// clock its limits are read on.
///
/// The use cases always run on the program's: private local-network addresses and
/// the system's clock. This seam exists only in test builds (`#[cfg(test)]`, or the
/// `test-support` feature, which only this crate's own tests turn on): a test passes
/// loopback, so host and guest run on one computer, and a clock it moves
/// ([`prepare_with`], [`join_with`]). The address filter itself is
/// `device_link::address::is_private_lan`, tested there.
#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Debug)]
pub struct Setup {
    pub policy: AddressPolicy,
    pub clock: Arc<dyn Clock>,
}

/// How long a session that ended on its own stays listed (a host's from when it was
/// first seen ended, a guest's from its end), so that a step asked of it says why
/// it ended. It holds no socket, no thread and no code by then.
const ENDED_KEPT: Duration = Duration::from_secs(60);

struct Open {
    session: HostSession,
    state_dir: PathBuf,
    /// The guest, once await_peer has named it: the only guest serve takes.
    peer: Mutex<Option<Awaited>>,
    /// When this process first saw the session ended (system time).
    ended_seen: Mutex<Option<std::time::Instant>>,
    /// The scratch folder serve was given: where reply takes its copy.
    scratch: Mutex<Option<PathBuf>>,
    /// The project of the guest's copy, from its offer: what a result must be of.
    guest_project: Mutex<Option<String>>,
}

/// The guest await_peer named.
#[derive(Clone)]
struct Awaited {
    key: String,
    known: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The sessions of this process, those that ended more than [`ENDED_KEPT`] ago
/// let go.
fn sessions() -> MutexGuard<'static, HashMap<String, Arc<Open>>> {
    static SESSIONS: OnceLock<Mutex<HashMap<String, Arc<Open>>>> = OnceLock::new();
    let mut open = lock(SESSIONS.get_or_init(|| Mutex::new(HashMap::new())));
    let now = std::time::Instant::now();
    open.retain(|_, o| {
        if !matches!(o.session.stage(), HostStage::Ended(_)) {
            return true;
        }
        let mut seen = lock(&o.ended_seen);
        let since = *seen.get_or_insert(now);
        now.duration_since(since) < ENDED_KEPT
    });
    open
}

fn open_session(id: &str) -> Result<Arc<Open>> {
    sessions().get(id).cloned().ok_or_else(|| {
        refused(
            NO_SESSION_TAG,
            id,
            "no session of that id is open in this program",
        )
    })
}

/// The ids of the sessions this process holds, ended a moment ago or not: what a
/// caller that must leave nothing open looks at.
pub fn open_session_ids() -> Vec<String> {
    let mut ids: Vec<String> = sessions().keys().cloned().collect();
    ids.extend(guests().keys().cloned());
    ids
}

// ── the host ─────────────────────────────────────────────────────────────────

/// Open a session (prepare_link).
pub fn prepare(dto: &PrepareLinkDto) -> Result<PreparedLinkDto> {
    prepare_on(dto, AddressPolicy::PrivateLan, Arc::new(SystemClock))
}

/// [`prepare`] on `setup` (see [`Setup`]). Test builds only.
#[cfg(any(test, feature = "test-support"))]
pub fn prepare_with(dto: &PrepareLinkDto, setup: &Setup) -> Result<PreparedLinkDto> {
    prepare_on(dto, setup.policy, setup.clock.clone())
}

fn prepare_on(
    dto: &PrepareLinkDto,
    policy: AddressPolicy,
    clock: Arc<dyn Clock>,
) -> Result<PreparedLinkDto> {
    let state_dir = state_folder(&dto.state_dir)?;
    // Read before anything is opened: a list that does not read opens nothing.
    let allowed = if dto.allowed_addresses.is_empty() {
        None
    } else {
        Some(
            device_link::address::parse_allowed(policy, &dto.allowed_addresses)
                .map_err(|e| told(e, ""))?,
        )
    };
    {
        let mut open = sessions();
        // A session that ended (its time, its attempts) holds nothing open any
        // more; it is let go here.
        open.retain(|_, o| !matches!(o.session.stage(), HostStage::Ended(_)));
        if let Some(id) = open.keys().next() {
            return Err(refused(
                BUSY_TAG,
                id,
                "another session is open: close it first",
            ));
        }
    }
    let keys = DeviceKeys::load_or_create(&state_dir).map_err(|e| told(e, ""))?;
    let mut config = HostConfig::new(&dto.label, keys, policy, clock);
    config.allowed = allowed;
    #[cfg(any(test, feature = "test-support"))]
    if let Some(version) = *lock(host_version()) {
        config.version = version;
    }
    let session = HostSession::open(config).map_err(|e| told(e, ""))?;
    let id = format!("link-{}", uuid::Uuid::new_v4().simple());
    let qr = session.qr().clone();
    let prepared = PreparedLinkDto {
        session_id: id.clone(),
        payload: session.payload().as_str().to_string(),
        qr_width: qr.width as u64,
        qr_modules: qr.modules,
        typed_code: session.typed_code().as_str().to_string(),
        addresses: session.addresses().iter().map(|a| a.to_string()).collect(),
        port: u64::from(session.port()),
    };
    let mut open = sessions();
    if let Some(other) = open.keys().next() {
        // Another caller opened one meanwhile: this one is closed again.
        let other = other.clone();
        drop(open);
        session.close();
        return Err(refused(
            BUSY_TAG,
            &other,
            "another session is open: close it first",
        ));
    }
    open.insert(
        id,
        Arc::new(Open {
            session,
            state_dir,
            peer: Mutex::new(None),
            ended_seen: Mutex::new(None),
            scratch: Mutex::new(None),
            guest_project: Mutex::new(None),
        }),
    );
    Ok(prepared)
}

/// Wait for the guest (await_link_peer). The guest named here is the only one
/// serve takes, and only under this key.
pub fn await_peer(
    dto: &AwaitLinkPeerDto,
    progress: Progress<'_>,
    cancel: &AtomicBool,
) -> Result<LinkPeerDto> {
    let open = open_session(&dto.session_id)?;
    report(progress, 10.0, PHASE_WAITING);
    let peer = open
        .session
        .wait_for_peer(cancel, &|| report(progress, 20.0, PHASE_PEER_DECIDING))
        .map_err(|e| told(e, &dto.session_id))?;
    let key = peer.key_hex();
    let known = device_link::state::known(&open.state_dir, &key).map_err(|e| told(e, ""))?;
    *lock(&open.peer) = Some(Awaited {
        key: key.clone(),
        known: known.is_some(),
    });
    live_begin(&open.state_dir, &key);
    Ok(LinkPeerDto {
        peer_label: peer.label,
        peer_known: known.is_some(),
        peer_known_as: known.map(|k| k.label).unwrap_or_default(),
        peer_key: key,
    })
}

/// A private copy of a file this side offers, made once in the scratch folder and
/// used for everything after: what it is, the comparison, the bytes sent. The
/// writer may go on working and saving meanwhile; what was compared is what is
/// sent. Removed when dropped.
///
/// A private copy rather than one open handle: the comparison reads a path
/// (`copy_management::copies::compare`, `skrib_format::read_bundle`), so the bytes
/// must sit at a path nobody else writes. A megabyte manuscript is copied in a
/// moment.
#[derive(Debug)]
struct Snapshot {
    path: PathBuf,
    facts: CopyFacts,
}

impl Snapshot {
    fn path_str(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        discard(&self.path);
    }
}

/// The snapshot of the single-file project at `source`, in `scratch`.
fn snapshot(source: &str, scratch: &Path, cancel: &AtomicBool) -> Result<Snapshot> {
    snapshot_with(source, scratch, cancel, &|_| {})
}

/// [`snapshot`] for a step of the host's ([`serve`], [`reply`]): a cancel while
/// the copy is taken ends the session, as a cancel later in the step does. The
/// guest that waits for the writer is told no, and one that waits for a reply,
/// goodbye. Any other failure leaves the session as it was.
fn snapshot_or_end(
    open: &Open,
    source: &str,
    scratch: &Path,
    cancel: &AtomicBool,
) -> Result<Snapshot> {
    snapshot(source, scratch, cancel).inspect_err(|e| {
        if common::refusal_tags::opens(&e.to_string(), CANCELLED_TAG) {
            open.session.close();
            if let Some(awaited) = lock(&open.peer).as_ref() {
                live_end(&open.state_dir, &awaited.key);
            }
        }
    })
}

/// How far a private copy has come ([`snapshot_with`]).
enum Copying {
    /// A block of it is written.
    Block,
    /// All of it is, and the source is not looked at again yet.
    Whole,
}

/// [`snapshot`], calling `at` as the copy goes. For tests, which change the source
/// or cancel there.
fn snapshot_with(
    source: &str,
    scratch: &Path,
    cancel: &AtomicBool,
    at: &dyn Fn(Copying),
) -> Result<Snapshot> {
    let cancelled = || cancel.load(std::sync::atomic::Ordering::Relaxed);
    let unreadable = |why: String| refused(COPY_UNREADABLE_TAG, source, why);
    match skrib_format::detect_shape(source) {
        Ok(SkribShape::ZipFile) => {}
        Ok(_) => return Err(unreadable("it is not a single-file project".into())),
        Err(e) => return Err(unreadable(format!("{e:#}"))),
    }
    let path = scratch.join(format!(".offered-{}.skrib", uuid::Uuid::new_v4().simple()));
    // Each failure is said of the path it happened on: reading the copy offered is
    // the copy's; making or writing the private copy is the scratch folder's.
    let scratch_failed = |what: &str, e: std::io::Error| {
        told(
            LinkError::Io {
                what: format!("{what} in the scratch folder '{}'", scratch.display()),
                source: e,
            },
            "",
        )
    };
    let mut from = std::fs::File::open(source).map_err(|e| unreadable(e.to_string()))?;
    let before = from.metadata().map_err(|e| unreadable(e.to_string()))?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut to = options
        .open(&path)
        .map_err(|e| scratch_failed("making a private copy", e))?;
    let mut size: u64 = 0;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        // A cancel stops a long copy too, the copy removed.
        if cancelled() {
            drop(to);
            discard(&path);
            return Err(told(LinkError::Cancelled, ""));
        }
        let n = match std::io::Read::read(&mut from, &mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                drop(to);
                discard(&path);
                return Err(unreadable(e.to_string()));
            }
        };
        if let Err(e) = std::io::Write::write_all(&mut to, &buf[..n]) {
            drop(to);
            discard(&path);
            return Err(scratch_failed("writing a private copy", e));
        }
        size += n as u64;
        at(Copying::Block);
    }
    if let Err(e) = to.sync_all() {
        drop(to);
        discard(&path);
        return Err(scratch_failed("writing a private copy", e));
    }
    drop(to);
    let snapshot_path = path.clone();
    let made = Snapshot {
        path,
        facts: CopyFacts {
            size: 0,
            state_fp: String::new(),
            unique_id: String::new(),
        },
    };
    at(Copying::Whole);
    // The file at the path must still be the one copied: same length, same time
    // of last change. One that changed is refused; the writer offers it again.
    let now = std::fs::metadata(source).map_err(|e| unreadable(e.to_string()))?;
    let changed = now.len() != before.len()
        || now.len() != size
        || now.modified().ok() != before.modified().ok();
    if changed {
        return Err(refused(
            COPY_CHANGED_TAG,
            source,
            "the copy changed while it was being taken: write it again and offer it again",
        ));
    }
    // Reading it unpacks it in this computer's scratch folder: a failure there is
    // this side's own (`[link-local-error]`, naming that folder), not the copy's.
    // A cancel stops the reading too, and one that came since the last block is seen
    // here at the latest.
    let read = skrib_format::read_bundle_until(&snapshot_path.to_string_lossy(), &cancelled);
    if cancelled() {
        return Err(told(LinkError::Cancelled, ""));
    }
    let bundle = match read {
        Ok(bundle) => bundle,
        Err(skrib_format::SkribFormatError::Unreadable(e))
            if copy_management::copies::is_scratch_failure(&e) =>
        {
            return Err(local_failure(e));
        }
        Err(e) => return Err(unreadable(e.to_string())),
    };
    let mut made = made;
    made.facts = CopyFacts {
        size,
        state_fp: lineage::state_fingerprint(&bundle),
        unique_id: bundle.manifest.work.unique_id.clone(),
    };
    Ok(made)
}

/// What this side made of a copy that came: how it stands to this side's own copy
/// (`None` for a side that has none), the comparison when one was made, and what
/// stopped the comparison if something did.
struct Judged {
    relation: WireRelation,
    compared: Option<CopyComparisonDto>,
    failed: Option<anyhow::Error>,
}

/// Judge the copy at `path` against `mine`: read it as any project from elsewhere,
/// and compare it with this side's copy. Done before the receipt is sent, so the
/// receipt says exactly what this side will do with it. `stop` ends it early (a
/// cancel, the session's end, the comparison's bound): what it found then is a
/// failure, never an answer about the copy.
fn judge_copy(mine: Option<&Snapshot>, path: &Path, stop: &AtomicBool) -> Judged {
    let stopped = || stop.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(any(test, feature = "test-support"))]
    {
        let hold = lock(while_judging()).clone();
        if let Some(hold) = hold {
            hold(&stopped);
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    if let Some(said) = *lock(judge_override()) {
        let relation = match said {
            ReceiptSays::Taken if mine.is_none() => WireRelation::None,
            ReceiptSays::Taken => WireRelation::OtherIsNewer,
            ReceiptSays::NothingNew => WireRelation::Identical,
            ReceiptSays::OtherProject => WireRelation::DifferentProject,
            ReceiptSays::Unreadable => WireRelation::OtherUnreadable,
            ReceiptSays::NeedsNewerVersion => WireRelation::OtherNeedsNewerVersion,
        };
        return Judged {
            relation,
            compared: None,
            failed: None,
        };
    }
    let answer = |relation| Judged {
        relation,
        compared: None,
        failed: None,
    };
    match mine {
        None => match skrib_format::read_bundle_until(&path.to_string_lossy(), &stopped) {
            Ok(_) => answer(WireRelation::None),
            Err(skrib_format::SkribFormatError::TooNew { .. }) => {
                answer(WireRelation::OtherNeedsNewerVersion)
            }
            Err(_) if stopped() => Judged {
                relation: WireRelation::OtherUnreadable,
                compared: None,
                failed: Some(anyhow::anyhow!("{CANCELLED_TAG}")),
            },
            Err(skrib_format::SkribFormatError::Unreadable(e))
                if copy_management::copies::is_scratch_failure(&e) =>
            {
                Judged {
                    relation: WireRelation::OtherUnreadable,
                    compared: None,
                    failed: Some(local_failure(e)),
                }
            }
            Err(e) => {
                eprintln!("skrib: a copy that came from another device does not read: {e}");
                answer(WireRelation::OtherUnreadable)
            }
        },
        Some(mine) => {
            // Stopped half way, the comparison says nothing about the copy, and no
            // receipt follows (`Channel::recv_file`).
            let quiet = |_: OperationProgress| {};
            match compare(&mine.path_str(), path, &quiet, stop) {
                Ok(compared) => Judged {
                    relation: wire_of(&compared.relation),
                    compared: Some(compared),
                    failed: None,
                },
                Err(e) => Judged {
                    relation: WireRelation::OtherUnreadable,
                    compared: None,
                    failed: Some(local_failure(e)),
                },
            }
        }
    }
}

/// An error of this side's own while it judged a copy, said as one: a failure of
/// the scratch folder is `[link-local-error]` naming the folder; any other is
/// kept as it was told.
fn local_failure(e: anyhow::Error) -> anyhow::Error {
    if copy_management::copies::is_scratch_failure(&e) {
        refused_alone(LOCAL_ERROR_TAG, format!("{e:#}"))
    } else {
        e
    }
}

/// What the receipt says for a copy that stands so to this side's.
fn receipt_of(relation: WireRelation) -> ReceiptSays {
    match relation {
        WireRelation::None
        | WireRelation::OtherIsNewer
        | WireRelation::BothChanged
        | WireRelation::NoCommonState => ReceiptSays::Taken,
        WireRelation::Identical | WireRelation::MineIsNewer => ReceiptSays::NothingNew,
        WireRelation::DifferentProject => ReceiptSays::OtherProject,
        WireRelation::OtherUnreadable => ReceiptSays::Unreadable,
        WireRelation::OtherNeedsNewerVersion => ReceiptSays::NeedsNewerVersion,
    }
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// Remove a file of this side's that is not handed over.
fn discard(path: &Path) {
    if let Err(e) = std::fs::remove_file(path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!(
            "skrib: a copy of an exchange could not be removed from '{}': {e}",
            path.display()
        );
    }
}

// ── the devices of exchanges under way ───────────────────────────────────────

/// The devices an exchange under way in this process is with, by state folder and
/// key, and whether the writer forgot one meanwhile: a device forgotten during
/// its exchange stays forgotten (the exchange does not record it again).
fn live() -> MutexGuard<'static, HashMap<(PathBuf, String), bool>> {
    static LIVE: OnceLock<Mutex<HashMap<(PathBuf, String), bool>>> = OnceLock::new();
    lock(LIVE.get_or_init(|| Mutex::new(HashMap::new())))
}

fn live_begin(state_dir: &Path, key: &str) {
    live()
        .entry((state_dir.to_path_buf(), key.to_ascii_lowercase()))
        .or_insert(false);
}

fn live_end(state_dir: &Path, key: &str) {
    live().remove(&(state_dir.to_path_buf(), key.to_ascii_lowercase()));
}

/// Record the device of `key` as exchanged with, unless the writer forgot it during
/// this exchange.
///
/// One step: the list of exchanges under way stays locked from the look at the
/// flag to the end of the write, and [`forget_paired`] takes the same lock for its
/// flag and its write, so a forget that said `Forgotten` is never undone by a
/// write that had looked before it.
fn remember_unless_forgotten(state_dir: &Path, key: &str, label: &str) -> Result<()> {
    let live = live();
    let forgotten = live
        .get(&(state_dir.to_path_buf(), key.to_ascii_lowercase()))
        .copied()
        .unwrap_or(false);
    if forgotten {
        return Ok(());
    }
    run_while_remembering();
    device_link::state::remember(state_dir, key, label, &now()).map_err(|e| told(e, ""))?;
    drop(live);
    Ok(())
}

/// For tests: what runs inside [`remember_unless_forgotten`], between its look at
/// the flag and its write, the lock held.
#[cfg(any(test, feature = "test-support"))]
pub fn set_while_remembering(hook: Option<Hook>) {
    *lock(while_remembering()) = hook;
}

#[cfg(any(test, feature = "test-support"))]
fn while_remembering() -> &'static Mutex<Option<Hook>> {
    static HOOK: OnceLock<Mutex<Option<Hook>>> = OnceLock::new();
    HOOK.get_or_init(|| Mutex::new(None))
}

fn run_while_remembering() {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(hook) = lock(while_remembering()).as_ref() {
        hook(&|| false);
    }
}

// ── comparing ────────────────────────────────────────────────────────────────

/// The comparison of this side's copy (`mine`) with the one that came, on the
/// terms of compare_copies.
fn compare(
    mine: &str,
    other: &Path,
    progress: Progress<'_>,
    cancel: &AtomicBool,
) -> Result<CopyComparisonDto> {
    report(progress, 80.0, PHASE_COMPARING);
    let quiet = |_: OperationProgress| {};
    copy_management::copies::compare(
        &CompareCopiesDto {
            mine_path: mine.to_string(),
            other_path: other.to_string_lossy().into_owned(),
        },
        &quiet,
        cancel,
    )
    .map_err(|e| {
        if common::refusal_tags::opens(&e.to_string(), copy_management::copies::CANCELLED_TAG) {
            refused_alone(CANCELLED_TAG, "the step was cancelled")
        } else {
            e
        }
    })
}

fn wire_of(relation: &CopyRelation) -> WireRelation {
    match relation {
        CopyRelation::Identical => WireRelation::Identical,
        CopyRelation::OtherIsNewer => WireRelation::OtherIsNewer,
        CopyRelation::MineIsNewer => WireRelation::MineIsNewer,
        CopyRelation::BothChanged => WireRelation::BothChanged,
        CopyRelation::NoCommonState => WireRelation::NoCommonState,
        CopyRelation::DifferentProject => WireRelation::DifferentProject,
        CopyRelation::OtherUnreadable => WireRelation::OtherUnreadable,
        CopyRelation::OtherNeedsNewerVersion => WireRelation::OtherNeedsNewerVersion,
    }
}

fn link_relation(relation: WireRelation) -> LinkRelation {
    match relation {
        WireRelation::None => LinkRelation::None,
        WireRelation::Identical => LinkRelation::Identical,
        WireRelation::OtherIsNewer => LinkRelation::OtherIsNewer,
        WireRelation::MineIsNewer => LinkRelation::MineIsNewer,
        WireRelation::BothChanged => LinkRelation::BothChanged,
        WireRelation::NoCommonState => LinkRelation::NoCommonState,
        WireRelation::DifferentProject => LinkRelation::DifferentProject,
        WireRelation::OtherUnreadable => LinkRelation::OtherUnreadable,
        WireRelation::OtherNeedsNewerVersion => LinkRelation::OtherNeedsNewerVersion,
    }
}

fn join_relation(relation: WireRelation) -> JoinRelation {
    match relation {
        WireRelation::None => JoinRelation::None,
        WireRelation::Identical => JoinRelation::Identical,
        WireRelation::OtherIsNewer => JoinRelation::OtherIsNewer,
        WireRelation::MineIsNewer => JoinRelation::MineIsNewer,
        WireRelation::BothChanged => JoinRelation::BothChanged,
        WireRelation::NoCommonState => JoinRelation::NoCommonState,
        WireRelation::DifferentProject => JoinRelation::DifferentProject,
        WireRelation::OtherUnreadable => JoinRelation::OtherUnreadable,
        WireRelation::OtherNeedsNewerVersion => JoinRelation::OtherNeedsNewerVersion,
    }
}

/// How the two stand seen from the other side: newer and older change places.
fn mirrored(relation: WireRelation) -> WireRelation {
    match relation {
        WireRelation::OtherIsNewer => WireRelation::MineIsNewer,
        WireRelation::MineIsNewer => WireRelation::OtherIsNewer,
        other => other,
    }
}

/// Whether a copy that came is handed over, given how it stands to this side's
/// copy: only one a caller acts on (puts in place, merges, or takes as a first copy).
fn handed_over(relation: WireRelation) -> bool {
    matches!(
        relation,
        WireRelation::None
            | WireRelation::OtherIsNewer
            | WireRelation::BothChanged
            | WireRelation::NoCommonState
    )
}

/// The next message, which must be an offer.
fn recv_offer(
    channel: &mut Channel,
    cancel: &AtomicBool,
    waiting_for: &'static str,
) -> Result<Offer, LinkError> {
    match channel.recv(cancel, Wait::Idle, waiting_for)? {
        Message::Offer(offer) => Ok(offer),
        // The other side ended the exchange.
        Message::Bye => Err(LinkError::SessionClosed),
        other => Err(LinkError::UnexpectedMessage {
            expected: "an offer",
            got: other.name(),
        }),
    }
}

/// Receive the copy an offer announces into `dir`, judged against `mine` and
/// acknowledged with what was found.
///
/// The copy is handed back only once the receipt has left. A comparison that is
/// stopped (`cancel`, the session's end, its bound) or that fails on this side
/// sends no receipt and keeps nothing: the error is the link's, or this side's
/// own failure as the comparison told it. `link` tells a link error.
#[allow(clippy::too_many_arguments)]
fn recv_copy(
    channel: &mut Channel,
    facts: &CopyFacts,
    dir: &Path,
    mine: Option<&Snapshot>,
    progress: Progress<'_>,
    cancel: &AtomicBool,
    from: f32,
    to: f32,
    link: &dyn Fn(LinkError) -> anyhow::Error,
) -> Result<(device_link::ReceivedFile, Judged)> {
    let span = to - from;
    let judged: Mutex<Option<Judged>> = Mutex::new(None);
    let received = channel.recv_file(
        facts,
        dir,
        copy_limit(),
        cancel,
        &|done, total| {
            let part = if total == 0 {
                1.0
            } else {
                done as f32 / total as f32
            };
            if done >= total {
                // The bytes are in: the comparison comes next, before the receipt.
                report(progress, to, PHASE_COMPARING);
            } else {
                report(progress, from + span * part, PHASE_RECEIVING);
            }
        },
        &|path, stop| {
            let found = judge_copy(mine, path, stop);
            let says = match found.failed {
                Some(_) => None,
                None => Some(receipt_of(found.relation)),
            };
            *lock(&judged) = Some(found);
            says
        },
    );
    let found = judged.into_inner().unwrap_or_else(|e| e.into_inner());
    match received {
        Ok(received) => match found {
            Some(found) => Ok((received, found)),
            // A receipt left only for a copy judged.
            None => Err(link(LinkError::NotJudged)),
        },
        // This side's own failure, which no receipt told: said as it was.
        Err(LinkError::NotJudged) => match found.and_then(|f| f.failed) {
            Some(failed) => Err(failed),
            None => Err(link(LinkError::NotJudged)),
        },
        Err(e) => Err(link(e)),
    }
}

/// Send the copy `snapshot`, its offer first. What the other device made of it.
fn send_copy(
    channel: &mut Channel,
    snapshot: &Snapshot,
    progress: Progress<'_>,
    cancel: &AtomicBool,
    from: f32,
    to: f32,
) -> Result<ReceiptSays, LinkError> {
    channel.send(
        &Message::Offer(Offer {
            copy: Some(snapshot.facts.clone()),
        }),
        cancel,
    )?;
    let span = to - from;
    channel.send_file(
        &snapshot.path,
        snapshot.facts.size,
        cancel,
        &|done, total| {
            let part = if total == 0 {
                1.0
            } else {
                done as f32 / total as f32
            };
            report(progress, from + span * part, PHASE_SENDING);
        },
    )
}

/// For tests: what every receiver of a copy in this process makes of it, instead of
/// reading it (a build that cannot read what the other side wrote).
#[cfg(any(test, feature = "test-support"))]
pub fn set_judge_override(said: Option<ReceiptSays>) {
    *lock(judge_override()) = said;
}

#[cfg(any(test, feature = "test-support"))]
fn judge_override() -> &'static Mutex<Option<ReceiptSays>> {
    static SAID: OnceLock<Mutex<Option<ReceiptSays>>> = OnceLock::new();
    SAID.get_or_init(|| Mutex::new(None))
}

/// For tests: a step a test runs inside an exchange.
#[cfg(any(test, feature = "test-support"))]
///
/// It is handed a look at the guest's end of the wire, as the host has it: `true`
/// once the guest has gone or said something (`Channel::peer_left`), so a test
/// waits for that event rather than for time.
pub type Hook = Box<dyn Fn(&dyn Fn() -> bool) + Send + Sync>;

/// For tests: what runs on the host just before its verdict leaves, once the
/// guest's copy has come and been compared.
#[cfg(any(test, feature = "test-support"))]
pub fn set_before_verdict(hook: Option<Hook>) {
    *lock(before_verdict()) = hook;
}

#[cfg(any(test, feature = "test-support"))]
fn before_verdict() -> &'static Mutex<Option<Hook>> {
    static HOOK: OnceLock<Mutex<Option<Hook>>> = OnceLock::new();
    HOOK.get_or_init(|| Mutex::new(None))
}

/// For tests: what runs on the side that judges a copy, at the start of its
/// judging, before the copy is read. It is handed a look at the judging's stop
/// flag: `true` once the judging is stopped (a cancel, the session's end, its
/// bound), so a test holds the judging there for as long as it needs, and sees
/// it stopped as the judging would.
#[cfg(any(test, feature = "test-support"))]
pub fn set_while_judging(hook: Option<Hook>) {
    *lock(while_judging()) = hook.map(Arc::from);
}

/// A [`Hook`] the judging side runs without holding the lock it is kept under.
#[cfg(any(test, feature = "test-support"))]
type SharedHook = Arc<dyn Fn(&dyn Fn() -> bool) + Send + Sync>;

#[cfg(any(test, feature = "test-support"))]
fn while_judging() -> &'static Mutex<Option<SharedHook>> {
    static HOOK: OnceLock<Mutex<Option<SharedHook>>> = OnceLock::new();
    HOOK.get_or_init(|| Mutex::new(None))
}

fn run_before_verdict(peer_left: &dyn Fn() -> bool) {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(hook) = lock(before_verdict()).as_ref() {
        hook(peer_left);
    }
    #[cfg(not(any(test, feature = "test-support")))]
    let _ = peer_left;
}

/// The exchange, the host's side (serve_link).
pub fn serve(
    dto: &ServeLinkDto,
    progress: Progress<'_>,
    cancel: &AtomicBool,
) -> Result<LinkServedDto> {
    if dto.offered_path.trim().is_empty() {
        return Err(no_place("offered_path"));
    }
    let scratch = folder(&dto.scratch_dir, "scratch_dir")?;
    let open = open_session(&dto.session_id)?;
    // The guest is taken only under the key await_peer gave for it, in this
    // session: the writer was asked about that device, and no other.
    let awaited = lock(&open.peer).clone();
    let awaited = match awaited {
        Some(a) if a.key.eq_ignore_ascii_case(dto.peer_key.trim()) => a,
        Some(_) => {
            return Err(told(LinkError::NotConfirmed, &dto.session_id));
        }
        None => {
            return Err(match open.session.stage() {
                HostStage::Ended(reason) => told(reason.error(), &dto.session_id),
                HostStage::Listening => told(
                    LinkError::WrongStep {
                        why: "no guest has come yet",
                    },
                    &dto.session_id,
                ),
                _ => refused(
                    NOT_CONFIRMED_TAG,
                    &dto.session_id,
                    "the guest has not been named by await_link_peer, so the writer was not asked about it",
                ),
            });
        }
    };
    // What is offered is taken once, before the guest is: a copy that does not
    // read leaves the guest waiting for the writer, and the session as it was.
    let mine = snapshot_or_end(&open, &dto.offered_path, &scratch, cancel)?;
    let mut channel = open
        .session
        .take_confirmed(&awaited.key)
        .map_err(|e| told(e, &dto.session_id))?;
    *lock(&open.scratch) = Some(scratch.clone());
    let peer = channel.peer().clone();
    let mut served = LinkServedDto {
        peer_label: peer.label.clone(),
        peer_known: awaited.known,
        ..Default::default()
    };
    let result = exchange_as_host(
        dto,
        &open,
        &mut channel,
        &mine,
        &scratch,
        &mut served,
        progress,
        cancel,
    );
    live_end(&open.state_dir, &awaited.key);
    match result {
        Ok(Next::ReplyLater) => {
            if open.session.park(channel).is_err() {
                // The session ended between the verdict and the wait for the reply
                // (its limit, a close): the copy that came is the host's all the
                // same, and nothing more reaches the guest.
                served.outcome = ServeLinkOutcome::ReceivedPeerLeft;
            }
            Ok(served)
        }
        Ok(_) => {
            open.session.finish(Some(channel));
            Ok(served)
        }
        Err(e) => {
            open.session.finish(Some(channel));
            if !served.incoming_path.is_empty() {
                discard(Path::new(&served.incoming_path));
            }
            Err(e)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn exchange_as_host(
    dto: &ServeLinkDto,
    open: &Open,
    channel: &mut Channel,
    mine: &Snapshot,
    scratch: &Path,
    served: &mut LinkServedDto,
    progress: Progress<'_>,
    cancel: &AtomicBool,
) -> Result<Next> {
    let id = dto.session_id.as_str();
    let link = |e: LinkError| told(e, id);
    let peer = channel.peer().clone();
    report(progress, 5.0, PHASE_WAITING);
    channel
        .send(&Message::Decision(Decision::Accept), cancel)
        .map_err(link)?;
    let my_offer = Offer {
        copy: Some(mine.facts.clone()),
    };
    channel
        .send(&Message::Offer(my_offer.clone()), cancel)
        .map_err(link)?;
    // The guest said it is still there until it read the yes: what it said then
    // may come before its offer.
    let mut next = channel
        .recv(cancel, Wait::Idle, "the guest's offer")
        .map_err(link)?;
    while next == Message::Judging {
        next = channel
            .recv(cancel, Wait::Idle, "the guest's offer")
            .map_err(link)?;
    }
    let their_offer = match next {
        Message::Offer(offer) => offer,
        Message::Bye => {
            served.outcome = ServeLinkOutcome::PeerDeclined;
            return Ok(Next::Done);
        }
        other => {
            return Err(link(LinkError::UnexpectedMessage {
                expected: "an offer",
                got: other.name(),
            }));
        }
    };
    // The guest's offer answers the yes: the guest has it. Recorded now; the guest
    // records this host when the verdict that follows comes.
    remember_unless_forgotten(&open.state_dir, &peer.key_hex(), &peer.label)?;

    let mut received_whole = false;
    let relation = match &their_offer.copy {
        None => WireRelation::None,
        Some(theirs) if theirs.unique_id != mine.facts.unique_id => WireRelation::DifferentProject,
        Some(theirs) if theirs.state_fp == mine.facts.state_fp => WireRelation::Identical,
        Some(theirs) => {
            debug_assert!(device_link::message::guest_sends_copy(
                &my_offer,
                &their_offer
            ));
            let (incoming, judged) = recv_copy(
                channel,
                theirs,
                scratch,
                Some(mine),
                progress,
                cancel,
                10.0,
                60.0,
                &link,
            )?;
            served.incoming_path = incoming.path.to_string_lossy().into_owned();
            received_whole = true;
            if let Some(failed) = judged.failed {
                return Err(failed);
            }
            if let Some(compared) = &judged.compared {
                served.mine_fp = compared.mine_fp.clone();
                served.other_fp = compared.other_fp.clone();
            }
            // What the receipt told the guest is what the host goes by.
            judged.relation
        }
    };
    if let Some(theirs) = &their_offer.copy {
        *lock(&open.guest_project) = Some(theirs.unique_id.clone());
    }
    served.peer_copy_size = their_offer.copy.as_ref().map_or(0, |c| c.size);
    served.relation = link_relation(relation);
    if !handed_over(relation) && !served.incoming_path.is_empty() {
        discard(Path::new(&served.incoming_path));
        served.incoming_path.clear();
    }
    let next = match relation {
        WireRelation::None | WireRelation::MineIsNewer => Next::FileFollows,
        WireRelation::BothChanged | WireRelation::NoCommonState => Next::ReplyLater,
        WireRelation::Identical
        | WireRelation::OtherIsNewer
        | WireRelation::DifferentProject
        | WireRelation::OtherUnreadable
        | WireRelation::OtherNeedsNewerVersion => Next::Done,
    };
    served.outcome = match relation {
        WireRelation::Identical => ServeLinkOutcome::Identical,
        WireRelation::DifferentProject => ServeLinkOutcome::DifferentProject,
        WireRelation::None | WireRelation::MineIsNewer => ServeLinkOutcome::SentMine,
        WireRelation::OtherIsNewer | WireRelation::BothChanged | WireRelation::NoCommonState => {
            ServeLinkOutcome::Received
        }
        WireRelation::OtherUnreadable | WireRelation::OtherNeedsNewerVersion => {
            ServeLinkOutcome::ReceivedUnreadable
        }
    };
    run_before_verdict(&|| channel.peer_left());
    // The guest went away before the verdict reached it, whatever the two were: a
    // finished comparison ends truthfully, never as a bare error. A copy the host
    // received whole and can use stays the host's (the design's "the host still has
    // it, and the guest gets the result at the next exchange"); otherwise nothing is
    // kept, and the outcome says the guest left before it could be told.
    let keeps = received_whole && handed_over(relation);
    let left = |served: &mut LinkServedDto| {
        if keeps {
            served.outcome = ServeLinkOutcome::ReceivedPeerLeft;
        } else {
            served.outcome = ServeLinkOutcome::PeerLeft;
            if !served.incoming_path.is_empty() {
                discard(Path::new(&served.incoming_path));
                served.incoming_path.clear();
            }
        }
    };
    if channel.peer_left() {
        left(served);
        return Ok(Next::Done);
    }
    if let Err(e) = channel.send(&Message::Verdict(Verdict { relation, next }), cancel) {
        // The guest went away. Not when the host's own writer cancelled or closed
        // the session: that ends the exchange as an error.
        if matches!(e, LinkError::PeerGone | LinkError::TimedOut { .. }) {
            left(served);
            return Ok(Next::Done);
        }
        return Err(link(e));
    }
    if next == Next::FileFollows {
        let says = send_copy(channel, mine, progress, cancel, 60.0, 100.0).map_err(link)?;
        served.outcome = match says {
            ReceiptSays::Taken => ServeLinkOutcome::SentMine,
            ReceiptSays::NothingNew | ReceiptSays::OtherProject => ServeLinkOutcome::SentNotTaken,
            ReceiptSays::Unreadable | ReceiptSays::NeedsNewerVersion => {
                ServeLinkOutcome::SentUnreadable
            }
        };
    }
    Ok(next)
}

/// Send the guest the result of the merge, or nothing (reply_link).
pub fn reply(
    dto: &ReplyLinkDto,
    progress: Progress<'_>,
    cancel: &AtomicBool,
) -> Result<LinkRepliedDto> {
    let open = open_session(&dto.session_id)?;
    let scratch = lock(&open.scratch).clone();
    // What is sent is taken once, before the guest is, as for serve.
    let result = if dto.result_path.trim().is_empty() {
        None
    } else {
        let Some(scratch) = scratch else {
            return Err(told(
                LinkError::WrongStep {
                    why: "no guest waits for a reply",
                },
                &dto.session_id,
            ));
        };
        let taken = snapshot_or_end(&open, &dto.result_path, &scratch, cancel)?;
        // A result of another project than the guest's is refused here, before a
        // byte leaves: the host can tell that itself.
        let theirs = lock(&open.guest_project).clone();
        if theirs.as_deref() != Some(taken.facts.unique_id.as_str()) {
            return Err(refused(
                OTHER_PROJECT_TAG,
                &dto.result_path,
                "the result is a copy of another project than the guest's: it is not sent",
            ));
        }
        Some(taken)
    };
    let mut channel = open
        .session
        .take_parked()
        .map_err(|e| told(e, &dto.session_id))?;
    // The guest stopped waiting during the review: nothing is sent to nobody.
    if channel.peer_left() {
        open.session.finish(Some(channel));
        return Err(told(LinkError::PeerGone, &dto.session_id));
    }
    let sent = (|| -> Result<ReplyLinkOutcome, LinkError> {
        channel.send(
            &Message::Reply {
                has_result: result.is_some(),
            },
            cancel,
        )?;
        match &result {
            Some(snapshot) => {
                match send_copy(&mut channel, snapshot, progress, cancel, 5.0, 100.0)? {
                    ReceiptSays::Taken => Ok(ReplyLinkOutcome::Sent),
                    ReceiptSays::NothingNew | ReceiptSays::OtherProject => {
                        Ok(ReplyLinkOutcome::SentNotTaken)
                    }
                    ReceiptSays::Unreadable | ReceiptSays::NeedsNewerVersion => {
                        Ok(ReplyLinkOutcome::SentUnreadable)
                    }
                }
            }
            None => Ok(ReplyLinkOutcome::NothingSent),
        }
    })();
    open.session.finish(Some(channel));
    Ok(LinkRepliedDto {
        outcome: sent.map_err(|e| told(e, &dto.session_id))?,
    })
}

/// End a session (close_link).
pub fn close(dto: &CloseLinkDto) -> Result<LinkClosedDto> {
    let open = sessions().remove(&dto.session_id);
    let outcome = match open {
        Some(open) => {
            let was_open = !matches!(open.session.stage(), HostStage::Ended(_));
            open.session.close();
            if let Some(awaited) = lock(&open.peer).as_ref() {
                live_end(&open.state_dir, &awaited.key);
            }
            if was_open {
                CloseLinkOutcome::Closed
            } else {
                CloseLinkOutcome::NotOpen
            }
        }
        None => close_guest(&dto.session_id),
    };
    Ok(LinkClosedDto { outcome })
}

/// Close the guest's session `id`, if reach_link opened it and join_link did not
/// take it: the host is told this side declined.
fn close_guest(id: &str) -> CloseLinkOutcome {
    let guest = {
        let mut slots = guests();
        match slots.get(id) {
            Some(GuestSlot::Held(guest)) => {
                let guest = guest.clone();
                slots.remove(id);
                guest
            }
            // Being reached, or taken by join_link: that step owns it.
            Some(_) | None => return CloseLinkOutcome::NotOpen,
        }
    };
    guest.stop_watching();
    let taken = lock(&guest.channel).take();
    match taken {
        Some(channel) => {
            say_no(channel);
            CloseLinkOutcome::Closed
        }
        None => CloseLinkOutcome::NotOpen,
    }
}

// ── the guest ────────────────────────────────────────────────────────────────

/// A guest's session that reach_link opened and join_link has not taken: the
/// channel to the host, which waits for this side's answer, and what reach found.
struct Guest {
    /// The channel, until join_link or close_link takes it, or the watcher ends it.
    channel: Mutex<Option<Channel>>,
    state_dir: PathBuf,
    host: device_link::PeerIdentity,
    known: bool,
    /// Why the watcher ended it on its own: the time to answer ran out, or the host
    /// left; and when (system time). `None` while it waits.
    ended: Mutex<Option<(GuestEnd, std::time::Instant)>>,
    /// The session's clock, and when the host stops waiting for this side's answer.
    clock: Arc<dyn Clock>,
    until: std::time::Instant,
    /// Set to stop the watcher.
    stop: Arc<AtomicBool>,
    watcher: Mutex<Option<std::thread::JoinHandle<()>>>,
    /// The copy offered, taken before the host was reached.
    mine: Mutex<Option<Snapshot>>,
    /// The session's id, and what tells the caller the session ended on its own.
    id: String,
    told: EndTold,
}

/// What tells a caller that a guest's session it holds ended on its own: handed
/// the refusal's text, the tag followed by the session's id.
pub type EndTold = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GuestEnd {
    /// No answer was given within `device_link::GUEST_CONFIRM_LIMIT`.
    Unanswered,
    /// The host ended its session meanwhile.
    HostLeft,
    /// The host stopped saying it is still there: the connection was lost on the
    /// way.
    Lost,
}

impl GuestEnd {
    /// How the end is told to a caller that holds the session: the tag, then the
    /// session's id.
    fn said(self, id: &str) -> String {
        let tag = match self {
            GuestEnd::Unanswered => UNANSWERED_TAG,
            GuestEnd::HostLeft => SESSION_CLOSED_TAG,
            GuestEnd::Lost => PEER_GONE_TAG,
        };
        with_path(tag, id)
    }

    fn error(self) -> anyhow::Error {
        match self {
            GuestEnd::Unanswered => refused_alone(
                UNANSWERED_TAG,
                "this device's writer did not answer within the time the host waits: the host ended its session, and nothing was sent",
            ),
            GuestEnd::HostLeft => told(LinkError::SessionClosed, ""),
            GuestEnd::Lost => told(LinkError::ConnectionLost, ""),
        }
    }
}

impl Guest {
    /// How the host's leaving is said: past its limit for this side's answer, or
    /// within [`GUEST_GRACE`] of it, that is why (the host's limit runs from a
    /// moment a little earlier than this side's, and its goodbye takes a moment to
    /// come); before that, it closed its session.
    fn host_left(&self) -> GuestEnd {
        if self.clock.now() + GUEST_GRACE >= self.until {
            GuestEnd::Unanswered
        } else {
            GuestEnd::HostLeft
        }
    }

    /// Stop the watcher and wait for it: it holds no lock once it has.
    fn stop_watching(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(watcher) = lock(&self.watcher).take()
            && watcher.join().is_err()
        {
            eprintln!("skrib: the thread that watched a guest's session ended in a panic");
        }
    }
}

/// Where a guest's session of this process stands.
#[derive(Clone)]
enum GuestSlot {
    /// reach_link is reaching the host: the slot is taken from before the first
    /// connection, so a second reach finds it busy.
    Reaching,
    /// Reached; the writer decides (or the session ended on its own, its channel
    /// gone).
    Held(Arc<Guest>),
    /// join_link runs the exchange.
    Joining,
}

impl GuestSlot {
    /// Whether it holds the one guest's session a process has at a time.
    fn busy(&self) -> bool {
        match self {
            GuestSlot::Reaching | GuestSlot::Joining => true,
            // Without waiting on the watcher, which may hold the channel for a look:
            // a channel in use is a session held.
            GuestSlot::Held(guest) => match guest.channel.try_lock() {
                Ok(channel) => channel.is_some(),
                Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner().is_some(),
                Err(std::sync::TryLockError::WouldBlock) => true,
            },
        }
    }

    /// Whether it ended on its own less than [`ENDED_KEPT`] ago.
    fn just_ended(&self) -> bool {
        matches!(self, GuestSlot::Held(guest)
            if lock(&guest.ended).is_some_and(|(_, at)| at.elapsed() < ENDED_KEPT))
    }
}

/// The guests' sessions of this process.
fn guests() -> MutexGuard<'static, HashMap<String, GuestSlot>> {
    static GUESTS: OnceLock<Mutex<HashMap<String, GuestSlot>>> = OnceLock::new();
    lock(GUESTS.get_or_init(|| Mutex::new(HashMap::new())))
}

/// A guest's slot that goes when dropped, unless kept: reach_link's until it
/// registers the session, join_link's until its exchange ends.
struct SlotTaken {
    id: String,
    keep: bool,
}

impl Drop for SlotTaken {
    fn drop(&mut self) {
        if !self.keep {
            guests().remove(&self.id);
        }
    }
}

/// For tests: guests' watchers make no look while this is set (what the host
/// sends then waits unread on the guest's side).
#[cfg(any(test, feature = "test-support"))]
pub static WATCHERS_PAUSED: AtomicBool = AtomicBool::new(false);

/// For tests: whether something the host said waits unread on the guest's session
/// `id` (the watchers paused, or it would be read).
#[cfg(any(test, feature = "test-support"))]
pub fn guest_has_unread(id: &str) -> bool {
    let guest = match guests().get(id) {
        Some(GuestSlot::Held(guest)) => guest.clone(),
        _ => return false,
    };
    lock(&guest.channel)
        .as_ref()
        .is_some_and(Channel::peer_left)
}

/// For tests: whether the guest's session `id` ended on its own (the host left,
/// its time ran out, the connection was lost) and is still held by its caller.
#[cfg(any(test, feature = "test-support"))]
pub fn guest_ended_on_its_own(id: &str) -> bool {
    matches!(guests().get(id), Some(GuestSlot::Held(guest)) if lock(&guest.ended).is_some())
}

/// For tests: what runs in join_link once it has taken the session's channel (its
/// watcher stopped), before anything is said on it.
#[cfg(any(test, feature = "test-support"))]
pub fn set_after_channel_taken(hook: Option<Box<dyn Fn() + Send + Sync>>) {
    *lock(after_channel_taken()) = hook;
}

#[cfg(any(test, feature = "test-support"))]
type Step = Box<dyn Fn() + Send + Sync>;

#[cfg(any(test, feature = "test-support"))]
fn after_channel_taken() -> &'static Mutex<Option<Step>> {
    static HOOK: OnceLock<Mutex<Option<Step>>> = OnceLock::new();
    HOOK.get_or_init(|| Mutex::new(None))
}

/// The name of the thread that watches a guest's session while its writer decides.
pub const GUEST_WATCH_THREAD: &str = "skrib-link-wait";

/// Open the host's session as the guest, and say who answered (reach_link).
/// `told` is called if the session ends on its own while the writer decides.
pub fn reach(
    dto: &ReachLinkDto,
    progress: Progress<'_>,
    cancel: &AtomicBool,
    told: EndTold,
) -> Result<LinkReachedDto> {
    reach_on(
        dto,
        AddressPolicy::PrivateLan,
        Arc::new(SystemClock),
        progress,
        cancel,
        told,
    )
}

/// [`reach`] on `setup` (see [`Setup`]). Test builds only.
#[cfg(any(test, feature = "test-support"))]
pub fn reach_with(
    dto: &ReachLinkDto,
    setup: &Setup,
    progress: Progress<'_>,
    cancel: &AtomicBool,
) -> Result<LinkReachedDto> {
    reach_told_with(dto, setup, progress, cancel, Arc::new(|_: &str| {}))
}

/// [`reach_with`], `told` called if the session ends on its own. Test builds only.
#[cfg(any(test, feature = "test-support"))]
pub fn reach_told_with(
    dto: &ReachLinkDto,
    setup: &Setup,
    progress: Progress<'_>,
    cancel: &AtomicBool,
    told: EndTold,
) -> Result<LinkReachedDto> {
    reach_on(
        dto,
        setup.policy,
        setup.clock.clone(),
        progress,
        cancel,
        told,
    )
}

fn reach_on(
    dto: &ReachLinkDto,
    policy: AddressPolicy,
    clock: Arc<dyn Clock>,
    progress: Progress<'_>,
    cancel: &AtomicBool,
    told_end: EndTold,
) -> Result<LinkReachedDto> {
    let state_dir = state_folder(&dto.state_dir)?;
    let scratch = folder(&dto.scratch_dir, "scratch_dir")?;
    let scanned = !dto.payload.trim().is_empty();
    let typed = !dto.address.trim().is_empty() || !dto.code.trim().is_empty();
    let target = match (scanned, typed) {
        (true, false) => JoinTarget::scanned(&dto.payload),
        (false, true) => JoinTarget::typed(&dto.address, &dto.code),
        _ => Err(LinkError::NotACode {
            why: "give the QR code's text, or an address and a code, not both",
        }),
    }
    .map_err(|e| told(e, ""))?;
    // One guest's session at a time, the slot taken in the same step as the look:
    // a second reach, or one beside a join, finds it busy. One that ended on its
    // own does not count, and stays for a while: a join asked of it is told why it
    // ended.
    let id = format!("link-{}", uuid::Uuid::new_v4().simple());
    let mut slot = {
        let mut held = guests();
        held.retain(|_, g| g.busy() || g.just_ended());
        if let Some((other, _)) = held.iter().find(|(_, g)| g.busy()) {
            return Err(refused(
                BUSY_TAG,
                other,
                "another session is open: close it first",
            ));
        }
        held.insert(id.clone(), GuestSlot::Reaching);
        SlotTaken {
            id: id.clone(),
            keep: false,
        }
    };
    // What is offered is taken once, now, before the host is reached: a copy that
    // does not read reaches nobody, and join_link has nothing left to do before its
    // yes but say it. Its price is one more copy of the project on disk and the
    // time to write it, for every reach, also one whose code is then refused or
    // whose writer then declines; it is removed with the session, and a cancel
    // stops the copying between two blocks.
    let mine = if dto.mine_path.trim().is_empty() {
        None
    } else {
        Some(snapshot(&dto.mine_path, &scratch, cancel)?)
    };
    let keys = DeviceKeys::load_or_create(&state_dir).map_err(|e| told(e, ""))?;
    report(progress, 2.0, PHASE_WAITING);
    let config = JoinConfig {
        target: &target,
        keys: &keys,
        label: &dto.label,
        policy,
        clock: clock.clone(),
    };
    #[cfg(any(test, feature = "test-support"))]
    let reached = match *lock(guest_version()) {
        Some(version) => device_link::join::join_speaking(&config, cancel, version),
        None => device_link::join(&config, cancel),
    };
    #[cfg(not(any(test, feature = "test-support")))]
    let reached = device_link::join(&config, cancel);
    let channel = reached.map_err(|e| told(e, ""))?;
    // Reached the host after all, cancelled meanwhile: the host is told no.
    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
        say_no(channel);
        return Err(told(LinkError::Cancelled, ""));
    }
    let host = channel.peer().clone();
    let key = host.key_hex();
    let known = match device_link::state::known(&state_dir, &key) {
        Ok(known) => known,
        Err(e) => {
            say_no(channel);
            return Err(told(e, ""));
        }
    };
    // Reached: the session is being registered.
    report(progress, 3.0, PHASE_WAITING);
    let until = clock.now() + device_link::GUEST_CONFIRM_LIMIT;
    let guest = Arc::new(Guest {
        channel: Mutex::new(Some(channel)),
        state_dir,
        host: host.clone(),
        known: known.is_some(),
        ended: Mutex::new(None),
        clock,
        until,
        stop: Arc::new(AtomicBool::new(false)),
        watcher: Mutex::new(None),
        mine: Mutex::new(mine),
        id: id.clone(),
        told: told_end,
    });
    let watched = guest.clone();
    let watcher = std::thread::Builder::new()
        .name(GUEST_WATCH_THREAD.into())
        .spawn(move || watch_guest(&watched));
    match watcher {
        Ok(handle) => *lock(&guest.watcher) = Some(handle),
        Err(e) => {
            if let Some(channel) = lock(&guest.channel).take() {
                say_no(channel);
            }
            return Err(told(
                LinkError::Io {
                    what: "starting the thread that watches the session".into(),
                    source: e,
                },
                "",
            ));
        }
    }
    guests().insert(id.clone(), GuestSlot::Held(guest.clone()));
    slot.keep = true;
    // Cancelled while the session was being registered: it is closed at once, the
    // host told no, so nothing is held for a caller that has gone.
    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
        close_guest(&id);
        return Err(told(LinkError::Cancelled, ""));
    }
    Ok(LinkReachedDto {
        session_id: id,
        peer_label: host.label,
        peer_known: known.is_some(),
        peer_known_as: known.map(|k| k.label).unwrap_or_default(),
        peer_key: key,
    })
}

/// Tell the host this side's writer does not go on, and end the channel.
fn say_no(mut channel: Channel) {
    let never = AtomicBool::new(false);
    if let Err(e) = channel.answer(false, &never) {
        eprintln!("skrib: telling the host no: {e}");
    }
    channel.finish();
}

/// How long after the host's limit for this side's answer the guest's own watcher
/// ends the session: the host, whose limit it is, ends first, and this side then
/// sees it go.
const GUEST_GRACE: Duration = Duration::from_secs(5);

/// How many looks [`host_gone`] makes at what waits, and the pause between two.
const GONE_LOOKS: u32 = 64;
const GONE_PAUSE: Duration = Duration::from_millis(5);

/// Whether the host is gone, by what waits on `channel` (a guest's, whose watcher
/// has stopped): its keep-alives are passed over, as the watcher passes them; its
/// goodbye, anything else, or the end of the connection means it left.
///
/// Something that waits and does not make a whole frame yet is given a moment to:
/// it may be the goodbye. At most [`GONE_LOOKS`] looks, [`GONE_PAUSE`] apart, about
/// a third of a second in all, whatever the host sends; what is left then is met by
/// the wait for the host's answer.
fn host_gone(channel: &mut Channel, guest: &Guest) -> Option<GuestEnd> {
    let never = AtomicBool::new(false);
    let mut keeping = device_link::KeepAlive::from(guest.clock.now());
    for _ in 0..GONE_LOOKS {
        match channel.keep_alive(&mut keeping, &never) {
            // Something more waits, or is still coming: looked at too.
            Ok(None) if channel.peer_left() => std::thread::sleep(GONE_PAUSE),
            Ok(None) => return None,
            Err(LinkError::ConnectionLost) => return Some(GuestEnd::Lost),
            Ok(Some(_)) | Err(_) => return Some(guest.host_left()),
        }
    }
    None
}

/// Watch a guest's session while its writer decides: it ends when the host leaves
/// (said as unanswered once the host's limit `until` has passed, as the session
/// ended otherwise), when the host stops saying it is still there, or at `until`
/// and [`GUEST_GRACE`] if the host is still silent; its channel closed with a
/// goodbye.
///
/// One look every `device_link::POLL`, of at most one frame, with the stop flag
/// and the limit looked at between two: a host that says it is still there without
/// pause holds neither the watcher nor whoever waits for it to stop.
fn watch_guest(guest: &Guest) {
    // The keep-alives fall due from the moment the host was reached.
    let mut keeping = device_link::KeepAlive::from(guest.until - device_link::GUEST_CONFIRM_LIMIT);
    loop {
        if guest.stop.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        {
            let mut held = lock(&guest.channel);
            let Some(channel) = held.as_mut() else {
                return;
            };
            // Both sides say every KEEPALIVE_EVERY that they are still there: the
            // host says nothing else before this side's answer but its goodbye.
            #[cfg(any(test, feature = "test-support"))]
            if WATCHERS_PAUSED.load(std::sync::atomic::Ordering::SeqCst) {
                drop(held);
                std::thread::sleep(device_link::POLL);
                continue;
            }
            // The stop flag is the look's cancel too, seen between its steps: a
            // frame begun is finished, so the channel join_link or close_link takes
            // over still says its yes or its no.
            let end = match channel.keep_alive(&mut keeping, &guest.stop) {
                // Stopped: join_link or close_link takes it from here.
                Err(LinkError::Cancelled) => return,
                Ok(None) if guest.clock.now() >= guest.until + GUEST_GRACE => {
                    Some(GuestEnd::Unanswered)
                }
                Ok(None) => None,
                Err(LinkError::ConnectionLost) => Some(GuestEnd::Lost),
                Ok(Some(_)) | Err(_) => Some(guest.host_left()),
            };
            if let Some(end) = end {
                *lock(&guest.ended) = Some((end, std::time::Instant::now()));
                // The copy offered will not be sent: not kept with the reason.
                lock(&guest.mine).take();
                // Ended outside the lock: the goodbye and the close take a moment.
                let channel = held.take();
                drop(held);
                if let Some(channel) = channel {
                    channel.finish();
                }
                // The caller holds a session that is no more: it is told why.
                (guest.told)(&end.said(&guest.id));
                return;
            }
        }
        std::thread::sleep(device_link::POLL);
    }
}

/// The exchange, the guest's side (join_link): the writer said yes to the host
/// reach_link named.
pub fn join(
    dto: &JoinLinkDto,
    progress: Progress<'_>,
    cancel: &AtomicBool,
) -> Result<LinkJoinedDto> {
    let scratch = folder(&dto.scratch_dir, "scratch_dir")?;
    // One step under the slots' lock: the session found held, the key the one
    // reached, and the slot marked as joining, so no reach finds it free meanwhile.
    let guest = {
        let mut slots = guests();
        let guest = match slots.get(&dto.session_id) {
            Some(GuestSlot::Held(guest)) => guest.clone(),
            _ => {
                return Err(refused(
                    NO_SESSION_TAG,
                    &dto.session_id,
                    "no session of that id is open in this program",
                ));
            }
        };
        // The yes counts only for the host the writer was told of, in this session.
        if !guest
            .host
            .key_hex()
            .eq_ignore_ascii_case(dto.peer_key.trim())
        {
            return Err(told(LinkError::NotConfirmed, &dto.session_id));
        }
        let ended = *lock(&guest.ended);
        if let Some((end, _)) = ended {
            slots.remove(&dto.session_id);
            return Err(end.error());
        }
        // The slot stays taken until the exchange ends: a reach beside it is busy.
        slots.insert(dto.session_id.clone(), GuestSlot::Joining);
        guest
    };
    let _slot = SlotTaken {
        id: dto.session_id.clone(),
        keep: false,
    };
    // The copy offered was taken by reach_link; the yes is the first thing said.
    let mine = lock(&guest.mine).take();
    guest.stop_watching();
    let taken = lock(&guest.channel).take();
    #[cfg(any(test, feature = "test-support"))]
    if let Some(hook) = lock(after_channel_taken()).as_ref() {
        hook();
    }
    let Some(mut channel) = taken else {
        let end = lock(&guest.ended).map_or(GuestEnd::HostLeft, |(end, _)| end);
        return Err(end.error());
    };
    // The host left before the watcher saw it: no yes is said to nobody. What
    // waits to be read is looked at as the watcher would, its keep-alives passed
    // over: only its goodbye, or its end, is the host gone.
    if let Some(end) = host_gone(&mut channel, &guest) {
        channel.finish();
        return Err(end.error());
    }
    let (yes_wait, review_wait) = match dto.wait_secs {
        0 => (DEFAULT_WAIT, DEFAULT_REVIEW_WAIT),
        secs => {
            let wait = Duration::from_secs(secs).min(device_link::REVIEW_LIMIT);
            (wait, wait)
        }
    };
    let host = guest.host.clone();
    let state_dir = guest.state_dir.clone();
    let mut joined = LinkJoinedDto {
        peer_label: host.label.clone(),
        peer_known: guest.known,
        peer_key: host.key_hex(),
        ..Default::default()
    };
    // A cancel before the yes left is a no: the host is told this side declined.
    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
        say_no(channel);
        return Err(told(LinkError::Cancelled, ""));
    }
    if let Err(e) = channel.answer(true, cancel) {
        channel.finish();
        return Err(told(e, ""));
    }
    live_begin(&state_dir, &host.key_hex());
    let mut sent_whole = false;
    let result = exchange_as_guest(
        &mut channel,
        mine.as_ref(),
        &scratch,
        &state_dir,
        (yes_wait, review_wait),
        &mut joined,
        &mut sent_whole,
        progress,
        cancel,
    );
    live_end(&state_dir, &host.key_hex());
    channel.finish();
    match result {
        Ok(()) => Ok(joined),
        Err(e) => {
            if !joined.incoming_path.is_empty() {
                discard(Path::new(&joined.incoming_path));
            }
            // This side's copy reached the host whole, and the host said so:
            // something was done that a cancel does not undo. A cancel after it
            // says so with its own tag; any other error is marked as coming after
            // that point.
            if sent_whole && common::refusal_tags::opens(&e.to_string(), CANCELLED_TAG) {
                return Err(past_no_return(refused_alone(
                    CANCELLED_AFTER_SENT_TAG,
                    "the exchange was cancelled after the host had received this device's copy whole and said it takes it",
                )));
            }
            Err(if sent_whole { past_no_return(e) } else { e })
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn exchange_as_guest(
    channel: &mut Channel,
    mine: Option<&Snapshot>,
    scratch: &Path,
    state_dir: &Path,
    (yes_wait, review_wait): (Duration, Duration),
    joined: &mut LinkJoinedDto,
    sent_whole: &mut bool,
    progress: Progress<'_>,
    cancel: &AtomicBool,
) -> Result<()> {
    let link = |e: LinkError| told(e, "");
    let host = channel.peer().clone();
    report(progress, 5.0, PHASE_WAITING);
    // The host's writer decides: both sides say they are still there meanwhile.
    let decision = channel
        .recv_keeping_alive(cancel, channel.deadline_in(yes_wait), "the host's answer")
        .map_err(link)?;
    match decision {
        Message::Decision(Decision::Accept) => {}
        Message::Decision(Decision::Decline) | Message::Bye => {
            joined.outcome = JoinLinkOutcome::Declined;
            return Ok(());
        }
        other => {
            return Err(link(LinkError::UnexpectedMessage {
                expected: "the host's answer",
                got: other.name(),
            }));
        }
    }
    let host_offer = recv_offer(channel, cancel, "the host's offer").map_err(link)?;
    joined.peer_copy_size = host_offer.copy.as_ref().map_or(0, |c| c.size);
    let my_offer = Offer {
        copy: mine.map(|m| m.facts.clone()),
    };
    channel
        .send(&Message::Offer(my_offer.clone()), cancel)
        .map_err(link)?;
    if device_link::message::guest_sends_copy(&host_offer, &my_offer)
        && let Some(mine) = mine
    {
        let says = channel
            .send_file(&mine.path, mine.facts.size, cancel, &|done, total| {
                let part = if total == 0 {
                    1.0
                } else {
                    done as f32 / total as f32
                };
                report(progress, 10.0 + 50.0 * part, PHASE_SENDING);
            })
            .map_err(link)?;
        // Only what the receipt established is claimed from here on: the host has
        // this copy whole and took it. A copy it said it does not take (it reads
        // nothing new there, it does not read) is not "there" for anything later.
        *sent_whole = says.kept();
    }
    report(progress, 60.0, PHASE_WAITING);
    let verdict = match channel
        .recv(
            cancel,
            Wait::Until(channel.deadline_in(review_wait)),
            "the host's verdict",
        )
        .map_err(link)?
    {
        Message::Verdict(v) => v,
        // The host ended the exchange before its verdict (its writer cancelled).
        Message::Bye => return Err(link(LinkError::SessionClosed)),
        other => {
            return Err(link(LinkError::UnexpectedMessage {
                expected: "a verdict",
                got: other.name(),
            }));
        }
    };
    // The host recorded this device as its offer came; its verdict is the first
    // thing it says after that. Recorded now, on the host's step: a break before it
    // leaves this side's list as it was, and the host's too when the host had not
    // got that far.
    remember_unless_forgotten(state_dir, &host.key_hex(), &host.label)?;
    // How the two stand seen from here, until a copy that comes says otherwise.
    let seen = mirrored(verdict.relation);
    joined.relation = join_relation(seen);
    match verdict.next {
        Next::Done => {
            joined.outcome = match seen {
                WireRelation::Identical => JoinLinkOutcome::Identical,
                WireRelation::DifferentProject => JoinLinkOutcome::DifferentProject,
                WireRelation::MineIsNewer => JoinLinkOutcome::SentMine,
                WireRelation::OtherUnreadable | WireRelation::OtherNeedsNewerVersion => {
                    JoinLinkOutcome::PeerCouldNotRead
                }
                _ => {
                    return Err(link(LinkError::UnexpectedMessage {
                        expected: "a verdict that ends the exchange",
                        got: "a verdict that leaves it open",
                    }));
                }
            };
            Ok(())
        }
        Next::FileFollows => take_copy(channel, mine, scratch, joined, progress, cancel),
        Next::ReplyLater => {
            report(progress, 65.0, PHASE_WAITING);
            match channel
                .recv(
                    cancel,
                    Wait::Until(channel.deadline_in(review_wait)),
                    "the result of the merge",
                )
                .map_err(link)?
            {
                Message::Reply { has_result: true } => {
                    take_copy(channel, mine, scratch, joined, progress, cancel)
                }
                // The host's writer decided to keep the two apart.
                Message::Reply { has_result: false } => {
                    joined.outcome = JoinLinkOutcome::NoResult;
                    Ok(())
                }
                // A goodbye is not a decision: the host closed the session, its
                // reply was cancelled, or the review ran out of time.
                Message::Bye => Err(refused_alone(
                    ENDED_WITHOUT_RESULT_TAG,
                    "the host ended the exchange before deciding on the merge; it had received this device's copy and said it takes it",
                )),
                other => Err(link(LinkError::UnexpectedMessage {
                    expected: "a reply",
                    got: other.name(),
                })),
            }
        }
    }
}

/// Take the copy the host sends now, and say how it stands to this side's.
fn take_copy(
    channel: &mut Channel,
    mine: Option<&Snapshot>,
    scratch: &Path,
    joined: &mut LinkJoinedDto,
    progress: Progress<'_>,
    cancel: &AtomicBool,
) -> Result<()> {
    let link = |e: LinkError| told(e, "");
    let offer = recv_offer(channel, cancel, "the host's copy").map_err(link)?;
    let Some(facts) = offer.copy else {
        return Err(link(LinkError::UnexpectedMessage {
            expected: "a copy",
            got: "an offer of none",
        }));
    };
    joined.peer_copy_size = facts.size;
    let (received, judged) = recv_copy(
        channel, &facts, scratch, mine, progress, cancel, 65.0, 95.0, &link,
    )?;
    let incoming = received.path;
    joined.incoming_path = incoming.to_string_lossy().into_owned();
    if let Some(failed) = judged.failed {
        return Err(failed);
    }
    if let Some(compared) = &judged.compared {
        joined.mine_fp = compared.mine_fp.clone();
        joined.other_fp = compared.other_fp.clone();
    }
    // What the receipt told the host is what this side goes by.
    let relation = judged.relation;
    joined.outcome = match receipt_of(relation) {
        ReceiptSays::Taken => JoinLinkOutcome::Received,
        ReceiptSays::NothingNew | ReceiptSays::OtherProject => JoinLinkOutcome::ReceivedNotTaken,
        ReceiptSays::Unreadable | ReceiptSays::NeedsNewerVersion => {
            JoinLinkOutcome::ReceivedUnreadable
        }
    };
    joined.relation = join_relation(relation);
    if !handed_over(relation) {
        discard(&incoming);
        joined.incoming_path.clear();
    }
    Ok(())
}

// ── the devices remembered ───────────────────────────────────────────────────

/// The devices remembered (list_paired_devices).
pub fn list_paired(dto: &ListPairedDevicesDto) -> Result<PairedDevicesDto> {
    let state_dir = state_folder(&dto.state_dir)?;
    let devices = device_link::state::paired_devices(&state_dir).map_err(|e| told(e, ""))?;
    let mut out = PairedDevicesDto::default();
    for d in devices {
        out.keys.push(d.key);
        out.labels.push(d.label);
        out.first_paired_at.push(d.first_paired_at);
        out.last_seen_at.push(d.last_seen_at);
    }
    Ok(out)
}

/// Forget a device (forget_paired_device).
pub fn forget_paired(dto: &ForgetPairedDeviceDto) -> Result<PairedDeviceForgottenDto> {
    let state_dir = state_folder(&dto.state_dir)?;
    let key = dto.key.trim().to_ascii_lowercase();
    // A device whose exchange is under way stays forgotten: that exchange does not
    // record it again. The flag and the write are one step under the same lock as
    // `remember_unless_forgotten`'s.
    let mut live = live();
    if let Some(forgotten) = live.get_mut(&(state_dir.clone(), key.clone())) {
        *forgotten = true;
    }
    let forgotten = device_link::state::forget(&state_dir, &key).map_err(|e| told(e, ""))?;
    drop(live);
    Ok(PairedDeviceForgottenDto {
        outcome: if forgotten {
            ForgetPairedDeviceOutcome::Forgotten
        } else {
            ForgetPairedDeviceOutcome::NotKnown
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::long_operation::is_past_no_return as is_past_no_return_err;

    /// Every tag is read back from its own refusal, and as no other.
    #[test]
    fn every_tag_is_read_back_from_its_own_refusal() {
        let subject = "/home/tav/a: [link-busy] b";
        for tag in TAGS {
            assert!(tag.starts_with("[link-") && tag.ends_with(']'), "{tag}");
            let said = refused(tag, subject, "why");
            for text in [said.to_string(), format!("{said:#}")] {
                for other in TAGS {
                    assert_eq!(
                        common::refusal_tags::path_after(&text, other).as_deref(),
                        (other == tag).then_some(subject),
                        "{tag} read as {other}"
                    );
                }
            }
            let alone = refused_alone(tag, "why");
            assert!(common::refusal_tags::opens(&alone.to_string(), tag));
        }
    }

    /// A time-out, an address that does not answer and a code refused are three
    /// tags: a caller can say "the network, or the permission" for the first two,
    /// and never "wrong code" for them.
    #[test]
    fn a_time_out_is_never_told_as_a_wrong_code() {
        let unreachable = told(
            LinkError::Unreachable {
                address: "192.168.1.20:41234".into(),
                source: Some(std::io::Error::from(std::io::ErrorKind::TimedOut)),
            },
            "",
        );
        assert_eq!(
            common::refusal_tags::path_after(&unreachable.to_string(), UNREACHABLE_TAG).as_deref(),
            Some("192.168.1.20:41234")
        );
        assert!(format!("{unreachable:#}").contains("permission"));
        let timed_out = told(LinkError::TimedOut { waiting_for: "x" }, "").to_string();
        let wrong = told(LinkError::WrongCode { said_last: false }, "").to_string();
        for text in [&unreachable.to_string(), &timed_out] {
            assert!(!common::refusal_tags::opens(text, WRONG_CODE_TAG), "{text}");
        }
        assert!(common::refusal_tags::opens(&timed_out, TIMED_OUT_TAG));
        assert!(common::refusal_tags::opens(&wrong, WRONG_CODE_TAG));
    }

    #[test]
    fn every_error_of_the_link_has_its_tag_or_says_what_failed() {
        let cases: Vec<(LinkError, Option<&str>)> = vec![
            (LinkError::Cancelled, Some(CANCELLED_TAG)),
            (LinkError::SessionClosed, Some(SESSION_CLOSED_TAG)),
            (LinkError::TooManyAttempts, Some(TOO_MANY_ATTEMPTS_TAG)),
            (LinkError::Expired, Some(EXPIRED_TAG)),
            (LinkError::PeerGone, Some(PEER_GONE_TAG)),
            (
                LinkError::FrameTooLarge { len: 1, limit: 0 },
                Some(FRAME_TOO_LARGE_TAG),
            ),
            (
                LinkError::TransferDamaged { why: "x".into() },
                Some(TRANSFER_DAMAGED_TAG),
            ),
            (
                LinkError::UnexpectedMessage {
                    expected: "a",
                    got: "b",
                },
                Some(UNEXPECTED_MESSAGE_TAG),
            ),
            (
                LinkError::NotPrivate {
                    address: "8.8.8.8".into(),
                },
                Some(NOT_PRIVATE_TAG),
            ),
            (LinkError::NoPrivateAddress, Some(NO_PRIVATE_ADDRESS_TAG)),
            (
                LinkError::NotAnAddress {
                    text: "0.0.0.0".into(),
                    why: "x",
                },
                Some(NOT_AN_ADDRESS_TAG),
            ),
            (
                LinkError::NoAllowedAddress { why: "x".into() },
                Some(NO_ALLOWED_ADDRESS_TAG),
            ),
            (LinkError::NotACode { why: "x" }, Some(NOT_A_CODE_TAG)),
            (LinkError::OtherVersion, Some(OTHER_VERSION_TAG)),
            (
                LinkError::CopyTooLarge { size: 2, limit: 1 },
                Some(COPY_TOO_LARGE_TAG),
            ),
            (
                LinkError::StateUnreadable {
                    path: "/s/device-key".into(),
                    why: "x".into(),
                },
                Some(STATE_UNREADABLE_TAG),
            ),
            (LinkError::WrongStep { why: "x" }, Some(WRONG_STEP_TAG)),
            (LinkError::NotConfirmed, Some(NOT_CONFIRMED_TAG)),
            (
                LinkError::ReceiptUnconfirmed {
                    cause: Box::new(LinkError::PeerGone),
                },
                Some(RECEIPT_UNCONFIRMED_TAG),
            ),
            (
                LinkError::TooManyConnections,
                Some(TOO_MANY_CONNECTIONS_TAG),
            ),
            (
                LinkError::HandshakeRefused { why: "x" },
                Some(HANDSHAKE_REFUSED_TAG),
            ),
            (LinkError::PeerDeclined, Some(PEER_DECLINED_TAG)),
            (LinkError::ConnectionLost, Some(PEER_GONE_TAG)),
            (LinkError::PeerUnanswered, Some(UNANSWERED_TAG)),
            (
                LinkError::CopyRefusedTooLarge { size: 2, limit: 1 },
                Some(COPY_TOO_LARGE_TAG),
            ),
            (LinkError::Noise("x".into()), Some(LOCAL_ERROR_TAG)),
            (LinkError::Random("x".into()), Some(LOCAL_ERROR_TAG)),
            (
                LinkError::Io {
                    what: "writing".into(),
                    source: std::io::Error::other("full"),
                },
                Some(LOCAL_ERROR_TAG),
            ),
        ];
        // A receipt that did not come follows a copy that went whole: past the
        // point a cancel undoes.
        assert!(is_past_no_return_err(&told(
            LinkError::ReceiptUnconfirmed {
                cause: Box::new(LinkError::Cancelled)
            },
            ""
        )));
        assert!(!is_past_no_return_err(&told(LinkError::Cancelled, "")));
        for (e, tag) in cases {
            let text = told(e, "link-1").to_string();
            match tag {
                Some(tag) => assert!(common::refusal_tags::opens(&text, tag), "{text}"),
                None => panic!("every error of the link has its tag: {text}"),
            }
        }
    }

    /// A copy that changes while it is taken is refused, tagged, with its path; the
    /// private copy made of it is removed.
    #[test]
    fn a_copy_changed_while_taken_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("offer.skrib");
        // Any zip reads as a project's shape; the change is seen before it is read.
        std::fs::write(&source, b"PK\x03\x04 not much").unwrap();
        let scratch = dir.path().join("scratch");
        std::fs::create_dir(&scratch).unwrap();
        let e = snapshot_with(
            &source.to_string_lossy(),
            &scratch,
            &AtomicBool::new(false),
            &|at| {
                if matches!(at, Copying::Whole) {
                    std::fs::write(&source, b"PK\x03\x04 a longer file now").unwrap();
                }
            },
        )
        .unwrap_err()
        .to_string();
        assert_eq!(
            common::refusal_tags::path_after(&e, COPY_CHANGED_TAG).as_deref(),
            Some(source.to_string_lossy().as_ref()),
            "{e}"
        );
        assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0);
    }

    /// The stop flag the channel hands the judging reaches the reading and the
    /// comparison: a judging stopped is a failure, never an answer about the copy,
    /// with this side's copy or without one. On a project that reads, so that only
    /// the stop can make it fail.
    #[test]
    fn a_judging_stopped_answers_nothing_about_the_copy() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../skrib_format/tests/fixtures/named-state.skrib");
        let dir = tempfile::tempdir().unwrap();
        let came = dir.path().join("came.skrib");
        std::fs::copy(&fixture, &came).unwrap();
        let mine = Snapshot {
            path: dir.path().join("mine.skrib"),
            facts: CopyFacts {
                size: 0,
                state_fp: String::new(),
                unique_id: String::new(),
            },
        };
        std::fs::copy(&fixture, &mine.path).unwrap();
        for with_mine in [false, true] {
            let mine = with_mine.then_some(&mine);
            // Not stopped, the copy is an answer.
            let found = judge_copy(mine, &came, &AtomicBool::new(false));
            assert!(
                found.failed.is_none(),
                "with mine {with_mine}: {:?}",
                found.failed
            );
            let expected = if with_mine {
                WireRelation::Identical
            } else {
                WireRelation::None
            };
            assert_eq!(found.relation, expected, "with mine {with_mine}");
            // Stopped, it is a failure.
            let found = judge_copy(mine, &came, &AtomicBool::new(true));
            let failed = found.failed.unwrap_or_else(|| {
                panic!("with mine {with_mine}: an answer, {:?}", found.relation)
            });
            assert!(
                common::refusal_tags::opens(&failed.to_string(), CANCELLED_TAG),
                "with mine {with_mine}: {failed:#}"
            );
        }
    }

    /// A cancel stops the private copy of the file offered between two blocks,
    /// and nothing of it is left in the scratch folder.
    #[test]
    fn a_cancel_stops_the_copy_being_taken() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("offer.skrib");
        std::fs::write(&source, b"PK\x03\x04 not much").unwrap();
        let scratch = dir.path().join("scratch");
        std::fs::create_dir(&scratch).unwrap();
        let e = snapshot(&source.to_string_lossy(), &scratch, &AtomicBool::new(true))
            .unwrap_err()
            .to_string();
        assert!(common::refusal_tags::opens(&e, CANCELLED_TAG), "{e}");
        assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0);
    }

    /// A cancel in the middle of a copy of several blocks stops it at the next one,
    /// and one that comes once every block is written is seen before the copy is
    /// taken as read; the file reads as a project, so only the cancel can stop it.
    /// Nothing is left in the scratch folder.
    #[test]
    fn a_cancel_is_seen_between_two_blocks_and_after_the_last() {
        let dir = tempfile::tempdir().unwrap();
        let scratch = dir.path().join("scratch");
        std::fs::create_dir(&scratch).unwrap();
        // Several blocks: only its first bytes say it is a zip.
        let long = dir.path().join("long.skrib");
        let mut bytes = b"PK\x03\x04".to_vec();
        bytes.resize(4 * 64 * 1024, 7);
        std::fs::write(&long, bytes).unwrap();
        let project = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../skrib_format/tests/fixtures/named-state.skrib");
        assert!(
            snapshot(
                &project.to_string_lossy(),
                &scratch,
                &AtomicBool::new(false)
            )
            .is_ok(),
            "it reads when nothing cancels"
        );
        for (source, whole) in [(&long, false), (&project, true)] {
            let cancel = AtomicBool::new(false);
            let blocks = std::cell::Cell::new(0);
            let e = snapshot_with(&source.to_string_lossy(), &scratch, &cancel, &|at| {
                let here = match at {
                    Copying::Block => {
                        blocks.set(blocks.get() + 1);
                        !whole && blocks.get() == 2
                    }
                    Copying::Whole => whole,
                };
                if here {
                    cancel.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            })
            .unwrap_err()
            .to_string();
            assert!(common::refusal_tags::opens(&e, CANCELLED_TAG), "{e}");
            if !whole {
                assert_eq!(blocks.get(), 2, "stopped at the next block");
            }
            assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0);
        }
    }

    /// The host's goodbye still on its way as the writer says yes (half of its frame
    /// has come) is waited for, and is the host gone.
    #[test]
    fn a_goodbye_still_coming_is_the_host_gone() {
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let dir = tempfile::tempdir().unwrap();
        let keys = DeviceKeys::load_or_create(dir.path()).unwrap();
        let host = HostSession::open(device_link::HostConfig::new(
            "the desk",
            DeviceKeys::generate().unwrap(),
            AddressPolicy::Loopback,
            clock.clone(),
        ))
        .unwrap();
        let mut reached = device_link::join(
            &JoinConfig {
                target: &JoinTarget::scanned(&host.payload()).unwrap(),
                keys: &keys,
                label: "the laptop",
                policy: AddressPolicy::Loopback,
                clock: clock.clone(),
            },
            &AtomicBool::new(false),
        )
        .unwrap();
        // The host's own end of the channel, in hand to say what a leaving host says.
        reached.answer(true, &AtomicBool::new(false)).unwrap();
        let peer = host.wait_for_peer(&AtomicBool::new(false), &|| {}).unwrap();
        let mut served = host.take_confirmed(&peer.key_hex()).unwrap();
        let guest = guest_of(None);
        std::thread::scope(|scope| {
            let (half, came) = std::sync::mpsc::channel();
            scope.spawn(move || {
                served
                    .send_in_two(&Message::Bye, &|| {
                        half.send(()).unwrap();
                        std::thread::sleep(Duration::from_millis(50));
                    })
                    .unwrap();
            });
            came.recv().unwrap();
            while !reached.peer_left() {
                std::thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(
                host_gone(&mut reached, &guest),
                Some(guest.host_left()),
                "the goodbye was not waited for"
            );
        });
    }

    /// A guest's session with no channel, that ended `ended`.
    fn guest_of(ended: Option<(GuestEnd, std::time::Instant)>) -> Arc<Guest> {
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        Arc::new(Guest {
            channel: Mutex::new(None),
            state_dir: PathBuf::new(),
            host: device_link::PeerIdentity {
                key: [7; 32],
                label: "the desk".into(),
            },
            known: false,
            ended: Mutex::new(ended),
            until: clock.now(),
            clock,
            stop: Arc::new(AtomicBool::new(false)),
            watcher: Mutex::new(None),
            mine: Mutex::new(None),
            id: "link-g".into(),
            told: Arc::new(|_: &str| {}),
        })
    }

    /// A session that ended on its own keeps its reason for a while, not for good.
    #[test]
    fn a_session_that_ended_is_let_go_in_the_end() {
        let now = std::time::Instant::now();
        assert!(GuestSlot::Held(guest_of(Some((GuestEnd::HostLeft, now)))).just_ended());
        if let Some(before) = now.checked_sub(ENDED_KEPT) {
            assert!(!GuestSlot::Held(guest_of(Some((GuestEnd::HostLeft, before)))).just_ended());
        }
        assert!(!GuestSlot::Held(guest_of(None)).just_ended());
        assert!(!GuestSlot::Joining.just_ended());
    }

    /// Whether a guest's session is held is answered without waiting on whoever
    /// holds its channel for a look: a channel in use is a session held.
    #[test]
    fn a_session_whose_channel_is_in_use_is_held_and_asking_does_not_wait() {
        let guest = guest_of(None);
        let slot = GuestSlot::Held(guest.clone());
        // Nobody looks, and it holds no channel: free.
        assert!(!slot.busy());
        let in_use = lock(&guest.channel);
        let asked = std::thread::spawn(move || slot.busy());
        let until = std::time::Instant::now() + Duration::from_secs(2);
        while !asked.is_finished() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        let answered = asked.is_finished();
        drop(in_use);
        let busy = asked.join().unwrap();
        assert!(answered, "asking waited for the channel");
        assert!(busy);
    }
}
