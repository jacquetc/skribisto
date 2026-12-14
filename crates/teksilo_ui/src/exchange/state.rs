// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The exchange dialog as a state machine, with no window in it.
//!
//! [`Exchange::handle`] takes one [`Input`] (something the writer did, or the end
//! of a step of the backend) and returns the [`Effect`]s the controller runs: a
//! use case to call, an operation to cancel, a session to close. It never calls
//! anything itself, so every transition and every exit is a unit test.
//!
//! Three rules hold on every path, and the tests below walk each of them:
//!
//! - **The session is closed on every way out.** Whatever ends the exchange (an
//!   answer, a refusal, a cancel, the dialog closed, a "no") closes the session it
//!   had (`close_link`), once. A session the window holds is always one the dialog
//!   shows.
//! - **Nothing leaves before the writer's yes.** The host's copy is written and
//!   offered only after [`Input::Yes`], to the device [`Input::PeerCame`] named.
//! - **A cancel is a request.** It asks the running step to stop and says so; the
//!   dialog then waits for that step's single final result and reports the real
//!   ending, which may be a completed exchange.

use frontend::link_management::{
    JoinLinkOutcome, JoinRelation, LinkJoinedDto, LinkPeerDto, LinkRelation, LinkRepliedDto,
    LinkServedDto, ReplyLinkOutcome, ServeLinkOutcome,
};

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
    /// `join_link`: the guest's side of the exchange.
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
            Step::WriteMine | Step::Join => Some(Role::Guest),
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
}

impl Phase {
    /// The phase a progress message names; `None` for a message that names none
    /// (the operation's own "Starting…" and "completed").
    pub(crate) fn of(message: &str) -> Option<Phase> {
        use frontend::link_management::linking::{
            PHASE_COMPARING, PHASE_RECEIVING, PHASE_SENDING, PHASE_WAITING,
        };
        match message {
            m if m == PHASE_WAITING => Some(Phase::Waiting),
            m if m == PHASE_SENDING => Some(Phase::Sending),
            m if m == PHASE_RECEIVING => Some(Phase::Receiving),
            m if m == PHASE_COMPARING => Some(Phase::Comparing),
            _ => None,
        }
    }
}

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
        let known_as = if dto.peer_known && dto.peer_known_as != dto.peer_label {
            dto.peer_known_as.clone()
        } else {
            String::new()
        };
        Self {
            label: dto.peer_label.clone(),
            known: dto.peer_known,
            known_as,
            key: dto.peer_key.clone(),
        }
    }
}

/// The codes the host shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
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
}

impl Running {
    fn new(step: Step) -> Self {
        Self {
            step,
            op: None,
            phase: Phase::Starting,
            percent: 0.0,
            cancel_requested: false,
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

/// Where the dialog is.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Stage {
    /// The choice: show a code, enter one, or the devices exchanged with.
    Start,
    /// The host shows its codes and waits for a device.
    ShowingCode { shown: Shown, wait: Running },
    /// A device came: the writer is asked whether to exchange with it.
    Asking { shown: Shown, peer: Peer },
    /// The host writes its copy, then exchanges.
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
    /// The guest writes its copy, then exchanges.
    Joining { run: Running },
    /// The exchange is over: what happened.
    Ended(Ending),
    /// The dialog was closed.
    Closed,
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
    },
    /// The host's reply answered.
    Replied {
        outcome: ReplyLinkOutcome,
        peer: Peer,
        /// What the writer chose to send: the merged project, or nothing.
        with_result: bool,
    },
    /// The guest's exchange answered.
    Joined {
        outcome: JoinLinkOutcome,
        relation: JoinRelation,
        peer: Peer,
        incoming: String,
    },
    /// A step failed, with its error (a tag opens it when it has one) and its
    /// whole account. `incoming` is a copy that came before and is still here.
    Refused {
        step: Step,
        error: String,
        detail: String,
        incoming: String,
        peer: Option<Peer>,
    },
    /// A step stopped at the writer's request with nothing past its point of no
    /// return. `incoming` as for [`Ending::Refused`].
    Cancelled {
        step: Step,
        incoming: String,
        peer: Option<Peer>,
    },
    /// The writer said no to the device that came.
    Declined { peer: Peer },
}

impl Ending {
    pub(crate) fn role(&self) -> Role {
        match self {
            Ending::Served { .. } | Ending::Replied { .. } | Ending::Declined { .. } => Role::Host,
            Ending::Joined { .. } => Role::Guest,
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
            Ending::Replied { .. } | Ending::Declined { .. } => "",
        };
        (!path.is_empty()).then_some(path)
    }

