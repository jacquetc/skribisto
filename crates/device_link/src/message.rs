// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What the two devices say to each other once the handshake is over.
//!
//! Each message is the plaintext of one encrypted frame: a type byte, then its
//! fields. Read strictly: a field out of range, bytes left over, or text that is
//! not UTF-8 is [`LinkError::TransferDamaged`]. The exchange, in order (version 2):
//!
//! 0. host → guest: [`Message::Label`], the host's name, under keys the code
//!    entered; guest → host: [`Message::Answer`], the guest's writer's answer about
//!    the host the handshake proved, bound to this session's handshake; for a no
//!    nothing else comes at all. While the guest's writer decides, and then the
//!    host's, both sides say [`Message::Judging`] every [`crate::KEEPALIVE_EVERY`]
//!    (`Channel::keep_alive`), and a side that hears nothing for
//!    [`crate::KEEPALIVES_UNHEARD`] of its own takes the connection as lost;
//! 1. host → guest: [`Message::Decision`] (the host's writer said yes or no);
//! 2. host → guest: [`Message::Offer`], what the host's copy is (its size among it);
//!    guest → host: its own [`Message::Offer`] (none for a device that has no copy
//!    yet);
//! 3. guest → host, when [`guest_sends_copy`]: host → guest [`Message::Take`], whether
//!    the host takes a copy of the size the offer announced, before a byte of it
//!    moves; for a yes, the copy, as [`Message::Chunk`]s
//!    and a [`Message::Trailer`]; host → guest: [`Message::Received`] once the copy
//!    is whole, checked and compared (every copy, either way, is acknowledged so),
//!    with a [`Message::Judging`] every [`crate::KEEPALIVE_EVERY`] while the
//!    comparison runs, and a [`Message::Bye`] in its place when the receiver keeps
//!    nothing;
//! 4. host → guest: [`Message::Verdict`], how the two stand as the host sees them
//!    and what comes next ([`Next`]); for [`Next::FileFollows`], an
//!    [`Message::Offer`], the guest's [`Message::Take`], and the host's copy;
//! 5. for [`Next::ReplyLater`], once the host's writer has decided:
//!    [`Message::Reply`], then for a result an [`Message::Offer`], the guest's
//!    [`Message::Take`], and the result.
//!
//! Every copy, either way, is announced with its size and taken only once its
//! receiver said it takes that size ([`Message::Take`]): a receiver refuses a copy
//! over its limit before a byte of it is sent.
//!
//! [`Message::Bye`] ends the exchange from either side at any step.

use crate::LinkError;
use crate::wire::CHUNK_BYTES;

const DECISION: u8 = 0x01;
const OFFER: u8 = 0x02;
const CHUNK: u8 = 0x03;
const TRAILER: u8 = 0x04;
const VERDICT: u8 = 0x05;
const REPLY: u8 = 0x06;
const BYE: u8 = 0x07;
const RECEIVED: u8 = 0x09;
const JUDGING: u8 = 0x0a;
const ANSWER: u8 = 0x0b;
const TAKE: u8 = 0x0c;
const LABEL: u8 = 0x0d;

/// The longest label a [`Message::Label`] carries, in bytes: the most a label of
/// `crate::MAX_LABEL_CHARS` characters takes in UTF-8.
pub const MAX_LABEL_BYTES: usize = 4 * crate::MAX_LABEL_CHARS;
/// The first message of the host after the handshake, which tells the guest its
/// code was taken. Internal to the handshake.
pub(crate) const READY: u8 = 0x08;

/// The longest text field of a message.
pub const MAX_FIELD_BYTES: usize = 128;

/// One message of the exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Decision(Decision),
    Offer(Offer),
    Chunk(Vec<u8>),
    Trailer([u8; 32]),
    Verdict(Verdict),
    Reply {
        has_result: bool,
    },
    /// The receiver of a copy has it whole and checked: the digest of its trailer,
    /// said back, and what it made of it ([`ReceiptSays`]). A sender takes a copy as
    /// sent only on this, and as taken only when it says [`ReceiptSays::Taken`].
    Received {
        digest: [u8; 32],
        says: ReceiptSays,
    },
    /// The receiver of a copy is still comparing it with its own: said every
    /// `KEEPALIVE_EVERY` until its receipt, so the sender can tell a receiver at work
    /// from one that stopped answering. Also said by both sides while a writer
    /// decides (`Channel::keep_alive`).
    Judging,
    /// The guest's writer's answer about the host the handshake proved: `send`
    /// when the guest goes on (its copy may follow), else no; `transcript` is the
    /// hash of this session's handshake as the guest has it, which the host checks
    /// against its own, so a yes counts only for the session it was given in.
    Answer {
        send: bool,
        transcript: [u8; 32],
    },
    /// What the host calls itself: its first transport message after READY, under
    /// keys the code entered, so only a guest that proved the code reads it. The
    /// bytes of the label, UTF-8, at most [`MAX_LABEL_BYTES`].
    Label(String),
    /// The receiver of a copy, once its offer came and before any byte of it: it
    /// takes a copy of that size, or refuses it as over `limit`, the most it takes.
    Take(Take),
    Bye,
}

