// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The encrypted channel the handshake opens, and whole files sent over it.
//!
//! Every frame is one Noise transport message (ChaCha20-Poly1305): the plaintext of
//! one [`Message`], encrypted and authenticated, with the counter Noise keeps, so a
//! frame replayed, dropped, reordered or changed does not decrypt
//! ([`LinkError::TransferDamaged`]).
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
//! A transfer of `n` bytes is given [`IDLE_LIMIT`] plus `n /`
//! [`MIN_TRANSFER_RATE`] seconds, absolutely: a device that sends a byte at a time
//! is cut there, whatever it sends meanwhile.

use crate::message::{CopyFacts, Message, ReceiptSays};
use crate::wire::{CHUNK_BYTES, Conn, MAX_FRAME_BYTES, Wait};
use crate::{IDLE_LIMIT, LinkError, MAX_COPY_BYTES, MIN_TRANSFER_RATE, hex};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// How long a goodbye is given to leave.
const BYE_LIMIT: Duration = Duration::from_secs(1);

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
    pub(crate) fn new(conn: Conn, noise: snow::TransportState, peer: PeerIdentity) -> Self {
        Channel {
            conn,
            noise,
            peer,
            broken: false,
        }
    }

    pub fn peer(&self) -> &PeerIdentity {
        &self.peer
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
        // Stopped before a message is sealed, not half way through sending it.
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
    /// Once the trailer is sent, whatever keeps the receipt from coming (the other
    /// device gone, a time-out, a cancel) is [`LinkError::ReceiptUnconfirmed`]: the
    /// copy may or may not have arrived. Returns what the other device made of it.
    pub fn send_file(
        &mut self,
        path: &Path,
        size: u64,
        cancel: &AtomicBool,
        progress: &dyn Fn(u64, u64),
    ) -> Result<ReceiptSays, LinkError> {
        let deadline = self.transfer_deadline(size);
        self.conn.set_transfer(Some(deadline));
        let sent = self.send_bytes(path, size, cancel, progress);
        self.conn.set_transfer(None);
        let digest = sent?;
        let receipt = match self.recv(cancel, Wait::Idle, "the receipt of the copy") {
            Ok(Message::Received { digest: said, says })
                if blake3::Hash::from_bytes(said) == digest =>
            {
                Ok(says)
            }
            Ok(Message::Received { .. }) => Err(LinkError::damaged(
                "a receipt for another copy than the one sent",
            )),
            Ok(other) => Err(LinkError::UnexpectedMessage {
                expected: "the receipt of the copy",
                got: other.name(),
            }),
            Err(e) => Err(e),
        };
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
    /// time its size is given ([`MIN_TRANSFER_RATE`]). Handed over only whole and
    /// checked (see the module note); then `judge` says what this side makes of it
    /// (whether it reads, whether it is taken), and the receipt ([`Message::Received`])
    /// tells the sender exactly that.
    /// The file is created readable by this user only (Unix).
    pub fn recv_file(
        &mut self,
        facts: &CopyFacts,
        dir: &Path,
        cancel: &AtomicBool,
        progress: &dyn Fn(u64, u64),
        judge: &dyn Fn(&Path) -> ReceiptSays,
    ) -> Result<ReceivedFile, LinkError> {
        if facts.size > MAX_COPY_BYTES {
            return Err(LinkError::CopyTooLarge {
                size: facts.size,
                limit: MAX_COPY_BYTES,
            });
        }
        let deadline = self.transfer_deadline(facts.size);
        self.conn.set_transfer(Some(deadline));
        let received = self.recv_bytes(facts, dir, cancel, progress);
        self.conn.set_transfer(None);
        let (mut file, digest) = received?;
        file.says = judge(&file.path);
        // The copy is here, whole and checked, whatever becomes of the receipt: a
        // receipt that cannot be sent leaves the sender unsure, not this side.
        if let Err(e) = self.send(
            &Message::Received {
                digest: *digest.as_bytes(),
                says: file.says,
            },
            cancel,
        ) {
            eprintln!("skrib: telling another device its copy arrived: {e}");
        }
        Ok(file)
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

    /// End the channel: a goodbye, given [`BYE_LIMIT`] to leave, then the
    /// connection closed. The other device may already be gone; nothing is left
    /// open either way.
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
        self.conn.shut();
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
