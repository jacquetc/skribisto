// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The encrypted channel the handshake opens, and whole files sent over it.
//!
//! Every frame is one Noise transport message (ChaCha20-Poly1305): the plaintext of
//! one [`Message`], encrypted and authenticated, with the counter Noise keeps, so a
//! frame replayed, dropped, reordered or changed does not decrypt
//! ([`LinkError::TransferDamaged`]).
//!
//! A file is announced first (its offer, with its size), and sent only once its
//! receiver said it takes that size ([`Message::Take`]): a copy over the
//! receiver's limit is refused before a byte of it moves, and the receiver still
//! refuses, as it reads, a single byte more than announced.
//!
//! A file is sent as [`Message::Chunk`]s of at most [`CHUNK_BYTES`], then a
//! [`Message::Trailer`] holding the blake3 of every byte sent. The receiver writes
//! what comes to a file of its own beside where it will be, and hands it over
//! ([`Channel::recv_file`]) only once exactly the bytes announced have come and their
//! blake3 is the trailer's. Anything else removes that file and is an error: nothing
//! of a transfer that did not end whole is left to be looked at. A copy received
//! whole is acknowledged ([`Message::Received`], with its digest): the sender takes
//! it as sent only then.
//!
//! Between the last byte and the receipt the receiver compares the copy with its
//! own, within [`crate::judge_limit`] of the size, saying [`Message::Judging`]
//! every [`crate::KEEPALIVE_EVERY`]; the sender waits a frame at a time
//! ([`IDLE_LIMIT`]) and, in all, that bound plus [`IDLE_LIMIT`]. The receiver keeps
//! the copy only once its receipt has left; a comparison stopped or failed sends
//! none, keeps nothing, and its goodbye tells the sender so. What no protocol can
//! settle is the last message: a receipt that left and was never read leaves the
//! sender with an unconfirmed receipt while the receiver has the copy.
//!
//! A transfer of `n` bytes is given [`IDLE_LIMIT`] plus `n /`
//! [`MIN_TRANSFER_RATE`] seconds, absolutely: a device that sends a byte at a time
//! is cut there, whatever it sends meanwhile.

use crate::message::{CopyFacts, Message, ReceiptSays, Take};
use crate::wire::{CHUNK_BYTES, Conn, MAX_FRAME_BYTES, Wait};
use crate::{IDLE_LIMIT, LinkError, MAX_COPY_BYTES, MIN_TRANSFER_RATE, hex};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// How long a goodbye is given to leave, and then the other side to close its end
/// ([`Channel::finish`]).
const BYE_LIMIT: Duration = Duration::from_secs(1);

/// How long a keep-alive is given to leave ([`Channel::keep_alive`]). A few bytes:
/// they leave at once unless the other side has read nothing for a long while.
const SAY_LIMIT: Duration = Duration::from_secs(1);

/// The other device, as the handshake proved it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerIdentity {
    /// Its static public key.
    pub key: [u8; 32],
    /// What it calls itself.
    pub label: String,
}

impl PeerIdentity {
    pub fn key_hex(&self) -> String {
        hex(&self.key)
    }
}

/// Where a wait that keeps the connection alive stands ([`Channel::keep_alive`]):
/// when this side last said it is still there, and how many times it has said so
/// since it last heard from the other side.
#[derive(Debug, Clone, Copy)]
pub struct KeepAlive {
    last_sent: Instant,
    unheard: u32,
}

impl KeepAlive {
    /// A wait that begins at `now`, on the session's clock.
    pub fn from(now: Instant) -> Self {
        KeepAlive {
            last_sent: now,
            unheard: 0,
        }
    }
}

/// How many keep-alives this side sends without hearing from the other before it
/// takes the connection as lost: the other side, which says one every
/// [`crate::KEEPALIVE_EVERY`] too, missed one interval and more.
pub const KEEPALIVES_UNHEARD: u32 = 2;

/// A file received whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedFile {
    pub path: PathBuf,
    pub size: u64,
    /// What the receiver's judge made of it, as said in the receipt.
    pub says: ReceiptSays,
}

