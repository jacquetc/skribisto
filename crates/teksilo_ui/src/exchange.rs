// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Exchanging the project with another device on the local network:
//! *Work ▸ Exchange with another device…*.
//!
//! One computer shows a code, the other enters it; the two compare their
//! versions and each gets what it is missing. The backend (`link_management`)
//! runs the session, the handshake and the transfer, and hands back a private
//! copy and an outcome: it never replaces or merges a project itself. What comes
//! back goes through the window's copies feature, exactly as a copy brought in
//! does (`crate::copies`): its comparison, then replacing, bringing the two
//! together, or keeping both.
//!
//! The parts:
//!
//! - [`state`]: the dialog as a state machine with no window in it, which says
//!   what to run ([`state::Effect`]) for each thing that happens
//!   ([`state::Input`]);
//! - [`wording`]: what every outcome and every refusal is said as;
//! - [`qr`]: the code another device can read, drawn from the backend's module
//!   matrix;
//! - [`view`] and [`devices`]: the dialogs;
//! - [`ExchangeViewModel`] (here): one per window, it runs the effects against
//!   the backend and feeds the machine with what the backend answers.
//!
//! # The session and the dialog
//!
//! The backend keeps one session per process, and a session listens on the
//! network: it never lives without the dialog that shows it. Closing the dialog,
//! by any path (its window closing too), ends the session (`close_link`) and asks
//! a running step to stop; quitting the application does the same for every
//! window ([`end_all`]). While a step runs, the dialog cannot be closed by
//! Escape: Escape asks the step to stop, the dialog says so, and it reports the
//! real ending once the step's final result arrives.
//!
//! # Where its state lives
//!
//! This computer's key and the devices it exchanged with are kept in
//! `<data dir>/sync/device-link` ([`state_dir`]): beside the device id the
//! presence files use, in the folder an edition's first run does not copy, since
//! two installations are two devices. The backend writes them `0600` on Unix.
//! The copies an exchange writes and receives go to a scratch folder of its own
//! under the app's scratch root (`skrib_format::scratch`), like every copy the
//! copies feature unpacks.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use teksilo::prelude::*;

use frontend::AppContext;
use frontend::commands::copy_management_commands as copies_commands;
use frontend::commands::link_management_commands as links;
use frontend::common::event::Event;
use frontend::copy_management::WriteSharedCopyDto;
use frontend::link_management::{
    AwaitLinkPeerDto, CloseLinkDto, JoinLinkDto, PrepareLinkDto, PreparedLinkDto, ReplyLinkDto,
    ServeLinkDto,
};

use crate::app_ids::AppIds;
use crate::copies::{CopiesViewModel, MergeNews};
use crate::shared::long_op::{event_id, parse_payload};

pub(crate) mod devices;
pub(crate) mod qr;
pub(crate) mod state;
pub(crate) mod view;
pub(crate) mod wording;

#[cfg(all(test, not(feature = "mocks")))]
mod flow_tests;

use state::{Effect, Exchange, Input, JoinTarget, Phase, Running, Shown, Stage, Step};

/// What the window says when the text in an editor could not be handed over
/// before a copy is written. Not a backend tag: the window's own refusal, said
/// as the copies feature says it.
pub(crate) const FLUSH_FAILED: &str = "[exchange-flush-failed]";

/// Where this installation keeps its key for exchanges and the devices it
/// exchanged with: `<data dir>/sync/device-link`. `None` when the platform offers
/// no data directory.
pub(crate) fn state_dir() -> Option<PathBuf> {
    crate::sync::device::sync_dir().map(|dir| dir.join("device-link"))
}

/// This computer's name, as the other device shows it: the name the writer gave
/// it in Settings, else its network name (the same as the presence notices use).
pub(crate) fn this_computer(setting: &str) -> String {
    crate::sync::device::label(setting, &crate::sync::device::host_name())
}

