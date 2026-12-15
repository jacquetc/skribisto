// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! One exchange of a project file with another device on the same local network,
//! with no server in between.
//!
//! The host (the side that listens) opens a [`HostSession`]: a listener on this
//! computer's private local-network addresses, on a port the system picks, and two
//! codes that open it, a 256-bit secret carried by a QR code ([`Payload`]) and a
//! twenty-character code to type ([`code::TypedCode`]). The guest ([`join`]) opens
//! the session with one of them. Both run the Noise handshake
//! `Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s` (through `snow`), whose prologue binds
//! what the guest knows of the session (the QR code's whole text, or the port the
//! code was typed for), whose third message carries the pre-shared key, and which
//! proves each side's static key ([`state::DeviceKeys`]). From then on every frame
//! is encrypted and authenticated ([`Channel`]).
//!
//! What a session does after the handshake is the caller's: it sends and receives
//! [`Message`]s and whole files ([`Channel::send_file`], [`Channel::recv_file`]).
//! The guest speaks first, with its writer's answer about the host it reached
//! ([`Message::Answer`], bound to the handshake); the host's session hands the guest
//! to its caller only after a yes, so nothing of either project moves before both
//! writers have said yes. Every copy is announced with its size, and its receiver
//! says whether it takes that size before a byte of it moves ([`Message::Take`]).
//!
//! # Versions
//!
//! The hello says the version of the exchange each side speaks (`handshake`,
//! version 2). A host refuses a hello of another version, and a guest told so
//! reports it ([`LinkError::OtherVersion`]); the host counts the attempt and tells its
//! caller ([`HostSession::wait_for_peer`]), and listens on. Nothing of either
//! project is sent to a device of another version.
//! A file is handed over only once every byte announced has come and the blake3 of
//! them all matches the trailer the sender sent.
//!
//! # Bounds
//!
//! Nothing listens before [`HostSession::open`]. Every limit is absolute, on a
//! [`Clock`] the caller may move, and looked at, with a cancel flag, at least every
//! [`POLL`], whatever a connection is doing meanwhile:
//!
//! - the listener ends after one guest, at [`HostSession::close`], [`LISTEN_FOR`]
//!   after it opened, after [`MAX_FAILED_ATTEMPTS`] failed attempts, or after
//!   [`MAX_CONNECTIONS`] connections of any kind;
//! - each attempt gets [`HANDSHAKE_LIMIT`] from the moment it is taken, all its
//!   messages together; up to [`MAX_ATTEMPTS_AT_ONCE`] run side by side, so a device
//!   that stalls does not keep the real guest waiting;
//! - a guest in is given [`GUEST_CONFIRM_LIMIT`] for its writer to say whether it
//!   goes on ([`Message::Answer`]); once it said yes, it waits at most
//!   [`CONFIRM_LIMIT`] for the host's writer; once that writer said yes, the
//!   exchange and the writer's review of a merge get [`REVIEW_LIMIT`];
//! - a frame must come whole within [`IDLE_LIMIT`] of its first byte, and a copy at
//!   [`MIN_TRANSFER_RATE`] at least, after [`IDLE_LIMIT`] to begin.
//!
//! No thread and no socket outlives its session.
//!
//! # Where it may listen and connect
//!
//! [`AddressPolicy::PrivateLan`] listens on, and connects to, private local-network
//! addresses only ([`address::is_private_lan`]), the program's real network
//! interfaces before virtual ones ([`address`]). Tests may also run both ends on
//! loopback, with a policy that exists only in test builds (`test-support`).
//!
//! # What the handshake shows before the code is proved
//!
//! The `XX` pattern sends each side's static public key, encrypted under keys the
//! pre-shared key does not enter yet: the host's to whoever connects, the guest's to
//! whoever answers as the host. Someone on the local network can therefore learn a
//! device's public key, and recognise that device later by it. It learns nothing
//! else, and cannot open the session. The labels are not among what it learns: the
//! host's travels after READY, the guest's in message 3, both under keys the code
//! entered. This is the price of `XX`
//! with the key in its last message, which is what lets a wrong code be told apart;
//! it is not hidden.
//!
//! # Secrets
//!
//! The secret, the typed code, the keys derived from them and this program's
//! private key are wiped from memory when dropped (`zeroize`), never written in an
//! error or a debug text, and compared only by the handshake. `snow` 0.10 does not
//! wipe its own state (the handshake's ephemeral keys, its copy of the pre-shared
//! key, the transport keys).

#![warn(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod address;
pub mod channel;
pub mod clock;
pub mod code;
mod error;
mod handshake;
pub mod host;
pub mod join;
pub mod message;
pub mod payload;
pub mod qr;
pub mod state;
mod wire;

#[cfg(test)]
mod protocol_tests;
#[cfg(test)]
mod test_support;

pub use address::AddressPolicy;
pub use channel::{Channel, KEEPALIVES_UNHEARD, KeepAlive, PeerIdentity, ReceivedFile};
pub use clock::{Clock, ManualClock, SystemClock};
pub use error::LinkError;
pub use handshake::VERSION;
pub use host::{EndReason, HostConfig, HostSession, HostStage};
pub use join::{JoinConfig, JoinTarget, join};
pub use message::{
    CopyFacts, Decision, Message, Next, Offer, ReceiptSays, Take, Verdict, WireRelation,
};
pub use payload::Payload;
pub use qr::QrMatrix;
pub use wire::{CHUNK_BYTES, MAX_FRAME_BYTES, POLL, Wait};

use std::time::Duration;

/// How long a session listens with no guest in, from its opening.
pub const LISTEN_FOR: Duration = Duration::from_secs(10 * 60);

