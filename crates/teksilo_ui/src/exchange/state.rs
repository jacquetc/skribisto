// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The exchange dialog as a state machine, with no window in it.
//!
//! [`Exchange::handle`] takes one [`Input`] (something the writer did, or the end
//! of a step of the backend) and returns the [`Effect`]s the controller runs: a
//! use case to call, an operation to cancel, a session to close. It never calls
//! anything itself, so every transition and every exit is a unit test.
//!
//! Four rules hold on every path, and the tests below walk each of them:
//!
//! - **The session is closed on every way out.** Whatever ends the exchange (an
//!   answer, a refusal, a cancel, the dialog closed, a "no") closes the session it
//!   had (`close_link`), once. A session the window holds is always one the dialog
//!   shows.
//! - **Nothing leaves before the writer's yes.** The host's copy is written before
//!   its code is shown (the dialog is modal: nothing is typed in this window
//!   meanwhile), and offered only after [`Input::Yes`], to the device
//!   [`Input::PeerCame`] named. The guest's copy is written before it reaches the
//!   host, and offered only after [`Input::Send`], to the host [`Input::Reached`]
//!   named; [`Input::DontSend`] closes the session, which tells the host no.
//! - **A cancel is a request.** It asks the running step to stop and says so; the
//!   dialog then waits for that step's single final result and reports the real
//!   ending, which may be a completed exchange.
//! - **A copy that came is not dropped by a reflex.** Leaving an ending that holds
//!   one asks first ([`Stage::ConfirmLeave`]). Handing it to the comparison closes
//!   the dialog only once the comparison has started ([`Stage::Comparing`]), and
//!   the ending is kept ([`Stage::HandedOver`]) until the copy is used or left.
//!   The ending that holds a copy not yet used nor left is read from the stage
//!   alone ([`Exchange::unleft`]): there is no second record of it to fall out
//!   of step.
//! - **Nothing sent, the other device still waits.** A serve or a reply the
//!   backend refuses before it takes the other device ([`still_waits`]) leaves the
//!   session open: the writer is asked again.

use frontend::link_management::{
    COPY_CHANGED_TAG, COPY_UNREADABLE_TAG, JoinLinkOutcome, JoinRelation, LinkJoinedDto,
    LinkPeerDto, LinkReachedDto, LinkRelation, LinkRepliedDto, LinkServedDto, NOT_CONFIRMED_TAG,
    OTHER_PROJECT_TAG, ReplyLinkOutcome, ServeLinkOutcome,
};

/// The note over an ending whose copy that came is no longer on this computer;
/// the view says it in words ([`Exchange::ended_note`]).
pub(crate) const COPY_GONE: &str = "[exchange-copy-gone]";

/// The tags `serve_link` answers with before it takes the other device
/// (`linking::serve`, before `take_confirmed`): what it offers does not read or
/// changed while it was copied (`snapshot`), or the device named is not the one
/// that came. The session is as it was, and the other device still waits. A cancel
/// while the copy is taken is not one of these: it ends the session
/// (`linking::snapshot_or_end`).
pub(crate) const SERVE_STILL_WAITS: [&str; 3] =
    [COPY_CHANGED_TAG, COPY_UNREADABLE_TAG, NOT_CONFIRMED_TAG];

/// The tags `reply_link` answers with before it takes the other device back
/// (`linking::reply`, before `take_parked`): the merged project does not read,
/// changed while it was copied, or is a copy of another project.
pub(crate) const REPLY_STILL_WAITS: [&str; 3] =
    [COPY_CHANGED_TAG, COPY_UNREADABLE_TAG, OTHER_PROJECT_TAG];

/// The tag `join_link` answers with before it takes the session reach_link
/// opened (`linking::join`, before the yes leaves): the host named is not the one
/// reached. The session is as it was, and the host still waits for this side's
/// answer. (The copy offered is taken by reach_link, before the host is reached.)
pub(crate) const JOIN_STILL_WAITS: [&str; 1] = [NOT_CONFIRMED_TAG];

/// Whether `error`, the failure of `step`, left the other device waiting with
/// nothing sent. Every other failure of a serve, a reply or a join came after the
/// other device was taken (or the session was already over): the exchange ends.
/// `[link-local-error]` is not one of these: the backend raises it before and
/// after the other device is taken alike.
pub(crate) fn still_waits(step: Step, error: &str) -> bool {
    let tags: &[&str] = match step {
        Step::Serve => &SERVE_STILL_WAITS,
        Step::Reply => &REPLY_STILL_WAITS,
        Step::Join => &JOIN_STILL_WAITS,
        _ => &[],
    };
    tags.iter()
        .any(|tag| frontend::common::refusal_tags::opens(error, tag))
}

/// Which side of an exchange this window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Role {
    /// It shows a code and waits for another device.
    Host,
    /// It enters the code another device shows.
    Guest,
}

/// The step a refusal came from. A tag is worded by the step it came from where its
/// meaning differs by step or by role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Step {
    /// `prepare_link`: the session and its codes.
    Prepare,
    /// `await_link_peer`: waiting for a device to come.
    Await,
    /// `write_shared_copy`, for the copy the host offers.
    WriteOffer,
    /// `serve_link`: the host's side of the exchange.
    Serve,
    /// `write_shared_copy`, for the merged project sent back.
    WriteResult,
    /// `reply_link`: the result of a merge, or nothing.
    Reply,
    /// `write_shared_copy`, for the copy the guest offers.
    WriteMine,
    /// `reach_link`: the guest reaches the host, and learns who it is.
    Reach,
    /// The guest's writer decides whether to send its copy to the host reached
    /// (no step of the backend runs): what ends the question then is said as such.
    Confirm,
    /// `join_link`: the guest's side of the exchange, once its writer said yes to
    /// the host.
    Join,
    /// `list_paired_devices`.
    List,
    /// `forget_paired_device`.
    Forget,
}

impl Step {
    /// The side the step is taken on; `None` for the list of devices, which is
    /// neither.
    pub(crate) fn role(self) -> Option<Role> {
        match self {
            Step::Prepare
            | Step::Await
            | Step::WriteOffer
            | Step::Serve
            | Step::WriteResult
            | Step::Reply => Some(Role::Host),
            Step::WriteMine | Step::Reach | Step::Confirm | Step::Join => Some(Role::Guest),
            Step::List | Step::Forget => None,
        }
    }

    /// Whether the step writes a copy of the project (`write_shared_copy`), whose
    /// refusals are the copies' own.
    pub(crate) fn writes_a_copy(self) -> bool {
        matches!(self, Step::WriteOffer | Step::WriteResult | Step::WriteMine)
    }
}

/// What the running step reports doing (`link_management::linking::PHASE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Phase {
    /// Started, nothing reported yet.
    #[default]
    Starting,
    /// Waiting for the other device: a guest, the host's writer.
    Waiting,
    /// This side's copy is being sent.
    Sending,
    /// The other side's copy is coming in.
    Receiving,
    /// The two copies are being compared.
    Comparing,
    /// The host's: a device is in, and its writer decides whether to send its copy.
    PeerDeciding,
}