/// One end of the encrypted channel.
pub struct Channel {
    conn: Conn,
    noise: snow::TransportState,
    peer: PeerIdentity,
    /// The hash of the handshake that opened this channel, the same on both ends:
    /// what binds the guest's answer to this session ([`Message::Answer`]).
    transcript: [u8; 32],
    /// A message was sealed and not sent whole: the frames that follow would not
    /// decrypt on the other side, so nothing more is said on this channel.
    broken: bool,
}

impl std::fmt::Debug for Channel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Channel")
            .field("peer", &self.peer)
            .finish_non_exhaustive()
    }
}

impl Channel {
    pub(crate) fn new(
        conn: Conn,
        noise: snow::TransportState,
        peer: PeerIdentity,
        transcript: [u8; 32],
    ) -> Self {
        Channel {
            conn,
            noise,
            peer,
            transcript,
            broken: false,
        }
    }

    pub fn peer(&self) -> &PeerIdentity {
        &self.peer
    }

    /// The hash of the handshake that opened this channel: the guest's answer
    /// carries it, and the host takes an answer only with its own.
    pub fn transcript(&self) -> [u8; 32] {
        self.transcript
    }

    /// The guest's writer's answer about the host this channel reached, bound to
    /// this session's handshake ([`Message::Answer`]): the first thing a guest says,
    /// and, for a no, the last.
    pub fn answer(&mut self, send: bool, cancel: &AtomicBool) -> Result<(), LinkError> {
        let transcript = self.transcript;
        self.send(&Message::Answer { send, transcript }, cancel)
    }

    /// One look of a wait on which neither side has anything to say but that it is
    /// still there (a writer deciding): what came, if the other side said anything
    /// but [`Message::Judging`]; nothing otherwise. Says [`Message::Judging`] every
    /// [`crate::KEEPALIVE_EVERY`] on the session's clock; after
    /// [`KEEPALIVES_UNHEARD`] of them with nothing heard, the connection is lost
    /// ([`LinkError::ConnectionLost`]): a path that drops a quiet connection without
    /// a word is seen in seconds, not at the writer's limit. Called once every
    /// [`crate::POLL`] or so.
    ///
    /// A look reads at most one frame, and only one that has come whole (a frame
    /// still on its way is left for a later look, and one that never comes whole is
    /// silence, lost as any silence is). So it does not wait on the other side, and
    /// the caller looks at its own deadline and stop flag between two frames,
    /// however fast they come.
    ///
    /// `cancel` is looked at before a frame is read and before one is sealed, never
    /// inside: a frame half read, or sealed and not sent, would cost the channel
    /// every one after it, the writer's answer included. A whole frame is read
    /// without waiting. A keep-alive is given [`SAY_LIMIT`] to leave, the one wait
    /// of a look, and only against a device that has let its connection fill up;
    /// one that cannot leave is a connection lost.
    ///
    /// Keep-alives that come faster than [`crate::KEEPALIVE_EVERY`] are not refused.
    /// Nothing is gained by sending them: each costs this side one short read every
    /// [`crate::POLL`], every limit and stop flag is looked at between two, and what
    /// is not read yet fills the sender's own window, which slows nobody but the
    /// sender (and delays its own answer behind them). A rate to refuse them at
    /// would have to allow for what honest sides do: two keep-alives close together
    /// where a wait passes from one thread to the next, and several at once after a
    /// computer was suspended.
    pub fn keep_alive(
        &mut self,
        state: &mut KeepAlive,
        cancel: &AtomicBool,
    ) -> Result<Option<Message>, LinkError> {
        let never = AtomicBool::new(false);
        self.conn.check(cancel)?;
        if self.conn.frame_ready() {
            match self.recv(&never, Wait::Idle, "word from the other device")? {
                Message::Judging => state.unheard = 0,
                other => return Ok(Some(other)),
            }
        }
        let now = self.conn.now();
        if now >= state.last_sent + crate::KEEPALIVE_EVERY {
            if state.unheard >= KEEPALIVES_UNHEARD {
                return Err(LinkError::ConnectionLost);
            }
            self.conn.check(cancel)?;
            self.send_within(&Message::Judging, &never, SAY_LIMIT)
                .map_err(|e| match e {
                    LinkError::TimedOut { .. } => LinkError::ConnectionLost,
                    e => e,
                })?;
            #[cfg(any(test, feature = "test-support"))]
            crate::KEEPALIVES_SENT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            state.unheard += 1;
            state.last_sent = now;
        }
        Ok(None)
    }