/// How long the host waits for the guest's writer to say whether the guest goes on
/// with the host the handshake proved ([`Message::Answer`]), from the handshake's end,
/// before the session ends. The same as [`CONFIRM_LIMIT`], the host writer's own
/// time to answer: each writer is given as long to decide about the other.
pub const GUEST_CONFIRM_LIMIT: Duration = Duration::from_secs(10 * 60);

/// How long a guest that said yes waits for the host's writer's answer before the
/// session ends.
pub const CONFIRM_LIMIT: Duration = Duration::from_secs(10 * 60);

/// How long a session lives once the writer has said yes to its guest: the exchange
/// and the writer's review of a merge.
pub const REVIEW_LIMIT: Duration = Duration::from_secs(60 * 60);

/// The longest a guest's side of an exchange lives, from the moment it reaches the
/// host: the host's own limits one after the other ([`GUEST_CONFIRM_LIMIT`],
/// [`CONFIRM_LIMIT`], [`REVIEW_LIMIT`], 80 minutes in all), and the handshake's,
/// with room to spare.
pub const GUEST_LIMIT: Duration = Duration::from_secs(90 * 60);

/// How many attempts that do not complete the handshake close the session. An
/// attempt counts once the other device has sent a whole first frame, or has kept
/// the connection open past [`HANDSHAKE_LIMIT`]; a connection closed before either
/// (a port scan) does not, and is bounded by [`MAX_CONNECTIONS`] instead.
pub const MAX_FAILED_ATTEMPTS: u32 = 3;

/// How many connections, of any kind, a session takes before it ends: a flood of
/// connections that never become attempts still ends it.
pub const MAX_CONNECTIONS: u32 = 32;

/// How many attempts run side by side.
pub const MAX_ATTEMPTS_AT_ONCE: usize = 4;

/// How long one attempt may take, from the moment the host takes its connection to
/// the handshake's last message, all of them together.
pub const HANDSHAKE_LIMIT: Duration = Duration::from_secs(15);

/// How long a frame may wait for its first byte when nothing else bounds the wait,
/// and how long it may then take to come whole.
pub const IDLE_LIMIT: Duration = Duration::from_secs(30);

/// The least pace a copy is taken at: a copy of `n` bytes must come whole within
/// [`IDLE_LIMIT`] plus `n / MIN_TRANSFER_RATE` seconds. 64 KiB/s is far below any
/// local network (a megabyte manuscript is given 46 seconds); a device that sends
/// slower is cut, whatever it sends meanwhile.
pub const MIN_TRANSFER_RATE: u64 = 64 * 1024;

/// How long the guest tries to reach one address of the host.
pub const CONNECT_LIMIT: Duration = Duration::from_secs(10);

/// How long the receiver of a copy of `size` bytes may take to compare it with its
/// own before its receipt, counted from the copy's last byte: a minute, and a
/// second more for every 4 MiB (reading a project unpacks it; two are read). An
/// absolute bound the receiver keeps and the sender waits for (plus
/// [`IDLE_LIMIT`] for the receipt to travel): the two agree by construction. For
/// the largest copy taken (8 GiB) it is about 35 minutes, inside the review's 60.
pub fn judge_limit(size: u64) -> Duration {
    Duration::from_secs(60 + size / (4 << 20))
}

/// How often the receiver of a copy says it is still comparing it
/// ([`Message::Judging`]): well inside [`IDLE_LIMIT`], so a sender that hears
/// nothing for that long knows the receiver stopped answering.
pub const KEEPALIVE_EVERY: Duration = Duration::from_secs(10);

/// For tests: how many times a receiver said it is still comparing.
#[cfg(any(test, feature = "test-support"))]
pub static KEEPALIVES_SENT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The most characters kept of a device's label.
pub const MAX_LABEL_CHARS: usize = 64;

/// The largest copy taken from another device, the size a project archive may
/// unpack to (`skrib_format`'s archive limit).
pub const MAX_COPY_BYTES: u64 = 8 << 30;

/// `label` as it is sent and shown: control characters dropped, spaces at the
/// ends trimmed, at most [`MAX_LABEL_CHARS`] characters.
pub fn clean_label(label: &str) -> String {
    label
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_LABEL_CHARS)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// `n` random bytes from the system.
pub(crate) fn random_bytes<const N: usize>() -> Result<[u8; N], LinkError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| LinkError::Random(e.to_string()))?;
    Ok(bytes)
}

/// Lower-case hex of `bytes`.
pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    hex_into(&mut out, bytes);
    out
}

/// Append the lower-case hex of `bytes` to `out`, one character at a time: no
/// temporary holds any of it, so a secret written so is only where `out` is.
pub fn hex_into(out: &mut String, bytes: &[u8]) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    for b in bytes {
        out.push(DIGITS[usize::from(b >> 4)] as char);
        out.push(DIGITS[usize::from(b & 15)] as char);
    }
}

/// The bytes of lower-case or upper-case hex `text`, `None` when it is not hex.
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| {
            text.get(i..i + 2)
                .and_then(|b| u8::from_str_radix(b, 16).ok())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_is_cleaned_and_cut() {
        assert_eq!(clean_label("  the desk\u{7}\n "), "the desk");
        assert_eq!(
            clean_label(&"é".repeat(100)).chars().count(),
            MAX_LABEL_CHARS
        );
        assert_eq!(clean_label(""), "");
    }

    #[test]
    fn hex_reads_back() {
        let bytes = [0u8, 1, 0xab, 0xff];
        assert_eq!(hex(&bytes), "0001abff");
        assert_eq!(unhex("0001ABff"), Some(bytes.to_vec()));
        assert_eq!(unhex("0g"), None);
        assert_eq!(unhex("012"), None);
        assert_eq!(unhex("é1"), None);
    }
}