/// An address the host listens on, as it is typed with the port.
pub(crate) fn typed_address(address: &str, port: u64) -> String {
    match (address.parse::<std::net::IpAddr>(), u16::try_from(port)) {
        (Ok(ip), Ok(port)) => std::net::SocketAddr::new(ip, port).to_string(),
        _ => format!("{address}:{port}"),
    }
}

/// The codes `prepare_link` gave, as the dialog shows them.
pub(crate) fn shown(prepared: &PreparedLinkDto) -> Shown {
    Shown {
        width: usize::try_from(prepared.qr_width).unwrap_or(0),
        modules: prepared.qr_modules.clone(),
        typed_code: prepared.typed_code.clone(),
        addresses: prepared
            .addresses
            .iter()
            .map(|a| typed_address(a, prepared.port))
            .collect(),
    }
}

/// The two calls that open a session, which the tests run over loopback
/// (`link_management::linking::prepare_with`, `join_with`). Every other step goes
/// through `frontend`'s commands as they are.
/// `prepare_link`, as [`Ports`] calls it.
pub(crate) type PreparePort =
    Rc<dyn Fn(&AppContext, &PrepareLinkDto) -> anyhow::Result<PreparedLinkDto>>;
/// `join_link`, as [`Ports`] calls it: the id of the long operation started.
pub(crate) type JoinPort = Rc<dyn Fn(&AppContext, &JoinLinkDto) -> anyhow::Result<String>>;

#[derive(Clone)]
pub(crate) struct Ports {
    pub(crate) prepare: PreparePort,
    pub(crate) join: JoinPort,
}

impl Ports {
    /// The program's: private local-network addresses only.
    pub(crate) fn program() -> Self {
        Self {
            prepare: Rc::new(links::prepare_link),
            join: Rc::new(links::join_link),
        }
    }
}

thread_local! {
    /// The steps of exchanges running in this process, by operation id: what
    /// [`end_all`] stops when the application quits.
    static RUNNING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// End every exchange of this process as the application quits: each running
/// step is asked to stop and waited for a moment, so its connection says goodbye,
/// then every session still open is closed, which stops its listener and its
/// thread.
pub(crate) fn end_all(app_ctx: &AppContext) {
    let running: Vec<String> = RUNNING.with(|r| r.borrow_mut().drain().collect());
    {
        let manager =
            frontend::common::long_operation::lock_or_recover(&app_ctx.long_operation_manager);
        for op in &running {
            manager.cancel_operation(op);
        }
    }
    let completion =
        frontend::common::long_operation::lock_or_recover(&app_ctx.long_operation_manager)
            .completion_signal();
    // A step looks at its cancel every `device_link::POLL`; a goodbye is written
    // within a second. Two seconds in all, whatever is still running.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    for op in &running {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        completion.wait_for(op, Some(left));
    }
    for session in frontend::link_management::linking::open_session_ids() {
        let _ = links::close_link(
            app_ctx,
            &CloseLinkDto {
                session_id: session,
            },
        );
    }
}

/// The scratch folder of one exchange: the copies written for it and the copies
/// that came. Shared by the window's copies feature while it brings a copy in.
type Scratch = Rc<tempfile::TempDir>;

struct Inner {
    app_ctx: Rc<AppContext>,
    ids: AppIds,
    /// Hands the text still in the editors to the store; `false` when some of
    /// it could not be. A copy is written from the store.
    flush: Rc<dyn Fn() -> bool>,
    copies: CopiesViewModel,
    /// This computer's name, as the other device is told it.
    label: Rc<dyn Fn() -> String>,
    /// [`state_dir`], or a test's.
    state_dir: Option<PathBuf>,
    ports: Ports,
    machine: RefCell<Exchange>,
    /// The stage, as the dialog shows it: the running step's progress left out,
    /// so that progress does not rebuild the dialog (and move the focus).
    screen: Signal<Stage>,
    /// The running step's phase, how far it is, and whether a cancel was asked.
    progress: Signal<(Phase, f32, bool)>,
    /// The current exchange's scratch folder, once something was written in it.
    scratch: RefCell<Option<Scratch>>,
    /// The scratch folders of earlier exchanges, kept while a copy that came
    /// through them may still be brought in.
    kept_scratch: RefCell<Vec<Scratch>>,
    /// How many copies this exchange wrote, for their names.
    written: std::cell::Cell<u32>,
    /// The step of this window's exchange recorded in [`RUNNING`].
    mine_ops: RefCell<Vec<String>>,
}