/// What the receiver of a copy says of its size before any byte of it moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Take {
    /// Send it.
    Yes,
    /// It is over the most this side takes, `limit` bytes: do not send it.
    TooLarge { limit: u64 },
}

/// What the receiver of a copy made of it, said in its receipt, once it had the copy
/// whole and checked and had compared it with its own: what the sender may claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptSays {
    /// It reads, and the receiver takes it: it had no copy, or this one is newer, or
    /// both changed and the receiver's writer will decide (it is kept).
    Taken,
    /// It reads, and holds nothing the receiver lacks (the same state, or an earlier
    /// one): not kept.
    NothingNew,
    /// It reads, and is a copy of another project: not kept.
    OtherProject,
    /// It does not read as a project here: not kept.
    Unreadable,
    /// It is a project of a later version than the receiver's build reads: not kept.
    NeedsNewerVersion,
}

impl ReceiptSays {
    fn code(self) -> u8 {
        match self {
            ReceiptSays::Taken => 0,
            ReceiptSays::Unreadable => 1,
            ReceiptSays::NeedsNewerVersion => 2,
            ReceiptSays::NothingNew => 3,
            ReceiptSays::OtherProject => 4,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => ReceiptSays::Taken,
            1 => ReceiptSays::Unreadable,
            2 => ReceiptSays::NeedsNewerVersion,
            3 => ReceiptSays::NothingNew,
            4 => ReceiptSays::OtherProject,
            _ => return None,
        })
    }

    /// Whether the receiver keeps the copy.
    pub fn kept(self) -> bool {
        self == ReceiptSays::Taken
    }
}

/// The host's writer's answer to the guest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Accept,
    Decline,
}

/// What one side's copy is, or that it has none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Offer {
    pub copy: Option<CopyFacts>,
}

/// What a copy is, before any of it is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyFacts {
    /// Its length in bytes.
    pub size: u64,
    /// The name of the state it holds (`skrib_format::lineage::state_fingerprint`).
    pub state_fp: String,
    /// The project it is a copy of.
    pub unique_id: String,
}

/// How the host's copy and the guest's stand, as the host saw them, and what the
/// host sends next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verdict {
    pub relation: WireRelation,
    pub next: Next,
}

/// How the host's copy ("mine") and the guest's ("other") stand, as the host saw
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireRelation {
    /// Nothing was compared: the guest had no copy.
    None,
    Identical,
    OtherIsNewer,
    MineIsNewer,
    BothChanged,
    NoCommonState,
    DifferentProject,
    OtherUnreadable,
    OtherNeedsNewerVersion,
}

/// What the host sends after its verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Nothing: the exchange is over.
    Done,
    /// Its own copy, at once.
    FileFollows,
    /// A reply once its writer has decided ([`Message::Reply`]).
    ReplyLater,
}

/// Whether the guest sends its copy, by the rule both sides apply to the two
/// offers: only when it has one, the host has one of the same project, and the two
/// do not hold the same state.
pub fn guest_sends_copy(host: &Offer, guest: &Offer) -> bool {
    match (&host.copy, &guest.copy) {
        (Some(h), Some(g)) => h.unique_id == g.unique_id && h.state_fp != g.state_fp,
        _ => false,
    }
}