    /// The device on the other side, when it is known.
    pub(crate) fn peer(&self) -> Option<&Peer> {
        match self {
            Ending::Served { peer, .. }
            | Ending::Replied { peer, .. }
            | Ending::Joined { peer, .. }
            | Ending::Declined { peer } => Some(peer),
            Ending::Refused { peer, .. } | Ending::Cancelled { peer, .. } => peer.as_ref(),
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
/// holds one (pasted), else the address and the code as typed. The backend reads
/// and checks either; nothing is judged here beyond which of the two it is.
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
    /// Back to the choice, from the guest's fields.
    Back,
    /// The host stops showing its code.
    Stop,
    /// The host's yes to the device that came.
    Yes,
    /// The host's no.
    No,
    /// *Cancel* while a step runs (a request).
    Cancel,
    /// The dialog was closed, by any path (its window included).
    Dismissed,
    /// *Compare and decide…*: the copy that came goes to the existing comparison.
    CompareReceived,
    /// *Send nothing back*.
    SendNothing,
    /// *Show a new code* (host) or *Try again* (guest), after an ending.
    Again,
    /// *Connect*, with the guest's two fields.
    Connect {
        address: String,
        code: String,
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
    /// This window now shows the project at this path.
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
    /// Start `join_link`, offering the copy at `mine`.
    Join { target: JoinTarget, mine: String },
    /// Ask the long operation to stop.
    Cancel { op: String },
    /// Call `close_link`.
    Close { session: String },
    /// Hand the copy at `incoming`, sent by the device `from`, to the existing
    /// comparison, and close the dialog.
    Compare { incoming: String, from: String },
    /// Hand the copy at `incoming` to the existing comparison, the dialog staying
    /// open: what the writer brings together is sent back.
    Review { incoming: String, from: String },
    /// Close the dialog.
    Dismiss,
}

/// One exchange dialog's state.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Exchange {
    stage: Stage,
    /// The host's open session, until it is closed.
    session: Option<String>,
    /// The guest's last fields, given back by *Try again*.
    last_entry: (String, String),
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
            last_entry: (String::new(), String::new()),
        }
    }

    pub(crate) fn stage(&self) -> &Stage {
        &self.stage
    }

    /// The session the window holds open, if any.
    #[cfg(test)]
    pub(crate) fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    /// The long operation running, if any.
    pub(crate) fn running_op(&self) -> Option<&str> {
        self.running().and_then(|r| r.op.as_deref())
    }

    /// The step running, if any.
    pub(crate) fn running(&self) -> Option<&Running> {
        match &self.stage {
            Stage::ShowingCode { wait: run, .. }
            | Stage::Hosting { run, .. }
            | Stage::Replying { run, .. }
            | Stage::Joining { run } => Some(run),
            _ => None,
        }
    }

