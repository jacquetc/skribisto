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
use std::sync::Arc;

use teksilo::prelude::*;

use frontend::AppContext;
use frontend::commands::copy_management_commands as copies_commands;
use frontend::commands::link_management_commands as links;
use frontend::common::database::db_context::DbContext;
use frontend::common::event::Event;
use frontend::common::event::EventHub;
use frontend::copy_management::WriteSharedCopyDto;
use frontend::link_management::{
    AwaitLinkPeerDto, CloseLinkDto, JoinLinkDto, PrepareLinkDto, PreparedLinkDto, ReachLinkDto,
    ReplyLinkDto, ServeLinkDto,
};

use crate::app_ids::AppIds;
use crate::copies::{CopiesViewModel, MergeNews, ReceivedNews};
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

/// `prepare_link`, as [`Ports`] calls it: off the window's thread (it stretches
/// the typed code with Argon2id and binds the listeners), so on the backend's own
/// context.
pub(crate) type PreparePort = Arc<
    dyn Fn(&DbContext, &Arc<EventHub>, &PrepareLinkDto) -> anyhow::Result<PreparedLinkDto>
        + Send
        + Sync,
>;
/// `reach_link`, as [`Ports`] calls it: the id of the long operation started.
pub(crate) type ReachPort = Rc<dyn Fn(&AppContext, &ReachLinkDto) -> anyhow::Result<String>>;
/// `join_link`, as [`Ports`] calls it: the id of the long operation started.
pub(crate) type JoinPort = Rc<dyn Fn(&AppContext, &JoinLinkDto) -> anyhow::Result<String>>;

/// The two calls that open a session (`prepare_link`, `reach_link`), and the
/// addresses a guest may be sent to, which the tests run over loopback
/// (`link_management::linking::prepare_with`, `reach_with`,
/// `AddressPolicy::Loopback`); and `join_link`, which the tests watch. Every other
/// step goes through `frontend`'s commands as they are.
#[derive(Clone)]
pub(crate) struct Ports {
    pub(crate) prepare: PreparePort,
    pub(crate) reach: ReachPort,
    pub(crate) join: JoinPort,
    pub(crate) policy: device_link::AddressPolicy,
}

impl Ports {
    /// The program's: private local-network addresses only.
    pub(crate) fn program() -> Self {
        Self {
            prepare: Arc::new(|db, hub, dto| {
                frontend::link_management::link_management_controller::prepare_link(db, hub, dto)
            }),
            reach: Rc::new(links::reach_link),
            join: Rc::new(links::join_link),
            policy: device_link::AddressPolicy::PrivateLan,
        }
    }
}

/// Whether the guest's fields read as an address and a code (or a code's text),
/// to addresses `policy` allows: the backend's own reading and refusal, made
/// before a copy of the project is written. The refusal is the backend's tag.
pub(crate) fn check_target(
    target: &JoinTarget,
    policy: device_link::AddressPolicy,
) -> Result<(), String> {
    let parsed = match target {
        JoinTarget::Payload(text) => device_link::JoinTarget::scanned(text),
        JoinTarget::Typed { address, code } => device_link::JoinTarget::typed(address, code),
    }
    .map_err(|_| frontend::link_management::NOT_A_CODE_TAG.to_string())?;
    let ips: Vec<std::net::IpAddr> = match &parsed {
        device_link::JoinTarget::Payload(p) => p.addresses.clone(),
        device_link::JoinTarget::Typed { address, .. } => vec![address.ip()],
    };
    match ips.into_iter().find(|ip| !policy.allows(*ip)) {
        Some(ip) => Err(frontend::common::refusal_tags::with_path(
            frontend::link_management::NOT_PRIVATE_TAG,
            &ip.to_string(),
        )),
        None => Ok(()),
    }
}

