// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The two commands from end to end, on real files: a copy is written, carried
//! (opened by a session of its own, changed and saved there), brought back, and
//! the answer the writer reads decides what happens to the project.

use super::*;
use crate::test_support::{IsolatedOpenRegistry, RealProject, press, with_real_messages};
use frontend::common::event::{LongOperationEvent, Origin};
use teksilo::core::ModalContent;
use teksilo::core::widget_tree::WidgetTree;

struct Desk {
    project: RealProject,
    vm: CopiesViewModel,
    save_state: SaveStateViewModel,
    tree: WidgetTree,
    /// Where a replaced file is kept in these tests, never the writer's own.
    aside: tempfile::TempDir,
    /// Where the copy is carried to.
    away: Option<tempfile::TempDir>,
    /// Whether the editors hand their text over when asked.
    flush_ok: Rc<std::cell::Cell<bool>>,
    /// Where other projects opened in this window are.
    elsewhere: Vec<tempfile::TempDir>,
    _registry: IsolatedOpenRegistry,
}

impl Desk {
    /// A window on a saved project, with nothing unsaved.
    fn new() -> Self {
        let registry = IsolatedOpenRegistry::new();
        let project = RealProject::empty_novel();
        project.save();
        let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
        let aside = tempfile::tempdir().unwrap();
        let flush_ok = Rc::new(std::cell::Cell::new(true));
        let mut vm = CopiesViewModel::new(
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
            WindowRole::Owner,
        );
        vm.aside_dir = Some(aside.path().to_path_buf());
        let tree = crate::test_support::tree_with_events(&project.app_ctx);
        Self {
            project,
            vm,
            save_state,
            tree,
            aside,
            away: Some(tempfile::tempdir().unwrap()),
            flush_ok,
            elsewhere: Vec::new(),
            _registry: registry,
        }
    }

    fn mine(&self) -> String {
        self.project.path.to_string_lossy().into_owned()
    }

    fn copy(&self) -> String {
        self.away
            .as_ref()
            .unwrap()
            .path()
            .join("Novel (copy).skrib")
            .to_string_lossy()
            .into_owned()
    }

    /// Wait for the one operation running and tell the view-model it ended.
    fn finish(&mut self) {
        let op_id = {
            let pending = self.vm.pending.borrow();
            assert_eq!(pending.len(), 1, "one operation is running");
            pending.keys().next().unwrap().clone()
        };
        let completion = self
            .project
            .app_ctx
            .long_operation_manager
            .lock()
            .unwrap()
            .completion_signal();
        assert!(
            completion.wait_for(&op_id, Some(std::time::Duration::from_secs(60))),
            "the operation never finished"
        );
        let completed = Event {
            origin: Origin::LongOperation(LongOperationEvent::Completed),
            ids: vec![],
            data: Some(format!(r#"{{"id":"{op_id}"}}"#)),
        };
        let vm = self.vm.clone();
        press(&mut self.tree, move |c| {
            vm.on_long_op_completed(c, &completed)
        });
    }

    /// Write the copy, as *Save a copy for another device…* does once the place
    /// is chosen.
    fn share(&mut self) {
        let (vm, copy) = (self.vm.clone(), self.copy());
        press(&mut self.tree, move |c| vm.begin_share(c, copy.clone()));
        self.finish();
    }

    /// Work on the copy somewhere else: a session of its own opens it, adds a
    /// scene and saves.
    fn write_on_the_copy(&mut self, title: &str) {
        let copy = self.copy();
        let away = self.away.take().unwrap();
        let elsewhere = RealProject::opened(copy.into(), away);
        let after = elsewhere.scenes()[0].0;
        elsewhere.add_scene_after(after, title);
        elsewhere.save();
        self.away = Some(elsewhere.into_place().1);
    }

    /// Bring the copy in, up to the answer: its title and whether it offers
    /// each of `labels`. The dialog is left built in the tree.
    fn bring_in(&mut self, labels: &[&str]) -> (String, Vec<bool>) {
        self.bring_in_from(self.copy(), labels)
    }

    /// [`Self::bring_in`], of the copy at `copy`.
    fn bring_in_from(&mut self, copy: String, labels: &[&str]) -> (String, Vec<bool>) {
        let vm = self.vm.clone();
        press(&mut self.tree, move |c| vm.compare_with(c, copy.clone()));
        self.finish();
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
        self.tree.layout(SizeProposal::exact(900.0, 600.0));
        let offered = labels
            .iter()
            .map(|label| self.tree.find_by_label(label).is_some())
            .collect();
        (request.title.unwrap_or_default(), offered)
    }

    /// Work on the copy somewhere else: a session of its own opens it, rewrites
    /// the first scene and saves.
    fn rewrite_the_scene_on_the_copy(&mut self, text: &str) {
        let copy = self.copy();
        let away = self.away.take().unwrap();
        let elsewhere = RealProject::opened(copy.into(), away);
        rewrite_scene(&elsewhere, text);
        elsewhere.save();
        self.away = Some(elsewhere.into_place().1);
    }

    /// Rewrite the first scene here, and save.
    fn rewrite_the_scene_here(&mut self, text: &str) {
        rewrite_scene(&self.project, text);
        self.project.save();
    }

    /// The copy was carried away, and the same scene rewritten on both sides.
    fn both_rewrote_the_scene() -> Self {
        let mut desk = Desk::new();
        desk.share();
        desk.rewrite_the_scene_on_the_copy("Written elsewhere.");
        desk.rewrite_the_scene_here("Written here.");
        desk
    }

    /// The copy was carried away, and a scene added on each side.
    fn each_added_a_scene() -> Self {
        let mut desk = Desk::new();
        desk.share();
        desk.write_on_the_copy("Written elsewhere");
        let after = desk.project.scenes()[0].0;
        desk.project.add_scene_after(after, "Written here");
        desk.project.save();
        desk
    }

    /// Choose *Bring them together…* in the answer, up to the review: it is
    /// left built in the tree.
    fn open_the_review(&mut self) {
        let (title, offered) = self.bring_in(&[MERGE]);
        assert_eq!(title, "Both were changed");
        assert_eq!(offered, [true]);
        self.click(MERGE);
        self.finish();
        let request = self
            .tree
            .drain_pending_modal_requests()
            .pop()
            .expect("the review opens")
            .request;
        assert_eq!(request.title.as_deref(), Some("Bring the two together"));
        let ModalContent::Deferred(builder) = request.content else {
            panic!("the review presents deferred content");
        };
        builder(&mut self.tree);
        self.tree.layout(SizeProposal::exact(900.0, 700.0));
    }

    /// The review of the two files as they are now, without its dialog: the
    /// plan is read through the command and wrapped as the dialog would.
    fn review(&mut self) -> merge_flow::ReviewSession {
        let (mine, other) = (self.mine(), self.copy());
        self.review_of(&mine, &other)
    }

    /// [`Self::review`], of the project and the file at `other`.
    fn review_of(&mut self, mine: &str, other: &str) -> merge_flow::ReviewSession {
        let (mine, other) = (mine.to_string(), other.to_string());
        let op_id = commands::analyze_copy_merge(
            &self.project.app_ctx,
            &frontend::copy_management::AnalyzeCopyMergeDto {
                mine_path: mine.clone(),
                other_path: other.clone(),
            },
        )
        .expect("the analysis starts");
        let completion = self
            .project
            .app_ctx
            .long_operation_manager
            .lock()
            .unwrap()
            .completion_signal();
        assert!(completion.wait_for(&op_id, Some(std::time::Duration::from_secs(60))));
        let plan = commands::get_analyze_copy_merge_result(&self.project.app_ctx, &op_id)
            .unwrap()
            .expect("a plan");
        assert_eq!(
            plan.outcome,
            frontend::copy_management::CopyMergeAnalysis::Ready
        );
        merge_flow::ReviewSession::new(merge::Review::of(&plan, &mine, &other))
    }

    /// Choose **Bring together** with the answers of `session`: whether the
    /// merge started.
    fn bring_together(&mut self, session: &merge_flow::ReviewSession) -> bool {
        let started = Rc::new(std::cell::Cell::new(false));
        let (vm, session, flag) = (self.vm.clone(), session.clone(), started.clone());
        press(&mut self.tree, move |c| {
            flag.set(vm.begin_merge(c, &session))
        });
        started.get()
    }

    /// Another computer, which has the project's file as it is now, opens it,
    /// adds a scene and saves. Returns the file it then holds, which a sync
    /// service has not yet brought here.
    fn another_computer_adds_a_scene(&mut self, title: &str) -> Vec<u8> {
        let away = self.away.take().unwrap();
        let theirs = away.path().join("Novel.skrib");
        std::fs::copy(self.mine(), &theirs).unwrap();
        let elsewhere = RealProject::opened(theirs.clone(), away);
        let after = elsewhere.scenes()[0].0;
        elsewhere.add_scene_after(after, title);
        elsewhere.save();
        let bytes = std::fs::read(&theirs).unwrap();
        self.away = Some(elsewhere.into_place().1);
        bytes
    }

    /// Something typed here that the project's file does not hold: the first
    /// scene rewritten in the store, and not saved.
    fn type_here(&self, text: &str) {
        rewrite_scene(&self.project, text);
        self.save_state.bump_dirty();
    }

    /// What a notice does when it offers to bring another version together
    /// with this project: the comparison, once what is here is saved.
    fn bring_in_once_saved(&mut self, other: String) {
        let (vm, save_state) = (self.vm.clone(), self.save_state.clone());
        press(&mut self.tree, move |c| {
            vm.compare_once_saved(
                c,
                other.clone(),
                Rc::new({
                    let save_state = save_state.clone();
                    move || {
                        let _ = save_state.request_save();
                    }
                }),
            )
        });
    }

    /// Wait for the save that is running and tell the view-model it ended, as
    /// the window's subscription does.
    fn the_save_ends(&mut self) {
        self.the_save_ends_heard(false);
    }

    /// [`Self::the_save_ends`]; with `window_first`, the window's own handler
    /// of saves hears of it before the view-model does. The two subscribe to
    /// the same event, in no promised order.
    fn the_save_ends_heard(&mut self, window_first: bool) {
        let op_id = self
            .save_state
            .running_save_for_tests()
            .expect("a save is running");
        let completion = self
            .project
            .app_ctx
            .long_operation_manager
            .lock()
            .unwrap()
            .completion_signal();
        assert!(
            completion.wait_for(&op_id, Some(std::time::Duration::from_secs(60))),
            "the save never ended"
        );
        let completed = Event {
            origin: Origin::LongOperation(LongOperationEvent::Completed),
            ids: vec![],
            data: Some(format!(r#"{{"id":"{op_id}"}}"#)),
        };
        if window_first {
            assert!(
                self.save_state
                    .on_save_completed(&completed, || true)
                    .is_some()
            );
        }
        let vm = self.vm.clone();
        press(&mut self.tree, move |c| {
            vm.on_long_op_completed(c, &completed)
        });
    }

    /// The answer the comparison that is running gives: its title, and whether
    /// it offers each of `labels`.
    fn the_answer(&mut self, labels: &[&str]) -> (String, Vec<bool>) {
        self.finish();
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
        self.tree.layout(SizeProposal::exact(900.0, 600.0));
        let offered = labels
            .iter()
            .map(|label| self.tree.find_by_label(label).is_some())
            .collect();
        (request.title.unwrap_or_default(), offered)
    }

    /// What saving through the editors does here: ask for a save.
    fn request_save(&self) -> Rc<dyn Fn()> {
        let save_state = self.save_state.clone();
        Rc::new(move || {
            let _ = save_state.request_save();
        })
    }

    /// Another computer's save arrives under this session, which has typed
    /// something, and the save that follows is stopped by it. Returns the file
    /// that arrived.
    fn stopped_by_another_computer(&mut self) -> Vec<u8> {
        let arrived = self.another_computer_adds_a_scene("Written elsewhere");
        self.type_here("Typed and not saved.");
        std::fs::write(self.mine(), &arrived).unwrap();
        let _ = self.save_state.request_save();
        self.the_save_ends_heard(true);
        assert!(self.save_state.is_held(), "saving is stopped");
        arrived
    }

    /// The notice shown while saving is stopped, as a window builds it, with
    /// its "bring the two together" wired as the window wires it.
    fn show_the_disk_notice(&mut self) {
        let request = self.request_save();
        let banner = crate::save::DiskChangedBanner::new(
            self.save_state.clone(),
            request.clone(),
            Rc::new(|_, _| {}),
            crate::copies::bring_together_action(self.vm.clone(), request),
            SaveAsViewModel::new(
                self.project.app_ctx.clone(),
                self.project.ids.clone(),
                crate::singles::SingleWork::new(self.project.app_ctx.clone()),
                Signal::new(false),
                Signal::new(None),
            ),
            crate::singles::SingleWork::new(self.project.app_ctx.clone()),
            self.project.ids.work_id.clone(),
            Signal::new(crate::sync::FolderNow::NotLooked),
        )
        .setting_aside_in(self.aside.path());
        self.tree.add(banner);
        self.tree.layout(SizeProposal::exact(900.0, 600.0));
    }

    fn click(&mut self, label: &str) {
        let button = self
            .tree
            .find_by_label(label)
            .expect("the answer offers it");
        crate::test_support::click(&mut self.tree, button);
    }
}

fn state(path: &str) -> String {
    skrib_format::lineage::state_fingerprint(&skrib_format::read_bundle(path).unwrap())
}

fn kept(aside: &Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(aside)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "skrib"))
                .collect()
        })
        .unwrap_or_default()
}

