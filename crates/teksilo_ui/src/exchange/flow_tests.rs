// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Whole exchanges between two windows' backends on this computer, through the
//! window's own code: each side is a real project in a backend of its own, with
//! the window's copies view-model and exchange view-model, and the dialog built
//! in a widget tree and driven by its buttons (accessibility actions), as a
//! writer drives it.
//!
//! Only the two calls that open a session go over loopback
//! (`linking::prepare_with`, `linking::reach_with`): the program listens on private
//! local-network addresses only. Every other step goes through `frontend`'s
//! commands, and what comes back goes through the copies feature, as in the
//! program.
//!
//! The backend keeps its sessions in one list per process, so these tests run one
//! at a time.

use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use frontend::common::event::{Event, Origin};
use frontend::common::long_operation::{LongOperation, OperationProgress};
use frontend::link_management::linking::{self, Setup};
use frontend::link_management::{
    JoinLinkDto, JoinLinkOutcome, JoinRelation, LinkReachedDto, LinkRelation, ReachLinkDto,
    ReplyLinkOutcome, ServeLinkOutcome,
};
use teksilo::core::ModalContent;
use teksilo::core::widget_tree::WidgetTree;
use teksilo::prelude::*;

use super::state::{DecideNote, Ending, Stage, Step};
use super::{ExchangeViewModel, Ports};
use crate::app::WindowRole;
use crate::copies::CopiesViewModel;
use crate::project::ProjectSwitchViewModel;
use crate::save::{SaveAsViewModel, SaveStateViewModel};
use crate::sessions::WorkRegistry;
use crate::test_support::{IsolatedOpenRegistry, RealProject, click, press, with_real_messages};
use std::cell::RefCell;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> MutexGuard<'static, ()> {
    let held = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
    // A test that failed may have left its session open.
    for id in linking::open_session_ids() {
        let _ = linking::close(&frontend::link_management::CloseLinkDto { session_id: id });
    }
    held
}

thread_local! {
    /// For a test: the asynchronous runtime the guest's window opened next is given.
    /// The test ticks it; with none, a window does everything on its own thread.
    static GUEST_RUNTIME: RefCell<Option<AsyncRuntimeHandle>> = const { RefCell::new(None) };
}

/// Takes the runtime away when dropped, also while a failed test unwinds.
struct NoRuntime;

impl Drop for NoRuntime {
    fn drop(&mut self) {
        GUEST_RUNTIME.with(|r| *r.borrow_mut() = None);
    }
}

/// For a test: the clock of the guests' sessions reached next, the system's when
/// there is none.
static GUEST_CLOCK: Mutex<Option<Arc<device_link::ManualClock>>> = Mutex::new(None);

/// Gives the guests the system's clock back when dropped, also while a failed test
/// unwinds.
struct SystemClockAgain;

impl Drop for SystemClockAgain {
    fn drop(&mut self) {
        *GUEST_CLOCK.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
}

/// [`setup`], for a guest: on [`GUEST_CLOCK`] when there is one.
fn guest_setup() -> Setup {
    let mut setup = setup();
    if let Some(clock) = &*GUEST_CLOCK.lock().unwrap_or_else(|p| p.into_inner()) {
        setup.clock = clock.clone();
    }
    setup
}

fn setup() -> Setup {
    Setup {
        policy: device_link::AddressPolicy::Loopback,
        clock: Arc::new(device_link::SystemClock),
    }
}

/// `reach_link` over loopback, as a long operation of the side's own backend: a
/// session that ends on its own is told on the side's hub, as the use case tells
/// it.
struct LoopbackReach(ReachLinkDto, Arc<frontend::common::event::EventHub>);

impl LongOperation for LoopbackReach {
    type Output = LinkReachedDto;

    fn execute(
        &self,
        progress: Box<dyn Fn(OperationProgress) + Send>,
        cancel: Arc<AtomicBool>,
    ) -> anyhow::Result<LinkReachedDto> {
        // For a test: held until opened, as a reach that takes its time.
        let until = Instant::now() + Duration::from_secs(10);
        while REACH_HELD.load(std::sync::atomic::Ordering::SeqCst) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        let hub = self.1.clone();
        // For a test: a reach whose cancel comes too late to stop it.
        let deaf = AtomicBool::new(false);
        let cancel: &AtomicBool = if REACH_DEAF.load(std::sync::atomic::Ordering::SeqCst) {
            &deaf
        } else {
            &cancel
        };
        let reached = linking::reach_told_with(
            &self.0,
            &guest_setup(),
            &*progress,
            cancel,
            Arc::new(move |said: &str| {
                hub.send_event(frontend::common::event::Event {
                    origin: Origin::LinkManagement(
                        frontend::common::event::LinkManagementEvent::ReachLink,
                    ),
                    ids: Vec::new(),
                    data: Some(said.to_string()),
                })
            }),
        );
        // For a test: held, the session registered, before the reach answers.
        let until = Instant::now() + Duration::from_secs(60);
        while REACHED_HELD.load(std::sync::atomic::Ordering::SeqCst) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        reached
    }
}

/// For a test: reaches wait while this is set.
static REACH_HELD: AtomicBool = AtomicBool::new(false);

/// For a test: a reach that has registered its session waits before it answers.
static REACHED_HELD: AtomicBool = AtomicBool::new(false);

/// Lets held reaches run, hear their cancel and answer when dropped, also while a
/// failed test unwinds.
struct ReleaseReached;

impl Drop for ReleaseReached {
    fn drop(&mut self) {
        for held in [&REACH_HELD, &REACH_DEAF, &REACHED_HELD] {
            held.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

/// For a test: reaches do not hear their cancel (it comes too late).
static REACH_DEAF: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// What the last reach was handed, as the window wrote it.
    static LAST_REACH: std::cell::RefCell<Option<ReachLinkDto>> =
        const { std::cell::RefCell::new(None) };
    /// What the last join was handed, as the window wrote it.
    static LAST_JOIN: std::cell::RefCell<Option<JoinLinkDto>> =
        const { std::cell::RefCell::new(None) };
}

fn last_reach() -> ReachLinkDto {
    LAST_REACH
        .with(|j| j.borrow().clone())
        .expect("a reach was started")
}

fn last_join() -> JoinLinkDto {
    LAST_JOIN
        .with(|j| j.borrow().clone())
        .expect("a join was started")
}

thread_local! {
    /// For a test: the addresses the host's session may listen on, handed to
    /// `prepare_link` in place of the window's none.
    static ALLOWED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn loopback() -> Ports {
    let allowed = ALLOWED.with(|a| a.borrow().clone());
    Ports {
        prepare: Arc::new(move |_, _, dto| {
            let mut dto = dto.clone();
            if !allowed.is_empty() {
                dto.allowed_addresses = allowed.clone();
            }
            linking::prepare_with(&dto, &setup())
        }),
        reach: Rc::new(|ctx, dto| {
            LAST_REACH.with(|j| *j.borrow_mut() = Some(dto.clone()));
            Ok(
                frontend::common::long_operation::lock_or_recover(&ctx.long_operation_manager)
                    .start_operation(LoopbackReach(dto.clone(), ctx.event_hub.clone())),
            )
        }),
        join: Rc::new(|ctx, dto| {
            LAST_JOIN.with(|j| *j.borrow_mut() = Some(dto.clone()));
            frontend::commands::link_management_commands::join_link(ctx, dto)
        }),
        policy: device_link::AddressPolicy::Loopback,
    }
}

/// The window around the dialog, as the application builds it for what the
/// exchange relies on: the copies' and the exchange's own wiring (`wire`, their
/// subscriptions and observers, unchanged), and the window's id seeding on
/// `LoadWork` and `CloseWork` (`app::wiring::project_events`: the first `LoadWork`
/// subscriber seeds, `CloseWork` dismisses the top overlay unless the exchange
/// holds it, then forgets the ids).
struct TestWindow {
    copies: CopiesViewModel,
    vm: ExchangeViewModel,
    ids: crate::app_ids::AppIds,
    app_ctx: Rc<frontend::AppContext>,
    /// How many times `CloseWork` would have dismissed the top overlay.
    dismissed_by_close: Rc<std::cell::Cell<u32>>,
    /// How many `CloseWork` of this window's Work were heard.
    closes_heard: Rc<std::cell::Cell<u32>>,
}

impl std::fmt::Debug for TestWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TestWindow").finish()
    }
}

impl Widget for TestWindow {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        use frontend::common::event::WorkManagementEvent;
        self.copies.wire(ctx);
        self.vm.wire(ctx);
        let (ids, app_ctx) = (self.ids.clone(), self.app_ctx.clone());
        ctx.subscribe_event(
            Origin::WorkManagement(WorkManagementEvent::LoadWork),
            move |event: &Event| {
                if ids.is_bootstrap_or_own(&event.ids)
                    && let Some(&work) = event.ids.first()
                {
                    ids.seed(&app_ctx, work);
                }
            },
        );
        let (ids, dismissed, heard) = (
            self.ids.clone(),
            self.dismissed_by_close.clone(),
            self.closes_heard.clone(),
        );
        ctx.subscribe_event_with_ctx(
            Origin::WorkManagement(WorkManagementEvent::CloseWork),
            move |event: &Event, _c: &mut EventContext| {
                if !ids.is_event_for_my_work(&event.ids) {
                    return;
                }
                heard.set(heard.get() + 1);
                if !super::holds_dialog_through_close(&event.ids) {
                    dismissed.set(dismissed.get() + 1);
                }
                ids.clear();
            },
        );
        Vec::new()
    }

    fn layout_response(&self, _proposal: SizeProposal, _ctx: &LayoutContext) -> LayoutResponse {
        Size::new(0.0, 0.0).into()
    }

    fn children(&self) -> Vec<WidgetId> {
        Vec::new()
    }
}

/// The window of a [`Side`].
fn window() -> teksilo::core::TeksiloWindowId {
    teksilo::core::TeksiloWindowId::new(1)
}

/// One computer: its project, its window's view-models, and the dialog's tree.
struct Side {
    project: RealProject,
    copies: CopiesViewModel,
    save_state: SaveStateViewModel,
    vm: ExchangeViewModel,
    tree: WidgetTree,
    posted: crate::test_support::PostedEvents,
    /// The window's notices, shown in the tree as a window shows them.
    toasts: teksilo::widgets::ToastRegistry,
    /// What the notices are built under.
    toast_host: WidgetId,
    /// Whether the editors hand their text over when the copies ask.
    flush_ok: Rc<std::cell::Cell<bool>>,
    /// The dialog, once built in the tree.
    dialog: Option<WidgetId>,
    /// The dialog's own `on_dismiss`, as the framework calls it.
    on_dismiss: Option<teksilo::core::overlay::OverlayDismissCallback>,
    dismissed_by_close: Rc<std::cell::Cell<u32>>,
    closes_heard: Rc<std::cell::Cell<u32>>,
    /// The comparison's last answer, built in the tree.
    answer_box: Option<WidgetId>,
    state: tempfile::TempDir,
    aside: tempfile::TempDir,
}

impl Side {
    fn new(project: RealProject, name: &'static str) -> Self {
        Self::with_role(project, name, WindowRole::Owner)
    }

    /// [`Self::new`], for a window of the given role on its Work.
    fn with_role(project: RealProject, name: &'static str, role: WindowRole) -> Self {
        let flush_ok = Rc::new(std::cell::Cell::new(true));
        let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
        let request_save: Rc<dyn Fn()> = Rc::new({
            let save_state = save_state.clone();
            move || {
                let _ = save_state.request_save();
            }
        });
        let aside = tempfile::tempdir().unwrap();
        let mut copies = CopiesViewModel::new(
            project.app_ctx.clone(),
            project.ids.clone(),
            Rc::new({
                let flush_ok = flush_ok.clone();
                move || flush_ok.get()
            }),
            save_state.clone(),
            SaveAsViewModel::new(
                project.app_ctx.clone(),
                project.ids.clone(),
                crate::singles::SingleWork::new(project.app_ctx.clone()),
                Signal::new(false),
                Signal::new(None),
            ),
            ProjectSwitchViewModel::new(
                project.app_ctx.clone(),
                Signal::new(false),
                Signal::new(false),
                Signal::new(false),
            ),
            WorkRegistry::new(),
            role,
        );
        copies.set_aside_in(aside.path());
        let state = tempfile::tempdir().unwrap();
        let vm = ExchangeViewModel::with(
            project.app_ctx.clone(),
            project.ids.clone(),
            Rc::new(|| true),
            request_save,
            copies.clone(),
            Rc::new(move || name.to_string()),
            Some(state.path().to_path_buf()),
            loopback(),
        );
        let (mut tree, posted, toasts, toast_host) =
            crate::test_support::tree_with_delivered_events_and_toasts(
                &project.app_ctx,
                // The guest's window only: the host's is as in every other test.
                GUEST_RUNTIME
                    .with(|r| r.borrow().clone())
                    .filter(|_| name == "Laptop"),
            );
        tree.set_window_state(teksilo::core::window::WindowState::new(
            teksilo::core::WindowStateInit {
                id: window(),
                string_id: Some("project".to_string()),
                placement: teksilo::core::window::WindowPlacement::Floating,
                title: "Novel".to_string(),
                size: (1000, 800),
                position: (0, 0),
                focused: true,
                resizable: true,
                always_on_top: false,
            },
        ));
        let dismissed_by_close = Rc::new(std::cell::Cell::new(0));
        let closes_heard = Rc::new(std::cell::Cell::new(0));
        tree.add(TestWindow {
            copies: copies.clone(),
            vm: vm.clone(),
            ids: project.ids.clone(),
            app_ctx: project.app_ctx.clone(),
            dismissed_by_close: dismissed_by_close.clone(),
            closes_heard: closes_heard.clone(),
        });
        tree.layout(SizeProposal::exact(1000.0, 800.0));
        Self {
            project,
            copies,
            save_state,
            vm,
            tree,
            posted,
            toasts,
            toast_host,
            flush_ok,
            dialog: None,
            on_dismiss: None,
            dismissed_by_close,
            closes_heard,
            answer_box: None,
            state,
            aside,
        }
    }

    fn mine(&self) -> String {
        crate::current_project_path(&self.project.app_ctx, &self.project.ids)
            .expect("the window shows its project")
    }

    /// Open the exchange dialog, as *Work ▸ Exchange with another device…* does.
    fn open_dialog(&mut self) {
        let vm = self.vm.clone();
        press(&mut self.tree, move |c| super::present(c, vm.clone()));
        let request = self
            .tree
            .drain_pending_modal_requests()
            .pop()
            .expect("the dialog is presented")
            .request;
        assert_eq!(
            request.title.as_deref(),
            Some("Exchange with another device")
        );
        self.on_dismiss = request.on_dismiss.clone();
        let ModalContent::Deferred(builder) = request.content else {
            panic!("the dialog presents deferred content");
        };
        // A dialog opened before is gone: its window took it down.
        if let Some(old) = self.dialog.take() {
            self.tree.destroy_subtree_for_testing(old);
        }
        self.dialog = Some(builder(&mut self.tree));
        self.layout();
    }