/// The exchange of one window. Cheap to clone; clones share it.
#[derive(Clone)]
pub struct ExchangeViewModel {
    inner: Rc<Inner>,
}

impl ExchangeViewModel {
    pub(crate) fn new(
        app_ctx: Rc<AppContext>,
        ids: AppIds,
        flush: Rc<dyn Fn() -> bool>,
        copies: CopiesViewModel,
        label: Rc<dyn Fn() -> String>,
    ) -> Self {
        Self::with(
            app_ctx,
            ids,
            flush,
            copies,
            label,
            state_dir(),
            Ports::program(),
        )
    }

    /// [`Self::new`], with its state folder and its two opening calls given: for
    /// tests.
    pub(crate) fn with(
        app_ctx: Rc<AppContext>,
        ids: AppIds,
        flush: Rc<dyn Fn() -> bool>,
        copies: CopiesViewModel,
        label: Rc<dyn Fn() -> String>,
        state_dir: Option<PathBuf>,
        ports: Ports,
    ) -> Self {
        let machine = Exchange::new();
        let screen = Signal::new(machine.stage().clone());
        Self {
            inner: Rc::new(Inner {
                app_ctx,
                ids,
                flush,
                copies,
                label,
                state_dir,
                ports,
                machine: RefCell::new(machine),
                screen,
                progress: Signal::new((Phase::Starting, 0.0, false)),
                scratch: RefCell::new(None),
                kept_scratch: RefCell::new(Vec::new()),
                written: std::cell::Cell::new(0),
                mine_ops: RefCell::new(Vec::new()),
            }),
        }
    }

    /// Route the steps' progress and endings to this window's exchange, and tell
    /// it when the window shows another project.
    pub(crate) fn wire(&self, ctx: &mut BuildContext) {
        use frontend::common::event::{LongOperationEvent, Origin};
        for kind in [
            LongOperationEvent::Progress,
            LongOperationEvent::Completed,
            LongOperationEvent::Failed,
            LongOperationEvent::Cancelled,
        ] {
            let vm = self.clone();
            ctx.subscribe_event_with_ctx(
                Origin::LongOperation(kind.clone()),
                move |e: &Event, c| vm.on_long_op(Some(c), &kind, e),
            );
        }
        let vm = self.clone();
        ctx.effect(&self.inner.ids.work_id, move |_| vm.window_changed());
    }

    /// The dialog's stage, without progress.
    pub(crate) fn screen(&self) -> Signal<Stage> {
        self.inner.screen.clone()
    }

    /// The running step's phase, percent and cancel request.
    pub(crate) fn progress(&self) -> Signal<(Phase, f32, bool)> {
        self.inner.progress.clone()
    }

    /// The stage as it is now, progress included.
    pub(crate) fn stage(&self) -> Stage {
        self.inner.machine.borrow().stage().clone()
    }