thread_local! {
    /// The steps of exchanges running in this process, by operation id: what
    /// [`end_all`] stops when the application quits.
    static RUNNING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

thread_local! {
    /// The Works whose window reopens a merge an exchange waits on: closing one
    /// of them (to open the merged project in its place) leaves that window's
    /// exchange dialog up ([`holds_dialog_through_close`]).
    static HELD_THROUGH_CLOSE: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
}

/// Whether closing the Works `closed` must leave the exchange dialog of their
/// window on screen: the window is reopening the project an exchange merged,
/// and the other device waits in that dialog for the merged project. The window's
/// `CloseWork` handler asks this before it dismisses its top overlay.
pub(crate) fn holds_dialog_through_close(closed: &[u64]) -> bool {
    HELD_THROUGH_CLOSE.with(|held| closed.iter().any(|w| held.borrow().contains(w)))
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
    // A step looks at its cancel every `device_link::POLL`, then ends its channel.
    // Two seconds in all, whatever is still running.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    for op in &running {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        completion.wait_for(op, Some(left));
    }
    // On this thread, or the process would be gone before the goodbye is. Each is
    // immediate when the other device answers, and takes about two seconds when it
    // does not (`Effect::Close`); a process seldom holds more than one.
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
/// that came. It is deleted with its last holder:
///
/// - the exchange, for the exchange running, and for an ending whose copy that
///   came is neither used nor left (shown, or handed to the comparison: the
///   dialog opens on it again), until the writer leaves it or it is used;
/// - the copies feature, for each copy that came it was handed, until the
///   exchange lets go of it ([`CopiesViewModel::forget_received`]);
/// - each operation of the copies that reads such a copy (a comparison, a
///   replacement, a merge, keeping it as a project of its own), from its start
///   to its end.
type Scratch = Rc<tempfile::TempDir>;

struct Inner {
    app_ctx: Rc<AppContext>,
    ids: AppIds,
    /// Hands the text still in the editors to the store; `false` when some of
    /// it could not be. A copy is written from the store.
    flush: Rc<dyn Fn() -> bool>,
    copies: CopiesViewModel,
    /// Flushes the editors and asks for a save: what the window holds goes into
    /// the project's file before a copy that came is compared with it.
    request_save: Rc<dyn Fn()>,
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
    /// The current exchange's scratch folder, once something was written in it:
    /// that of the exchange running, or of the ending whose copy is not left.
    scratch: RefCell<Option<Scratch>>,
    /// The copies that came which this exchange handed to the copies feature.
    handed: RefCell<Vec<String>>,
    /// The note over the ending last shown: a new one rebuilds the dialog, even
    /// on the same stage.
    shown_note: RefCell<Option<String>>,
    /// How many copies this exchange wrote, for their names.
    written: std::cell::Cell<u32>,
    /// The step of this window's exchange recorded in [`RUNNING`].
    mine_ops: RefCell<Vec<String>>,
    /// Reaches the dialog stopped waiting for: the session one hands back all the
    /// same is closed at once (`Effect::Abandon`).
    abandoned: RefCell<HashSet<String>>,
    /// The Work the window showed when the merge began: the merged project is
    /// shown once the window shows another Work at the same path.
    merged_from: std::cell::Cell<Option<u64>>,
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
        request_save: Rc<dyn Fn()>,
        copies: CopiesViewModel,
        label: Rc<dyn Fn() -> String>,
    ) -> Self {
        Self::with(
            app_ctx,
            ids,
            flush,
            request_save,
            copies,
            label,
            state_dir(),
            Ports::program(),
        )
    }

    /// [`Self::new`], with its state folder and its two opening calls given: for
    /// tests.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn with(
        app_ctx: Rc<AppContext>,
        ids: AppIds,
        flush: Rc<dyn Fn() -> bool>,
        request_save: Rc<dyn Fn()>,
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
                request_save,
                copies,
                label,
                state_dir,
                ports,
                machine: RefCell::new(machine),
                screen,
                progress: Signal::new((Phase::Starting, 0.0, false)),
                scratch: RefCell::new(None),
                handed: RefCell::new(Vec::new()),
                shown_note: RefCell::new(None),
                written: std::cell::Cell::new(0),
                mine_ops: RefCell::new(Vec::new()),
                abandoned: RefCell::new(HashSet::new()),
                merged_from: std::cell::Cell::new(None),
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
        // A guest's session that ends on its own while its writer decides is said by
        // reach_link's event, with the tag and the session.
        let vm = self.clone();
        ctx.subscribe_event_with_ctx(
            Origin::LinkManagement(frontend::common::event::LinkManagementEvent::ReachLink),
            move |e: &Event, c| vm.on_guest_end(Some(c), e),
        );
        // The window shows another project once both its ids name it: `seed` sets
        // the Work before its information, so the second to change is the one
        // that can be read; either is looked at, so no order is relied on.
        let vm = self.clone();
        ctx.effect(&self.inner.ids.work_id, move |_| vm.window_changed());
        let vm = self.clone();
        ctx.effect(&self.inner.ids.work_info_id, move |_| vm.window_changed());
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

    /// For tests: whether an end of a guest's session waits for its reach.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn has_pending_end(&self) -> bool {
        self.inner.machine.borrow().has_pending_end()
    }

    /// For tests: this exchange's scratch folder, once something was written in it.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn scratch_path(&self) -> Option<PathBuf> {
        self.inner
            .scratch
            .borrow()
            .as_ref()
            .map(|s| s.path().to_path_buf())
    }

    /// For tests: a weak handle on this exchange, to see it freed.
    #[cfg(all(test, not(feature = "mocks")))]
    fn weak_for_tests(&self) -> std::rc::Weak<Inner> {
        Rc::downgrade(&self.inner)
    }

    /// What is said over the ending shown: why the comparison did not start.
    pub(crate) fn ended_note(&self) -> Option<String> {
        self.inner.machine.borrow().ended_note().map(str::to_string)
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

    /// A new dialog. It opens on an ending whose copy that came is neither used
    /// nor left, with that copy; otherwise on the choice. A dialog still live (its
    /// session open, a step running) is closed first, as closing it would:
    /// nothing of it is left listening unseen, and its scratch folder goes (but
    /// for what the copies still hold of it).
    pub(crate) fn reset(&self, ctx: &mut EventContext) {
        let comparing = matches!(self.stage(), Stage::Comparing { .. });
        let unleft = self.inner.machine.borrow().unleft().cloned();
        if comparing {
            // The save before the comparison is still running: the dialog shows
            // that, and hears how it ends, as before.
        } else if let Some(ending) = unleft {
            *self.inner.machine.borrow_mut() = Exchange::showing(ending);
        } else {
            if self.inner.machine.borrow().is_live() {
                self.handle(Some(ctx), Input::Dismissed);
            }
            self.let_go();
            *self.inner.machine.borrow_mut() = Exchange::new();
        }
        if let Some(from) = self.inner.merged_from.take() {
            HELD_THROUGH_CLOSE.with(|h| h.borrow_mut().remove(&from));
        }
        self.publish();
    }

    /// Something the writer did in the dialog.
    pub(crate) fn act(&self, ctx: &mut EventContext, input: Input) {
        self.handle(Some(ctx), input);
    }

    /// Escape, by stage. While a step runs it is a request to stop. Where the
    /// other device waits for an answer (asked, deciding, merging, reloading) it
    /// does nothing: an answer is a button, never a key pressed to leave (a no
    /// said by Escape would be a refusal nobody chose). It goes back from the
    /// guest's fields and from the question of leaving a copy, and closes
    /// elsewhere, asking first when a copy that came would be left.
    pub(crate) fn escape(&self, ctx: &mut EventContext) {
        let input = match self.stage() {
            Stage::Readying { .. }
            | Stage::Hosting { .. }
            | Stage::Joining { .. }
            | Stage::Replying { .. } => Input::Cancel,
            Stage::ShowingCode { .. } => Input::Stop,
            Stage::Asking { .. }
            | Stage::Confirming { .. }
            | Stage::Deciding { .. }
            | Stage::Merging { .. }
            | Stage::Reloading { .. }
            | Stage::Checking
            | Stage::Comparing { .. }
            | Stage::HandedOver { .. }
            | Stage::Closed => return,
            Stage::Entering { .. } | Stage::ConfirmLeave { .. } => Input::Back,
            Stage::Start | Stage::Ended(_) => Input::Close,
        };
        self.handle(Some(ctx), input);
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
        let note = self.ended_note();
        if *self.inner.shown_note.borrow() != note {
            *self.inner.shown_note.borrow_mut() = note;
            self.inner.screen.set(stage);
        } else {
            self.inner.screen.set_if_changed(stage);
        }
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
        self.release_held_dialog();
        self.publish();
    }

    /// Once the merge is no longer being written or reopened, closing the Work it
    /// started from takes the dialog down again, as for any other dialog.
    fn release_held_dialog(&self) {
        let holding = matches!(
            self.inner.machine.borrow().stage(),
            Stage::Merging { .. } | Stage::Reloading { .. }
        );
        if !holding && let Some(from) = self.inner.merged_from.get() {
            HELD_THROUGH_CLOSE.with(|h| h.borrow_mut().remove(&from));
        }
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
                let dto = PrepareLinkDto {
                    label: (self.inner.label)(),
                    state_dir: state_dir.to_string_lossy().into_owned(),
                    // The program's own choice of this computer's addresses.
                    allowed_addresses: Vec::new(),
                };
                let (db, hub) = (app.db_context.clone(), app.event_hub.clone());
                let prepare = self.inner.ports.prepare.clone();
                let work = move || {
                    prepare(&db, &hub, &dto)
                        .map(|p| (p.session_id.clone(), shown(&p)))
                        .map_err(|e| e.to_string())
                };
                match ctx {
                    // Off the window's thread; the answer comes back to it.
                    Some(ctx) if ctx.app_state::<AsyncRuntimeHandle>().is_some() => {
                        let vm = self.clone();
                        ctx.spawn_local_with(
                            async move {
                                spawn_blocking(work)
                                    .await
                                    .unwrap_or_else(|e| Err(format!("{e}")))
                            },
                            move |answer, c| vm.act(c, Input::Prepared(answer)),
                        )
                        .detach();
                        None
                    }
                    // No executor (a headless tree): in place.
                    _ => Some(Input::Prepared(work())),
                }
            }
            Effect::Check { target } => Some(Input::Checked(check_target(
                &target,
                self.inner.ports.policy,
            ))),
            Effect::LookAtWindow => {
                self.window_changed();
                None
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
            #[allow(unused_mut)]
            Effect::Serve {
                session,
                mut peer_key,
                mut offered,
            } => Some(Input::Started(match self.scratch() {
                Ok(scratch) => {
                    #[cfg(all(test, not(feature = "mocks")))]
                    before_sending(Step::Serve, &mut offered, &mut peer_key);
                    links::serve_link(
                        app,
                        &ServeLinkDto {
                            session_id: session,
                            peer_key,
                            offered_path: offered,
                            scratch_dir: scratch.path().to_string_lossy().into_owned(),
                        },
                    )
                    .map_err(|e| format!("{e:#}"))
                }
                Err(e) => Err(e),
            })),
            #[allow(unused_mut)]
            Effect::Reply {
                session,
                mut result,
            } => Some(Input::Started({
                #[cfg(all(test, not(feature = "mocks")))]
                before_sending(Step::Reply, &mut result, &mut String::new());

                links::reply_link(
                    app,
                    &ReplyLinkDto {
                        session_id: session,
                        result_path: result,
                    },
                )
                .map_err(|e| format!("{e:#}"))
            })),
            Effect::Reach { target, mine } => {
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
                    (self.inner.ports.reach)(
                        app,
                        &ReachLinkDto {
                            payload,
                            address,
                            code,
                            label: (self.inner.label)(),
                            state_dir: state_dir.to_string_lossy().into_owned(),
                            mine_path: mine,
                            scratch_dir: scratch.path().to_string_lossy().into_owned(),
                        },
                    )
                    .map_err(|e| format!("{e:#}")),
                ))
            }
            Effect::Join { session, peer_key } => {
                let scratch = match self.scratch() {
                    Ok(scratch) => scratch,
                    Err(e) => return Some(Input::Started(Err(e))),
                };
                Some(Input::Started(
                    (self.inner.ports.join)(
                        app,
                        &JoinLinkDto {
                            session_id: session,
                            peer_key,
                            scratch_dir: scratch.path().to_string_lossy().into_owned(),
                            // The backend's own waits: for the yes, longer than the
                            // host's writer has to give it; once this copy was taken,
                            // the host's whole review.
                            wait_secs: 0,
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
            Effect::Abandon { op } => {
                self.inner.abandoned.borrow_mut().insert(op.clone());
                frontend::common::long_operation::lock_or_recover(&app.long_operation_manager)
                    .cancel_operation(&op);
                None
            }
            Effect::Withhold { session } => {
                // Closing a guest's session joins its watcher and says no, which waits
                // for the other device to close its end (`Effect::Close`): off the
                // window's thread where there is one. What close_link answers says whether the host was told.
                let (db, hub) = (app.db_context.clone(), app.event_hub.clone());
                let withhold = move || {
                    let dto = CloseLinkDto {
                        session_id: session,
                    };
                    match frontend::link_management::link_management_controller::close_link(
                        &db, &hub, &dto,
                    ) {
                        Ok(closed) => {
                            closed.outcome == frontend::link_management::CloseLinkOutcome::Closed
                        }
                        Err(e) => {
                            eprintln!(
                                "skribisto: an exchange's session could not be closed: {e:#}"
                            );
                            false
                        }
                    }
                };
                match ctx {
                    Some(ctx) if ctx.app_state::<AsyncRuntimeHandle>().is_some() => {
                        let vm = self.clone();
                        ctx.spawn_local_with(
                            async move { spawn_blocking(withhold).await.unwrap_or(false) },
                            move |told, c| vm.act(c, Input::Withheld { told }),
                        )
                        .detach();
                        None
                    }
                    _ => Some(Input::Withheld { told: withhold() }),
                }
            }
            Effect::Close { session } => {
                self.inner.copies.unwatch_merge();
                let (db, hub) = (app.db_context.clone(), app.event_hub.clone());
                let close = move || {
                    let dto = CloseLinkDto {
                        session_id: session,
                    };
                    if let Err(e) =
                        frontend::link_management::link_management_controller::close_link(
                            &db, &hub, &dto,
                        )
                    {
                        eprintln!("skribisto: an exchange's session could not be closed: {e:#}");
                    }
                };
                match ctx {
                    // Closing says goodbye, waits for the other device to close its
                    // end and joins the session's thread: at once when it answers,
                    // about two seconds when it does not. Off the window's thread. The machine holds the session no more either
                    // way; quitting closes what is still open (`end_all`).
                    Some(ctx) if ctx.app_state::<AsyncRuntimeHandle>().is_some() => {
                        ctx.spawn_local_with(
                            async move { spawn_blocking(close).await.ok() },
                            |_, _| {},
                        )
                        .detach();
                    }
                    _ => close(),
                }
                None
            }
            Effect::Compare { incoming, from: _ } => {
                if let Some(ctx) = ctx {
                    self.hand_over(ctx, incoming);
                }
                None
            }
            Effect::Release { incoming: _ } => {
                self.let_go();
                None
            }
            Effect::Review { incoming, from: _ } => {
                // Held by the copies, which this exchange owns: a weak handle, or
                // the two would keep each other (and the scratch folder) alive
                // after the window has gone.
                let weak = Rc::downgrade(&self.inner);
                self.inner.copies.watch_merge(
                    incoming.clone(),
                    Rc::new(move |news| {
                        let Some(inner) = weak.upgrade() else {
                            return;
                        };
                        let vm = ExchangeViewModel { inner };
                        let input = match news {
                            MergeNews::Started => {
                                // The Work shown now: the merged one is another, and
                                // closing this one must not take the dialog down.
                                let from = vm.inner.ids.work_id.get();
                                vm.inner.merged_from.set(from);
                                if let Some(from) = from {
                                    HELD_THROUGH_CLOSE.with(|h| h.borrow_mut().insert(from));
                                }
                                Input::MergeStarted
                            }
                            MergeNews::Ended(end) => Input::MergeEnded(end),
                        };
                        vm.handle(None, input)
                    }),
                );
                if let Some(ctx) = ctx {
                    self.hand_over(ctx, incoming);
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

    /// The exchange lets go of its scratch folder and of the copies it handed
    /// over: what the copies' operations read stays until they end.
    fn let_go(&self) {
        for path in self.inner.handed.borrow_mut().drain(..) {
            self.inner.copies.forget_received(&path);
        }
        self.inner.scratch.borrow_mut().take();
    }

    /// Hand the copy at `incoming` to the copies' comparison, with what keeps its
    /// folder; what the copies say of it comes back as an input.
    ///
    /// The copies keep what they are told to call back: it holds this exchange
    /// weakly, so that neither keeps the other (nor the scratch folder) alive once
    /// the window has gone.
    fn hand_over(&self, ctx: &mut EventContext, incoming: String) {
        let Some(scratch) = self.inner.scratch.borrow().clone() else {
            // Its folder is gone: nothing to compare.
            self.handle(Some(ctx), Input::CopyGone);
            return;
        };
        self.inner.handed.borrow_mut().push(incoming.clone());
        let weak = Rc::downgrade(&self.inner);
        let path = incoming.clone();
        self.inner.copies.compare_received(
            ctx,
            incoming,
            self.inner.request_save.clone(),
            scratch,
            Rc::new(move |news, c| {
                let input = match news {
                    ReceivedNews::Started => Input::CompareStarted,
                    ReceivedNews::Refused(why) => Input::CompareRefused(why.resolve_now()),
                    ReceivedNews::Used => Input::ReceivedUsed { path: path.clone() },
                };
                if let Some(inner) = weak.upgrade() {
                    ExchangeViewModel { inner }.handle(Some(c), input);
                }
            }),
        );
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
    ///
    /// The merged project is shown once the window shows a Work other than the one
    /// it showed when the merge began, and that Work's file is the merged one: not
    /// before the window has opened it (the copy sent back is written from it).
    pub(crate) fn window_changed(&self) {
        if !matches!(self.stage(), Stage::Reloading { .. }) {
            return;
        }
        let work = self.inner.ids.work_id.get();
        if work.is_none() || work == self.inner.merged_from.get() {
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
        if self.inner.abandoned.borrow().contains(&op) {
            self.on_abandoned(ctx, kind, op);
            return;
        }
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

    /// A reach the dialog stopped waiting for ended: if it completed all the same,
    /// the session it holds is closed (the host told no), so nothing is held for a
    /// dialog that has gone.
    fn on_abandoned(
        &self,
        ctx: Option<&mut EventContext>,
        kind: &frontend::common::event::LongOperationEvent,
        op: String,
    ) {
        use frontend::common::event::LongOperationEvent as K;
        if matches!(kind, K::Started | K::Progress) {
            return;
        }
        self.inner.abandoned.borrow_mut().remove(&op);
        if !matches!(kind, K::Completed) {
            return;
        }
        let Ok(Some(reached)) = links::get_reach_link_result(&self.inner.app_ctx, &op) else {
            return;
        };
        // Off the window's thread where there is one, as every close
        // (`Effect::Close`).
        let app = &self.inner.app_ctx;
        let (db, hub) = (app.db_context.clone(), app.event_hub.clone());
        let close = move || {
            let dto = CloseLinkDto {
                session_id: reached.session_id,
            };
            if let Err(e) =
                frontend::link_management::link_management_controller::close_link(&db, &hub, &dto)
            {
                eprintln!("skribisto: an exchange's session could not be closed: {e:#}");
            }
        };
        match ctx {
            Some(ctx) if ctx.app_state::<AsyncRuntimeHandle>().is_some() => {
                ctx.spawn_local_with(async move { spawn_blocking(close).await.ok() }, |_, _| {})
                    .detach();
            }
            _ => close(),
        }
    }

    /// reach_link said a guest's session ended on its own: the dialog that holds
    /// it, while its writer decides, says why.
    fn on_guest_end(&self, ctx: Option<&mut EventContext>, event: &Event) {
        let Some(said) = event.data.as_deref() else {
            return;
        };
        let Some((_, session)) = wording::link_tag_of(said) else {
            return;
        };
        if session.is_empty() {
            return;
        }
        self.handle(
            ctx,
            Input::GuestEnded {
                session,
                error: said.to_string(),
            },
        );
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
            Step::Reach => match links::get_reach_link_result(app, &op) {
                Ok(Some(dto)) => Input::Reached {
                    op,
                    session: dto.session_id.clone(),
                    peer: state::Peer::reached(&dto),
                },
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
            Step::Prepare | Step::Confirm | Step::List | Step::Forget => missing(op),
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
        | Stage::Joining { run, .. } => quiet(run),
        _ => {}
    }
    stage
}

/// For tests: what is done to the copy a serve or a reply sends, and to the key
/// of the device named, just before the step starts.
#[cfg(all(test, not(feature = "mocks")))]
pub(crate) type BeforeSending = Box<dyn Fn(Step, &mut String, &mut String)>;

#[cfg(all(test, not(feature = "mocks")))]
thread_local! {
    /// For tests: what happens just before the host's serve or reply starts, to
    /// the path of the copy it sends and to the key of the device named.
    pub(crate) static BEFORE_SENDING: RefCell<Option<BeforeSending>> =
        const { RefCell::new(None) };
}

#[cfg(all(test, not(feature = "mocks")))]
fn before_sending(step: Step, path: &mut String, peer_key: &mut String) {
    BEFORE_SENDING.with(|hook| {
        if let Some(hook) = hook.borrow().as_ref() {
            hook(step, path, peer_key);
        }
    });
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

/// Set to `1` to have the exchange in the Work menu. See [`is_offered`].
pub(crate) const OFFER_ENV: &str = "SKRIBISTO_EXCHANGE";

/// Whether the Work menu offers the exchange: not yet, except in a run started
/// with `SKRIBISTO_EXCHANGE=1`.
///
/// The menu row is the only way a writer reaches the dialog (`work.exchange` has
/// no shortcut and no place in the palette), and nothing listens on the network
/// without the dialog, so a build that does not offer it never opens a port. The
/// variable works in a release build too: that is the build to try it in.
pub(crate) fn is_offered() -> bool {
    offered_by(std::env::var_os(OFFER_ENV).as_deref())
}

fn offered_by(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|value| value == "1")
}

/// Present the exchange dialog of `vm` over the window.
pub(crate) fn present(ctx: &mut EventContext, vm: ExchangeViewModel) {
    view::present(ctx, vm);
}

#[cfg(test)]
mod offer_tests {
    use super::offered_by;
    use std::ffi::OsStr;

    /// A run that does not ask for the exchange does not offer it.
    #[test]
    fn the_exchange_is_offered_only_when_asked_for() {
        assert!(!offered_by(None));
        for other in ["", "0", "true", "11"] {
            assert!(!offered_by(Some(OsStr::new(other))), "{other:?}");
        }
        assert!(offered_by(Some(OsStr::new("1"))));
    }
}
