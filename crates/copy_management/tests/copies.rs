// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The three use cases end to end, through their controllers: a copy written
//! from an open project, two files compared, one put in place of the other.
//!
//! A `Desk` is one computer: its own store, on the project at a path. A copy carried to another computer is a file opened by a
//! second `Desk`.

use common::database::db_context::DbContext;
use common::entities::ContentRole;
use common::event::EventHub;
use common::long_operation::{LongOperationManager, OperationError, OperationStatus};
use copy_management::copy_management_controller as copies;
use copy_management::{
    CompareCopiesDto, CopyBaseKind, CopyComparisonDto, CopyRelation, ReplaceWithCopyDto,
    ReplaceWithCopyOutcome, ReplaceWithCopyResultDto, SharedCopyDto, WriteSharedCopyDto,
};
use skrib_format::disk_state::{DiskState, probe};
use skrib_format::{self as skrib, SkribShape, lineage};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use work_management::work_management_controller as works;
use work_management::{LoadWorkDto, NewWorkDto, NewWorkTemplate, SaveWorkDto, disk_baseline};

/// Wait for the long operation `id`, and say how it ended.
fn finished(mgr: &LongOperationManager, id: &str) -> Result<(), String> {
    assert!(
        mgr.wait_for_operation(id, Some(Duration::from_secs(120))),
        "the operation did not finish"
    );
    match mgr.get_operation_status(id) {
        Some(OperationStatus::Completed) => Ok(()),
        Some(OperationStatus::Failed(e)) => Err(e),
        other => panic!("the operation ended as {other:?}"),
    }
}

fn s(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

fn digest_of(path: &Path) -> String {
    match probe(path).unwrap() {
        DiskState::File { digest, .. } => digest,
        other => panic!("{} is {other:?}", path.display()),
    }
}

fn state_at(path: &Path) -> String {
    lineage::state_fingerprint(&skrib::read_bundle(&s(path)).unwrap())
}

fn record_at(path: &Path) -> lineage::Record {
    skrib::read_bundle(&s(path))
        .unwrap()
        .lineage
        .record
        .expect("the file has a record")
}

struct Desk {
    db: DbContext,
    hub: Arc<EventHub>,
    path: PathBuf,
}

impl Desk {
    fn with(path: &Path) -> Self {
        Desk {
            db: DbContext::new().unwrap(),
            hub: Arc::new(EventHub::new()),
            path: path.to_path_buf(),
        }
    }

    /// A new project at `path`, saved once.
    fn create(path: &Path, is_folder: bool) -> Self {
        let desk = Desk::with(path);
        works::new_work(
            &desk.db,
            &desk.hub,
            &NewWorkDto {
                goal_unit: Default::default(),
                file_name: s(path),
                title: String::new(),
                is_folder,
                template_kind: NewWorkTemplate::Novel,
                labels: [
                    "Manuscript",
                    "Notes",
                    "Research",
                    "Notebook",
                    "",
                    "",
                    "Note",
                    "Front matter",
                    "Back matter",
                    "Characters",
                    "Places",
                ]
                .iter()
                .map(|l| l.to_string())
                .collect(),
                language: vec!["en-US".to_string()],
                author_name: String::new(),
                chapter_scene_mode: false,
                paratext_front: Vec::new(),
                paratext_back: Vec::new(),
                status_names: Vec::new(),
                status_ladder: Default::default(),
            },
        )
        .expect("new_work");
        desk.save();
        desk
    }

    /// Open the project at `path`.
    fn open(path: &Path) -> Self {
        let desk = Desk::with(path);
        works::load_work(
            &desk.db,
            &desk.hub,
            &LoadWorkDto {
                media_root: String::new(),
                file_name: s(path),
            },
        )
        .expect("load_work");
        desk
    }

    fn work_id(&self) -> u64 {
        *self
            .db
            .get_store()
            .works
            .read()
            .unwrap()
            .keys()
            .next()
            .expect("a work is open")
    }

    fn save(&self) {
        let mut mgr = LongOperationManager::new();
        let id = works::save_work(
            &self.db,
            &self.hub,
            &mut mgr,
            &SaveWorkDto {
                media_root: String::new(),
                work_id: self.work_id(),
                file_name: String::new(),
                replace: String::new(),
                without_history: false,
            },
        )
        .unwrap();
        finished(&mgr, &id).expect("save");
        let saved = works::get_save_work_result(&mgr, &id).unwrap().unwrap();
        assert_eq!(saved.outcome, disk_baseline::OUTCOME_SAVED);
    }

    /// Rewrite the `nth` scene text of the project, in the store.
    fn write_scene(&self, nth: usize, text: &str) {
        let store = self.db.get_store();
        let mut contents = store.contents.write().unwrap();
        let mut scenes: Vec<_> = contents
            .iter()
            .filter(|(_, c)| c.role == ContentRole::SceneText)
            .map(|(id, _)| *id)
            .collect();
        scenes.sort();
        let id = scenes[nth];
        let mut c = contents.get(&id).cloned().unwrap();
        c.data = format!("{text}\n");
        contents.insert(id, c);
    }

    fn try_share(&self, to: &Path, label: &str, replace: &str) -> Result<SharedCopyDto, String> {
        let mut mgr = LongOperationManager::new();
        let id = copies::write_shared_copy(
            &self.db,
            &self.hub,
            &mut mgr,
            &WriteSharedCopyDto {
                work_id: self.work_id(),
                file_name: s(to),
                replace: replace.to_string(),
                media_root: String::new(),
                label: label.to_string(),
            },
        )
        .unwrap();
        finished(&mgr, &id)?;
        Ok(copies::get_write_shared_copy_result(&mgr, &id)
            .unwrap()
            .unwrap())
    }

    /// Write a copy of the open project at `to`, for another computer.
    fn share(&self, to: &Path) -> SharedCopyDto {
        self.try_share(to, "the laptop", "").expect("the copy")
    }
}

fn compare(desk: &Desk, mine: &Path, other: &Path) -> CopyComparisonDto {
    let mut mgr = LongOperationManager::new();
    let id = copies::compare_copies(
        &desk.db,
        &desk.hub,
        &mut mgr,
        &CompareCopiesDto {
            mine_path: s(mine),
            other_path: s(other),
        },
    )
    .unwrap();
    finished(&mgr, &id).expect("compare");
    copies::get_compare_copies_result(&mgr, &id)
        .unwrap()
        .unwrap()
}

/// The replacement a comparison leads to, with nothing changed in between.
fn replacement(
    seen: &CopyComparisonDto,
    target: &Path,
    incoming: &Path,
    aside: &Path,
) -> ReplaceWithCopyDto {
    ReplaceWithCopyDto {
        target_path: s(target),
        incoming_path: s(incoming),
        mine_fp: seen.mine_fp.clone(),
        other_fp: seen.other_fp.clone(),
        aside_dir: s(aside),
        replace: String::new(),
    }
}

fn try_replace(desk: &Desk, dto: &ReplaceWithCopyDto) -> Result<ReplaceWithCopyResultDto, String> {
    let mut mgr = LongOperationManager::new();
    let id = copies::replace_with_copy(&desk.db, &desk.hub, &mut mgr, dto).unwrap();
    finished(&mgr, &id)?;
    Ok(copies::get_replace_with_copy_result(&mgr, &id)
        .unwrap()
        .unwrap())
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    match std::fs::read_dir(dir) {
        Ok(entries) => entries.map(|e| e.unwrap().path()).collect(),
        Err(_) => Vec::new(),
    }
}

/// A project on one computer and a copy of it opened on another, each on its
/// own file, with the folder holding both.
fn two_computers() -> (tempfile::TempDir, Desk, Desk) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("here")).unwrap();
    std::fs::create_dir_all(dir.path().join("there")).unwrap();
    let here = Desk::create(&dir.path().join("here").join("Novel.skrib"), false);
    let copy = dir.path().join("there").join("Novel.skrib");
    here.share(&copy);
    let there = Desk::open(&copy);
    (dir, here, there)
}

// ── write_shared_copy ───────────────────────────────────────────────────────

#[test]
fn a_copy_just_written_is_the_same_state_marked_as_existing_elsewhere() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    let before = state_at(&here.path);
    let copy = dir.path().join("for the laptop.skrib");

    let written = here.share(&copy);
    assert_eq!(written.output_path, s(&copy));
    assert_eq!(written.fingerprint, state_at(&copy));
    assert_eq!(
        state_at(&here.path),
        before,
        "the project's own file holds the state it held"
    );
    // The project's own record says the state went out, and as what.
    let own = record_at(&here.path);
    let own_mark = own
        .shared_mark(&written.fingerprint)
        .expect("the project marks the state it gave a copy of");
    assert_eq!(own_mark.label, "the laptop");
    assert!(!own_mark.copy, "the project is not the copy");
    assert!(!own.is_copy());

    let bundle = skrib::read_bundle(&s(&copy)).unwrap();
    assert_eq!(bundle.manifest.kind, skrib::BundleKind::Regular);
    assert_eq!(skrib::detect_shape(&s(&copy)).unwrap(), SkribShape::ZipFile);
    let record = bundle.lineage.record.clone().unwrap();
    assert_eq!(record.head.fp, written.fingerprint);
    let mark = record
        .shared_mark(&written.fingerprint)
        .expect("the state is marked");
    assert_eq!(mark.label, "the laptop");
    assert!(mark.copy && record.is_copy(), "the copy says it is one");
    assert_eq!(
        mark.generation, own_mark.generation,
        "both files count the state alike"
    );
    assert!(
        bundle.lineage.snapshot(&written.fingerprint).is_some(),
        "the copy keeps a snapshot of the state it was written in"
    );

    let seen = compare(&here, &here.path, &copy);
    assert_eq!(seen.relation, CopyRelation::Identical);
    assert_eq!(seen.mine_fp, written.fingerprint);
    assert_eq!(seen.other_fp, written.fingerprint);
    assert_eq!(seen.other_label, "the laptop");
    assert_eq!(seen.base_kind, CopyBaseKind::None);
    assert_eq!((seen.mine_texts_changed, seen.other_texts_changed), (0, 0));

    // The save the copy went through left the session knowing its file.
    here.write_scene(0, "And on.");
    here.save();
    assert_eq!(
        compare(&here, &here.path, &copy).relation,
        CopyRelation::MineIsNewer
    );
}

#[test]
fn a_project_never_saved_gives_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    // The same project, as a window that has no file yet.
    {
        let store = here.db.get_store();
        let mut infos = store.work_infos.write().unwrap();
        let ids: Vec<_> = infos.keys().copied().collect();
        for id in ids {
            let mut info = infos.get(&id).cloned().unwrap();
            info.file_name = None;
            infos.insert(id, info);
        }
    }
    let copy = dir.path().join("copy.skrib");
    let refused = here.try_share(&copy, "the laptop", "").unwrap_err();
    assert!(
        refused.contains(copy_management::COPY_NOT_SAVED_TAG),
        "{refused}"
    );
    assert!(!copy.exists());
}