impl WireRelation {
    fn code(self) -> u8 {
        match self {
            WireRelation::None => 0,
            WireRelation::Identical => 1,
            WireRelation::OtherIsNewer => 2,
            WireRelation::MineIsNewer => 3,
            WireRelation::BothChanged => 4,
            WireRelation::NoCommonState => 5,
            WireRelation::DifferentProject => 6,
            WireRelation::OtherUnreadable => 7,
            WireRelation::OtherNeedsNewerVersion => 8,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => WireRelation::None,
            1 => WireRelation::Identical,
            2 => WireRelation::OtherIsNewer,
            3 => WireRelation::MineIsNewer,
            4 => WireRelation::BothChanged,
            5 => WireRelation::NoCommonState,
            6 => WireRelation::DifferentProject,
            7 => WireRelation::OtherUnreadable,
            8 => WireRelation::OtherNeedsNewerVersion,
            _ => return None,
        })
    }
}

impl Message {
    /// What the message is, for an error that says it came at the wrong step.
    pub fn name(&self) -> &'static str {
        match self {
            Message::Decision(_) => "a decision",
            Message::Offer(_) => "an offer",
            Message::Chunk(_) => "a piece of a copy",
            Message::Trailer(_) => "the end of a copy",
            Message::Verdict(_) => "a verdict",
            Message::Reply { .. } => "a reply",
            Message::Received { .. } => "a receipt",
            Message::Judging => "word that the copy is being compared",
            Message::Answer { .. } => "the guest's answer",
            Message::Take(_) => "word about the size of a copy",
            Message::Label(_) => "the host's name",
            Message::Bye => "a goodbye",
        }
    }

    pub(crate) fn encode(&self) -> Result<Vec<u8>, LinkError> {
        let mut out = Vec::new();
        match self {
            Message::Decision(d) => {
                out.push(DECISION);
                out.push(u8::from(*d == Decision::Accept));
            }
            Message::Offer(offer) => {
                out.push(OFFER);
                match &offer.copy {
                    None => out.push(0),
                    Some(facts) => {
                        out.push(1);
                        out.extend_from_slice(&facts.size.to_be_bytes());
                        put_text(&mut out, &facts.state_fp)?;
                        put_text(&mut out, &facts.unique_id)?;
                    }
                }
            }
            Message::Chunk(data) => {
                if data.is_empty() || data.len() > CHUNK_BYTES {
                    return Err(LinkError::damaged("a piece of a copy of the wrong size"));
                }
                out.push(CHUNK);
                out.extend_from_slice(data);
            }
            Message::Trailer(digest) => {
                out.push(TRAILER);
                out.extend_from_slice(digest);
            }
            Message::Verdict(v) => {
                out.push(VERDICT);
                out.push(v.relation.code());
                out.push(match v.next {
                    Next::Done => 0,
                    Next::FileFollows => 1,
                    Next::ReplyLater => 2,
                });
            }
            Message::Reply { has_result } => {
                out.push(REPLY);
                out.push(u8::from(*has_result));
            }
            Message::Received { digest, says } => {
                out.push(RECEIVED);
                out.extend_from_slice(digest);
                out.push(says.code());
            }
            Message::Judging => out.push(JUDGING),
            Message::Answer { send, transcript } => {
                out.push(ANSWER);
                out.push(u8::from(*send));
                out.extend_from_slice(transcript);
            }
            Message::Take(take) => {
                out.push(TAKE);
                let (code, limit) = match take {
                    Take::Yes => (0, 0),
                    Take::TooLarge { limit } => (1, *limit),
                };
                out.push(code);
                out.extend_from_slice(&limit.to_be_bytes());
            }
            Message::Label(label) => {
                if label.len() > MAX_LABEL_BYTES {
                    return Err(LinkError::damaged("a label longer than any is"));
                }
                out.push(LABEL);
                out.extend_from_slice(label.as_bytes());
            }
            Message::Bye => out.push(BYE),
        }
        Ok(out)
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, LinkError> {
        let (&kind, rest) = bytes
            .split_first()
            .ok_or_else(|| LinkError::damaged("an empty message"))?;
        let mut r = Reader { rest };
        let message = match kind {
            DECISION => Message::Decision(match r.byte()? {
                0 => Decision::Decline,
                1 => Decision::Accept,
                _ => return Err(LinkError::damaged("a decision that is neither yes nor no")),
            }),
            OFFER => Message::Offer(Offer {
                copy: match r.byte()? {
                    0 => None,
                    1 => Some(CopyFacts {
                        size: r.u64()?,
                        state_fp: r.text()?,
                        unique_id: r.text()?,
                    }),
                    _ => return Err(LinkError::damaged("an offer that does not read")),
                },
            }),
            CHUNK => {
                if rest.is_empty() || rest.len() > CHUNK_BYTES {
                    return Err(LinkError::damaged("a piece of a copy of the wrong size"));
                }
                r.rest = &[];
                Message::Chunk(rest.to_vec())
            }
            TRAILER => {
                let digest: [u8; 32] = r
                    .take(32)?
                    .try_into()
                    .map_err(|_| LinkError::damaged("a digest that is not 32 bytes"))?;
                Message::Trailer(digest)
            }
            VERDICT => Message::Verdict(Verdict {
                relation: WireRelation::from_code(r.byte()?)
                    .ok_or_else(|| LinkError::damaged("a verdict that does not read"))?,
                next: match r.byte()? {
                    0 => Next::Done,
                    1 => Next::FileFollows,
                    2 => Next::ReplyLater,
                    _ => return Err(LinkError::damaged("a verdict that does not read")),
                },
            }),
            REPLY => Message::Reply {
                has_result: match r.byte()? {
                    0 => false,
                    1 => true,
                    _ => return Err(LinkError::damaged("a reply that does not read")),
                },
            },
            RECEIVED => {
                let digest: [u8; 32] = r
                    .take(32)?
                    .try_into()
                    .map_err(|_| LinkError::damaged("a digest that is not 32 bytes"))?;
                let says = ReceiptSays::from_code(r.byte()?)
                    .ok_or_else(|| LinkError::damaged("a receipt that does not read"))?;
                Message::Received { digest, says }
            }
            JUDGING => Message::Judging,
            ANSWER => {
                let send = match r.byte()? {
                    0 => false,
                    1 => true,
                    _ => return Err(LinkError::damaged("an answer that is neither yes nor no")),
                };
                let transcript: [u8; 32] = r
                    .take(32)?
                    .try_into()
                    .map_err(|_| LinkError::damaged("a transcript that is not 32 bytes"))?;
                Message::Answer { send, transcript }
            }
            TAKE => {
                let code = r.byte()?;
                let limit = r.u64()?;
                Message::Take(match (code, limit) {
                    (0, 0) => Take::Yes,
                    (1, limit) => Take::TooLarge { limit },
                    _ => return Err(LinkError::damaged("word about a size that does not read")),
                })
            }
            LABEL => {
                if rest.len() > MAX_LABEL_BYTES {
                    return Err(LinkError::damaged("a label longer than any is"));
                }
                r.rest = &[];
                Message::Label(
                    String::from_utf8(rest.to_vec())
                        .map_err(|_| LinkError::damaged("a label that is not UTF-8"))?,
                )
            }
            BYE => Message::Bye,
            _ => return Err(LinkError::damaged("a message of no known type")),
        };
        if !r.rest.is_empty() {
            return Err(LinkError::damaged("a message longer than its fields"));
        }
        Ok(message)
    }
}