impl Phase {
    /// The phase a progress message names; `None` for a message that names none
    /// (the operation's own "Starting…" and "completed").
    pub(crate) fn of(message: &str) -> Option<Phase> {
        use frontend::link_management::linking::{
            PHASE_COMPARING, PHASE_PEER_DECIDING, PHASE_RECEIVING, PHASE_SENDING, PHASE_WAITING,
        };
        match message {
            m if m == PHASE_PEER_DECIDING => Some(Phase::PeerDeciding),
            m if m == PHASE_WAITING => Some(Phase::Waiting),
            m if m == PHASE_SENDING => Some(Phase::Sending),
            m if m == PHASE_RECEIVING => Some(Phase::Receiving),
            m if m == PHASE_COMPARING => Some(Phase::Comparing),
            _ => None,
        }
    }
}

/// How far `join_link` reports being when it waits for the result of a merge
/// (`linking::exchange_as_guest`, the `ReplyLater` branch). It gets there only
/// after the host's receipt said it takes this device's copy (a merge is asked for
/// only of two copies that both changed, whose receipt is "taken"): from then on,
/// the host holds this device's version.
pub(crate) const JOIN_WAITS_FOR_MERGE_AT: f32 = 65.0;

/// The device on the other side, as the handshake proved it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Peer {
    /// What it calls itself.
    pub(crate) label: String,
    /// Whether this program exchanged with it before (by its key).
    pub(crate) known: bool,
    /// The label it was known under, when known and different; empty otherwise.
    pub(crate) known_as: String,
    /// Its key: the host's yes is given to this key, and to no other.
    pub(crate) key: String,
}

impl Peer {
    pub(crate) fn of(dto: &LinkPeerDto) -> Self {
        Self::from_parts(
            &dto.peer_label,
            dto.peer_known,
            &dto.peer_known_as,
            &dto.peer_key,
        )
    }

    /// The host that `reach_link` reached, as the guest's writer is asked about it.
    pub(crate) fn reached(dto: &LinkReachedDto) -> Self {
        Self::from_parts(
            &dto.peer_label,
            dto.peer_known,
            &dto.peer_known_as,
            &dto.peer_key,
        )
    }

    fn from_parts(label: &str, known: bool, known_as: &str, key: &str) -> Self {
        let known_as = if known && known_as != label {
            known_as.to_string()
        } else {
            String::new()
        };
        Self {
            label: label.to_string(),
            known,
            known_as,
            key: key.to_string(),
        }
    }
}

/// The codes the host shows. Its debug text shows neither code: the typed code
/// and the modules open the session.
#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct Shown {
    /// The QR code, without its quiet zone: `width` modules a side, row by row.
    pub(crate) width: usize,
    pub(crate) modules: Vec<bool>,
    /// The code to type, as the backend shows it (five groups of four).
    pub(crate) typed_code: String,
    /// The addresses listened on, each with the port, as they are typed
    /// (`192.168.1.20:41234`, `[fd12::5]:41234`).
    pub(crate) addresses: Vec<String>,
}

impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shown")
            .field("width", &self.width)
            .field("addresses", &self.addresses)
            .finish_non_exhaustive()
    }
}

/// A step running in the backend.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Running {
    pub(crate) step: Step,
    /// The long operation; `None` until it has started.
    pub(crate) op: Option<String>,
    pub(crate) phase: Phase,
    /// 0 to 100, as the step reports it.
    pub(crate) percent: f32,
    /// The writer asked it to stop; its final result has not come yet.
    pub(crate) cancel_requested: bool,
    /// The guest's: the host took this device's version
    /// ([`JOIN_WAITS_FOR_MERGE_AT`]).
    pub(crate) taken: bool,
}

impl Running {
    fn new(step: Step) -> Self {
        Self {
            step,
            op: None,
            phase: Phase::Starting,
            percent: 0.0,
            cancel_requested: false,
            taken: false,
        }
    }

    fn is(&self, op: &str) -> bool {
        self.op.as_deref() == Some(op)
    }
}

/// What the host's dialog says under the question of what to send back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DecideNote {
    /// The two were brought together on disk, and this window did not open the
    /// result (it holds something else): the result cannot be written from it.
    MergedNotShown,
    /// Writing the merged project for the other device failed, with this error.
    ResultNotWritten { error: String },
    /// The writer cancelled the writing of the merged project.
    ResultCancelled,
    /// Sending the merged project sent nothing, with this error, and the other
    /// device still waits.
    ResultNotSent { error: String },
    /// The comparison did not start, for this reason (as said).
    NotCompared { why: String },
}

/// How bringing the two together ended, as the copies feature tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MergeEnd {
    /// The merged project is in place at `target`; `shown` when this window
    /// reopened it.
    Merged { target: String, shown: bool },
    /// Nothing was brought together (the copies feature said why).
    NotMerged,
}

/// What follows when the writer confirms leaving a copy that came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Leave {
    /// The dialog closes.
    Close,
    /// A new code (host) or the fields again (guest).
    Again,
}

/// Where the dialog is.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Stage {
    /// The choice: show a code, enter one, or the devices exchanged with.
    Start,
    /// The host writes the copy it will offer, before its code is shown.
    Readying { run: Running },
    /// The host shows its codes and waits for a device.
    ShowingCode {
        shown: Shown,
        wait: Running,
        /// A device of another version of the exchange tried to connect, and was
        /// refused: said under the code, which still works.
        tried: bool,
    },
    /// A device came: the writer is asked whether to exchange with it. `unsent`:
    /// a yes already given sent nothing, with this error, and the device still
    /// waits.
    Asking { peer: Peer, unsent: Option<String> },
    /// The host exchanges.
    Hosting { peer: Peer, run: Running },
    /// Both changed: the other device waits for the result of a merge, or for
    /// nothing. `merged` once the project was brought together here.
    Deciding {
        peer: Peer,
        relation: LinkRelation,
        incoming: String,
        merged: bool,
        note: Option<DecideNote>,
    },
    /// The project is being brought together with the copy that came.
    Merging {
        peer: Peer,
        relation: LinkRelation,
        incoming: String,
    },
    /// Brought together: waiting for this window to show the merged project, so
    /// that the copy sent back is written from it.
    Reloading {
        peer: Peer,
        relation: LinkRelation,
        target: String,
        incoming: String,
    },
    /// The merged project is written, then sent (`with_result`), or nothing is
    /// sent.
    Replying {
        peer: Peer,
        relation: LinkRelation,
        run: Running,
        incoming: String,
        merged: bool,
        with_result: bool,
    },
    /// The guest types the address and the code.
    Entering { address: String, code: String },
    /// The guest's address and code are being read.
    Checking,
    /// The guest writes its copy, reaches the host, then exchanges. `peer`: the host
    /// reached, once the writer said yes to it.
    Joining { run: Running, peer: Option<Peer> },
    /// The guest reached the host `peer`: the writer is asked whether to send this
    /// project's copy to it. `unsent`: a yes already given sent nothing, with this
    /// error, and the host still waits.
    Confirming { peer: Peer, unsent: Option<String> },
    /// The exchange is over: what happened.
    Ended(Ending),
    /// The copy that came is handed to the comparison, which saves this project
    /// first: the dialog stays until the comparison has started, or says why it
    /// did not.
    Comparing { ending: Ending },
    /// The writer is leaving an ending that holds a copy that came: asked first.
    ConfirmLeave { ending: Ending, then: Leave },
    /// The dialog was closed.
    Closed,
    /// The dialog closed once the comparison of the copy that came started; the
    /// ending is kept, and the dialog opens on it again, until the copy is used
    /// or left.
    HandedOver { ending: Ending },
}