/// A backup opened in a window is not a project: nothing saves into it, and
/// writing a copy of it would.
#[test]
fn a_backup_gives_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    let backup = dir.path().join("Novel backup.skrib");
    let mut bundle = skrib::read_bundle(&s(&here.path)).unwrap();
    bundle.manifest.kind = skrib::BundleKind::Backup;
    skrib::write_bundle(&s(&backup), SkribShape::ZipFile, &bundle).unwrap();
    let as_written = std::fs::read(&backup).unwrap();

    let window = Desk::open(&backup);
    let copy = dir.path().join("copy.skrib");
    let refused = window.try_share(&copy, "the laptop", "").unwrap_err();
    assert!(
        refused.contains(copy_management::COPY_OF_BACKUP_TAG),
        "{refused}"
    );
    assert!(!copy.exists());
    assert_eq!(std::fs::read(&backup).unwrap(), as_written);
}

#[test]
fn a_project_whose_file_changed_outside_gives_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    // Another session saves the same file.
    let elsewhere = Desk::open(&here.path);
    elsewhere.write_scene(0, "Written in the other window.");
    elsewhere.save();
    let on_disk = std::fs::read(&here.path).unwrap();

    here.write_scene(1, "Written here.");
    let copy = dir.path().join("copy.skrib");
    let refused = here.try_share(&copy, "the laptop", "").unwrap_err();
    assert!(
        refused.contains(copy_management::COPY_SOURCE_NOT_SAVED_TAG),
        "{refused}"
    );
    assert!(!copy.exists(), "no copy of a project that was not saved");
    assert_eq!(std::fs::read(&here.path).unwrap(), on_disk);
}

#[test]
fn the_project_still_knows_its_copy_after_its_ancestry_forgot_the_state() {
    let (_dir, here, there) = two_computers();
    let shared = state_at(&there.path);
    for n in 0..(lineage::ANCESTRY_CAP + 8) {
        here.write_scene(0, &format!("Draft {n}."));
        here.save();
    }
    let record = record_at(&here.path);
    assert!(
        !record.ancestry.iter().any(|s| s.fp == shared),
        "the ancestry has forgotten the state the copy was written in"
    );
    assert!(record.shared_mark(&shared).is_some());

    // The copy brought back untouched is an earlier state…
    assert_eq!(
        compare(&here, &here.path, &there.path).relation,
        CopyRelation::MineIsNewer
    );
    // …and changed, the two are compared against the snapshot the copy holds.
    there.write_scene(1, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    assert_eq!(seen.relation, CopyRelation::BothChanged);
    assert_eq!(seen.base_kind, CopyBaseKind::Snapshot);
    assert_eq!((seen.mine_texts_changed, seen.other_texts_changed), (1, 1));
}

#[test]
fn a_copy_holds_what_is_in_the_window_and_so_does_the_project_file() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    here.write_scene(0, "Not saved yet.");
    let copy = dir.path().join("copy.skrib");
    let written = here.share(&copy);

    // The project was saved first: the copy and the project's file are one
    // state, the one with the text nobody had saved.
    assert_eq!(state_at(&here.path), written.fingerprint);
    let seen = compare(&here, &here.path, &copy);
    assert_eq!(seen.relation, CopyRelation::Identical);
    // The copy coming back untouched after the project went on is the earlier
    // state, not a change on its side.
    here.write_scene(1, "Written since.");
    here.save();
    let seen = compare(&here, &here.path, &copy);
    assert_eq!(seen.relation, CopyRelation::MineIsNewer);
    assert_eq!(seen.other_texts_changed, 0);
}

/// A copy written for another device, named "project", opens there and saves again.
#[test]
fn a_shared_copy_called_project_opens_and_saves_again() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    let away = tempfile::tempdir().unwrap();
    let named = away.path().join("project.skrib");
    let refused = here.try_share(&named, "", "").unwrap_err();
    assert!(
        refused.contains(copy_management::COPY_ONTO_FOLDER_TAG),
        "{refused}"
    );
    assert!(!named.exists());
    let path = skrib_format::free_place_for_one_file(&named);
    here.try_share(&path, "", "").unwrap();
    let there = Desk::open(&path);
    there.save();
    there.save();
    Desk::open(&path);
}

#[test]
fn a_copy_is_never_written_over_the_project_a_folder_or_a_file_nobody_agreed_to() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    let own = std::fs::read(&here.path).unwrap();

    let onto_self = here.try_share(&here.path, "", "").unwrap_err();
    assert!(
        onto_self.contains(copy_management::COPY_ONTO_PROJECT_TAG),
        "{onto_self}"
    );
    assert_eq!(std::fs::read(&here.path).unwrap(), own);

    let folder = dir.path().join("a folder");
    std::fs::create_dir_all(&folder).unwrap();
    let onto_folder = here.try_share(&folder, "", "").unwrap_err();
    assert!(
        onto_folder.contains(copy_management::COPY_ONTO_FOLDER_TAG),
        "{onto_folder}"
    );

    // Nor over the manifest of a project kept as a folder, whose digest the caller
    // gives: the writer agreed to replace a file, not to lose a project.
    let other = Desk::create(&dir.path().join("Other"), true);
    let manifest = other.path.join("project.skrib");
    let list = std::fs::read(&manifest).unwrap();
    let onto_manifest = here
        .try_share(&manifest, "", &digest_of(&manifest))
        .unwrap_err();
    assert!(
        onto_manifest.contains(copy_management::COPY_ONTO_FOLDER_TAG),
        "{onto_manifest}"
    );
    assert_eq!(std::fs::read(&manifest).unwrap(), list);

    let taken = dir.path().join("taken.skrib");
    std::fs::write(&taken, b"somebody's file").unwrap();
    let unasked = here.try_share(&taken, "", "").unwrap_err();
    assert!(
        unasked.contains(copy_management::COPY_TARGET_CHANGED_TAG),
        "{unasked}"
    );
    let another = here.try_share(&taken, "", &"0".repeat(64)).unwrap_err();
    assert!(
        another.contains(copy_management::COPY_TARGET_CHANGED_TAG),
        "{another}"
    );
    assert_eq!(std::fs::read(&taken).unwrap(), b"somebody's file");

    // The file the writer was shown and agreed to replace is replaced.
    here.try_share(&taken, "", &digest_of(&taken))
        .expect("the agreed replacement");
    assert_eq!(
        compare(&here, &here.path, &taken).relation,
        CopyRelation::Identical
    );
}

// ── compare_copies: the six relations ───────────────────────────────────────

#[test]
fn a_copy_changed_elsewhere_is_newer() {
    let (_dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();

    let seen = compare(&here, &here.path, &there.path);
    assert_eq!(seen.relation, CopyRelation::OtherIsNewer);
    assert_eq!(seen.other_texts_changed, 1);
    assert_eq!(seen.mine_texts_changed, 0);
    assert_eq!(seen.mine_fp, state_at(&here.path));
    assert_eq!(seen.other_fp, state_at(&there.path));
    assert_eq!(seen.other_label, "the laptop");
    assert!(!seen.other_saved_at.is_empty() && !seen.mine_saved_at.is_empty());
    assert_eq!(seen.mine_title, seen.other_title);
}

#[test]
fn a_project_changed_since_its_copy_is_newer() {
    let (_dir, here, there) = two_computers();
    here.write_scene(0, "Written at the desk.");
    here.write_scene(1, "And this one.");
    here.save();

    let seen = compare(&here, &here.path, &there.path);
    assert_eq!(seen.relation, CopyRelation::MineIsNewer);
    assert_eq!(seen.mine_texts_changed, 2);
    assert_eq!(seen.other_texts_changed, 0);
}

#[test]
fn both_changed_are_counted_against_the_state_they_went_on_from() {
    let (_dir, here, there) = two_computers();
    here.write_scene(0, "Written at the desk.");
    here.save();
    there.write_scene(1, "Written on the laptop.");
    there.write_scene(2, "And this one.");
    there.save();
    // More saves on each side do not lose the state both went on from.
    here.write_scene(0, "Written at the desk, twice.");
    here.save();

    let seen = compare(&here, &here.path, &there.path);
    assert_eq!(seen.relation, CopyRelation::BothChanged);
    assert_eq!(seen.base_kind, CopyBaseKind::Snapshot);
    // Each against the snapshot, not against the other (which would be three
    // on both sides).
    assert_eq!(seen.mine_texts_changed, 1);
    assert_eq!(seen.other_texts_changed, 2);
    // Each file says when the state went out: the project when it was saved for
    // the copy, the copy when it was written, a moment later.
    let common = record_at(&there.path).shared[0].fp.clone();
    let at = |path: &Path| record_at(path).shared_mark(&common).unwrap().at.clone();
    assert_eq!(seen.since, at(&here.path), "the day the copy was written");
    let mark = at(&there.path);

    // The same answer from the other computer, the sides exchanged.
    let from_there = compare(&there, &there.path, &here.path);
    assert_eq!(from_there.relation, CopyRelation::BothChanged);
    assert_eq!(from_there.base_kind, CopyBaseKind::Snapshot);
    assert_eq!(
        (
            from_there.mine_texts_changed,
            from_there.other_texts_changed
        ),
        (2, 1)
    );
    assert_eq!(from_there.since, mark);
}

#[test]
fn two_files_of_a_project_with_no_state_on_record_in_common() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    // Another file of the same project, changed, with no record: nothing says
    // the two were ever the same.
    let other = dir.path().join("found on a stick.skrib");
    let mut bundle = skrib::read_bundle(&s(&here.path)).unwrap();
    bundle.manifest.work.title = "Changed somewhere".into();
    bundle.lineage = Default::default();
    skrib::write_bundle(&s(&other), SkribShape::ZipFile, &bundle).unwrap();
    here.write_scene(0, "Written at the desk.");
    here.save();

    let seen = compare(&here, &here.path, &other);
    assert_eq!(seen.relation, CopyRelation::NoCommonState);
    assert_ne!(seen.base_kind, CopyBaseKind::Snapshot);
    assert_eq!(seen.since, "");
    // With nothing to count against, each is counted against the other.
    assert_eq!(seen.mine_texts_changed, seen.other_texts_changed);
    assert_eq!(seen.mine_texts_changed, 1);
}

#[test]
fn another_project_is_a_different_project() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    let other = Desk::create(&dir.path().join("Another.skrib"), false);
    let seen = compare(&here, &here.path, &other.path);
    assert_eq!(seen.relation, CopyRelation::DifferentProject);
    assert_eq!(seen.base_kind, CopyBaseKind::None);
}

// ── compare_copies: what the files went through ─────────────────────────────

#[test]
fn the_same_state_as_a_folder_and_as_a_single_file_is_identical() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    let folder = dir.path().join("AsFolder");
    let mut bundle = skrib::read_bundle(&s(&here.path)).unwrap();
    bundle.manifest.shape = skrib::ShapeTag::Folder;
    skrib::write_bundle(&s(&folder), SkribShape::ExplodedFolder, &bundle).unwrap();

    let seen = compare(&here, &here.path, &folder);
    assert_eq!(seen.relation, CopyRelation::Identical);
    assert_eq!(seen.mine_fp, seen.other_fp);
    // And a project kept as a folder, compared with a single file of it.
    let kept_as_folder = Desk::create(&dir.path().join("Kept"), true);
    let copy = dir.path().join("copy.skrib");
    kept_as_folder.share(&copy);
    assert_eq!(
        compare(&kept_as_folder, &kept_as_folder.path, &copy).relation,
        CopyRelation::Identical
    );
}

// ── inspect_staged_copy: the state a copy holds ─────────────────────────────