fn put_text(out: &mut Vec<u8>, text: &str) -> Result<(), LinkError> {
    let len = u8::try_from(text.len())
        .ok()
        .filter(|&l| usize::from(l) <= MAX_FIELD_BYTES)
        .ok_or_else(|| LinkError::damaged("a field too long to be sent"))?;
    out.push(len);
    out.extend_from_slice(text.as_bytes());
    Ok(())
}

struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], LinkError> {
        if self.rest.len() < n {
            return Err(LinkError::damaged("a message shorter than its fields"));
        }
        let (head, tail) = self.rest.split_at(n);
        self.rest = tail;
        Ok(head)
    }

    fn byte(&mut self) -> Result<u8, LinkError> {
        Ok(self.take(1)?[0])
    }

    fn u64(&mut self) -> Result<u64, LinkError> {
        let bytes: [u8; 8] = self
            .take(8)?
            .try_into()
            .map_err(|_| LinkError::damaged("a number that does not read"))?;
        Ok(u64::from_be_bytes(bytes))
    }

    fn text(&mut self) -> Result<String, LinkError> {
        let len = usize::from(self.byte()?);
        if len > MAX_FIELD_BYTES {
            return Err(LinkError::damaged("a field longer than any is"));
        }
        String::from_utf8(self.take(len)?.to_vec())
            .map_err(|_| LinkError::damaged("a field that is not UTF-8"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_message() -> Vec<Message> {
        let facts = CopyFacts {
            size: 1 << 40,
            state_fp: "ab".repeat(16),
            unique_id: "a-project".into(),
        };
        let mut messages = vec![
            Message::Decision(Decision::Accept),
            Message::Decision(Decision::Decline),
            Message::Offer(Offer { copy: None }),
            Message::Offer(Offer { copy: Some(facts) }),
            Message::Chunk(vec![7; CHUNK_BYTES]),
            Message::Chunk(vec![1]),
            Message::Trailer([9; 32]),
            Message::Received {
                digest: [8; 32],
                says: ReceiptSays::Taken,
            },
            Message::Received {
                digest: [7; 32],
                says: ReceiptSays::NeedsNewerVersion,
            },
            Message::Received {
                digest: [6; 32],
                says: ReceiptSays::NothingNew,
            },
            Message::Received {
                digest: [5; 32],
                says: ReceiptSays::OtherProject,
            },
            Message::Reply { has_result: true },
            Message::Reply { has_result: false },
            Message::Judging,
            Message::Answer {
                send: true,
                transcript: [4; 32],
            },
            Message::Answer {
                send: false,
                transcript: [3; 32],
            },
            Message::Take(Take::Yes),
            Message::Label("the desk".into()),
            Message::Label(String::new()),
            Message::Take(Take::TooLarge { limit: 8 << 30 }),
            Message::Bye,
        ];
        for relation in (0..=8).filter_map(WireRelation::from_code) {
            for next in [Next::Done, Next::FileFollows, Next::ReplyLater] {
                messages.push(Message::Verdict(Verdict { relation, next }));
            }
        }
        messages
    }

    #[test]
    fn every_message_reads_back() {
        for message in every_message() {
            let bytes = message.encode().unwrap();
            assert_eq!(Message::decode(&bytes).unwrap(), message);
        }
    }

    /// Whatever is cut off or added, a message reads as itself or not at all.
    #[test]
    fn a_message_cut_short_or_lengthened_does_not_read() {
        for message in every_message() {
            let bytes = message.encode().unwrap();
            if !matches!(message, Message::Chunk(_) | Message::Label(_)) {
                let mut longer = bytes.clone();
                longer.push(0);
                assert!(Message::decode(&longer).is_err(), "{message:?}");
            }
            for cut in 0..bytes.len() {
                if let Ok(read) = Message::decode(&bytes[..cut]) {
                    assert!(
                        matches!(read, Message::Chunk(_) | Message::Label(_)),
                        "{message:?} cut at {cut}"
                    );
                }
            }
        }
        assert!(Message::decode(&[0x7f]).is_err());
        assert!(Message::decode(&[DECISION, 2]).is_err());
        let mut answer = vec![ANSWER, 2];
        answer.extend([0; 32]);
        assert!(Message::decode(&answer).is_err());
        assert!(Message::decode(&[TAKE, 0, 0, 0, 0, 0, 0, 0, 0, 1]).is_err());
        assert!(Message::decode(&[TAKE, 2, 0, 0, 0, 0, 0, 0, 0, 0]).is_err());
        assert!(Message::decode(&[LABEL, 0xff, 0xfe]).is_err());
        let mut long = vec![LABEL];
        long.extend(vec![b'a'; MAX_LABEL_BYTES + 1]);
        assert!(Message::decode(&long).is_err());
        assert!(Message::decode(&[VERDICT, 9, 0]).is_err());
        assert!(Message::decode(&[OFFER, 1, 0, 0, 0, 0, 0, 0, 0, 1, 2, 0xff, 0xfe, 0]).is_err());
        let mut too_long = vec![CHUNK];
        too_long.extend(vec![0; CHUNK_BYTES + 1]);
        assert!(Message::decode(&too_long).is_err());
        assert!(Message::Chunk(Vec::new()).encode().is_err());
    }

    #[test]
    fn the_guest_sends_its_copy_only_when_it_is_needed() {
        let of = |fp: &str, id: &str| Offer {
            copy: Some(CopyFacts {
                size: 1,
                state_fp: fp.into(),
                unique_id: id.into(),
            }),
        };
        let none = Offer { copy: None };
        assert!(guest_sends_copy(&of("a", "p"), &of("b", "p")));
        assert!(!guest_sends_copy(&of("a", "p"), &of("a", "p")));
        assert!(!guest_sends_copy(&of("a", "p"), &of("b", "q")));
        assert!(!guest_sends_copy(&of("a", "p"), &none));
        assert!(!guest_sends_copy(&none, &of("a", "p")));
    }
}