/// How an exchange ended, as the backend established it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ending {
    /// The host's exchange answered.
    Served {
        outcome: ServeLinkOutcome,
        relation: LinkRelation,
        peer: Peer,
        incoming: String,
        /// The size the guest announced for its copy; 0 for none.
        size: u64,
    },
    /// The host's reply answered.
    Replied {
        outcome: ReplyLinkOutcome,
        peer: Peer,
        /// What the writer chose to send: the merged project, or nothing.
        with_result: bool,
        /// The two were brought together in this project.
        merged: bool,
    },
    /// The guest's exchange answered.
    Joined {
        outcome: JoinLinkOutcome,
        relation: JoinRelation,
        peer: Peer,
        incoming: String,
        /// The size the host announced for its copy; 0 for none.
        size: u64,
    },
    /// A step failed, with its error (a tag opens it when it has one) and its
    /// whole account. `incoming` is a copy that came before and is still here;
    /// `merged` when this project holds the two brought together; `taken` when
    /// the other device had taken this device's version (the guest's).
    Refused {
        step: Step,
        error: String,
        detail: String,
        incoming: String,
        peer: Option<Peer>,
        merged: bool,
        taken: bool,
    },
    /// A step stopped at the writer's request with nothing past its point of no
    /// return. `incoming` and `merged` as for [`Ending::Refused`].
    Cancelled {
        step: Step,
        incoming: String,
        peer: Option<Peer>,
        merged: bool,
    },
    /// The writer said no to the device that came.
    Declined { peer: Peer },
    /// The guest's writer did not send this project's copy to the host it reached.
    /// `told`: whether the host was told so (`close_link` said it closed a session
    /// that was open), or `None` until that is known.
    Withheld { peer: Peer, told: Option<bool> },
}

impl Ending {
    pub(crate) fn role(&self) -> Role {
        match self {
            Ending::Served { .. } | Ending::Replied { .. } | Ending::Declined { .. } => Role::Host,
            Ending::Joined { .. } | Ending::Withheld { .. } => Role::Guest,
            Ending::Refused { step, .. } | Ending::Cancelled { step, .. } => {
                step.role().unwrap_or(Role::Host)
            }
        }
    }

    /// The copy the other device sent that this window may still bring in: the
    /// existing comparison decides what is done with it.
    pub(crate) fn incoming(&self) -> Option<&str> {
        let path = match self {
            Ending::Served { incoming, .. }
            | Ending::Joined { incoming, .. }
            | Ending::Refused { incoming, .. }
            | Ending::Cancelled { incoming, .. } => incoming.as_str(),
            Ending::Replied { .. } | Ending::Declined { .. } | Ending::Withheld { .. } => "",
        };
        (!path.is_empty()).then_some(path)
    }

    /// The device on the other side, when it is known.
    pub(crate) fn peer(&self) -> Option<&Peer> {
        match self {
            Ending::Served { peer, .. }
            | Ending::Replied { peer, .. }
            | Ending::Joined { peer, .. }
            | Ending::Declined { peer }
            | Ending::Withheld { peer, .. } => Some(peer),
            Ending::Refused { peer, .. } | Ending::Cancelled { peer, .. } => peer.as_ref(),
        }
    }

    /// The same ending, with no copy that came left to act on.
    pub(crate) fn without_incoming(&self) -> Ending {
        let mut ending = self.clone();
        match &mut ending {
            Ending::Served { incoming, .. }
            | Ending::Joined { incoming, .. }
            | Ending::Refused { incoming, .. }
            | Ending::Cancelled { incoming, .. } => incoming.clear(),
            Ending::Replied { .. } | Ending::Declined { .. } | Ending::Withheld { .. } => {}
        }
        ending
    }

    /// The size the other device announced for the copy that came, when one came.
    pub(crate) fn incoming_size(&self) -> Option<u64> {
        match self {
            Ending::Served { size, .. } | Ending::Joined { size, .. } if *size > 0 => {
                self.incoming().map(|_| *size)
            }
            _ => None,
        }
    }

    /// Whether this project holds the two brought together.
    pub(crate) fn merged(&self) -> bool {
        match self {
            Ending::Replied { merged, .. }
            | Ending::Refused { merged, .. }
            | Ending::Cancelled { merged, .. } => *merged,
            _ => false,
        }
    }
}

/// What the dialog gives the guest's exchange to open the session with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum JoinTarget {
    /// The full text of a code another device shows, pasted.
    Payload(String),
    /// An address (with its port) and the typed code.
    Typed { address: String, code: String },
}

/// The prefix of the text a code another device can read holds
/// (`device_link::payload`).
const PAYLOAD_PREFIX: &str = "skribisto-link:";

/// What the guest's two fields give: the full text of a code when the first field
/// holds one (pasted), else the address and the code as typed.
pub(crate) fn join_target(address: &str, code: &str) -> JoinTarget {
    let first = address.trim();
    if first
        .get(..PAYLOAD_PREFIX.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(PAYLOAD_PREFIX))
    {
        JoinTarget::Payload(first.to_string())
    } else {
        JoinTarget::Typed {
            address: first.to_string(),
            code: code.trim().to_string(),
        }
    }
}

/// Whether the guest's fields are filled enough to try: a pasted code, or an
/// address and a code.
pub(crate) fn may_connect(address: &str, code: &str) -> bool {
    match join_target(address, code) {
        JoinTarget::Payload(_) => true,
        JoinTarget::Typed { address, code } => !address.is_empty() && !code.is_empty(),
    }
}

/// Something the writer did, or the end of a step.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Input {
    /// *Show a code*.
    ShowCode,
    /// *Enter a code*.
    EnterCode,
    /// Back: to the choice from the guest's fields, or to the ending from the
    /// question of leaving a copy.
    Back,
    /// The host stops showing its code.
    Stop,
    /// The host's yes to the device that came.
    Yes,
    /// The host's no.
    No,
    /// *Cancel* while a step runs (a request).
    Cancel,
    /// *Close*, the dialog's own button (or Escape where it closes).
    Close,
    /// The writer confirms leaving the copy that came.
    Leave,
    /// The dialog was closed, by any path (its window included).
    Dismissed,
    /// *Compare and decide…*: the copy that came goes to the existing comparison.
    CompareReceived,
    /// *Send the merged project*, after a merge whose sending did not happen.
    SendMerged,
    /// *Send nothing back*.
    SendNothing,
    /// *Show a new code* (host) or *Try again* (guest), after an ending.
    Again,
    /// *Connect*, with the guest's two fields.
    Connect {
        address: String,
        code: String,
    },
    /// The guest's address and code read (`Ok`), or the refusal they got.
    Checked(Result<(), String>),
    /// The comparison of the copy that came started.
    CompareStarted,
    /// The comparison of the copy that came did not start: why, as said.
    CompareRefused(String),
    /// The copy that came is no longer on this computer: nothing to compare.
    CopyGone,
    /// The copy that came at this path was used: it replaced this project, was
    /// brought together with it, or was kept as a project of its own.
    ReceivedUsed {
        path: String,
    },
    /// The guest's yes to the host it reached: send this project's copy.
    Send,
    /// The guest's no: the copy is not sent, and the host is told.
    DontSend,
    /// The guest's session ended on its own while its writer decided (the host
    /// left, its time to wait ran out, the connection was lost): the backend's
    /// refusal, its session after the tag.
    GuestEnded {
        session: String,
        error: String,
    },
    /// The guest's no was said: `told` when `close_link` closed an open session.
    Withheld {
        told: bool,
    },
    /// `reach_link` answered: the host reached, and the guest's session.
    Reached {
        op: String,
        session: String,
        peer: Peer,
    },
    /// `prepare_link` answered.
    Prepared(Result<(String, Shown), String>),
    /// The long operation of the running step started (`Ok` with its id), or
    /// could not start.
    Started(Result<String, String>),
    /// The running step reported progress.
    Progress {
        op: String,
        phase: Option<Phase>,
        percent: f32,
    },
    /// `await_link_peer` answered: a device came.
    PeerCame {
        op: String,
        peer: Peer,
    },
    /// `write_shared_copy` wrote the copy at `path`.
    CopyWritten {
        op: String,
        path: String,
    },
    Served {
        op: String,
        dto: LinkServedDto,
    },
    Replied {
        op: String,
        dto: LinkRepliedDto,
    },
    Joined {
        op: String,
        dto: LinkJoinedDto,
    },
    /// The running step failed: its error and its whole account.
    Failed {
        op: String,
        error: String,
        detail: String,
    },
    /// The running step stopped at the writer's request.
    Cancelled {
        op: String,
    },
    /// The copies feature started writing the merge.
    MergeStarted,
    /// The copies feature finished, or gave up, bringing the two together.
    MergeEnded(MergeEnd),
    /// This window now shows the project at this path, freshly opened.
    WindowShows {
        path: String,
    },
}

