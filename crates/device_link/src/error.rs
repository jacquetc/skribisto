// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Why a step of a session did not go through.
//!
//! No text here ever holds a secret: not the payload, not the typed code, not a
//! key. A code that does not read is said not to read, never quoted.

use std::path::PathBuf;

/// Why a step of a session did not go through.
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    /// The caller asked the step to stop, and it did.
    #[error("the step was cancelled")]
    Cancelled,
    /// After this side had sent the message the code is proved by (the
    /// handshake's last), whatever answered at that address said it refused the code;
    /// `said_last` when it also said it takes no more attempts. Nothing more was
    /// established: the answer is not authenticated (nothing can be before the code
    /// is agreed), and on the typed path, or for a QR code whose secret a device has
    /// seen, a device that took the connection can send it. So it is worded as what
    /// the answer said, it proves neither that the code is wrong nor that the host's
    /// session closed, and nothing more is tried: trying again is the writer's call.
    #[error("whatever answered at that address said it refused the code{}; that answer is not authenticated, and does not prove the code wrong nor the host's session closed", if *said_last { ", and that it takes no more attempts" } else { "" })]
    WrongCode { said_last: bool },
    /// The device at an address did not complete the handshake before the code was
    /// even used: it is not a host showing this code, it answered as if it were
    /// another session, or what it said was changed on the way. Nothing here says the
    /// code was wrong, and the other addresses of the host are tried.
    #[error(
        "the device answering at that address is not a host showing this code, or its answer was changed on the way: {why}"
    )]
    HandshakeRefused { why: &'static str },
    /// The session is no longer open: closed by the caller, ended after its
    /// exchange or its time limit; or, seen from the guest, nothing listens at the
    /// address any more.
    #[error("the session is closed")]
    SessionClosed,
    /// Three attempts that did not complete the handshake closed the session.
    #[error("attempts that did not open the session closed it")]
    TooManyAttempts,
    /// So many connections came, of any kind, that the session ended.
    #[error("too many connections came to the session, and it ended")]
    TooManyConnections,
    /// No guest came while the session listened.
    #[error("no device came while the session was open")]
    Expired,
    /// No answer from the host at all: the local network (another network, a
    /// firewall, a network that keeps its devices apart), or this program's
    /// permission to use the local network. Never a wrong code: a wrong code is
    /// answered.
    #[error("no answer from {address}: the local network, or the permission to use it")]
    Unreachable {
        address: String,
        #[source]
        source: Option<std::io::Error>,
    },
    /// The other device stopped answering for longer than the step waits.
    #[error("the other device did not answer in time ({waiting_for})")]
    TimedOut { waiting_for: &'static str },
    /// The other device stopped saying it is still there while a writer decided:
    /// the connection was lost on the way (a network that dropped it, a device
    /// gone), not a writer that did not answer.
    #[error("the connection to the other device was lost: it stopped saying it is still there")]
    ConnectionLost,
    /// The connection ended without the other device saying goodbye.
    #[error("the other device went away")]
    PeerGone,
    /// A frame announced more bytes than any frame may hold. Nothing of it was
    /// read.
    #[error("a frame of {len} bytes, over the limit of {limit}")]
    FrameTooLarge { len: u64, limit: u64 },
    /// What came does not hold together: a frame that does not decrypt, a copy cut
    /// short or longer than announced, a digest that does not match.
    #[error("what came from the other device is damaged: {why}")]
    TransferDamaged { why: String },
    /// A copy was sent whole, and the other device's receipt of it did not come:
    /// it may or may not have arrived. `cause` says what came instead.
    #[error("the copy was sent, and its receipt did not come: {cause}")]
    ReceiptUnconfirmed { cause: Box<LinkError> },
    /// This side could not judge a copy it received whole (a failure of its own: its
    /// scratch folder, a comparison that broke); the caller knows why. No receipt
    /// was sent and the copy is not kept.
    #[error("this side could not judge the copy it received")]
    NotJudged,
    /// The other device sent something the exchange does not expect at that step.
    #[error("the other device sent {got} where {expected} was expected")]
    UnexpectedMessage {
        expected: &'static str,
        got: &'static str,
    },
    /// An address that is not on a private local network, where only such an
    /// address is taken.
    #[error("{address} is not an address on a private local network")]
    NotPrivate { address: String },
    /// This computer has no address on a private local network to listen on.
    #[error("this computer has no address on a private local network")]
    NoPrivateAddress,
    /// An address a caller named to listen on is not one address of a computer
    /// (`address::parse_allowed`): `text` is what was given.
    #[error("'{text}' is not an address to listen on: {why}")]
    NotAnAddress { text: String, why: &'static str },
    /// None of the addresses the caller allowed could be listened on: none is an
    /// address of this computer, or none could be bound.
    #[error("none of the addresses allowed can be listened on: {why}")]
    NoAllowedAddress { why: String },
    /// The other device's writer chose not to go on: nothing was sent either way.
    #[error("the other device declined: its writer chose not to send its copy")]
    PeerDeclined,
    /// The other device's writer did not say, within the time this side waits
    /// ([`crate::GUEST_CONFIRM_LIMIT`]), whether it goes on: the session ended,
    /// nothing sent either way.
    #[error("the other device's writer did not say in time whether it goes on")]
    PeerUnanswered,
    /// The other device refused, before a byte of it was sent, a copy over the size
    /// it takes.
    #[error(
        "the other device refused this copy of {size} bytes before any of it was sent: it takes at most {limit}"
    )]
    CopyRefusedTooLarge { size: u64, limit: u64 },
    /// A payload, a typed code or an address that does not read.
    #[error("not a code to open a session with: {why}")]
    NotACode { why: &'static str },
    /// The other device speaks another version of the exchange: both need the same
    /// version.
    #[error("the other device runs another version of the exchange; update both")]
    OtherVersion,
    /// A copy announced over the size this side takes (at most
    /// [`crate::MAX_COPY_BYTES`]): refused before a byte of it was sent.
    #[error("a copy of {size} bytes, over the limit of {limit}: refused before any of it was sent")]
    CopyTooLarge { size: u64, limit: u64 },
    /// This program's private state does not read: its key file is damaged.
    #[error("the private state at '{}' does not read: {why}", path.display())]
    StateUnreadable { path: PathBuf, why: String },
    /// The step asked for is not the one the session is at: an exchange before a
    /// guest came, a second exchange, a reply nobody waits for.
    #[error("the session is not at that step: {why}")]
    WrongStep { why: &'static str },
    /// The guest named is not the one that came.
    #[error("the device named is not the one that came")]
    NotConfirmed,
    /// The system gave no random bytes.
    #[error("no random bytes: {0}")]
    Random(String),
    /// The handshake's or the channel's cryptography refused a step for another
    /// reason than the code (a key of the wrong length, a message out of order).
    #[error("the secure channel refused a step: {0}")]
    Noise(String),
    /// A file or a socket of this computer failed.
    #[error("{what}: {source}")]
    Io {
        what: String,
        #[source]
        source: std::io::Error,
    },
}

impl LinkError {
    pub(crate) fn io(what: impl Into<String>, source: std::io::Error) -> Self {
        LinkError::Io {
            what: what.into(),
            source,
        }
    }

    pub(crate) fn damaged(why: impl Into<String>) -> Self {
        LinkError::TransferDamaged { why: why.into() }
    }
}

impl From<snow::Error> for LinkError {
    fn from(e: snow::Error) -> Self {
        // snow's errors name a stage or a pattern, never a key.
        LinkError::Noise(e.to_string())
    }
}