    /// The session the window holds open, if any.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn session(&self) -> Option<String> {
        self.inner.machine.borrow().session().map(str::to_string)
    }

    /// The long operation running, if any.
    pub(crate) fn running_op(&self) -> Option<String> {
        self.inner.machine.borrow().running_op().map(str::to_string)
    }

    pub(crate) fn state_dir(&self) -> Option<PathBuf> {
        self.inner.state_dir.clone()
    }

    pub(crate) fn app_ctx(&self) -> Rc<AppContext> {
        self.inner.app_ctx.clone()
    }

    /// A new dialog starts from the choice.
    pub(crate) fn reset(&self) {
        if let Some(scratch) = self.inner.scratch.borrow_mut().take() {
            self.inner.kept_scratch.borrow_mut().push(scratch);
        }
        *self.inner.machine.borrow_mut() = Exchange::new();
        self.publish();
    }

    /// Something the writer did in the dialog.
    pub(crate) fn act(&self, ctx: &mut EventContext, input: Input) {
        self.handle(Some(ctx), input);
    }

    /// For tests: feed `input` with no window event to answer from.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn handle_for_tests(&self, input: Input) {
        self.handle(None, input);
    }

    /// Escape: a request to stop while a step runs; otherwise what closing the
    /// dialog means at that point. Returns whether the dialog should close.
    pub(crate) fn escape(&self, ctx: &mut EventContext) -> bool {
        let stage = self.stage();
        match stage {
            Stage::Hosting { .. } | Stage::Joining { .. } | Stage::Replying { .. } => {
                self.handle(Some(ctx), Input::Cancel);
                false
            }
            // The other device waits for an answer: it is given by a button, not by a
            // key pressed to leave.
            Stage::Deciding { .. } | Stage::Merging { .. } | Stage::Reloading { .. } => false,
            Stage::Entering { .. } => {
                self.handle(Some(ctx), Input::Back);
                false
            }
            _ => true,
        }
    }

    fn publish(&self) {
        let (stage, progress) = {
            let machine = self.inner.machine.borrow();
            let progress = machine
                .running()
                .map(|r| (r.phase, r.percent, r.cancel_requested))
                .unwrap_or((Phase::Starting, 0.0, false));
            (screen_of(machine.stage()), progress)
        };
        self.inner.screen.set_if_changed(stage);
        self.inner.progress.set_if_changed(progress);
    }

    /// Feed `input` to the machine and run what it says, until nothing is left.
    fn handle(&self, mut ctx: Option<&mut EventContext>, input: Input) {
        let mut queue = std::collections::VecDeque::from([input]);
        while let Some(input) = queue.pop_front() {
            let effects = self.inner.machine.borrow_mut().handle(input);
            for effect in effects {
                if let Some(next) = self.run(ctx.as_deref_mut(), effect) {
                    queue.push_back(next);
                }
            }
        }
        self.track_running();
        self.publish();
    }

    /// Keep [`RUNNING`] to the step running now.
    fn track_running(&self) {
        let op = self.running_op();
        RUNNING.with(|r| {
            let mut r = r.borrow_mut();
            // This window's own steps only: those of other windows stay.
            let mine = self.inner.mine_ops.borrow().clone();
            for old in mine {
                if Some(&old) != op.as_ref() {
                    r.remove(&old);
                }
            }
            if let Some(op) = &op {
                r.insert(op.clone());
            }
        });
        *self.inner.mine_ops.borrow_mut() = op.into_iter().collect();
    }

    /// The exchange's scratch folder, made when first needed.
    fn scratch(&self) -> Result<Scratch, String> {
        if let Some(scratch) = self.inner.scratch.borrow().clone() {
            return Ok(scratch);
        }
        let made = skrib_format::scratch::tempdir().map_err(|e| {
            format!(
                "{}: {e}",
                frontend::common::refusal_tags::with_path(
                    frontend::copy_management::copies::SCRATCH_FAILED_TAG,
                    &skrib_format::scratch::root().to_string_lossy()
                )
            )
        })?;
        let scratch = Rc::new(made);
        *self.inner.scratch.borrow_mut() = Some(scratch.clone());
        Ok(scratch)
    }

    /// Run one effect; the input it answers with at once, if any.
    fn run(&self, ctx: Option<&mut EventContext>, effect: Effect) -> Option<Input> {
        let app = &self.inner.app_ctx;
        match effect {
            Effect::Prepare => {
                let Some(state_dir) = self.inner.state_dir.clone() else {
                    return Some(Input::Prepared(Err(no_state_dir())));
                };
                let answer = (self.inner.ports.prepare)(
                    app,
                    &PrepareLinkDto {
                        label: (self.inner.label)(),
                        state_dir: state_dir.to_string_lossy().into_owned(),
                    },
                );
                Some(Input::Prepared(
                    answer
                        .map(|p| (p.session_id.clone(), shown(&p)))
                        .map_err(|e| e.to_string()),
                ))
            }
            Effect::Await { session } => Some(Input::Started(
                links::await_link_peer(
                    app,
                    &AwaitLinkPeerDto {
                        session_id: session,
                    },
                )
                .map_err(|e| format!("{e:#}")),
            )),
            Effect::WriteCopy { label } => Some(Input::Started(self.write_copy(label))),
            Effect::Serve {
                session,
                peer_key,
                offered,
            } => Some(Input::Started(match self.scratch() {
                Ok(scratch) => links::serve_link(
                    app,
                    &ServeLinkDto {
                        session_id: session,
                        peer_key,
                        offered_path: offered,
                        scratch_dir: scratch.path().to_string_lossy().into_owned(),
                    },
                )
                .map_err(|e| format!("{e:#}")),
                Err(e) => Err(e),
            })),
            Effect::Reply { session, result } => Some(Input::Started(
                links::reply_link(
                    app,
                    &ReplyLinkDto {
                        session_id: session,
                        result_path: result,
                    },
                )
                .map_err(|e| format!("{e:#}")),
            )),
            Effect::Join { target, mine } => {
                let Some(state_dir) = self.inner.state_dir.clone() else {
                    return Some(Input::Started(Err(no_state_dir())));
                };
                let scratch = match self.scratch() {
                    Ok(scratch) => scratch,
                    Err(e) => return Some(Input::Started(Err(e))),
                };
                let (payload, address, code) = match target {
                    JoinTarget::Payload(payload) => (payload, String::new(), String::new()),
                    JoinTarget::Typed { address, code } => (String::new(), address, code),
                };
                Some(Input::Started(
                    (self.inner.ports.join)(
                        app,
                        &JoinLinkDto {
                            payload,
                            address,
                            code,
                            mine_path: mine,
                            label: (self.inner.label)(),
                            scratch_dir: scratch.path().to_string_lossy().into_owned(),
                            // The guest waits as long as the host's writer may take to
                            // answer and to bring the two together.
                            wait_secs: device_link::REVIEW_LIMIT.as_secs(),
                            state_dir: state_dir.to_string_lossy().into_owned(),
                        },
                    )
                    .map_err(|e| format!("{e:#}")),
                ))
            }
            Effect::Cancel { op } => {
                frontend::common::long_operation::lock_or_recover(&app.long_operation_manager)
                    .cancel_operation(&op);
                None
            }
            Effect::Close { session } => {
                if let Err(e) = links::close_link(
                    app,
                    &CloseLinkDto {
                        session_id: session,
                    },
                ) {
                    eprintln!("skribisto: an exchange's session could not be closed: {e:#}");
                }
                self.inner.copies.unwatch_merge();
                None
            }
            Effect::Compare { incoming, from: _ } => {
                self.keep_scratch_for_copies();
                if let Some(ctx) = ctx {
                    self.inner.copies.compare_received(ctx, incoming);
                }
                None
            }
            Effect::Review { incoming, from: _ } => {
                let vm = self.clone();
                self.inner.copies.watch_merge(
                    incoming.clone(),
                    Rc::new(move |news| {
                        vm.handle(
                            None,
                            match news {
                                MergeNews::Started => Input::MergeStarted,
                                MergeNews::Ended(end) => Input::MergeEnded(end),
                            },
                        )
                    }),
                );
                if let Some(ctx) = ctx {
                    self.inner.copies.compare_received(ctx, incoming);
                }
                None
            }
            Effect::Dismiss => {
                if let Some(ctx) = ctx {
                    ctx.dismiss_modal();
                }
                None
            }
        }
    }

    /// Keep the current scratch folder after the dialog has gone: a copy in it
    /// is being brought in.
    fn keep_scratch_for_copies(&self) {
        if let Some(scratch) = self.inner.scratch.borrow_mut().take() {
            self.inner.kept_scratch.borrow_mut().push(scratch);
        }
    }

    /// Start writing a copy of the window's project into the exchange's scratch
    /// folder, labelled `label` (the device it is for, when known).
    fn write_copy(&self, label: String) -> Result<String, String> {
        if !(self.inner.flush)() {
            return Err(FLUSH_FAILED.to_string());
        }
        let scratch = self.scratch()?;
        let n = self.inner.written.get() + 1;
        self.inner.written.set(n);
        let stem = crate::project_stem(&self.inner.app_ctx, &self.inner.ids);
        let target = scratch
            .path()
            .join(format!("{} {n}.skrib", safe_name(&stem)))
            .to_string_lossy()
            .into_owned();
        let label = if label.trim().is_empty() {
            tr!(exchange_copy_label()).resolve_now()
        } else {
            label
        };
        copies_commands::write_shared_copy(
            &self.inner.app_ctx,
            &WriteSharedCopyDto {
                work_id: self.inner.ids.work_id.get().unwrap_or_default(),
                file_name: target,
                replace: String::new(),
                media_root: crate::media_paths::media_root_string(),
                label,
            },
        )
        .map_err(|e| e.to_string())
    }

    /// The window shows another project, or the same one again: a merge waiting
    /// for it to be opened goes on.
    pub(crate) fn window_changed(&self) {
        if !matches!(self.stage(), Stage::Reloading { .. }) {
            return;
        }
        if let Some(path) = crate::current_project_path(&self.inner.app_ctx, &self.inner.ids) {
            self.handle(None, Input::WindowShows { path });
        }
    }

    /// A long operation reported progress or ended: the running step's, or
    /// nothing of this exchange's.
    pub(crate) fn on_long_op(
        &self,
        ctx: Option<&mut EventContext>,
        kind: &frontend::common::event::LongOperationEvent,
        event: &Event,
    ) {
        use frontend::common::event::LongOperationEvent as K;
        let Some(op) = event_id(event) else {
            return;
        };
        let Some(running) = self.inner.machine.borrow().running().cloned() else {
            return;
        };
        if !running.op.as_deref().is_some_and(|o| o == op) {
            return;
        }
        let input = match kind {
            K::Started => return,
            K::Progress => {
                let payload = parse_payload(event);
                let percent = payload
                    .as_ref()
                    .and_then(|p| p.get("percentage").and_then(|v| v.as_f64()))
                    .unwrap_or(0.0) as f32;
                let phase = payload
                    .as_ref()
                    .and_then(|p| p.get("message").and_then(|m| m.as_str()))
                    .and_then(Phase::of);
                Input::Progress { op, phase, percent }
            }
            K::Completed => self.completed(&running, op),
            K::Failed => {
                let payload = parse_payload(event);
                let field = |name: &str| {
                    payload
                        .as_ref()
                        .and_then(|p| p.get(name).and_then(|e| e.as_str()).map(str::to_string))
                        .unwrap_or_default()
                };
                Input::Failed {
                    op,
                    error: field("error"),
                    detail: field("detail"),
                }
            }
            K::Cancelled => Input::Cancelled { op },
        };
        self.handle(ctx, input);
    }

    /// The input a completed step answers with: its result, read.
    fn completed(&self, running: &Running, op: String) -> Input {
        let app = &self.inner.app_ctx;
        let failed = |e: anyhow::Error, op: String| Input::Failed {
            op,
            error: e.to_string(),
            detail: format!("{e:#}"),
        };
        match running.step {
            Step::Await => match links::get_await_link_peer_result(app, &op) {
                Ok(Some(peer)) => Input::PeerCame {
                    op,
                    peer: state::Peer::of(&peer),
                },
                Ok(None) => missing(op),
                Err(e) => failed(e, op),
            },
            Step::WriteOffer | Step::WriteResult | Step::WriteMine => {
                match copies_commands::get_write_shared_copy_result(app, &op) {
                    Ok(Some(done)) => Input::CopyWritten {
                        op,
                        path: done.output_path,
                    },
                    Ok(None) => missing(op),
                    Err(e) => failed(e, op),
                }
            }
            Step::Serve => match links::get_serve_link_result(app, &op) {
                Ok(Some(mut dto)) => {
                    dto.incoming_path = self.name_received(&dto.incoming_path, &dto.peer_label);
                    Input::Served { op, dto }
                }
                Ok(None) => missing(op),
                Err(e) => failed(e, op),
            },
            Step::Reply => match links::get_reply_link_result(app, &op) {
                Ok(Some(dto)) => Input::Replied { op, dto },
                Ok(None) => missing(op),
                Err(e) => failed(e, op),
            },
            Step::Join => match links::get_join_link_result(app, &op) {
                Ok(Some(mut dto)) => {
                    dto.incoming_path = self.name_received(&dto.incoming_path, &dto.peer_label);
                    Input::Joined { op, dto }
                }
                Ok(None) => missing(op),
                Err(e) => failed(e, op),
            },
            Step::Prepare | Step::List | Step::Forget => missing(op),
        }
    }

    /// Give the copy that came at `incoming` the name the writer will read in the
    /// comparison: the project's, followed by the device it came from
    /// (`Novel (Laptop).skrib`), in the same scratch folder. The path it then has;
    /// `incoming` itself when it cannot be renamed, or when nothing came.
    fn name_received(&self, incoming: &str, from: &str) -> String {
        if incoming.is_empty() {
            return String::new();
        }
        let stem = crate::project_stem(&self.inner.app_ctx, &self.inner.ids);
        received_name(Path::new(incoming), &stem, &wording::display_label(from))
            .unwrap_or_else(|| incoming.to_string())
    }
}