/// Rewrite the first scene of `project`, in its store.
fn rewrite_scene(project: &RealProject, text: &str) {
    use frontend::common::entities::ContentRole;
    let store = project.app_ctx.db_context.get_store();
    let mut contents = store.contents.write().unwrap();
    let id = contents
        .iter()
        .filter(|(_, content)| content.role == ContentRole::SceneText)
        .map(|(id, _)| *id)
        .min()
        .expect("the project has a scene text");
    let mut content = contents.get(&id).cloned().unwrap();
    content.data = format!("{text}\n");
    contents.insert(id, content);
}

/// Add an untitled scene to `project` just before the scene `next`, in the same chapter.
fn add_untitled_scene_before(project: &RealProject, next: u64) {
    let rows =
        crate::models::binder_stream::ordered_binder_items(&project.app_ctx, project.work_id);
    let at = rows.iter().position(|row| row.id == next).unwrap();
    let (added, _) = project.add_scene_after(rows[at - 1].id, "");
    let store = project.app_ctx.db_context.get_store();
    let mut items = store.binder_items.write().unwrap();
    let mut item = items.get(&added).cloned().unwrap();
    item.indent = items.get(&next).unwrap().indent;
    items.insert(added, item);
}

/// The text of the first scene in the file at `path`.
fn first_scene(path: &str) -> String {
    let bundle = skrib_format::read_bundle(path).unwrap();
    let uid = bundle
        .binders
        .iter()
        .flat_map(|binder| &binder.items)
        .find(|row| {
            row.item
                .prose_refs
                .iter()
                .any(|r| r.role == frontend::common::entities::ContentRole::SceneText)
        })
        .expect("a scene")
        .item
        .uid;
    crate::test_support::saved_scene(Path::new(path), uid).0
}

const MERGE: &str = "Bring them together…";
const APPLY: &str = "Bring together";
const KEEP_BOTH: &str = "Keep both for all";
const REPLACE: &str = "Replace this project";
const OPEN_COPY: &str = "Open the copy";

#[test]
fn a_copy_is_written_and_the_project_stays_where_it_is() {
    let mut desk = Desk::new();
    let before = state(&desk.mine());
    desk.share();

    assert!(desk.vm.pending.borrow().is_empty());
    assert_eq!(desk.vm.project_path(), Some(desk.mine()));
    assert_eq!(state(&desk.mine()), before);
    assert_eq!(state(&desk.copy()), state(&desk.mine()));
    // The project's own file says a copy of this state went out, and is not
    // itself taken for one.
    let own = skrib_format::lineage::load_record(&desk.mine()).expect("the project's record");
    let mark = own.shared_mark(&before).expect("the state is marked");
    assert_eq!(mark.label, "Novel (copy)");
    assert!(!own.is_copy());
    // The copy says what it is a copy of, and under which name it left.
    let copy = skrib_format::read_bundle(&desk.copy()).unwrap();
    let record = copy
        .lineage
        .record
        .as_ref()
        .expect("the copy carries its record");
    assert_eq!(
        record.shared.last().map(|mark| mark.label.as_str()),
        Some("Novel (copy)")
    );
}

/// What is in the window and not yet in the project's file goes into both: the
/// copy is never ahead of the file it is a copy of.
#[test]
fn a_copy_of_unsaved_work_saves_the_project_first() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        let before = state(&desk.mine());
        let after = desk.project.scenes()[0].0;
        desk.project.add_scene_after(after, "Not saved yet");
        desk.share();

        assert_ne!(state(&desk.mine()), before, "the project was saved");
        assert_eq!(state(&desk.copy()), state(&desk.mine()));
        let (title, _) = desk.bring_in(&[]);
        assert_eq!(title, "Nothing to bring in");
    });
}

/// Where the replaced file is kept is said as it is: Backups lists the app's
/// own folder, and a file kept beside the project is not there.
#[test]
fn the_answer_says_where_the_replaced_file_is_kept() {
    const IN_BACKUPS: &str = "Replacing puts the copy in place of this project. The file it replaces is first kept with your backups, in Work ▸ Backups….";
    const BESIDE: &str = "Replacing puts the copy in place of this project. The file it replaces is first kept beside it, in the same folder, with “set aside” and the date in its name.";
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.write_on_the_copy("Written elsewhere");
        let (_, offered) = desk.bring_in(&[IN_BACKUPS, BESIDE]);
        assert_eq!(offered, [true, false]);

        let mut desk = Desk::new();
        desk.vm.aside_dir = None;
        desk.share();
        desk.write_on_the_copy("Written elsewhere");
        let (_, offered) = desk.bring_in(&[IN_BACKUPS, BESIDE]);
        assert_eq!(offered, [false, true]);
    });
}

#[test]
fn a_copy_brought_back_unchanged_has_nothing_to_bring_in() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        let (title, offered) = desk.bring_in(&[REPLACE, OPEN_COPY]);
        assert_eq!(title, "Nothing to bring in");
        assert_eq!(offered, [false, false]);
    });
}

#[test]
fn a_copy_that_went_further_replaces_the_project_once_the_writer_agrees() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.write_on_the_copy("Written elsewhere");
        let replaced = std::fs::read(desk.mine()).unwrap();
        let (mine_before, copy_state) = (state(&desk.mine()), state(&desk.copy()));
        assert_ne!(mine_before, copy_state);

        let (title, offered) = desk.bring_in(&[REPLACE, OPEN_COPY]);
        assert_eq!(title, "The copy is newer");
        assert_eq!(offered, [true, true]);
        // Nothing is touched by the answer being shown.
        assert_eq!(std::fs::read(desk.mine()).unwrap(), replaced);
        assert!(kept(desk.aside.path()).is_empty());

        desk.click(REPLACE);
        desk.finish();

        assert_eq!(state(&desk.mine()), copy_state);
        // The file replaced is kept, byte for byte.
        let kept = kept(desk.aside.path());
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(std::fs::read(&kept[0]).unwrap(), replaced);
        // The window shows the project as it is on disk now: another Work than
        // the one it had, holding the scene written elsewhere.
        let works = frontend::commands::work_commands::get_all_work(&desk.project.app_ctx).unwrap();
        assert_eq!(works.len(), 1);
        assert_ne!(works[0].id, desk.project.work_id);
        // The copy itself is left as it was brought.
        assert_eq!(state(&desk.copy()), copy_state);
    });
}

#[test]
fn the_answer_to_copies_that_both_changed_touches_neither() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.write_on_the_copy("Written elsewhere");
        let after = desk.project.scenes()[0].0;
        desk.project.add_scene_after(after, "Written here");
        desk.project.save();
        let (mine, copy) = (
            std::fs::read(desk.mine()).unwrap(),
            std::fs::read(desk.copy()).unwrap(),
        );

        let (title, offered) = desk.bring_in(&[REPLACE, MERGE, OPEN_COPY]);
        assert_eq!(title, "Both were changed");
        assert_eq!(
            offered,
            [false, true, true],
            "bringing them together or keeping both, never replacing"
        );
        assert!(
            desk.tree
                .find_by_label(&tr!(copies_merge_offer_info()).resolve_now())
                .is_some(),
            "the answer says what bringing them together does"
        );
        assert_eq!(std::fs::read(desk.mine()).unwrap(), mine);
        assert_eq!(std::fs::read(desk.copy()).unwrap(), copy);
        assert!(kept(desk.aside.path()).is_empty());
    });
}

#[test]
fn a_copy_left_behind_has_nothing_to_bring_in() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        let after = desk.project.scenes()[0].0;
        desk.project.add_scene_after(after, "Written here");
        desk.project.save();
        let (title, offered) = desk.bring_in(&[REPLACE, OPEN_COPY]);
        assert_eq!(title, "This project is newer");
        // The copy can still be opened, to look at; it replaces nothing.
        assert_eq!(offered, [false, true]);
    });
}

#[test]
fn nothing_is_compared_while_something_here_is_unsaved() {
    let mut desk = Desk::new();
    desk.share();
    desk.save_state.bump_dirty();
    let (vm, copy) = (desk.vm.clone(), desk.copy());
    press(&mut desk.tree, move |c| vm.compare_with(c, copy.clone()));
    assert!(desk.vm.pending.borrow().is_empty());
}

#[test]
fn a_project_is_not_compared_with_itself() {
    let mut desk = Desk::new();
    let (vm, mine) = (desk.vm.clone(), desk.mine());
    press(&mut desk.tree, move |c| vm.compare_with(c, mine.clone()));
    assert!(desk.vm.pending.borrow().is_empty());
}

#[test]
fn a_project_that_changed_after_the_answer_is_not_replaced() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.write_on_the_copy("Written elsewhere");
        let (title, _) = desk.bring_in(&[REPLACE]);
        assert_eq!(title, "The copy is newer");
        // While the answer is on screen, the project's file changes: another
        // session saves it.
        let after = desk.project.scenes()[0].0;
        desk.project.add_scene_after(after, "Written meanwhile");
        desk.project.save();
        let mine = std::fs::read(desk.mine()).unwrap();

        desk.click(REPLACE);
        desk.finish();

        assert_eq!(std::fs::read(desk.mine()).unwrap(), mine);
        assert!(kept(desk.aside.path()).is_empty());
    });
}

/// A replacement that ends with nothing replaced, or fails, while the file that
/// was the project exists only as the copy kept of it: the writer is told where
/// that copy is.
#[test]
fn the_writer_is_told_where_the_only_copy_of_their_file_is_kept() {
    with_real_messages(|| {
        let kept = "/home/tav/backups/set-aside/Novel (set aside 2026-08-07 120000).skrib";
        let said = super::not_replaced(kept, super::CopyNow::Here).resolve_now();
        assert!(said.contains(kept), "{said}");
        assert!(said.starts_with("Nothing was replaced"), "{said}");
        // With nothing kept, there is nothing to name.
        assert_eq!(
            super::not_replaced("", super::CopyNow::Here).resolve_now(),
            "Nothing was replaced: one of the two files changed after they were compared. Bring the copy in again."
        );

        let error = format!(
            "{}: the cause",
            frontend::common::refusal_tags::with_path(
                frontend::copy_management::copies::KEPT_AT_TAG,
                kept
            )
        );
        let said = super::replace_failed(&error, super::CopyNow::Here).resolve_now();
        assert_eq!(
            said,
            format!(
                "The project could not be replaced, and its file is no longer the one it was. The file that was there before is kept at {kept}."
            )
        );
        let said = super::replace_failed("disk full", super::CopyNow::Here).resolve_now();
        assert_eq!(said, "The project could not be replaced: disk full");
    });
}

