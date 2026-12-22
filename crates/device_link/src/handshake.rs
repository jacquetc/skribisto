// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The handshake: `Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s`.
//!
//! Every frame of it is `[kind][body]`, at most [`MAX_HANDSHAKE_FRAME`] bytes:
//!
//! | # | direction | kind | body |
//! |---|---|---|---|
//! | 0 | guest → host | `HELLO` (0x10) | `SKLK`, version ([`VERSION`], 2), mode (1 QR code, 2 typed code) |
//! | 1 | guest → host | `NOISE` (0x11) | `-> e` |
//! | 2 | host → guest | `NOISE` | `<- e, ee, s, es`, empty payload |
//! | 3 | guest → host | `NOISE` | `-> s, se, psk`, payload: the guest's label |
//! | 4 | host → guest | `READY` (0x13) | the first transport message: [`READY`](crate::message) |
//! | 5 | host → guest | (transport) | `Message::Label`: the host's label |
//!
//! The host's label is not in message 2: message 2 is keyed by the two ephemeral
//! keys and the prologue only, and on the typed path the prologue is public, so
//! anyone who reaches the port could read it there. It travels instead as the
//! transport message right after READY, under keys the code entered: only a guest
//! that proved the code reads it, on both paths alike.
//!
//! After the handshake, the guest's first transport message is its writer's
//! answer about the host (`Message::Answer`), carrying the handshake's hash, which
//! both sides compute alike ([`snow::HandshakeState::get_handshake_hash`]).
//!
//! or, instead of 2 or 4, `REJECT` (0x12) with one byte: 1 the code was refused, 2
//! the code was refused and that was the last attempt taken, 3 another version, 4 the
//! first message does not read under this session's prologue (the guest shows
//! another session's code, or something was changed on the way).
//!
//! # What the guest concludes, and what it cannot know
//!
//! Nothing before message 3 involves the pre-shared key. Message 1 is keyed by the
//! prologue only, message 2 by the two ephemeral keys and the prologue. So a failure
//! before the guest has sent message 3 (a `REJECT` in place of message 2, a message
//! 2 that does not read, a connection cut) says nothing about the code: it is
//! [`LinkError::HandshakeRefused`] (or `OtherVersion`), never a wrong code, and the
//! guest goes on to the host's other addresses. A failure from message 3 on is about
//! the code, and the guest stops there: trying another address with the same wrong
//! code would use up the host's attempts.
//!
//! A `REJECT` is never authenticated, and cannot be: until message 3 is read, the
//! two sides share no key that proves the code. A device on the path can therefore
//! still:
//!
//! - forge a refusal in place of `READY`: the guest reports what that answer said
//!   ([`LinkError::WrongCode`], worded as "the other device answered that…"), never
//!   that the session is closed;
//! - forge anything before message 3, or cut the connection: the guest reports the
//!   handshake refused or the device gone, and tries the other addresses;
//! - deny service in any of these ways, as any device on the path can.
//!
//! It cannot make the guest send a byte of the project, nor learn the code.
//!
//! One case of the first point deserves its own words. Message 2 needs only the
//! ephemeral keys and the prologue, not the code. On the **typed** path the
//! prologue holds nothing but the hello and the port, both seen on the wire, so a
//! device that takes the guest's connection (on the path, or answering at the typed
//! address) can form a valid message 2 under its own key, read nothing of message 3,
//! and then refuse, or cut the connection. The guest has sent the message the code
//! is proved by, so it cannot tell that refusal from a host's true one; it reports
//! only what the answer said (never that the code is wrong for certain, never that
//! the session closed) and stops. The real host never saw the attempt: its session
//! is untouched and its attempts are unspent, so trying again (at the address the
//! host shows) is what the writer can do. On the **QR** path this cannot happen to a
//! device that has not seen the code: the prologue holds a value derived from the
//! 256-bit secret, so without it message 1 does not even read and no message 2 can
//! be formed, even when the rest of the payload (one address, no label) is all
//! known from the connection. The typed code is not bound so: a value derived from
//! it in the prologue would let anyone who only listened test guesses of it against
//! message 1, where now only a device that answers as the host can.
//!
//! The pre-shared key is the one of the mode the hello names (`code`). The prologue,
//! which both sides hash before the first message, is
//! `"skribisto-link/1\0"`, the hello's six bytes, then the binding's length (four bytes,
//! big-endian) and the binding: for the QR code, its text without the secret, a zero
//! byte and a value derived from the secret (`Payload::binding`); for the typed
//! code, `typed:<port>`. A hello or a QR code
//! altered on the way gives the two sides two prologues, and the handshake fails at
//! its first message, which the `e` of a pre-shared-key pattern already encrypts
//! (its empty payload carries a tag): the host answers it with refusal 4.
//!
//! The pre-shared key enters at message 3: the host can read that message only with
//! the right code, and a wrong code with a right prologue is known there. A device
//! that pretends to be the host learns nothing it can test a guess against without
//! the slow stretch of the typed code, or the 256 bits of the QR code's secret.