    /// The next message other than a keep-alive, by `until` on the session's clock,
    /// keeping the connection alive meanwhile ([`Channel::keep_alive`]): for a wait
    /// on a writer.
    pub fn recv_keeping_alive(
        &mut self,
        cancel: &AtomicBool,
        until: Instant,
        waiting_for: &'static str,
    ) -> Result<Message, LinkError> {
        let since = self.conn.now();
        self.recv_keeping_alive_since(cancel, since, until, waiting_for)
    }

    /// [`Channel::recv_keeping_alive`], the wait counted from `since` (the moment it
    /// began, which may be before the thread that waits got to run).
    pub fn recv_keeping_alive_since(
        &mut self,
        cancel: &AtomicBool,
        since: Instant,
        until: Instant,
        waiting_for: &'static str,
    ) -> Result<Message, LinkError> {
        let mut state = KeepAlive::from(since);
        // A wait that starts past its deadline takes nothing.
        if self.conn.now() >= until {
            return Err(LinkError::TimedOut { waiting_for });
        }
        loop {
            if let Some(message) = self.keep_alive(&mut state, cancel)? {
                return Ok(message);
            }
            if self.conn.now() >= until {
                return Err(LinkError::TimedOut { waiting_for });
            }
            std::thread::sleep(crate::POLL);
        }
    }

    /// The moment `after` from now, on the session's clock: a deadline for
    /// [`Wait::Until`].
    pub fn deadline_in(&self, after: Duration) -> Instant {
        self.conn.now() + after
    }

    pub fn send(&mut self, message: &Message, cancel: &AtomicBool) -> Result<(), LinkError> {
        self.send_within(message, cancel, IDLE_LIMIT)
    }

    fn send_within(
        &mut self,
        message: &Message,
        cancel: &AtomicBool,
        idle: Duration,
    ) -> Result<(), LinkError> {
        if self.broken {
            return Err(LinkError::damaged(
                "the channel lost a message on the way and says nothing more",
            ));
        }
        // Stopped before a message is sealed, not half way through sending it. This
        // look is the last one before the first byte (`Conn::write_all` does not
        // look again): a stop that falls in the microseconds between the two is a
        // stop that came just after the message left, and is met the same way, at
        // the next look (a yes that left is followed by a goodbye, a piece of a
        // copy by nothing). Looking again there would drop a message already
        // counted, and silence the channel.
        self.conn.check(cancel)?;
        let plain = message.encode()?;
        let mut sealed = vec![0u8; plain.len() + 16];
        let n = self.noise.write_message(&plain, &mut sealed)?;
        let sent = self.conn.write_frame(&sealed[..n], cancel, idle);
        if sent.is_err() {
            self.broken = true;
        }
        sent
    }

    /// The next message. `waiting_for` says, in an error, what did not come.
    pub fn recv(
        &mut self,
        cancel: &AtomicBool,
        wait: Wait,
        waiting_for: &'static str,
    ) -> Result<Message, LinkError> {
        let sealed = self
            .conn
            .read_frame(MAX_FRAME_BYTES, cancel, wait, waiting_for)?;
        let mut plain = vec![0u8; sealed.len()];
        let n = self
            .noise
            .read_message(&sealed, &mut plain)
            .map_err(|_| LinkError::damaged("a frame that does not decrypt"))?;
        Message::decode(&plain[..n])
    }

    /// The moment a transfer of `size` bytes begun now must be over: [`IDLE_LIMIT`]
    /// to begin, then [`MIN_TRANSFER_RATE`] at least.
    fn transfer_deadline(&self, size: u64) -> Instant {
        self.conn.now() + IDLE_LIMIT + Duration::from_secs(size / MIN_TRANSFER_RATE)
    }

