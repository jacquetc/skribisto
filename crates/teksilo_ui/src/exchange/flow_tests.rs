// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Whole exchanges between two windows' backends on this computer, through the
//! window's own code: each side is a real project in a backend of its own, with
//! the window's copies view-model and exchange view-model, and the dialog built
//! in a widget tree and driven by its buttons (accessibility actions), as a
//! writer drives it.
//!
//! Only the two calls that open a session go over loopback
//! (`linking::prepare_with`, `linking::join_with`): the program listens on private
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
    JoinLinkDto, JoinLinkOutcome, JoinRelation, LinkJoinedDto, LinkRelation, ReplyLinkOutcome,
    ServeLinkOutcome,
};
use teksilo::core::ModalContent;
use teksilo::core::widget_tree::WidgetTree;
use teksilo::prelude::*;

use super::state::{Ending, Stage, Step};
use super::{ExchangeViewModel, Ports};
use crate::app::WindowRole;
use crate::copies::CopiesViewModel;
use crate::project::ProjectSwitchViewModel;
use crate::save::{SaveAsViewModel, SaveStateViewModel};
use crate::sessions::WorkRegistry;
use crate::test_support::{IsolatedOpenRegistry, RealProject, click, press, with_real_messages};

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> MutexGuard<'static, ()> {
    let held = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
    // A test that failed may have left its session open.
    for id in linking::open_session_ids() {
        let _ = linking::close(&frontend::link_management::CloseLinkDto { session_id: id });
    }
    held
}

fn setup() -> Setup {
    Setup {
        policy: device_link::AddressPolicy::Loopback,
        clock: Arc::new(device_link::SystemClock),
    }
}

/// `join_link` over loopback, as a long operation of the side's own backend.
struct LoopbackJoin(JoinLinkDto);

impl LongOperation for LoopbackJoin {
    type Output = LinkJoinedDto;

    fn execute(
        &self,
        progress: Box<dyn Fn(OperationProgress) + Send>,
        cancel: Arc<AtomicBool>,
    ) -> anyhow::Result<LinkJoinedDto> {
        linking::join_with(&self.0, &setup(), &*progress, &cancel)
    }
}

thread_local! {
    /// What the last join was handed, as the window wrote it.
    static LAST_JOIN: std::cell::RefCell<Option<JoinLinkDto>> =
        const { std::cell::RefCell::new(None) };
}

fn last_join() -> JoinLinkDto {
    LAST_JOIN
        .with(|j| j.borrow().clone())
        .expect("a join was started")
}