// ── Bringing two changed copies together ─────────────────────────────────────

/// From the answer to the merged project, through the dialog: nothing meets,
/// so there is nothing to decide and the review can be agreed to as it opens.
#[test]
fn copies_that_changed_apart_are_brought_together_once_the_writer_agrees() {
    with_real_messages(|| {
        let mut desk = Desk::each_added_a_scene();
        let (mine, copy) = (
            std::fs::read(desk.mine()).unwrap(),
            std::fs::read(desk.copy()).unwrap(),
        );
        let (mine_before, copy_state) = (state(&desk.mine()), state(&desk.copy()));

        desk.open_the_review();
        // Reading the plan and showing it wrote nothing.
        assert!(desk.vm.pending.borrow().is_empty());
        assert_eq!(std::fs::read(desk.mine()).unwrap(), mine);
        assert!(kept(desk.aside.path()).is_empty());
        assert!(
            desk.tree.find_by_label("Everything is decided.").is_some(),
            "the review says nothing is left to answer"
        );

        desk.click(APPLY);
        desk.finish();

        // The project holds both scenes, and is neither of the two files.
        let merged = skrib_format::read_bundle(&desk.mine()).unwrap();
        let titles: Vec<&str> = merged
            .binders
            .iter()
            .flat_map(|binder| &binder.items)
            .map(|row| row.item.title.as_str())
            .collect();
        assert!(titles.contains(&"Written here"), "{titles:?}");
        assert!(titles.contains(&"Written elsewhere"), "{titles:?}");
        assert_ne!(state(&desk.mine()), mine_before);
        assert_ne!(state(&desk.mine()), copy_state);
        // Both files from before are kept, byte for byte, and each is known
        // as a version of this project: Backups lists them under it.
        let kept = kept(desk.aside.path());
        assert_eq!(kept.len(), 2, "{kept:?}");
        let bytes: Vec<Vec<u8>> = kept.iter().map(|p| std::fs::read(p).unwrap()).collect();
        assert!(bytes.contains(&mine) && bytes.contains(&copy));
        for path in &kept {
            assert_eq!(
                crate::save::kept_copies::origin_of(path),
                Some(desk.mine()),
                "{path:?}"
            );
        }
        // The window shows the merged project: another Work than the one it
        // had.
        let works = frontend::commands::work_commands::get_all_work(&desk.project.app_ctx).unwrap();
        assert_eq!(works.len(), 1);
        assert_ne!(works[0].id, desk.project.work_id);
        // The copy itself is left as it was brought.
        assert_eq!(std::fs::read(desk.copy()).unwrap(), copy);
    });
}

/// A text both rewrote is a question with no answer chosen for the writer:
/// the review opens with one answer needed, and agreeing does nothing until it
/// is given.
#[test]
fn a_text_both_rewrote_is_not_merged_before_the_writer_answers() {
    with_real_messages(|| {
        let mut desk = Desk::both_rewrote_the_scene();
        let mine = std::fs::read(desk.mine()).unwrap();

        desk.open_the_review();
        assert!(
            desk.tree
                .find_by_label("1 answer is still needed.")
                .is_some(),
            "the review says how many answers remain"
        );
        desk.click(APPLY);
        assert!(desk.vm.pending.borrow().is_empty(), "nothing started");
        assert_eq!(std::fs::read(desk.mine()).unwrap(), mine);

        desk.click(KEEP_BOTH);
        desk.tree.layout(SizeProposal::exact(900.0, 700.0));
        assert!(desk.tree.find_by_label("Everything is decided.").is_some());
        desk.click(APPLY);
        desk.finish();

        let text = first_scene(&desk.mine());
        assert!(text.contains("Written here."), "{text}");
        assert!(text.contains("Written elsewhere."), "{text}");
        assert!(
            text.find("Written here.") < text.find("Written elsewhere."),
            "the copy's paragraphs come after the project's: {text}"
        );
        assert_eq!(kept(desk.aside.path()).len(), 2);
    });
}

/// An untitled scene has one name for the writer, the binder's: in the review, that of the
/// project they have before them; in the message at the end, that of the merged project
/// now open, where a scene the copy added before it gave it another number.
#[test]
fn an_untitled_scene_to_reread_is_named_as_the_binder_names_it() {
    use teksilo::widgets::{NotificationArchiveModel, ToastInstallOptions, ToastRegistry};
    with_real_messages(|| {
        let mut desk = Desk::new();
        let archive = Rc::new(NotificationArchiveModel::in_memory());
        let toasts = ToastRegistry::with_archive(
            ToastInstallOptions {
                archive: None,
                ..ToastInstallOptions::default()
            },
            archive.clone(),
        );
        desk.tree = crate::test_support::tree_with_toast_registry(&desk.project.app_ctx, &toasts);
        let shown_name = |desk: &Desk, uid: uuid::Uuid| {
            let work = frontend::commands::work_commands::get_all_work(&desk.project.app_ctx)
                .unwrap()
                .pop()
                .unwrap()
                .id;
            crate::models::NameContext::read(&desk.project.app_ctx, work).shown_name(uid)
        };
        let (_, uid) = desk.project.scenes()[0];
        assert_eq!(shown_name(&desk, uid).as_deref(), Some("Scene 1"));

        desk.share();
        let copy = desk.copy();
        let elsewhere = RealProject::opened(copy.into(), desk.away.take().unwrap());
        add_untitled_scene_before(&elsewhere, elsewhere.scenes()[0].0);
        rewrite_scene(&elsewhere, "Written elsewhere.");
        elsewhere.save();
        desk.away = Some(elsewhere.into_place().1);
        desk.rewrite_the_scene_here("Written here.");

        let session = desk.review();
        let key = session.review().conflicts()[0].key.clone();
        assert_eq!(
            session.review().row(&key).unwrap().label().resolve_now(),
            "Text: Scene 1"
        );
        desk.vm.answer_conflict(&session, &key, merge::Answer::Both);
        assert!(desk.bring_together(&session));
        desk.finish();

        assert_eq!(shown_name(&desk, uid).as_deref(), Some("Scene 2"));
        let bodies: Vec<String> = (0..archive.entries().len())
            .filter_map(|i| archive.entries().with_item(i, |e| format!("{:?}", e.body)))
            .collect();
        assert!(
            bodies.iter().any(|b| b.contains("Reread “Scene 2”")),
            "{bodies:?}"
        );
    });
}

/// The answer chosen on the question's own control is the one written.
#[test]
fn the_answer_chosen_in_the_review_is_the_one_written() {
    with_real_messages(|| {
        let mut desk = Desk::both_rewrote_the_scene();
        desk.open_the_review();
        desk.click("The copy's");
        desk.tree.layout(SizeProposal::exact(900.0, 700.0));
        assert!(desk.tree.find_by_label("Everything is decided.").is_some());
        desk.click(APPLY);
        desk.finish();

        let text = first_scene(&desk.mine());
        assert!(text.contains("Written elsewhere."), "{text}");
        assert!(!text.contains("Written here."), "{text}");
    });
}

/// A text opened from the review is read from the two files, with what the
/// answer in force leaves; changing the answer reads that again.
#[test]
fn a_text_is_read_side_by_side_with_what_each_answer_leaves() {
    let mut desk = Desk::both_rewrote_the_scene();
    let session = desk.review();
    let key = session.review().conflicts()[0].key.clone();
    assert_eq!(session.unanswered().get(), 1);
    assert!(session.can_keep_both().get());
    assert_eq!(session.selection(&key).get(), None);

    desk.vm.load_texts(&session, &key);
    assert_eq!(
        session.texts(&key).get().reading,
        merge_flow::Reading::Loading
    );
    desk.finish();
    let texts = session.texts(&key).get();
    assert_eq!(texts.reading, merge_flow::Reading::Ready);
    assert!(texts.mine.contains("Written here."));
    assert!(texts.other.contains("Written elsewhere."));
    assert!(texts.has_base && !texts.base.contains("Written"));
    assert_eq!(texts.merged, None, "nothing is decided, nothing is shown");

    desk.vm
        .answer_conflict(&session, &key, merge::Answer::Other);
    assert_eq!(session.unanswered().get(), 0);
    assert_eq!(
        session.selection(&key).get(),
        Some(merge_flow::segment_of(merge::Answer::Other))
    );
    desk.finish();
    let texts = session.texts(&key).get();
    assert_eq!(texts.merged.as_deref(), Some(texts.other.as_str()));

    // An answer changed twice before the first reading is back: the reading
    // asked for the answer since left is dropped.
    desk.vm.answer_conflict(&session, &key, merge::Answer::Mine);
    desk.vm.answer_conflict(&session, &key, merge::Answer::Both);
    assert_eq!(desk.vm.pending.borrow().len(), 2);
    let ops: Vec<(String, Option<merge::Answer>)> = desk
        .vm
        .pending
        .borrow()
        .iter()
        .map(|(id, pending)| match pending {
            Pending::Texts { choice, .. } => (id.clone(), *choice),
            _ => panic!("only texts are being read"),
        })
        .collect();
    for (op_id, choice) in ops {
        let completion = desk
            .project
            .app_ctx
            .long_operation_manager
            .lock()
            .unwrap()
            .completion_signal();
        assert!(completion.wait_for(&op_id, Some(std::time::Duration::from_secs(60))));
        let completed = Event {
            origin: Origin::LongOperation(LongOperationEvent::Completed),
            ids: vec![],
            data: Some(format!(r#"{{"id":"{op_id}"}}"#)),
        };
        let vm = desk.vm.clone();
        press(&mut desk.tree, move |c| {
            vm.on_long_op_completed(c, &completed)
        });
        let merged = session.texts(&key).get().merged.unwrap_or_default();
        if choice == Some(merge::Answer::Mine) {
            assert!(
                !merged.contains("Written here.") || merged.contains("Written elsewhere."),
                "the result for an answer since left is not shown: {merged}"
            );
        }
    }
    let texts = session.texts(&key).get();
    let merged = texts.merged.expect("the answer in force has a result");
    assert!(merged.contains("Written here.") && merged.contains("Written elsewhere."));

    // The answer given is the one written.
    assert!(desk.bring_together(&session));
    desk.finish();
    let text = first_scene(&desk.mine());
    assert!(text.contains("Written here.") && text.contains("Written elsewhere."));
}

/// The text opened from the review, through its dialog: it says the texts are
/// being read, then names the four versions, the result waiting for an answer.
#[test]
fn a_text_opens_over_the_review_and_waits_for_an_answer_to_show_a_result() {
    with_real_messages(|| {
        let mut desk = Desk::both_rewrote_the_scene();
        // The button is named after the text it opens.
        let row = desk.review().review().groups()[0].row.label().resolve_now();
        assert!(row.starts_with("Text"), "{row}");
        desk.open_the_review();
        desk.click(&format!("Compare the texts of {row}"));
        assert_eq!(desk.vm.pending.borrow().len(), 1, "the text is being read");
        let request = desk
            .tree
            .drain_pending_modal_requests()
            .pop()
            .expect("the text opens")
            .request;
        assert_eq!(request.title.as_deref(), Some(row.as_str()));
        let ModalContent::Deferred(builder) = request.content else {
            panic!("the text presents deferred content");
        };
        builder(&mut desk.tree);
        desk.tree.layout(SizeProposal::exact(900.0, 700.0));
        assert!(desk.tree.find_by_label("Reading the two texts…").is_some());

        desk.finish();
        desk.tree.layout(SizeProposal::exact(900.0, 700.0));
        assert!(desk.tree.find_by_label("Reading the two texts…").is_none());
        for label in [
            "This project",
            "The copy",
            "Before both changed it",
            "Choose an answer to see what will be kept",
        ] {
            assert!(desk.tree.find_by_label(label).is_some(), "{label}");
        }
    });
}

#[test]
fn a_text_the_two_files_do_not_hold_is_said_to_be_missing() {
    let mut desk = Desk::both_rewrote_the_scene();
    let session = desk.review();
    desk.vm.load_texts(&session, "text/nothing/SceneText");
    desk.finish();
    assert_eq!(
        session.texts("text/nothing/SceneText").get().reading,
        merge_flow::Reading::Missing
    );
}

#[test]
fn nothing_is_brought_together_with_a_question_left_open() {
    let mut desk = Desk::both_rewrote_the_scene();
    let mine = std::fs::read(desk.mine()).unwrap();
    let session = desk.review();
    assert!(!desk.bring_together(&session));
    assert!(desk.vm.pending.borrow().is_empty());
    assert_eq!(std::fs::read(desk.mine()).unwrap(), mine);
    assert!(kept(desk.aside.path()).is_empty());
}

/// The review stayed open while something was typed here: the merge is of two
/// files, and what is not in the project's file would be lost under it.
#[test]
fn nothing_is_brought_together_while_something_here_is_unsaved() {
    let mut desk = Desk::each_added_a_scene();
    let mine = std::fs::read(desk.mine()).unwrap();
    let session = desk.review();
    desk.save_state.bump_dirty();
    assert!(!desk.bring_together(&session));
    assert!(desk.vm.pending.borrow().is_empty());
    assert_eq!(std::fs::read(desk.mine()).unwrap(), mine);

    // Nor is a plan read of it.
    let (vm, mine_path, copy) = (desk.vm.clone(), desk.mine(), desk.copy());
    press(&mut desk.tree, move |c| {
        vm.begin_analyze(c, &mine_path, &copy)
    });
    assert!(desk.vm.pending.borrow().is_empty());
}

/// While the review is on screen the project's file changes: the plan the
/// writer answered is no longer the plan of the two files, and nothing is
/// written.
#[test]
fn a_project_that_changed_during_the_review_is_not_merged() {
    with_real_messages(|| {
        let mut desk = Desk::each_added_a_scene();
        let session = desk.review();
        let after = desk.project.scenes()[0].0;
        desk.project.add_scene_after(after, "Written meanwhile");
        desk.project.save();
        let mine = std::fs::read(desk.mine()).unwrap();

        assert!(desk.bring_together(&session));
        desk.finish();

        assert_eq!(std::fs::read(desk.mine()).unwrap(), mine);
        assert!(kept(desk.aside.path()).is_empty());
        // The window still shows the project it had.
        let works = frontend::commands::work_commands::get_all_work(&desk.project.app_ctx).unwrap();
        assert_eq!(works[0].id, desk.project.work_id);
    });
}

/// A merge that failed while the file that was the project exists only as the
/// copy kept of it: the writer is told where that copy is.
#[test]
fn a_failed_merge_says_where_the_file_that_was_the_project_is_kept() {
    with_real_messages(|| {
        let kept = "/home/tav/backups/set-aside/Novel (set aside 2026-08-07 120000).skrib";
        let error = format!(
            "{}: the cause",
            frontend::common::refusal_tags::with_path(
                frontend::copy_management::copies::KEPT_AT_TAG,
                kept
            )
        );
        assert_eq!(
            merge_flow::merge_failed(&error, super::CopyNow::Here).resolve_now(),
            format!(
                "The two could not be brought together, and the project's file is no longer the one it was. The file that was there before is kept at {kept}."
            )
        );
        assert_eq!(
            merge_flow::merge_failed("disk full", super::CopyNow::Here).resolve_now(),
            "The two could not be brought together: disk full"
        );
    });
}

/// A notice offers to bring another version together with the project while
/// the window holds something its file does not: what is here is saved into
/// the project first, and the two files are compared only then.
#[test]
fn a_notice_compares_only_once_what_is_here_is_in_the_project() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.rewrite_the_scene_on_the_copy("Written elsewhere.");
        desk.type_here("Typed and not saved.");
        assert_ne!(first_scene(&desk.mine()), "Typed and not saved.\n");

        desk.bring_in_once_saved(desk.copy());
        assert!(
            desk.vm.pending.borrow().is_empty(),
            "nothing is compared while the save runs"
        );
        assert!(desk.vm.waiting.borrow().is_some());

        desk.the_save_ends();
        assert!(desk.vm.waiting.borrow().is_none());
        assert_eq!(first_scene(&desk.mine()), "Typed and not saved.\n");
        assert!(!desk.save_state.is_unsaved());
        let (title, offered) = desk.the_answer(&[MERGE]);
        assert_eq!(title, "Both were changed");
        assert_eq!(offered, [true]);
    });
}