    /// Send the file at `path`, of `size` bytes as its offer said, then its
    /// trailer, and wait for the other device to say it has it whole and checked
    /// ([`Message::Received`]). `progress` is told the bytes sent and the size.
    ///
    /// Nothing of it moves before the other device said it takes that size
    /// ([`Message::Take`]): a refusal is [`LinkError::CopyRefusedTooLarge`], with
    /// nothing sent; a goodbye there is [`LinkError::PeerGone`].
    ///
    /// Once the trailer is sent, whatever keeps the receipt from coming (the other
    /// device gone, a time-out, a cancel) is [`LinkError::ReceiptUnconfirmed`]: the
    /// copy may or may not have arrived. One ending is known: a goodbye where the
    /// receipt was due is [`LinkError::PeerGone`], the copy not kept, since the
    /// receiver keeps a copy only once its receipt has left
    /// ([`Channel::recv_file`]), and a receipt that left comes before anything said
    /// after it. Returns what the other device made of it.
    pub fn send_file(
        &mut self,
        path: &Path,
        size: u64,
        cancel: &AtomicBool,
        progress: &dyn Fn(u64, u64),
    ) -> Result<ReceiptSays, LinkError> {
        match self.recv(cancel, Wait::Idle, "word that the copy is taken")? {
            Message::Take(Take::Yes) => {}
            Message::Take(Take::TooLarge { limit }) => {
                return Err(LinkError::CopyRefusedTooLarge { size, limit });
            }
            Message::Bye => return Err(LinkError::PeerGone),
            other => {
                return Err(LinkError::UnexpectedMessage {
                    expected: "word that the copy is taken",
                    got: other.name(),
                });
            }
        }
        let deadline = self.transfer_deadline(size);
        self.conn.set_transfer(Some(deadline));
        let sent = self.send_bytes(path, size, cancel, progress);
        self.conn.set_transfer(None);
        let digest = sent?;
        // The receiver compares the copy before its receipt, for at most
        // `judge_limit(size)` from the end of the bytes; it says it is still at it
        // every KEEPALIVE_EVERY. So: each frame within IDLE_LIMIT (a receiver that
        // stopped answering is seen within that), all of it within the same bound
        // the receiver keeps, and IDLE_LIMIT more for the receipt to travel.
        let until = self.conn.now() + crate::judge_limit(size) + IDLE_LIMIT;
        self.conn.set_transfer(Some(until));
        let receipt = loop {
            match self.recv(cancel, Wait::Idle, "the receipt of the copy") {
                Ok(Message::Judging) => continue,
                Ok(Message::Bye) => {
                    self.conn.set_transfer(None);
                    return Err(LinkError::PeerGone);
                }
                Ok(Message::Received { digest: said, says })
                    if blake3::Hash::from_bytes(said) == digest =>
                {
                    break Ok(says);
                }
                Ok(Message::Received { .. }) => {
                    break Err(LinkError::damaged(
                        "a receipt for another copy than the one sent",
                    ));
                }
                Ok(other) => {
                    break Err(LinkError::UnexpectedMessage {
                        expected: "the receipt of the copy",
                        got: other.name(),
                    });
                }
                Err(e) => break Err(e),
            }
        };
        self.conn.set_transfer(None);
        receipt.map_err(|e| LinkError::ReceiptUnconfirmed { cause: Box::new(e) })
    }

    fn send_bytes(
        &mut self,
        path: &Path,
        size: u64,
        cancel: &AtomicBool,
        progress: &dyn Fn(u64, u64),
    ) -> Result<blake3::Hash, LinkError> {
        let mut file = std::fs::File::open(path)
            .map_err(|e| LinkError::io(format!("opening '{}'", path.display()), e))?;
        let mut hasher = blake3::Hasher::new();
        let mut sent: u64 = 0;
        let mut chunk = vec![0u8; CHUNK_BYTES];
        loop {
            let n = read_full(&mut file, &mut chunk)
                .map_err(|e| LinkError::io(format!("reading '{}'", path.display()), e))?;
            if n == 0 {
                break;
            }
            sent += n as u64;
            if sent > size {
                return Err(LinkError::io(
                    format!("sending '{}'", path.display()),
                    std::io::Error::other("the file grew while it was sent"),
                ));
            }
            hasher.update(&chunk[..n]);
            self.send(&Message::Chunk(chunk[..n].to_vec()), cancel)?;
            progress(sent, size);
        }
        if sent != size {
            return Err(LinkError::io(
                format!("sending '{}'", path.display()),
                std::io::Error::other("the file shrank while it was sent"),
            ));
        }
        let digest = hasher.finalize();
        self.send(&Message::Trailer(*digest.as_bytes()), cancel)?;
        Ok(digest)
    }