    /// The dialog goes, by a path that is not its own (its window closing): the
    /// framework calls its `on_dismiss`.
    fn dialog_taken_down(&mut self) {
        let dismiss = self.on_dismiss.clone().expect("the dialog was presented");
        press(&mut self.tree, move |c| {
            dismiss(teksilo::core::overlay::DismissReason::Programmatic, c)
        });
    }

    fn layout(&mut self) {
        self.tree.layout(SizeProposal::exact(1000.0, 800.0));
    }

    /// Whether the dialog shows `label` (a button, or a line of text).
    fn shows(&mut self, label: &str) -> bool {
        self.layout();
        self.tree.find_by_label(label).is_some()
    }

    /// Click the button labelled `label` in the dialog.
    fn click(&mut self, label: &str) {
        self.layout();
        let button = self
            .tree
            .find_by_label(label)
            .unwrap_or_else(|| panic!("the dialog offers {label:?} at {:?}", self.vm.stage()));
        click(&mut self.tree, button);
        self.layout();
    }

    /// The dialog's fields.
    fn fields(&mut self) -> Vec<WidgetId> {
        self.layout();
        let mut fields = Vec::new();
        collect(
            &self.tree,
            self.dialog.unwrap(),
            "TextInputField",
            &mut fields,
        );
        fields
    }

    /// Type `text` into the dialog's `nth` field.
    fn type_into(&mut self, nth: usize, text: &str) {
        let field = self.fields()[nth];
        self.tree.dispatch_event(WidgetEvent::AccessAction {
            action: teksilo::core::accesskit::Action::SetValue,
            target: Some(field),
            target_node: teksilo::core::accessibility::widget_id_to_node_id(field),
            data: Some(teksilo::core::accesskit::ActionData::Value(text.into())),
        });
        self.tree.request_frame();
        self.tree
            .tick_animations(std::time::Duration::from_millis(16));
        self.layout();
    }

    /// The first control of the dialog in Tab order: where a rebuilt card puts the
    /// focus, and its initial focus.
    fn first_control(&mut self) -> WidgetId {
        self.layout();
        self.tree
            .focusables_in_tab_order(self.dialog.unwrap())
            .first()
            .copied()
            .expect("the dialog has a control")
    }

    /// Hand the window's subscriptions every backend event posted so far, as the
    /// event loop does.
    fn deliver(&mut self) {
        self.posted.deliver_all(&mut self.tree);
        self.layout();
    }

    /// The comparison's answer the copies feature shows: its title, and whether it
    /// offers each of `labels`. Left built in the tree.
    fn answer(&mut self, labels: &[&str]) -> (String, Vec<bool>) {
        let request = self
            .tree
            .drain_pending_modal_requests()
            .pop()
            .expect("the comparison is answered")
            .request;
        let ModalContent::Deferred(builder) = request.content else {
            panic!("a MessageBox presents deferred content");
        };
        // An answer shown before is gone: its window took it down.
        if let Some(old) = self.answer_box.take() {
            self.tree.destroy_subtree_for_testing(old);
        }
        self.answer_box = Some(builder(&mut self.tree));
        self.layout();
        let offered = labels
            .iter()
            .map(|l| self.tree.find_by_label(l).is_some())
            .collect();
        (request.title.unwrap_or_default(), offered)
    }

    /// The comparison's answer goes, as a message box goes once answered: what
    /// it held goes with it.
    fn answer_taken_down(&mut self) {
        if let Some(old) = self.answer_box.take() {
            self.tree.destroy_subtree_for_testing(old);
        }
    }

    /// Click `label` in the comparison's answer, which then goes.
    fn answer_with(&mut self, label: &str) {
        self.click(label);
        self.answer_taken_down();
    }

    /// The notices the window shows, as it shows them: each one's title, then
    /// every line of text under that title, in order (what the notice says
    /// under its title comes first, then the notice's own controls).
    fn notices(&mut self) -> Vec<(String, Vec<String>)> {
        // The window shows the notices about the Work it is on, as the
        // application binds it when a Work is loaded.
        let work = self.project.ids.work_id.get();
        self.toasts
            .set_window_audience(window(), work.map(teksilo::widgets::ToastAudience::new));
        self.layout();
        let mut surfaces = Vec::new();
        collect(&self.tree, self.toast_host, "ToastSurface", &mut surfaces);
        surfaces
            .into_iter()
            .filter_map(|surface| {
                let title = self
                    .tree
                    .try_accessibility_node(surface)?
                    .name()?
                    .to_string();
                let mut under = Vec::new();
                said_under(&self.tree, surface, &title, &mut under);
                under.dedup();
                Some((title, under))
            })
            .collect()
    }

    /// What the notice titled `title` says under its title, or `None` when the
    /// window shows no such notice.
    fn notice(&mut self, title: &str) -> Option<Vec<String>> {
        self.notices()
            .into_iter()
            .find(|(shown, _)| shown == title)
            .map(|(_, under)| under)
    }

    fn ending(&self) -> Ending {
        match self.vm.stage() {
            Stage::Ended(e) => e,
            other => panic!("not ended: {other:?}"),
        }
    }

    fn add_scene(&self, title: &str) {
        let after = self.project.scenes()[0].0;
        self.project.add_scene_after(after, title);
        self.project.save();
    }

    /// A scene added in the window and not saved: the window holds it, the
    /// project's file does not.
    fn add_scene_unsaved(&self, title: &str) {
        let after = self.project.scenes()[0].0;
        self.project.add_scene_after(after, title);
        self.save_state.bump_dirty();
    }
}

fn collect(tree: &WidgetTree, root: WidgetId, needle: &str, out: &mut Vec<WidgetId>) {
    if tree
        .widget_type_name(root)
        .is_some_and(|t| t.contains(needle))
    {
        out.push(root);
    }
    for c in tree.children(root) {
        collect(tree, c, needle, out);
    }
}

/// What the widgets under `root` say, in order, `title` apart.
fn said_under(tree: &WidgetTree, root: WidgetId, title: &str, out: &mut Vec<String>) {
    for child in tree.children(root) {
        if let Some(name) = tree
            .try_accessibility_node(child)
            .and_then(|node| node.name().map(str::to_string))
            .filter(|name| !name.is_empty() && name != title)
        {
            out.push(name);
        }
        said_under(tree, child, title, out);
    }
}

/// Deliver what ends on either side until `done` holds.
fn until(host: &mut Side, guest: &mut Side, what: &str, done: impl Fn(&Side, &Side) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        host.deliver();
        guest.deliver();
        if done(host, guest) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{what}: host at {:?}, guest at {:?}",
            host.vm.stage(),
            guest.vm.stage()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Two computers with the same project: the host's, and a copy of its file opened
/// by another backend.
fn two_computers() -> (Side, Side) {
    two_computers_with(WindowRole::Owner)
}

/// [`two_computers`], the host's window having the role `host_role` on its Work.
fn two_computers_with(host_role: WindowRole) -> (Side, Side) {
    let host = RealProject::empty_novel();
    host.save();
    let dir = tempfile::tempdir().unwrap();
    let theirs = dir.path().join("Novel.skrib");
    std::fs::copy(&host.path, &theirs).unwrap();
    let guest = RealProject::opened(theirs, dir);
    (
        Side::with_role(host, "Desk", host_role),
        Side::new(guest, "Laptop"),
    )
}

fn state(path: &str) -> String {
    skrib_format::lineage::state_fingerprint(&skrib_format::read_bundle(path).unwrap())
}

fn titles(path: &str) -> Vec<String> {
    let bundle = skrib_format::read_bundle(path).unwrap();
    bundle
        .binders
        .iter()
        .flat_map(|b| &b.items)
        .map(|row| row.item.title.clone())
        .collect()
}

/// The host shows a code through its dialog; the guest enters it through its own
/// dialog, typing the address and the code; the host is asked about the guest.
fn up_to_the_question(host: &mut Side, guest: &mut Side) -> (String, String) {
    host.open_dialog();
    // The focus opens on the first choice.
    let first = host.first_control();
    assert_eq!(Some(first), host.tree.find_by_label("Show a code"));
    host.click("Show a code");
    show_code(host);
    let Stage::ShowingCode { shown, .. } = host.vm.stage() else {
        panic!("{:?}", host.vm.stage());
    };
    assert!(host.vm.session().is_some());
    let address = shown.addresses[0].clone();
    assert!(address.starts_with("127.0.0.1:"), "{address}");
    // The code is drawn, and named by the code to type.
    assert!(host.shows(&format!(
        "A code another device can read. The same exchange opens with the address {address} and the code {}.",
        shown.typed_code
    )));
    assert!(host.shows("The code works for one exchange, for 10 minutes at most. After that, nothing listens on this computer."));

    guest.open_dialog();
    guest.click("Enter a code");
    // The focus opens on the address field.
    let first = guest.first_control();
    assert!(guest.fields().contains(&first), "{first:?}");
    guest.type_into(0, &address);
    // Typed in lower case, without its dashes.
    guest.type_into(1, &shown.typed_code.replace('-', " ").to_lowercase());
    guest.click("Connect");
    until(host, guest, "the guest reaches the host", |h, g| {
        matches!(g.vm.stage(), Stage::Confirming { .. })
            && h.vm.progress().get().0 == super::state::Phase::PeerDeciding
    });
    // The guest is told who it reached, and that it is the first time; the host,
    // that a device is in and its writer decides. Nothing was sent.
    assert!(guest.shows("You reached Desk"));
    assert!(guest.shows("Send this project's copy to Desk?"));
    assert!(guest.shows(
        "This computer reaches Desk for the first time. Make sure it is the device showing the code."
    ));
    assert!(guest.shows("Desk waits up to 10 minutes for your answer."));
    assert!(host.shows(
        "A device reached this computer. Its writer is deciding whether to send its copy; nothing has been sent."
    ));
    assert!(matches!(host.vm.stage(), Stage::ShowingCode { .. }));
    guest.click("Send");
    until(host, guest, "the device comes", |h, _| {
        matches!(h.vm.stage(), Stage::Asking { .. })
    });
    // The guest names the host while it waits for its answer.
    assert!(guest.shows("Exchanging with Desk"));
    assert!(host.shows("Laptop wants to exchange this project"));
    assert!(host.shows("This is the first time Laptop connects to this computer. Make sure it is the device you are exchanging with."));
    (address, shown.typed_code)
}

/// The host's copy written, its code shown.
fn show_code(host: &mut Side) {
    until_one(host, "the code", |s| {
        !matches!(s.vm.stage(), Stage::Readying { .. })
    });
}

/// Say yes, and let the exchange run until the host's dialog no longer runs a
/// step and the guest's has ended or still waits for the host.
fn exchange(host: &mut Side, guest: &mut Side) {
    host.click("Exchange");
    until(host, guest, "the exchange ends", |h, g| {
        let host_done = matches!(h.vm.stage(), Stage::Ended(_) | Stage::Deciding { .. });
        let guest_done = matches!(g.vm.stage(), Stage::Ended(_))
            || matches!(h.vm.stage(), Stage::Deciding { .. });
        host_done && guest_done
    });
}

/// Deliver what ends on `side` until `done` holds.
fn until_one(side: &mut Side, what: &str, done: impl Fn(&Side) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        side.deliver();
        if done(side) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{what}: at {:?}",
            side.vm.stage()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// *Compare and decide…* in the dialog: the copy that came goes to the copies'
/// comparison, whose answer is returned as [`Side::answer`] gives it.
fn compare_what_came(side: &mut Side, labels: &[&str]) -> (String, Vec<bool>) {
    side.click("Compare and decide…");
    until_one(side, "the comparison", |s| {
        !s.copies.waits_for_a_save() && s.copies.running_ops().is_empty()
    });
    side.answer(labels)
}

/// Choose *Replace this project* in the comparison's answer, and let it run.
fn replace(side: &mut Side) {
    side.click(REPLACE);
    until_one(side, "the replacement", |s| {
        s.copies.running_ops().is_empty()
    });
}

const REPLACE: &str = "Replace this project";
const MERGE: &str = "Bring them together…";
const OPEN_COPY: &str = "Open the copy";

#[test]
fn identical_projects_exchange_nothing() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        assert!(matches!(
            host.ending(),
            Ending::Served {
                outcome: ServeLinkOutcome::Identical,
                ..
            }
        ));
        assert!(matches!(
            guest.ending(),
            Ending::Joined {
                outcome: JoinLinkOutcome::Identical,
                ..
            }
        ));
        assert!(host.shows(
            "Laptop and this computer hold the same version of this project. Nothing was sent."
        ));
        assert!(guest.shows(
            "Desk and this computer hold the same version of this project. Nothing was sent."
        ));
        assert!(!host.shows("Compare and decide…"));
        // Every session is closed.
        assert_eq!(host.vm.session(), None);
        assert!(linking::open_session_ids().is_empty());
    });
}

// ── nothing sent, the other device still waits (through the real backend) ────

/// What a test does to the copy about to be sent, once: the backend then
/// refuses it before it takes the other device.
#[derive(Clone, Copy, Debug)]
enum Spoil {
    /// Bytes that are no project (`[link-copy-unreadable]`).
    Unreadable,
    /// The file grows while the backend copies it (`[link-copy-changed]`).
    Changing,
    /// Another device's key than the one that came (`[link-not-confirmed]`).
    OtherKey,
    /// A copy of another project (`[link-other-project]`, a reply only).
    OtherProject,
}

/// A file that grows while it is read: made large first (so that reading it
/// takes a while), then a little more every millisecond on another thread, a
/// bounded number of times: a reader that reads to its end always gets there.
fn keep_growing(path: &str, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(&vec![0u8; 32 * 1024 * 1024]).unwrap();
    std::thread::spawn(move || {
        for _ in 0..400 {
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            let _ = file.write_all(&[0u8; 4096]);
            let _ = file.flush();
            std::thread::sleep(Duration::from_millis(1));
        }
    })
}

/// The thread that makes a file grow, once started.
type Grower = Rc<RefCell<Option<std::thread::JoinHandle<()>>>>;

/// Arm the hook before the host's `step`: spoil the copy once, as `spoil` says.
/// Returns what stops a file that keeps growing.
fn spoil_once(step: Step, spoil: Spoil) -> (Arc<AtomicBool>, Grower) {
    let stop = Arc::new(AtomicBool::new(false));
    let grower = Rc::new(RefCell::new(None));
    let armed = std::cell::Cell::new(true);
    let other = RealProject::empty_novel();
    other.save();
    let other_path = other.path.to_string_lossy().into_owned();
    let (stop2, grower2) = (stop.clone(), grower.clone());
    super::BEFORE_SENDING.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move |at, path: &mut String, key: &mut String| {
            if at != step || !armed.replace(false) {
                return;
            }
            let _keep = &other;
            match spoil {
                Spoil::Unreadable => std::fs::write(&*path, b"not a project").unwrap(),
                Spoil::Changing => {
                    *grower2.borrow_mut() = Some(keep_growing(path, stop2.clone()));
                }
                Spoil::OtherKey => *key = "00".repeat(32),
                Spoil::OtherProject => {
                    std::fs::copy(&other_path, &*path).unwrap();
                }
            }
        }));
    });
    (stop, grower)
}