/// What the controller does for the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Effect {
    /// Call `prepare_link`, and answer with [`Input::Prepared`].
    Prepare,
    /// Start `await_link_peer`, and answer with [`Input::Started`].
    Await { session: String },
    /// Start `write_shared_copy` into the exchange's scratch folder, the copy
    /// labelled `label`, and answer with [`Input::Started`].
    WriteCopy { label: String },
    /// Start `serve_link` with the writer's yes to `peer_key`.
    Serve {
        session: String,
        peer_key: String,
        offered: String,
    },
    /// Start `reply_link`; `result` empty to send nothing.
    Reply { session: String, result: String },
    /// Read the guest's address and code, and answer with [`Input::Checked`].
    Check { target: JoinTarget },
    /// Start `reach_link` with the guest's fields, offering the copy at `mine`.
    Reach { target: JoinTarget, mine: String },
    /// Start `join_link` with the writer's yes to `peer_key`.
    Join { session: String, peer_key: String },
    /// The guest's no: call `close_link` on its session, and answer with
    /// [`Input::Withheld`] whether the host was told.
    Withhold { session: String },
    /// Ask the long operation of a reach the dialog no longer waits for to stop,
    /// and close the session it hands back if it completes all the same.
    Abandon { op: String },
    /// Ask the long operation to stop.
    Cancel { op: String },
    /// Call `close_link`.
    Close { session: String },
    /// Hand the copy at `incoming`, sent by the device `from`, to the existing
    /// comparison, and answer with [`Input::CompareStarted`] or
    /// [`Input::CompareRefused`].
    Compare { incoming: String, from: String },
    /// Hand the copy at `incoming` to the existing comparison, the dialog staying
    /// open: what the writer brings together is sent back.
    Review { incoming: String, from: String },
    /// The window should look whether it shows the merged project already.
    LookAtWindow,
    /// Close the dialog.
    Dismiss,
    /// The copy that came at `incoming` is left: whatever kept it for this
    /// exchange lets it go.
    Release { incoming: String },
}

/// One exchange dialog's state.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Exchange {
    stage: Stage,
    /// The open session (the host's, or the guest's once it reached the host), until
    /// it is closed.
    session: Option<String>,
    /// The copy the host offers, written before its code was shown.
    offered: Option<String>,
    /// The guest's last fields, given back by *Try again* after a refusal.
    last_entry: (String, String),
    /// The end of a guest's session told before the reach that opened it had
    /// answered: applied as soon as it does, if it names that session.
    pending_end: Option<(String, String)>,
    /// What is said over an ending, when the comparison did not start.
    ended_note: Option<String>,
}

impl Default for Exchange {
    fn default() -> Self {
        Self::new()
    }
}

impl Exchange {
    pub(crate) fn new() -> Self {
        Self {
            stage: Stage::Start,
            session: None,
            offered: None,
            last_entry: (String::new(), String::new()),
            pending_end: None,
            ended_note: None,
        }
    }

    /// A dialog that opens on `ending`, whose copy was neither used nor left.
    pub(crate) fn showing(ending: Ending) -> Self {
        Self {
            stage: Stage::Ended(ending),
            ..Self::new()
        }
    }

    /// The ending whose copy that came is still here, neither used nor left: the
    /// one shown, the one being handed to the comparison, or the one handed to
    /// it. The stage is the only record of it.
    pub(crate) fn unleft(&self) -> Option<&Ending> {
        match &self.stage {
            Stage::Ended(ending)
            | Stage::ConfirmLeave { ending, .. }
            | Stage::Comparing { ending }
            | Stage::HandedOver { ending }
                if ending.incoming().is_some() =>
            {
                Some(ending)
            }
            _ => None,
        }
    }

    /// What is said over the ending shown, if anything.
    pub(crate) fn ended_note(&self) -> Option<&str> {
        self.ended_note.as_deref()
    }

    pub(crate) fn stage(&self) -> &Stage {
        &self.stage
    }