    /// Receive the file `facts` announced into `dir`, under a new name, within the
    /// time its size is given ([`MIN_TRANSFER_RATE`]). First, before a byte of it is
    /// sent, the sender is told whether this side takes that size: at most `limit`
    /// bytes (and never more than [`MAX_COPY_BYTES`]); a copy over it is refused
    /// there ([`Message::Take`], [`LinkError::CopyTooLarge`]). Handed over only whole and
    /// checked (see the module note); then `judge` says what this side makes of it
    /// (whether it reads, whether it is taken), and the receipt ([`Message::Received`])
    /// tells the sender exactly that.
    ///
    /// The judging runs on a thread of its own, handed a stop flag; meanwhile this
    /// side tells the sender every [`crate::KEEPALIVE_EVERY`] that it is still
    /// judging ([`Message::Judging`]), and stops the judging on a cancel, on the
    /// session's end, or at [`crate::judge_limit`] of the size, the bound the sender
    /// keeps too, or when the sender is gone (it says nothing while it waits, so
    /// anything from it then is its goodbye). A judging stopped, or one `judge`
    /// could not finish (`None`, a failure of this side), sends no receipt and keeps
    /// no file. Nor does a receipt that cannot be sent: the copy is handed over only
    /// once its receipt has left. What stays unknowable is whether the sender read a
    /// receipt that left: a sender gone right after says its receipt is unconfirmed.
    ///
    /// The file is created readable by this user only (Unix).
    pub fn recv_file(
        &mut self,
        facts: &CopyFacts,
        dir: &Path,
        limit: u64,
        cancel: &AtomicBool,
        progress: &dyn Fn(u64, u64),
        judge: &(dyn Fn(&Path, &AtomicBool) -> Option<ReceiptSays> + Sync),
    ) -> Result<ReceivedFile, LinkError> {
        let limit = limit.min(MAX_COPY_BYTES);
        if facts.size > limit {
            // Said before a byte of it moves: the sender sends nothing of it.
            self.send(&Message::Take(Take::TooLarge { limit }), cancel)?;
            return Err(LinkError::CopyTooLarge {
                size: facts.size,
                limit,
            });
        }
        self.send(&Message::Take(Take::Yes), cancel)?;
        let deadline = self.transfer_deadline(facts.size);
        self.conn.set_transfer(Some(deadline));
        let received = self.recv_bytes(facts, dir, cancel, progress);
        self.conn.set_transfer(None);
        let (mut file, digest) = received?;
        if facts.size == 0 {
            // A copy of no bytes is in at once: said, as any other's last piece is.
            progress(0, 0);
        }
        let judged = self.judge_alive(&file.path, facts.size, cancel, judge);
        let says = match judged {
            Ok(says) => says,
            Err(e) => {
                remove_received(&file.path);
                return Err(e);
            }
        };
        file.says = says;
        // Handed over only once its receipt has left.
        if let Err(e) = self.send(
            &Message::Received {
                digest: *digest.as_bytes(),
                says,
            },
            cancel,
        ) {
            remove_received(&file.path);
            return Err(e);
        }
        Ok(file)
    }