/// With nothing unsaved there is nothing to wait for.
#[test]
fn a_notice_compares_at_once_when_nothing_here_is_unsaved() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.rewrite_the_scene_on_the_copy("Written elsewhere.");
        desk.bring_in_once_saved(desk.copy());
        assert!(desk.vm.waiting.borrow().is_none());
        let (title, _) = desk.the_answer(&[]);
        assert_eq!(title, "The copy is newer");
    });
}

/// The save the comparison waits on is stopped: the project changed on disk
/// again. Nothing is compared, nothing is written over that file, and what was
/// typed is still held by the window, which says saving is stopped.
#[test]
fn a_notice_compares_nothing_when_the_save_before_it_is_stopped() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.rewrite_the_scene_on_the_copy("Written elsewhere.");
        desk.type_here("Typed and not saved.");
        // Another computer's save arrives under the session.
        let arrived = std::fs::read(desk.copy()).unwrap();
        std::fs::write(desk.mine(), &arrived).unwrap();

        desk.bring_in_once_saved(desk.copy());
        desk.the_save_ends();
        assert!(
            desk.vm.waiting.borrow().is_none(),
            "the request is forgotten"
        );
        assert!(desk.vm.pending.borrow().is_empty(), "nothing is compared");
        assert!(desk.save_state.is_held());
        assert!(desk.save_state.is_unsaved(), "what was typed is still here");
        assert_eq!(std::fs::read(desk.mine()).unwrap(), arrived);

        // And while saving is stopped with no answer on its way, asking again
        // starts nothing.
        desk.bring_in_once_saved(desk.copy());
        assert!(desk.vm.waiting.borrow().is_none());
        assert!(desk.vm.pending.borrow().is_empty());
    });
}

/// The project changed on disk under a session that had typed something, and
/// the writer chooses to bring the two together from the notice: this
/// session's version becomes the project's file, the version that was on disk
/// is kept whole beside the backups, and those two files are compared as two
/// that both changed. Brought together, the project holds what each wrote.
#[test]
fn the_version_found_on_disk_is_set_aside_and_brought_together_with_what_was_typed() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        let arrived = desk.another_computer_adds_a_scene("Written elsewhere");
        desk.type_here("Typed and not saved.");
        // The sync service brings the other computer's save under the session.
        std::fs::write(desk.mine(), &arrived).unwrap();
        // The autosave is stopped by it.
        let _ = desk.save_state.request_save();
        desk.the_save_ends_heard(true);
        let held = desk.save_state.held().get().expect("saving is stopped");
        assert!(crate::save::disk_changed_banner::offers_compare(&held));

        // The button: keep mine, with the other version set aside, then compare.
        let request = {
            let save_state = desk.save_state.clone();
            move || {
                let _ = save_state.request_save();
            }
        };
        let kept_at = crate::save::disk_changed_banner::answer_primary_into(
            &desk.save_state,
            &held,
            &request,
            desk.aside.path(),
        )
        .expect("the version on disk is set aside")
        .expect("there was one");
        assert_eq!(std::fs::read(&kept_at).unwrap(), arrived);
        desk.bring_in_once_saved(kept_at.to_string_lossy().into_owned());
        assert!(desk.vm.pending.borrow().is_empty());
        desk.the_save_ends_heard(true);

        assert!(!desk.save_state.is_held());
        assert_eq!(first_scene(&desk.mine()), "Typed and not saved.\n");
        assert_eq!(std::fs::read(&kept_at).unwrap(), arrived);
        let (title, offered) = desk.the_answer(&[REPLACE, MERGE]);
        assert_eq!(title, "Both were changed");
        assert_eq!(offered, [false, true]);

        // Brought together: nothing to decide, and both are in the project.
        let mine = desk.mine();
        let other = kept_at.to_string_lossy().into_owned();
        let session = desk.review_of(&mine, &other);
        assert!(session.review().conflicts().is_empty(), "nothing to decide");
        assert!(desk.bring_together(&session));
        desk.finish();
        assert_eq!(first_scene(&desk.mine()), "Typed and not saved.\n");
        let titles: Vec<String> = skrib_format::read_bundle(&desk.mine())
            .unwrap()
            .binders
            .iter()
            .flat_map(|binder| &binder.items)
            .map(|row| row.item.title.clone())
            .collect();
        assert!(
            titles.iter().any(|t| t == "Written elsewhere"),
            "{titles:?}"
        );
    });
}

// ── The two notices' "bring the two together": every way it can end ────────

/// A save is running when the writer asks, and they typed after it started:
/// that save does not hold what is here, so one more is asked for, and the
/// two files are compared once it has landed. The request is not lost.
#[test]
fn a_notice_waits_for_what_was_typed_while_a_save_ran() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.rewrite_the_scene_on_the_copy("Written elsewhere.");
        desk.type_here("Typed first.");
        // An autosave starts.
        assert!(desk.save_state.request_save().is_some());
        desk.type_here("Typed while it saved.");

        desk.bring_in_once_saved(desk.copy());
        assert!(desk.vm.waiting.borrow().is_some());
        desk.the_save_ends();
        assert!(
            desk.vm.waiting.borrow().is_some(),
            "the comparison waits for the save of what was typed since"
        );
        assert!(desk.vm.pending.borrow().is_empty());
        desk.the_save_ends();

        assert!(desk.vm.waiting.borrow().is_none());
        assert_eq!(first_scene(&desk.mine()), "Typed while it saved.\n");
        let (title, _) = desk.the_answer(&[]);
        assert_eq!(title, "Both were changed");
    });
}

/// The window opens another project while the save the comparison waits on
/// runs: the other version is not compared with the project now shown.
#[test]
fn a_notice_compares_nothing_once_the_window_shows_another_project() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.rewrite_the_scene_on_the_copy("Written elsewhere.");
        desk.type_here("Typed and not saved.");
        desk.bring_in_once_saved(desk.copy());
        assert!(desk.vm.waiting.borrow().is_some());

        desk.open_another_project_here();

        desk.the_save_ends();
        assert!(
            desk.vm.waiting.borrow().is_none(),
            "the request is forgotten"
        );
        assert!(desk.vm.pending.borrow().is_empty(), "nothing is compared");
    });
}

/// The save the comparison waits on fails: the request is forgotten, and
/// nothing is compared.
#[test]
fn a_notice_compares_nothing_when_the_save_before_it_fails() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.rewrite_the_scene_on_the_copy("Written elsewhere.");
        desk.type_here("Typed and not saved.");
        desk.project.make_unwritable();
        desk.bring_in_once_saved(desk.copy());
        assert!(desk.vm.waiting.borrow().is_some());

        let failed = crate::test_support::failed_save_event(&desk.project.app_ctx);
        let vm = desk.vm.clone();
        press(&mut desk.tree, move |c| vm.on_long_op_failed(c, &failed));
        assert!(
            desk.vm.waiting.borrow().is_none(),
            "the request is forgotten"
        );
        assert!(desk.vm.pending.borrow().is_empty(), "nothing is compared");
        assert!(desk.save_state.is_unsaved(), "what was typed is still here");
    });
}

/// From the notice about the version found on disk, the button keeps this
/// session's version over it, with the version on disk set aside, and
/// compares the two once the save has landed.
#[test]
fn the_disk_notice_brings_the_two_together_from_its_button() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        let arrived = desk.stopped_by_another_computer();
        desk.show_the_disk_notice();
        desk.click(BRING_FROM_DISK_NOTICE);

        let set_aside = kept(desk.aside.path());
        assert_eq!(set_aside.len(), 1);
        assert_eq!(std::fs::read(&set_aside[0]).unwrap(), arrived);
        assert!(desk.vm.waiting.borrow().is_some());
        desk.the_save_ends_heard(true);
        assert!(!desk.save_state.is_held());
        assert_eq!(first_scene(&desk.mine()), "Typed and not saved.\n");
        let (title, offered) = desk.the_answer(&[MERGE]);
        assert_eq!(title, "Both were changed");
        assert_eq!(offered, [true]);
    });
}