fn disarm(stop: &AtomicBool, grower: &RefCell<Option<std::thread::JoinHandle<()>>>) {
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    if let Some(handle) = grower.borrow_mut().take() {
        handle.join().unwrap();
    }
    super::BEFORE_SENDING.with(|hook| hook.borrow_mut().take());
}

/// The host's yes sent nothing, refused by the backend with `tag` before it took
/// the guest: the session stays, the guest still waits, the host is asked again
/// and told why; the next yes writes the copy again and the exchange goes on.
fn a_serve_that_sent_nothing_is_tried_again(spoil: Spoil, tag: &str, said: &str) {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        up_to_the_question(&mut host, &mut guest);
        let (stop, grower) = spoil_once(Step::Serve, spoil);
        host.click("Exchange");
        until(&mut host, &mut guest, "the refusal", |h, _| {
            matches!(
                h.vm.stage(),
                Stage::Asking {
                    unsent: Some(_),
                    ..
                }
            )
        });
        disarm(&stop, &grower);
        let Stage::Asking {
            unsent: Some(error),
            ..
        } = host.vm.stage()
        else {
            unreachable!()
        };
        assert!(
            frontend::common::refusal_tags::opens(&error, tag),
            "{spoil:?}: {error}"
        );
        assert!(host.vm.session().is_some(), "{spoil:?}: the session stays");
        // The host's session, and the guest's, whose join still runs.
        assert_eq!(linking::open_session_ids().len(), 2);
        assert!(host.shows(said), "{spoil:?}");
        assert!(host.shows(
            "Nothing was sent, and Laptop still waits for your answer. Exchange writes this project's copy again and sends it; Refuse ends the session."
        ));
        assert!(
            matches!(guest.vm.stage(), Stage::Joining { .. }),
            "{spoil:?}: the guest still waits: {:?}",
            guest.vm.stage()
        );
        // Again: the copy is written again, and the exchange goes through.
        exchange(&mut host, &mut guest);
        assert!(
            matches!(
                host.ending(),
                Ending::Served {
                    outcome: ServeLinkOutcome::Identical,
                    ..
                }
            ),
            "{spoil:?}: {:?}",
            host.ending()
        );
        assert!(matches!(
            guest.ending(),
            Ending::Joined {
                outcome: JoinLinkOutcome::Identical,
                ..
            }
        ));
        assert!(linking::open_session_ids().is_empty());
    });
}

#[test]
fn a_serve_of_a_copy_that_does_not_read_is_tried_again() {
    a_serve_that_sent_nothing_is_tried_again(
        Spoil::Unreadable,
        frontend::link_management::COPY_UNREADABLE_TAG,
        "Nothing was sent: this project's copy for the other device could not be read back.",
    );
}

#[test]
fn a_serve_of_a_copy_that_changed_is_tried_again() {
    a_serve_that_sent_nothing_is_tried_again(
        Spoil::Changing,
        frontend::link_management::COPY_CHANGED_TAG,
        "Nothing was sent: this project's copy changed while it was being copied.",
    );
}

#[test]
fn a_serve_to_another_device_than_the_one_named_is_tried_again() {
    a_serve_that_sent_nothing_is_tried_again(
        Spoil::OtherKey,
        frontend::link_management::NOT_CONFIRMED_TAG,
        "Nothing was sent: the device in the session is not the one you said yes to.",
    );
}

/// Both changed and brought together here: the merged project is refused by the
/// backend with `tag` before it takes the guest back. The decision comes back with
/// the merge kept and *Send the merged project*; the guest still waits; sending
/// again goes through.
fn a_reply_that_sent_nothing_is_tried_again(spoil: Spoil, tag: &str, said: &str) {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        host.add_scene("Written on the desk");
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let (stop, grower) = spoil_once(Step::Reply, spoil);
        bring_together_here(&mut host);
        until(&mut host, &mut guest, "the refusal", |h, _| {
            matches!(
                h.vm.stage(),
                Stage::Deciding {
                    note: Some(DecideNote::ResultNotSent { .. }),
                    ..
                }
            )
        });
        disarm(&stop, &grower);
        let Stage::Deciding {
            note: Some(DecideNote::ResultNotSent { error }),
            merged: true,
            ..
        } = host.vm.stage()
        else {
            panic!("{:?}", host.vm.stage())
        };
        assert!(
            frontend::common::refusal_tags::opens(&error, tag),
            "{spoil:?}: {error}"
        );
        assert!(host.vm.session().is_some());
        assert!(host.shows(said), "{spoil:?}");
        assert!(host.shows(
            "The merged project was not sent, and Laptop still waits: send it again, or send nothing back."
        ));
        assert!(host.shows("Send the merged project"));
        assert!(!host.shows("Compare and decide…"));
        assert!(matches!(guest.vm.stage(), Stage::Joining { .. }));
        host.click("Send the merged project");
        until(&mut host, &mut guest, "the result goes back", |h, g| {
            matches!(h.vm.stage(), Stage::Ended(_)) && matches!(g.vm.stage(), Stage::Ended(_))
        });
        assert!(
            matches!(
                host.ending(),
                Ending::Replied {
                    outcome: ReplyLinkOutcome::Sent,
                    with_result: true,
                    ..
                }
            ),
            "{spoil:?}: {:?}",
            host.ending()
        );
        assert!(matches!(
            guest.ending(),
            Ending::Joined {
                outcome: JoinLinkOutcome::Received,
                ..
            }
        ));
        assert!(linking::open_session_ids().is_empty());
    });
}

/// *Compare and decide…*, *Bring them together…* and *Bring together*, from the
/// decision, until the merge is written.
fn bring_together_here(host: &mut Side) {
    compare_what_came(host, &[MERGE]);
    host.click(MERGE);
    until_one(host, "the review", |s| s.copies.running_ops().is_empty());
    let review = host
        .tree
        .drain_pending_modal_requests()
        .pop()
        .expect("the review")
        .request;
    let ModalContent::Deferred(builder) = review.content else {
        panic!("the review presents deferred content");
    };
    builder(&mut host.tree);
    host.click("Bring together");
    until_one(host, "the merge", |s| s.copies.running_ops().is_empty());
}

#[test]
fn a_reply_of_another_project_is_tried_again() {
    a_reply_that_sent_nothing_is_tried_again(
        Spoil::OtherProject,
        frontend::link_management::OTHER_PROJECT_TAG,
        "Nothing was sent: the merged project is not a copy of the other device's project.",
    );
}

#[test]
fn a_reply_of_a_merged_project_that_does_not_read_is_tried_again() {
    a_reply_that_sent_nothing_is_tried_again(
        Spoil::Unreadable,
        frontend::link_management::COPY_UNREADABLE_TAG,
        "Nothing was sent: the merged project's copy could not be read back.",
    );
}

#[test]
fn a_reply_of_a_merged_project_that_changed_is_tried_again() {
    a_reply_that_sent_nothing_is_tried_again(
        Spoil::Changing,
        frontend::link_management::COPY_CHANGED_TAG,
        "Nothing was sent: the merged project changed while it was being copied.",
    );
}

#[test]
fn a_newer_version_on_the_other_device_replaces_this_project_once_the_writer_agrees() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        let (host_before, guest_state) = (state(&host.mine()), state(&guest.mine()));
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        assert!(matches!(
            host.ending(),
            Ending::Served {
                outcome: ServeLinkOutcome::Received,
                relation: LinkRelation::OtherIsNewer,
                ..
            }
        ));
        assert!(matches!(
            guest.ending(),
            Ending::Joined {
                outcome: JoinLinkOutcome::SentMine,
                relation: JoinRelation::MineIsNewer,
                ..
            }
        ));
        assert!(host.shows("Laptop has a newer version of this project, and it is on this computer now. Nothing is replaced until you choose."));
        // The size Laptop announced for its copy is said with it.
        let Ending::Served { size, .. } = host.ending() else {
            unreachable!()
        };
        assert_eq!(
            size,
            std::fs::metadata(host.ending().incoming().unwrap())
                .unwrap()
                .len()
        );
        assert!(host.shows(&format!(
            "What Laptop sent is {}.",
            crate::shared::units::byte_size(size)
        )));
        assert!(
            guest.shows(
                "This computer's version was the newer. Desk received it whole and said it takes it: nothing is replaced there until its writer decides."
            )
        );
        // Nothing replaced yet.
        assert_eq!(state(&host.mine()), host_before);
        assert!(linking::open_session_ids().is_empty());

        let (title, offered) = compare_what_came(&mut host, &[REPLACE, OPEN_COPY]);
        assert_eq!(title, "The copy is newer");
        assert_eq!(offered, [true, true]);
        // The copy is named by the project and the device it came from.
        assert!(host.shows("Novel (Laptop).skrib is a later state of this project: it started from what this project holds, and was changed after."));
        replace(&mut host);
        assert_eq!(state(&host.project.path.to_string_lossy()), guest_state);
        assert!(
            titles(&host.project.path.to_string_lossy())
                .contains(&"Written on the laptop".to_string())
        );
        // The file replaced is kept with the versions set aside.
        let kept: Vec<_> = std::fs::read_dir(host.aside.path())
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "skrib"))
            .collect();
        assert_eq!(kept.len(), 1, "{kept:?}");
    });
}

#[test]
fn a_newer_version_here_reaches_the_other_device_which_replaces_its_project() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        host.add_scene("Written on the desk");
        let host_state = state(&host.mine());
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        assert!(matches!(
            host.ending(),
            Ending::Served {
                outcome: ServeLinkOutcome::SentMine,
                relation: LinkRelation::MineIsNewer,
                ..
            }
        ));
        assert!(matches!(
            guest.ending(),
            Ending::Joined {
                outcome: JoinLinkOutcome::Received,
                relation: JoinRelation::OtherIsNewer,
                ..
            }
        ));
        assert!(host.shows(
            "This computer's version was the newer. Laptop received it whole and said it takes it: nothing is replaced there until its writer decides."
        ));
        assert!(guest.shows("Desk has a newer version of this project, and it is on this computer now. Nothing is replaced until you choose."));
        let (title, offered) = compare_what_came(&mut guest, &[REPLACE]);
        assert_eq!(title, "The copy is newer");
        assert_eq!(offered, [true]);
        replace(&mut guest);
        assert_eq!(state(&guest.project.path.to_string_lossy()), host_state);
        assert!(
            titles(&guest.project.path.to_string_lossy())
                .contains(&"Written on the desk".to_string())
        );
    });
}

/// Both changed: the host brings the two together through the copies' review,
/// the merged project goes back, and the guest replaces its project with it.
#[test]
fn both_changed_are_brought_together_and_the_result_goes_back() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        host.add_scene("Written on the desk");
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        assert!(matches!(
            host.vm.stage(),
            Stage::Deciding {
                relation: LinkRelation::BothChanged,
                ..
            }
        ));
        // The guest waits for the host's writer by the backend's own defaults: for
        // the yes, longer than the host gives its writer; once its copy was taken,
        // the host's whole review.
        let join = last_join();
        assert_eq!(join.wait_secs, 0);
        assert!(!join.session_id.is_empty());
        let reach = last_reach();
        assert_eq!(reach.label, "Laptop");
        assert!(reach.payload.is_empty() && !reach.address.is_empty());
        assert!(!reach.mine_path.is_empty() && !reach.scratch_dir.is_empty());
        assert!(host.vm.session().is_some(), "the other device waits");
        // The guest heard, through its own wiring, that its version was taken
        // and that it now waits for the merge.
        until(
            &mut host,
            &mut guest,
            "the copy taken",
            |_, g| matches!(g.vm.stage(), Stage::Joining { run, .. } if run.taken),
        );
        assert!(host.shows("Laptop waits for your decision"));
        assert!(host.shows("The exchange stays open up to 60 minutes after your yes."));

        let (title, offered) = compare_what_came(&mut host, &[MERGE, OPEN_COPY, REPLACE]);
        assert_eq!(title, "Both were changed");
        assert_eq!(offered, [true, true, false]);
        assert!(
            matches!(host.vm.stage(), Stage::Deciding { .. }),
            "the dialog stays"
        );
        host.click(MERGE);
        until_one(&mut host, "the review", |s| {
            s.copies.running_ops().is_empty()
        });
        let review = host
            .tree
            .drain_pending_modal_requests()
            .pop()
            .expect("the review")
            .request;
        assert_eq!(review.title.as_deref(), Some("Bring the two together"));
        let ModalContent::Deferred(builder) = review.content else {
            panic!("the review presents deferred content");
        };
        builder(&mut host.tree);
        host.click("Bring together");
        assert!(matches!(host.vm.stage(), Stage::Merging { .. }));
        until_one(&mut host, "the merge", |s| {
            s.copies.running_ops().is_empty()
        });
        assert!(
            matches!(host.vm.stage(), Stage::Reloading { .. }),
            "{:?}",
            host.vm.stage()
        );
        let merged = titles(&host.project.path.to_string_lossy());
        assert!(
            merged.contains(&"Written on the desk".to_string()),
            "{merged:?}"
        );
        assert!(
            merged.contains(&"Written on the laptop".to_string()),
            "{merged:?}"
        );

        // The window reopened the merged project in place (the copies' own
        // reopen): its `CloseWork` left the exchange dialog up, its `LoadWork`
        // seeded the ids, and the exchange's own observers saw it. Nothing is fed
        // by hand.
        until(&mut host, &mut guest, "the result goes back", |h, g| {
            matches!(h.vm.stage(), Stage::Ended(_)) && matches!(g.vm.stage(), Stage::Ended(_))
        });
        assert!(
            host.closes_heard.get() >= 1,
            "the reopen closed the Work the merge started from"
        );
        assert_eq!(
            host.dismissed_by_close.get(),
            0,
            "the dialog stays through the reopen"
        );
        assert!(matches!(
            host.ending(),
            Ending::Replied {
                outcome: ReplyLinkOutcome::Sent,
                with_result: true,
                ..
            }
        ));
        assert!(host.shows("The merged project reached Laptop whole, and Laptop said it takes it: nothing is replaced there until its writer decides."));
        assert!(host.shows("This project holds the two versions brought together."));
        assert!(!super::holds_dialog_through_close(&[
            1, 2, 3, 4, 5, 6, 7, 8
        ]));
        assert!(linking::open_session_ids().is_empty());
        assert!(matches!(
            guest.ending(),
            Ending::Joined {
                outcome: JoinLinkOutcome::Received,
                relation: JoinRelation::OtherIsNewer,
                ..
            }
        ));
        let (title, _) = compare_what_came(&mut guest, &[REPLACE]);
        assert_eq!(title, "The copy is newer");
        replace(&mut guest);
        let theirs = titles(&guest.project.path.to_string_lossy());
        assert!(
            theirs.contains(&"Written on the desk".to_string()),
            "{theirs:?}"
        );
        assert!(
            theirs.contains(&"Written on the laptop".to_string()),
            "{theirs:?}"
        );
        assert_eq!(
            state(&guest.project.path.to_string_lossy()),
            state(&host.project.path.to_string_lossy())
        );
    });
}