    /// Run `judge` on `path` on a thread of its own, saying [`Message::Judging`]
    /// meanwhile, and stopping it on a cancel, the session's end, or
    /// [`crate::judge_limit`] (see [`Channel::recv_file`]).
    fn judge_alive(
        &mut self,
        path: &Path,
        size: u64,
        cancel: &AtomicBool,
        judge: &(dyn Fn(&Path, &AtomicBool) -> Option<ReceiptSays> + Sync),
    ) -> Result<ReceiptSays, LinkError> {
        let started = self.conn.now();
        let until = started + crate::judge_limit(size);
        let stop = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let judging = scope.spawn(|| judge(path, &stop));
            let mut said_at = started;
            let mut ended: Option<LinkError> = None;
            loop {
                // Looked at once more after the judging ended: a sender gone
                // before its end is seen, however short the judging was.
                let finished = judging.is_finished();
                if ended.is_none() {
                    let now = self.conn.now();
                    let why = if let Err(e) = self.conn.check(cancel) {
                        Some(e)
                    } else if self.conn.other_end_moved() {
                        // The sender says nothing while it waits for the receipt:
                        // anything from it now is its goodbye, or its end.
                        Some(LinkError::PeerGone)
                    } else if now >= until {
                        Some(LinkError::TimedOut {
                            waiting_for: "this side's comparison of the copy, within its bound",
                        })
                    } else if now >= said_at + crate::KEEPALIVE_EVERY {
                        said_at = now;
                        let sent = self.send(&Message::Judging, cancel);
                        #[cfg(any(test, feature = "test-support"))]
                        crate::KEEPALIVES_SENT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        sent.err()
                    } else {
                        None
                    };
                    if let Some(e) = why {
                        stop.store(true, std::sync::atomic::Ordering::SeqCst);
                        ended = Some(e);
                    }
                }
                if finished {
                    break;
                }
                std::thread::sleep(crate::POLL);
            }
            let judged = judging.join();
            match (ended, judged) {
                (Some(e), _) => Err(e),
                (None, Ok(Some(says))) => Ok(says),
                (None, Ok(None)) => Err(LinkError::NotJudged),
                (None, Err(_)) => Err(LinkError::NotJudged),
            }
        })
    }

    fn recv_bytes(
        &mut self,
        facts: &CopyFacts,
        dir: &Path,
        cancel: &AtomicBool,
        progress: &dyn Fn(u64, u64),
    ) -> Result<(ReceivedFile, blake3::Hash), LinkError> {
        let name = hex(&crate::random_bytes::<8>()?);
        let mut part = Part::create(dir.join(format!(".received-{name}.part")))?;
        let mut hasher = blake3::Hasher::new();
        let mut got: u64 = 0;
        loop {
            match self.recv(cancel, Wait::Idle, "the rest of the copy")? {
                Message::Chunk(data) => {
                    got += data.len() as u64;
                    if got > facts.size {
                        return Err(LinkError::damaged("more bytes than the copy announced"));
                    }
                    hasher.update(&data);
                    part.write(&data)?;
                    progress(got, facts.size);
                }
                Message::Trailer(digest) => {
                    if got != facts.size {
                        return Err(LinkError::damaged(format!(
                            "the copy stopped short: {got} bytes of {}",
                            facts.size
                        )));
                    }
                    // `blake3::Hash`'s equality takes the same time whatever the
                    // bytes.
                    let digest = blake3::Hash::from_bytes(digest);
                    if hasher.finalize() != digest {
                        return Err(LinkError::damaged(
                            "the copy's digest is not the one its sender sent",
                        ));
                    }
                    let path = part.keep(dir.join(format!("received-{name}.skrib")))?;
                    return Ok((
                        ReceivedFile {
                            path,
                            size: facts.size,
                            says: ReceiptSays::Unreadable,
                        },
                        digest,
                    ));
                }
                Message::Bye => return Err(LinkError::PeerGone),
                other => {
                    return Err(LinkError::UnexpectedMessage {
                        expected: "a piece of the copy",
                        got: other.name(),
                    });
                }
            }
        }
    }

    /// Whether the other device has left a channel that waits with nothing to say:
    /// it closed the connection, or sent something, which on a channel waiting for
    /// this side can only be its goodbye. Looks without waiting.
    ///
    /// Only where the other side has nothing to say: not in a wait on a writer,
    /// where it says it is still there ([`Channel::keep_alive`] reads those), nor
    /// right after one, while such a word may still wait unread.
    pub fn peer_left(&self) -> bool {
        self.conn.other_end_moved()
    }

    /// Stop following the session's closed flag (see `Conn::detach`).
    pub(crate) fn detach(&mut self) {
        self.conn.detach();
    }

    /// Follow `closed` from now on (see `Conn::follow`).
    pub(crate) fn follow(&mut self, closed: std::sync::Arc<AtomicBool>) {
        self.conn.follow(closed);
    }

    /// End the channel in order: a goodbye, given [`BYE_LIMIT`] to leave, this
    /// side's end of writing closed, then what the other side still sends read and
    /// let go until it closes its end too, or [`BYE_LIMIT`] of real time (a clock a
    /// test holds still does not hold this); then the connection closed. The other
    /// device may already be gone; nothing is left open either way.
    ///
    /// Why it reads before it closes: a connection closed with bytes it never read
    /// (a keep-alive of the other side's that had just come) is reset, not closed,
    /// and on some systems a reset makes the other side drop what it had not read
    /// yet, which is what this side said last: its no, its goodbye. Every ending
    /// that says a last word goes through here, on both sides.
    pub fn finish(mut self) {
        // The goodbye is said even when the session has just ended: that is when
        // it is said most often.
        self.conn.detach();
        let never = AtomicBool::new(false);
        if !self.broken
            && let Err(e) = self.send_within(&Message::Bye, &never, BYE_LIMIT)
            && !matches!(e, LinkError::PeerGone | LinkError::SessionClosed)
        {
            eprintln!("skrib: saying goodbye to another device: {e}");
        }
        self.conn.close_after_reading(BYE_LIMIT);
    }

    /// For tests: end the connection with no goodbye, reading before it closes.
    #[cfg(test)]
    pub(crate) fn close_in_order(mut self) {
        self.conn.close_after_reading(BYE_LIMIT);
    }

    /// For tests: a handle on this side's connection, to break it from elsewhere.
    #[cfg(test)]
    pub(crate) fn connection(&self) -> std::net::TcpStream {
        self.conn.stream_clone()
    }

    /// For tests: `message` sent as two halves of its frame, `between` run once the
    /// first has left.
    #[cfg(any(test, feature = "test-support"))]
    pub fn send_in_two(&mut self, message: &Message, between: &dyn Fn()) -> Result<(), LinkError> {
        let plain = message.encode()?;
        let mut sealed = vec![0u8; plain.len() + 16];
        let n = self.noise.write_message(&plain, &mut sealed)?;
        self.conn.write_in_two(&sealed[..n], between)
    }

    /// For tests: send a frame that announces `announced` bytes and carries `body`.
    #[cfg(test)]
    pub(crate) fn send_raw(
        &mut self,
        announced: u32,
        body: &[u8],
        cancel: &AtomicBool,
    ) -> Result<(), LinkError> {
        self.conn.write_raw(announced, body, cancel)
    }

    /// For tests: encrypt `message` as the next frame without sending it.
    #[cfg(test)]
    pub(crate) fn seal(&mut self, message: &Message) -> Vec<u8> {
        let plain = message.encode().unwrap();
        let mut sealed = vec![0u8; plain.len() + 16];
        let n = self.noise.write_message(&plain, &mut sealed).unwrap();
        sealed.truncate(n);
        sealed
    }
}