fn loopback() -> Ports {
    Ports {
        prepare: Arc::new(|_, _, dto| linking::prepare_with(dto, &setup())),
        join: Rc::new(|ctx, dto| {
            LAST_JOIN.with(|j| *j.borrow_mut() = Some(dto.clone()));
            Ok(
                frontend::common::long_operation::lock_or_recover(&ctx.long_operation_manager)
                    .start_operation(LoopbackJoin(dto.clone())),
            )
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

/// One computer: its project, its window's view-models, and the dialog's tree.
struct Side {
    project: RealProject,
    copies: CopiesViewModel,
    save_state: SaveStateViewModel,
    vm: ExchangeViewModel,
    tree: WidgetTree,
    posted: crate::test_support::PostedEvents,
    /// The dialog, once built in the tree.
    dialog: Option<WidgetId>,
    /// The dialog's own `on_dismiss`, as the framework calls it.
    on_dismiss: Option<teksilo::core::overlay::OverlayDismissCallback>,
    dismissed_by_close: Rc<std::cell::Cell<u32>>,
    closes_heard: Rc<std::cell::Cell<u32>>,
    state: tempfile::TempDir,
    aside: tempfile::TempDir,
}

impl Side {
    fn new(project: RealProject, name: &'static str) -> Self {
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
            Rc::new(|| true),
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
            WindowRole::Owner,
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
        let (mut tree, posted) = crate::test_support::tree_with_delivered_events(&project.app_ctx);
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
            dialog: None,
            on_dismiss: None,
            dismissed_by_close,
            closes_heard,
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
        builder(&mut self.tree);
        self.layout();
        let offered = labels
            .iter()
            .map(|l| self.tree.find_by_label(l).is_some())
            .collect();
        (request.title.unwrap_or_default(), offered)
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
    let host = RealProject::empty_novel();
    host.save();
    let dir = tempfile::tempdir().unwrap();
    let theirs = dir.path().join("Novel.skrib");
    std::fs::copy(&host.path, &theirs).unwrap();
    let guest = RealProject::opened(theirs, dir);
    (Side::new(host, "Desk"), Side::new(guest, "Laptop"))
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
    until(host, guest, "the device comes", |h, _| {
        matches!(h.vm.stage(), Stage::Asking { .. })
    });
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
        // The guest waits for the host's writer as long as the host's session
        // gives the writer, not the backend's shorter default.
        let join = last_join();
        assert_eq!(join.wait_secs, device_link::REVIEW_LIMIT.as_secs());
        assert_eq!(join.label, "Laptop");
        assert!(join.payload.is_empty() && !join.address.is_empty() && !join.mine_path.is_empty());
        assert!(host.vm.session().is_some(), "the other device waits");
        // The guest heard, through its own wiring, that its version was taken
        // and that it now waits for the merge.
        assert!(
            matches!(guest.vm.stage(), Stage::Joining { run } if run.taken),
            "{:?}",
            guest.vm.stage()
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
            Ending::Refused { step: Step::Join, error, .. } if error.starts_with("[link-wrong-code]")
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
        assert!(linking::open_session_ids().is_empty());
        until(&mut host, &mut guest, "the no", |_, g| {
            matches!(g.vm.stage(), Stage::Ended(_))
        });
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

/// Each dialog writes into a scratch folder of its own. A new dialog keeps the
/// last one before it (a copy that came through it may still be with the
/// copies) and deletes the older ones with what they hold.
#[test]
fn only_the_last_scratch_folder_is_kept() {
    let _one = one_at_a_time();
    with_real_messages(|| {
        let (mut host, _guest) = two_computers();
        let mut folders = Vec::new();
        for _ in 0..3 {
            host.open_dialog();
            host.click("Show a code");
            show_code(&mut host);
            folders.push(host.vm.scratch_path().expect("the host's copy was written"));
            host.click("Stop");
        }
        // The third dialog kept the second's folder and deleted the first's.
        assert!(!folders[0].exists(), "{folders:?}");
        assert!(folders[1].is_dir() && folders[2].is_dir(), "{folders:?}");
        host.open_dialog();
        assert!(!folders[1].exists(), "{folders:?}");
        assert!(folders[2].is_dir(), "the last one is kept");
        host.click("Close");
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
        assert_eq!(linking::open_session_ids().len(), 1);
        // The window closing takes the dialog down through its own `on_dismiss`.
        host.dialog_taken_down();
        assert_eq!(host.vm.stage(), Stage::Closed);
        assert!(linking::open_session_ids().is_empty());
        until(&mut host, &mut guest, "the no", |_, g| {
            matches!(g.vm.stage(), Stage::Ended(_))
        });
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
        // The file agreed to: replaced whole, nothing left beside it.
        let agreed = crate::copies::agreed_to_replace(&there);
        keep(&mut host, &there.to_string_lossy(), &agreed);
        assert_eq!(
            std::fs::read(&there).unwrap(),
            std::fs::read(&incoming).unwrap()
        );
        // A new place: the same bytes.
        let target = elsewhere.path().join("Novel (kept).skrib");
        keep(&mut host, &target.to_string_lossy(), "");
        assert_eq!(
            std::fs::read(&target).unwrap(),
            std::fs::read(&incoming).unwrap()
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