/// What would refuse the comparison is asked before this session's version
/// is kept over the one on disk: an editor that cannot hand its text over,
/// and Save As running. Refused, nothing was done: the version on disk is
/// not set aside, no save is asked for, and saving stays stopped.
#[test]
fn the_disk_notice_does_nothing_it_then_refuses() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.stopped_by_another_computer();
        desk.show_the_disk_notice();

        desk.flush_ok.set(false);
        desk.click(BRING_FROM_DISK_NOTICE);
        assert!(kept(desk.aside.path()).is_empty(), "nothing is set aside");
        assert!(desk.save_state.running_save_for_tests().is_none());
        assert!(desk.save_state.is_held());
        assert!(desk.vm.waiting.borrow().is_none());
        desk.flush_ok.set(true);

        // Save As, to a file of its own.
        let target = desk.away.as_ref().unwrap().path().join("Elsewhere.skrib");
        let save_as = desk.vm.save_as.clone();
        press(&mut desk.tree, move |c| {
            save_as.begin(c, target.to_string_lossy().into_owned(), false)
        });
        assert!(desk.vm.save_as.is_running());
        desk.click(BRING_FROM_DISK_NOTICE);
        assert!(kept(desk.aside.path()).is_empty(), "nothing is set aside");
        assert!(desk.save_state.running_save_for_tests().is_none());
        assert!(desk.save_state.is_held());
        assert!(desk.vm.waiting.borrow().is_none());
    });
}

/// A copy that is sound but called `project.skrib`, as the list of a folder project is:
/// the answer says to rename it, not that it could not be read as a project.
#[test]
fn a_copy_called_as_a_list_is_answered_with_what_to_do() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        let copy = std::path::PathBuf::from(desk.copy());
        let named = copy.with_file_name("project.skrib");
        std::fs::rename(&copy, &named).unwrap();
        // As the file dialog's answer is handed over.
        let picked = skrib_format::canonical_project_path(&named.to_string_lossy());
        let advice = tr!(one_file_named_as_list(
            path = named.to_string_lossy().into_owned(),
            example = "project-1.skrib".to_string()
        ))
        .resolve_now();
        let (_, shown) = desk.bring_in_from(picked, &[&advice]);
        assert_eq!(shown, [true], "{advice}");
    });
}

/// A place picked under the name of a folder project's list, where nothing is: the
/// copy and the Save As go beside it, each to the first name free there, and both
/// read. Under that name neither would open.
#[test]
fn a_file_picked_as_project_goes_beside_that_name() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        let at = desk.away.as_ref().unwrap().path().to_path_buf();
        let named = at.join("project.skrib").to_string_lossy().into_owned();
        let (vm, picked) = (desk.vm.clone(), named.clone());
        press(&mut desk.tree, move |c| vm.begin_share(c, picked.clone()));
        desk.finish();
        skrib_format::read_bundle(&at.join("project-1.skrib").to_string_lossy()).unwrap();

        let (save_as, picked) = (desk.vm.save_as.clone(), named.clone());
        press(&mut desk.tree, move |c| {
            save_as.begin(c, picked.clone(), false)
        });
        let second = at.join("project-2.skrib");
        let started = std::time::Instant::now();
        while !second.exists() && started.elapsed() < std::time::Duration::from_secs(60) {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        skrib_format::read_bundle(&second.to_string_lossy()).unwrap();
        assert!(!Path::new(&named).exists());
    });
}

/// The button pressed twice before the save it asked for has landed: the
/// version on disk is set aside once.
#[test]
fn a_second_press_sets_the_version_on_disk_aside_once() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        let arrived = desk.stopped_by_another_computer();
        desk.show_the_disk_notice();
        desk.click(BRING_FROM_DISK_NOTICE);
        desk.click(BRING_FROM_DISK_NOTICE);
        let set_aside = kept(desk.aside.path());
        assert_eq!(set_aside.len(), 1, "{set_aside:?}");
        assert_eq!(std::fs::read(&set_aside[0]).unwrap(), arrived);
    });
}

/// The notice about another version a sync service kept beside the project,
/// with a window holding something its file does not: what is here is saved
/// first, the other version is copied and compared with the project, and it
/// stays where it is.
#[test]
fn the_sync_notice_brings_the_other_version_together_once_what_is_here_is_saved() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.rewrite_the_scene_on_the_copy("Written elsewhere.");
        let sibling = desk.the_sync_service_keeps_the_copy_beside_the_project();
        desk.type_here("Typed and not saved.");
        desk.show_the_sync_notice(&sibling);
        desk.click(BRING_FROM_SYNC_NOTICE);

        assert!(desk.vm.waiting.borrow().is_some());
        assert_eq!(kept(desk.aside.path()).len(), 1, "a copy of it is read");
        desk.the_save_ends();
        assert_eq!(first_scene(&desk.mine()), "Typed and not saved.\n");
        let (title, _) = desk.the_answer(&[]);
        assert_eq!(title, "Both were changed");
        assert!(
            sibling.path.is_file(),
            "the other version stays where it is"
        );
    });
}

/// The same notice while saving is stopped and not answered: refused before
/// anything is copied.
#[test]
fn the_sync_notice_copies_nothing_while_saving_is_stopped() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        let sibling = desk.the_sync_service_keeps_the_copy_beside_the_project();
        desk.stopped_by_another_computer();
        desk.show_the_sync_notice(&sibling);
        desk.click(BRING_FROM_SYNC_NOTICE);
        assert!(kept(desk.aside.path()).is_empty(), "nothing is copied");
        assert!(desk.vm.waiting.borrow().is_none());
        assert!(desk.vm.pending.borrow().is_empty());
    });
}

const BRING_FROM_DISK_NOTICE: &str = "Bring the two together…";
const BRING_FROM_SYNC_NOTICE: &str = "Bring it together with this work…";

/// A comparison that ends after the window has opened another project is not
/// answered: the answer is about a project the window no longer shows.
#[test]
fn a_comparison_is_not_answered_once_the_window_shows_another_project() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.rewrite_the_scene_on_the_copy("Written elsewhere.");
        let (vm, copy) = (desk.vm.clone(), desk.copy());
        press(&mut desk.tree, move |c| vm.compare_with(c, copy.clone()));
        desk.open_another_project_here();
        desk.finish();
        assert!(
            desk.tree.drain_pending_modal_requests().is_empty(),
            "no answer is shown"
        );
    });
}

impl Desk {
    /// Open Work in this window: another project takes the place of the one
    /// it showed.
    fn open_another_project_here(&mut self) {
        use frontend::commands::{work_commands, work_management_commands};
        let other = RealProject::empty_novel();
        other.save();
        let (other_path, other_dir) = other.into_place();
        let before: Vec<u64> = work_commands::get_all_work(&self.project.app_ctx)
            .unwrap()
            .iter()
            .map(|w| w.id)
            .collect();
        work_management_commands::load_work(
            &self.project.app_ctx,
            &frontend::work_management::LoadWorkDto {
                media_root: String::new(),
                file_name: other_path.to_string_lossy().into_owned(),
            },
        )
        .expect("the other project opens");
        let opened = work_commands::get_all_work(&self.project.app_ctx)
            .unwrap()
            .into_iter()
            .map(|w| w.id)
            .find(|id| !before.contains(id))
            .expect("a Work for the project opened");
        self.project.ids.seed(&self.project.app_ctx, opened);
        assert_eq!(
            self.vm.project_path().as_deref(),
            Some(other_path.to_string_lossy().as_ref())
        );
        self.elsewhere.push(other_dir);
    }

    /// The copy written earlier (and changed elsewhere, if it was), put beside
    /// the project under the name a sync service gives the second of two
    /// versions it kept.
    fn the_sync_service_keeps_the_copy_beside_the_project(
        &mut self,
    ) -> crate::sync::siblings::Sibling {
        if !Path::new(&self.copy()).is_file() {
            self.share();
        }
        let path = self
            .project
            .path
            .with_file_name("Novel (conflicted copy).skrib");
        std::fs::copy(self.copy(), &path).unwrap();
        let digest = match skrib_format::disk_state::probe(&path) {
            Ok(skrib_format::disk_state::DiskState::File { digest, .. }) => digest,
            other => panic!("not a file: {other:?}"),
        };
        crate::sync::siblings::Sibling {
            name: "Novel (conflicted copy).skrib".to_string(),
            path,
            digest,
            modified: None,
        }
    }

    /// The notice about `sibling`, as a window builds it.
    fn show_the_sync_notice(&mut self, sibling: &crate::sync::siblings::Sibling) {
        let watch = crate::sync::SyncWatchViewModel::new(
            self.project.app_ctx.clone(),
            self.project.ids.clone(),
            crate::singles::SingleWork::new(self.project.app_ctx.clone()),
            crate::singles::SingleWorkInfo::new(self.project.app_ctx.clone()),
            self.save_state.clone(),
            Signal::new(false),
        );
        watch.siblings().set(vec![crate::sync::SiblingNotice {
            sibling: sibling.clone(),
            own_version: false,
        }]);
        let banner = crate::sync::SyncNoticesBanner::new(
            watch,
            self.project.ids.work_id.clone(),
            crate::copies::bring_together_action(self.vm.clone(), self.request_save()),
        )
        .setting_aside_in(self.aside.path());
        self.tree.add(banner);
        self.tree.layout(SizeProposal::exact(900.0, 600.0));
    }
}

/// A project folder that could not be replaced as a whole, with nothing done,
/// is said in the writer's language with the path the refusal names, for a
/// replacement and for bringing two together alike; no English sentence from
/// the backend is shown.
#[test]
fn a_folder_that_could_not_be_replaced_is_said_in_words() {
    use frontend::copy_management::copies::{
        BUSY_TAG, CANNOT_SWAP_TAG, IN_DOUBT_TAG, INSIDE_TAG, KEEP_FAILED_TAG,
        NOT_ON_THIS_COMPUTER_TAG,
    };
    with_real_messages(|| {
        let cases = [
            (
                NOT_ON_THIS_COMPUTER_TAG,
                "/home/tav/Novel.skrib",
                "not on this computer yet",
            ),
            (
                BUSY_TAG,
                "/home/tav/Novel",
                "being replaced by another window",
            ),
            (
                IN_DOUBT_TAG,
                "/home/tav/.~skrib-swap-Novel.json",
                "was interrupted",
            ),
            (
                CANNOT_SWAP_TAG,
                "/home/tav/Novel",
                "cannot be replaced as a whole",
            ),
            (
                INSIDE_TAG,
                "/home/tav/Novel/copy.skrib",
                "Move the copy out",
            ),
            (KEEP_FAILED_TAG, "/home/tav/Copy", "could not be kept whole"),
        ];
        for (tag, path, words) in cases {
            let error = format!(
                "{}: an English sentence from the backend",
                frontend::common::refusal_tags::with_path(tag, path)
            );
            for said in [
                super::replace_failed(&error, super::CopyNow::Here).resolve_now(),
                merge_flow::merge_failed(&error, super::CopyNow::Here).resolve_now(),
            ] {
                assert!(said.starts_with("Nothing was done"), "{said}");
                assert!(said.contains(path), "{said}");
                assert!(said.contains(words), "{said}");
                assert!(!said.contains("English sentence"), "{said}");
            }
        }
    });
}