/// *Compare and decide…* on an ending saves this project first. The save fails:
/// the dialog stays on the ending, says the comparison did not start and why,
/// and the copy that came is still there; comparing again, once the project can
/// be saved, goes on.
#[test]
fn a_comparison_whose_save_failed_is_said_on_the_ending() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let ending = host.ending();
        let incoming = ending.incoming().unwrap().to_string();
        host.add_scene_unsaved("Typed here");
        host.project.make_unwritable();
        host.click("Compare and decide…");
        assert!(matches!(host.vm.stage(), Stage::Comparing { .. }));
        assert!(host.shows("Comparing what Laptop sent"));
        until_one(&mut host, "the save's failure", |s| {
            !matches!(s.vm.stage(), Stage::Comparing { .. })
        });
        assert_eq!(host.vm.stage(), Stage::Ended(ending));
        assert!(
            host.shows("The comparison did not start. What Laptop sent is still on this computer.")
        );
        assert!(host.shows(
            "Nothing was compared: this project could not be saved first. What stopped the save says why."
        ));
        assert!(host.shows("Compare and decide…"), "it can be tried again");
        assert!(Path::new(&incoming).exists());
        assert!(host.on_dismiss.is_some() && host.vm.stage() != Stage::Closed);
    });
}

/// The save before the comparison lands, but the window shows another project by
/// then: the comparison is not made, and the ending says so in those words, not
/// that the save failed.
#[test]
fn a_comparison_whose_window_moved_on_says_so() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let ending = host.ending();
        host.add_scene_unsaved("Typed here");
        host.click("Compare and decide…");
        assert!(matches!(host.vm.stage(), Stage::Comparing { .. }));
        assert!(host.copies.waits_for_a_save());
        // The window shows another Work before the save's end is heard.
        host.project.ids.work_id.set(Some(u64::MAX));
        until_one(&mut host, "the save's end", |s| {
            !matches!(s.vm.stage(), Stage::Comparing { .. })
        });
        assert_eq!(host.vm.stage(), Stage::Ended(ending));
        assert!(host.shows("Nothing was compared: this window shows another project now."));
        assert!(!host.shows(
            "Nothing was compared: this project could not be saved first. What stopped the save says why."
        ));
    });
}

/// The copy's folder is gone when the comparison is asked for (nothing in the
/// dialog lets that happen today; the exchange still says it rather than stay on
/// a screen with no button): the ending comes back without the copy, and says so.
#[test]
fn a_copy_whose_folder_is_gone_is_said_on_the_ending() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let ending = host.ending();
        host.vm.let_go();
        host.click("Compare and decide…");
        assert_eq!(host.vm.stage(), Stage::Ended(ending.without_incoming()));
        assert!(
            host.shows("Nothing was compared: what Laptop sent is no longer on this computer.")
        );
        assert!(!host.shows("Compare and decide…"));
        assert!(host.shows("Close"));
    });
}

/// The same while a Save As runs: refused at once, said on the ending.
#[test]
fn a_comparison_during_a_save_as_is_said_on_the_ending() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let ending = host.ending();
        let away = tempfile::tempdir().unwrap();
        let target = away.path().join("Elsewhere.skrib");
        let save_as = host.copies.save_as_for_tests();
        press(&mut host.tree, move |c| {
            save_as.begin(c, target.to_string_lossy().into_owned(), false)
        });
        assert!(host.copies.save_as_for_tests().is_running());
        host.click("Compare and decide…");
        assert_eq!(host.vm.stage(), Stage::Ended(ending));
        assert!(
            host.shows("The comparison did not start. What Laptop sent is still on this computer.")
        );
        assert!(host.shows("Save this project first: a copy is compared with what is on disk."));
        assert!(host.shows("Compare and decide…"), "it can be tried again");
    });
}

/// A window closes (or the program quits) with a copy that came handed to the
/// comparison: on the decision, the other device waiting; or from an ending,
/// the comparison started and the dialog gone. Nothing of the exchange is kept
/// alive by what it handed over: once every owner outside it is gone, the
/// exchange is freed and its scratch folder deleted with what it holds.
#[test]
fn a_window_closed_with_a_copy_handed_over_frees_the_exchange_and_its_folder() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        // On the decision, after Compare and decide.
        let (mut host, mut guest) = two_computers();
        host.add_scene("Written on the desk");
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        compare_what_came(&mut host, &[MERGE]);
        assert!(matches!(host.vm.stage(), Stage::Deciding { .. }));
        let (weak, folder) = (
            host.vm.weak_for_tests(),
            host.vm.scratch_path().expect("the copy came into it"),
        );
        assert!(folder.is_dir());
        // The program quits with the decision on screen: the windows go without
        // their dialog being told, and the sessions are closed apart, as
        // `end_all` does. Nothing the exchange handed over (the copy, the watch on
        // the merge) keeps it alive.
        drop(host);
        drop(guest);
        assert_eq!(weak.strong_count(), 0, "the exchange is freed");
        assert!(!folder.exists(), "its scratch folder is deleted");
        for session in linking::open_session_ids() {
            let _ = linking::close(&frontend::link_management::CloseLinkDto {
                session_id: session,
            });
        }

        // From an ending, the comparison started and the dialog gone.
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        compare_what_came(&mut host, &[OPEN_COPY]);
        assert!(matches!(host.vm.stage(), Stage::HandedOver { .. }));
        let (weak, folder) = (
            host.vm.weak_for_tests(),
            host.vm.scratch_path().expect("the copy came into it"),
        );
        drop(host);
        drop(guest);
        assert_eq!(weak.strong_count(), 0, "the exchange is freed");
        assert!(!folder.exists(), "its scratch folder is deleted");
    });
}

/// The writer types while the other device waits for the decision: *Compare
/// and decide…* saves what the window holds first, as the copies' own
/// comparisons do, then compares. Nothing typed is left out of the comparison,
/// and the comparison is not refused for something unsaved.
#[test]
fn what_is_typed_while_deciding_is_saved_before_the_comparison() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        host.add_scene("Written on the desk");
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        assert!(matches!(host.vm.stage(), Stage::Deciding { .. }));
        host.add_scene_unsaved("Typed while deciding");
        assert!(host.save_state.is_unsaved());
        assert!(!titles(&host.mine()).contains(&"Typed while deciding".to_string()));

        let (title, offered) = compare_what_came(&mut host, &[MERGE, OPEN_COPY, REPLACE]);
        assert_eq!(title, "Both were changed");
        assert_eq!(offered, [true, true, false]);
        assert!(!host.save_state.is_unsaved());
        assert!(titles(&host.mine()).contains(&"Typed while deciding".to_string()));
        assert!(matches!(host.vm.stage(), Stage::Deciding { .. }));

        host.click("Send nothing back");
        until(&mut host, &mut guest, "the answer", |h, g| {
            matches!(h.vm.stage(), Stage::Ended(_)) && matches!(g.vm.stage(), Stage::Ended(_))
        });
        assert!(linking::open_session_ids().is_empty());
    });
}

#[test]
fn both_changed_and_nothing_sent_back_keeps_the_two_apart() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        host.add_scene("Written on the desk");
        guest.add_scene("Written on the laptop");
        let (host_state, guest_state) = (state(&host.mine()), state(&guest.mine()));
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        host.click("Send nothing back");
        until(&mut host, &mut guest, "the answer", |h, g| {
            matches!(h.vm.stage(), Stage::Ended(_)) && matches!(g.vm.stage(), Stage::Ended(_))
        });
        assert!(matches!(
            host.ending(),
            Ending::Replied {
                outcome: ReplyLinkOutcome::NothingSent,
                with_result: false,
                ..
            }
        ));
        assert!(matches!(
            guest.ending(),
            Ending::Joined {
                outcome: JoinLinkOutcome::NoResult,
                ..
            }
        ));
        assert!(
            host.shows("Laptop was told that nothing comes back: the two versions stay apart.")
        );
        assert!(guest.shows("Desk received this computer's version and sent nothing back. This project was not changed."));
        assert_eq!(state(&host.mine()), host_state);
        assert_eq!(state(&guest.mine()), guest_state);
        assert!(linking::open_session_ids().is_empty());
    });
}

/// A code refused is said as what answered said, with no claim that the code is
/// wrong, and the guest is offered to try again, never to show a code. The host's
/// session goes on, and stopping it closes it.
#[test]
fn a_refused_code_is_said_for_what_it_is_and_the_host_session_goes_on() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        host.open_dialog();
        host.click("Show a code");
        show_code(&mut host);
        let Stage::ShowingCode { shown, .. } = host.vm.stage() else {
            panic!();
        };
        let wrong = if shown.typed_code.starts_with('0') {
            "1111-1111-1111-1111-1111"
        } else {
            "0000-0000-0000-0000-0000"
        };
        guest.open_dialog();
        guest.click("Enter a code");
        guest.type_into(0, &shown.addresses[0]);
        guest.type_into(1, wrong);
        guest.click("Connect");
        until(&mut host, &mut guest, "the refusal", |_, g| {
            matches!(g.vm.stage(), Stage::Ended(_))
        });
        assert!(matches!(
            guest.ending(),
            Ending::Refused { step: Step::Reach, error, .. } if error.starts_with("[link-wrong-code]")
        ));
        assert!(guest.shows("Whatever answered at that address refused the code. That does not prove the code is wrong: check the code and the address against the other device, then try again."));
        assert!(guest.shows("Try again"));
        assert!(!guest.shows("Show a new code"));
        // The host still waits, its session open.
        assert!(matches!(host.vm.stage(), Stage::ShowingCode { .. }));
        assert_eq!(
            linking::open_session_ids(),
            vec![host.vm.session().unwrap()]
        );
        // Try again keeps what was typed.
        guest.click("Try again");
        assert!(matches!(guest.vm.stage(), Stage::Entering { code, .. } if code == wrong));
        // Stopping the code closes the session.
        host.click("Stop");
        assert_eq!(host.vm.stage(), Stage::Start);
        assert!(linking::open_session_ids().is_empty());
        until_one(&mut host, "the wait ends", |s| s.vm.running_op().is_none());
    });
}

/// The guest cancels while it waits for the host's answer: the dialog says the
/// cancel was asked for until the step's own ending, then says what it was.
#[test]
fn a_cancel_while_waiting_is_a_request_and_its_ending_is_said() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        up_to_the_question(&mut host, &mut guest);
        assert!(matches!(guest.vm.stage(), Stage::Joining { .. }));
        // Escape asks the step to stop; the dialog stays and says so.
        let vm = guest.vm.clone();
        press(&mut guest.tree, move |c| vm.escape(c));
        assert!(guest.vm.progress().get().2, "the cancel is asked");
        assert!(guest.shows("Cancelling… The exchange stops at its next step. What happened is said here when it has stopped."));
        until(&mut host, &mut guest, "the cancel", |_, g| {
            matches!(g.vm.stage(), Stage::Ended(_))
        });
        assert!(matches!(
            guest.ending(),
            Ending::Cancelled {
                step: Step::Join,
                ..
            }
        ));
        assert!(guest.shows("Cancelled. The other device did not take this computer's version, nothing it sent is kept here, and this project was not changed."));
        // The host, asked meanwhile, says yes to a device that left: it ends,
        // and its session is closed.
        exchange(&mut host, &mut guest);
        // The host learns the guest is gone either from its goodbye (the guest
        // ended the exchange) or from the connection being reset, whichever the
        // network delivers first; both say nothing was sent, each in its words.
        match host.ending() {
            Ending::Served {
                outcome: ServeLinkOutcome::PeerDeclined,
                ..
            } => assert!(host.shows(
                "Laptop ended the exchange before any copy was sent. Nothing was changed."
            )),
            Ending::Refused {
                step: Step::Serve,
                error,
                ..
            } if error == "[link-peer-gone]" => assert!(host.shows(
                "The connection to the other device ended in the middle of the exchange. Nothing it sent is kept here."
            )),
            other => panic!("{other:?}"),
        }
        assert!(linking::open_session_ids().is_empty());
    });
}

#[test]
fn the_host_refuses_and_the_guest_is_told_no() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        let guest_state = state(&guest.mine());
        up_to_the_question(&mut host, &mut guest);
        host.click("Refuse");
        assert!(matches!(host.ending(), Ending::Declined { .. }));
        assert!(host.shows("You refused Laptop. Nothing was sent, and the session is closed."));
        assert!(host.vm.session().is_none(), "the host closed its own");
        until(&mut host, &mut guest, "the no", |_, g| {
            matches!(g.vm.stage(), Stage::Ended(_))
        });
        // Both ended: before the guest has heard, it still holds its own.
        assert!(linking::open_session_ids().is_empty());
        assert!(matches!(
            guest.ending(),
            Ending::Joined {
                outcome: JoinLinkOutcome::Declined,
                ..
            }
        ));
        assert!(guest.shows("Desk said no, or closed its session, before anything was sent. This project was not changed."));
        assert!(guest.shows("Try again"));
        assert_eq!(state(&guest.mine()), guest_state);
        // The host's new code opens a new session.
        host.click("Show a new code");
        show_code(&mut host);
        assert!(matches!(host.vm.stage(), Stage::ShowingCode { .. }));
        assert_eq!(linking::open_session_ids().len(), 1);
        // Escape stops showing the code, and closes its session.
        let vm = host.vm.clone();
        press(&mut host.tree, move |c| vm.escape(c));
        assert_eq!(host.vm.stage(), Stage::Start);
        assert!(linking::open_session_ids().is_empty());
    });
}

/// The dialog presented again while its session is open (the command reached
/// with the dialog up): the session is closed first, as closing the dialog
/// would, and the new dialog starts from the choice. Nothing is left listening
/// unseen, and the next code is not refused as busy.
#[test]
fn presenting_the_dialog_again_closes_the_session_it_had() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, _guest) = two_computers();
        host.open_dialog();
        host.click("Show a code");
        show_code(&mut host);
        assert!(matches!(host.vm.stage(), Stage::ShowingCode { .. }));
        assert_eq!(linking::open_session_ids().len(), 1);

        host.open_dialog();
        assert_eq!(host.vm.stage(), Stage::Start);
        assert!(linking::open_session_ids().is_empty());
        host.click("Show a code");
        show_code(&mut host);
        assert!(matches!(host.vm.stage(), Stage::ShowingCode { .. }));
        host.click("Stop");
        assert!(linking::open_session_ids().is_empty());
    });
}

/// A scratch folder goes with its last holder. A dialog whose exchange left
/// nothing to come back to lets its folder go when the dialog opens again.
#[test]
fn a_scratch_folder_with_nothing_that_came_goes_with_the_next_dialog() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, _guest) = two_computers();
        let mut folders = Vec::new();
        for _ in 0..2 {
            host.open_dialog();
            host.click("Show a code");
            show_code(&mut host);
            folders.push(host.vm.scratch_path().expect("the host's copy was written"));
            host.click("Stop");
        }
        assert!(!folders[0].exists(), "{folders:?}");
        assert!(folders[1].is_dir(), "{folders:?}");
        host.open_dialog();
        assert!(!folders[1].exists(), "{folders:?}");
        host.click("Close");
    });
}