/// Remove a copy received that is not handed over. It may already be gone.
fn remove_received(path: &Path) {
    if let Err(e) = std::fs::remove_file(path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!(
            "skrib: a copy received at '{}' could not be removed: {e}",
            path.display()
        );
    }
}

/// Read until `buf` is full or the file ends.
fn read_full(file: &mut std::fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}

/// A file being received: removed when dropped unless kept.
struct Part {
    path: PathBuf,
    file: Option<std::fs::File>,
}

impl Part {
    fn create(path: PathBuf) -> Result<Self, LinkError> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        // The manuscript, readable by this user only, whatever the folder allows.
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options
            .open(&path)
            .map_err(|e| LinkError::io(format!("making '{}'", path.display()), e))?;
        Ok(Part {
            path,
            file: Some(file),
        })
    }

    fn write(&mut self, data: &[u8]) -> Result<(), LinkError> {
        match &mut self.file {
            Some(file) => file
                .write_all(data)
                .map_err(|e| LinkError::io(format!("writing '{}'", self.path.display()), e)),
            None => Err(LinkError::damaged("a copy written after its end")),
        }
    }

    /// Flush the file to disk and give it its name.
    fn keep(mut self, to: PathBuf) -> Result<PathBuf, LinkError> {
        if let Some(file) = self.file.take() {
            file.sync_all()
                .map_err(|e| LinkError::io(format!("writing '{}'", self.path.display()), e))?;
        }
        if to.exists() {
            return Err(LinkError::io(
                format!("naming '{}'", to.display()),
                std::io::Error::from(std::io::ErrorKind::AlreadyExists),
            ));
        }
        std::fs::rename(&self.path, &to)
            .map_err(|e| LinkError::io(format!("naming '{}'", to.display()), e))?;
        self.path = PathBuf::new();
        Ok(to)
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        self.file.take();
        if self.path.as_os_str().is_empty() {
            return;
        }
        if let Err(e) = std::fs::remove_file(&self.path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!(
                "skrib: a copy received in part at '{}' could not be removed: {e}",
                self.path.display()
            );
        }
    }
}