/// What the window sent that cannot be acted on is said in words, never as the tag:
/// the writer did nothing wrong. A copy for another computer refused for the
/// project never saved is said in its own words, with no path after its tag.
#[test]
fn a_refused_request_never_shows_a_tag_to_the_writer() {
    use frontend::common::refusal_tags::with_path;
    use frontend::copy_management::copies::{
        NO_PLACE_TAG, NOT_AN_ANSWER_TAG, UNPAIRED_ANSWERS_TAG,
    };
    with_real_messages(|| {
        for error in [
            format!("{NO_PLACE_TAG}: no place was given to keep the two files"),
            format!("{UNPAIRED_ANSWERS_TAG}: an answer is missing its conflict"),
            format!(
                "{}: 'neither' is not an answer",
                with_path(NOT_AN_ANSWER_TAG, "item/1/title")
            ),
        ] {
            for said in [
                super::replace_failed(&error, super::CopyNow::Here).resolve_now(),
                merge_flow::merge_failed(&error, super::CopyNow::Here).resolve_now(),
            ] {
                assert!(said.starts_with("Nothing was done"), "{said}");
                assert!(!said.contains('['), "{said}");
            }
        }
        assert!(super::says(
            frontend::copy_management::COPY_NOT_SAVED_TAG,
            frontend::copy_management::COPY_NOT_SAVED_TAG
        ));
    });
}

/// A project folder kept beside the project, because the place versions are
/// kept is on another drive and it could not be copied there whole, is not
/// said to be in Backups: the notice names its path.
#[test]
fn a_folder_kept_beside_the_project_is_not_said_to_be_in_backups() {
    let backups = std::path::Path::new("/home/tav/.local/share/skribisto/set-aside");
    assert!(merge_flow::kept_in_backups(
        Some(backups),
        backups,
        "/home/tav/.local/share/skribisto/set-aside/Novel (set aside 2026-08-07 120000)"
    ));
    assert!(!merge_flow::kept_in_backups(
        Some(backups),
        backups,
        "/media/stick/Novel (set aside 2026-08-07 120000)"
    ));
    assert!(!merge_flow::kept_in_backups(
        None,
        backups,
        "/home/tav/.local/share/skribisto/set-aside/Novel.skrib"
    ));
    assert!(merge_flow::kept_in_backups(Some(backups), backups, ""));
}

// ── A copy another device sent, left while something still reads it ──────────

/// What is said under a notice when the copy it is about was left in the
/// exchange and went with it.
const LEFT_LINE: &str = "What the other device sent was left in the exchange dialog: it is no longer on this computer, so this cannot be tried again. Exchange again to receive it.";

/// The words a notice uses to send the writer back to a copy.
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

/// The copy of `desk`, as an exchange hands over what another device sent.
struct Came {
    /// Where the copy is, in the exchange's folder.
    path: String,
    /// The exchange's own hold on that folder, until the writer leaves the copy.
    exchange: Option<Rc<tempfile::TempDir>>,
}

impl Came {
    /// Hand the copy of `desk` to its comparison, from a folder the exchange
    /// keeps, and let the comparison start.
    fn handed_over(desk: &mut Desk) -> Self {
        let scratch = Rc::new(tempfile::tempdir().unwrap());
        let path = scratch.path().join("Novel (Laptop).skrib");
        std::fs::copy(desk.copy(), &path).unwrap();
        let path = path.to_string_lossy().into_owned();
        let (vm, incoming) = (desk.vm.clone(), path.clone());
        let request_save = desk.request_save();
        // Handed over once: the button pressed here stays in the tree, and must
        // not be one more holder of the folder.
        let guard = std::cell::Cell::new(Some(scratch.clone()));
        press(&mut desk.tree, move |c| {
            if let Some(guard) = guard.take() {
                vm.compare_received(
                    c,
                    incoming.clone(),
                    request_save.clone(),
                    guard,
                    Rc::new(|_, _| {}),
                )
            }
        });
        assert_eq!(desk.vm.pending.borrow().len(), 1, "the comparison runs");
        Self {
            path,
            exchange: Some(scratch),
        }
    }

    /// The writer leaves the copy in the exchange, which lets go of it.
    fn left(&mut self, desk: &Desk) {
        desk.vm.forget_received(&self.path);
        self.exchange.take();
    }

    fn is_there(&self) -> bool {
        Path::new(&self.path).exists()
    }
}

impl Desk {
    /// The comparison running ends, and its answer is shown: the box, built in
    /// the tree.
    fn answer_box(&mut self) -> teksilo::core::widget_id::WidgetId {
        self.finish();
        let request = self
            .tree
            .drain_pending_modal_requests()
            .pop()
            .expect("the comparison is answered")
            .request;
        let ModalContent::Deferred(builder) = request.content else {
            panic!("a MessageBox presents deferred content");
        };
        let built = builder(&mut self.tree);
        self.tree.layout(SizeProposal::exact(900.0, 600.0));
        built
    }

    /// Click `label` in the dialog `built`, which then goes, as a dialog goes
    /// once answered: what it held goes with it.
    fn answer_in(&mut self, built: teksilo::core::widget_id::WidgetId, label: &str) {
        self.click(label);
        self.tree.destroy_subtree_for_testing(built);
    }

    /// Wait for the one operation running, and tell the view-model it failed
    /// with `error`, as the backend's event does.
    fn fail(&mut self, error: &str) {
        let op_id = {
            let pending = self.vm.pending.borrow();
            assert_eq!(pending.len(), 1, "one operation is running");
            pending.keys().next().unwrap().clone()
        };
        let completion = self
            .project
            .app_ctx
            .long_operation_manager
            .lock()
            .unwrap()
            .completion_signal();
        assert!(
            completion.wait_for(&op_id, Some(std::time::Duration::from_secs(60))),
            "the operation never finished"
        );
        let failed = Event {
            origin: Origin::LongOperation(LongOperationEvent::Failed),
            ids: vec![],
            data: Some(serde_json::json!({ "id": op_id, "error": error }).to_string()),
        };
        let vm = self.vm.clone();
        press(&mut self.tree, move |c| vm.on_long_op_failed(c, &failed));
    }
}

/// An operation of the copies that reads what another device sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reads {
    Comparison,
    Replacement,
    Reading,
    Merge,
}

/// The writer leaves what another device sent while an operation still reads
/// it, and the operation then fails. Whichever operation it is, it held the
/// last of the copy: its notice says why nothing was done, in the wording that
/// names no next step, and under it that the copy is no longer on this
/// computer. With the copy not left, the same failure says what to do before
/// trying again, and the copy is there to try with.
#[test]
fn an_operation_that_fails_after_its_copy_was_left_says_it_is_gone() {
    use frontend::common::refusal_tags::with_path;
    use frontend::copy_management::copies::{BUSY_TAG, NOT_ON_THIS_COMPUTER_TAG};
    with_real_messages(|| {
        let busy = with_path(BUSY_TAG, "/home/tav/Novel");
        let not_here = with_path(NOT_ON_THIS_COMPUTER_TAG, "/home/tav/Novel");
        let cases = [
            (
                Reads::Comparison,
                "disk full",
                "The two could not be compared: disk full",
                "The two could not be compared: disk full",
            ),
            (
                Reads::Replacement,
                busy.as_str(),
                "Nothing was done: the project folder /home/tav/Novel is being replaced by another window or program right now. Try again in a moment.",
                "Nothing was done: the project folder /home/tav/Novel was being replaced by another window or program.",
            ),
            (
                Reads::Reading,
                not_here.as_str(),
                "Nothing was done: the project /home/tav/Novel is not on this computer yet; the service that syncs it keeps it elsewhere for now. Let it bring the project onto this computer, then try again.",
                "Nothing was done: the project /home/tav/Novel is not on this computer yet; the service that syncs it keeps it elsewhere for now.",
            ),
            (
                Reads::Merge,
                busy.as_str(),
                "Nothing was done: the project folder /home/tav/Novel is being replaced by another window or program right now. Try again in a moment.",
                "Nothing was done: the project folder /home/tav/Novel was being replaced by another window or program.",
            ),
        ];
        for (reads, error, here, gone) in cases {
            for leave in [true, false] {
                let case = format!("{reads:?}, left: {leave}");
                let mut desk = match reads {
                    Reads::Comparison | Reads::Replacement => {
                        let mut desk = Desk::new();
                        desk.share();
                        desk.write_on_the_copy("Written elsewhere");
                        desk
                    }
                    Reads::Reading | Reads::Merge => Desk::each_added_a_scene(),
                };
                let mut came = Came::handed_over(&mut desk);
                // Up to the operation that will fail, started as the writer
                // starts it: from the answer, and from the review.
                match reads {
                    Reads::Comparison => {}
                    Reads::Replacement => {
                        let answer = desk.answer_box();
                        desk.answer_in(answer, REPLACE);
                    }
                    Reads::Reading => {
                        let answer = desk.answer_box();
                        desk.answer_in(answer, MERGE);
                    }
                    Reads::Merge => {
                        let answer = desk.answer_box();
                        desk.answer_in(answer, MERGE);
                        let review = desk.answer_box();
                        desk.answer_in(review, APPLY);
                    }
                }
                assert_eq!(desk.vm.pending.borrow().len(), 1, "{case}: it runs");
                if leave {
                    came.left(&desk);
                }
                assert!(came.is_there(), "{case}: the operation still reads it");
                REFUSALS.with(|r| r.borrow_mut().clear());
                desk.fail(error);
                let recorded = REFUSALS.with(|r| r.borrow().clone());
                assert_eq!(recorded.len(), 1, "{case}: {recorded:?}");
                let title = |said: &str| format!("title: LocalizedString {{ resolved: {said:?} }}");
                if leave {
                    assert!(recorded[0].contains(&title(gone)), "{case}: {recorded:?}");
                    assert!(recorded[0].contains(LEFT_LINE), "{case}: {recorded:?}");
                    for step in NEXT_STEPS {
                        assert!(!gone.contains(step), "{case}: {gone:?} says {step:?}");
                    }
                    assert!(!came.is_there(), "{case}: gone, as said");
                } else {
                    assert!(recorded[0].contains(&title(here)), "{case}: {recorded:?}");
                    assert!(!recorded[0].contains(LEFT_LINE), "{case}: {recorded:?}");
                    assert!(came.is_there(), "{case}: there to try again with");
                }
            }
        }
    });
}

/// `reads`, started on a copy that came as the writer starts it (from the
/// answer, and from the review), and still running.
fn running(reads: Reads) -> (Desk, Came) {
    let mut desk = match reads {
        Reads::Comparison | Reads::Replacement => {
            let mut desk = Desk::new();
            desk.share();
            desk.write_on_the_copy("Written elsewhere");
            desk
        }
        Reads::Reading | Reads::Merge => Desk::each_added_a_scene(),
    };
    let came = Came::handed_over(&mut desk);
    match reads {
        Reads::Comparison => {}
        Reads::Replacement => {
            let answer = desk.answer_box();
            desk.answer_in(answer, REPLACE);
        }
        Reads::Reading => {
            let answer = desk.answer_box();
            desk.answer_in(answer, MERGE);
        }
        Reads::Merge => {
            let answer = desk.answer_box();
            desk.answer_in(answer, MERGE);
            let review = desk.answer_box();
            desk.answer_in(review, APPLY);
        }
    }
    assert_eq!(desk.vm.pending.borrow().len(), 1, "{reads:?}: it runs");
    (desk, came)
}

