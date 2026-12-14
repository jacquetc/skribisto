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

use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use frontend::common::event::{Event, LongOperationEvent, Origin};
use frontend::common::long_operation::{
    LongOperation, OperationError, OperationProgress, OperationStatus,
};
use frontend::link_management::linking::{self, Setup};
use frontend::link_management::{
    JoinLinkDto, JoinLinkOutcome, JoinRelation, LinkJoinedDto, LinkRelation, ReplyLinkOutcome,
    ServeLinkOutcome,
};
use teksilo::core::ModalContent;
use teksilo::core::widget_tree::WidgetTree;
use teksilo::prelude::*;

use super::state::{Ending, Input, Stage, Step};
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
        prepare: Rc::new(|_, dto| linking::prepare_with(dto, &setup())),
        join: Rc::new(|ctx, dto| {
            LAST_JOIN.with(|j| *j.borrow_mut() = Some(dto.clone()));
            Ok(
                frontend::common::long_operation::lock_or_recover(&ctx.long_operation_manager)
                    .start_operation(LoopbackJoin(dto.clone())),
            )
        }),
    }
}

/// One computer: its project, its window's view-models, and the dialog's tree.
struct Side {
    project: RealProject,
    copies: CopiesViewModel,
    vm: ExchangeViewModel,
    tree: WidgetTree,
    /// The dialog, once built in the tree.
    dialog: Option<WidgetId>,
    state: tempfile::TempDir,
    aside: tempfile::TempDir,
}