    fn running_mut(&mut self) -> Option<&mut Running> {
        match &mut self.stage {
            Stage::ShowingCode { wait: run, .. }
            | Stage::Hosting { run, .. }
            | Stage::Replying { run, .. }
            | Stage::Joining { run } => Some(run),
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

    /// End with `ending`, the session closed.
    fn end(&mut self, ending: Ending, effects: &mut Vec<Effect>) {
        self.close(effects);
        self.stage = Stage::Ended(ending);
    }

    /// Take `input`; the effects to run, in order.
    pub(crate) fn handle(&mut self, input: Input) -> Vec<Effect> {
        let mut effects = Vec::new();
        match input {
            Input::Dismissed => {
                if let Some(op) = self.running_op() {
                    effects.push(Effect::Cancel { op: op.to_string() });
                }
                self.close(&mut effects);
                self.stage = Stage::Closed;
            }
            Input::ShowCode => {
                if matches!(self.stage, Stage::Start)
                    || matches!(&self.stage, Stage::Ended(e) if e.role() == Role::Host)
                {
                    effects.push(Effect::Prepare);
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
            Input::Again => {
                if let Stage::Ended(ending) = &self.stage {
                    match ending.role() {
                        Role::Host => effects.push(Effect::Prepare),
                        Role::Guest => {
                            let (address, code) = self.last_entry.clone();
                            self.stage = Stage::Entering { address, code };
                        }
                    }
                }
            }
            Input::Back => {
                if matches!(self.stage, Stage::Entering { .. }) {
                    self.stage = Stage::Start;
                }
            }
            Input::Prepared(answer) => {
                // Asked from the choice, or again after an ending, and from nowhere
                // else; a session opened meanwhile is never left open unseen.
                let asked = matches!(self.stage, Stage::Start)
                    || matches!(&self.stage, Stage::Ended(e) if e.role() == Role::Host);
                match answer {
                    Ok((session, shown)) if asked => {
                        self.session = Some(session.clone());
                        self.stage = Stage::ShowingCode {
                            shown,
                            wait: Running::new(Step::Await),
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
                }
            }
            Input::Stop => {
                if let Stage::ShowingCode { wait, .. } = &self.stage {
                    if let Some(op) = &wait.op {
                        effects.push(Effect::Cancel { op: op.clone() });
                    }
                    self.close(&mut effects);
                    self.stage = Stage::Start;
                }
            }
            Input::PeerCame { op, peer } => {
                if let Stage::ShowingCode { shown, wait } = &self.stage
                    && wait.is(&op)
                {
                    self.stage = Stage::Asking {
                        shown: shown.clone(),
                        peer,
                    };
                }
            }
            Input::Yes => {
                if let Stage::Asking { peer, .. } = &self.stage {
                    let peer = peer.clone();
                    effects.push(Effect::WriteCopy {
                        label: peer.label.clone(),
                    });
                    self.stage = Stage::Hosting {
                        peer,
                        run: Running::new(Step::WriteOffer),
                    };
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
                    effects.push(Effect::WriteCopy {
                        label: String::new(),
                    });
                    self.stage = Stage::Joining {
                        run: Running::new(Step::WriteMine),
                    };
                }
            }
            Input::CopyWritten { op, path } => self.copy_written(&op, path, &mut effects),
            Input::Served { op, dto } => {
                if let Stage::Hosting { peer, run } = &self.stage
                    && run.step == Step::Serve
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
                    ..
                } = &self.stage
                    && run.step == Step::Reply
                    && run.is(&op)
                {
                    let ending = Ending::Replied {
                        outcome: dto.outcome,
                        peer: peer.clone(),
                        with_result: *with_result,
                    };
                    self.end(ending, &mut effects);
                }
            }
            Input::Joined { op, dto } => {
                if let Stage::Joining { run } = &self.stage
                    && run.step == Step::Join
                    && run.is(&op)
                {
                    let peer = Peer {
                        label: dto.peer_label.clone(),
                        known: dto.peer_known,
                        known_as: String::new(),
                        key: dto.peer_key.clone(),
                    };
                    self.end(
                        Ending::Joined {
                            outcome: dto.outcome,
                            relation: dto.relation,
                            peer,
                            incoming: dto.incoming_path,
                        },
                        &mut effects,
                    );
                }
            }
            Input::Failed { op, error, detail } => self.failed(&op, error, detail, &mut effects),
            Input::Cancelled { op } => self.cancelled(&op, &mut effects),
            Input::Cancel => {
                if let Some(run) = self.running_mut()
                    && run.step != Step::Await
                {
                    if let Some(op) = run.op.clone() {
                        run.cancel_requested = true;
                        effects.push(Effect::Cancel { op });
                    } else {
                        // Not started yet: nothing to ask, the request is kept and
                        // made as soon as it has an id.
                        run.cancel_requested = true;
                    }
                }
            }
            Input::CompareReceived => match &self.stage {
                Stage::Ended(ending) => {
                    if let Some(incoming) = ending.incoming() {
                        // The dialog goes first: what the comparison answers is shown
                        // over the window.
                        effects.push(Effect::Dismiss);
                        effects.push(Effect::Compare {
                            incoming: incoming.to_string(),
                            from: ending.peer().map(|p| p.label.clone()).unwrap_or_default(),
                        });
                        self.stage = Stage::Closed;
                    }
                }
                Stage::Deciding { incoming, peer, .. } => effects.push(Effect::Review {
                    incoming: incoming.clone(),
                    from: peer.label.clone(),
                }),
                _ => {}
            },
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
                        } => Stage::Reloading {
                            peer,
                            relation,
                            target,
                            incoming,
                        },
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
        effects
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
            Stage::Hosting { peer, run } if run.step == Step::WriteOffer => {
                let peer = peer.clone();
                let Some(session) = self.session.clone() else {
                    return;
                };
                if cancel_requested {
                    // The writing finished before the cancel reached it: nothing is
                    // offered, and the device that waits is told no.
                    self.end(
                        Ending::Cancelled {
                            step: Step::WriteOffer,
                            incoming: String::new(),
                            peer: Some(peer),
                        },
                        effects,
                    );
                    return;
                }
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
            Stage::Joining { run } if run.step == Step::WriteMine => {
                if cancel_requested {
                    self.end(
                        Ending::Cancelled {
                            step: Step::WriteMine,
                            incoming: String::new(),
                            peer: None,
                        },
                        effects,
                    );
                    return;
                }
                let (address, code) = self.last_entry.clone();
                effects.push(Effect::Join {
                    target: join_target(&address, &code),
                    mine: path,
                });
                self.stage = Stage::Joining {
                    run: Running::new(Step::Join),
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
        match (&self.stage, step) {
            // The merged project could not be written for the other device: the
            // writer may still send nothing, and the dialog says why.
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
                let (peer, incoming) = self.peer_and_incoming();
                self.end(
                    Ending::Refused {
                        step,
                        error,
                        detail,
                        incoming,
                        peer,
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
        let (peer, incoming) = self.peer_and_incoming();
        self.end(
            Ending::Cancelled {
                step,
                incoming,
                peer,
            },
            effects,
        );
    }

    /// The device on the other side, and the copy that came from it that is still
    /// here to bring in (none once the project was brought together with it).
    fn peer_and_incoming(&self) -> (Option<Peer>, String) {
        match &self.stage {
            Stage::Asking { peer, .. } | Stage::Hosting { peer, .. } => {
                (Some(peer.clone()), String::new())
            }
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
            ),
            _ => (None, String::new()),
        }
    }
}

#[cfg(test)]
mod tests;