/// What the inspection of a staged copy says of the file or folder at `path`.
fn inspected(path: &Path) -> copy_management::StagedCopyDto {
    let mut mgr = LongOperationManager::new();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let id = copies::inspect_staged_copy(
        &db,
        &hub,
        &mut mgr,
        &copy_management::InspectStagedCopyDto {
            path: s(path),
            device: String::new(),
            host: String::new(),
        },
    )
    .unwrap();
    finished(&mgr, &id).expect("inspect");
    copies::get_inspect_staged_copy_result(&mgr, &id)
        .unwrap()
        .unwrap()
}

/// The inspection of a staged copy names the state it holds with the value a
/// comparison gives for that copy, as a single file and as a folder, so that a
/// caller can tell "the same state" from the inspection alone.
#[test]
fn the_inspection_names_the_state_a_comparison_names() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    assert_eq!(seen.relation, CopyRelation::OtherIsNewer);
    let staged = inspected(&there.path);
    assert_eq!(
        staged.condition,
        copy_management::StagedCopyCondition::Whole
    );
    assert_eq!(staged.state_fp, seen.other_fp);
    assert_eq!(inspected(&here.path).state_fp, seen.mine_fp);
    assert_ne!(staged.state_fp, seen.mine_fp);

    // A project kept as a folder, and a single file of it: one state.
    let kept = Desk::create(&dir.path().join("Kept"), true);
    let copy = dir.path().join("kept copy.skrib");
    kept.share(&copy);
    let seen = compare(&kept, &kept.path, &copy);
    assert_eq!(seen.relation, CopyRelation::Identical);
    let (folder, file) = (inspected(&kept.path), inspected(&copy));
    assert_eq!(
        folder.condition,
        copy_management::StagedCopyCondition::Whole
    );
    assert_eq!(folder.state_fp, seen.mine_fp);
    assert_eq!(file.state_fp, seen.other_fp);
    assert_eq!(folder.state_fp, file.state_fp);
}

/// The state changes when what the project holds does, and a save that
/// changes nothing leaves it as it was, though the file's bytes may move.
#[test]
fn the_state_inspected_moves_with_the_content_and_not_with_a_save() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    let first = inspected(&here.path);
    assert!(!first.state_fp.is_empty());
    assert_eq!(first.state_fp, state_at(&here.path));

    here.save();
    let again = inspected(&here.path);
    assert_eq!(
        again.state_fp, first.state_fp,
        "a save that changed nothing"
    );

    here.write_scene(0, "One more line.");
    here.save();
    let changed = inspected(&here.path);
    assert_ne!(changed.state_fp, first.state_fp, "the content changed");
    assert_ne!(changed.digest, first.digest);
    assert_eq!(changed.state_fp, state_at(&here.path));
}

/// Only a copy that is whole names a state: nothing there, an empty file, a
/// file that is no project, a project cut short.
#[test]
fn a_copy_that_is_not_whole_names_no_state() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    let bytes = std::fs::read(&here.path).unwrap();
    let cut = dir.path().join("cut.skrib");
    std::fs::write(&cut, &bytes[..bytes.len() / 2]).unwrap();
    let empty = dir.path().join("empty.skrib");
    std::fs::write(&empty, b"").unwrap();
    let other = dir.path().join("notes.txt");
    std::fs::write(&other, b"not a project").unwrap();
    for path in [&cut, &empty, &other, &dir.path().join("nothing.skrib")] {
        let staged = inspected(path);
        assert_ne!(
            staged.condition,
            copy_management::StagedCopyCondition::Whole,
            "{}",
            path.display()
        );
        assert_eq!(staged.state_fp, "", "{}", path.display());
    }
}

/// What a build that keeps no record does to a copy: it writes other content
/// and carries `lineage.ron` as a file it does not know.
fn save_without_recording(path: &Path, title: &str) {
    let mut bundle = skrib::read_bundle(&s(path)).unwrap();
    bundle.manifest.work.title = title.to_string();
    skrib::write_bundle(&s(path), SkribShape::ZipFile, &bundle).unwrap();
}

#[test]
fn a_copy_last_saved_by_a_build_that_keeps_no_record_is_still_a_later_state() {
    let (_dir, here, there) = two_computers();
    let copy = there.path.clone();
    drop(there);
    let head = record_at(&copy).head.fp.clone();
    save_without_recording(&copy, "Retitled on the laptop");
    assert_eq!(record_at(&copy).head.fp, head, "the record stops short");
    assert_ne!(state_at(&copy), head);

    assert_eq!(
        compare(&here, &here.path, &copy).relation,
        CopyRelation::OtherIsNewer
    );
    // And once the project has changed too, both changed since the copy.
    here.write_scene(0, "Written at the desk.");
    here.save();
    let seen = compare(&here, &here.path, &copy);
    assert_eq!(seen.relation, CopyRelation::BothChanged);
    assert_eq!(seen.base_kind, CopyBaseKind::Snapshot);
}

#[test]
fn a_file_with_no_record_is_an_earlier_state_when_mine_went_through_it() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    // The project's file as it is now, copied by hand and stripped of its
    // record, as a file from before the record existed.
    let old = dir.path().join("old copy.skrib");
    let mut bundle = skrib::read_bundle(&s(&here.path)).unwrap();
    bundle.lineage = Default::default();
    skrib::write_bundle(&s(&old), SkribShape::ZipFile, &bundle).unwrap();
    assert_eq!(
        compare(&here, &here.path, &old).relation,
        CopyRelation::Identical
    );

    here.write_scene(0, "Written since.");
    here.save();
    assert_eq!(
        compare(&here, &here.path, &old).relation,
        CopyRelation::MineIsNewer
    );
    // Seen from the old file, the project is the later state.
    assert_eq!(
        compare(&here, &old, &here.path).relation,
        CopyRelation::OtherIsNewer
    );
}

#[test]
fn a_project_from_before_the_record_and_a_raw_copy_of_it_are_told_apart_once_opened() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Old.skrib");
    let raw = dir.path().join("Old (copy).skrib");
    // A project with no record, and a copy of its file made in a file manager.
    {
        let made = Desk::create(&path, false);
        let mut bundle = skrib::read_bundle(&s(&made.path)).unwrap();
        bundle.lineage = Default::default();
        skrib::write_bundle(&s(&path), SkribShape::ZipFile, &bundle).unwrap();
    }
    std::fs::copy(&path, &raw).unwrap();

    let here = Desk::open(&path);
    here.write_scene(0, "The first edit by a build that keeps a record.");
    here.save();
    assert_eq!(
        compare(&here, &here.path, &raw).relation,
        CopyRelation::MineIsNewer,
        "the state the session was opened on is on record"
    );
}

#[test]
fn a_file_that_does_not_read_or_needs_a_later_version_is_an_answer() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);

    let garbage = dir.path().join("garbage.skrib");
    std::fs::write(&garbage, b"PK\x03\x04 not an archive at all").unwrap();
    let seen = compare(&here, &here.path, &garbage);
    assert_eq!(seen.relation, CopyRelation::OtherUnreadable);
    assert_eq!(seen.mine_fp, state_at(&here.path));
    assert_eq!(seen.other_fp, "");

    let missing = dir.path().join("nothing here.skrib");
    assert_eq!(
        compare(&here, &here.path, &missing).relation,
        CopyRelation::OtherUnreadable
    );

    let later = later_version_of(&here.path, &dir.path().join("Later"));
    let seen = compare(&here, &here.path, &later);
    assert_eq!(seen.relation, CopyRelation::OtherNeedsNewerVersion);
    assert_eq!(seen.other_fp, "");
}

/// The project at `from`, as a folder at `to` whose manifest says it needs a
/// version of the format this build does not have.
fn later_version_of(from: &Path, to: &Path) -> PathBuf {
    let mut bundle = skrib::read_bundle(&s(from)).unwrap();
    bundle.manifest.shape = skrib::ShapeTag::Folder;
    skrib::write_bundle(&s(to), SkribShape::ExplodedFolder, &bundle).unwrap();
    let manifest = to.join("project.skrib");
    let text = std::fs::read_to_string(&manifest).unwrap();
    let now = format!("format_version: {}", skrib::FORMAT_VERSION);
    assert!(text.contains(&now), "{text}");
    let text = text.replace(&now, "format_version: 9999");
    let floor = with_floor_out_of_reach(&text);
    std::fs::write(&manifest, floor).unwrap();
    assert!(matches!(
        skrib::read_bundle(&s(to)),
        Err(skrib::SkribFormatError::TooNew { .. })
    ));
    to.to_path_buf()
}

/// `text` with its read floor, when it states one, raised out of reach.
fn with_floor_out_of_reach(text: &str) -> String {
    let key = "format_min_read_version: Some(";
    match text.find(key) {
        Some(start) => {
            let rest = &text[start + key.len()..];
            let end = rest.find(')').unwrap();
            format!("{}{key}9999{}", &text[..start], &rest[end..])
        }
        None => text.to_string(),
    }
}

// ── replace_with_copy ───────────────────────────────────────────────────────

#[test]
fn the_newer_copy_is_put_in_place_and_mine_is_kept_as_it_was() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let target = here.path.clone();
    let seen = compare(&here, &target, &there.path);
    assert_eq!(seen.relation, CopyRelation::OtherIsNewer);
    drop(here);
    let mine_before = std::fs::read(&target).unwrap();
    let aside = dir.path().join("set-aside");

    let desk = Desk::with(&target);
    let done = try_replace(&desk, &replacement(&seen, &target, &there.path, &aside)).unwrap();
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::Replaced);

    // The copy's file itself was put in place (nothing of it went through
    // this build's reading; `skrib_format::place` tests the bytes), and its
    // record then stopped saying it is a copy: at the project's place, it is the
    // project.
    assert!(record_at(&there.path).is_copy(), "the copy still is one");
    assert!(!record_at(&target).is_copy());
    // The project is now the copy's state, with the copy's past.
    assert_eq!(state_at(&target), seen.other_fp);
    let record = record_at(&target);
    assert_eq!(record.head.fp, seen.other_fp);
    assert_eq!(record.generation_of(&seen.mine_fp), Some(1));
    let mut as_the_project = record_at(&there.path);
    assert!(as_the_project.settle_as_the_project());
    assert_eq!(record, as_the_project, "the copy's record, but for that");
    assert_eq!(
        compare(&desk, &target, &there.path).relation,
        CopyRelation::Identical
    );
    // What was there is kept, byte for byte, with a note of where it came from.
    let kept = PathBuf::from(&done.set_aside_path);
    assert!(kept.starts_with(&aside));
    assert_eq!(std::fs::read(&kept).unwrap(), mine_before);
    assert_eq!(disk_baseline::read_origin(&kept), Some(s(&target)));
    // And the project opens and saves as any other.
    let reopened = Desk::open(&target);
    reopened.write_scene(1, "And on from there.");
    reopened.save();
    assert_eq!(
        compare(&reopened, &target, &there.path).relation,
        CopyRelation::MineIsNewer
    );
}

#[test]
fn nothing_is_replaced_when_mine_changed_since_the_comparison() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    // A save lands between the question and the answer.
    here.write_scene(1, "One more line at the desk.");
    here.save();
    let mine = std::fs::read(&here.path).unwrap();
    let aside = dir.path().join("set-aside");

    let done = try_replace(&here, &replacement(&seen, &here.path, &there.path, &aside)).unwrap();
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::MineChanged);
    assert_eq!(done.set_aside_path, "");
    assert_eq!(std::fs::read(&here.path).unwrap(), mine);
    assert!(files_in(&aside).is_empty(), "{:?}", files_in(&aside));

    // The same when the caller names the file it saw and another one is there,
    // whatever state that one holds.
    let seen = compare(&here, &here.path, &there.path);
    let mut dto = replacement(&seen, &here.path, &there.path, &aside);
    dto.replace = "0".repeat(64);
    let done = try_replace(&here, &dto).unwrap();
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::MineChanged);
    assert_eq!(std::fs::read(&here.path).unwrap(), mine);
    assert!(files_in(&aside).is_empty());
}