impl Side {
    fn new(project: RealProject, name: &'static str) -> Self {
        let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
        let aside = tempfile::tempdir().unwrap();
        let mut copies = CopiesViewModel::new(
            project.app_ctx.clone(),
            project.ids.clone(),
            Rc::new(|| true),
            save_state,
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
            copies.clone(),
            Rc::new(move || name.to_string()),
            Some(state.path().to_path_buf()),
            loopback(),
        );
        let tree = crate::test_support::tree_with_events(&project.app_ctx);
        Self {
            project,
            copies,
            vm,
            tree,
            dialog: None,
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
        // A dialog opened before is gone: its window would have closed it.
        if self.dialog.is_some() {
            self.tree = crate::test_support::tree_with_events(&self.project.app_ctx);
        }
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
        let ModalContent::Deferred(builder) = request.content else {
            panic!("the dialog presents deferred content");
        };
        self.dialog = Some(builder(&mut self.tree));
        self.layout();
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

    /// Type `text` into the dialog's `nth` field.
    fn type_into(&mut self, nth: usize, text: &str) {
        self.layout();
        let mut fields = Vec::new();
        collect(
            &self.tree,
            self.dialog.unwrap(),
            "TextInputField",
            &mut fields,
        );
        let field = fields[nth];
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

    /// The operations this side runs: the exchange's step, and the copies'.
    fn running(&self) -> Vec<String> {
        let mut ops: Vec<String> = self.vm.running_op().into_iter().collect();
        ops.extend(self.copies.running_ops());
        ops
    }

    /// Tell this side's view-models of every operation of theirs that ended, as
    /// the window's subscriptions do. Whether one was.
    fn deliver(&mut self) -> bool {
        let mut delivered = false;
        for op in self.running() {
            let status = {
                let manager = frontend::common::long_operation::lock_or_recover(
                    &self.project.app_ctx.long_operation_manager,
                );
                if manager.is_operation_finished(&op) != Some(true) {
                    continue;
                }
                let detail = match manager.get_operation_outcome(&op) {
                    Err(OperationError::Failed { detail, .. }) => detail,
                    _ => String::new(),
                };
                (manager.get_operation_status(&op), detail)
            };
            let (kind, data) = match status {
                (Some(OperationStatus::Completed), _) => (
                    LongOperationEvent::Completed,
                    serde_json::json!({ "id": op }),
                ),
                (Some(OperationStatus::Failed(error)), detail) => (
                    LongOperationEvent::Failed,
                    serde_json::json!({ "id": op, "error": error, "detail": detail }),
                ),
                (Some(OperationStatus::Cancelled), _) => (
                    LongOperationEvent::Cancelled,
                    serde_json::json!({ "id": op }),
                ),
                other => panic!("{op}: {other:?}"),
            };
            let event = Event {
                origin: Origin::LongOperation(kind.clone()),
                ids: vec![],
                data: Some(data.to_string()),
            };
            let (vm, copies) = (self.vm.clone(), self.copies.clone());
            press(&mut self.tree, move |c| {
                vm.on_long_op(Some(c), &kind, &event);
                match kind {
                    LongOperationEvent::Completed => copies.on_long_op_completed(c, &event),
                    LongOperationEvent::Failed => copies.on_long_op_failed(c, &event),
                    LongOperationEvent::Cancelled => copies.on_long_op_cancelled(&event),
                    _ => {}
                }
            });
            delivered = true;
        }
        delivered
    }

    /// The window shows the project at `path` now, as the window's `LoadWork`
    /// subscriber seeds it after a reopen.
    fn window_reloaded(&mut self) {
        let works = frontend::commands::work_commands::get_all_work(&self.project.app_ctx).unwrap();
        let newest = works.iter().map(|w| w.id).max().expect("a Work");
        self.project.ids.seed(&self.project.app_ctx, newest);
        self.vm.window_changed();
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
    host.click("Show a code");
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
        s.copies.running_ops().is_empty()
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
                "This computer's version was the newer. Desk received it whole, and keeps it."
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
            "This computer's version was the newer. Laptop received it whole, and keeps it."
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
        assert!(matches!(guest.vm.stage(), Stage::Joining { .. }));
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

        // The window opens the merged project; it is written from there and sent.
        host.window_reloaded();
        until(&mut host, &mut guest, "the result goes back", |h, g| {
            matches!(h.vm.stage(), Stage::Ended(_)) && matches!(g.vm.stage(), Stage::Ended(_))
        });
        assert!(matches!(
            host.ending(),
            Ending::Replied {
                outcome: ReplyLinkOutcome::Sent,
                with_result: true,
                ..
            }
        ));
        assert!(host.shows("The merged project reached Laptop whole, and Laptop keeps it."));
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
        assert!(guest.shows("Desk received this computer's version and chose to send nothing back: the two versions stay apart. This project was not changed."));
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
        press(&mut guest.tree, move |c| assert!(!vm.escape(c)));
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
        match host.ending() {
            Ending::Served { outcome, .. } => {
                assert!(
                    matches!(
                        outcome,
                        ServeLinkOutcome::PeerDeclined | ServeLinkOutcome::PeerLeft
                    ),
                    "{outcome:?}"
                )
            }
            Ending::Refused {
                step: Step::Serve,
                error,
                ..
            } => {
                assert!(
                    error.starts_with("[link-peer-gone]")
                        || error.starts_with("[link-session-closed]"),
                    "{error}"
                )
            }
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
        assert!(matches!(host.vm.stage(), Stage::ShowingCode { .. }));
        assert_eq!(linking::open_session_ids().len(), 1);
        host.vm.clone().handle_for_tests(Input::Dismissed);
        assert!(linking::open_session_ids().is_empty());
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
        let vm = host.vm.clone();
        press(&mut host.tree, move |c| vm.act(c, Input::Dismissed));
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
        host.click("Close");
        host.vm.clone().handle_for_tests(Input::Dismissed);
        guest.vm.clone().handle_for_tests(Input::Dismissed);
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
        // Over this project: refused, nothing written.
        let (copies, other) = (host.copies.clone(), incoming.clone());
        let onto = mine.clone();
        press(&mut host.tree, move |c| {
            copies.keep_received_at(c, &other, &onto)
        });
        assert_eq!(std::fs::read(&mine).unwrap(), before);
        // Over a folder: refused.
        let elsewhere = tempfile::tempdir().unwrap();
        let (copies, other) = (host.copies.clone(), incoming.clone());
        let folder = elsewhere.path().to_string_lossy().into_owned();
        press(&mut host.tree, move |c| {
            copies.keep_received_at(c, &other, &folder)
        });
        assert_eq!(std::fs::read_dir(elsewhere.path()).unwrap().count(), 0);
        // Where the writer chose: the same bytes.
        let target = elsewhere.path().join("Novel (kept).skrib");
        let (copies, other) = (host.copies.clone(), incoming.clone());
        let at = target.to_string_lossy().into_owned();
        press(&mut host.tree, move |c| {
            copies.keep_received_at(c, &other, &at)
        });
        assert_eq!(
            std::fs::read(&target).unwrap(),
            std::fs::read(&incoming).unwrap()
        );
    });
}
