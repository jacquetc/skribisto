// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Frames on a TCP connection, every wait bounded.
//!
//! A frame is its length, four bytes big-endian, then that many bytes. A length
//! over the limit the reader gives is refused before a byte of the frame is read
//! ([`LinkError::FrameTooLarge`]); a length of zero is no frame.
//!
//! The socket's own timeouts are [`POLL`]: no read or write blocks longer, and
//! between two tries every loop looks at the caller's cancel flag, at the session's
//! closed flag, and at its deadline on the session's [`Clock`].
//!
//! On Windows the socket never blocks ([`BLOCKS`]) and a try that found nothing to do
//! waits a moment itself: there a write whose timeout passes may have sent its bytes
//! all the same, and tried again would send them twice.

use crate::{Clock, IDLE_LIMIT, LinkError};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long one read or write of a socket blocks at most, and how often a session's
/// thread looks at its flags and its clock.
pub const POLL: Duration = Duration::from_millis(50);

/// Whether the socket waits by itself for up to [`POLL`] (see the module docs).
pub(crate) const BLOCKS: bool = !cfg!(windows);

/// How long a try that found nothing to do waits where the socket does not.
const PAUSE: Duration = Duration::from_millis(5);

/// Wait before the next try, where the socket itself did not.
fn pause() {
    if !BLOCKS {
        std::thread::sleep(PAUSE);
    }
}

/// The most plaintext one frame of a file carries.
pub const CHUNK_BYTES: usize = 32 * 1024;

/// The largest frame read once the handshake is over: a chunk, its message tag,
/// the 16-byte authentication tag, and room to spare. A frame announced larger is
/// refused unread.
pub const MAX_FRAME_BYTES: usize = CHUNK_BYTES + 64;

/// The largest frame read during the handshake.
pub(crate) const MAX_HANDSHAKE_FRAME: usize = 1024;

/// How long a read waits for the first byte of a frame. Whatever it is, the frame
/// itself must then come whole within [`IDLE_LIMIT`] of its first byte, and every
/// absolute limit of the connection holds throughout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// Until [`IDLE_LIMIT`] passes with no byte from the other device.
    Idle,
    /// Until this moment on the session's clock.
    Until(Instant),
}

/// One end of a connection.
///
/// Every wait on it is bounded three ways, all on the session's clock and all
/// absolute: the wait's own deadline (a frame's first byte, then the whole frame
/// within [`IDLE_LIMIT`] of it, never a new delay per byte, so a device that
/// trickles a byte at a time gains nothing), the connection's `limit` (a
/// handshake's, a guest's whole exchange), and the `transfer` under way (a copy
/// must come at a least pace). A device that sends slowly is cut by whichever comes
/// first.
pub(crate) struct Conn {
    stream: TcpStream,
    clock: Arc<dyn Clock>,
    /// Set when the session ends: whatever this connection is doing stops.
    closed: Arc<AtomicBool>,
    limit: Option<(Instant, &'static str)>,
    transfer: Option<Instant>,
    /// Whether the other device has sent at least one whole frame.
    spoke: bool,
}

impl Conn {
    pub(crate) fn new(
        stream: TcpStream,
        clock: Arc<dyn Clock>,
        closed: Arc<AtomicBool>,
    ) -> Result<Self, LinkError> {
        let set = |e| LinkError::io("setting up the connection", e);
        stream.set_nonblocking(!BLOCKS).map_err(set)?;
        stream.set_read_timeout(Some(POLL)).map_err(set)?;
        stream.set_write_timeout(Some(POLL)).map_err(set)?;
        stream.set_nodelay(true).map_err(set)?;
        Ok(Conn {
            stream,
            clock,
            closed,
            limit: None,
            transfer: None,
            spoke: false,
        })
    }

    /// Follow `closed` from now on instead of the flag it was made with: a
    /// connection that moves from an attempt to the session follows the session's.
    pub(crate) fn follow(&mut self, closed: Arc<AtomicBool>) {
        self.closed = closed;
    }

    /// Stop following the session's closed flag: what is still to be said on a
    /// connection the session handed back as it ended (a no, a goodbye) is said.
    pub(crate) fn detach(&mut self) {
        self.closed = Arc::new(AtomicBool::new(false));
    }

    /// Bound everything this connection does by `until` (`None`: no such bound).
    pub(crate) fn set_limit(&mut self, until: Option<(Instant, &'static str)>) {
        self.limit = until;
    }

    /// Bound the transfer under way by `until` (`None` once it is over).
    pub(crate) fn set_transfer(&mut self, until: Option<Instant>) {
        self.transfer = until;
    }

    /// Whether the other device has sent a whole frame on this connection.
    pub(crate) fn spoke(&self) -> bool {
        self.spoke
    }

    pub(crate) fn now(&self) -> Instant {
        self.clock.now()
    }

    /// The cancel flag, the closed flag and the connection's limits, looked at now.
    pub(crate) fn check(&self, cancel: &AtomicBool) -> Result<(), LinkError> {
        self.look(cancel, self.now() + IDLE_LIMIT, "the other device")
    }

    fn look(
        &self,
        cancel: &AtomicBool,
        deadline: Instant,
        waiting_for: &'static str,
    ) -> Result<(), LinkError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(LinkError::Cancelled);
        }
        if self.closed.load(Ordering::Relaxed) {
            return Err(LinkError::SessionClosed);
        }
        let now = self.clock.now();
        if let Some((until, what)) = self.limit
            && now >= until
        {
            return Err(LinkError::TimedOut { waiting_for: what });
        }
        if let Some(until) = self.transfer
            && now >= until
        {
            return Err(LinkError::TimedOut {
                waiting_for: "the copy, at the least pace a transfer is given",
            });
        }
        if now >= deadline {
            return Err(LinkError::TimedOut { waiting_for });
        }
        Ok(())
    }