use crate::channel::{Channel, PeerIdentity};
use crate::code::Psk;
use crate::message::{Message, READY};
use crate::state::DeviceKeys;
use crate::wire::{Conn, MAX_HANDSHAKE_FRAME, Wait};
use crate::{GUEST_LIMIT, HANDSHAKE_LIMIT, IDLE_LIMIT, LinkError};
use std::sync::atomic::AtomicBool;

pub(crate) const PATTERN: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";

pub(crate) const HELLO: u8 = 0x10;
pub(crate) const NOISE: u8 = 0x11;
pub(crate) const REJECT: u8 = 0x12;
const READY_FRAME: u8 = 0x13;

const MAGIC: &[u8; 4] = b"SKLK";
/// The version of the exchange this build speaks, said in the hello and refused
/// there when the other side speaks another (`REJECT_OTHER_VERSION`), before the
/// session opens and so before any byte of a project. Version 2 is every message of
/// `crate::message` as it stands: version 1 with the guest's answer
/// (`Message::Answer`) first after the handshake, the receiver's word on a
/// copy's size (`Message::Take`) before any byte of it, the host's label as the
/// first transport message (`Message::Label`, message 2 empty), and both sides'
/// `Message::Judging` while a writer decides. Any later addition to the
/// wire (a message, a field, a value) must raise it. Version 1 was never released,
/// and version 2 was settled before any build of it was: no build speaks two
/// wires under one number, and a device of version 1 is refused as any other.
///
/// The refusal cannot be authenticated: the two sides share no key yet, and a
/// device of another version may not even speak this handshake. It says only "other
/// version", it is answered to the hello alone (the six bytes every version starts
/// with), and the host counts it as a failed attempt. The version is in the
/// prologue too (the hello is), so a hello whose version was changed on the way
/// opens nothing.
pub const VERSION: u8 = 2;

const REJECT_WRONG_CODE: u8 = 1;
const REJECT_WRONG_CODE_LAST: u8 = 2;
const REJECT_OTHER_VERSION: u8 = 3;
/// The guest's first message does not read under the prologue: it was written for
/// what another session shows, or something was changed on the way.
const REJECT_NOT_THE_SAME_CODE: u8 = 4;

/// The longest label payload of messages 2 and 3, in bytes.
const MAX_LABEL_BYTES: usize = 256;

pub(crate) fn params() -> Result<snow::params::NoiseParams, LinkError> {
    PATTERN
        .parse()
        .map_err(|e: snow::Error| LinkError::Noise(e.to_string()))
}

/// Which code the guest opens the session with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Qr,
    Typed,
}

impl Mode {
    fn byte(self) -> u8 {
        match self {
            Mode::Qr => 1,
            Mode::Typed => 2,
        }
    }
}

pub(crate) fn hello(mode: Mode, version: u8) -> [u8; 6] {
    [MAGIC[0], MAGIC[1], MAGIC[2], MAGIC[3], version, mode.byte()]
}