/// The writer chooses *Open the copy*, then cancels the dialog that asks where:
/// the copy stays, and the exchange dialog, opened again, shows the ending and
/// its copy; comparing again and keeping it this time keeps it, and lets it go.
#[test]
fn a_keep_cancelled_can_be_tried_again_from_the_dialog() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let ending = host.ending();
        let incoming = ending.incoming().unwrap().to_string();
        let came = std::fs::read(&incoming).unwrap();
        compare_what_came(&mut host, &[OPEN_COPY]);
        assert!(
            matches!(host.vm.stage(), Stage::HandedOver { .. }),
            "the comparison started"
        );
        crate::copies::KEEP_DIALOG.with(|k| k.borrow_mut().push_back(None));
        host.answer_with(OPEN_COPY);
        assert!(Path::new(&incoming).exists(), "cancelled: the copy stays");
        // The dialog opens on the ending again, with its copy.
        host.open_dialog();
        assert_eq!(host.vm.stage(), Stage::Ended(ending));
        assert!(host.shows("Compare and decide…"));
        let place = tempfile::tempdir().unwrap();
        let target = place.path().join("Novel (kept).skrib");
        compare_what_came(&mut host, &[OPEN_COPY]);
        crate::copies::KEEP_DIALOG.with(|k| {
            k.borrow_mut()
                .push_back(Some(target.to_string_lossy().into()))
        });
        host.answer_with(OPEN_COPY);
        assert_eq!(std::fs::read(&target).unwrap(), came);
        assert!(!Path::new(&incoming).exists(), "kept, then let go");
        host.open_dialog();
        assert_eq!(host.vm.stage(), Stage::Start);
    });
}

/// The writer leaves the copy that came while its comparison runs (the dialog
/// opened again, its ending left). The answer still comes, and everything it
/// offers still works on the copy: its folder lives as long as the answer and
/// what it starts can use it, and goes after.
#[test]
fn a_copy_left_while_its_comparison_runs_is_still_there_for_the_answer() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let incoming = host.ending().incoming().unwrap().to_string();
        let came = std::fs::read(&incoming).unwrap();
        host.click("Compare and decide…");
        assert!(
            matches!(host.vm.stage(), Stage::HandedOver { .. }),
            "the comparison started"
        );
        // Left before its answer is delivered.
        host.open_dialog();
        host.click("Close");
        host.click("Leave it and close");
        assert!(
            Path::new(&incoming).exists(),
            "the comparison still reads it"
        );
        until_one(&mut host, "the comparison", |s| {
            s.copies.running_ops().is_empty()
        });
        let (_, offered) = host.answer(&[OPEN_COPY]);
        assert_eq!(offered, [true]);
        assert!(Path::new(&incoming).exists(), "the answer still offers it");
        let place = tempfile::tempdir().unwrap();
        let target = place.path().join("Novel (kept).skrib");
        crate::copies::KEEP_DIALOG.with(|k| {
            k.borrow_mut()
                .push_back(Some(target.to_string_lossy().into()))
        });
        host.answer_with(OPEN_COPY);
        assert_eq!(std::fs::read(&target).unwrap(), came);
        // The box went once answered, the keep is done: nothing holds the copy.
        assert!(
            !Path::new(&incoming).exists(),
            "let go once nothing uses it"
        );
    });
}

/// The comparison has started and the dialog closed; the writer opens the dialog
/// again (its ending comes back), then uses the copy from the answer. The copy
/// counts as used wherever the ending is: the card stops offering it, Close
/// asks nothing, and its folder goes once nothing reads it.
#[test]
fn a_copy_used_after_the_dialog_opened_again_is_let_go() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let ending = host.ending();
        let incoming = ending.incoming().unwrap().to_string();
        let came = std::fs::read(&incoming).unwrap();
        host.click("Compare and decide…");
        assert!(matches!(host.vm.stage(), Stage::HandedOver { .. }));
        host.open_dialog();
        assert_eq!(host.vm.stage(), Stage::Ended(ending.clone()));
        until_one(&mut host, "the comparison", |s| {
            s.copies.running_ops().is_empty()
        });
        host.answer(&[OPEN_COPY]);
        let place = tempfile::tempdir().unwrap();
        let target = place.path().join("Novel (kept).skrib");
        crate::copies::KEEP_DIALOG.with(|k| {
            k.borrow_mut()
                .push_back(Some(target.to_string_lossy().into()))
        });
        host.answer_with(OPEN_COPY);
        assert_eq!(std::fs::read(&target).unwrap(), came);
        assert_eq!(
            host.vm.stage(),
            Stage::Ended(ending.without_incoming()),
            "the card no longer offers the copy"
        );
        assert!(!host.shows("Compare and decide…"));
        assert!(!Path::new(&incoming).exists(), "used, then let go");
        host.click("Close");
        assert_eq!(host.vm.stage(), Stage::Ended(ending.without_incoming()));
        assert!(
            !host.shows("Leave it and close"),
            "nothing is left to leave"
        );
    });
}

/// What is said under a notice when the copy it is about was left in the
/// exchange and went with it.
const LEFT_LINE: &str = "What the other device sent was left in the exchange dialog: it is no longer on this computer, so this cannot be tried again. Exchange again to receive it.";

/// The words a notice uses to send the writer back to a copy: none of them may
/// stand in the title of a notice about a copy that is gone.
const NEXT_STEPS: [&str; 9] = [
    "again",
    "Choose",
    "Close them",
    "first",
    "Try",
    "Move the copy",
    "Update Skribisto",
    "Look at",
    "Open the project",
];

/// A refusal of something chosen in the answer about a copy that came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refused {
    /// *Open the copy*, kept onto a project open in another window.
    KeepOntoOpen,
    /// *Open the copy*, kept onto a project kept as a folder.
    KeepOntoFolder,
    /// *Open the copy*, and a file appears at the place while the copy is written.
    KeepChanged,
    /// *Open the copy*, and a project is opened at the place while the copy is written.
    KeepOpenedMeanwhile,
    /// *Open the copy*, into a folder that is not there.
    KeepUnwritable,
    /// *Replace this project* with something unsaved here.
    ReplaceUnsaved,
    /// *Replace this project* while a save runs.
    ReplaceSaveRunning,
    /// *Replace this project* when the editors cannot hand over their text.
    ReplaceUnreadText,
    /// *Replace this project* from a window that is not alone on its Work.
    ReplaceOtherWindows,
    /// *Bring them together…* with something unsaved here.
    MergeUnsaved,
}

impl Refused {
    const ALL: [Refused; 10] = [
        Refused::KeepOntoOpen,
        Refused::KeepOntoFolder,
        Refused::KeepChanged,
        Refused::KeepOpenedMeanwhile,
        Refused::KeepUnwritable,
        Refused::ReplaceUnsaved,
        Refused::ReplaceSaveRunning,
        Refused::ReplaceUnreadText,
        Refused::ReplaceOtherWindows,
        Refused::MergeUnsaved,
    ];

    fn choice(self) -> &'static str {
        match self {
            Refused::KeepOntoOpen
            | Refused::KeepOntoFolder
            | Refused::KeepChanged
            | Refused::KeepOpenedMeanwhile
            | Refused::KeepUnwritable => OPEN_COPY,
            Refused::ReplaceUnsaved
            | Refused::ReplaceSaveRunning
            | Refused::ReplaceUnreadText
            | Refused::ReplaceOtherWindows => REPLACE,
            Refused::MergeUnsaved => MERGE,
        }
    }

    /// What the refusal's notice is titled, about the place `path`: with the
    /// copy still here (`gone` false), and once it has gone with the refusal.
    /// For [`Refused::KeepUnwritable`] the title goes on with the system's own
    /// error, which is not spelled here.
    fn title(self, path: &str, gone: bool) -> String {
        match (self, gone) {
            (Refused::KeepOntoOpen | Refused::KeepOpenedMeanwhile, false) => format!(
                "Nothing was written: {path} is a project open in Skribisto. Choose another name or another folder."
            ),
            (Refused::KeepOntoOpen | Refused::KeepOpenedMeanwhile, true) => {
                format!("Nothing was written: {path} is a project open in Skribisto.")
            }
            (Refused::KeepOntoFolder, false) => format!(
                "Nothing was written: {path} is a project kept as a folder. Choose another name."
            ),
            (Refused::KeepOntoFolder, true) => {
                format!("Nothing was written: {path} is a project kept as a folder.")
            }
            (Refused::KeepChanged, false) => format!(
                "Nothing was written: the file at {path} changed after you chose it. Keep the copy again."
            ),
            (Refused::KeepChanged, true) => {
                format!("Nothing was written: the file at {path} changed after you chose it.")
            }
            (Refused::KeepUnwritable, _) => format!("The copy could not be kept at {path}: "),
            (Refused::ReplaceUnsaved | Refused::MergeUnsaved, false) => {
                "Save this project first: a copy is compared with what is on disk.".to_string()
            }
            (Refused::ReplaceUnsaved | Refused::MergeUnsaved, true) => {
                "Nothing was done: this project holds changes that are not saved.".to_string()
            }
            (Refused::ReplaceSaveRunning, false) => {
                "A save of this work is still running. Choose again when it has finished."
                    .to_string()
            }
            (Refused::ReplaceSaveRunning, true) => {
                "Nothing was done: a save of this work was still running.".to_string()
            }
            (Refused::ReplaceUnreadText, _) => {
                "The text being edited could not be read. Nothing was done.".to_string()
            }
            (Refused::ReplaceOtherWindows, false) => {
                "This work is open in other windows. Close them, then choose again.".to_string()
            }
            (Refused::ReplaceOtherWindows, true) => {
                "Nothing was done: this work is open in other windows.".to_string()
            }
        }
    }
}

/// Bring `host` to the answer about the copy `guest` sent that offers
/// `refused`'s choice, then have that choice refused, the copy having been left
/// in the exchange first when `leave`. Returns where the copy was, and the
/// place the refusal names (empty when it names none).
fn refuse_the_choice(
    host: &mut Side,
    guest: &mut Side,
    refused: Refused,
    leave: bool,
    place: &Path,
) -> (String, String) {
    let choice = refused.choice();
    guest.add_scene("Written on the laptop");
    if refused == Refused::MergeUnsaved {
        // Both changed: the copy is compared from the decision.
        host.add_scene("Written on the desk");
    }
    up_to_the_question(host, guest);
    exchange(host, guest);
    let incoming = match host.vm.stage() {
        Stage::Ended(ending) => ending.incoming().unwrap().to_string(),
        Stage::Deciding { incoming, .. } => incoming,
        other => panic!("{refused:?}: {other:?}"),
    };
    host.click("Compare and decide…");
    if leave {
        // The dialog again while the comparison runs, and what came is left: by
        // its own button from the ending; from the decision, the dialog opened
        // again lets it go.
        host.open_dialog();
        if refused != Refused::MergeUnsaved {
            host.click("Close");
            host.click("Leave it and close");
        }
        assert!(!host.copies.has_received(&incoming), "{refused:?}: left");
    }
    until_one(host, "the comparison", |s| {
        !s.copies.waits_for_a_save() && s.copies.running_ops().is_empty()
    });
    let (_, offered) = host.answer(&[choice]);
    assert_eq!(offered, [true], "{refused:?}");
    assert!(Path::new(&incoming).exists(), "the answer still holds it");
    let target = match refused {
        Refused::KeepOntoOpen => {
            let open_there = place.join("Open elsewhere.skrib");
            std::fs::write(&open_there, b"another project").unwrap();
            crate::shell::open_registry::claim(&open_there.to_string_lossy(), "Open");
            open_there
        }
        Refused::KeepOntoFolder => {
            let folder = place.join("Kept as a folder");
            std::fs::create_dir(&folder).unwrap();
            folder
        }
        Refused::KeepChanged => {
            crate::copies::WHILE_KEEPING.with(|w| {
                *w.borrow_mut() = Some(Box::new(|to: &Path| {
                    std::fs::write(to, b"written meanwhile").unwrap();
                }));
            });
            place.join("Novel (kept).skrib")
        }
        Refused::KeepOpenedMeanwhile => {
            crate::copies::WHILE_KEEPING.with(|w| {
                *w.borrow_mut() = Some(Box::new(|to: &Path| {
                    crate::shell::open_registry::claim(&to.to_string_lossy(), "Open");
                }));
            });
            place.join("Novel (kept).skrib")
        }
        Refused::KeepUnwritable => place.join("no such folder").join("Novel (kept).skrib"),
        Refused::ReplaceUnsaved | Refused::MergeUnsaved => {
            host.add_scene_unsaved("Typed here");
            std::path::PathBuf::new()
        }
        Refused::ReplaceSaveRunning => {
            host.save_state.saving().set(true);
            std::path::PathBuf::new()
        }
        Refused::ReplaceUnreadText => {
            host.flush_ok.set(false);
            std::path::PathBuf::new()
        }
        Refused::ReplaceOtherWindows => std::path::PathBuf::new(),
    };
    let target = target.to_string_lossy().into_owned();
    if choice == OPEN_COPY {
        crate::copies::KEEP_DIALOG.with(|k| k.borrow_mut().push_back(Some(target.clone())));
    }
    crate::copies::REFUSALS.with(|r| r.borrow_mut().clear());
    host.answer_with(choice);
    crate::copies::WHILE_KEEPING.with(|w| w.borrow_mut().take());
    crate::shell::open_registry::release(&target);
    host.save_state.saving().set(false);
    (incoming, target)
}

/// The writer left the copy while its answer was on screen, then chose
/// something in the answer that is refused. Whatever the refusal, its notice
/// says only why nothing was written, and under it that the copy is no longer
/// on this computer and that exchanging again brings it: no title sends the
/// writer back to a copy that went with the answer. With the copy not left,
/// the same refusal says what to do before trying again, and the copy is there
/// to try with.
#[test]
fn a_refusal_after_the_copy_was_left_says_it_is_gone() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        for refused in Refused::ALL {
            for leave in [true, false] {
                let (mut host, mut guest) =
                    two_computers_with(if refused == Refused::ReplaceOtherWindows {
                        WindowRole::Attached
                    } else {
                        WindowRole::Owner
                    });
                let place = tempfile::tempdir().unwrap();
                let (incoming, target) =
                    refuse_the_choice(&mut host, &mut guest, refused, leave, place.path());
                let case = format!("{refused:?}, left: {leave}");
                let shown = host.notices();
                // One notice, and it is the refusal recorded.
                assert_eq!(shown.len(), 1, "{case}: {shown:?}");
                let (title, under) = &shown[0];
                let recorded = crate::copies::REFUSALS.with(|r| r.borrow().clone());
                assert_eq!(recorded.len(), 1, "{case}: {recorded:?}");
                assert!(
                    recorded[0]
                        .contains(&format!("title: LocalizedString {{ resolved: {title:?} }}")),
                    "{case}: {recorded:?}"
                );
                let expected = refused.title(&target, leave);
                if refused == Refused::KeepUnwritable {
                    assert!(title.starts_with(&expected), "{case}: {title}");
                } else {
                    assert_eq!(title, &expected, "{case}");
                }
                if leave {
                    // Why nothing was written, and no way back to the copy: the
                    // program's own words, the place named apart.
                    let own_words = expected.replace(&target, "");
                    for step in NEXT_STEPS {
                        assert!(!own_words.contains(step), "{case}: {title:?} says {step:?}");
                    }
                    assert_eq!(under.first().map(String::as_str), Some(LEFT_LINE), "{case}");
                    assert!(recorded[0].contains(LEFT_LINE), "{case}: {recorded:?}");
                    assert!(!Path::new(&incoming).exists(), "{case}: gone, as said");
                } else {
                    assert!(
                        !under.iter().any(|line| line == LEFT_LINE),
                        "{case}: {under:?}"
                    );
                    assert!(!recorded[0].contains(LEFT_LINE), "{case}: {recorded:?}");
                    assert!(host.copies.has_received(&incoming), "{case}");
                    assert!(Path::new(&incoming).exists(), "{case}: still there");
                }
                host.dialog_taken_down();
            }
        }
    });
}