#[test]
fn nothing_is_replaced_when_the_copy_changed_since_the_comparison() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    there.write_scene(0, "Written on the laptop, and changed again.");
    there.save();
    let mine = std::fs::read(&here.path).unwrap();
    let aside = dir.path().join("set-aside");

    let done = try_replace(&here, &replacement(&seen, &here.path, &there.path, &aside)).unwrap();
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::OtherChanged);
    assert_eq!(std::fs::read(&here.path).unwrap(), mine);
    assert!(files_in(&aside).is_empty());
}

/// The project changes on disk after it was read, compared and copied to
/// safety, at the last moment before the copy is renamed over it: the rename
/// does not happen. The copy kept is of a file that is no longer there, so it
/// stays, and the answer says where.
#[test]
fn a_project_that_changes_while_the_copy_is_put_in_place_is_left_alone() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    let aside = dir.path().join("set-aside");
    let dto = replacement(&seen, &here.path, &there.path, &aside);
    let mine_before = std::fs::read(&here.path).unwrap();

    // Hold the project's lock: the replacement gets as far as its last step and
    // waits there.
    let lock = disk_baseline::lock(&here.path);
    let held = disk_baseline::guard(&lock);
    let mut mgr = LongOperationManager::new();
    let id = copies::replace_with_copy(&here.db, &here.hub, &mut mgr, &dto).unwrap();
    let waited = std::time::Instant::now();
    while !files_in(&aside)
        .iter()
        .any(|f| f.extension().is_some_and(|e| e == "origin"))
    {
        assert!(
            waited.elapsed() < Duration::from_secs(60),
            "the replacement never reached its last step"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    // What a sync service does meanwhile: another version of the project lands.
    let arrived = std::fs::read(&there.path).unwrap();
    let mut other_version = arrived.clone();
    other_version.extend_from_slice(b"\0");
    std::fs::write(&here.path, &other_version).unwrap();
    drop(held);

    finished(&mgr, &id).unwrap();
    let done = copies::get_replace_with_copy_result(&mgr, &id)
        .unwrap()
        .unwrap();
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::MineChanged);
    assert_eq!(std::fs::read(&here.path).unwrap(), other_version);
    let kept = PathBuf::from(&done.set_aside_path);
    assert!(kept.starts_with(&aside), "{kept:?}");
    assert_eq!(
        std::fs::read(&kept).unwrap(),
        mine_before,
        "the only copy left of the file that was there"
    );
    let beside: Vec<_> = files_in(here.path.parent().unwrap());
    assert_eq!(beside, vec![here.path.clone()], "nothing is left beside it");
}

#[test]
fn a_copy_that_does_not_read_or_is_another_project_replaces_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    let mine = std::fs::read(&here.path).unwrap();
    let mine_fp = state_at(&here.path);
    let aside = dir.path().join("set-aside");
    let ask = |incoming: &Path, other_fp: &str| {
        try_replace(
            &here,
            &ReplaceWithCopyDto {
                target_path: s(&here.path),
                incoming_path: s(incoming),
                mine_fp: mine_fp.clone(),
                other_fp: other_fp.to_string(),
                aside_dir: s(&aside),
                replace: String::new(),
            },
        )
    };

    // A folder an earlier build left half written: an item names a tag in no list.
    let folder = dir.path().join("half written");
    let mut bundle = skrib::read_bundle(&s(&here.path)).unwrap();
    bundle.manifest.shape = skrib::ShapeTag::Folder;
    bundle.lineage = Default::default();
    bundle.binders[0].items[0].item.tag_ids = vec![987654];
    skrib::write_bundle(&s(&folder), SkribShape::ExplodedFolder, &bundle).unwrap();
    let failed = ask(&folder, &state_at(&folder)).unwrap_err();
    assert_eq!(
        common::refusal_tags::path_after(&failed, copy_management::copies::COPY_DOUBTFUL_TAG)
            .as_deref(),
        Some(r#"[{"kind":"doubtful","links":["tags"]}]"#),
        "{failed}"
    );

    let garbage = dir.path().join("garbage.skrib");
    std::fs::write(&garbage, b"PK\x03\x04 not an archive at all").unwrap();
    assert_eq!(
        ask(&garbage, "").unwrap().outcome,
        ReplaceWithCopyOutcome::OtherUnreadable
    );
    let later = later_version_of(&here.path, &dir.path().join("Later"));
    assert_eq!(
        ask(&later, &mine_fp).unwrap().outcome,
        ReplaceWithCopyOutcome::OtherNeedsNewerVersion
    );
    let another = Desk::create(&dir.path().join("Another.skrib"), false);
    assert_eq!(
        ask(&another.path, &state_at(&another.path))
            .unwrap()
            .outcome,
        ReplaceWithCopyOutcome::DifferentProject
    );
    // The project's own file is not a copy to bring in.
    let own = ask(&here.path, &mine_fp).unwrap_err();
    assert!(
        own.contains(copy_management::copies::SAME_FILE_TAG),
        "{own}"
    );

    assert_eq!(std::fs::read(&here.path).unwrap(), mine);
    assert!(files_in(&aside).is_empty());
}

/// A folder project and a copy of it that went on.
fn a_folder_behind_its_copy() -> (tempfile::TempDir, Desk, PathBuf, CopyComparisonDto) {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Kept"), true);
    let copy = dir.path().join("copy.skrib");
    here.share(&copy);
    let there = Desk::open(&copy);
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &copy);
    assert_eq!(seen.relation, CopyRelation::OtherIsNewer);
    (dir, here, copy, seen)
}

/// What a swap left beside the project, its lock file aside: a swap never
/// removes that (`folder_swap` module docs).
fn left_beside(project: &Path) -> Vec<PathBuf> {
    files_in(project.parent().unwrap())
        .into_iter()
        .filter(|p| {
            p.file_name().is_some_and(|n| {
                let n = n.to_string_lossy();
                n.starts_with(".~skrib-swap-") && !n.ends_with(".lock")
            })
        })
        .collect()
}

#[test]
fn a_project_kept_as_a_folder_is_replaced_as_a_whole_and_stays_a_folder() {
    let (dir, here, copy, seen) = a_folder_behind_its_copy();
    let aside = dir.path().join("set-aside");

    let done = try_replace(&here, &replacement(&seen, &here.path, &copy, &aside)).unwrap();
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::Replaced);
    assert!(here.path.join("project.skrib").is_file(), "still a folder");
    assert_eq!(state_at(&here.path), seen.other_fp);
    assert!(left_beside(&here.path).is_empty());
    // The folder that was in place is kept as it was.
    let kept = PathBuf::from(&done.set_aside_path);
    assert!(kept.is_dir() && kept.starts_with(&aside), "{kept:?}");
    assert_eq!(state_at(&kept), seen.mine_fp);
    // What is in place is the project, not a copy of it, in a folder a
    // session opens for writing.
    assert!(!record_at(&here.path).is_copy());
    assert_eq!(disk_baseline::folder_reasons_now(&here.path), None);
    assert_eq!(
        compare(&here, &here.path, &copy).relation,
        CopyRelation::Identical
    );
    let again = Desk::open(&here.path);
    again.write_scene(0, "Written after the copy came in.");
    again.save();
}

#[test]
fn a_folder_that_is_not_whole_or_a_project_that_is_gone_is_not_replaced() {
    let (dir, here, copy, seen) = a_folder_behind_its_copy();
    let aside = dir.path().join("set-aside");
    // Another computer's save has begun in the folder: it may mix two saves.
    let listing = skrib::folder_state::Listing::scan(&here.path).unwrap();
    skrib::seal::write(
        &here.path,
        &skrib::seal::Seal::new(
            skrib::seal::SealState::Saving,
            &skrib::seal::Own {
                device: "another-installation".to_string(),
                host: "laptop".to_string(),
                label: "the laptop".to_string(),
            },
            &listing,
            Vec::new(),
            &Default::default(),
        ),
    )
    .unwrap();
    let done = try_replace(&here, &replacement(&seen, &here.path, &copy, &aside)).unwrap();
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::TargetFolderNotWhole);
    assert_eq!(
        state_at(&here.path),
        seen.mine_fp,
        "the folder is as it was"
    );
    assert!(files_in(&aside).is_empty());
    assert!(left_beside(&here.path).is_empty());

    let gone = dir.path().join("gone.skrib");
    let done = try_replace(&here, &replacement(&seen, &gone, &copy, &aside)).unwrap();
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::TargetMissing);
    assert!(!gone.exists());
}

/// The replacement of a folder cut at each of its steps, as a power cut
/// would: the next comparison finds the project as it was or as the copy,
/// never between, and the folder that was in place is never lost.
#[test]
fn a_replacement_of_a_folder_cut_at_any_step_is_undone_or_finished() {
    use work_management::folder_swap::{Interrupted, Step};
    for step in [
        Step::NewWritten,
        Step::Noted,
        Step::OldAside,
        Step::NewInPlace,
        Step::OldKept,
    ] {
        let (dir, here, copy, seen) = a_folder_behind_its_copy();
        let aside = dir.path().join("set-aside");
        let cut = copy_management::copies::replace_stepping(
            &replacement(&seen, &here.path, &copy, &aside),
            &|_| {},
            &std::sync::atomic::AtomicBool::new(false),
            &mut |at| {
                if at == step {
                    Err(anyhow::Error::new(Interrupted))
                } else {
                    Ok(())
                }
            },
        );
        assert!(cut.is_err(), "{step:?}");
        let after = compare(&here, &here.path, &copy);
        let finished = !matches!(step, Step::NewWritten | Step::Noted);
        if finished {
            assert_eq!(after.relation, CopyRelation::Identical, "{step:?}");
            let kept: Vec<PathBuf> = files_in(&aside)
                .into_iter()
                .filter(|p| p.is_dir())
                .collect();
            assert_eq!(kept.len(), 1, "{step:?}: {kept:?}");
            assert_eq!(state_at(&kept[0]), seen.mine_fp, "{step:?}");
        } else {
            assert_eq!(after.relation, CopyRelation::OtherIsNewer, "{step:?}");
            assert_eq!(after.mine_fp, seen.mine_fp, "{step:?}");
            assert!(files_in(&aside).is_empty(), "{step:?}");
        }
        if step != Step::NewWritten {
            assert!(left_beside(&here.path).is_empty(), "{step:?}");
        }
        assert_eq!(
            disk_baseline::folder_reasons_now(&here.path),
            None,
            "{step:?}"
        );
    }
}