/// What the handshake hashes before its first message (see the module note).
pub(crate) fn prologue(hello: &[u8], binding: &[u8]) -> Vec<u8> {
    let mut p = b"skribisto-link/1\0".to_vec();
    p.extend_from_slice(hello);
    p.extend_from_slice(&(binding.len() as u32).to_be_bytes());
    p.extend_from_slice(binding);
    p
}

/// The binding of a session opened with the typed code.
pub(crate) fn typed_binding(port: u16) -> Vec<u8> {
    format!("typed:{port}").into_bytes()
}

/// What the host holds to answer a guest.
pub(crate) struct HostSide<'a> {
    pub keys: &'a DeviceKeys,
    pub qr_psk: &'a Psk,
    pub typed_psk: &'a Psk,
    /// The text of the QR code.
    pub qr_binding: &'a [u8],
    pub port: u16,
    pub label: &'a str,
    /// Count a refused attempt, before its refusal leaves; `true` when it was the
    /// last the session takes (the session has then stopped listening).
    pub on_refusal: &'a (dyn Fn() -> bool + Sync),
    /// The version this host speaks: [`VERSION`] in the program; a test's host
    /// stands for a build of another one.
    pub version: u8,
}

pub(crate) fn frame(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(1 + body.len());
    f.push(kind);
    f.extend_from_slice(body);
    f
}

fn split(frame: &[u8]) -> Result<(u8, &[u8]), LinkError> {
    frame
        .split_first()
        .map(|(k, b)| (*k, b))
        .ok_or_else(|| LinkError::damaged("an empty handshake frame"))
}

fn label_of(payload: &[u8]) -> Result<String, LinkError> {
    if payload.len() > MAX_LABEL_BYTES {
        return Err(LinkError::damaged("a label longer than any is"));
    }
    let text = std::str::from_utf8(payload)
        .map_err(|_| LinkError::damaged("a label that is not UTF-8"))?;
    Ok(crate::clean_label(text))
}

fn remote_key(hs: &snow::HandshakeState) -> Result<[u8; 32], LinkError> {
    hs.get_remote_static()
        .and_then(|k| <[u8; 32]>::try_from(k).ok())
        .ok_or_else(|| LinkError::Noise("the other device's key is missing".into()))
}

/// How an attempt that did not open the session ended.
pub(crate) struct Failed {
    pub error: LinkError,
    /// Whether it counts among the failed attempts (see [`crate::MAX_FAILED_ATTEMPTS`]):
    /// the other device sent a whole first frame, or kept the connection open past
    /// the attempt's limit.
    pub counted: bool,
    /// Whether it was counted already, by [`HostSide::on_refusal`], before its
    /// refusal left.
    pub already_counted: bool,
}

/// How long a guest that was refused is given to close its end, once the refusal
/// has left, before the host closes the connection anyway (real time). A device
/// that keeps it open holds its attempt, and the end of a session closed
/// meanwhile, for that long and no longer.
const REFUSAL_CLOSE_LIMIT: std::time::Duration = std::time::Duration::from_secs(1);

/// Answer one guest on `conn`, as the host, within [`HANDSHAKE_LIMIT`] of
/// `taken_at`, the moment the host took the connection, all messages together. The
/// limit runs from that moment, not from whenever the attempt's thread gets to run.
pub(crate) fn respond(
    mut conn: Conn,
    host: &HostSide<'_>,
    taken_at: std::time::Instant,
) -> Result<Channel, Failed> {
    conn.set_limit(Some((taken_at + HANDSHAKE_LIMIT, "the handshake to end")));
    let refused = std::cell::Cell::new(false);
    match respond_on(&mut conn, host, &refused) {
        Ok((noise, peer, transcript)) => {
            conn.set_limit(None);
            Ok(Channel::new(conn, noise, peer, transcript))
        }
        Err(error) => {
            // A refusal was this side's last word, so the connection ends in
            // order: the guest may have sent more than was read (its first
            // message follows its hello at once, and a hello of another version
            // is answered alone), and closing over unread bytes is a reset, which
            // on some systems costs the guest the refusal it had not read yet.
            if refused.get() || matches!(error, LinkError::OtherVersion) {
                conn.close_after_reading(REFUSAL_CLOSE_LIMIT);
            }
            let counted = conn.spoke() || matches!(error, LinkError::TimedOut { .. });
            Err(Failed {
                error,
                counted,
                already_counted: refused.get(),
            })
        }
    }
}