    /// Write all of `buf` within `within` of now, absolutely.
    ///
    /// The flags and the limits are looked at only once the other side did not take
    /// it all at the first try: whoever calls looked at them just before it made
    /// what it sends, and what the connection takes at once leaves whole. A sealed
    /// message dropped between that look and its first byte would cost the channel
    /// every message after it (each is numbered), so a session that ends as a
    /// keep-alive leaves could not tell its guest no.
    fn write_all(
        &mut self,
        mut buf: &[u8],
        cancel: &AtomicBool,
        within: Duration,
    ) -> Result<(), LinkError> {
        let deadline = self.now() + within;
        #[cfg(test)]
        before_write();
        let mut first = true;
        while !buf.is_empty() {
            if !std::mem::take(&mut first) {
                self.look(cancel, deadline, "the other device to take what is sent")?;
            }
            match self.stream.write(buf) {
                Ok(0) => return Err(LinkError::PeerGone),
                Ok(n) => buf = &buf[n..],
                Err(e) if is_retry(&e) => pause(),
                Err(e) if is_gone(&e) => return Err(LinkError::PeerGone),
                Err(e) => return Err(LinkError::io("writing to the other device", e)),
            }
        }
        Ok(())
    }

    /// The next frame, of at most `limit` bytes: its first byte by the time `wait`
    /// says, all of it within [`IDLE_LIMIT`] of that first byte. A length over
    /// `limit` is refused before a byte of the body is read.
    pub(crate) fn read_frame(
        &mut self,
        limit: usize,
        cancel: &AtomicBool,
        wait: Wait,
        waiting_for: &'static str,
    ) -> Result<Vec<u8>, LinkError> {
        let mut frame = Frame {
            deadline: match wait {
                Wait::Idle => self.now() + IDLE_LIMIT,
                Wait::Until(at) => at,
            },
            started: false,
            waiting_for,
        };
        let mut header = [0u8; 4];
        self.fill(&mut header, cancel, &mut frame)?;
        let len = u32::from_be_bytes(header);
        if len as usize > limit {
            return Err(LinkError::FrameTooLarge {
                len: u64::from(len),
                limit: limit as u64,
            });
        }
        if len == 0 {
            return Err(LinkError::damaged("an empty frame"));
        }
        let mut body = vec![0u8; len as usize];
        self.fill(&mut body, cancel, &mut frame)?;
        self.spoke = true;
        Ok(body)
    }

    fn fill(
        &mut self,
        buf: &mut [u8],
        cancel: &AtomicBool,
        frame: &mut Frame,
    ) -> Result<(), LinkError> {
        let mut filled = 0;
        while filled < buf.len() {
            self.look(cancel, frame.deadline, frame.waiting_for)?;
            match self.stream.read(&mut buf[filled..]) {
                Ok(0) => return Err(LinkError::PeerGone),
                Ok(n) => {
                    filled += n;
                    if !frame.started {
                        // The frame has begun: all of it within IDLE_LIMIT of now,
                        // however its bytes come.
                        frame.started = true;
                        frame.deadline = self.now() + IDLE_LIMIT;
                    }
                }
                Err(e) if is_retry(&e) => pause(),
                Err(e) if is_gone(&e) => return Err(LinkError::PeerGone),
                Err(e) => return Err(LinkError::io("reading from the other device", e)),
            }
        }
        Ok(())
    }

    /// Send `body` as a frame, all of it taken within `within` of now.
    pub(crate) fn write_frame(
        &mut self,
        body: &[u8],
        cancel: &AtomicBool,
        within: Duration,
    ) -> Result<(), LinkError> {
        let len = u32::try_from(body.len())
            .map_err(|_| LinkError::damaged("a frame too long to be sent"))?;
        let mut frame = Vec::with_capacity(4 + body.len());
        frame.extend_from_slice(&len.to_be_bytes());
        frame.extend_from_slice(body);
        self.write_all(&frame, cancel, within)
    }

    /// Whether the other end has gone or has said something: it closed the
    /// connection, or bytes wait to be read. Looks without waiting and without
    /// taking anything.
    pub(crate) fn other_end_moved(&self) -> bool {
        if self.stream.set_nonblocking(true).is_err() {
            return true;
        }
        let mut byte = [0u8; 1];
        let moved = match self.stream.peek(&mut byte) {
            Ok(_) => true,
            Err(e) if e.kind() == ErrorKind::WouldBlock => false,
            Err(_) => true,
        };
        if self.stream.set_nonblocking(!BLOCKS).is_err() {
            return true;
        }
        moved
    }