/// A backup taken earlier, put back in place of a project that went on, and a
/// copy that went on from the later state: the restored project and the copy
/// both changed since the state the backup holds.
#[test]
fn a_backup_put_back_and_a_later_copy_are_compared_by_the_state_both_went_through() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("there")).unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    let target = here.path.clone();
    // A backup of the first state, as the app writes one.
    let backups = dir.path().join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    let backup = {
        let mut mgr = LongOperationManager::new();
        let id = works::backup_now(
            &here.db,
            &here.hub,
            &mut mgr,
            &work_management::BackupNowDto {
                work_id: here.work_id(),
                directories: vec![s(&backups)],
                ..Default::default()
            },
        )
        .unwrap();
        finished(&mgr, &id).unwrap();
        let done = works::get_backup_now_result(&mgr, &id).unwrap().unwrap();
        PathBuf::from(&done.succeeded_paths[0])
    };
    let first = state_at(&backup);

    // The project goes on, and a copy of the later state goes to the laptop,
    // where it goes on too.
    here.write_scene(0, "Second state.");
    here.save();
    let copy = dir.path().join("there").join("Novel.skrib");
    here.share(&copy);
    let there = Desk::open(&copy);
    there.write_scene(1, "Third state, on the laptop.");
    there.save();

    // The backup, compared with the project it is a backup of: an earlier state.
    let seen = compare(&here, &target, &backup);
    assert_eq!(seen.relation, CopyRelation::MineIsNewer);
    drop(here);
    // Put back all the same.
    let desk = Desk::with(&target);
    let aside = dir.path().join("set-aside");
    let done = try_replace(&desk, &replacement(&seen, &target, &backup, &aside)).unwrap();
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::Replaced);
    let restored = skrib::read_bundle(&s(&target)).unwrap();
    assert_eq!(
        restored.manifest.kind,
        skrib::BundleKind::Regular,
        "what is put in place is the project, not a backup"
    );
    assert_eq!(restored.manifest.backup_of, None);
    assert_eq!(state_at(&target), first);

    // Against the copy: the copy went on from a state the restored project went
    // through.
    assert_eq!(
        compare(&desk, &target, &copy).relation,
        CopyRelation::OtherIsNewer
    );
    // And once the restored project is worked on, both changed since the first
    // state. No snapshot was taken of that one: the copy was written later.
    let restored = Desk::open(&target);
    restored.write_scene(2, "Another way on, at the desk.");
    restored.save();
    let seen = compare(&restored, &target, &copy);
    assert_eq!(seen.relation, CopyRelation::BothChanged);
    assert_ne!(seen.base_kind, CopyBaseKind::Snapshot);
}

// ── What is put in place, and what a failed write leaves ────────────────────

fn replace_through(
    dto: &ReplaceWithCopyDto,
    around: &dyn Fn(&mut copy_management::copies::Placing<'_>) -> anyhow::Result<()>,
) -> anyhow::Result<ReplaceWithCopyResultDto> {
    copy_management::copies::replace_through(
        dto,
        &|_| {},
        &std::sync::atomic::AtomicBool::new(false),
        around,
    )
}

/// A write that fails once its rename is done (the folder cannot be synced):
/// the copy is in place, and the file it replaced exists nowhere but in the
/// copy kept of it.
#[test]
fn a_write_that_fails_after_its_rename_keeps_the_file_it_replaced() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    let mine_before = std::fs::read(&here.path).unwrap();
    let aside = dir.path().join("set-aside");
    let dto = replacement(&seen, &here.path, &there.path, &aside);

    let done = replace_through(&dto, &|place| {
        place()?;
        anyhow::bail!("fsyncing directory: input/output error")
    })
    .expect("the copy is in place and reads");
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::Replaced);
    assert_eq!(state_at(&here.path), seen.other_fp);
    let kept = PathBuf::from(&done.set_aside_path);
    assert_eq!(std::fs::read(&kept).unwrap(), mine_before);
    assert_eq!(disk_baseline::read_origin(&kept), Some(s(&here.path)));
}

/// The same failure over a target that then does not read as the copy: an
/// error, which names the file kept.
#[test]
fn a_failed_write_over_a_file_that_is_no_longer_mine_says_where_mine_is_kept() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    let mine_before = std::fs::read(&here.path).unwrap();
    let aside = dir.path().join("set-aside");
    let dto = replacement(&seen, &here.path, &there.path, &aside);

    let failed = replace_through(&dto, &|place| {
        place()?;
        std::fs::write(&here.path, b"cut short").unwrap();
        anyhow::bail!("input/output error")
    })
    .unwrap_err();
    let kept: Vec<_> = files_in(&aside)
        .into_iter()
        .filter(|f| f.extension().is_some_and(|e| e == "skrib"))
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(std::fs::read(&kept[0]).unwrap(), mine_before);
    assert_eq!(
        failed.to_string(),
        common::refusal_tags::with_path(
            copy_management::copies::KEPT_AT_TAG,
            &s(&kept[0]).to_string()
        )
    );
    assert!(
        format!("{failed:#}").contains("input/output error"),
        "{failed:#}"
    );
}

/// A write that fails before its rename leaves the target as it was, and no
/// copy of a file that is still there.
#[test]
fn a_write_that_fails_before_its_rename_keeps_nothing() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    let mine_before = std::fs::read(&here.path).unwrap();
    let aside = dir.path().join("set-aside");
    let dto = replacement(&seen, &here.path, &there.path, &aside);

    let failed =
        replace_through(&dto, &|_place| anyhow::bail!("no space left on device")).unwrap_err();
    assert!(
        format!("{failed:#}").contains("no space left"),
        "{failed:#}"
    );
    assert_eq!(
        failed.to_string(),
        common::refusal_tags::with_path(copy_management::copies::NOT_WRITTEN_TAG, &s(&here.path))
    );
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert!(files_in(&aside).is_empty(), "{:?}", files_in(&aside));
}

/// A copy a build that keeps no record saved last cannot stand as it is: its
/// record stops short of its state. It is written as the project, and the
/// record then names the state.
#[test]
fn a_copy_whose_record_stops_short_is_written_with_its_state_named() {
    let (dir, here, there) = two_computers();
    let copy = there.path.clone();
    drop(there);
    save_without_recording(&copy, "Retitled on the laptop");
    let seen = compare(&here, &here.path, &copy);
    assert_eq!(seen.relation, CopyRelation::OtherIsNewer);
    let target = here.path.clone();
    drop(here);
    let aside = dir.path().join("set-aside");

    let desk = Desk::with(&target);
    let done = try_replace(&desk, &replacement(&seen, &target, &copy, &aside)).unwrap();
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::Replaced);
    assert_ne!(
        std::fs::read(&target).unwrap(),
        std::fs::read(&copy).unwrap()
    );
    assert_eq!(state_at(&target), seen.other_fp);
    let record = record_at(&target);
    assert_eq!(record.head.fp, seen.other_fp);
    // As a state found, after others or not: not as one this build saved.
    assert!(record.head.at.is_empty());
    assert_eq!(record.forgotten.unrecorded, record.head.generation);
}

/// A copy that changes between the comparison's reading of it and the moment
/// its bytes are put in place is not put in place.
#[test]
fn a_copy_that_changes_while_it_is_put_in_place_replaces_nothing() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    let mine_before = std::fs::read(&here.path).unwrap();
    let aside = dir.path().join("set-aside");
    let dto = replacement(&seen, &here.path, &there.path, &aside);

    let done = replace_through(&dto, &|place| {
        let mut bytes = std::fs::read(&there.path).unwrap();
        bytes.extend_from_slice(b"\0");
        std::fs::write(&there.path, bytes).unwrap();
        place()
    })
    .unwrap();
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::OtherChanged);
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert!(files_in(&aside).is_empty(), "{:?}", files_in(&aside));
}

/// What no list of the project names, a place to keep versions inside the
/// folder, and a replacement stopped half way: the replacement of a folder by
/// a copy goes through the same swap as a merge, and answers the same.
#[test]
fn a_replaced_folder_keeps_what_no_list_names_and_its_permissions() {
    let (dir, here, copy, seen) = a_folder_behind_its_copy();
    std::fs::create_dir_all(here.path.join(".git")).unwrap();
    std::fs::write(here.path.join(".git").join("HEAD"), "ref").unwrap();
    std::fs::create_dir_all(here.path.join("empty-dir")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&here.path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let seen = CopyComparisonDto {
        mine_fp: state_at(&here.path),
        ..seen
    };
    // Inside the folder, a place that does not exist yet: refused, and not made.
    let inside = here.path.join("kept-versions");
    let refused = try_replace(&here, &replacement(&seen, &here.path, &copy, &inside)).unwrap_err();
    assert_eq!(
        refused,
        common::refusal_tags::with_path(
            copy_management::copies::CANNOT_SWAP_TAG,
            &here.path.display().to_string()
        )
    );
    assert!(!inside.exists());

    let aside = dir.path().join("set-aside");
    let done = try_replace(&here, &replacement(&seen, &here.path, &copy, &aside)).unwrap();
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::Replaced);
    assert_eq!(state_at(&here.path), seen.other_fp);
    assert_eq!(
        std::fs::read_to_string(here.path.join(".git").join("HEAD")).unwrap(),
        "ref"
    );
    assert!(here.path.join("empty-dir").is_dir());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&here.path).unwrap().permissions().mode() & 0o7777;
        assert_eq!(mode, 0o700);
    }
}

/// A copy given no place to go, and a replacement given no place to keep the file it
/// replaces, are told by the tag of what a caller sent that cannot be acted on, apart
/// from a failure. Nothing is written.
#[test]
fn a_call_given_no_place_says_so_by_its_tag() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    here.save();
    let said = here.try_share(Path::new(""), "the laptop", "").unwrap_err();
    assert_eq!(said, copy_management::copies::NO_PLACE_TAG);

    let copy = dir.path().join("Copy.skrib");
    here.share(&copy);
    let seen = compare(&here, &here.path, &copy);
    let mut dto = replacement(&seen, &here.path, &copy, &dir.path().join("aside"));
    dto.aside_dir.clear();
    let before = std::fs::read(&here.path).unwrap();
    let said = try_replace(&here, &dto).unwrap_err();
    assert_eq!(said, copy_management::copies::NO_PLACE_TAG);
    assert_eq!(std::fs::read(&here.path).unwrap(), before);
}

// ── A cancel, before and after the point of no return ──────────────────────

/// A long operation that runs `run` as the use case does, with the manager's
/// cancel flag, and has its cancel asked for the moment it reports `phase`.
struct CancelledAt<F> {
    phase: &'static str,
    run: F,
}

impl<T, F> common::long_operation::LongOperation for CancelledAt<F>
where
    T: serde::Serialize + Send + Sync + 'static,
    F: Fn(
            &(dyn Fn(common::long_operation::OperationProgress) + Send),
            &std::sync::atomic::AtomicBool,
        ) -> anyhow::Result<T>
        + Send
        + 'static,
{
    type Output = T;

    fn execute(
        &self,
        progress: Box<dyn Fn(common::long_operation::OperationProgress) + Send>,
        cancel_flag: Arc<std::sync::atomic::AtomicBool>,
    ) -> anyhow::Result<T> {
        let flag = cancel_flag.clone();
        let phase = self.phase;
        let progress = move |p: common::long_operation::OperationProgress| {
            if p.message.as_deref() == Some(phase) {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            progress(p)
        };
        (self.run)(&progress, &cancel_flag)
    }
}

/// How a replacement asked to cancel at `phase` ends, as the long operation
/// reports it: its final status and its result.
fn replace_cancelled_at(
    phase: &'static str,
    dto: &ReplaceWithCopyDto,
) -> (OperationStatus, Option<ReplaceWithCopyResultDto>) {
    let mgr = LongOperationManager::new();
    let dto = dto.clone();
    let id = mgr.start_operation(CancelledAt {
        phase,
        run: move |progress: &(dyn Fn(common::long_operation::OperationProgress) + Send),
                   cancel: &std::sync::atomic::AtomicBool| {
            copy_management::copies::replace(&dto, progress, cancel)
        },
    });
    assert!(mgr.wait_for_operation(&id, Some(Duration::from_secs(120))));
    let status = mgr.get_operation_status(&id).unwrap();
    // A completed operation gives its result; a failed or cancelled one has none,
    // and its error says how it ended, as its status does.
    let result = match copies::get_replace_with_copy_result(&mgr, &id) {
        Ok(result) => {
            assert_eq!(status, OperationStatus::Completed);
            result
        }
        Err(e) => {
            match (&status, e.downcast_ref::<OperationError>()) {
                (OperationStatus::Cancelled, Some(OperationError::Cancelled)) => {}
                (OperationStatus::Failed(text), Some(OperationError::Failed { reason, .. })) => {
                    assert_eq!(reason, text)
                }
                other => panic!("the error does not say how it ended: {other:?}: {e:#}"),
            }
            None
        }
    };
    (status, result)
}

/// Every file under `root`, with its bytes.
fn tree_of(root: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(
                    path.strip_prefix(root).unwrap().to_path_buf(),
                    std::fs::read(&path).unwrap(),
                );
            }
        }
    }
    out
}