/// "The copy is no longer on this computer" is never said of a copy that is
/// kept on this computer. Every failure an operation of the copies can end
/// with, by its tag, for each operation, with the copy left in the exchange
/// and its file gone from where the exchange had it: the line is under the
/// notice, unless the failure says the copy that was brought in is kept aside
/// (a cancel after an earlier replacement was put right, which names where; a
/// merge that says where a file is kept, which keeps the copy brought in with
/// it). Under those, nothing says the copy is gone.
#[test]
fn a_copy_kept_on_this_computer_is_never_said_to_be_gone_from_it() {
    use frontend::common::refusal_tags::with_path;
    use frontend::copy_management::copies::{
        BUSY_TAG, CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG, CANCELLED_AFTER_RECOVERY_TAG,
        CANNOT_SWAP_TAG, IN_DOUBT_TAG, INCOMING_KEPT_AT_TAG, INSIDE_TAG, KEEP_FAILED_TAG,
        KEPT_AT_TAG, NO_PLACE_TAG, NOT_AN_ANSWER_TAG, NOT_ON_THIS_COMPUTER_TAG, NOT_WRITTEN_TAG,
        PROJECT_UNREADABLE_TAG, SCRATCH_FAILED_TAG, SET_ASIDE_FAILED_TAG, UNPAIRED_ANSWERS_TAG,
    };
    with_real_messages(|| {
        let kept = "/home/tav/backups/set-aside/Novel (Laptop) (set aside).skrib";
        let cancelled = format!(
            "Cancelled. Before it stopped, an earlier replacement of this project that had been interrupted was finished or undone, and stays so. The copy that was brought in is no longer where it was; it is kept at {kept}."
        );
        let not_merged = format!(
            "Nothing was brought together, and your project's file is as it was. The copy that was brought in is no longer where it was; it is kept at {kept}."
        );
        let tags = [
            CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG,
            INCOMING_KEPT_AT_TAG,
            CANCELLED_AFTER_RECOVERY_TAG,
            KEPT_AT_TAG,
            PROJECT_UNREADABLE_TAG,
            SET_ASIDE_FAILED_TAG,
            NOT_WRITTEN_TAG,
            SCRATCH_FAILED_TAG,
            NOT_ON_THIS_COMPUTER_TAG,
            BUSY_TAG,
            IN_DOUBT_TAG,
            CANNOT_SWAP_TAG,
            INSIDE_TAG,
            KEEP_FAILED_TAG,
            NO_PLACE_TAG,
            UNPAIRED_ANSWERS_TAG,
            NOT_AN_ANSWER_TAG,
        ];
        let title = |said: &str| format!("title: LocalizedString {{ resolved: {said:?} }}");
        let mut kept_here = 0;
        for reads in [
            Reads::Comparison,
            Reads::Replacement,
            Reads::Reading,
            Reads::Merge,
        ] {
            for tag in tags {
                let case = format!("{reads:?}, {tag}");
                let (mut desk, mut came) = running(reads);
                came.left(&desk);
                REFUSALS.with(|r| r.borrow_mut().clear());
                desk.fail(&format!("{}: the cause", with_path(tag, kept)));
                let recorded = REFUSALS.with(|r| r.borrow().clone());
                assert_eq!(recorded.len(), 1, "{case}: {recorded:?}");
                assert!(!came.is_there(), "{case}: its file went with the operation");
                // Where the copy that was brought in is, by what the backend
                // says of each tag (`copy_management::copies`, `merging`).
                let on_this_computer = tag == CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG
                    || tag == INCOMING_KEPT_AT_TAG
                    || (tag == KEPT_AT_TAG && reads == Reads::Merge);
                assert_eq!(
                    recorded[0].contains(LEFT_LINE),
                    !on_this_computer,
                    "{case}: {recorded:?}"
                );
                if tag == CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG {
                    assert!(
                        recorded[0].contains(&title(&cancelled)),
                        "{case}: {recorded:?}"
                    );
                }
                // A merge that replaced nothing says the project is as it was,
                // never that its file is no longer the one it was.
                if tag == INCOMING_KEPT_AT_TAG && reads == Reads::Merge {
                    assert!(
                        recorded[0].contains(&title(&not_merged)),
                        "{case}: {recorded:?}"
                    );
                    assert!(
                        !recorded[0].contains("no longer the one it was"),
                        "{case}: {recorded:?}"
                    );
                }
                // Whatever the table above says: a notice that names where the
                // copy brought in is kept does not say it is gone.
                if recorded[0].contains("The copy that was brought in") {
                    assert!(recorded[0].contains(kept), "{case}: {recorded:?}");
                    assert!(!recorded[0].contains(LEFT_LINE), "{case}: {recorded:?}");
                    assert!(
                        !recorded[0].contains("no longer on this computer"),
                        "{case}: {recorded:?}"
                    );
                    kept_here += 1;
                }
            }
        }
        // The cancel, by each of the four operations, and the merge that
        // replaced nothing.
        assert_eq!(kept_here, 5, "{kept_here}");
    });
}

/// A merge that ends with nothing brought together because the project's file
/// changed meanwhile says, in its result, where it kept the copy that was
/// brought in, when it kept it. The notice then names that place, and never
/// says the copy is no longer on this computer. With nothing kept of the
/// project's file, the copy was kept because it was no longer where it came
/// from, and that is said. With both kept, the copy is brought in again while
/// it is still where it came from, and both places are named once it is not.
/// With nothing kept, a copy left in the exchange is gone, and that is said.
/// The ending is given to the handler of a merge that wrote nothing, with
/// what the merge held of the copy's folder.
#[test]
fn a_merge_that_kept_the_copy_aside_says_where_and_does_not_say_it_is_gone() {
    use frontend::copy_management::CopyMergeResultDto;
    with_real_messages(|| {
        let mine_kept = "/home/tav/backups/set-aside/Novel (set aside).skrib";
        let copy_kept = "/home/tav/backups/set-aside/Novel (Laptop) (set aside).skrib";
        let changed = "Nothing was brought together: your project's file changed meanwhile.";
        let only_the_copy = format!(
            "{changed} The copy that was brought in is no longer where it was; it is kept at {copy_kept}."
        );
        // What the merge kept of the project's file and of the copy, whether
        // the writer left the copy, what is said, and whether "it is no longer
        // on this computer" stands under it.
        let cases = [
            ("", copy_kept, true, only_the_copy.clone(), false),
            ("", copy_kept, false, only_the_copy, false),
            (
                mine_kept,
                copy_kept,
                true,
                format!(
                    "{changed} The file that was there before is kept at {mine_kept}, and the copy that was brought in is kept at {copy_kept}."
                ),
                false,
            ),
            (
                mine_kept,
                copy_kept,
                false,
                format!(
                    "{changed} The file that was there before is kept at {mine_kept}. Bring the copy in again."
                ),
                false,
            ),
            ("", "", true, changed.to_string(), true),
            (
                "",
                "",
                false,
                format!("{changed} Bring the copy in again."),
                false,
            ),
        ];
        for (kept_mine, kept_other, leave, said, left_line) in cases {
            let case = format!("kept {kept_mine:?} and {kept_other:?}, left: {leave}");
            let mut desk = Desk::each_added_a_scene();
            let mut came = Came::handed_over(&mut desk);
            let answer = desk.answer_box();
            // What the merge holds of the folder, and nothing else: the answer
            // goes.
            let held: Guard = came.exchange.clone().unwrap();
            desk.tree.destroy_subtree_for_testing(answer);
            if leave {
                came.left(&desk);
            }
            assert!(came.is_there(), "{case}: the merge still holds it");
            let done = CopyMergeResultDto {
                outcome: CopyMergeOutcome::MineChanged,
                mine_aside_path: kept_mine.to_string(),
                other_aside_path: kept_other.to_string(),
                ..Default::default()
            };
            let tracked = TrackedOp::start(&desk.project.ids, "merge".to_string());
            let (vm, mine, other) = (desk.vm.clone(), desk.mine(), came.path.clone());
            let held = std::cell::Cell::new(Some(held));
            REFUSALS.with(|r| r.borrow_mut().clear());
            press(&mut desk.tree, move |c| {
                if let Some(held) = held.take() {
                    vm.not_merged(c, &tracked, &done, &mine, &other, Some(held))
                }
            });
            let recorded = REFUSALS.with(|r| r.borrow().clone());
            assert_eq!(recorded.len(), 1, "{case}: {recorded:?}");
            assert_eq!(came.is_there(), !leave, "{case}");
            let title = format!("title: LocalizedString {{ resolved: {said:?} }}");
            assert!(recorded[0].contains(&title), "{case}: {recorded:?}");
            assert_eq!(
                recorded[0].contains(LEFT_LINE),
                left_line,
                "{case}: {recorded:?}"
            );
        }
    });
}

/// What a reading or a merge finds once it has run, which makes it end with
/// nothing done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Finds {
    /// The reading: the project now holds all the copy does.
    NothingToMerge,
    /// The reading: the copy is now one a newer version wrote.
    ReadingNeedsNewer,
    /// The merge: the copy is now one a newer version wrote.
    MergeNeedsNewer,
}

/// The copy that came is read, or brought together, and the operation ends on
/// its own with nothing done: not a failure, an ending that says why. Started
/// from the real answer and the real review, with the copy left in the
/// exchange meanwhile, the ending held the last of it: its notice names no next
/// step and says the copy is no longer on this computer. With the copy not
/// left, the same ending names its next step, and the copy is there.
#[test]
fn an_operation_that_ends_with_nothing_done_after_its_copy_was_left_says_it_is_gone() {
    with_real_messages(|| {
        let cases = [
            (
                Finds::NothingToMerge,
                "The two no longer differ that way: one of them now holds everything the other does. Bring the copy in again.",
                "The two no longer differ that way: one of them now holds everything the other does.",
            ),
            (
                Finds::ReadingNeedsNewer,
                "Novel (Laptop).skrib was written by a newer version of Skribisto. Update Skribisto on this computer, then bring the copy in again.",
                "Novel (Laptop).skrib was written by a newer version of Skribisto than the one on this computer.",
            ),
            (
                Finds::MergeNeedsNewer,
                "Nothing was written: Novel (Laptop).skrib was written by a newer version of Skribisto. Update Skribisto on this computer, then bring the copy in again.",
                "Nothing was written: Novel (Laptop).skrib was written by a newer version of Skribisto than the one on this computer.",
            ),
        ];
        for (finds, here, gone) in cases {
            for leave in [true, false] {
                let case = format!("{finds:?}, left: {leave}");
                let mut desk = Desk::each_added_a_scene();
                let mut came = Came::handed_over(&mut desk);
                let answer = desk.answer_box();
                // What the operation will find, put there before it starts.
                let newer = |came: &Came| {
                    let as_it_came = tempfile::tempdir().unwrap();
                    let whole = as_it_came.path().join("came.skrib");
                    std::fs::copy(&came.path, &whole).unwrap();
                    crate::test_support::later_version_at(&whole, Path::new(&came.path));
                };
                match finds {
                    Finds::NothingToMerge => {
                        // The copy's own work reaches the project by another
                        // way: its file becomes the project's file.
                        std::fs::copy(&came.path, desk.mine()).unwrap();
                        desk.answer_in(answer, MERGE);
                    }
                    Finds::ReadingNeedsNewer => {
                        newer(&came);
                        desk.answer_in(answer, MERGE);
                    }
                    Finds::MergeNeedsNewer => {
                        desk.answer_in(answer, MERGE);
                        let review = desk.answer_box();
                        newer(&came);
                        desk.answer_in(review, APPLY);
                    }
                }
                assert_eq!(desk.vm.pending.borrow().len(), 1, "{case}: it runs");
                if leave {
                    came.left(&desk);
                }
                assert!(came.is_there(), "{case}: the operation still reads it");
                let mine = state(&desk.mine());
                REFUSALS.with(|r| r.borrow_mut().clear());
                desk.finish();
                assert!(
                    desk.tree.drain_pending_modal_requests().is_empty(),
                    "{case}: nothing more is asked"
                );
                assert_eq!(state(&desk.mine()), mine, "{case}: nothing written");
                let recorded = REFUSALS.with(|r| r.borrow().clone());
                assert_eq!(recorded.len(), 1, "{case}: {recorded:?}");
                let title = |said: &str| format!("title: LocalizedString {{ resolved: {said:?} }}");
                if leave {
                    assert!(recorded[0].contains(&title(gone)), "{case}: {recorded:?}");
                    assert!(recorded[0].contains(LEFT_LINE), "{case}: {recorded:?}");
                    for step in NEXT_STEPS {
                        assert!(!gone.contains(step), "{case}: {gone:?} says {step:?}");
                    }
                    assert!(!came.is_there(), "{case}: gone, as said");
                } else {
                    assert!(recorded[0].contains(&title(here)), "{case}: {recorded:?}");
                    assert!(!recorded[0].contains(LEFT_LINE), "{case}: {recorded:?}");
                    assert!(came.is_there(), "{case}: there to bring in again");
                }
            }
        }
    });
}