    /// Whether a whole frame waits to be read, or the other end has gone (a read
    /// then says so at once). Looks without waiting and without taking anything: a
    /// frame that is still coming is left for a later look.
    ///
    /// For a wait on a writer, where a frame is a few bytes. What one look cannot
    /// see whole counts as still coming: the start of a frame whose sender has gone
    /// since, or a frame larger than the connection holds unread. Neither is honest
    /// there, and the wait ends on it as on silence.
    pub(crate) fn frame_ready(&self) -> bool {
        if self.stream.set_nonblocking(true).is_err() {
            return true;
        }
        let mut header = [0u8; 4];
        let ready = match self.stream.peek(&mut header) {
            Ok(0) => true,
            Ok(4) => {
                let len = u32::from_be_bytes(header) as usize;
                // Larger than any frame: the read refuses it unread, at once.
                if len > MAX_FRAME_BYTES {
                    true
                } else {
                    let mut whole = vec![0u8; 4 + len];
                    matches!(self.stream.peek(&mut whole), Ok(n) if n == whole.len())
                }
            }
            Ok(_) => false,
            Err(e) if is_retry(&e) => false,
            Err(_) => true,
        };
        if self.stream.set_nonblocking(!BLOCKS).is_err() {
            return true;
        }
        ready
    }

    /// End the connection in order: this side's writing first, then whatever the
    /// other side still sends is read and let go until it closes its end too, or
    /// `within` passes in all, however much still comes; then both ways. Its caller
    /// waits for that long at most. A socket closed with bytes it never read is
    /// reset rather than closed, and a reset can make the other side lose what this
    /// side sent last before it read it.
    pub(crate) fn close_after_reading(&mut self, within: Duration) {
        if let Err(e) = self.stream.shutdown(std::net::Shutdown::Write)
            && !matches!(
                e.kind(),
                ErrorKind::NotConnected | ErrorKind::ConnectionReset
            )
        {
            eprintln!("skrib: ending a connection to another device: {e}");
        }
        let until = Instant::now() + within;
        let mut sink = [0u8; 4096];
        while Instant::now() < until {
            match self.stream.read(&mut sink) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) if is_retry(&e) => pause(),
                Err(_) => break,
            }
        }
        self.shut();
    }

    /// For tests: a second handle on the connection.
    #[cfg(test)]
    pub(crate) fn stream_clone(&self) -> TcpStream {
        self.stream.try_clone().unwrap()
    }

    /// For tests: `body` as a frame, `between` run once its first half has left.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn write_in_two(
        &mut self,
        body: &[u8],
        between: &dyn Fn(),
    ) -> Result<(), LinkError> {
        let never = AtomicBool::new(false);
        let mut frame = (body.len() as u32).to_be_bytes().to_vec();
        frame.extend_from_slice(body);
        let (first, rest) = frame.split_at(frame.len() / 2);
        self.write_all(first, &never, IDLE_LIMIT)?;
        between();
        self.write_all(rest, &never, IDLE_LIMIT)
    }

    /// For tests: `bytes` as they are, no frame around them.
    #[cfg(test)]
    pub(crate) fn write_raw_bytes(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        self.write_all(bytes, &AtomicBool::new(false), IDLE_LIMIT)
    }

    /// For tests: a frame that announces `announced` bytes and carries `body`.
    #[cfg(test)]
    pub(crate) fn write_raw(
        &mut self,
        announced: u32,
        body: &[u8],
        cancel: &AtomicBool,
    ) -> Result<(), LinkError> {
        let mut frame = announced.to_be_bytes().to_vec();
        frame.extend_from_slice(body);
        self.write_all(&frame, cancel, IDLE_LIMIT)
    }

    /// End the connection both ways. It may already be ended by the other side, or
    /// reset: either way there is nothing left to end, so that answer is not an
    /// error to report.
    pub(crate) fn shut(&self) {
        if let Err(e) = self.stream.shutdown(std::net::Shutdown::Both)
            && !matches!(
                e.kind(),
                ErrorKind::NotConnected | ErrorKind::ConnectionReset
            )
        {
            eprintln!("skrib: ending a connection to another device: {e}");
        }
    }
}

/// The deadline of the frame being read.
struct Frame {
    deadline: Instant,
    started: bool,
    waiting_for: &'static str,
}

impl Drop for Conn {
    fn drop(&mut self) {
        self.shut();
    }
}

/// For tests: what runs just before bytes are handed to the connection.
#[cfg(test)]
pub(crate) static BEFORE_WRITE: std::sync::Mutex<Option<Box<dyn Fn() + Send>>> =
    std::sync::Mutex::new(None);

#[cfg(test)]
fn before_write() {
    let hook = BEFORE_WRITE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(hook) = hook.as_ref() {
        hook();
    }
}

fn is_retry(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
    )
}

fn is_gone(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::BrokenPipe
            | ErrorKind::UnexpectedEof
            | ErrorKind::NotConnected
    )
}