/// What came was written by a newer version of the program: its answer offers
/// nothing but Close. With the copy left in the exchange, the answer holds the
/// last of it, and says only that a newer version wrote it: never to update and
/// bring the copy in again, which went with the answer. With the copy not
/// left, it says so, and the copy is there.
#[test]
fn the_answer_about_a_copy_from_a_newer_version_that_was_left_does_not_say_to_bring_it_again() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let here = "Novel (Laptop).skrib was written by a newer version of Skribisto. Update Skribisto on this computer, then bring the copy in again.";
        let gone = "Novel (Laptop).skrib was written by a newer version of Skribisto than the one on this computer.";
        for leave in [true, false] {
            let (mut host, mut guest) = two_computers();
            guest.add_scene("Written on the laptop");
            up_to_the_question(&mut host, &mut guest);
            exchange(&mut host, &mut guest);
            let incoming = host.ending().incoming().unwrap().to_string();
            // What came, as a build of a later version would have written it,
            // where the exchange put it.
            let as_it_came = tempfile::tempdir().unwrap();
            let came = as_it_came.path().join("came.skrib");
            std::fs::copy(&incoming, &came).unwrap();
            crate::test_support::later_version_at(&came, Path::new(&incoming));
            host.click("Compare and decide…");
            if leave {
                host.open_dialog();
                host.click("Close");
                host.click("Leave it and close");
                assert!(!host.copies.has_received(&incoming));
            }
            until_one(&mut host, "the comparison", |s| {
                !s.copies.waits_for_a_save() && s.copies.running_ops().is_empty()
            });
            let (title, offered) = host.answer(&[REPLACE, MERGE, OPEN_COPY]);
            assert_eq!(title, "A newer Skribisto is needed", "left: {leave}");
            assert_eq!(offered, [false, false, false], "left: {leave}");
            assert!(Path::new(&incoming).exists(), "the answer holds it");
            if leave {
                assert!(host.shows(gone), "left: the answer says why, and no more");
                assert!(!host.shows(here), "left: nothing to bring in again");
                host.answer_taken_down();
                assert!(!Path::new(&incoming).exists(), "it went with the answer");
            } else {
                assert!(host.shows(here));
                assert!(!host.shows(gone));
                host.answer_taken_down();
                assert!(Path::new(&incoming).exists(), "there to bring in again");
            }
            host.dialog_taken_down();
        }
    });
}

/// The writer chose *Replace this project*, and left the copy in the exchange
/// while the replacement ran; the replacement then ends with nothing replaced.
/// The operation held the last of the copy: its notice says why nothing was
/// replaced and that the copy is gone, never to bring it in again. With the
/// copy not left, the same ending says to bring it in again, and it is there.
#[test]
fn a_replacement_that_ends_after_the_copy_was_left_says_it_is_gone() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let here = "Nothing was replaced: one of the two files changed after they were compared. Bring the copy in again.";
        let gone = "Nothing was replaced: one of the two files changed after they were compared.";
        for leave in [true, false] {
            let (mut host, mut guest) = two_computers();
            guest.add_scene("Written on the laptop");
            up_to_the_question(&mut host, &mut guest);
            exchange(&mut host, &mut guest);
            let incoming = host.ending().incoming().unwrap().to_string();
            compare_what_came(&mut host, &[REPLACE]);
            // While the answer is on screen, the project's file changes: another
            // session saves it. The replacement will find it is not what was
            // compared.
            host.add_scene("Written meanwhile");
            let mine = std::fs::read(host.mine()).unwrap();
            crate::copies::REFUSALS.with(|r| r.borrow_mut().clear());
            host.answer_with(REPLACE);
            assert_eq!(host.copies.running_ops().len(), 1, "the replacement runs");
            if leave {
                host.open_dialog();
                host.click("Close");
                host.click("Leave it and close");
                assert!(!host.copies.has_received(&incoming));
            }
            assert!(
                Path::new(&incoming).exists(),
                "the replacement still reads it"
            );
            until_one(&mut host, "the replacement", |s| {
                s.copies.running_ops().is_empty()
            });
            assert_eq!(
                std::fs::read(host.mine()).unwrap(),
                mine,
                "nothing replaced"
            );
            let recorded = crate::copies::REFUSALS.with(|r| r.borrow().join("\n"));
            if leave {
                let under = host
                    .notice(gone)
                    .unwrap_or_else(|| panic!("left: the notice shown is {:?}", host.notices()));
                assert_eq!(under.first().map(String::as_str), Some(LEFT_LINE));
                assert!(host.notice(here).is_none(), "nothing to bring in again");
                assert!(!recorded.contains("Bring the copy in again"), "{recorded}");
                assert!(recorded.contains(LEFT_LINE), "{recorded}");
                assert!(!Path::new(&incoming).exists(), "gone, as said");
            } else {
                let under = host.notice(here).unwrap_or_else(|| {
                    panic!("not left: the notice shown is {:?}", host.notices())
                });
                assert!(!under.iter().any(|line| line == LEFT_LINE), "{under:?}");
                assert!(!recorded.contains(LEFT_LINE), "{recorded}");
                assert!(Path::new(&incoming).exists(), "there to bring in again");
            }
            host.dialog_taken_down();
        }
    });
}

/// Once the comparison of the copy has started, or the copy was left, the
/// dialog is on its way out and takes nothing more: for as long as its card is
/// still drawn, it offers nothing to choose.
#[test]
fn a_dialog_on_its_way_out_offers_nothing() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        for handed_over in [true, false] {
            let (mut host, mut guest) = two_computers();
            guest.add_scene("Written on the laptop");
            up_to_the_question(&mut host, &mut guest);
            exchange(&mut host, &mut guest);
            if handed_over {
                host.click("Compare and decide…");
                assert!(matches!(host.vm.stage(), Stage::HandedOver { .. }));
                assert!(host.shows("Comparing what Laptop sent"));
            } else {
                host.click("Close");
                host.click("Leave it and close");
                assert_eq!(host.vm.stage(), Stage::Closed);
            }
            // The card is still built: nothing removed it in this turn.
            let dialog = host.dialog.unwrap();
            for label in [
                "Show a code",
                "Enter a code",
                "Close",
                "Devices exchanged with…",
            ] {
                assert!(!host.shows(label), "{:?} offers {label:?}", host.vm.stage());
            }
            host.layout();
            assert_eq!(
                host.tree.focusables_in_tab_order(dialog),
                Vec::<WidgetId>::new(),
                "{:?}",
                host.vm.stage()
            );
            host.dialog_taken_down();
        }
    });
}

/// The dialog is presented again while it is on the comparison's save (the
/// command reached with the dialog up): it stays on that card and hears how the
/// save ends, as before.
#[test]
fn presenting_the_dialog_again_while_comparing_keeps_the_card() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let ending = host.ending();
        host.add_scene_unsaved("Typed here");
        host.project.make_unwritable();
        host.click("Compare and decide…");
        assert!(matches!(host.vm.stage(), Stage::Comparing { .. }));
        host.open_dialog();
        assert!(matches!(host.vm.stage(), Stage::Comparing { .. }));
        until_one(&mut host, "the save's failure", |s| {
            !matches!(s.vm.stage(), Stage::Comparing { .. })
        });
        assert_eq!(host.vm.stage(), Stage::Ended(ending));
        assert!(host.shows(
            "Nothing was compared: this project could not be saved first. What stopped the save says why."
        ));
    });
}

/// A copy being kept is not deleted under the keep: the dialog opened again,
/// its ending left, and a new code shown meanwhile. The keep then ends whole,
/// and the folder goes with it.
#[test]
fn a_keep_in_progress_outlives_a_new_dialog_and_a_new_code() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let incoming = host.ending().incoming().unwrap().to_string();
        let came = std::fs::read(&incoming).unwrap();
        compare_what_came(&mut host, &[OPEN_COPY]);
        let place = tempfile::tempdir().unwrap();
        let target = place.path().join("Novel (kept).skrib");
        crate::copies::KEEPS_HELD.with(|k| *k.borrow_mut() = Some(Vec::new()));
        crate::copies::KEEP_DIALOG.with(|k| {
            k.borrow_mut()
                .push_back(Some(target.to_string_lossy().into()))
        });
        host.answer_with(OPEN_COPY);
        // The dialog again: its ending, left; then a new code.
        host.open_dialog();
        host.click("Close");
        host.click("Leave it and close");
        host.open_dialog();
        host.click("Show a code");
        show_code(&mut host);
        assert!(matches!(host.vm.stage(), Stage::ShowingCode { .. }));
        assert!(Path::new(&incoming).exists(), "the keep still holds it");
        assert!(!target.exists());
        // The keep ends.
        let held = crate::copies::KEEPS_HELD
            .with(|k| k.borrow_mut().take())
            .unwrap();
        assert_eq!(held.len(), 1);
        for job in held {
            let job = std::cell::Cell::new(Some(job));
            press(&mut host.tree, move |c| {
                if let Some(job) = job.take() {
                    job(c)
                }
            });
        }
        assert_eq!(std::fs::read(&target).unwrap(), came);
        assert!(
            !Path::new(&incoming).exists(),
            "the folder went with the keep"
        );
        host.click("Stop");
    });
}

/// Two copies in a row: the first is being kept while a second exchange brings
/// another. Each lives as long as what holds it, and each is kept whole.
#[test]
fn two_copies_that_came_in_a_row_are_each_kept_whole() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let first = host.ending().incoming().unwrap().to_string();
        let first_came = std::fs::read(&first).unwrap();
        compare_what_came(&mut host, &[OPEN_COPY]);
        let place = tempfile::tempdir().unwrap();
        let first_target = place.path().join("First.skrib");
        crate::copies::KEEPS_HELD.with(|k| *k.borrow_mut() = Some(Vec::new()));
        crate::copies::KEEP_DIALOG.with(|k| {
            k.borrow_mut()
                .push_back(Some(first_target.to_string_lossy().into()))
        });
        host.answer_with(OPEN_COPY);
        let held = crate::copies::KEEPS_HELD
            .with(|k| k.borrow_mut().take())
            .unwrap();
        // Left, and a second exchange brings another copy.
        host.open_dialog();
        host.click("Close");
        host.click("Leave it and close");
        guest.add_scene("Written on the laptop again");
        up_to_the_question_known(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let second = host.ending().incoming().unwrap().to_string();
        assert_ne!(first, second);
        let second_came = std::fs::read(&second).unwrap();
        assert!(Path::new(&first).exists(), "the first keep still holds it");
        // The first keep ends; the second copy is untouched by it.
        for job in held {
            let job = std::cell::Cell::new(Some(job));
            press(&mut host.tree, move |c| {
                if let Some(job) = job.take() {
                    job(c)
                }
            });
        }
        assert_eq!(std::fs::read(&first_target).unwrap(), first_came);
        assert!(!Path::new(&first).exists());
        assert_eq!(std::fs::read(&second).unwrap(), second_came);
        // The second is kept as well.
        let second_target = place.path().join("Second.skrib");
        compare_what_came(&mut host, &[OPEN_COPY]);
        crate::copies::KEEP_DIALOG.with(|k| {
            k.borrow_mut()
                .push_back(Some(second_target.to_string_lossy().into()))
        });
        host.answer_with(OPEN_COPY);
        assert_eq!(std::fs::read(&second_target).unwrap(), second_came);
    });
}

/// Closing the dialog while the other device waits for the answer ends the
/// session: nothing listens with nothing on screen, and the device is told no.
#[test]
fn closing_the_dialog_ends_the_session_and_the_device_is_told_no() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        up_to_the_question(&mut host, &mut guest);
        // Escape while asked does nothing: the answer is a button.
        let vm = host.vm.clone();
        press(&mut host.tree, move |c| vm.escape(c));
        assert!(matches!(host.vm.stage(), Stage::Asking { .. }));
        // The host's session, and the guest's, whose join waits for the answer.
        assert_eq!(linking::open_session_ids().len(), 2);
        let host_session = host.vm.session().unwrap();
        // The window closing takes the dialog down through its own `on_dismiss`.
        host.dialog_taken_down();
        assert_eq!(host.vm.stage(), Stage::Closed);
        assert!(!linking::open_session_ids().contains(&host_session));
        until(&mut host, &mut guest, "the no", |_, g| {
            matches!(g.vm.stage(), Stage::Ended(_))
        });
        assert!(linking::open_session_ids().is_empty());
        assert!(matches!(
            guest.ending(),
            Ending::Joined {
                outcome: JoinLinkOutcome::Declined,
                ..
            }
        ));
    });
}

/// The devices exchanged with are listed once an exchange was agreed, known at
/// the next one, and forgotten on request.
#[test]
fn a_device_exchanged_with_is_known_then_forgotten() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let super::devices::Listing::Devices(listed) = super::devices::read(&host.vm) else {
            panic!("the list reads");
        };
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].label, "Laptop");
        // At the next exchange it is known.
        host.dialog_taken_down();
        guest.dialog_taken_down();
        up_to_the_question_known(&mut host, &mut guest);
        assert!(host.shows("You have exchanged with Laptop before."));
        host.click("Refuse");
        until(&mut host, &mut guest, "the no", |_, g| {
            matches!(g.vm.stage(), Stage::Ended(_))
        });
        // The devices dialog lists it, and forgets it.
        let vm = host.vm.clone();
        press(&mut host.tree, move |c| {
            super::devices::present(c, vm.clone())
        });
        let request = host
            .tree
            .drain_pending_modal_requests()
            .pop()
            .unwrap()
            .request;
        assert_eq!(request.title.as_deref(), Some("Devices exchanged with"));
        let ModalContent::Deferred(builder) = request.content else {
            panic!();
        };
        builder(&mut host.tree);
        assert!(host.shows("Laptop"));
        host.click("Forget Laptop");
        assert!(host.shows("Laptop is forgotten."));
        assert!(host.shows("No device yet."));
        assert!(matches!(
            super::devices::read(&host.vm),
            super::devices::Listing::Devices(d) if d.is_empty()
        ));
        drop(guest.state);
    });
}