/// What the project file at `path`, a single file, holds: each entry of its
/// archive by name, with its bytes once inflated. The container's own bytes
/// (each entry's date, how it was compressed) are left out.
fn entries_of(path: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    (0..archive.len())
        .map(|n| {
            let mut entry = archive.by_index(n).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            (entry.name().unwrap().to_string(), bytes)
        })
        .collect()
}

/// A cancel asked for before the replacement's point of no return stops it:
/// the long operation is cancelled, the project is as it was, and nothing is
/// kept. For a single file, asked for while the file is being copied to
/// safety, so that the copy just kept is let go again.
#[test]
fn a_replacement_cancelled_before_its_point_of_no_return_changes_nothing() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    let mine_before = std::fs::read(&here.path).unwrap();
    let aside = dir.path().join("set-aside");
    let dto = replacement(&seen, &here.path, &there.path, &aside);

    let (status, result) = replace_cancelled_at(copy_management::copies::PHASE_SETTING_ASIDE, &dto);
    assert_eq!(status, OperationStatus::Cancelled);
    assert!(result.is_none());
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert!(files_in(&aside).is_empty(), "{:?}", files_in(&aside));
    assert_eq!(
        files_in(here.path.parent().unwrap()),
        vec![here.path.clone()]
    );

    let (dir, here, copy, seen) = a_folder_behind_its_copy();
    let aside = dir.path().join("set-aside");
    let before = tree_of(&here.path);
    let (status, _) = replace_cancelled_at(
        copy_management::copies::PHASE_READING,
        &replacement(&seen, &here.path, &copy, &aside),
    );
    assert_eq!(status, OperationStatus::Cancelled);
    assert_eq!(tree_of(&here.path), before);
    assert!(files_in(&aside).is_empty(), "{:?}", files_in(&aside));
    assert!(left_beside(&here.path).is_empty());
}

/// A cancel asked for once the replacement is past its point of no return
/// changes nothing: it runs to its end, and the long operation is completed
/// with what it did, the copy in place and the file it replaced kept, as in a
/// replacement nobody cancelled. Before, it ended "cancelled", with no result,
/// while the project had been replaced.
#[test]
fn a_replacement_cancelled_past_its_point_of_no_return_is_completed_with_what_it_did() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    let mine_before = std::fs::read(&here.path).unwrap();
    let aside = dir.path().join("set-aside");
    let dto = replacement(&seen, &here.path, &there.path, &aside);

    let (status, done) = replace_cancelled_at(copy_management::copies::PHASE_REPLACING, &dto);
    assert_eq!(status, OperationStatus::Completed);
    let done = done.expect("the result of what was done");
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::Replaced);
    assert_eq!(state_at(&here.path), seen.other_fp);
    assert!(!record_at(&here.path).is_copy());
    let kept = PathBuf::from(&done.set_aside_path);
    assert_eq!(std::fs::read(&kept).unwrap(), mine_before);
    assert_eq!(disk_baseline::read_origin(&kept), Some(s(&here.path)));

    let (dir, here, copy, seen) = a_folder_behind_its_copy();
    let aside = dir.path().join("set-aside");
    let (status, done) = replace_cancelled_at(
        copy_management::copies::PHASE_REPLACING,
        &replacement(&seen, &here.path, &copy, &aside),
    );
    assert_eq!(status, OperationStatus::Completed);
    let done = done.expect("the result of what was done");
    assert_eq!(done.outcome, ReplaceWithCopyOutcome::Replaced);
    assert_eq!(state_at(&here.path), seen.other_fp);
    let kept = PathBuf::from(&done.set_aside_path);
    assert!(kept.is_dir() && kept.starts_with(&aside), "{kept:?}");
    assert_eq!(state_at(&kept), seen.mine_fp);
    assert!(left_beside(&here.path).is_empty());
}

/// A failure past the point of no return, with a cancel asked for, is that
/// failure: the long operation says where the file it replaced is kept, never
/// that it was cancelled.
#[test]
fn a_replacement_that_fails_past_its_point_of_no_return_is_a_failure_whatever_the_cancel() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    let aside = dir.path().join("set-aside");
    let dto = replacement(&seen, &here.path, &there.path, &aside);
    let target = here.path.clone();

    let mgr = LongOperationManager::new();
    let id = mgr.start_operation(CancelledAt {
        phase: copy_management::copies::PHASE_REPLACING,
        run: move |progress: &(dyn Fn(common::long_operation::OperationProgress) + Send),
                   cancel: &std::sync::atomic::AtomicBool| {
            let target = target.clone();
            copy_management::copies::replace_through(&dto, progress, cancel, &move |place| {
                place()?;
                std::fs::write(&target, b"cut short").unwrap();
                anyhow::bail!("input/output error")
            })
        },
    });
    let failed = finished(&mgr, &id).unwrap_err();
    let kept: Vec<_> = files_in(&aside)
        .into_iter()
        .filter(|f| f.extension().is_some_and(|e| e == "skrib"))
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(
        failed,
        common::refusal_tags::with_path(copy_management::copies::KEPT_AT_TAG, &s(&kept[0]))
    );
}

/// A replacement stopped right after its rename, before anything else it does
/// (a stop, a power cut, a write that fails then): the file at the project's
/// place is the copy, and its record already says it is the project. Before,
/// the record was settled by a second write after the rename, and a stop
/// between the two left the project saying it was the copy, for good.
#[test]
fn a_replacement_stopped_right_after_its_rename_leaves_the_project_saying_it_is_the_project() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    let aside = dir.path().join("set-aside");
    let dto = replacement(&seen, &here.path, &there.path, &aside);
    assert!(record_at(&there.path).is_copy(), "the copy says it is one");

    let stopped = replace_through(&dto, &|place| {
        place()?;
        anyhow::bail!("stopped right after the rename")
    })
    .expect("the copy is in place and reads");
    assert_eq!(stopped.outcome, ReplaceWithCopyOutcome::Replaced);
    assert_eq!(state_at(&here.path), seen.other_fp);
    let record = record_at(&here.path);
    assert!(!record.is_copy(), "the project says it is the project");
    let mut as_the_project = record_at(&there.path);
    assert!(as_the_project.settle_as_the_project());
    assert_eq!(record, as_the_project, "the copy's record, but for that");
    assert_eq!(
        files_in(here.path.parent().unwrap()),
        vec![here.path.clone()],
        "nothing is left beside it"
    );
}

/// A copy that cannot be written where it was told (a folder nobody may write
/// in) leaves no mark on the project: its record says a copy went out only once
/// the copy exists. Before, the project was saved with the mark first, and kept
/// it with no copy anywhere.
#[cfg(unix)]
#[test]
fn a_copy_that_could_not_be_written_leaves_no_mark_on_the_project() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    let state = state_at(&here.path);
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    let copy = locked.join("for the laptop.skrib");
    if std::fs::File::create(locked.join("probe")).is_ok() {
        // Run with rights that ignore a folder's own: nothing to see here.
        return;
    }

    let held_before = entries_of(&here.path);
    let failed = here.try_share(&copy, "the laptop", "").unwrap_err();
    assert_eq!(
        common::refusal_tags::path_after(&failed, copy_management::COPY_NOT_WRITTEN_TAG),
        Some(s(&copy))
    );
    // The copy saves the project first, by design, so the file was written
    // again; what it holds is what it held, entry for entry. Its bytes are not
    // compared: an archive dates each entry to two seconds, and that save may
    // land in another two seconds than the one before it.
    assert_eq!(
        entries_of(&here.path),
        held_before,
        "nothing unsaved: the project's file holds what it held, entry for entry"
    );
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!copy.exists());
    assert_eq!(state_at(&here.path), state);
    let own = record_at(&here.path);
    assert!(
        own.shared_mark(&state).is_none(),
        "no mark for a copy that does not exist: {failed}"
    );

    // Written where it can be, the copy is marked as ever.
    let copy = dir.path().join("for the laptop.skrib");
    let written = here.share(&copy);
    assert_eq!(
        record_at(&here.path)
            .shared_mark(&written.fingerprint)
            .map(|m| m.label.as_str()),
        Some("the laptop")
    );
    assert_eq!(
        compare(&here, &here.path, &copy).relation,
        CopyRelation::Identical
    );
}

/// A copy told to go in a folder that is not there is refused at once, by its
/// tag and that folder, before the project is saved for it: the project's file
/// is not written at all, and no folder is made. A place whose folder is a
/// file is refused the same way.
#[test]
fn a_copy_in_a_folder_that_is_not_there_is_refused_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    here.write_scene(0, "Typed and not saved.");
    let bytes_before = std::fs::read(&here.path).unwrap();
    let modified_before = std::fs::metadata(&here.path).unwrap().modified().unwrap();

    let missing = dir.path().join("for the laptop").join("deeper");
    let failed = here
        .try_share(&missing.join("Novel copy.skrib"), "the laptop", "")
        .unwrap_err();
    assert_eq!(
        common::refusal_tags::path_after(&failed, copy_management::COPY_NO_FOLDER_TAG),
        Some(s(&missing)),
        "{failed}"
    );
    assert!(
        !dir.path().join("for the laptop").exists(),
        "no folder made"
    );

    let a_file = dir.path().join("a file");
    std::fs::write(&a_file, b"x").unwrap();
    let failed = here
        .try_share(&a_file.join("Novel copy.skrib"), "the laptop", "")
        .unwrap_err();
    assert_eq!(
        common::refusal_tags::path_after(&failed, copy_management::COPY_NO_FOLDER_TAG),
        Some(s(&a_file)),
        "{failed}"
    );

    assert_eq!(
        std::fs::read(&here.path).unwrap(),
        bytes_before,
        "the project was not saved for a copy that could not go anywhere"
    );
    assert_eq!(
        std::fs::metadata(&here.path).unwrap().modified().unwrap(),
        modified_before
    );
    assert_eq!(
        files_in(dir.path()).len(),
        2,
        "nothing beside the project and the file: {:?}",
        files_in(dir.path())
    );

    // Given a folder that is there, the same copy is written.
    let there = dir.path().join("for the laptop");
    std::fs::create_dir(&there).unwrap();
    let written = here.share(&there.join("Novel copy.skrib"));
    assert_eq!(written.output_path, s(&there.join("Novel copy.skrib")));
}