    /// For tests: whether an end of a guest's session waits for its reach.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn has_pending_end(&self) -> bool {
        self.pending_end.is_some()
    }

    /// The session the window holds open, if any.
    #[cfg(test)]
    pub(crate) fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    /// Whether the dialog is past its start and before its end: closing it now
    /// ends something.
    pub(crate) fn is_live(&self) -> bool {
        !matches!(
            self.stage,
            Stage::Start | Stage::Closed | Stage::HandedOver { .. }
        )
    }

    /// The long operation running, if any.
    pub(crate) fn running_op(&self) -> Option<&str> {
        self.running().and_then(|r| r.op.as_deref())
    }

    /// The step running, if any.
    pub(crate) fn running(&self) -> Option<&Running> {
        match &self.stage {
            Stage::Readying { run }
            | Stage::ShowingCode { wait: run, .. }
            | Stage::Hosting { run, .. }
            | Stage::Replying { run, .. }
            | Stage::Joining { run, .. } => Some(run),
            _ => None,
        }
    }

    fn running_mut(&mut self) -> Option<&mut Running> {
        match &mut self.stage {
            Stage::Readying { run }
            | Stage::ShowingCode { wait: run, .. }
            | Stage::Hosting { run, .. }
            | Stage::Replying { run, .. }
            | Stage::Joining { run, .. } => Some(run),
            _ => None,
        }
    }

    /// Whether `op` is the operation of the running step.
    fn runs(&self, op: &str) -> bool {
        self.running().is_some_and(|r| r.is(op))
    }

    /// The session's close, once: every way out goes through here.
    fn close(&mut self, effects: &mut Vec<Effect>) {
        if let Some(session) = self.session.take() {
            effects.push(Effect::Close { session });
        }
    }

    /// End with `ending`, the session closed. The guest's code is kept only for a
    /// try after a refusal or a no.
    fn end(&mut self, ending: Ending, effects: &mut Vec<Effect>) {
        self.close(effects);
        self.offered = None;
        self.pending_end = None;
        let keep_fields = matches!(
            ending,
            Ending::Refused { .. } | Ending::Cancelled { .. } | Ending::Withheld { .. }
        ) || matches!(
            ending,
            Ending::Joined {
                outcome: JoinLinkOutcome::Declined,
                ..
            }
        );
        if !keep_fields {
            self.last_entry = (String::new(), String::new());
        }
        self.stage = Stage::Ended(ending);
    }

    /// The guest's question ends on its own (the backend's refusal `error`): the
    /// ending says why, at the step of the question.
    fn question_ended(&mut self, error: String, effects: &mut Vec<Effect>) {
        if let Stage::Confirming { peer, .. } = &self.stage {
            let peer = peer.clone();
            self.end(
                Ending::Refused {
                    step: Step::Confirm,
                    detail: error.clone(),
                    error,
                    incoming: String::new(),
                    peer: Some(peer),
                    merged: false,
                    taken: false,
                },
                effects,
            );
        }
    }

    /// Whether a new code may be asked for from here.
    fn may_start_host(&self) -> bool {
        matches!(self.stage, Stage::Start)
    }

    /// Take `input`; the effects to run, in order.
    pub(crate) fn handle(&mut self, input: Input) -> Vec<Effect> {
        let mut effects = Vec::new();
        match input {
            Input::Dismissed => {
                if let Some(run) = self.running()
                    && let Some(op) = run.op.clone()
                {
                    // A reach completes with a session held: one nobody waits for is
                    // closed when it comes.
                    effects.push(if run.step == Step::Reach {
                        Effect::Abandon { op }
                    } else {
                        Effect::Cancel { op }
                    });
                }
                self.close(&mut effects);
                self.offered = None;
                self.pending_end = None;
                self.last_entry = (String::new(), String::new());
                self.stage = match &self.stage {
                    // Handed over, or being handed over: the comparison goes on,
                    // and the ending is kept.
                    Stage::Comparing { ending } | Stage::HandedOver { ending } => {
                        Stage::HandedOver {
                            ending: ending.clone(),
                        }
                    }
                    // Closed by another path than its buttons (its window): what
                    // came is left with it.
                    Stage::Ended(ending) | Stage::ConfirmLeave { ending, .. } => {
                        if let Some(incoming) = ending.incoming() {
                            effects.push(Effect::Release {
                                incoming: incoming.to_string(),
                            });
                        }
                        Stage::Closed
                    }
                    _ => Stage::Closed,
                };
            }
            Input::ShowCode => {
                if self.may_start_host() {
                    self.start_host(&mut effects);
                }
            }
            Input::EnterCode => {
                if matches!(self.stage, Stage::Start) {
                    self.stage = Stage::Entering {
                        address: String::new(),
                        code: String::new(),
                    };
                }
            }
            Input::Again => match &self.stage {
                Stage::Ended(ending) if ending.incoming().is_some() => {
                    self.stage = Stage::ConfirmLeave {
                        ending: ending.clone(),
                        then: Leave::Again,
                    };
                }
                Stage::Ended(ending) => {
                    let role = ending.role();
                    self.again(role, &mut effects);
                }
                _ => {}
            },
            Input::Close => match &self.stage {
                Stage::Ended(ending) if ending.incoming().is_some() => {
                    self.stage = Stage::ConfirmLeave {
                        ending: ending.clone(),
                        then: Leave::Close,
                    };
                }
                Stage::Start | Stage::Ended(_) => effects.push(Effect::Dismiss),
                _ => {}
            },
            Input::Leave => {
                if let Stage::ConfirmLeave { ending, then } = &self.stage {
                    let (role, then) = (ending.role(), *then);
                    if let Some(incoming) = ending.incoming() {
                        effects.push(Effect::Release {
                            incoming: incoming.to_string(),
                        });
                    }
                    match then {
                        Leave::Close => {
                            self.stage = Stage::Closed;
                            effects.push(Effect::Dismiss);
                        }
                        Leave::Again => self.again(role, &mut effects),
                    }
                }
            }
            Input::Back => match &self.stage {
                Stage::Entering { .. } => self.stage = Stage::Start,
                Stage::ConfirmLeave { ending, .. } => self.stage = Stage::Ended(ending.clone()),
                _ => {}
            },
            Input::Prepared(answer) => {
                // Asked by a copy just written, and from nowhere else; a session
                // opened meanwhile is never left open unseen.
                let asked = matches!(&self.stage, Stage::Readying { .. }) && self.offered.is_some();
                let cancelled = self.running().is_some_and(|r| r.cancel_requested);
                match answer {
                    // Cancelled while the session was being opened: it is closed
                    // at once, nothing having listened for anyone.
                    Ok((session, _)) if asked && cancelled => {
                        effects.push(Effect::Close { session });
                        self.end(
                            Ending::Cancelled {
                                step: Step::WriteOffer,
                                incoming: String::new(),
                                peer: None,
                                merged: false,
                            },
                            &mut effects,
                        );
                    }
                    Ok((session, shown)) if asked => {
                        self.session = Some(session.clone());
                        self.stage = Stage::ShowingCode {
                            shown,
                            wait: Running::new(Step::Await),
                            tried: false,
                        };
                        effects.push(Effect::Await { session });
                    }
                    Ok((session, _)) => effects.push(Effect::Close { session }),
                    Err(error) if asked => self.end(
                        Ending::Refused {
                            step: Step::Prepare,
                            detail: error.clone(),
                            error,
                            incoming: String::new(),
                            peer: None,
                            merged: false,
                            taken: false,
                        },
                        &mut effects,
                    ),
                    Err(_) => {}
                }
            }
            Input::Started(started) => self.started(started, &mut effects),
            Input::Progress { op, phase, percent } => {
                if let Some(run) = self.running_mut()
                    && run.is(&op)
                {
                    if let Some(phase) = phase {
                        run.phase = phase;
                    }
                    run.percent = percent.clamp(0.0, 100.0);
                    if run.step == Step::Join
                        && run.phase == Phase::Waiting
                        && run.percent >= JOIN_WAITS_FOR_MERGE_AT
                    {
                        run.taken = true;
                    }
                }
            }
            Input::Stop => {
                if let Stage::ShowingCode { wait, .. } = &self.stage {
                    if let Some(op) = &wait.op {
                        effects.push(Effect::Cancel { op: op.clone() });
                    }
                    self.close(&mut effects);
                    self.offered = None;
                    self.stage = Stage::Start;
                }
            }
            Input::PeerCame { op, peer } => {
                if let Stage::ShowingCode { wait, .. } = &self.stage
                    && wait.is(&op)
                {
                    // The codes are no longer shown, nor kept.
                    self.stage = Stage::Asking { peer, unsent: None };
                }
            }
            Input::Yes => {
                if let Stage::Asking { peer, .. } = &self.stage {
                    let peer = peer.clone();
                    match (self.session.clone(), self.offered.clone()) {
                        (Some(session), Some(offered)) => {
                            effects.push(Effect::Serve {
                                session,
                                peer_key: peer.key.clone(),
                                offered,
                            });
                            self.stage = Stage::Hosting {
                                peer,
                                run: Running::new(Step::Serve),
                            };
                        }
                        // The copy offered was refused: it is written again
                        // first, then offered.
                        (Some(_), None) => {
                            effects.push(Effect::WriteCopy {
                                label: peer.label.clone(),
                            });
                            self.stage = Stage::Hosting {
                                peer,
                                run: Running::new(Step::WriteOffer),
                            };
                        }
                        (None, _) => {}
                    }
                }
            }
            Input::No => {
                if let Stage::Asking { peer, .. } = &self.stage {
                    let peer = peer.clone();
                    // Closing tells the device that waits no.
                    self.end(Ending::Declined { peer }, &mut effects);
                }
            }
            Input::Connect { address, code } => {
                if matches!(self.stage, Stage::Entering { .. }) && may_connect(&address, &code) {
                    self.last_entry = (address.clone(), code.clone());
                    effects.push(Effect::Check {
                        target: join_target(&address, &code),
                    });
                    self.stage = Stage::Checking;
                }
            }
            Input::Checked(answer) => {
                if matches!(self.stage, Stage::Checking) {
                    match answer {
                        Ok(()) => {
                            effects.push(Effect::WriteCopy {
                                label: String::new(),
                            });
                            self.stage = Stage::Joining {
                                run: Running::new(Step::WriteMine),
                                peer: None,
                            };
                        }
                        Err(error) => self.end(
                            Ending::Refused {
                                step: Step::Join,
                                detail: error.clone(),
                                error,
                                incoming: String::new(),
                                peer: None,
                                merged: false,
                                taken: false,
                            },
                            &mut effects,
                        ),
                    }
                }
            }
            Input::CopyWritten { op, path } => self.copy_written(&op, path, &mut effects),
            Input::Served { op, dto } => {
                if let Stage::Hosting { peer, run } = &self.stage
                    && run.is(&op)
                {
                    let peer = Peer {
                        label: if dto.peer_label.is_empty() {
                            peer.label.clone()
                        } else {
                            dto.peer_label.clone()
                        },
                        ..peer.clone()
                    };
                    let waits = dto.outcome == ServeLinkOutcome::Received
                        && matches!(
                            dto.relation,
                            LinkRelation::BothChanged | LinkRelation::NoCommonState
                        );
                    if waits {
                        // The session stays open: the other device waits for what
                        // the writer decides.
                        self.stage = Stage::Deciding {
                            peer,
                            relation: dto.relation,
                            incoming: dto.incoming_path,
                            merged: false,
                            note: None,
                        };
                    } else {
                        self.end(
                            Ending::Served {
                                outcome: dto.outcome,
                                relation: dto.relation,
                                peer,
                                incoming: dto.incoming_path,
                                size: dto.peer_copy_size,
                            },
                            &mut effects,
                        );
                    }
                }
            }
            Input::Replied { op, dto } => {
                if let Stage::Replying {
                    peer,
                    run,
                    with_result,
                    merged,
                    ..
                } = &self.stage
                    && run.step == Step::Reply
                    && run.is(&op)
                {
                    let ending = Ending::Replied {
                        outcome: dto.outcome,
                        peer: peer.clone(),
                        with_result: *with_result,
                        merged: *merged,
                    };
                    self.end(ending, &mut effects);
                }
            }
            Input::Joined { op, dto } => {
                if let Stage::Joining { run, peer } = &self.stage
                    && run.step == Step::Join
                    && run.is(&op)
                {
                    let peer = Peer {
                        label: dto.peer_label.clone(),
                        known: dto.peer_known,
                        known_as: peer
                            .as_ref()
                            .map(|p| p.known_as.clone())
                            .unwrap_or_default(),
                        key: dto.peer_key.clone(),
                    };
                    self.end(
                        Ending::Joined {
                            outcome: dto.outcome,
                            relation: dto.relation,
                            peer,
                            incoming: dto.incoming_path,
                            size: dto.peer_copy_size,
                        },
                        &mut effects,
                    );
                }
            }
            Input::Reached { op, session, peer } => {
                if let Stage::Joining { run, .. } = &self.stage
                    && run.step == Step::Reach
                    && run.is(&op)
                {
                    if run.cancel_requested {
                        // Reached as the cancel was asked: the session is closed at
                        // once, which tells the host no.
                        effects.push(Effect::Close { session });
                        self.end(
                            Ending::Cancelled {
                                step: Step::Reach,
                                incoming: String::new(),
                                peer: Some(peer),
                                merged: false,
                            },
                            &mut effects,
                        );
                    } else {
                        self.session = Some(session.clone());
                        self.stage = Stage::Confirming { peer, unsent: None };
                        // Its end came before it: the question is taken down at once.
                        if let Some((ended, error)) = self.pending_end.take()
                            && ended == session
                        {
                            self.question_ended(error, &mut effects);
                        }
                    }
                }
            }
            Input::Send => {
                if let Stage::Confirming { peer, .. } = &self.stage
                    && let Some(session) = self.session.clone()
                {
                    let peer = peer.clone();
                    effects.push(Effect::Join {
                        session,
                        peer_key: peer.key.clone(),
                    });
                    self.stage = Stage::Joining {
                        run: Running::new(Step::Join),
                        peer: Some(peer),
                    };
                }
            }
            Input::DontSend => {
                if let Stage::Confirming { peer, .. } = &self.stage
                    && let Some(session) = self.session.take()
                {
                    let peer = peer.clone();
                    // Closing tells the host no, if its session is still there: the
                    // ending says which, once close_link has said.
                    effects.push(Effect::Withhold { session });
                    self.end(Ending::Withheld { peer, told: None }, &mut effects);
                }
            }
            Input::Withheld { told } => {
                if let Stage::Ended(Ending::Withheld { told: said, .. }) = &mut self.stage
                    && said.is_none()
                {
                    *said = Some(told);
                }
            }
            Input::GuestEnded { session, error } => match &self.stage {
                Stage::Confirming { .. } if self.session.as_deref() == Some(session.as_str()) => {
                    self.question_ended(error, &mut effects);
                }
                // The reach has not answered yet: kept until it does.
                Stage::Joining { run, .. } if run.step == Step::Reach => {
                    self.pending_end = Some((session, error));
                }
                _ => {}
            },
            Input::Failed { op, error, detail } => self.failed(&op, error, detail, &mut effects),
            Input::Cancelled { op } => self.cancelled(&op, &mut effects),
            Input::Cancel => {
                if let Some(run) = self.running_mut()
                    && run.step != Step::Await
                {
                    run.cancel_requested = true;
                    if let Some(op) = run.op.clone() {
                        effects.push(Effect::Cancel { op });
                    }
                    // Not started yet: the request is kept, and made as soon as
                    // the step has an id.
                }
            }
            Input::CompareReceived => match &self.stage {
                Stage::Ended(ending) | Stage::ConfirmLeave { ending, .. } => {
                    if let Some(incoming) = ending.incoming() {
                        // The dialog stays until the comparison has started (it
                        // saves this project first): a comparison that does not
                        // start is said here, with the copy still at hand.
                        effects.push(Effect::Compare {
                            incoming: incoming.to_string(),
                            from: ending.peer().map(|p| p.label.clone()).unwrap_or_default(),
                        });
                        self.stage = Stage::Comparing {
                            ending: ending.clone(),
                        };
                    }
                }
                // Never against a project that already holds the merge.
                Stage::Deciding {
                    incoming,
                    peer,
                    merged: false,
                    ..
                } => effects.push(Effect::Review {
                    incoming: incoming.clone(),
                    from: peer.label.clone(),
                }),
                _ => {}
            },
            Input::CompareStarted => {
                if let Stage::Comparing { ending } = &self.stage {
                    // What the comparison answers is shown over the window. The
                    // ending is kept: the dialog opens on it again until its
                    // copy is used or left.
                    let ending = ending.clone();
                    effects.push(Effect::Dismiss);
                    self.stage = Stage::HandedOver { ending };
                }
            }
            Input::CompareRefused(why) => match &self.stage {
                Stage::Comparing { ending } => {
                    self.stage = Stage::Ended(ending.clone());
                    self.ended_note = Some(why);
                    return effects;
                }
                Stage::Deciding {
                    peer,
                    relation,
                    incoming,
                    merged: false,
                    ..
                } => {
                    self.stage = Stage::Deciding {
                        peer: peer.clone(),
                        relation: relation.clone(),
                        incoming: incoming.clone(),
                        merged: false,
                        note: Some(DecideNote::NotCompared { why }),
                    };
                }
                _ => {}
            },
            Input::CopyGone => {
                if let Stage::Comparing { ending } = &self.stage {
                    self.stage = Stage::Ended(ending.without_incoming());
                    self.ended_note = Some(COPY_GONE.to_string());
                    return effects;
                }
            }
            Input::ReceivedUsed { path } => {
                // Used: it replaced this project, was brought together with it, or
                // was kept as a project of its own. Nothing is left to come back
                // to, wherever the ending is: handed over (the dialog closed), or
                // shown again. On the decision (the other device waiting) the copy
                // is never "unleft", and its folder is where the reply is written.
                if self.unleft().and_then(Ending::incoming) == Some(path.as_str()) {
                    self.stage = match &self.stage {
                        Stage::HandedOver { .. } => Stage::Closed,
                        Stage::Ended(ending)
                        | Stage::ConfirmLeave { ending, .. }
                        | Stage::Comparing { ending } => Stage::Ended(ending.without_incoming()),
                        other => other.clone(),
                    };
                    effects.push(Effect::Release { incoming: path });
                }
            }
            Input::SendMerged => {
                if let Stage::Deciding {
                    peer,
                    relation,
                    incoming,
                    merged: true,
                    note,
                } = &self.stage
                    && note.as_ref() != Some(&DecideNote::MergedNotShown)
                    && self.session.is_some()
                {
                    effects.push(Effect::WriteCopy {
                        label: peer.label.clone(),
                    });
                    self.stage = Stage::Replying {
                        peer: peer.clone(),
                        relation: relation.clone(),
                        run: Running::new(Step::WriteResult),
                        incoming: incoming.clone(),
                        merged: true,
                        with_result: true,
                    };
                }
            }
            Input::SendNothing => {
                let decided = match &self.stage {
                    Stage::Deciding {
                        peer,
                        relation,
                        incoming,
                        merged,
                        ..
                    } => Some((peer.clone(), relation.clone(), incoming.clone(), *merged)),
                    Stage::Reloading {
                        peer,
                        relation,
                        incoming,
                        ..
                    } => Some((peer.clone(), relation.clone(), incoming.clone(), true)),
                    _ => None,
                };
                if let (Some((peer, relation, incoming, merged)), Some(session)) =
                    (decided, self.session.clone())
                {
                    effects.push(Effect::Reply {
                        session,
                        result: String::new(),
                    });
                    self.stage = Stage::Replying {
                        peer,
                        relation,
                        run: Running::new(Step::Reply),
                        incoming,
                        merged,
                        with_result: false,
                    };
                }
            }
            Input::MergeStarted => {
                if let Stage::Deciding {
                    peer,
                    relation,
                    incoming,
                    merged: false,
                    ..
                } = &self.stage
                {
                    self.stage = Stage::Merging {
                        peer: peer.clone(),
                        relation: relation.clone(),
                        incoming: incoming.clone(),
                    };
                }
            }
            Input::MergeEnded(end) => {
                if let Stage::Merging {
                    peer,
                    relation,
                    incoming,
                } = &self.stage
                {
                    let (peer, relation, incoming) =
                        (peer.clone(), relation.clone(), incoming.clone());
                    self.stage = match end {
                        MergeEnd::Merged {
                            target,
                            shown: true,
                        } => {
                            // The window may show it already.
                            effects.push(Effect::LookAtWindow);
                            Stage::Reloading {
                                peer,
                                relation,
                                target,
                                incoming,
                            }
                        }
                        MergeEnd::Merged { shown: false, .. } => Stage::Deciding {
                            peer,
                            relation,
                            incoming,
                            merged: true,
                            note: Some(DecideNote::MergedNotShown),
                        },
                        MergeEnd::NotMerged => Stage::Deciding {
                            peer,
                            relation,
                            incoming,
                            merged: false,
                            note: None,
                        },
                    };
                }
            }
            Input::WindowShows { path } => {
                if let Stage::Reloading {
                    peer,
                    relation,
                    target,
                    incoming,
                } = &self.stage
                    && *target == path
                {
                    effects.push(Effect::WriteCopy {
                        label: peer.label.clone(),
                    });
                    self.stage = Stage::Replying {
                        peer: peer.clone(),
                        relation: relation.clone(),
                        run: Running::new(Step::WriteResult),
                        incoming: incoming.clone(),
                        merged: true,
                        with_result: true,
                    };
                }
            }
        }
        if !matches!(self.stage, Stage::Ended(_)) {
            self.ended_note = None;
        }
        effects
    }

    /// The host's first step: the copy it will offer, written now (nothing is
    /// typed in this window while the dialog is up), then the code.
    fn start_host(&mut self, effects: &mut Vec<Effect>) {
        self.offered = None;
        effects.push(Effect::WriteCopy {
            label: String::new(),
        });
        self.stage = Stage::Readying {
            run: Running::new(Step::WriteOffer),
        };
    }

    /// *Show a new code* or *Try again*, by role.
    fn again(&mut self, role: Role, effects: &mut Vec<Effect>) {
        match role {
            Role::Host => self.start_host(effects),
            Role::Guest => {
                let (address, code) = self.last_entry.clone();
                self.stage = Stage::Entering { address, code };
            }
        }
    }

    /// The running step's operation started, or could not.
    fn started(&mut self, started: Result<String, String>, effects: &mut Vec<Effect>) {
        let Some(run) = self.running_mut() else {
            // Nothing waits for it any more (the dialog was closed meanwhile): it
            // is stopped.
            if let Ok(op) = started {
                effects.push(Effect::Cancel { op });
            }
            return;
        };
        if run.op.is_some() {
            if let Ok(op) = started {
                effects.push(Effect::Cancel { op });
            }
            return;
        }
        match started {
            Ok(op) => {
                if run.cancel_requested {
                    effects.push(Effect::Cancel { op: op.clone() });
                }
                run.op = Some(op);
            }
            Err(error) => {
                let step = run.step;
                // The operation never ran: as a failure of its step.
                self.fail_step(step, error.clone(), error, effects);
            }
        }
    }

    /// The copy `write_shared_copy` wrote: the next step offers it.
    fn copy_written(&mut self, op: &str, path: String, effects: &mut Vec<Effect>) {
        if !self.runs(op) {
            return;
        }
        let cancel_requested = self.running().is_some_and(|r| r.cancel_requested);
        match &self.stage {
            Stage::Readying { run } if run.step == Step::WriteOffer => {
                if cancel_requested {
                    self.end(
                        Ending::Cancelled {
                            step: Step::WriteOffer,
                            incoming: String::new(),
                            peer: None,
                            merged: false,
                        },
                        effects,
                    );
                    return;
                }
                self.offered = Some(path);
                effects.push(Effect::Prepare);
            }
            Stage::Hosting { peer, run } if run.step == Step::WriteOffer => {
                let peer = peer.clone();
                let Some(session) = self.session.clone() else {
                    return;
                };
                if cancel_requested {
                    self.end(
                        Ending::Cancelled {
                            step: Step::Serve,
                            incoming: String::new(),
                            peer: Some(peer),
                            merged: false,
                        },
                        effects,
                    );
                    return;
                }
                self.offered = Some(path.clone());
                effects.push(Effect::Serve {
                    session,
                    peer_key: peer.key.clone(),
                    offered: path,
                });
                self.stage = Stage::Hosting {
                    peer,
                    run: Running::new(Step::Serve),
                };
            }
            Stage::Replying {
                peer,
                relation,
                run,
                incoming,
                merged,
                ..
            } if run.step == Step::WriteResult => {
                let (peer, relation, incoming, merged) =
                    (peer.clone(), relation.clone(), incoming.clone(), *merged);
                let Some(session) = self.session.clone() else {
                    return;
                };
                if cancel_requested {
                    // Written before the cancel reached it: nothing is sent, and the
                    // writer is asked again.
                    self.stage = Stage::Deciding {
                        peer,
                        relation,
                        incoming,
                        merged,
                        note: Some(DecideNote::ResultCancelled),
                    };
                    return;
                }
                effects.push(Effect::Reply {
                    session,
                    result: path,
                });
                self.stage = Stage::Replying {
                    peer,
                    relation,
                    run: Running::new(Step::Reply),
                    incoming,
                    merged,
                    with_result: true,
                };
            }
            Stage::Joining { run, .. } if run.step == Step::WriteMine => {
                if cancel_requested {
                    self.end(
                        Ending::Cancelled {
                            step: Step::WriteMine,
                            incoming: String::new(),
                            peer: None,
                            merged: false,
                        },
                        effects,
                    );
                    return;
                }
                // The host is reached, and its writer's question asked of this one;
                // the copy is taken there, before the host is reached.
                let (address, code) = self.last_entry.clone();
                effects.push(Effect::Reach {
                    target: join_target(&address, &code),
                    mine: path,
                });
                self.stage = Stage::Joining {
                    run: Running::new(Step::Reach),
                    peer: None,
                };
            }
            _ => {}
        }
    }

    /// The running step failed.
    fn failed(&mut self, op: &str, error: String, detail: String, effects: &mut Vec<Effect>) {
        if !self.runs(op) {
            return;
        }
        let step = self.running().map(|r| r.step).unwrap_or(Step::Await);
        self.fail_step(step, error, detail, effects);
    }

    fn fail_step(&mut self, step: Step, error: String, detail: String, effects: &mut Vec<Effect>) {
        // A device of another version tried to connect: an unauthenticated hello,
        // that says nothing about this session, which listens on. It is said under
        // the code, and the wait goes on; only the session's own limits end it.
        if step == Step::Await
            && frontend::common::refusal_tags::opens(
                &error,
                frontend::link_management::OTHER_VERSION_TAG,
            )
            && let (Stage::ShowingCode { shown, .. }, Some(session)) =
                (&self.stage, self.session.clone())
        {
            self.stage = Stage::ShowingCode {
                shown: shown.clone(),
                wait: Running::new(Step::Await),
                tried: true,
            };
            effects.push(Effect::Await { session });
            return;
        }
        match (&self.stage, step) {
            // Nothing was sent and the other device still waits: the writer is
            // asked again. The copy offered is written again on the next yes.
            (Stage::Hosting { peer, .. }, Step::WriteOffer) => {
                self.offered = None;
                self.stage = Stage::Asking {
                    peer: peer.clone(),
                    unsent: Some(error),
                };
            }
            (Stage::Hosting { peer, .. }, Step::Serve) if still_waits(step, &error) => {
                self.offered = None;
                self.stage = Stage::Asking {
                    peer: peer.clone(),
                    unsent: Some(error),
                };
            }
            // The guest's yes sent nothing, and the host still waits: the writer is
            // asked again.
            (
                Stage::Joining {
                    peer: Some(peer), ..
                },
                Step::Join,
            ) if still_waits(step, &error) => {
                self.stage = Stage::Confirming {
                    peer: peer.clone(),
                    unsent: Some(error),
                };
            }
            (
                Stage::Replying {
                    peer,
                    relation,
                    incoming,
                    merged: true,
                    with_result: true,
                    ..
                },
                Step::Reply,
            ) if still_waits(step, &error) => {
                self.stage = Stage::Deciding {
                    peer: peer.clone(),
                    relation: relation.clone(),
                    incoming: incoming.clone(),
                    merged: true,
                    note: Some(DecideNote::ResultNotSent { error }),
                };
            }
            // The merged project could not be written for the other device: the
            // writer may try again, or send nothing, and the dialog says why.
            (
                Stage::Replying {
                    peer,
                    relation,
                    incoming,
                    merged,
                    ..
                },
                Step::WriteResult,
            ) => {
                self.stage = Stage::Deciding {
                    peer: peer.clone(),
                    relation: relation.clone(),
                    incoming: incoming.clone(),
                    merged: *merged,
                    note: Some(DecideNote::ResultNotWritten { error }),
                };
            }
            _ => {
                let (peer, incoming, merged) = self.what_is_here();
                let taken = self.running().is_some_and(|r| r.taken);
                self.end(
                    Ending::Refused {
                        step,
                        error,
                        detail,
                        incoming,
                        peer,
                        merged,
                        taken,
                    },
                    effects,
                );
            }
        }
    }

    /// The running step stopped at the writer's request.
    fn cancelled(&mut self, op: &str, effects: &mut Vec<Effect>) {
        if !self.runs(op) {
            return;
        }
        let step = self.running().map(|r| r.step).unwrap_or(Step::Await);
        if let Stage::Replying {
            peer,
            relation,
            incoming,
            merged,
            run,
            ..
        } = &self.stage
            && run.step == Step::WriteResult
        {
            self.stage = Stage::Deciding {
                peer: peer.clone(),
                relation: relation.clone(),
                incoming: incoming.clone(),
                merged: *merged,
                note: Some(DecideNote::ResultCancelled),
            };
            return;
        }
        // Writing the copy again after a refused yes is part of the exchange.
        let step = if step == Step::WriteOffer && matches!(self.stage, Stage::Hosting { .. }) {
            Step::Serve
        } else {
            step
        };
        let (peer, incoming, merged) = self.what_is_here();
        self.end(
            Ending::Cancelled {
                step,
                incoming,
                peer,
                merged,
            },
            effects,
        );
    }

    /// The device on the other side, the copy that came from it that is still
    /// here to bring in (none once the project was brought together with it), and
    /// whether this project holds the merge.
    fn what_is_here(&self) -> (Option<Peer>, String, bool) {
        match &self.stage {
            Stage::Asking { peer, .. }
            | Stage::Hosting { peer, .. }
            | Stage::Confirming { peer, .. }
            | Stage::Joining {
                peer: Some(peer), ..
            } => (Some(peer.clone()), String::new(), false),
            Stage::Replying {
                peer,
                incoming,
                merged,
                ..
            } => (
                Some(peer.clone()),
                if *merged {
                    String::new()
                } else {
                    incoming.clone()
                },
                *merged,
            ),
            _ => (None, String::new(), false),
        }
    }
}

#[cfg(test)]
mod tests;