/// A copy that came is still held by something else when an operation on it
/// ends with nothing written (here the exchange, which the writer did not
/// leave it in, then an answer still on screen): it is not said to be gone,
/// because it is not.
#[test]
fn a_copy_something_else_still_holds_is_not_said_to_be_gone() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.write_on_the_copy("Written elsewhere");
        let mut came = Came::handed_over(&mut desk);
        let answer = desk.answer_box();
        // A second comparison of the same copy, while the first answer is on
        // screen; the writer then leaves the copy, and the comparison fails.
        let (vm, incoming) = (desk.vm.clone(), came.path.clone());
        press(&mut desk.tree, move |c| {
            vm.compare_with(c, incoming.clone())
        });
        came.left(&desk);
        REFUSALS.with(|r| r.borrow_mut().clear());
        desk.fail("disk full");
        let recorded = REFUSALS.with(|r| r.borrow().join("\n"));
        assert!(
            recorded.contains("The two could not be compared: disk full"),
            "{recorded}"
        );
        assert!(!recorded.contains(LEFT_LINE), "{recorded}");
        assert!(came.is_there(), "the answer on screen still holds it");
        desk.tree.destroy_subtree_for_testing(answer);
        assert!(!came.is_there(), "it went with the answer");
    });
}

/// A copy the exchange let go because it was used (here, kept as a project of
/// its own while a replacement of it still ran) was not left: when the
/// replacement then fails, its notice does not say the copy was left in the
/// exchange.
#[test]
fn a_copy_that_was_used_is_not_said_to_have_been_left() {
    with_real_messages(|| {
        let mut desk = Desk::new();
        desk.share();
        desk.write_on_the_copy("Written elsewhere");
        let mut came = Came::handed_over(&mut desk);
        let answer = desk.answer_box();
        desk.answer_in(answer, REPLACE);
        // Used meanwhile: the exchange hears of it and lets go, as it does.
        let (vm, path) = (desk.vm.clone(), came.path.clone());
        press(&mut desk.tree, move |c| {
            vm.tell_received(c, &path, ReceivedNews::Used)
        });
        came.left(&desk);
        REFUSALS.with(|r| r.borrow_mut().clear());
        desk.fail("disk full");
        let recorded = REFUSALS.with(|r| r.borrow().join("\n"));
        assert!(
            recorded.contains("The project could not be replaced: disk full"),
            "{recorded}"
        );
        assert!(!recorded.contains(LEFT_LINE), "{recorded}");
    });
}

/// Every sentence that can stand over "the copy is no longer on this computer"
/// names no next step: the one left is said under it. Each differs from the
/// sentence said while the copy is still there, wherever that one names a step.
#[test]
fn no_sentence_about_a_copy_that_is_gone_sends_the_writer_back_to_it() {
    use frontend::common::refusal_tags::with_path;
    use frontend::copy_management::copies::{
        BUSY_TAG, CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG, CANCELLED_AFTER_RECOVERY_TAG,
        CANNOT_SWAP_TAG, IN_DOUBT_TAG, INCOMING_KEPT_AT_TAG, INSIDE_TAG, KEEP_FAILED_TAG,
        KEPT_AT_TAG, NO_PLACE_TAG, NOT_ON_THIS_COMPUTER_TAG, NOT_WRITTEN_TAG,
        PROJECT_UNREADABLE_TAG, SCRATCH_FAILED_TAG,
    };
    use frontend::copy_management::{CopyMergeAnalysis, CopyMergeResultDto};
    with_real_messages(|| {
        let path = "/home/tav/Novel";
        // Each sentence, as a function of where the copy stands.
        type Said = Box<dyn Fn(CopyNow) -> LocalizedString>;
        let mut sentences: Vec<(String, Said)> = Vec::new();
        for step in [
            ReplaceStep::OtherWindows,
            ReplaceStep::SaveRunning,
            ReplaceStep::FlushFailed,
            ReplaceStep::Unsaved,
        ] {
            sentences.push((
                format!("{step:?}"),
                Box::new(move |now| gate_said(step, now).expect("worded").1),
            ));
        }
        assert!(gate_said(ReplaceStep::Go, CopyNow::Gone).is_none());
        for why in [
            KeepFailed::Changed,
            KeepFailed::Open,
            KeepFailed::OntoFolder,
            KeepFailed::Io("disk full".to_string()),
        ] {
            sentences.push((
                format!("{why:?}"),
                Box::new(move |now| not_kept(&why, path, now)),
            ));
        }
        sentences.push((
            "onto the name of a list".into(),
            Box::new(|now| not_kept(&KeepFailed::OntoFolder, "/home/tav/project.skrib", now)),
        ));
        sentences.push(("folder not whole".into(), Box::new(folder_not_whole)));
        for kept in ["", "/home/tav/set-aside/Novel.skrib"] {
            sentences.push((
                format!("not replaced, kept {kept:?}"),
                Box::new(move |now| not_replaced(kept, now)),
            ));
        }
        for tag in [
            NOT_ON_THIS_COMPUTER_TAG,
            BUSY_TAG,
            IN_DOUBT_TAG,
            CANNOT_SWAP_TAG,
            INSIDE_TAG,
            KEEP_FAILED_TAG,
            NO_PLACE_TAG,
            // These name no next step about the copy, and have one wording.
            // (The set-aside failure is one more, left out for its last word:
            // "could not be kept in … first" is no step, and "first" is how the
            // steps of this list are told apart.)
            // Whether "the copy is no longer on this computer" may stand under
            // each is another rule, kept by
            // `a_copy_kept_on_this_computer_is_never_said_to_be_gone_from_it`.
            CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG,
            CANCELLED_AFTER_RECOVERY_TAG,
            KEPT_AT_TAG,
            INCOMING_KEPT_AT_TAG,
            PROJECT_UNREADABLE_TAG,
            NOT_WRITTEN_TAG,
            SCRATCH_FAILED_TAG,
        ] {
            let error = format!("{}: the cause", with_path(tag, path));
            let failed = error.clone();
            sentences.push((
                format!("replace failed {tag}"),
                Box::new(move |now| replace_failed(&failed, now)),
            ));
            sentences.push((
                format!("merge failed {tag}"),
                Box::new(move |now| merge_flow::merge_failed(&error, now)),
            ));
        }
        for outcome in [
            CopyMergeAnalysis::NothingToMerge,
            CopyMergeAnalysis::OtherUnreadable,
            CopyMergeAnalysis::OtherNeedsNewerVersion,
            CopyMergeAnalysis::DifferentProject,
            CopyMergeAnalysis::MineFolderNotWhole,
        ] {
            sentences.push((
                format!("{outcome:?}"),
                Box::new(move |now| {
                    merge::analysis_refusal(&outcome, "Novel (Laptop).skrib", now).expect("worded")
                }),
            ));
        }
        // A plan that changed keeps the copy with its offer to look again: it is
        // never said over a copy that is gone, and is not listed here.
        // (A merge that also kept the copy brought in has sentences of its own,
        // read in `a_merge_that_kept_the_copy_aside_says_where_and_does_not_say_it_is_gone`.)
        for (outcome, kept) in [
            (CopyMergeOutcome::Unanswered, ""),
            (CopyMergeOutcome::MineChanged, ""),
            (
                CopyMergeOutcome::MineChanged,
                "/home/tav/set-aside/Novel.skrib",
            ),
            (CopyMergeOutcome::OtherUnreadable, ""),
            (CopyMergeOutcome::OtherNeedsNewerVersion, ""),
            (CopyMergeOutcome::DifferentProject, ""),
            (CopyMergeOutcome::TargetFolderNotWhole, ""),
            (CopyMergeOutcome::TargetMissing, ""),
        ] {
            let done = CopyMergeResultDto {
                outcome: outcome.clone(),
                mine_aside_path: kept.to_string(),
                ..Default::default()
            };
            sentences.push((
                format!("{outcome:?}, kept {kept:?}"),
                Box::new(move |now| {
                    merge::not_merged(&done, "Novel (Laptop).skrib", now).expect("worded")
                }),
            ));
        }
        let mut twins = 0;
        for (name, said) in &sentences {
            let (here, gone) = (
                said(CopyNow::Here).resolve_now(),
                said(CopyNow::Gone).resolve_now(),
            );
            assert!(!gone.starts_with("copies-"), "{name}: {gone}");
            for step in NEXT_STEPS {
                assert!(!gone.contains(step), "{name}: {gone:?} says {step:?}");
            }
            if NEXT_STEPS.iter().any(|step| here.contains(step)) {
                assert_ne!(here, gone, "{name}");
                twins += 1;
            } else {
                assert_eq!(here, gone, "{name}: one wording is enough");
            }
        }
        // The other-windows, save-running and unsaved gates; four ways a keep
        // is refused; the folder not whole; two replacements that moved; five
        // folder refusals and the refused request, for a replacement and for a
        // merge; two readings; four merges that wrote nothing.
        assert_eq!(twins, 3 + 4 + 1 + 2 + 2 * 6 + 3 + 4, "{twins}");
    });
}

/// In every language, a sentence said over "the copy is no longer on this
/// computer" is there, is not the sentence it stands in for, and is shorter
/// than it: the step that sentence names is what was taken out. (One is a
/// sentence of its own, and is only asked to differ.)
#[test]
fn every_language_words_a_copy_that_is_gone_without_its_next_step() {
    let pairs = [
        ("disk-reopen-other-windows", "copies-other-windows-gone"),
        ("disk-reopen-save-running", "copies-save-running-gone"),
        ("copies-save-first", "copies-save-first-gone"),
        (
            "copies-keep-received-open",
            "copies-keep-received-open-gone",
        ),
        ("copies-share-onto-folder", "copies-share-onto-folder-gone"),
        (
            "copies-keep-received-changed",
            "copies-keep-received-changed-gone",
        ),
        ("copies-folder-not-whole", "copies-folder-not-whole-gone"),
        ("copies-replace-moved", "copies-replace-moved-gone"),
        (
            "copies-replace-moved-kept",
            "copies-replace-moved-kept-gone",
        ),
        ("copies-merge-nothing", "copies-merge-nothing-gone"),
        (
            "copies-newer-version-text",
            "copies-newer-version-text-gone",
        ),
        (
            "copies-merge-other-newer-version",
            "copies-merge-other-newer-version-gone",
        ),
        (
            "copies-merge-mine-changed",
            "copies-merge-mine-changed-gone",
        ),
        (
            "copies-merge-mine-changed-kept",
            "copies-merge-mine-changed-kept-gone",
        ),
        ("copies-folder-busy", "copies-folder-busy-gone"),
        ("copies-folder-in-doubt", "copies-folder-in-doubt-gone"),
        (
            "copies-folder-cannot-swap",
            "copies-folder-cannot-swap-gone",
        ),
        (
            "copies-folder-copy-inside",
            "copies-folder-copy-inside-gone",
        ),
        ("copies-folder-not-here", "copies-folder-not-here-gone"),
        ("copies-request-refused", "copies-request-refused-gone"),
    ];
    let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
    let mut seen = 0;
    for entry in std::fs::read_dir(&locales).unwrap() {
        let locale = entry.unwrap().path();
        let file = locale.join("main.ftl");
        if !file.is_file() {
            continue;
        }
        seen += 1;
        let text = std::fs::read_to_string(&file).unwrap();
        let value = |key: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(&format!("{key} = ")))
                .unwrap_or_else(|| panic!("{}: no {key}", file.display()))
                .to_string()
        };
        for (base, gone) in pairs {
            let (base_said, gone_said) = (value(base), value(gone));
            assert_ne!(base_said, gone_said, "{}: {gone}", file.display());
            // `copies-save-first` is an instruction from its first word: its
            // sentence for a copy that is gone is written anew, not cut from it.
            if base != "copies-save-first" {
                assert!(
                    gone_said.chars().count() < base_said.chars().count(),
                    "{}: {gone} is not shorter than {base}",
                    file.display()
                );
            }
        }
        assert!(!value("copies-received-left").is_empty());
    }
    assert_eq!(seen, 24, "every language");
}