/// The failures a caller words are told by their tag and the path they are
/// about: the project's own file that does not read, and a place to keep its
/// version that cannot be written in. Nothing was done either way.
#[test]
fn a_project_that_does_not_read_or_cannot_be_kept_is_said_by_its_tag() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    let mine = std::fs::read(&here.path).unwrap();

    // Where versions are kept is a file: the project cannot be kept there.
    let aside = dir.path().join("not a folder");
    std::fs::write(&aside, b"x").unwrap();
    let failed =
        try_replace(&here, &replacement(&seen, &here.path, &there.path, &aside)).unwrap_err();
    assert_eq!(
        common::refusal_tags::path_after(&failed, copy_management::copies::SET_ASIDE_FAILED_TAG),
        Some(s(&aside))
    );
    assert_eq!(std::fs::read(&here.path).unwrap(), mine);

    // The project's file is no project.
    std::fs::write(&here.path, b"not a project").unwrap();
    let aside = dir.path().join("set-aside");
    let failed =
        try_replace(&here, &replacement(&seen, &here.path, &there.path, &aside)).unwrap_err();
    assert_eq!(
        common::refusal_tags::path_after(&failed, copy_management::copies::PROJECT_UNREADABLE_TAG),
        Some(s(&here.path))
    );
    let mut mgr = LongOperationManager::new();
    let id = copies::compare_copies(
        &here.db,
        &here.hub,
        &mut mgr,
        &CompareCopiesDto {
            mine_path: s(&here.path),
            other_path: s(&there.path),
        },
    )
    .unwrap();
    let failed = finished(&mgr, &id).unwrap_err();
    assert_eq!(
        common::refusal_tags::path_after(&failed, copy_management::copies::PROJECT_UNREADABLE_TAG),
        Some(s(&here.path))
    );
    assert!(files_in(&aside).is_empty());
}

/// A scratch folder that fails while a file is unpacked to be read (a full disk:
/// every write into it fails, after the folder itself was made) is said by its own
/// tag, with the folder scratch folders are made in: never as the project that does
/// not read, and never as an answer that the copy does not read. Of either file, in
/// a comparison and in a replacement.
#[test]
fn a_scratch_folder_that_fails_is_said_by_its_own_tag() {
    let (dir, here, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let seen = compare(&here, &here.path, &there.path);
    let root = s(&skrib::scratch::root());
    for (whose, folder) in [
        ("mine", here.path.parent().unwrap()),
        ("the copy", there.path.parent().unwrap()),
    ] {
        let _fault =
            skrib::scratch::fault_reads_in(folder, skrib::scratch::Fault::FailWritesAfter(0));
        let mut mgr = LongOperationManager::new();
        let id = copies::compare_copies(
            &here.db,
            &here.hub,
            &mut mgr,
            &CompareCopiesDto {
                mine_path: s(&here.path),
                other_path: s(&there.path),
            },
        )
        .unwrap();
        let failed = finished(&mgr, &id).unwrap_err();
        assert_eq!(
            common::refusal_tags::path_after(&failed, copy_management::copies::SCRATCH_FAILED_TAG),
            Some(root.clone()),
            "{whose}: {failed}"
        );
        let aside = dir.path().join("set-aside");
        let failed =
            try_replace(&here, &replacement(&seen, &here.path, &there.path, &aside)).unwrap_err();
        assert_eq!(
            common::refusal_tags::path_after(&failed, copy_management::copies::SCRATCH_FAILED_TAG),
            Some(root.clone()),
            "{whose}: {failed}"
        );
        assert!(files_in(&aside).is_empty(), "{whose}");
    }
    // Without the fault, the same two compare as before.
    assert_eq!(
        compare(&here, &here.path, &there.path).relation,
        seen.relation
    );
}

/// A replacement killed between its two renames, then another asked for and
/// cancelled at once: the earlier one is put right before anything of the new
/// one (a write at the project's place a cancel does not undo), and the long
/// operation says so, never that it was simply cancelled with nothing changed.
#[test]
fn a_cancel_after_an_earlier_replacement_was_put_right_says_so() {
    use work_management::folder_swap::{Interrupted, Step};
    let (dir, here, copy, seen) = a_folder_behind_its_copy();
    let aside = dir.path().join("set-aside");
    let dto = replacement(&seen, &here.path, &copy, &aside);
    let cut = copy_management::copies::replace_stepping(
        &dto,
        &|_| {},
        &std::sync::atomic::AtomicBool::new(false),
        &mut |at| match at {
            Step::OldAside => Err(anyhow::Error::new(Interrupted)),
            _ => Ok(()),
        },
    );
    assert!(cut.is_err());
    assert!(
        !here.path.exists(),
        "killed with nothing at the project's place"
    );

    let (status, _) = replace_cancelled_at(copy_management::copies::PHASE_READING, &dto);
    match status {
        OperationStatus::Failed(error) => assert_eq!(
            common::refusal_tags::path_after(
                &error,
                copy_management::copies::CANCELLED_AFTER_RECOVERY_TAG
            ),
            Some(s(&here.path))
        ),
        other => panic!("told as {other:?}"),
    }
    assert_eq!(
        state_at(&here.path),
        seen.other_fp,
        "the earlier replacement is finished, and stays so"
    );

    // With nothing to put right, a cancel is a cancel.
    let (status, _) = replace_cancelled_at(copy_management::copies::PHASE_READING, &dto);
    assert_eq!(status, OperationStatus::Cancelled);
}

/// A save of the project lands between the copy and the mark (an autosave while
/// the copy is written): the marking save does not write over it, and the mark
/// is not lost. The project's next save, whichever it is, puts it down, and the
/// copy brought back long after, once the record has forgotten the state, is
/// still compared against the state both went on from.
#[test]
fn a_mark_a_save_came_in_front_of_is_put_down_by_the_next_save() {
    let (dir, here, _there) = two_computers();
    here.write_scene(0, "Before the copy.");
    let before = std::fs::read(&here.path).unwrap();
    let copy = dir.path().join("there").join("Second copy.skrib");

    // The copy waits at its destination's lock, once the project is saved.
    let lock = disk_baseline::lock(&copy);
    let held = disk_baseline::guard(&lock);
    let mut mgr = LongOperationManager::new();
    let id = copies::write_shared_copy(
        &here.db,
        &here.hub,
        &mut mgr,
        &WriteSharedCopyDto {
            work_id: here.work_id(),
            file_name: s(&copy),
            replace: String::new(),
            media_root: String::new(),
            label: "the second laptop".to_string(),
        },
    )
    .unwrap();
    let waited = std::time::Instant::now();
    while std::fs::read(&here.path).unwrap() == before {
        assert!(waited.elapsed() < Duration::from_secs(60), "never saved");
        std::thread::sleep(Duration::from_millis(5));
    }
    // An autosave lands meanwhile.
    here.write_scene(1, "Typed while the copy was written.");
    here.save();
    let autosaved = std::fs::read(&here.path).unwrap();
    drop(held);
    finished(&mgr, &id).expect("the copy is written");
    let written = copies::get_write_shared_copy_result(&mgr, &id)
        .unwrap()
        .unwrap();
    assert!(
        record_at(&here.path)
            .shared_mark(&written.fingerprint)
            .is_none(),
        "not marked yet: the marking save did not write over the autosave"
    );
    assert_eq!(
        std::fs::read(&here.path).unwrap(),
        autosaved,
        "the autosave is what the project's file holds"
    );

    let work = common::open_work::OpenWork::of(&here.db, here.work_id());
    assert_eq!(work_management::work_io::pending_marks_of(work), 1);
    // The next save, an ordinary one, puts the mark down, and it waits no more.
    here.write_scene(0, "Draft after the copy.");
    here.save();
    assert_eq!(work_management::work_io::pending_marks_of(work), 0);
    assert_eq!(
        record_at(&here.path)
            .shared_mark(&written.fingerprint)
            .map(|m| m.label.clone())
            .as_deref(),
        Some("the second laptop")
    );
    for n in 0..(lineage::ANCESTRY_CAP + 8) {
        here.write_scene(0, &format!("Draft {n}."));
        here.save();
    }
    let record = record_at(&here.path);
    assert!(!record.ancestry.iter().any(|a| a.fp == written.fingerprint));
    assert!(record.shared_mark(&written.fingerprint).is_some());

    let elsewhere = Desk::open(&copy);
    elsewhere.write_scene(2, "Written on the second laptop.");
    elsewhere.save();
    let seen = compare(&here, &here.path, &copy);
    assert_eq!(seen.relation, CopyRelation::BothChanged);
    assert_eq!(seen.base_kind, CopyBaseKind::Snapshot);
}

/// A version kept of a copy brought in, its record saying it was written as the
/// copy, restored as the project (a Save As over the project's place, as the
/// restore of a kept version makes): at the project's place it is the project,
/// and its record says so. Any other Save As of a copy still says it is one,
/// before or after a restore that failed or was cancelled: the intent goes
/// with that one operation, never with the session.
#[test]
fn a_kept_copy_restored_as_the_project_says_it_is_the_project() {
    let (dir, _here, there) = two_computers();
    assert!(record_at(&there.path).is_copy());
    let dto = |to: &str| work_management::SaveAsDto {
        media_root: String::new(),
        work_id: there.work_id(),
        file_name: to.to_string(),
        as_folder: false,
        replace: String::new(),
    };
    let save_as = |to: &str| {
        let mut mgr = LongOperationManager::new();
        let id = works::save_as(&there.db, &there.hub, &mut mgr, &dto(to)).unwrap();
        finished(&mgr, &id)
    };
    let putting_back = |to: &str, cancelled: bool| {
        let mut mgr = LongOperationManager::new();
        let id = work_management::save_as_putting_back(&there.db, &there.hub, &mut mgr, &dto(to))
            .unwrap();
        if cancelled {
            mgr.cancel_operation(&id);
        }
        assert!(mgr.wait_for_operation(&id, Some(Duration::from_secs(120))));
        mgr.get_operation_status(&id).unwrap()
    };
    let elsewhere = dir.path().join("there").join("Another name.skrib");
    save_as(&s(&elsewhere)).expect("save as");
    assert!(
        record_at(&elsewhere).is_copy(),
        "a copy saved as is the copy"
    );

    // Restores that end before writing: no place given; a folder that holds
    // another project; a cancel at once.
    assert!(matches!(
        putting_back("", false),
        OperationStatus::Failed(_)
    ));
    let holds = dir.path().join("Holds another");
    std::fs::create_dir_all(holds.join("x")).unwrap();
    std::fs::write(holds.join("x").join("a.txt"), b"theirs").unwrap();
    let mut mgr = LongOperationManager::new();
    let id = work_management::save_as_putting_back(
        &there.db,
        &there.hub,
        &mut mgr,
        &work_management::SaveAsDto {
            as_folder: true,
            ..dto(&s(&holds))
        },
    )
    .unwrap();
    assert!(finished(&mgr, &id).is_err());
    let cancelled = dir.path().join("here").join("Cancelled.skrib");
    let _ = putting_back(&s(&cancelled), true);
    let friend = dir.path().join("there").join("For a friend.skrib");
    save_as(&s(&friend)).expect("save as");
    assert!(
        record_at(&friend).is_copy(),
        "an unrelated Save As after them is still the copy"
    );

    let restored = dir.path().join("here").join("Restored.skrib");
    assert_eq!(
        putting_back(&s(&restored), false),
        OperationStatus::Completed
    );
    let record = record_at(&restored);
    assert!(
        !record.is_copy(),
        "put back as the project, it is the project"
    );
    let mut expected = record_at(&elsewhere);
    assert!(expected.settle_as_the_project());
    assert_eq!(record.shared, expected.shared);
    // From then on the session holds the project: a Save As of it is one of
    // the project.
    let after = dir.path().join("there").join("After.skrib");
    save_as(&s(&after)).expect("save as");
    assert!(!record_at(&after).is_copy());
}

/// The copy written while a save came in front of its mark, then the project
/// closed with nothing unsaved and opened again: the mark is not lost with the
/// session. Long after, once the record has forgotten the state, the copy still
/// compares against the state both went on from.
#[test]
fn a_waiting_mark_is_not_lost_by_closing_a_clean_project() {
    for is_folder in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let project = if is_folder {
            dir.path().join("Novel")
        } else {
            dir.path().join("Novel.skrib")
        };
        let here = Desk::create(&project, is_folder);
        here.write_scene(0, "Before the copy.");
        let before = skrib::read_bundle(&s(&here.path)).map(|b| lineage::state_fingerprint(&b));
        let copy = dir.path().join("for the laptop.skrib");
        let lock = disk_baseline::lock(&copy);
        let held = disk_baseline::guard(&lock);
        let mut mgr = LongOperationManager::new();
        let id = copies::write_shared_copy(
            &here.db,
            &here.hub,
            &mut mgr,
            &WriteSharedCopyDto {
                work_id: here.work_id(),
                file_name: s(&copy),
                replace: String::new(),
                media_root: String::new(),
                label: "the laptop".to_string(),
            },
        )
        .unwrap();
        let waited = std::time::Instant::now();
        while skrib::read_bundle(&s(&here.path))
            .map(|b| lineage::state_fingerprint(&b))
            .ok()
            == before.as_ref().ok().cloned()
        {
            assert!(waited.elapsed() < Duration::from_secs(60), "never saved");
            // Windows does not replace a file while it is read: the save, which
            // tries for two seconds, needs times when nobody reads it.
            std::thread::sleep(Duration::from_millis(150));
        }
        here.write_scene(1, "Typed while the copy was written.");
        here.save();
        drop(held);
        finished(&mgr, &id).expect("the copy is written");
        let written = copies::get_write_shared_copy_result(&mgr, &id)
            .unwrap()
            .unwrap();
        assert!(
            record_at(&here.path)
                .shared_mark(&written.fingerprint)
                .is_none()
        );

        // Closed with nothing unsaved, and opened again.
        works::close_work(
            &here.db,
            &here.hub,
            &work_management::CloseWorkDto {
                work_id: here.work_id(),
            },
        )
        .unwrap();
        assert!(
            record_at(&here.path)
                .shared_mark(&written.fingerprint)
                .is_some(),
            "{is_folder}: the mark is put down as the project closes"
        );
        if is_folder {
            assert_eq!(
                disk_baseline::folder_reasons_now(&here.path),
                None,
                "the folder's seal says what its record now is"
            );
        }
        let again = Desk::open(&here.path);
        for n in 0..(lineage::ANCESTRY_CAP + 8) {
            again.write_scene(0, &format!("Draft {n}."));
            again.save();
        }
        let record = record_at(&again.path);
        assert!(!record.ancestry.iter().any(|a| a.fp == written.fingerprint));
        assert!(record.shared_mark(&written.fingerprint).is_some());
        let elsewhere = Desk::open(&copy);
        elsewhere.write_scene(2, "Written on the laptop.");
        elsewhere.save();
        let seen = compare(&again, &again.path, &copy);
        assert_eq!(seen.relation, CopyRelation::BothChanged, "{is_folder}");
        assert_eq!(seen.base_kind, CopyBaseKind::Snapshot, "{is_folder}");
        if is_folder {
            assert_eq!(
                disk_baseline::folder_reasons_now(&again.path),
                None,
                "the folder is whole, its seal saying what its record now is"
            );
        }
    }
}