/// [`up_to_the_question`] for a device met before.
fn up_to_the_question_known(host: &mut Side, guest: &mut Side) {
    host.open_dialog();
    host.click("Show a code");
    show_code(host);
    let Stage::ShowingCode { shown, .. } = host.vm.stage() else {
        panic!("{:?}", host.vm.stage());
    };
    guest.open_dialog();
    guest.click("Enter a code");
    guest.type_into(0, &shown.addresses[0]);
    guest.type_into(1, &shown.typed_code);
    guest.click("Connect");
    until(host, guest, "the guest reaches the host", |_, g| {
        matches!(g.vm.stage(), Stage::Confirming { .. })
    });
    // Known: the guest is told so.
    assert!(guest.shows("This computer has exchanged with Desk before."));
    guest.click("Send");
    until(host, guest, "the device comes", |h, _| {
        matches!(h.vm.stage(), Stage::Asking { .. })
    });
}

/// *Open the copy* on a copy another device sent does not open it where it came,
/// in the scratch folder: it is kept first where the writer chooses, never over
/// this project, never over a folder.
#[test]
fn a_copy_that_came_is_kept_where_the_writer_chooses_before_it_opens() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let incoming = host.ending().incoming().unwrap().to_string();
        assert!(incoming.ends_with("Novel (Laptop).skrib"), "{incoming}");
        let came = std::fs::read(&incoming).unwrap();
        let (_, offered) = compare_what_came(&mut host, &[OPEN_COPY]);
        assert_eq!(offered, [true]);
        let mine = host.mine();
        let before = std::fs::read(&mine).unwrap();
        let keep = |side: &mut Side, at: &str, agreed: &str| {
            let (copies, other, at, agreed) = (
                side.copies.clone(),
                incoming.clone(),
                at.to_string(),
                agreed.to_string(),
            );
            press(&mut side.tree, move |c| {
                copies.keep_received_at(c, &other, &at, &agreed)
            });
        };
        // Over this project: refused, nothing written.
        keep(
            &mut host,
            &mine,
            &crate::copies::agreed_to_replace(Path::new(&mine)),
        );
        assert_eq!(std::fs::read(&mine).unwrap(), before);
        // Over the manifest of a project kept as a folder: refused, whatever the
        // dialog agreed to replace, or that project would be lost.
        let folder_project = tempfile::tempdir().unwrap();
        let manifest = folder_project.path().join("project.skrib");
        std::fs::write(&manifest, b"(manifest)").unwrap();
        keep(
            &mut host,
            &manifest.to_string_lossy(),
            &crate::copies::agreed_to_replace(&manifest),
        );
        assert_eq!(std::fs::read(&manifest).unwrap(), b"(manifest)");
        // Over a project open in another window or instance: refused.
        let elsewhere = tempfile::tempdir().unwrap();
        let open_there = elsewhere.path().join("Open elsewhere.skrib");
        std::fs::write(&open_there, b"another project").unwrap();
        crate::shell::open_registry::claim(&open_there.to_string_lossy(), "Open elsewhere");
        keep(
            &mut host,
            &open_there.to_string_lossy(),
            &crate::copies::agreed_to_replace(&open_there),
        );
        assert_eq!(std::fs::read(&open_there).unwrap(), b"another project");
        crate::shell::open_registry::release(&open_there.to_string_lossy());
        // Over a folder: refused.
        let folder = elsewhere.path().join("A folder");
        std::fs::create_dir(&folder).unwrap();
        keep(&mut host, &folder.to_string_lossy(), "");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        // Over a file that changed after the dialog agreed to replace it: refused.
        let there = elsewhere.path().join("There.skrib");
        std::fs::write(&there, b"agreed").unwrap();
        let agreed = crate::copies::agreed_to_replace(&there);
        std::fs::write(&there, b"changed since").unwrap();
        keep(&mut host, &there.to_string_lossy(), &agreed);
        assert_eq!(std::fs::read(&there).unwrap(), b"changed since");
        // Over a file nobody agreed to replace: refused.
        keep(&mut host, &there.to_string_lossy(), "");
        assert_eq!(std::fs::read(&there).unwrap(), b"changed since");
        // The place changes while the copy is written beside it (after every check
        // made before the copy): the copy is not put there, and the place is left
        // as it is, with nothing beside it.
        let while_keeping = |change: Box<dyn Fn(&Path)>| {
            crate::copies::WHILE_KEEPING.with(|w| *w.borrow_mut() = Some(change));
        };
        let agreed = crate::copies::agreed_to_replace(&there);
        while_keeping(Box::new(|to| {
            std::fs::write(to, b"rewritten meanwhile").unwrap()
        }));
        keep(&mut host, &there.to_string_lossy(), &agreed);
        assert_eq!(std::fs::read(&there).unwrap(), b"rewritten meanwhile");
        // Agreed as an empty place, and a file appears there meanwhile: never
        // replaced (the rename refuses an existing name).
        let appears = elsewhere.path().join("Appears.skrib");
        while_keeping(Box::new(|to| std::fs::write(to, b"appeared").unwrap()));
        keep(&mut host, &appears.to_string_lossy(), "");
        assert_eq!(std::fs::read(&appears).unwrap(), b"appeared");
        // A project is opened there meanwhile, in another window.
        let opened = elsewhere.path().join("Opened.skrib");
        std::fs::write(&opened, b"opened meanwhile").unwrap();
        let opened_agreed = crate::copies::agreed_to_replace(&opened);
        while_keeping(Box::new(|to| {
            crate::shell::open_registry::claim(&to.to_string_lossy(), "Opened")
        }));
        keep(&mut host, &opened.to_string_lossy(), &opened_agreed);
        assert_eq!(std::fs::read(&opened).unwrap(), b"opened meanwhile");
        crate::shell::open_registry::release(&opened.to_string_lossy());
        crate::copies::WHILE_KEEPING.with(|w| w.borrow_mut().take());
        // Every refusal left the copy that came where it was.
        assert_eq!(std::fs::read(&incoming).unwrap(), came);
        // The file agreed to: replaced whole, nothing left beside it. The copy
        // that came is used: the exchange lets it go, and its folder goes.
        let agreed = crate::copies::agreed_to_replace(&there);
        keep(&mut host, &there.to_string_lossy(), &agreed);
        assert_eq!(std::fs::read(&there).unwrap(), came);
        host.answer_taken_down();
        assert!(!Path::new(&incoming).exists(), "used, then let go");
        host.open_dialog();
        assert_eq!(
            host.vm.stage(),
            Stage::Start,
            "nothing left to come back to"
        );
        let strays: Vec<_> = std::fs::read_dir(elsewhere.path())
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with(".skribisto-keep-")
            })
            .collect();
        assert!(strays.is_empty(), "{strays:?}");
    });
}

/// A copy that came, kept under the name of a folder project's list where nothing is,
/// goes beside it, where it opens.
#[test]
fn a_copy_kept_as_project_goes_beside_that_name() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        let incoming = host.ending().incoming().unwrap().to_string();
        let came = std::fs::read(&incoming).unwrap();
        compare_what_came(&mut host, &[OPEN_COPY]);
        let place = tempfile::tempdir().unwrap();
        let named = place.path().join("project.skrib");
        let (copies, picked) = (host.copies.clone(), named.to_string_lossy().into_owned());
        press(&mut host.tree, move |c| {
            copies.keep_received_at(c, &incoming, &picked, "")
        });
        assert!(!named.exists());
        assert_eq!(
            std::fs::read(place.path().join("project-1.skrib")).unwrap(),
            came
        );
    });
}

/// The guest's ending holds what came: acting on it comes first and takes the
/// focus; closing asks before what came is left, and the question can go back.
#[test]
fn what_came_is_not_left_by_a_reflex() {
    let _one = one_at_a_time();
    let _registry = IsolatedOpenRegistry::new();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        host.add_scene("Written on the desk");
        up_to_the_question(&mut host, &mut guest);
        exchange(&mut host, &mut guest);
        assert!(guest.vm.stage() != Stage::Closed);
        let first = guest.first_control();
        assert_eq!(Some(first), guest.tree.find_by_label("Compare and decide…"));
        guest.click("Close");
        assert!(matches!(guest.vm.stage(), Stage::ConfirmLeave { .. }));
        assert!(guest.shows("Leave what Desk sent?"));
        assert!(guest.shows("What Desk sent is on this computer only until you leave it. Desk still has its own version; this computer keeps nothing of what it sent."));
        let first = guest.first_control();
        assert_eq!(Some(first), guest.tree.find_by_label("Compare and decide…"));
        // Escape goes back to the ending, the copy still there.
        let vm = guest.vm.clone();
        press(&mut guest.tree, move |c| vm.escape(c));
        assert!(matches!(guest.vm.stage(), Stage::Ended(e) if e.incoming().is_some()));
        // Leaving it is a choice of its own.
        guest.click("Close");
        guest.click("Leave it and close");
        assert_eq!(guest.vm.stage(), Stage::Closed);
    });
}

/// Enter in the code field connects, as the button does; a typo is refused before
/// any copy of the project is written.
#[test]
fn enter_connects_and_a_typo_is_refused_before_anything_is_written() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (_host, mut guest) = two_computers();
        let record_before = skrib_format::lineage::load_record(&guest.mine())
            .map(|r| r.shared.len())
            .unwrap_or(0);
        guest.open_dialog();
        guest.click("Enter a code");
        guest.type_into(0, "192.168.1.20:41234 is not an address");
        guest.type_into(1, "ABCD");
        let field = guest.fields()[1];
        guest.tree.focus(field);
        guest.tree.press_key(Key::Enter, Modifiers::NONE);
        guest.layout();
        assert!(
            matches!(
                guest.vm.stage(),
                Stage::Ended(Ending::Refused { step: Step::Join, ref error, .. }) if error == "[link-not-a-code]"
            ),
            "{:?}",
            guest.vm.stage()
        );
        assert!(guest.shows("What was entered does not read as an address and a code. Check them against the other device."));
        let record_after = skrib_format::lineage::load_record(&guest.mine())
            .map(|r| r.shared.len())
            .unwrap_or(0);
        assert_eq!(record_after, record_before, "no copy was written");
        assert!(guest.copies.running_ops().is_empty() && guest.vm.running_op().is_none());
    });
}

// ── version 2: the guest's yes, sizes, versions, addresses ───────────────────

/// The host shows a code, and the guest enters it and reaches the host: the
/// guest's writer is asked, the host says the guest decides.
fn up_to_the_guests_question(host: &mut Side, guest: &mut Side) {
    host.open_dialog();
    host.click("Show a code");
    show_code(host);
    let Stage::ShowingCode { shown, .. } = host.vm.stage() else {
        panic!("{:?}", host.vm.stage());
    };
    guest.open_dialog();
    guest.click("Enter a code");
    guest.type_into(0, &shown.addresses[0]);
    guest.type_into(1, &shown.typed_code);
    guest.click("Connect");
    until(host, guest, "the guest reaches the host", |h, g| {
        matches!(g.vm.stage(), Stage::Confirming { .. })
            && h.vm.progress().get().0 == super::state::Phase::PeerDeciding
    });
}

/// The guest's no: nothing is sent, and both sides are told, the host that the
/// other device declined; neither side records the other; Escape on the question
/// answers nothing.
#[test]
fn the_guest_says_no_and_both_sides_are_told() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        let (host_state, guest_state) = (state(&host.mine()), state(&guest.mine()));
        up_to_the_guests_question(&mut host, &mut guest);
        // The answer is a button: Escape does nothing here.
        let vm = guest.vm.clone();
        press(&mut guest.tree, move |c| vm.escape(c));
        assert!(matches!(guest.vm.stage(), Stage::Confirming { .. }));
        // Don't send comes first: an Enter pressed too early sends nothing.
        assert_eq!(
            Some(guest.first_control()),
            guest.tree.find_by_label("Don't send")
        );
        guest.click("Don't send");
        assert!(matches!(guest.ending(), Ending::Withheld { .. }));
        assert!(guest.shows(
            "You did not send this project to Desk. Desk was told, nothing was sent, and the session is closed."
        ));
        assert!(guest.shows("Try again"));
        until(&mut host, &mut guest, "the host is told", |h, _| {
            matches!(h.vm.stage(), Stage::Ended(_))
        });
        assert!(matches!(
            host.ending(),
            Ending::Refused { step: Step::Await, ref error, .. }
                if error.starts_with(frontend::link_management::PEER_DECLINED_TAG)
        ));
        assert!(host.shows(
            "The other device declined: its writer chose not to send its copy. Nothing was sent either way, and the session is closed."
        ));
        assert!(host.shows("Show a new code"));
        assert!(linking::open_session_ids().is_empty());
        assert_eq!(state(&host.mine()), host_state);
        assert_eq!(state(&guest.mine()), guest_state);
        for side in [&host, &guest] {
            assert!(matches!(
                super::devices::read(&side.vm),
                super::devices::Listing::Devices(d) if d.is_empty()
            ));
        }
    });
}

/// A copy over what the receiver takes is refused before any of it moves: the
/// guest's newer copy, refused by the host; both sides say so, nothing is kept,
/// and the guest's version is not said to be taken.
#[test]
fn a_copy_over_the_limit_is_refused_before_it_moves() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        guest.add_scene("Written on the laptop");
        let host_state = state(&host.mine());
        up_to_the_question(&mut host, &mut guest);
        linking::set_copy_limit(Some(1024));
        exchange(&mut host, &mut guest);
        linking::set_copy_limit(None);
        let said = "A copy in this exchange is larger than a project may be, so the exchange stopped. Nothing of it was kept.";
        for side in [&mut host, &mut guest] {
            assert!(
                matches!(
                    side.ending(),
                    Ending::Refused { ref error, taken: false, ref incoming, .. }
                        if error.starts_with(frontend::link_management::COPY_TOO_LARGE_TAG)
                            && incoming.is_empty()
                ),
                "{:?}",
                side.ending()
            );
            assert!(side.shows(said));
        }
        assert!(!guest.shows(
            "The other device had received this computer's version whole and said it takes it; no answer came back."
        ));
        assert_eq!(state(&host.mine()), host_state);
        assert!(linking::open_session_ids().is_empty());
    });
}