fn respond_on(
    conn: &mut Conn,
    host: &HostSide<'_>,
    refused: &std::cell::Cell<bool>,
) -> Result<(snow::TransportState, PeerIdentity, [u8; 32]), LinkError> {
    let never = AtomicBool::new(false);
    let wait = Wait::Idle;
    let read = |conn: &mut Conn, what| conn.read_frame(MAX_HANDSHAKE_FRAME, &never, wait, what);
    // Count the attempt first, then say so: once the guest reads the refusal, the
    // session already stands as it says (`HostSide::on_refusal`).
    let refuse = |conn: &mut Conn, mismatch: bool| -> LinkError {
        refused.set(true);
        let last = (host.on_refusal)();
        let reason = match (mismatch, last) {
            (true, _) => REJECT_NOT_THE_SAME_CODE,
            (false, true) => REJECT_WRONG_CODE_LAST,
            (false, false) => REJECT_WRONG_CODE,
        };
        // Said even when this refusal has just ended the session.
        conn.detach();
        if let Err(e) = conn.write_frame(&frame(REJECT, &[reason]), &never, IDLE_LIMIT) {
            eprintln!("skrib: telling a guest its code was refused: {e}");
        }
        if mismatch {
            LinkError::HandshakeRefused {
                why: "the guest's first message was written for another code than this session shows",
            }
        } else {
            LinkError::WrongCode { said_last: last }
        }
    };

    let first = read(conn, "the guest's hello")?;
    let (kind, body) = split(&first)?;
    if kind != HELLO || body.len() != 6 || &body[..4] != MAGIC {
        return Err(LinkError::damaged("not the hello of a guest"));
    }
    if body[4] != host.version {
        // Another version tried, whether or not it could be told so.
        if let Err(e) =
            conn.write_frame(&frame(REJECT, &[REJECT_OTHER_VERSION]), &never, IDLE_LIMIT)
        {
            eprintln!("skrib: telling a guest its version is another: {e}");
        }
        return Err(LinkError::OtherVersion);
    }
    let (mode, psk, binding) = match body[5] {
        1 => (Mode::Qr, host.qr_psk, host.qr_binding.to_vec()),
        2 => (Mode::Typed, host.typed_psk, typed_binding(host.port)),
        _ => return Err(LinkError::damaged("a hello of no known mode")),
    };
    let prologue = prologue(&hello(mode, host.version), &binding);
    let mut hs = snow::Builder::new(params()?)
        .local_private_key(host.keys.private())?
        .prologue(&prologue)?
        .psk(3, psk)?
        .build_responder()?;
    let mut buf = vec![0u8; MAX_HANDSHAKE_FRAME];

    // 1. -> e
    let m1 = read(conn, "the guest's first message")?;
    let (kind, body) = split(&m1)?;
    if kind != NOISE {
        return Err(LinkError::damaged("not a handshake message"));
    }
    // With a pre-shared key, `e` keys the first message already, under the prologue
    // and not yet the key: one that does not read was written for what another
    // session shows, or was changed on the way (the hello's mode, a field of the QR
    // code). Not a wrong code: said as such.
    if hs.read_message(body, &mut buf).is_err() {
        return Err(refuse(conn, true));
    }

    // 2. <- e, ee, s, es, with nothing in it: the label waits for the code.
    let n = hs.write_message(&[], &mut buf)?;
    conn.write_frame(&frame(NOISE, &buf[..n]), &never, IDLE_LIMIT)?;

    // 3. -> s, se, psk, with the guest's label: the code is proved here.
    let m3 = read(conn, "the guest's last message")?;
    let (kind, body) = split(&m3)?;
    if kind != NOISE {
        return Err(LinkError::damaged("not a handshake message"));
    }
    let label = match hs.read_message(body, &mut buf) {
        Ok(n) => label_of(&buf[..n])?,
        Err(_) => return Err(refuse(conn, false)),
    };
    let key = remote_key(&hs)?;
    let transcript = transcript_of(&hs)?;
    let mut noise = hs.into_transport_mode()?;

    // 4. Ready: the guest knows its code was taken.
    let mut ready = vec![0u8; 1 + 16];
    let n = noise.write_message(&[READY], &mut ready)?;
    conn.write_frame(&frame(READY_FRAME, &ready[..n]), &never, IDLE_LIMIT)?;
    // 5. The host's label, under keys the code entered.
    let plain = Message::Label(host.label.to_string()).encode()?;
    let mut sealed = vec![0u8; plain.len() + 16];
    let n = noise.write_message(&plain, &mut sealed)?;
    conn.write_frame(&sealed[..n], &never, IDLE_LIMIT)?;
    Ok((noise, PeerIdentity { key, label }, transcript))
}