/// The folder is there when the copy is asked for, and gone after the project was
/// saved for it: the copy is not written ([`COPY_NOT_WRITTEN_TAG`], which says
/// nothing was written at its place), the project's file was saved, as any copy saves
/// it first, and holds no mark of a copy. `[shared-copy-no-folder]`, which says the
/// project's file was not written either, is only answered before that save.
#[test]
fn a_folder_gone_after_the_save_is_a_copy_not_written_of_a_saved_project() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    here.write_scene(0, "Typed and not saved.");
    let folder = dir.path().join("for the laptop");
    std::fs::create_dir(&folder).unwrap();
    let target = folder.join("Novel copy.skrib");
    let gone = folder.clone();
    let failed = copy_management::write_shared_copy_through(
        &here.db,
        &here.hub,
        &WriteSharedCopyDto {
            work_id: here.work_id(),
            file_name: s(&target),
            replace: String::new(),
            media_root: String::new(),
            label: "the laptop".into(),
        },
        Box::new(|_| {}),
        Box::new(move || std::fs::remove_dir(&gone).unwrap()),
    )
    .unwrap_err()
    .to_string();
    assert_eq!(
        common::refusal_tags::path_after(&failed, copy_management::COPY_NOT_WRITTEN_TAG),
        Some(s(&target)),
        "{failed}"
    );
    assert!(!folder.exists(), "no folder made");
    let saved = Desk::open(&here.path);
    let store = saved.db.get_store();
    assert!(
        store
            .contents
            .read()
            .unwrap()
            .values()
            .any(|c| c.data.contains("Typed and not saved.")),
        "the project was saved"
    );
    let state = state_at(&here.path);
    assert!(
        record_at(&here.path).shared_mark(&state).is_none(),
        "no mark"
    );
}

/// A save of the project that lands while it is read for a copy: the project is read
/// again, and the copy holds what that save wrote. When it happens at each read, the copy
/// is refused as one of a project not saved, and nothing is written.
#[test]
fn a_save_landing_while_a_copy_is_prepared_does_not_refuse_the_copy() {
    for each_time in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let here = Desk::create(&dir.path().join("Novel.skrib"), false);
        here.write_scene(0, "Typed since.");
        let work_id = here.work_id();
        let window = Desk {
            db: here.db.clone(),
            hub: here.hub.clone(),
            path: here.path.clone(),
        };
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let saves = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let landed = saves.clone();
        let progress = move |p: common::long_operation::OperationProgress| {
            // Said once at each reading, with the store frozen for it.
            let reading = p.percentage == 50.0;
            if !reading {
                return;
            }
            let before = calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if before > 0 && !each_time {
                return;
            }
            window.write_scene(0, &format!("Typed since, {before}."));
            let mut mgr = LongOperationManager::new();
            let dto = SaveWorkDto {
                work_id,
                ..Default::default()
            };
            let id = works::save_work(&window.db, &window.hub, &mut mgr, &dto).unwrap();
            finished(&mgr, &id).unwrap();
            landed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        };
        let target = dir.path().join("Novel copy.skrib");
        let written = copy_management::write_shared_copy_through(
            &here.db,
            &here.hub,
            &WriteSharedCopyDto {
                work_id,
                file_name: s(&target),
                replace: String::new(),
                media_root: String::new(),
                label: "the laptop".into(),
            },
            Box::new(progress),
            Box::new(|| {}),
        );
        assert!(saves.load(std::sync::atomic::Ordering::Relaxed) > 0);
        if each_time {
            let failed = written.unwrap_err().to_string();
            assert_eq!(
                common::refusal_tags::path_after(
                    &failed,
                    copy_management::COPY_SOURCE_NOT_SAVED_TAG
                ),
                Some(s(&here.path)),
                "{failed}"
            );
            assert!(!target.exists());
        } else {
            assert_eq!(written.unwrap().fingerprint, state_at(&here.path));
            assert_eq!(state_at(&target), state_at(&here.path));
        }
    }
}

/// A save with nothing new in it, read later than the copy was, that lands before the
/// project is marked leaves the very same file there: the mark was taken for written with
/// it, and was lost. It waits for the next save, and is put down then, or at the close.
#[test]
fn a_save_of_nothing_landing_before_the_mark_does_not_lose_it() {
    for (while_read, close) in [(true, false), (false, false), (true, true), (false, true)] {
        let case = format!("while read: {while_read}, close: {close}");
        let dir = tempfile::tempdir().unwrap();
        let here = Desk::create(&dir.path().join("Novel.skrib"), false);
        here.write_scene(0, "As it is.");
        here.save();
        let work_id = here.work_id();
        let (db, hub) = (here.db.clone(), here.hub.clone());
        let save_of_nothing = Arc::new(move || {
            let mut mgr = LongOperationManager::new();
            let dto = SaveWorkDto {
                work_id,
                ..Default::default()
            };
            let id = works::save_work(&db, &hub, &mut mgr, &dto).unwrap();
            finished(&mgr, &id).unwrap();
        });
        let (reading, after) = (save_of_nothing.clone(), save_of_nothing);
        copy_management::write_shared_copy_through(
            &here.db,
            &here.hub,
            &WriteSharedCopyDto {
                work_id,
                file_name: s(&dir.path().join("Novel copy.skrib")),
                replace: String::new(),
                media_root: String::new(),
                label: "the laptop".into(),
            },
            Box::new(move |p| {
                if while_read && p.percentage == 50.0 {
                    reading();
                }
            }),
            Box::new(move || {
                if !while_read {
                    after();
                }
            }),
        )
        .unwrap();
        if close {
            works::close_work(
                &here.db,
                &here.hub,
                &work_management::CloseWorkDto { work_id },
            )
            .unwrap();
        } else {
            here.save();
        }
        let state = state_at(&here.path);
        assert_eq!(
            record_at(&here.path)
                .shared_mark(&state)
                .map(|mark| mark.label.clone()),
            Some("the laptop".to_string()),
            "{case}"
        );
    }
}

/// What the folder of the place is, read through links: a link to a folder is that
/// folder, and the copy is written in it; a link to nothing, or to a file, is no folder,
/// refused before the project is saved.
#[cfg(unix)]
#[test]
fn the_folder_of_a_copy_is_read_through_links() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false);
    let real = dir.path().join("real folder");
    std::fs::create_dir(&real).unwrap();
    let to_folder = dir.path().join("link to a folder");
    std::os::unix::fs::symlink(&real, &to_folder).unwrap();
    let written = here.share(&to_folder.join("copy.skrib"));
    assert!(real.join("copy.skrib").is_file(), "{written:?}");

    let file = dir.path().join("a file");
    std::fs::write(&file, b"x").unwrap();
    for (name, points_at) in [
        ("link to nothing", dir.path().join("nothing here")),
        ("link to a file", file.clone()),
    ] {
        let link = dir.path().join(name);
        std::os::unix::fs::symlink(&points_at, &link).unwrap();
        let before = std::fs::read(&here.path).unwrap();
        let failed = here
            .try_share(&link.join("copy.skrib"), "the laptop", "")
            .unwrap_err();
        assert_eq!(
            common::refusal_tags::path_after(&failed, copy_management::COPY_NO_FOLDER_TAG),
            Some(s(&link)),
            "{name}: {failed}"
        );
        assert_eq!(
            std::fs::read(&here.path).unwrap(),
            before,
            "{name}: not saved"
        );
    }
}