/// A hello of another version is unauthenticated and says nothing about the
/// session: the host's dialog says a device of another version tried, keeps its
/// code up and its session open, and a guest of this version then exchanges with
/// that same code. A host of another version (1, never released; 3, a later one)
/// refuses this guest's hello, and the guest is told so.
#[test]
fn another_version_is_said_and_the_code_stays() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        // A device of version 1 sends its hello to this host, and nothing else.
        let (mut host, mut guest) = two_computers();
        host.open_dialog();
        host.click("Show a code");
        show_code(&mut host);
        let Stage::ShowingCode { shown, .. } = host.vm.stage() else {
            panic!("{:?}", host.vm.stage());
        };
        let session = host.vm.session().unwrap();
        {
            use std::io::{Read, Write};
            let mut stranger = std::net::TcpStream::connect(&shown.addresses[0]).unwrap();
            stranger
                .write_all(&[0, 0, 0, 7, 0x10, b'S', b'K', b'L', b'K', 1, 1])
                .unwrap();
            let mut refused = [0u8; 6];
            stranger.read_exact(&mut refused).unwrap();
            assert_eq!(refused, [0, 0, 0, 2, 0x12, 3]);
        }
        until_one(&mut host, "the note", |h| {
            matches!(h.vm.stage(), Stage::ShowingCode { tried: true, .. })
                && h.vm.running_op().is_some()
        });
        assert!(host.shows(
            "A device running another version of the exchange tried to connect, and was refused. The code still works for a device running this version."
        ));
        assert_eq!(host.vm.session().as_deref(), Some(session.as_str()));
        guest.open_dialog();
        guest.click("Enter a code");
        guest.type_into(0, &shown.addresses[0]);
        guest.type_into(1, &shown.typed_code);
        guest.click("Connect");
        until(
            &mut host,
            &mut guest,
            "the guest reaches the host",
            |_, g| matches!(g.vm.stage(), Stage::Confirming { .. }),
        );
        guest.click("Send");
        until(&mut host, &mut guest, "the device comes", |h, _| {
            matches!(h.vm.stage(), Stage::Asking { .. })
        });
        exchange(&mut host, &mut guest);
        assert!(matches!(
            host.ending(),
            Ending::Served {
                outcome: ServeLinkOutcome::Identical,
                ..
            }
        ));

        // A host of another version refuses this guest.
        for version in [1u8, 3] {
            let (mut host, mut guest) = two_computers();
            linking::set_host_version(Some(version));
            host.open_dialog();
            host.click("Show a code");
            show_code(&mut host);
            linking::set_host_version(None);
            let Stage::ShowingCode { shown, .. } = host.vm.stage() else {
                panic!("{:?}", host.vm.stage());
            };
            guest.open_dialog();
            guest.click("Enter a code");
            guest.type_into(0, &shown.addresses[0]);
            guest.type_into(1, &shown.typed_code);
            guest.click("Connect");
            until(&mut host, &mut guest, "both are told", |h, g| {
                matches!(g.vm.stage(), Stage::Ended(_))
                    && matches!(h.vm.stage(), Stage::ShowingCode { tried: true, .. })
            });
            assert!(matches!(
                guest.ending(),
                Ending::Refused { step: Step::Reach, ref error, .. }
                    if error.starts_with(frontend::link_management::OTHER_VERSION_TAG)
            ));
            assert!(guest.shows("The other device uses another version of the exchange. Update Skribisto on both devices, then try again."));
            assert!(host.vm.session().is_some(), "{version}: the code stays");
            host.click("Stop");
            assert!(linking::open_session_ids().is_empty());
        }
    });
}

/// The host leaves while the guest's writer decides: the guest's question is
/// taken down for an ending that says so, and nothing was sent.
#[test]
fn the_guests_question_follows_the_host_away() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        up_to_the_guests_question(&mut host, &mut guest);
        host.click("Stop");
        until(&mut host, &mut guest, "the guest is told", |_, g| {
            matches!(g.vm.stage(), Stage::Ended(_))
        });
        assert!(matches!(
            guest.ending(),
            Ending::Refused { step: Step::Confirm, ref error, .. }
                if error.starts_with(frontend::link_management::SESSION_CLOSED_TAG)
        ));
        assert!(
            guest.shows(
                "The other device closed its session before you answered. Nothing was sent."
            )
        );
        assert!(!guest.shows("Send"));
        assert!(guest.shows("Try again"));
        assert!(linking::open_session_ids().is_empty());
    });
}

/// The connection is lost while the guest's writer decides (the host says no more
/// that it is still there, and never said goodbye): the question comes down, and
/// says the connection was lost, not that the host closed its session.
#[test]
fn a_connection_lost_while_the_guest_decides_is_said() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let clock = Arc::new(device_link::ManualClock::new());
        let _clock = SystemClockAgain;
        *GUEST_CLOCK.lock().unwrap() = Some(clock.clone());
        let (mut host, mut guest) = two_computers();
        up_to_the_guests_question(&mut host, &mut guest);
        // Only the guest's clock moves: the host, on its own, has nothing to say yet.
        // Each interval once the guest has said it is there in the one before.
        let sent = || device_link::KEEPALIVES_SENT.load(std::sync::atomic::Ordering::SeqCst);
        for _ in 0..=device_link::KEEPALIVES_UNHEARD + 3 {
            let before = sent();
            clock.advance(device_link::KEEPALIVE_EVERY);
            until_one(&mut guest, "the guest looks", |g| {
                sent() > before || matches!(g.vm.stage(), Stage::Ended(_))
            });
        }
        until_one(&mut guest, "the guest is told", |g| {
            matches!(g.vm.stage(), Stage::Ended(_))
        });
        assert!(
            matches!(
                guest.ending(),
                Ending::Refused { step: Step::Confirm, ref error, .. }
                    if error.starts_with(frontend::link_management::PEER_GONE_TAG)
            ),
            "{:?}",
            guest.ending()
        );
        assert!(guest.shows(
            "The connection to the other device was lost before you answered. Nothing was sent."
        ));
        assert!(!guest.shows("Send"));
    });
}

/// With an asynchronous runtime, as the program has, the session a reach hands back
/// to a dialog that has gone is closed off the window's thread: the window has
/// heard the reach end and the session is still open until the runtime runs.
/// (Closing waits for the other device, up to about two seconds.)
#[test]
fn a_session_nobody_waits_for_is_closed_off_the_windows_thread() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let runtime = AsyncRuntimeHandle::new();
        let _runtime = NoRuntime;
        GUEST_RUNTIME.with(|r| *r.borrow_mut() = Some(runtime.clone()));
        let _release = ReleaseReached;
        let (mut host, mut guest) = two_computers();
        host.open_dialog();
        host.click("Show a code");
        show_code(&mut host);
        let Stage::ShowingCode { shown, .. } = host.vm.stage() else {
            panic!("{:?}", host.vm.stage());
        };
        guest.open_dialog();
        guest.click("Enter a code");
        guest.type_into(0, &shown.addresses[0]);
        guest.type_into(1, &shown.typed_code);
        REACH_HELD.store(true, std::sync::atomic::Ordering::SeqCst);
        REACH_DEAF.store(true, std::sync::atomic::Ordering::SeqCst);
        guest.click("Connect");
        until_one(
            &mut guest,
            "the reach starts",
            |g| matches!(g.vm.stage(), Stage::Joining { ref run, .. } if run.step == Step::Reach && run.op.is_some()),
        );
        guest.dialog_taken_down();
        assert!(!guest.vm.inner.abandoned.borrow().is_empty());
        REACH_HELD.store(false, std::sync::atomic::Ordering::SeqCst);
        until_one(&mut guest, "the window hears the reach end", |g| {
            g.vm.inner.abandoned.borrow().is_empty()
        });
        // The host's session, and the guest's that nobody waits for.
        assert_eq!(
            linking::open_session_ids().len(),
            2,
            "closed on the window's thread"
        );
        until(&mut host, &mut guest, "the host is told no", |h, _| {
            runtime.tick();
            matches!(h.vm.stage(), Stage::Ended(_))
        });
        assert!(matches!(
            host.ending(),
            Ending::Refused { step: Step::Await, ref error, .. }
                if error.starts_with(frontend::link_management::PEER_DECLINED_TAG)
        ));
        assert!(linking::open_session_ids().is_empty(), "nothing is held");
    });
}

/// The dialog taken down while it reaches the host: the session the reach hands
/// back all the same is closed at once, and the host is told no.
#[test]
fn a_reach_the_dialog_left_holds_nothing() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        host.open_dialog();
        host.click("Show a code");
        show_code(&mut host);
        let Stage::ShowingCode { shown, .. } = host.vm.stage() else {
            panic!("{:?}", host.vm.stage());
        };
        guest.open_dialog();
        guest.click("Enter a code");
        guest.type_into(0, &shown.addresses[0]);
        guest.type_into(1, &shown.typed_code);
        REACH_HELD.store(true, std::sync::atomic::Ordering::SeqCst);
        REACH_DEAF.store(true, std::sync::atomic::Ordering::SeqCst);
        guest.click("Connect");
        until_one(
            &mut guest,
            "the reach starts",
            |g| matches!(g.vm.stage(), Stage::Joining { ref run, .. } if run.step == Step::Reach && run.op.is_some()),
        );
        guest.dialog_taken_down();
        assert_eq!(guest.vm.stage(), Stage::Closed);
        // The reach goes on (its cancel comes too late to stop it) and hands back a
        // session nobody waits for.
        REACH_HELD.store(false, std::sync::atomic::Ordering::SeqCst);
        until(&mut host, &mut guest, "the host is told no", |h, _| {
            matches!(h.vm.stage(), Stage::Ended(_))
        });
        REACH_DEAF.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(matches!(
            host.ending(),
            Ending::Refused { step: Step::Await, ref error, .. }
                if error.starts_with(frontend::link_management::PEER_DECLINED_TAG)
        ));
        assert!(linking::open_session_ids().is_empty(), "nothing is held");
    });
}

/// The host's session given the addresses it may listen on: the dialog shows
/// only those of this computer, and the exchange runs there; given none of this
/// computer's, no code is shown and the dialog says why.
#[test]
fn the_addresses_allowed_are_the_only_ones_shown() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        ALLOWED.with(|a| *a.borrow_mut() = vec!["127.0.0.2".into(), "127.0.0.1".into()]);
        let (mut host, mut guest) = two_computers();
        ALLOWED.with(|a| a.borrow_mut().clear());
        up_to_the_question(&mut host, &mut guest);
        assert_eq!(
            linking::open_session_ids().len(),
            2,
            "the host's session, and the guest's, whose join runs"
        );
        exchange(&mut host, &mut guest);
        assert!(matches!(
            host.ending(),
            Ending::Served {
                outcome: ServeLinkOutcome::Identical,
                ..
            }
        ));

        ALLOWED.with(|a| *a.borrow_mut() = vec!["127.0.0.2".into()]);
        let (mut host, _guest) = two_computers();
        ALLOWED.with(|a| a.borrow_mut().clear());
        host.open_dialog();
        host.click("Show a code");
        show_code(&mut host);
        assert!(
            matches!(
                host.ending(),
                Ending::Refused { step: Step::Prepare, ref error, .. }
                    if error.starts_with(frontend::link_management::NO_ALLOWED_ADDRESS_TAG)
            ),
            "{:?}",
            host.ending()
        );
        assert!(host.shows(
            "None of the addresses this computer was allowed to listen on is its own, or none of them could be used, so no code was shown."
        ));
        assert!(linking::open_session_ids().is_empty());
    });
}

/// The host leaves while the guest's reach is still answering: the end, told
/// before the question is up, is kept, and the question is taken down as soon as
/// it would show.
#[test]
fn a_host_that_leaves_before_the_question_shows_is_said() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        host.open_dialog();
        host.click("Show a code");
        show_code(&mut host);
        let Stage::ShowingCode { shown, .. } = host.vm.stage() else {
            panic!("{:?}", host.vm.stage());
        };
        guest.open_dialog();
        guest.click("Enter a code");
        guest.type_into(0, &shown.addresses[0]);
        guest.type_into(1, &shown.typed_code);
        let _release = ReleaseReached;
        REACHED_HELD.store(true, std::sync::atomic::Ordering::SeqCst);
        guest.click("Connect");
        // The guest writes its copy, then reaches the host; its reach is held
        // before it answers.
        until(&mut host, &mut guest, "the guest is in", |h, _| {
            h.vm.progress().get().0 == super::state::Phase::PeerDeciding
        });
        assert!(matches!(guest.vm.stage(), Stage::Joining { .. }));
        host.click("Stop");
        // The guest's watcher sees the host go and tells it, while the reach waits.
        until_one(
            &mut guest,
            "the end is told before the reach answers",
            |g| g.vm.has_pending_end(),
        );
        assert!(matches!(guest.vm.stage(), Stage::Joining { .. }));
        REACHED_HELD.store(false, std::sync::atomic::Ordering::SeqCst);
        until_one(&mut guest, "the guest is told", |g| {
            matches!(g.vm.stage(), Stage::Ended(_))
        });
        assert!(matches!(
            guest.ending(),
            Ending::Refused { step: Step::Confirm, ref error, .. }
                if error.starts_with(frontend::link_management::SESSION_CLOSED_TAG)
        ));
        assert!(
            guest.shows(
                "The other device closed its session before you answered. Nothing was sent."
            )
        );
        assert!(linking::open_session_ids().is_empty());
    });
}

/// A reach to a code whose session is gone (closed, or stale) says so, not that
/// the other device left while the writer decided: the writer was asked nothing.
#[test]
fn a_reach_to_a_closed_code_says_nothing_listens() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        host.open_dialog();
        host.click("Show a code");
        show_code(&mut host);
        let Stage::ShowingCode { shown, .. } = host.vm.stage() else {
            panic!("{:?}", host.vm.stage());
        };
        host.click("Stop");
        guest.open_dialog();
        guest.click("Enter a code");
        guest.type_into(0, &shown.addresses[0]);
        guest.type_into(1, &shown.typed_code);
        guest.click("Connect");
        until_one(&mut guest, "the refusal", |g| {
            matches!(g.vm.stage(), Stage::Ended(_))
        });
        assert!(matches!(
            guest.ending(),
            Ending::Refused { step: Step::Reach, ref error, .. }
                if error.starts_with(frontend::link_management::SESSION_CLOSED_TAG)
        ));
        assert!(guest.shows("The other device ended the exchange, or nothing listens there with this code any more. Nothing came from it, and this project was not changed."));
        assert!(!guest.shows("before you answered"));
    });
}

/// *Don't send* answered on a question whose session had already ended (the host
/// had just left, and the window had not been told yet): nothing was sent, and
/// the ending claims neither that the host was told nor what the host did.
#[test]
fn a_no_given_once_the_session_had_ended_says_the_host_was_not_told() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, mut guest) = two_computers();
        up_to_the_guests_question(&mut host, &mut guest);
        let session = guest.vm.session().expect("the guest holds its session");
        host.click("Stop");
        // The backend sees the host go; nothing of it is delivered to the guest's
        // window, whose question still stands.
        let deadline = Instant::now() + Duration::from_secs(60);
        while !linking::guest_ended_on_its_own(&session) {
            assert!(Instant::now() < deadline, "the guest's session ends");
            host.deliver();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(matches!(guest.vm.stage(), Stage::Confirming { .. }));
        guest.click("Don't send");
        until_one(&mut guest, "the no is answered", |g| {
            matches!(g.ending(), Ending::Withheld { told: Some(_), .. })
        });
        assert!(matches!(
            guest.ending(),
            Ending::Withheld {
                told: Some(false),
                ..
            }
        ));
        assert!(guest.shows(
            "You did not send this project to Desk. Desk could not be told: the session had already ended. Nothing was sent."
        ));
        assert!(linking::open_session_ids().is_empty());
    });
}