/// What the guest opens the session with.
pub(crate) struct GuestSide<'a> {
    pub keys: &'a DeviceKeys,
    pub mode: Mode,
    pub psk: &'a Psk,
    pub binding: &'a [u8],
    pub label: &'a str,
}

/// How the guest's side of a handshake that did not open the session ended.
pub(crate) struct GuestFailed {
    pub error: LinkError,
    /// It ended before this side sent the message the code is proved by: nothing
    /// was learnt about the code, and another address may be tried.
    pub before_key: bool,
}

/// Open the session on `conn`, as the guest, saying `version` in its hello (the
/// program says [`VERSION`]; a test says another).
pub(crate) fn initiate_as(
    mut conn: Conn,
    guest: &GuestSide<'_>,
    cancel: &AtomicBool,
    version: u8,
) -> Result<Channel, GuestFailed> {
    let sent_key = std::cell::Cell::new(false);
    match initiate_on(&mut conn, guest, cancel, version, &sent_key) {
        Ok((noise, peer, transcript)) => Ok(Channel::new(conn, noise, peer, transcript)),
        Err(error) => Err(GuestFailed {
            before_key: !sent_key.get() && !matches!(error, LinkError::Cancelled),
            error,
        }),
    }
}

fn initiate_on(
    conn: &mut Conn,
    guest: &GuestSide<'_>,
    cancel: &AtomicBool,
    version: u8,
    sent_key: &std::cell::Cell<bool>,
) -> Result<(snow::TransportState, PeerIdentity, [u8; 32]), LinkError> {
    let start = conn.now();
    // The handshake within its limit, all messages together; then the whole
    // exchange within the guest's.
    conn.set_limit(Some((start + HANDSHAKE_LIMIT, "the handshake to end")));
    let wait = Wait::Idle;
    let hello = hello(guest.mode, version);
    let prologue = prologue(&hello, guest.binding);
    let mut hs = snow::Builder::new(params()?)
        .local_private_key(guest.keys.private())?
        .prologue(&prologue)?
        .psk(3, guest.psk)?
        .build_initiator()?;
    let mut buf = vec![0u8; MAX_HANDSHAKE_FRAME];

    conn.write_frame(&frame(HELLO, &hello), cancel, IDLE_LIMIT)?;
    // 1. -> e
    let n = hs.write_message(&[], &mut buf)?;
    conn.write_frame(&frame(NOISE, &buf[..n]), cancel, IDLE_LIMIT)?;

    // 2. <- e, ee, s, es
    let m2 = conn.read_frame(MAX_HANDSHAKE_FRAME, cancel, wait, "the host's answer")?;
    let (kind, body) = split(&m2)?;
    // Nothing here has used the code yet: whatever fails says nothing about it.
    match kind {
        NOISE => {}
        REJECT => return Err(rejected_before_key(body)),
        _ => {
            return Err(LinkError::HandshakeRefused {
                why: "its answer is not a handshake message",
            });
        }
    }
    match hs.read_message(body, &mut buf) {
        // The label comes after the code is proved: message 2 carries nothing.
        Ok(0) => {}
        Ok(_) => {
            return Err(LinkError::HandshakeRefused {
                why: "its answer carries what this version never sends there",
            });
        }
        // Written under another prologue, by something that is not this session's
        // host, or changed on the way.
        Err(_) => {
            return Err(LinkError::HandshakeRefused {
                why: "its answer does not read as this session's host's",
            });
        }
    }
    let key = remote_key(&hs)?;

    // 3. -> s, se, psk
    let label = guest.label.as_bytes();
    if label.len() > MAX_LABEL_BYTES {
        return Err(LinkError::damaged("a label longer than any is"));
    }
    let n = hs.write_message(label, &mut buf)?;
    // From the first byte of this message on, the code is being proved.
    sent_key.set(true);
    conn.write_frame(&frame(NOISE, &buf[..n]), cancel, IDLE_LIMIT)?;
    let transcript = transcript_of(&hs)?;
    let mut noise = hs.into_transport_mode()?;

    // 4. Ready, or the code refused.
    let last = conn.read_frame(
        MAX_HANDSHAKE_FRAME,
        cancel,
        wait,
        "the host's answer to the code",
    )?;
    let (kind, body) = split(&last)?;
    match kind {
        READY_FRAME => {
            let mut plain = vec![0u8; body.len()];
            let n = noise
                .read_message(body, &mut plain)
                .map_err(|_| LinkError::damaged("a first frame that does not decrypt"))?;
            if plain[..n] != [READY] {
                return Err(LinkError::damaged(
                    "a first frame that is not the one expected",
                ));
            }
        }
        REJECT => return Err(rejected_after_key(body)),
        _ => return Err(LinkError::damaged("not a handshake message")),
    }
    // 5. The host's label, the first thing it says under keys the code entered.
    let sealed = conn.read_frame(
        crate::wire::MAX_FRAME_BYTES,
        cancel,
        wait,
        "the host's name",
    )?;
    let mut plain = vec![0u8; sealed.len()];
    let n = noise
        .read_message(&sealed, &mut plain)
        .map_err(|_| LinkError::damaged("a frame that does not decrypt"))?;
    let host_label = match Message::decode(&plain[..n])? {
        Message::Label(label) => crate::clean_label(&label),
        other => {
            return Err(LinkError::UnexpectedMessage {
                expected: "the host's name",
                got: other.name(),
            });
        }
    };
    conn.set_limit(Some((
        start + GUEST_LIMIT,
        "the exchange to end within its limit",
    )));
    Ok((
        noise,
        PeerIdentity {
            key,
            label: host_label,
        },
        transcript,
    ))
}

/// The hash of the handshake once its last message is written or read: the same
/// on both sides of one session, and on no other.
fn transcript_of(hs: &snow::HandshakeState) -> Result<[u8; 32], LinkError> {
    <[u8; 32]>::try_from(hs.get_handshake_hash())
        .map_err(|_| LinkError::Noise("a handshake hash of another length".into()))
}

/// A refusal that came before this side had sent anything the code enters: it
/// cannot be about the code.
fn rejected_before_key(body: &[u8]) -> LinkError {
    match body {
        [REJECT_OTHER_VERSION] => LinkError::OtherVersion,
        [REJECT_NOT_THE_SAME_CODE] => LinkError::HandshakeRefused {
            why: "it answered that its session shows another code (one of another session, or this one changed on the way)",
        },
        _ => LinkError::HandshakeRefused {
            why: "it answered with a refusal before the code was used",
        },
    }
}

/// A refusal that came after the message the code is proved by.
fn rejected_after_key(body: &[u8]) -> LinkError {
    match body {
        [REJECT_WRONG_CODE] => LinkError::WrongCode { said_last: false },
        [REJECT_WRONG_CODE_LAST] => LinkError::WrongCode { said_last: true },
        _ => LinkError::damaged("a refusal that does not read"),
    }
}