/// The stage as the dialog is built from: the running step's progress zeroed, so
/// that progress alone does not change it.
fn screen_of(stage: &Stage) -> Stage {
    let mut stage = stage.clone();
    let quiet = |run: &mut Running| {
        run.phase = Phase::Starting;
        run.percent = 0.0;
    };
    match &mut stage {
        Stage::ShowingCode { wait: run, .. }
        | Stage::Hosting { run, .. }
        | Stage::Replying { run, .. }
        | Stage::Joining { run } => quiet(run),
        _ => {}
    }
    stage
}

/// The refusal when the platform offers no data directory to keep the key in.
fn no_state_dir() -> String {
    frontend::common::refusal_tags::with_path(frontend::link_management::NO_PLACE_TAG, "state_dir")
}

/// A completion with no result to read: as a failure with no tag.
fn missing(op: String) -> Input {
    Input::Failed {
        op,
        error: String::from("the step ended without a result"),
        detail: String::new(),
    }
}

/// `name`, fit for a file name: path separators, control characters and the
/// characters Windows refuses taken out, at most 64 characters, never empty.
pub(crate) fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        .take(64)
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim().to_string();
    if cleaned.is_empty() {
        "project".to_string()
    } else {
        cleaned
    }
}

/// Rename the copy at `incoming` to `<stem> (<from>).skrib` in its folder (with a
/// number when that name is taken). The new path; `None` when it could not be.
pub(crate) fn received_name(incoming: &Path, stem: &str, from: &str) -> Option<String> {
    let dir = incoming.parent()?;
    let base = format!("{} ({})", safe_name(stem), safe_name(from));
    let mut target = dir.join(format!("{base}.skrib"));
    let mut n = 2;
    while target.exists() {
        target = dir.join(format!("{base} {n}.skrib"));
        n += 1;
    }
    std::fs::rename(incoming, &target).ok()?;
    Some(target.to_string_lossy().into_owned())
}

/// Present the exchange dialog of `vm` over the window.
pub(crate) fn present(ctx: &mut EventContext, vm: ExchangeViewModel) {
    view::present(ctx, vm);
}
