// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Two files of one project that both changed, brought together through the
//! controllers: what the merge would do, one text of it, and doing it.
//!
//! A `Desk` is one computer: its own store, on the project at a path. A copy
//! carried to another computer is a file opened by a second `Desk`.

use common::database::db_context::DbContext;
use common::entities::ContentRole;
use common::event::EventHub;
use common::long_operation::{LongOperationManager, OperationError, OperationStatus};
use copy_management::copy_management_controller as copies;
use copy_management::{
    AnalyzeCopyMergeDto, ApplyCopyMergeDto, CompareCopiesDto, CopyMergeAnalysis, CopyMergeBase,
    CopyMergeOutcome, CopyMergePlanDto, CopyMergeResultDto, CopyRelation, MergeRowTextsDto,
    MergeRowTextsResultDto, WriteSharedCopyDto,
};
use skrib_format::disk_state::{DiskState, probe};
use skrib_format::{self as skrib, SkribShape, lineage};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use work_management::work_management_controller as works;
use work_management::{LoadWorkDto, NewWorkDto, NewWorkTemplate, SaveWorkDto, disk_baseline};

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

    /// The scene texts of the open project, joined.
    fn scenes(&self) -> String {
        let store = self.db.get_store();
        let contents = store.contents.read().unwrap();
        let mut scenes: Vec<_> = contents
            .iter()
            .filter(|(_, c)| c.role == ContentRole::SceneText)
            .map(|(id, c)| (*id, c.data.clone()))
            .collect();
        scenes.sort();
        scenes
            .into_iter()
            .map(|(_, text)| text)
            .collect::<Vec<_>>()
            .join("\n--\n")
    }

    /// Write a copy of the open project at `to`, for another computer.
    fn share(&self, to: &Path) {
        let mut mgr = LongOperationManager::new();
        let id = copies::write_shared_copy(
            &self.db,
            &self.hub,
            &mut mgr,
            &WriteSharedCopyDto {
                work_id: self.work_id(),
                file_name: s(to),
                replace: String::new(),
                media_root: String::new(),
                label: "the laptop".to_string(),
            },
        )
        .unwrap();
        finished(&mgr, &id).expect("the copy");
    }
}

/// The scene texts of the project file at `path`, joined.
fn scenes_at(path: &Path) -> String {
    Desk::open(path).scenes()
}

fn relation(mine: &Path, other: &Path) -> CopyRelation {
    let desk = Desk::with(mine);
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
        .relation
}

fn try_analyze(mine: &Path, other: &Path) -> Result<CopyMergePlanDto, String> {
    let desk = Desk::with(mine);
    let mut mgr = LongOperationManager::new();
    let id = copies::analyze_copy_merge(
        &desk.db,
        &desk.hub,
        &mut mgr,
        &AnalyzeCopyMergeDto {
            mine_path: s(mine),
            other_path: s(other),
        },
    )
    .unwrap();
    finished(&mgr, &id)?;
    Ok(copies::get_analyze_copy_merge_result(&mgr, &id)
        .unwrap()
        .unwrap())
}

fn analyze(mine: &Path, other: &Path) -> CopyMergePlanDto {
    try_analyze(mine, other).expect("analyze")
}

fn texts(mine: &Path, other: &Path, row_key: &str, choice: &str) -> MergeRowTextsResultDto {
    let desk = Desk::with(mine);
    let mut mgr = LongOperationManager::new();
    let id = copies::merge_row_texts(
        &desk.db,
        &desk.hub,
        &mut mgr,
        &MergeRowTextsDto {
            mine_path: s(mine),
            other_path: s(other),
            row_key: row_key.to_string(),
            choice: choice.to_string(),
        },
    )
    .unwrap();
    finished(&mgr, &id).expect("row texts");
    copies::get_merge_row_texts_result(&mgr, &id)
        .unwrap()
        .unwrap()
}

/// The merge a plan leads to, each conflict answered by `answer` (a conflict
/// it answers with nothing takes its default, or stays unanswered).
fn merging(
    plan: &CopyMergePlanDto,
    mine: &Path,
    other: &Path,
    aside: &Path,
    answer: &dyn Fn(&str) -> Option<&'static str>,
) -> ApplyCopyMergeDto {
    let mut dto = ApplyCopyMergeDto {
        mine_path: s(mine),
        other_path: s(other),
        plan_fingerprint: plan.plan_fingerprint.clone(),
        aside_dir: s(aside),
        ..Default::default()
    };
    for (key, default) in plan.conflict_keys.iter().zip(&plan.conflict_defaults) {
        let choice = answer(key)
            .map(str::to_string)
            .or_else(|| Some(default.clone()).filter(|d| !d.is_empty()));
        if let Some(choice) = choice {
            dto.choice_keys.push(key.clone());
            dto.choices.push(choice);
        }
    }
    dto
}

fn try_apply(dto: &ApplyCopyMergeDto) -> Result<CopyMergeResultDto, String> {
    let desk = Desk::with(Path::new(&dto.mine_path));
    let mut mgr = LongOperationManager::new();
    let id = copies::apply_copy_merge(&desk.db, &desk.hub, &mut mgr, dto).unwrap();
    finished(&mgr, &id)?;
    Ok(copies::get_apply_copy_merge_result(&mgr, &id)
        .unwrap()
        .unwrap())
}

fn apply_through(
    dto: &ApplyCopyMergeDto,
    around: &dyn Fn(&mut copy_management::merging::Writing<'_>) -> anyhow::Result<()>,
) -> anyhow::Result<CopyMergeResultDto> {
    copy_management::merging::apply_through(dto, &|_| {}, &AtomicBool::new(false), around)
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

/// Two computers that each wrote in a scene of its own.
fn each_wrote_a_scene() -> (tempfile::TempDir, Desk, Desk) {
    let (dir, here, there) = two_computers();
    here.write_scene(0, "Written at the desk.");
    here.save();
    there.write_scene(1, "Written on the laptop.");
    there.save();
    (dir, here, there)
}

/// Two computers that each rewrote the same scene.
fn both_rewrote_a_scene() -> (tempfile::TempDir, Desk, Desk) {
    let (dir, here, there) = two_computers();
    here.write_scene(0, "Written at the desk.");
    here.save();
    there.write_scene(0, "Written on the laptop.");
    there.write_scene(1, "A scene only the laptop touched.");
    there.save();
    (dir, here, there)
}

// ── analyze_copy_merge ──────────────────────────────────────────────────────

#[test]
fn changes_in_different_texts_merge_with_nothing_to_decide() {
    let (_dir, here, there) = each_wrote_a_scene();
    let plan = analyze(&here.path, &there.path);
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
    assert_eq!(plan.base_kind, CopyMergeBase::Snapshot);
    assert!(plan.conflict_keys.is_empty(), "{:?}", plan.conflict_keys);
    assert_eq!(plan.plan_fingerprint.len(), 32);
    // One text of each side, and nothing else: mine is already in the
    // project, the other's is what the merge brings.
    let text_rows: Vec<&str> = plan
        .row_kinds
        .iter()
        .zip(&plan.row_classes)
        .filter(|(kind, _)| *kind == "text")
        .map(|(_, class)| class.as_str())
        .collect();
    assert_eq!(text_rows.len(), 2, "{plan:?}");
    assert!(text_rows.contains(&"mine") && text_rows.contains(&"other"));
    // The columns of the plan are of one length each.
    assert_eq!(plan.row_keys.len(), plan.row_kinds.len());
    assert_eq!(plan.row_keys.len(), plan.row_titles.len());
    assert_eq!(plan.row_keys.len(), plan.row_classes.len());
    // Reading a plan writes nothing.
    assert_eq!(relation(&here.path, &there.path), CopyRelation::BothChanged);
}

#[test]
fn the_same_text_rewritten_on_both_sides_is_a_question() {
    let (_dir, here, there) = both_rewrote_a_scene();
    let plan = analyze(&here.path, &there.path);
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
    assert_eq!(plan.conflict_keys.len(), 1, "{plan:?}");
    assert_eq!(plan.conflict_kinds, ["text"]);
    assert_eq!(
        plan.conflict_defaults,
        [""],
        "a text is never decided for the writer"
    );
    assert_eq!(plan.conflict_allowed, ["mine,other,both"]);
    let key = &plan.conflict_keys[0];
    assert_eq!(&plan.conflict_row_keys[0], key);
    let row = plan.row_keys.iter().position(|k| k == key).unwrap();
    assert_eq!(plan.row_classes[row], "conflict");

    // The two versions and the one both went on from.
    let seen = texts(&here.path, &there.path, key, "");
    assert!(seen.found && seen.has_base);
    assert!(seen.mine.contains("Written at the desk."));
    assert!(seen.other.contains("Written on the laptop."));
    assert!(!seen.base.contains("Written"));
    // And what each answer would leave in the project.
    let mine = texts(&here.path, &there.path, key, "mine");
    assert_eq!(mine.merged, mine.mine);
    let other = texts(&here.path, &there.path, key, "other");
    assert_eq!(other.merged, other.other);
    let both = texts(&here.path, &there.path, key, "both");
    assert!(both.merged.contains("Written at the desk."));
    assert!(both.merged.contains("Written on the laptop."));
    // A row the plan does not hold.
    assert!(!texts(&here.path, &there.path, "text/nothing/SceneText", "").found);
    // The same plan read twice has one name, whatever was asked in between.
    assert_eq!(
        analyze(&here.path, &there.path).plan_fingerprint,
        plan.plan_fingerprint
    );
}

#[test]
fn a_file_that_is_only_earlier_or_later_has_nothing_to_merge() {
    let (_dir, here, there) = two_computers();
    assert_eq!(
        analyze(&here.path, &there.path).outcome,
        CopyMergeAnalysis::NothingToMerge
    );
    there.write_scene(0, "Written on the laptop.");
    there.save();
    assert_eq!(
        analyze(&here.path, &there.path).outcome,
        CopyMergeAnalysis::NothingToMerge
    );
    assert_eq!(
        analyze(&there.path, &here.path).outcome,
        CopyMergeAnalysis::NothingToMerge
    );
}

#[test]
fn a_file_that_cannot_be_merged_is_an_answer() {
    let (dir, here, there) = each_wrote_a_scene();
    let broken = dir.path().join("broken.skrib");
    std::fs::write(&broken, b"not a project").unwrap();
    assert_eq!(
        analyze(&here.path, &broken).outcome,
        CopyMergeAnalysis::OtherUnreadable
    );
    assert_eq!(
        analyze(&here.path, &dir.path().join("nothing.skrib")).outcome,
        CopyMergeAnalysis::OtherUnreadable
    );
    let stranger = Desk::create(&dir.path().join("Another.skrib"), false);
    assert_eq!(
        analyze(&here.path, &stranger.path).outcome,
        CopyMergeAnalysis::DifferentProject
    );
    let later = later_version_of(&there.path, &dir.path().join("later"));
    assert_eq!(
        analyze(&here.path, &later).outcome,
        CopyMergeAnalysis::OtherNeedsNewerVersion
    );
    // A project kept as a folder is merged into, unless the folder is not
    // whole on this computer.
    let folder = as_folder(&here.path, &dir.path().join("as-folder"));
    assert_eq!(
        analyze(&folder, &there.path).outcome,
        CopyMergeAnalysis::Ready
    );
    a_save_from_elsewhere_has_begun_in(&folder);
    assert_eq!(
        analyze(&folder, &there.path).outcome,
        CopyMergeAnalysis::MineFolderNotWhole
    );
    // A file is not merged with itself.
    assert!(try_analyze(&here.path, &here.path).is_err());
}

fn as_folder(from: &Path, to: &Path) -> PathBuf {
    let mut bundle = skrib::read_bundle(&s(from)).unwrap();
    bundle.manifest.shape = skrib::ShapeTag::Folder;
    skrib::write_bundle(&s(to), SkribShape::ExplodedFolder, &bundle).unwrap();
    to.to_path_buf()
}

/// `folder` as a build that wrote no seal can leave it half written: an item names a tag
/// that is in no list.
fn made_doubtful(folder: &Path) {
    let _ = std::fs::remove_file(folder.join("seal.ron"));
    let _ = std::fs::remove_file(folder.join("lineage.ron"));
    let binders = std::fs::read_dir(folder.join("binders")).unwrap();
    let mut lists = binders.map(|b| b.unwrap().path().join("items.ron"));
    let list = lists
        .find(|l| std::fs::read_to_string(l).unwrap().contains("tag_ids: []"))
        .expect("an item without a tag");
    let text = std::fs::read_to_string(&list).unwrap();
    let text = text.replacen("tag_ids: []", "tag_ids: [987654]", 1);
    std::fs::write(&list, text).unwrap();
}

/// A copy kept as a folder whose tags may be wrong is not brought in: neither read into a
/// plan nor merged, under any of its names, and what may be wrong is said.
#[test]
fn a_copy_whose_links_may_be_wrong_is_not_merged() {
    let (dir, here, there) = each_wrote_a_scene();
    let folder = as_folder(&there.path, &dir.path().join("copy"));
    let plan = analyze(&here.path, &folder);
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
    made_doubtful(&folder);
    let mine = std::fs::read(&here.path).unwrap();
    let doubt = |failed: String| {
        let tag = copy_management::copies::COPY_DOUBTFUL_TAG;
        let reasons = common::refusal_tags::path_after(&failed, tag).expect(&failed);
        assert_eq!(reasons, r#"[{"kind":"doubtful","links":["tags"]}]"#);
    };
    for name in [folder.clone(), folder.join("project.skrib")] {
        doubt(try_analyze(&here.path, &name).unwrap_err());
        let aside = dir.path().join("aside");
        doubt(try_apply(&merging(&plan, &here.path, &name, &aside, &|_| None)).unwrap_err());
        assert!(!aside.exists());
    }
    assert_eq!(std::fs::read(&here.path).unwrap(), mine);
}

/// The seal another computer's save writes before its first file: the folder
/// may mix two saves until its last file has arrived.
fn a_save_from_elsewhere_has_begun_in(folder: &Path) {
    let listing = skrib::folder_state::Listing::scan(folder).unwrap();
    skrib::seal::write(
        folder,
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
}

fn later_version_of(from: &Path, to: &Path) -> PathBuf {
    as_folder(from, to);
    let manifest = to.join("project.skrib");
    let text = std::fs::read_to_string(&manifest).unwrap();
    let now = format!("format_version: {}", skrib::FORMAT_VERSION);
    assert!(text.contains(&now), "{text}");
    let mut text = text.replace(&now, "format_version: 9999");
    let key = "format_min_read_version: Some(";
    if let Some(start) = text.find(key) {
        let rest = &text[start + key.len()..];
        let end = rest.find(')').unwrap();
        text = format!("{}{key}9999{}", &text[..start], &rest[end..]);
    }
    std::fs::write(&manifest, text).unwrap();
    assert!(matches!(
        skrib::read_bundle(&s(to)),
        Err(skrib::SkribFormatError::TooNew { .. })
    ));
    to.to_path_buf()
}

// ── apply_copy_merge ────────────────────────────────────────────────────────

#[test]
fn the_merged_project_holds_both_and_both_files_are_kept_as_they_were() {
    let (dir, here, there) = each_wrote_a_scene();
    let mine_before = std::fs::read(&here.path).unwrap();
    let other_before = std::fs::read(&there.path).unwrap();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);

    let done = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| None)).unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    assert_eq!(done.output_path, s(&here.path));

    // Both files, byte for byte, and listed as versions of this project.
    let kept_mine = PathBuf::from(&done.mine_aside_path);
    let kept_other = PathBuf::from(&done.other_aside_path);
    assert_ne!(kept_mine, kept_other);
    assert_eq!(std::fs::read(&kept_mine).unwrap(), mine_before);
    assert_eq!(std::fs::read(&kept_other).unwrap(), other_before);
    assert_eq!(disk_baseline::read_origin(&kept_mine), Some(s(&here.path)));
    assert_eq!(disk_baseline::read_origin(&kept_other), Some(s(&here.path)));
    // The other file itself is not touched.
    assert_eq!(std::fs::read(&there.path).unwrap(), other_before);

    // The project opens, and holds what each side wrote.
    let merged = scenes_at(&here.path);
    assert!(merged.contains("Written at the desk."), "{merged}");
    assert!(merged.contains("Written on the laptop."), "{merged}");

    // Each source is now an earlier state of the merged project, from either
    // side, and so is the copy kept of each.
    assert_eq!(relation(&here.path, &there.path), CopyRelation::MineIsNewer);
    assert_eq!(
        relation(&there.path, &here.path),
        CopyRelation::OtherIsNewer
    );
    assert_eq!(relation(&here.path, &kept_mine), CopyRelation::MineIsNewer);
    assert_eq!(relation(&here.path, &kept_other), CopyRelation::MineIsNewer);
    assert_eq!(
        analyze(&here.path, &there.path).outcome,
        CopyMergeAnalysis::NothingToMerge
    );
    // The record names the line it took in.
    assert!(!record_at(&here.path).merged.is_empty());
}

#[test]
fn a_merged_project_is_saved_and_merged_again_without_asking_twice() {
    let (dir, _here, there) = both_rewrote_a_scene();
    let here_path = dir.path().join("here").join("Novel.skrib");
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here_path, &there.path);
    let done = try_apply(&merging(&plan, &here_path, &there.path, &aside, &|_| {
        Some("mine")
    }))
    .unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    let merged = scenes_at(&here_path);
    assert!(merged.contains("Written at the desk."));
    assert!(!merged.contains("Written on the laptop."));
    assert!(merged.contains("A scene only the laptop touched."));

    // The laptop goes on from the file that was merged, the desk from the
    // merged project.
    there.write_scene(2, "The laptop, after the merge.");
    there.save();
    let here = Desk::open(&here_path);
    here.write_scene(1, "The desk, after the merge.");
    here.save();

    // What was decided is not asked again: the text the laptop lost at the
    // first merge is not a change of its own since.
    let again = analyze(&here_path, &there.path);
    assert_eq!(again.outcome, CopyMergeAnalysis::Ready);
    assert_eq!(again.base_kind, CopyMergeBase::Snapshot);
    assert!(again.conflict_keys.is_empty(), "{again:?}");
    let done = try_apply(&merging(&again, &here_path, &there.path, &aside, &|_| None)).unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    let merged = scenes_at(&here_path);
    assert!(merged.contains("Written at the desk."), "{merged}");
    assert!(!merged.contains("Written on the laptop."), "{merged}");
    assert!(merged.contains("The desk, after the merge."), "{merged}");
    assert!(merged.contains("The laptop, after the merge."), "{merged}");
    assert_eq!(relation(&here_path, &there.path), CopyRelation::MineIsNewer);
}

#[test]
fn the_same_two_files_merged_on_each_computer_give_the_same_project() {
    let (dir, here, there) = each_wrote_a_scene();
    // Each computer holds the other's file as it was.
    let from_there = dir.path().join("here").join("from the laptop.skrib");
    let from_here = dir.path().join("there").join("from the desk.skrib");
    std::fs::copy(&there.path, &from_there).unwrap();
    std::fs::copy(&here.path, &from_here).unwrap();
    let aside = dir.path().join("set-aside");

    let plan = analyze(&here.path, &from_there);
    let done = try_apply(&merging(&plan, &here.path, &from_there, &aside, &|_| None)).unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    let plan = analyze(&there.path, &from_here);
    let done = try_apply(&merging(&plan, &there.path, &from_here, &aside, &|_| None)).unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);

    assert_eq!(relation(&here.path, &there.path), CopyRelation::Identical);
    assert_eq!(
        analyze(&here.path, &there.path).outcome,
        CopyMergeAnalysis::NothingToMerge
    );
}

#[test]
fn a_text_conflict_left_unanswered_writes_nothing() {
    let (dir, here, there) = both_rewrote_a_scene();
    let mine_before = std::fs::read(&here.path).unwrap();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);

    let done = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| None)).unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Unanswered);
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert!(files_in(&aside).is_empty());

    // An answer that is not one is an error, not a guess.
    let mut dto = merging(&plan, &here.path, &there.path, &aside, &|_| Some("both"));
    dto.choices[0] = "whichever".to_string();
    assert!(try_apply(&dto).is_err());
    let mut dto = merging(&plan, &here.path, &there.path, &aside, &|_| Some("both"));
    dto.choices.clear();
    assert!(try_apply(&dto).is_err());
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert!(files_in(&aside).is_empty());

    // Both kept: neither text is lost.
    let done = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| {
        Some("both")
    }))
    .unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    let merged = scenes_at(&here.path);
    assert!(merged.contains("Written at the desk."), "{merged}");
    assert!(merged.contains("Written on the laptop."), "{merged}");
}

#[test]
fn the_text_an_answer_leaves_out_stays_in_the_history_of_the_project() {
    let (dir, here, there) = both_rewrote_a_scene();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let done = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| {
        Some("mine")
    }))
    .unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    let bundle = skrib::read_bundle(&s(&here.path)).unwrap();
    let kept = format!("{:?}", bundle.history);
    assert!(kept.contains("Written on the laptop."), "{kept}");
}

#[test]
fn a_plan_made_before_either_file_changed_is_not_applied() {
    let (dir, here, there) = each_wrote_a_scene();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);

    // The other file is saved again.
    there.write_scene(2, "One more on the laptop.");
    there.save();
    let mine_before = std::fs::read(&here.path).unwrap();
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    assert_eq!(
        try_apply(&dto).unwrap().outcome,
        CopyMergeOutcome::PlanChanged
    );
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert!(files_in(&aside).is_empty());

    // Mine is saved again.
    let plan = analyze(&here.path, &there.path);
    here.write_scene(0, "Written at the desk, twice.");
    here.save();
    let mine_before = std::fs::read(&here.path).unwrap();
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    assert_eq!(
        try_apply(&dto).unwrap().outcome,
        CopyMergeOutcome::PlanChanged
    );
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);

    // The file the window holds is named, and is no longer the one there.
    let plan = analyze(&here.path, &there.path);
    let mut dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    dto.replace = "0".repeat(64);
    assert_eq!(
        try_apply(&dto).unwrap().outcome,
        CopyMergeOutcome::MineChanged
    );
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert!(files_in(&aside).is_empty());
    dto.replace = digest_of(&here.path);
    assert_eq!(try_apply(&dto).unwrap().outcome, CopyMergeOutcome::Merged);
}

#[test]
fn a_file_that_cannot_be_merged_replaces_nothing() {
    let (dir, here, there) = each_wrote_a_scene();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let mine_before = std::fs::read(&here.path).unwrap();
    let with_other = |other: &Path| {
        let dto = merging(&plan, &here.path, other, &aside, &|_| None);
        try_apply(&dto).unwrap().outcome
    };

    let broken = dir.path().join("broken.skrib");
    std::fs::write(&broken, b"not a project").unwrap();
    assert_eq!(with_other(&broken), CopyMergeOutcome::OtherUnreadable);
    let stranger = Desk::create(&dir.path().join("Another.skrib"), false);
    assert_eq!(
        with_other(&stranger.path),
        CopyMergeOutcome::DifferentProject
    );
    let later = later_version_of(&there.path, &dir.path().join("later"));
    assert_eq!(with_other(&later), CopyMergeOutcome::OtherNeedsNewerVersion);

    let gone = merging(
        &plan,
        &dir.path().join("gone.skrib"),
        &there.path,
        &aside,
        &|_| None,
    );
    assert_eq!(
        try_apply(&gone).unwrap().outcome,
        CopyMergeOutcome::TargetMissing
    );
    let folder = as_folder(&here.path, &dir.path().join("as-folder"));
    a_save_from_elsewhere_has_begun_in(&folder);
    let before = skrib::folder_state::Listing::scan(&folder).unwrap();
    let onto_folder = merging(&plan, &folder, &there.path, &aside, &|_| None);
    assert_eq!(
        try_apply(&onto_folder).unwrap().outcome,
        CopyMergeOutcome::TargetFolderNotWhole
    );
    assert!(
        before
            .diff(&skrib::folder_state::Listing::scan(&folder).unwrap())
            .is_empty()
    );
    let mut nowhere = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    nowhere.aside_dir.clear();
    assert!(try_apply(&nowhere).is_err());

    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert!(files_in(&aside).is_empty(), "{:?}", files_in(&aside));
}

/// A copy kept as a folder is set aside as a folder, whole: what no list of
/// the project names (a photograph kept in it, a hidden note) is in what is
/// kept, so the notice that names it as the version kept tells the truth.
#[test]
fn a_copy_kept_as_a_folder_is_merged_and_set_aside_whole() {
    let (dir, here, there) = each_wrote_a_scene();
    let folder = as_folder(&there.path, &dir.path().join("there").join("as-folder"));
    std::fs::create_dir_all(folder.join("research")).unwrap();
    std::fs::write(folder.join("research").join("photo.jpg"), b"a photograph").unwrap();
    std::fs::write(folder.join(".notes"), b"hidden").unwrap();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &folder);
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
    let done = try_apply(&merging(&plan, &here.path, &folder, &aside, &|_| None)).unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    let kept = PathBuf::from(&done.other_aside_path);
    assert!(kept.is_dir(), "{}", kept.display());
    assert!(kept.starts_with(&aside));
    assert_eq!(
        std::fs::read(kept.join("research").join("photo.jpg")).unwrap(),
        b"a photograph"
    );
    assert_eq!(std::fs::read(kept.join(".notes")).unwrap(), b"hidden");
    assert_eq!(relation(&kept, &folder), CopyRelation::Identical);
    assert!(scenes_at(&here.path).contains("Written on the laptop."));
}

/// A copy kept as a folder that cannot be kept whole (here a special file
/// in it that no copy can hold) stops the merge before anything is replaced,
/// and the error says so by its tag, which the window words.
#[cfg(unix)]
#[test]
fn a_copy_kept_as_a_folder_that_cannot_be_kept_whole_stops_the_merge() {
    let (dir, here, there) = each_wrote_a_scene();
    let folder = as_folder(&there.path, &dir.path().join("there").join("as-folder"));
    let mine_before = std::fs::read(&here.path).unwrap();
    let pipe = folder.join("a-pipe");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap();
    assert!(made.success());
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &folder);
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
    let error = try_apply(&merging(&plan, &here.path, &folder, &aside, &|_| None)).unwrap_err();
    assert!(
        error.contains(&common::refusal_tags::with_path(
            copy_management::copies::KEEP_FAILED_TAG,
            &folder.display().to_string()
        )),
        "{error}"
    );
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert!(files_in(&aside).is_empty(), "{:?}", files_in(&aside));
}

// ── What a merge stopped midway leaves ──────────────────────────────────────

/// A write that fails before its rename: the project is as it was, and no
/// copy is kept of files that are still there.
#[test]
fn a_merge_whose_write_fails_before_its_rename_changes_nothing() {
    let (dir, here, there) = each_wrote_a_scene();
    let mine_before = std::fs::read(&here.path).unwrap();
    let other_before = std::fs::read(&there.path).unwrap();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);

    let failed =
        apply_through(&dto, &|_write| anyhow::bail!("no space left on device")).unwrap_err();
    assert!(
        format!("{failed:#}").contains("no space left"),
        "{failed:#}"
    );
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert_eq!(std::fs::read(&there.path).unwrap(), other_before);
    assert!(files_in(&aside).is_empty(), "{:?}", files_in(&aside));
    // And the merge can be made again, from the same plan.
    assert_eq!(try_apply(&dto).unwrap().outcome, CopyMergeOutcome::Merged);
}

/// A write that fails once its rename is done: the merged project is in
/// place, whole, and both files are kept.
#[test]
fn a_merge_whose_write_fails_after_its_rename_is_in_place_with_both_kept() {
    let (dir, here, there) = each_wrote_a_scene();
    let mine_before = std::fs::read(&here.path).unwrap();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);

    let done = apply_through(&dto, &|write| {
        write()?;
        anyhow::bail!("fsyncing directory: input/output error")
    })
    .expect("the merged project is in place and reads");
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    assert_eq!(
        std::fs::read(PathBuf::from(&done.mine_aside_path)).unwrap(),
        mine_before
    );
    assert!(scenes_at(&here.path).contains("Written on the laptop."));
}

/// The same failure over a project that then does not read: an error, which
/// names the copy kept of mine.
#[test]
fn a_merge_that_leaves_a_project_that_does_not_read_says_where_mine_is_kept() {
    let (dir, here, there) = each_wrote_a_scene();
    let mine_before = std::fs::read(&here.path).unwrap();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);

    let failed = apply_through(&dto, &|write| {
        write()?;
        std::fs::write(&here.path, b"cut short").unwrap();
        anyhow::bail!("input/output error")
    })
    .unwrap_err();
    let said = failed.to_string();
    let kept = PathBuf::from(
        common::refusal_tags::path_after(&said, copy_management::copies::KEPT_AT_TAG)
            .expect("the message names the copy kept"),
    );
    // Read with its causes after it, the text names the same path.
    let with_causes = format!("{failed:#}");
    assert!(with_causes.contains("input/output error"));
    assert_eq!(
        common::refusal_tags::path_after(&with_causes, copy_management::copies::KEPT_AT_TAG),
        Some(kept.to_string_lossy().into_owned())
    );
    assert_eq!(std::fs::read(&kept).unwrap(), mine_before);
    // The other file's copy is kept too.
    let skribs = files_in(&aside)
        .into_iter()
        .filter(|f| f.extension().is_some_and(|e| e == "skrib"))
        .count();
    assert_eq!(skribs, 2);
}

/// A project replaced by another program between the reading and the rename
/// (a sync service; a save of this program waits for the path's lock): it is
/// left as that program wrote it.
#[test]
fn a_project_that_changes_while_it_is_merged_is_left_alone() {
    let (dir, here, there) = each_wrote_a_scene();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    let mine_before = std::fs::read(&here.path).unwrap();
    let arrived = std::fs::read(&there.path).unwrap();

    let done = apply_through(&dto, &|write| {
        std::fs::write(&here.path, &arrived).unwrap();
        write()
    })
    .unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::MineChanged);
    assert!(done.output_path.is_empty());
    assert_eq!(std::fs::read(&here.path).unwrap(), arrived);
    // The file that was read is nowhere else any more: its copy stays.
    assert_eq!(
        std::fs::read(PathBuf::from(&done.mine_aside_path)).unwrap(),
        mine_before
    );
}

/// A merge the writer stops: nothing is written, nothing is kept.
#[test]
fn a_merge_stopped_by_its_cancel_flag_changes_nothing() {
    let (dir, here, there) = each_wrote_a_scene();
    let mine_before = std::fs::read(&here.path).unwrap();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    let failed =
        copy_management::merging::apply_through(&dto, &|_| {}, &AtomicBool::new(true), &|write| {
            write()
        })
        .unwrap_err();
    assert!(
        format!("{failed:#}").contains(copy_management::copies::CANCELLED_TAG),
        "{failed:#}"
    );
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert!(files_in(&aside).is_empty());
}

// ── A project kept as a folder ──────────────────────────────────────────────

fn state_at(path: &Path) -> String {
    lineage::state_fingerprint(&skrib::read_bundle(&s(path)).unwrap())
}

/// A project kept as a folder on one computer and a copy of it opened on
/// another, each having written a scene of its own.
fn a_folder_and_its_copy() -> (tempfile::TempDir, Desk, Desk) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("here")).unwrap();
    std::fs::create_dir_all(dir.path().join("there")).unwrap();
    let here = Desk::create(&dir.path().join("here").join("Novel"), true);
    let copy = dir.path().join("there").join("Novel.skrib");
    here.share(&copy);
    let there = Desk::open(&copy);
    here.write_scene(0, "Written at the desk.");
    here.save();
    there.write_scene(1, "Written on the laptop.");
    there.save();
    (dir, here, there)
}

/// What a swap leaves beside the project while it runs.
fn left_beside(project: &Path) -> Vec<String> {
    let mut names: Vec<String> = files_in(project.parent().unwrap())
        .into_iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| n.starts_with(".~skrib-swap-") && !n.ends_with(".lock"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_project_kept_as_a_folder_is_merged_as_a_whole_and_stays_a_folder() {
    let (dir, here, there) = a_folder_and_its_copy();
    let mine_before = state_at(&here.path);
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
    let done = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| None)).unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);

    assert!(here.path.join("project.skrib").is_file(), "still a folder");
    let merged = scenes_at(&here.path);
    assert!(merged.contains("Written at the desk."), "{merged}");
    assert!(merged.contains("Written on the laptop."), "{merged}");
    assert!(
        left_beside(&here.path).is_empty(),
        "{:?}",
        left_beside(&here.path)
    );

    // The folder that was in place is kept as it was, and the copy too.
    let kept_mine = PathBuf::from(&done.mine_aside_path);
    assert!(kept_mine.is_dir() && kept_mine.starts_with(&aside));
    assert_eq!(state_at(&kept_mine), mine_before);
    assert_eq!(
        disk_baseline::read_origin(&kept_mine).as_deref(),
        Some(s(&here.path).as_str())
    );
    let kept_other = PathBuf::from(&done.other_aside_path);
    assert_eq!(
        std::fs::read(&kept_other).unwrap(),
        std::fs::read(&there.path).unwrap()
    );

    // The folder in place is one a session opens for writing and saves into.
    assert_eq!(disk_baseline::folder_reasons_now(&here.path), None);
    let again = Desk::open(&here.path);
    again.write_scene(0, "Written after the merge.");
    again.save();
    assert!(scenes_at(&here.path).contains("Written after the merge."));
    // And the copy is behind it now, with nothing to merge.
    assert_eq!(relation(&here.path, &there.path), CopyRelation::MineIsNewer);
}

#[test]
fn a_file_the_writer_kept_in_the_folder_is_carried_into_the_merged_one() {
    let (dir, here, there) = a_folder_and_its_copy();
    // A file no list of the project names, which a session's writer kept: the
    // seal of the next save says so.
    let listing = {
        std::fs::write(here.path.join("notes-to-self.txt"), "do not lose").unwrap();
        skrib::folder_state::Listing::scan(&here.path).unwrap()
    };
    skrib::seal::write(
        &here.path,
        &skrib::seal::Seal::new(
            skrib::seal::SealState::Complete,
            &disk_baseline::identity(),
            &listing,
            Vec::new(),
            &["notes-to-self.txt".to_string()].into_iter().collect(),
        ),
    )
    .unwrap();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
    let done = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| None)).unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    assert_eq!(
        std::fs::read_to_string(here.path.join("notes-to-self.txt")).unwrap(),
        "do not lose"
    );
    assert_eq!(disk_baseline::folder_reasons_now(&here.path), None);
}

#[test]
fn a_folder_that_changes_while_it_is_merged_is_left_alone() {
    let (dir, here, there) = a_folder_and_its_copy();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    let stray = here.path.join("arrived-meanwhile.txt");
    let done = copy_management::merging::apply_stepping(
        &dto,
        &|_| {},
        &AtomicBool::new(false),
        &mut |step| {
            // As a sync service would, once the merged project is written and
            // before it is put in place.
            if step == work_management::folder_swap::Step::NewWritten {
                std::fs::write(&stray, "from elsewhere").unwrap();
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::MineChanged);
    assert!(stray.is_file());
    assert!(!scenes_at(&here.path).contains("Written on the laptop."));
    assert!(left_beside(&here.path).is_empty());
    assert!(files_in(&aside).is_empty(), "{:?}", files_in(&aside));
}

/// A merge into a folder, cut at `step` as a power cut would.
fn cut_at(
    step: work_management::folder_swap::Step,
) -> (tempfile::TempDir, Desk, Desk, ApplyCopyMergeDto, String) {
    let (dir, here, there) = a_folder_and_its_copy();
    let mine_before = state_at(&here.path);
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    let cut = copy_management::merging::apply_stepping(
        &dto,
        &|_| {},
        &AtomicBool::new(false),
        &mut |at| {
            if at == step {
                Err(anyhow::Error::new(
                    work_management::folder_swap::Interrupted,
                ))
            } else {
                Ok(())
            }
        },
    );
    assert!(cut.is_err(), "the merge was to stop at {step:?}");
    (dir, here, there, dto, mine_before)
}

#[test]
fn a_merge_into_a_folder_cut_before_the_folder_moved_is_undone() {
    use work_management::folder_swap::{Recovered, Step, recover};
    for step in [Step::NewWritten, Step::Noted] {
        let (_dir, here, there, dto, mine_before) = cut_at(step);
        // The project never moved.
        assert_eq!(state_at(&here.path), mine_before, "{step:?}");
        let found = recover(&here.path).unwrap();
        match step {
            // No note yet: nothing says a swap began.
            Step::NewWritten => assert_eq!(found, Recovered::Nothing),
            _ => {
                assert_eq!(found, Recovered::RolledBack);
                assert!(left_beside(&here.path).is_empty());
            }
        }
        assert_eq!(state_at(&here.path), mine_before, "{step:?}");
        // And the merge is asked for again, and done.
        let plan = analyze(&here.path, &there.path);
        assert_eq!(plan.plan_fingerprint, dto.plan_fingerprint, "{step:?}");
        let done = try_apply(&dto).unwrap();
        assert_eq!(done.outcome, CopyMergeOutcome::Merged, "{step:?}");
        assert!(left_beside(&here.path).is_empty(), "{step:?}");
        assert!(scenes_at(&here.path).contains("Written on the laptop."));
    }
}

#[test]
fn a_merge_into_a_folder_cut_after_the_folder_moved_is_finished() {
    use work_management::folder_swap::{Recovered, Step, recover};
    for step in [Step::OldAside, Step::NewInPlace, Step::OldKept] {
        let (_dir, here, _there, dto, mine_before) = cut_at(step);
        assert_eq!(
            here.path.exists(),
            step != Step::OldAside,
            "between the two renames nothing is at the project's place"
        );
        let found = recover(&here.path).unwrap();
        let Recovered::Finished { kept_old } = found else {
            panic!("{step:?}: {found:?}");
        };
        assert!(left_beside(&here.path).is_empty(), "{step:?}");
        let merged = scenes_at(&here.path);
        assert!(
            merged.contains("Written at the desk."),
            "{step:?}: {merged}"
        );
        assert!(
            merged.contains("Written on the laptop."),
            "{step:?}: {merged}"
        );
        assert_eq!(disk_baseline::folder_reasons_now(&here.path), None);
        // The folder that was in place is kept, whichever step put it there.
        let kept: Vec<PathBuf> = match kept_old {
            Some(kept) => vec![kept],
            None => files_in(Path::new(&dto.aside_dir))
                .into_iter()
                .filter(|p| p.is_dir())
                .collect(),
        };
        assert_eq!(kept.len(), 1, "{step:?}: {kept:?}");
        assert_eq!(state_at(&kept[0]), mine_before, "{step:?}");
        // Nothing more to put right.
        assert_eq!(recover(&here.path).unwrap(), Recovered::Nothing);
    }
}

#[test]
fn a_swap_cut_between_its_renames_is_undone_when_the_new_folder_does_not_read() {
    use work_management::folder_swap::{Recovered, Step, recover};
    let (_dir, here, _there, _dto, mine_before) = cut_at(Step::OldAside);
    let new = here.path.parent().unwrap().join(".~skrib-swap-Novel.new");
    std::fs::remove_file(new.join("project.skrib")).unwrap();
    assert_eq!(recover(&here.path).unwrap(), Recovered::RolledBack);
    assert_eq!(state_at(&here.path), mine_before);
    assert!(left_beside(&here.path).is_empty());
}

/// Opening, comparing and analysing each put an interrupted swap right
/// before they look at the project.
#[test]
fn the_next_look_at_the_project_puts_an_interrupted_swap_right() {
    use work_management::folder_swap::Step;
    // Opened.
    let (_dir, here, _there, _dto, _) = cut_at(Step::OldAside);
    assert!(!here.path.exists());
    let opened = Desk::open(&here.path);
    assert!(opened.scenes().contains("Written on the laptop."));
    assert!(left_beside(&here.path).is_empty());
    // Compared.
    let (_dir, here, there, _dto, _) = cut_at(Step::OldAside);
    assert_eq!(relation(&here.path, &there.path), CopyRelation::MineIsNewer);
    assert!(left_beside(&here.path).is_empty());
    // Analysed: undone, so the merge is still to do.
    let (_dir, here, there, dto, _) = cut_at(Step::Noted);
    let plan = analyze(&here.path, &there.path);
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
    assert_eq!(plan.plan_fingerprint, dto.plan_fingerprint);
    assert!(left_beside(&here.path).is_empty());
}

#[test]
fn a_folder_reached_through_a_link_or_holding_the_copy_is_refused_with_the_reason() {
    let (dir, here, there) = a_folder_and_its_copy();
    let aside = dir.path().join("set-aside");
    // The copy lies inside the folder that would be moved.
    let inside = here.path.join("copy.skrib");
    std::fs::copy(&there.path, &inside).unwrap();
    let plan = analyze(&here.path, &inside);
    let error = try_apply(&merging(&plan, &here.path, &inside, &aside, &|_| None)).unwrap_err();
    assert_eq!(
        error,
        common::refusal_tags::with_path(
            copy_management::copies::INSIDE_TAG,
            &inside.display().to_string()
        )
    );
    std::fs::remove_file(&inside).unwrap();
    // The place versions are kept in lies inside it.
    let plan = analyze(&here.path, &there.path);
    let within = here.path.join("kept");
    std::fs::create_dir_all(&within).unwrap();
    let error =
        try_apply(&merging(&plan, &here.path, &there.path, &within, &|_| None)).unwrap_err();
    assert_eq!(
        error,
        common::refusal_tags::with_path(
            copy_management::copies::CANNOT_SWAP_TAG,
            &here.path.display().to_string()
        )
    );
    std::fs::remove_dir(&within).unwrap();
    #[cfg(unix)]
    {
        let link = dir.path().join("here").join("Linked");
        std::os::unix::fs::symlink(&here.path, &link).unwrap();
        let plan = analyze(&link, &there.path);
        assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
        let error = try_apply(&merging(&plan, &link, &there.path, &aside, &|_| None)).unwrap_err();
        assert_eq!(
            error,
            common::refusal_tags::with_path(
                copy_management::copies::CANNOT_SWAP_TAG,
                &link.display().to_string()
            )
        );
    }
    assert!(!scenes_at(&here.path).contains("Written on the laptop."));
    assert!(left_beside(&here.path).is_empty());
}

/// An answer the writer never gave is not taken from a default: every
/// conflict of the plan has to come with its answer.
#[test]
fn a_conflict_whose_answer_was_not_sent_writes_nothing() {
    let (dir, here, there) = two_computers();
    // Each renames the first scene: a conflict with a default.
    let rename = |desk: &Desk, title: &str| {
        let store = desk.db.get_store();
        let mut items = store.binder_items.write().unwrap();
        let id = *items.keys().min().unwrap();
        let mut item = items.get(&id).cloned().unwrap();
        item.title = title.to_string();
        items.insert(id, item);
    };
    rename(&here, "Named at the desk");
    here.save();
    rename(&there, "Named on the laptop");
    there.save();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
    assert!(!plan.conflict_keys.is_empty());
    assert!(plan.conflict_defaults.iter().all(|d| !d.is_empty()));
    let mine_before = std::fs::read(&here.path).unwrap();

    let mut unsent = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    unsent.choice_keys.clear();
    unsent.choices.clear();
    assert_eq!(
        try_apply(&unsent).unwrap().outcome,
        CopyMergeOutcome::Unanswered
    );
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert!(files_in(&aside).is_empty());

    let sent = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    assert_eq!(try_apply(&sent).unwrap().outcome, CopyMergeOutcome::Merged);
}

/// The copy brought in is moved or removed while the merge runs, and the
/// write then fails: the copy kept of it is the only one left, and stays. The
/// error says so by the tag of a kept copy of what was brought in, never by
/// the one that says the project's own file is no longer the one in place:
/// the project is as it was.
#[test]
fn a_failed_merge_keeps_the_copy_of_a_file_that_is_no_longer_there() {
    let (dir, here, there) = each_wrote_a_scene();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    let other_before = std::fs::read(&there.path).unwrap();
    let mine_before = std::fs::read(&here.path).unwrap();
    let gone = there.path.clone();
    let error = apply_through(&dto, &|_write| {
        std::fs::remove_file(&gone).unwrap();
        anyhow::bail!("the disk is full")
    })
    .unwrap_err();
    let with_causes = format!("{error:#}");
    let error = error.to_string();
    let tag = copy_management::copies::INCOMING_KEPT_AT_TAG;
    let kept = PathBuf::from(
        common::refusal_tags::path_after(&error, tag).unwrap_or_else(|| panic!("{error}")),
    );
    assert_eq!(
        common::refusal_tags::path_after(&error, copy_management::copies::KEPT_AT_TAG),
        None,
        "{error}"
    );
    // What stopped the merge is the cause, after the path.
    assert!(with_causes.contains("the disk is full"), "{with_causes}");
    assert_eq!(std::fs::read(&kept).unwrap(), other_before);
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    // Only that one is kept: the project is still there.
    let files: Vec<PathBuf> = files_in(&aside)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "skrib"))
        .collect();
    assert_eq!(files, vec![kept]);
}

// ── How long it takes, and what it adds to the file ─────────────────────────

/// A text of about `words` words in paragraphs of a hundred, each paragraph
/// its own: `tag` and the paragraph's number are in every one.
fn long_text(tag: &str, words: usize) -> String {
    (0..words / 100)
        .map(|p| {
            let mut paragraph = format!("{tag} paragraph {p}:");
            for w in 0..97 {
                paragraph.push_str(&format!(" word{}", (p * 31 + w * 7) % 4999));
            }
            paragraph
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// `text` with its `nth` paragraph rewritten.
fn with_paragraph(text: &str, nth: usize, new: &str) -> String {
    let mut paragraphs: Vec<&str> = text.split("\n\n").collect();
    paragraphs[nth] = new;
    paragraphs.join("\n\n")
}

/// The size on disk of a project, a file or a folder.
fn size_of(path: &Path) -> u64 {
    if path.is_file() {
        return std::fs::metadata(path).unwrap().len();
    }
    std::fs::read_dir(path)
        .unwrap()
        .map(|e| size_of(&e.unwrap().path()))
        .sum()
}

/// A measurement, not a check of behaviour: a project of 300,000 words (twenty
/// scenes of 15,000), a copy of it, both rewritten in the same five scenes
/// (other paragraphs) and each in two scenes of its own, brought together.
/// Run with `--ignored --nocapture`; it prints the times and the sizes.
#[test]
#[ignore = "a measurement: run it by name with --ignored --nocapture"]
fn measure_bringing_together_a_project_of_300_000_words() {
    for is_folder in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("here")).unwrap();
        std::fs::create_dir_all(dir.path().join("there")).unwrap();
        let name = if is_folder { "Novel" } else { "Novel.skrib" };
        let here = Desk::create(&dir.path().join("here").join(name), is_folder);
        let scenes: Vec<String> = (0..20)
            .map(|n| long_text(&format!("Scene {n}"), 15_000))
            .collect();
        for (n, text) in scenes.iter().enumerate() {
            here.write_scene(n, text);
        }
        here.save();
        let words: usize = scenes.iter().map(|t| t.split_whitespace().count()).sum();
        let saved = size_of(&here.path);

        let copy = dir.path().join("there").join("Novel.skrib");
        here.share(&copy);
        let shared = (size_of(&here.path), size_of(&copy));
        let there = Desk::open(&copy);
        for (n, scene) in scenes.iter().enumerate().take(5) {
            here.write_scene(n, &with_paragraph(scene, 3, "Rewritten at the desk."));
            there.write_scene(n, &with_paragraph(scene, 90, "Rewritten on the laptop."));
        }
        for n in 5..7 {
            here.write_scene(n, &with_paragraph(&scenes[n], 10, "Only the desk."));
            there.write_scene(
                n + 2,
                &with_paragraph(&scenes[n + 2], 10, "Only the laptop."),
            );
        }
        here.save();
        there.save();
        let before = (size_of(&here.path), size_of(&there.path));

        let started = std::time::Instant::now();
        let seen = relation(&here.path, &there.path);
        let compared = started.elapsed();
        assert_eq!(seen, CopyRelation::BothChanged);

        let started = std::time::Instant::now();
        let plan = analyze(&here.path, &there.path);
        let analyzed = started.elapsed();
        assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
        assert!(plan.conflict_keys.is_empty(), "{:?}", plan.conflict_keys);

        let aside = dir.path().join("set-aside");
        let started = std::time::Instant::now();
        let done = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| None)).unwrap();
        let applied = started.elapsed();
        assert_eq!(done.outcome, CopyMergeOutcome::Merged);
        let merged = size_of(&here.path);

        let again = Desk::open(&here.path);
        let text = again.scenes();
        assert!(text.contains("Rewritten at the desk.") && text.contains("Only the laptop."));
        again.write_scene(19, "One more line.");
        again.save();
        let later = size_of(&here.path);

        println!(
            "{} ({words} words): saved {saved} B; after the copy was written: project {} B, copy {} B; \
             before the merge: project {} B, copy {} B; compare {compared:?}; read the plan {analyzed:?}; \
             bring together {applied:?}; merged project {merged} B; after its next save {later} B; \
             kept aside {} B",
            if is_folder { "folder" } else { "one file" },
            shared.0,
            shared.1,
            before.0,
            before.1,
            size_of(&aside),
        );
    }
}

// ── What a folder holds besides the project, and who may touch it ───────────

/// Everything under `root`, links not followed: each path with what it is
/// (`/` a folder, `@target` a link, the bytes of a file).
fn everything_in(root: &Path) -> std::collections::BTreeMap<String, String> {
    fn walk(root: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let md = std::fs::symlink_metadata(&path).unwrap();
            if md.file_type().is_symlink() {
                out.insert(
                    rel,
                    format!("@{}", std::fs::read_link(&path).unwrap().display()),
                );
            } else if md.is_dir() {
                out.insert(rel, "/".to_string());
                walk(root, &path, out);
            } else {
                out.insert(
                    rel,
                    String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned(),
                );
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// Put into the project folder at `root` what a writer's tools leave there and
/// no list of the project names: version control, a sync service's files, a
/// hidden note, an editor's backup, a link, an empty folder.
fn plant_the_unlisted(root: &Path, outside: &Path) -> Vec<&'static str> {
    std::fs::create_dir_all(root.join(".git").join("refs")).unwrap();
    std::fs::write(root.join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(root.join(".stignore"), "*.tmp\n").unwrap();
    std::fs::write(root.join(".hidden-notes.txt"), "mine").unwrap();
    std::fs::write(root.join("draft.txt~"), "an editor's backup").unwrap();
    std::fs::create_dir_all(root.join("empty-dir")).unwrap();
    std::fs::write(outside, "outside the project").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside, root.join("linked.txt")).unwrap();
    vec![
        ".git",
        ".git/HEAD",
        ".git/refs",
        ".stignore",
        ".hidden-notes.txt",
        "draft.txt~",
        "empty-dir",
        #[cfg(unix)]
        "linked.txt",
    ]
}

fn merge_now(here: &Desk, there: &Desk, aside: &Path) -> CopyMergeResultDto {
    let plan = analyze(&here.path, &there.path);
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready, "analysis");
    try_apply(&merging(&plan, &here.path, &there.path, aside, &|_| None)).unwrap()
}

#[test]
fn what_no_list_of_the_project_names_stays_in_the_merged_folder() {
    let (dir, here, there) = a_folder_and_its_copy();
    let planted = plant_the_unlisted(&here.path, &dir.path().join("outside.txt"));
    let before = everything_in(&here.path);
    let aside = dir.path().join("set-aside");
    let done = merge_now(&here, &there, &aside);
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    let after = everything_in(&here.path);
    for rel in planted {
        assert_eq!(after.get(rel), before.get(rel), "{rel}");
    }
    assert!(scenes_at(&here.path).contains("Written on the laptop."));
    assert_eq!(disk_baseline::folder_reasons_now(&here.path), None);
}

#[test]
fn what_no_list_names_changing_while_the_folder_is_merged_stops_the_merge() {
    let (dir, here, there) = a_folder_and_its_copy();
    plant_the_unlisted(&here.path, &dir.path().join("outside.txt"));
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    let head = here.path.join(".git").join("HEAD");
    let done = copy_management::merging::apply_stepping(
        &dto,
        &|_| {},
        &AtomicBool::new(false),
        &mut |step| {
            if step == work_management::folder_swap::Step::NewWritten {
                std::fs::write(&head, "ref: refs/heads/committed-meanwhile\n").unwrap();
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::MineChanged);
    assert_eq!(
        std::fs::read_to_string(&head).unwrap(),
        "ref: refs/heads/committed-meanwhile\n"
    );
    assert!(!scenes_at(&here.path).contains("Written on the laptop."));
    assert!(left_beside(&here.path).is_empty());
}

#[cfg(unix)]
#[test]
fn the_folder_and_its_files_keep_their_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, here, there) = a_folder_and_its_copy();
    let manifest = here.path.join("project.skrib");
    std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::set_permissions(&here.path, std::fs::Permissions::from_mode(0o700)).unwrap();
    let done = merge_now(&here, &there, &dir.path().join("set-aside"));
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o7777;
    assert_eq!(mode(&here.path), 0o700);
    assert_eq!(mode(&manifest), 0o600);
}

/// The folder that was in place, kept where versions are set aside when that
/// place is on another file system: whole, links and all, and only then gone
/// from beside the project.
#[test]
fn the_folder_kept_on_another_file_system_is_kept_whole() {
    let (dir, here, there) = a_folder_and_its_copy();
    plant_the_unlisted(&here.path, &dir.path().join("outside.txt"));
    // The editor's backup is a file the project carries: it is in the state.
    let mine_before = state_at(&here.path);
    let before = everything_in(&here.path);
    let aside = dir.path().join("set-aside");
    let _other = work_management::folder_swap::as_if_on_another_file_system(
        &aside,
        work_management::folder_swap::OtherFileSystem::Copies,
    );
    let done = merge_now(&here, &there, &aside);
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    let kept = PathBuf::from(&done.mine_aside_path);
    assert!(kept.starts_with(&aside), "{}", kept.display());
    assert_eq!(state_at(&kept), mine_before);
    let kept_all = everything_in(&kept);
    for (rel, what) in &before {
        assert_eq!(kept_all.get(rel), Some(what), "{rel}");
    }
    assert!(left_beside(&here.path).is_empty());
    // The lock file stays: a swap never removes it (module docs).
    let beside: Vec<_> = files_in(here.path.parent().unwrap())
        .into_iter()
        .filter(|p| p != &here.path && p.extension().is_none_or(|e| e != "lock"))
        .collect();
    assert!(beside.is_empty(), "{beside:?}");
}

/// When the copy to the other file system cannot be made whole, the folder
/// that was in place stays beside the project, and nothing of it is removed.
#[test]
fn a_folder_that_cannot_be_copied_whole_to_another_file_system_stays_beside_the_project() {
    let (dir, here, there) = a_folder_and_its_copy();
    let mine_before = state_at(&here.path);
    let aside = dir.path().join("set-aside");
    let _other = work_management::folder_swap::as_if_on_another_file_system(
        &aside,
        work_management::folder_swap::OtherFileSystem::CopyFails,
    );
    let done = merge_now(&here, &there, &aside);
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    let kept = PathBuf::from(&done.mine_aside_path);
    assert_eq!(kept.parent(), here.path.parent(), "{}", kept.display());
    assert_eq!(state_at(&kept), mine_before);
    assert!(
        files_in(&aside).iter().all(|p| !p.is_dir()),
        "{:?}",
        files_in(&aside)
    );
}

/// The same on a real second file system, where this computer has one.
#[cfg(target_os = "linux")]
#[test]
fn the_folder_kept_on_a_real_second_file_system_is_kept_whole() {
    use std::os::unix::fs::MetadataExt;
    let (dir, here, there) = a_folder_and_its_copy();
    let Ok(shm) = tempfile::tempdir_in("/dev/shm") else {
        return;
    };
    if std::fs::metadata(shm.path()).unwrap().dev() == std::fs::metadata(dir.path()).unwrap().dev()
    {
        return;
    }
    plant_the_unlisted(&here.path, &dir.path().join("outside.txt"));
    // The editor's backup is a file the project carries: it is in the state.
    let mine_before = state_at(&here.path);
    let before = everything_in(&here.path);
    let aside = shm.path().join("set-aside");
    let done = merge_now(&here, &there, &aside);
    let kept = PathBuf::from(&done.mine_aside_path);
    assert!(kept.starts_with(&aside), "{}", kept.display());
    assert_eq!(state_at(&kept), mine_before);
    let kept_all = everything_in(&kept);
    for (rel, what) in &before {
        assert_eq!(kept_all.get(rel), Some(what), "{rel}");
    }
}

/// The second rename fails and the folder that was there cannot be put back:
/// the project is not "as it was", and the next look finishes the merge, so
/// nothing kept of either file is removed, and the error says where the
/// project's folder is.
#[test]
fn a_merge_stopped_between_its_renames_keeps_every_copy() {
    let (dir, here, there) = a_folder_and_its_copy();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    let root = here.path.clone();
    let failed = copy_management::merging::apply_stepping(
        &dto,
        &|_| {},
        &AtomicBool::new(false),
        &mut |step| {
            // Something takes the project's name between the two renames.
            if step == work_management::folder_swap::Step::OldAside {
                std::fs::write(&root, "in the way").unwrap();
            }
            Ok(())
        },
    )
    .unwrap_err();
    let message = format!("{failed:#}");
    assert!(
        message.contains(copy_management::copies::KEPT_AT_TAG),
        "{message}"
    );
    let kept_other: Vec<PathBuf> = files_in(&aside)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "skrib"))
        .collect();
    assert_eq!(kept_other.len(), 1, "{:?}", files_in(&aside));
    // What was in the way goes, and the next look finishes the merge.
    std::fs::remove_file(&root).unwrap();
    assert!(matches!(
        work_management::folder_swap::recover(&root).unwrap(),
        work_management::folder_swap::Recovered::Finished { .. }
    ));
    assert!(scenes_at(&root).contains("Written on the laptop."));
}

/// A power cut after the new folder took the project's place, before its
/// files reached the disk: the folder in place does not read, and the one
/// that was there is put back. Nothing is deleted.
#[test]
fn a_new_folder_torn_by_a_power_cut_is_not_taken_for_the_project() {
    use work_management::folder_swap::{Recovered, Step, recover};
    let (_dir, here, _there, _dto, mine_before) = cut_at(Step::NewInPlace);
    std::fs::write(here.path.join("project.skrib"), b"").unwrap();
    assert_eq!(recover(&here.path).unwrap(), Recovered::RolledBack);
    assert_eq!(state_at(&here.path), mine_before);
    let torn: Vec<PathBuf> = files_in(here.path.parent().unwrap())
        .into_iter()
        .filter(|p| p != &here.path && p.join("project.skrib").exists())
        .collect();
    assert_eq!(torn.len(), 1, "the torn folder is kept: {torn:?}");
    assert!(left_beside(&here.path).is_empty());
}

/// Another window looks at the project while it is swapped: it waits for the
/// swap, which then says truly where the folder that was there is kept.
#[test]
fn a_look_from_another_window_during_a_swap_waits_for_it() {
    let (dir, here, there) = a_folder_and_its_copy();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    let target = here.path.clone();
    let mut other_window = None;
    let done = copy_management::merging::apply_stepping(
        &dto,
        &|_| {},
        &AtomicBool::new(false),
        &mut |step| {
            if step == work_management::folder_swap::Step::NewInPlace {
                let target = target.clone();
                other_window = Some(std::thread::spawn(move || {
                    work_management::folder_swap::recover(&target)
                }));
                std::thread::sleep(Duration::from_millis(300));
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    assert!(Path::new(&done.mine_aside_path).is_dir());
    let seen = other_window.unwrap().join().unwrap().unwrap();
    assert_eq!(seen, work_management::folder_swap::Recovered::Nothing);
    assert!(Path::new(&done.mine_aside_path).is_dir());
}

/// A swap stopped once its note was written, and the project folder then
/// renamed by the writer: the note is about a folder no longer there, and the
/// merged folder never put in place is not put there now.
#[test]
fn a_note_about_a_folder_that_has_gone_is_not_acted_on() {
    use work_management::folder_swap::{Recovered, Step, recover};
    let (dir, here, _there, _dto, mine_before) = cut_at(Step::Noted);
    let moved = dir.path().join("here").join("Novel-renamed");
    std::fs::rename(&here.path, &moved).unwrap();
    let found = recover(&here.path).unwrap();
    assert!(matches!(found, Recovered::InDoubt { .. }), "{found:?}");
    assert!(!here.path.exists(), "a folder was put at the old name");
    assert_eq!(state_at(&moved), mine_before);
    // Asked again, the same: nothing is done.
    assert!(matches!(
        recover(&here.path).unwrap(),
        Recovered::InDoubt { .. }
    ));
    assert!(!here.path.exists());
}

/// A note written by another computer (the folder came with it through a sync
/// service) names a place on that computer: the folder that was in place is
/// kept beside the project, not there.
#[test]
fn a_note_from_another_computer_keeps_the_old_folder_beside_the_project() {
    use work_management::folder_swap::{Recovered, Step, recover};
    let (dir, here, _there, dto, mine_before) = cut_at(Step::NewInPlace);
    let note = here.path.parent().unwrap().join(".~skrib-swap-Novel.json");
    let text = std::fs::read_to_string(&note).unwrap();
    let elsewhere = dir.path().join("on-the-other-computer");
    let changed = text
        .replace(&dto.aside_dir, &s(&elsewhere))
        .replace("\"by\": \"", "\"by\": \"another-computer-");
    assert_ne!(changed, text);
    std::fs::write(&note, changed).unwrap();
    let Recovered::Finished {
        kept_old: Some(kept),
    } = recover(&here.path).unwrap()
    else {
        panic!("not finished")
    };
    assert_eq!(kept.parent(), here.path.parent(), "{}", kept.display());
    assert_eq!(state_at(&kept), mine_before);
    assert!(!elsewhere.exists());
}

#[test]
fn an_answer_the_conflict_does_not_allow_is_refused() {
    let (dir, here, there) = two_computers();
    let rename = |desk: &Desk, title: &str| {
        let store = desk.db.get_store();
        let mut items = store.binder_items.write().unwrap();
        let id = *items.keys().min().unwrap();
        let mut item = items.get(&id).cloned().unwrap();
        item.title = title.to_string();
        items.insert(id, item);
    };
    rename(&here, "Named at the desk");
    here.save();
    rename(&there, "Named on the laptop");
    there.save();
    let mine_before = std::fs::read(&here.path).unwrap();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    assert!(!plan.conflict_keys.is_empty());
    assert!(plan.conflict_allowed.iter().all(|a| !a.contains("both")));
    let mut dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    for c in dto.choices.iter_mut() {
        *c = "both".to_string();
    }
    let refused = try_apply(&dto).unwrap_err();
    let tag = copy_management::copies::NOT_AN_ANSWER_TAG;
    assert_eq!(
        common::refusal_tags::path_after(&refused, tag).as_deref(),
        Some(dto.choice_keys[0].as_str()),
        "{refused}"
    );
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert!(files_in(&aside).is_empty());

    // What a caller sent that cannot be acted on is told by a tag of its own, apart
    // from a failure, and nothing is written for it either.
    let mut unknown = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    unknown.choices[0] = "neither".to_string();
    let said = try_apply(&unknown).unwrap_err();
    assert_eq!(
        common::refusal_tags::path_after(&said, tag).as_deref(),
        Some(unknown.choice_keys[0].as_str()),
        "{said}"
    );
    let mut unpaired = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    unpaired.choices.pop();
    let said = try_apply(&unpaired).unwrap_err();
    assert_eq!(said, copy_management::copies::UNPAIRED_ANSWERS_TAG);
    let mut nowhere = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    nowhere.aside_dir.clear();
    let said = try_apply(&nowhere).unwrap_err();
    assert_eq!(said, copy_management::copies::NO_PLACE_TAG);
    assert_eq!(std::fs::read(&here.path).unwrap(), mine_before);
    assert!(files_in(&aside).is_empty());
}

#[test]
fn a_place_to_keep_versions_inside_the_folder_is_refused_before_it_exists() {
    let (_dir, here, there) = a_folder_and_its_copy();
    let aside = here.path.join("kept-versions");
    let plan = analyze(&here.path, &there.path);
    let error = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| None)).unwrap_err();
    assert_eq!(
        error,
        common::refusal_tags::with_path(
            copy_management::copies::CANNOT_SWAP_TAG,
            &here.path.display().to_string()
        )
    );
    assert!(!aside.exists());
    assert!(!scenes_at(&here.path).contains("Written on the laptop."));
    assert_eq!(disk_baseline::folder_reasons_now(&here.path), None);
}

// ── A file carried back and forth, then brought together ───────────────────

impl Desk {
    /// Save, and when the save is stopped because the project's file is not
    /// the one this window knows, keep this window's version over it, as the
    /// writer does by answering "Keep my version".
    fn save_keeping_mine(&self) {
        let run = |replace: &str| {
            let mut mgr = LongOperationManager::new();
            let id = works::save_work(
                &self.db,
                &self.hub,
                &mut mgr,
                &SaveWorkDto {
                    media_root: String::new(),
                    work_id: self.work_id(),
                    file_name: String::new(),
                    replace: replace.to_string(),
                    without_history: false,
                },
            )
            .unwrap();
            finished(&mgr, &id).expect("save");
            works::get_save_work_result(&mgr, &id).unwrap().unwrap()
        };
        let first = run("");
        if first.outcome == disk_baseline::OUTCOME_SAVED {
            return;
        }
        assert_eq!(first.outcome, disk_baseline::OUTCOME_CHANGED_ON_DISK);
        let detail: serde_json::Value = serde_json::from_str(&first.detail).unwrap();
        let digest = detail["disk_digest"].as_str().unwrap().to_string();
        assert_eq!(run(&digest).outcome, disk_baseline::OUTCOME_SAVED);
    }
}

/// Two computers keep the project in one synced file. Here rewrites the first
/// scene; there, whose window is behind, rewrites the second and keeps its
/// version over the file; here keeps its own in turn. Each file now holds the
/// other's versions in its history, marked as of another line. Brought
/// together, each side's scene is taken, nothing is asked, and neither text is
/// taken for one the other side held and left.
#[test]
fn a_file_carried_back_and_forth_is_brought_together_without_losing_either_side() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Novel.skrib");
    let here = Desk::create(&path, false);
    here.write_scene(0, "What both know.");
    here.write_scene(1, "The second scene, as both know it.");
    here.save();
    let there = Desk::open(&path);

    here.write_scene(0, "Here, a second draft.");
    here.save();
    there.write_scene(1, "Written there.");
    there.save_keeping_mine();
    let theirs = dir.path().join("theirs.skrib");
    std::fs::copy(&path, &theirs).unwrap();
    here.save_keeping_mine();

    // Here's file keeps there's version, marked; there's keeps here's.
    let marked = |at: &Path, text: &str| -> Vec<bool> {
        let b = skrib::read_bundle(&s(at)).unwrap();
        b.history
            .entries
            .iter()
            .filter(|e| b.history.blobs.get(&e.hash).map(String::as_str) == Some(text))
            .map(|e| e.another_line)
            .collect()
    };
    assert_eq!(marked(&path, "Written there.\n"), [true]);
    assert_eq!(marked(&theirs, "Here, a second draft.\n"), [true]);

    let plan = analyze(&path, &theirs);
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
    assert!(plan.conflict_keys.is_empty(), "{plan:?}");
    let aside = dir.path().join("aside");
    let result = try_apply(&merging(&plan, &path, &theirs, &aside, &|_| None)).unwrap();
    assert_eq!(result.outcome, CopyMergeOutcome::Merged, "{result:?}");
    let merged = scenes_at(&path);
    assert!(merged.contains("Here, a second draft."), "{merged}");
    assert!(merged.contains("Written there."), "{merged}");
    assert!(!merged.contains("What both know."), "{merged}");

    // In the merged project both lines are its past: no version is marked.
    let b = skrib::read_bundle(&s(&path)).unwrap();
    for text in ["Here, a second draft.\n", "Written there.\n"] {
        let found: Vec<bool> = b
            .history
            .entries
            .iter()
            .filter(|e| b.history.blobs.get(&e.hash).map(String::as_str) == Some(text))
            .map(|e| e.another_line)
            .collect();
        assert!(
            !found.is_empty() && found.iter().all(|m| !m),
            "{text:?}: {found:?}"
        );
    }
}

/// A merge asked for while an earlier replacement's note cannot be acted on
/// does nothing, and says so by its tag, which the interface words: no
/// folder is put at the project's name.
#[test]
fn a_merge_over_a_replacement_in_doubt_does_nothing_and_says_so() {
    use work_management::folder_swap::Step;
    let (dir, here, _there, dto, mine_before) = cut_at(Step::Noted);
    let moved = dir.path().join("here").join("Novel-renamed");
    std::fs::rename(&here.path, &moved).unwrap();
    let error = try_apply(&dto).unwrap_err();
    assert!(
        error.contains(copy_management::copies::IN_DOUBT_TAG),
        "{error}"
    );
    assert!(!here.path.exists(), "a folder was put at the old name");
    assert_eq!(state_at(&moved), mine_before);
}

/// Measure, not a check: bringing a copy into a project kept as a folder that
/// also holds a 200 MB `.git` folder (version control kept beside the
/// project), which no list of the project names and which is carried into the
/// merged folder and compared byte for byte. Prints the times.
#[test]
#[ignore = "a measure, run by hand"]
fn measure_bringing_together_a_folder_with_a_large_git_folder() {
    let (dir, here, there) = a_folder_and_its_copy();
    let git = here.path.join(".git").join("objects");
    std::fs::create_dir_all(&git).unwrap();
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut chunk = vec![0u8; 1 << 20];
    for n in 0..200 {
        for b in chunk.iter_mut() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            *b = seed as u8;
        }
        std::fs::write(git.join(format!("pack-{n:03}.pack")), &chunk).unwrap();
    }
    let started = std::time::Instant::now();
    let plan = analyze(&here.path, &there.path);
    let analyzed = started.elapsed();
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
    let aside = dir.path().join("set-aside");
    let started = std::time::Instant::now();
    let done = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| None)).unwrap();
    let applied = started.elapsed();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    assert_eq!(
        std::fs::read(git.join("pack-199.pack")).unwrap(),
        chunk,
        "the .git folder was carried whole"
    );
    println!("200 MB .git: analyze {analyzed:?}, apply {applied:?}");
}

// ── What a sync service or a second program can do to a swap ───────────────

fn swap_name(project: &Path, suffix: &str) -> PathBuf {
    project
        .parent()
        .unwrap()
        .join(format!(".~skrib-swap-Novel.{suffix}"))
}

/// Between the two renames a sync service puts a folder back at the
/// project's name (empty, as it recreates one it saw go). The merged folder,
/// the only copy of the answers given, is not deleted, and nothing is said
/// to be undone: everything stays, and the writer is told.
#[test]
fn a_folder_put_back_at_the_project_s_name_mid_swap_leaves_all_three() {
    use work_management::folder_swap::{Recovered, Step, recover};
    let (_dir, here, _there, _dto, mine_before) = cut_at(Step::OldAside);
    std::fs::create_dir_all(&here.path).unwrap();
    let found = recover(&here.path).unwrap();
    assert!(matches!(found, Recovered::InDoubt { .. }), "{found:?}");
    assert!(
        swap_name(&here.path, "new").is_dir(),
        "the merged folder is gone"
    );
    assert_eq!(state_at(&swap_name(&here.path, "old")), mine_before);
    assert!(swap_name(&here.path, "json").is_file());
}

/// The folder put back at the name is the project as it was before the swap
/// (a sync service restoring what it saw go): the swap is finished, and that
/// duplicate is kept beside the project, not deleted.
#[test]
fn a_copy_of_the_old_project_put_back_mid_swap_is_finished_over() {
    use work_management::folder_swap::{Recovered, Step, recover};
    let (_dir, here, _there, _dto, mine_before) = cut_at(Step::OldAside);
    let old = swap_name(&here.path, "old");
    copy_tree(&old, &here.path);
    assert_eq!(state_at(&here.path), mine_before);
    let found = recover(&here.path).unwrap();
    assert!(matches!(found, Recovered::Finished { .. }), "{found:?}");
    assert!(scenes_at(&here.path).contains("Written on the laptop."));
    assert!(!swap_name(&here.path, "new").exists());
    let beside: Vec<PathBuf> = files_in(here.path.parent().unwrap())
        .into_iter()
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().contains("(not finished"))
        })
        .collect();
    assert_eq!(beside.len(), 1, "{beside:?}");
    assert_eq!(state_at(&beside[0]), mine_before);
}

/// `folder` open, so that its times can be set.
fn folder_handle(folder: &Path) -> std::fs::File {
    let mut options = std::fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Windows opens a folder only with FILE_FLAG_BACKUP_SEMANTICS, and sets
        // its times only through a handle that may write.
        options.write(true).custom_flags(0x0200_0000);
    }
    #[cfg(not(windows))]
    options.read(true);
    options.open(folder).unwrap()
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The note of a swap stopped between its renames has gone (removed by hand,
/// or by a sync service): the project folder that was moved aside is put back
/// at its name, and the new folder is kept beside it, whatever its age.
#[test]
fn a_swap_whose_note_has_gone_between_its_renames_puts_the_project_back() {
    use work_management::folder_swap::{Recovered, Step, recover};
    let (_dir, here, _there, _dto, mine_before) = cut_at(Step::OldAside);
    std::fs::remove_file(swap_name(&here.path, "json")).unwrap();
    let new = swap_name(&here.path, "new");
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    folder_handle(&new).set_modified(long_ago).unwrap();
    let found = recover(&here.path).unwrap();
    assert_ne!(found, Recovered::Nothing);
    assert_eq!(state_at(&here.path), mine_before);
    let beside: Vec<PathBuf> = files_in(here.path.parent().unwrap())
        .into_iter()
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().contains("(not finished"))
        })
        .collect();
    assert_eq!(beside.len(), 1, "the new folder was not kept: {beside:?}");
    assert!(scenes_at(&beside[0]).contains("Written on the laptop."));
}

/// The lock file is removed and made again by something else (a sync service
/// tidying the folder above the project) while a swap holds it: a second
/// program could now take a lock of its own. The swap sees it before it moves
/// the project, and stops with nothing replaced.
#[test]
fn a_swap_whose_lock_file_was_replaced_stops_before_it_moves_the_project() {
    use work_management::folder_swap::Step;
    let (dir, here, there) = a_folder_and_its_copy();
    let mine_before = state_at(&here.path);
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    let lock = swap_name(&here.path, "lock");
    let stopped = copy_management::merging::apply_stepping(
        &dto,
        &|_| {},
        &AtomicBool::new(false),
        &mut |at| {
            if at == Step::Noted {
                std::fs::remove_file(&lock).unwrap();
                std::fs::write(&lock, b"").unwrap();
            }
            Ok(())
        },
    );
    let said = format!("{:#}", stopped.unwrap_err());
    assert!(said.contains(copy_management::copies::BUSY_TAG), "{said}");
    assert_eq!(state_at(&here.path), mine_before);
    assert!(!swap_name(&here.path, "new").exists());
    assert!(!swap_name(&here.path, "old").exists());
    assert!(!swap_name(&here.path, "json").exists());
}

/// The same between the two renames: the project is aside, so the swap stops
/// and leaves its note, and the next look at the project puts it right.
#[test]
fn a_swap_whose_lock_file_was_replaced_between_its_renames_leaves_it_to_be_put_right() {
    use work_management::folder_swap::{Recovered, Step, recover};
    let (dir, here, there) = a_folder_and_its_copy();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    let lock = swap_name(&here.path, "lock");
    let stopped = copy_management::merging::apply_stepping(
        &dto,
        &|_| {},
        &AtomicBool::new(false),
        &mut |at| {
            if at == Step::OldAside {
                std::fs::remove_file(&lock).unwrap();
                std::fs::write(&lock, b"").unwrap();
            }
            Ok(())
        },
    );
    assert!(stopped.is_err(), "{stopped:?}");
    assert!(
        swap_name(&here.path, "json").exists(),
        "the note was taken away"
    );
    assert!(swap_name(&here.path, "new").is_dir());
    let found = recover(&here.path).unwrap();
    assert!(matches!(found, Recovered::Finished { .. }), "{found:?}");
    assert!(scenes_at(&here.path).contains("Written on the laptop."));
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
            &AtomicBool,
        ) -> anyhow::Result<T>
        + Send
        + 'static,
{
    type Output = T;

    fn execute(
        &self,
        progress: Box<dyn Fn(common::long_operation::OperationProgress) + Send>,
        cancel_flag: Arc<AtomicBool>,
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

/// How a merge asked to cancel at `phase` ends, as the long operation reports
/// it: its final status and its result.
fn merge_cancelled_at(
    phase: &'static str,
    dto: &ApplyCopyMergeDto,
) -> (OperationStatus, Option<CopyMergeResultDto>) {
    let mgr = LongOperationManager::new();
    let dto = dto.clone();
    let id = mgr.start_operation(CancelledAt {
        phase,
        run: move |progress: &(dyn Fn(common::long_operation::OperationProgress) + Send),
                   cancel: &AtomicBool| {
            copy_management::merging::apply(&dto, progress, cancel)
        },
    });
    assert!(mgr.wait_for_operation(&id, Some(Duration::from_secs(120))));
    let status = mgr.get_operation_status(&id).unwrap();
    // A completed operation gives its result; a failed or cancelled one has none,
    // and its error says how it ended, as its status does.
    let result = match copies::get_apply_copy_merge_result(&mgr, &id) {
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

/// A cancel asked for while both files are being kept, the last stretch
/// before the merge's point of no return: the long operation is cancelled,
/// the project is as it was, and what was kept is let go. A single file and a
/// folder alike.
#[test]
fn a_merge_cancelled_before_its_point_of_no_return_changes_nothing() {
    for (dir, here, there) in [each_wrote_a_scene(), a_folder_and_its_copy()] {
        let aside = dir.path().join("set-aside");
        let plan = analyze(&here.path, &there.path);
        let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
        let before = if here.path.is_dir() {
            tree_of(&here.path)
        } else {
            [(here.path.clone(), std::fs::read(&here.path).unwrap())].into()
        };

        let (status, result) =
            merge_cancelled_at(copy_management::merging::PHASE_KEEPING_BOTH, &dto);
        assert_eq!(status, OperationStatus::Cancelled, "{:?}", here.path);
        assert!(result.is_none());
        let after = if here.path.is_dir() {
            tree_of(&here.path)
        } else {
            [(here.path.clone(), std::fs::read(&here.path).unwrap())].into()
        };
        assert_eq!(after, before);
        assert!(files_in(&aside).is_empty(), "{:?}", files_in(&aside));
        assert!(left_beside(&here.path).is_empty());
    }
}

/// A cancel asked for once the merge is past its point of no return changes
/// nothing: the long operation is completed with what was done, the project
/// merged and both versions kept, as in a merge nobody cancelled. Before, it
/// ended "cancelled", with no result, while the project had been merged.
#[test]
fn a_merge_cancelled_past_its_point_of_no_return_is_completed_with_what_it_did() {
    for (dir, here, there) in [each_wrote_a_scene(), a_folder_and_its_copy()] {
        let aside = dir.path().join("set-aside");
        let plan = analyze(&here.path, &there.path);
        let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
        let mine_before = state_at(&here.path);

        let (status, done) =
            merge_cancelled_at(copy_management::merging::PHASE_WRITING_MERGED, &dto);
        assert_eq!(status, OperationStatus::Completed, "{:?}", here.path);
        let done = done.expect("the result of what was done");
        assert_eq!(done.outcome, CopyMergeOutcome::Merged);
        let merged = scenes_at(&here.path);
        assert!(merged.contains("Written at the desk."), "{merged}");
        assert!(merged.contains("Written on the laptop."), "{merged}");
        let kept_mine = PathBuf::from(&done.mine_aside_path);
        assert!(kept_mine.starts_with(&aside), "{kept_mine:?}");
        assert_eq!(state_at(&kept_mine), mine_before);
        assert!(PathBuf::from(&done.other_aside_path).starts_with(&aside));
        assert!(left_beside(&here.path).is_empty());
    }
}

/// Both versions a merge keeps are named only once whole, each with a note
/// naming this project from the start: nothing else lies where versions are
/// kept, and no note ever names the copy's own path.
#[test]
fn what_a_merge_keeps_is_named_whole_with_a_note_naming_the_project() {
    for (dir, here, there) in [each_wrote_a_scene(), a_folder_and_its_copy()] {
        let aside = dir.path().join("set-aside");
        let plan = analyze(&here.path, &there.path);
        let done = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| None)).unwrap();
        assert_eq!(done.outcome, CopyMergeOutcome::Merged);
        let mut kept: Vec<PathBuf> = vec![
            PathBuf::from(&done.mine_aside_path),
            PathBuf::from(&done.other_aside_path),
        ];
        let mut expected: Vec<PathBuf> = kept
            .iter()
            .flat_map(|k| [k.clone(), disk_baseline::origin_sidecar(k)])
            .collect();
        expected.sort();
        let mut found = files_in(&aside);
        found.sort();
        assert_eq!(found, expected);
        for k in kept.drain(..) {
            assert_eq!(disk_baseline::read_origin(&k), Some(s(&here.path)));
        }
    }
}

/// A merge that could not keep the project's version, or could not write the
/// merged project with nothing replaced, says so by its tag and the path it is
/// about; the project is as it was and nothing is kept.
#[test]
fn a_merge_that_could_not_keep_or_write_is_said_by_its_tag() {
    let (dir, here, there) = each_wrote_a_scene();
    let mine = std::fs::read(&here.path).unwrap();
    let plan = analyze(&here.path, &there.path);

    let not_a_folder = dir.path().join("not a folder");
    std::fs::write(&not_a_folder, b"x").unwrap();
    let failed = try_apply(&merging(
        &plan,
        &here.path,
        &there.path,
        &not_a_folder,
        &|_| None,
    ))
    .unwrap_err();
    assert_eq!(
        common::refusal_tags::path_after(&failed, copy_management::copies::SET_ASIDE_FAILED_TAG),
        Some(s(&not_a_folder))
    );
    assert_eq!(std::fs::read(&here.path).unwrap(), mine);

    let aside = dir.path().join("set-aside");
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    let failed =
        apply_through(&dto, &|_write| anyhow::bail!("no space left on device")).unwrap_err();
    assert_eq!(
        failed.to_string(),
        common::refusal_tags::with_path(copy_management::copies::NOT_WRITTEN_TAG, &s(&here.path))
    );
    assert!(
        format!("{failed:#}").contains("no space left"),
        "{failed:#}"
    );
    assert_eq!(std::fs::read(&here.path).unwrap(), mine);
    assert!(files_in(&aside).is_empty(), "{:?}", files_in(&aside));

    std::fs::write(&here.path, b"not a project").unwrap();
    let failed = try_analyze(&here.path, &there.path).unwrap_err();
    assert_eq!(
        common::refusal_tags::path_after(&failed, copy_management::copies::PROJECT_UNREADABLE_TAG),
        Some(s(&here.path))
    );
}

/// A merge into a folder killed between its two renames, then another asked
/// for and cancelled at once: the earlier one is put right first, and the long
/// operation says so, never that nothing changed.
#[test]
fn a_merge_cancelled_after_an_earlier_one_was_put_right_says_so() {
    use work_management::folder_swap::{Interrupted, Step};
    let (dir, here, there) = a_folder_and_its_copy();
    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let dto = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    let cut = copy_management::merging::apply_stepping(
        &dto,
        &|_| {},
        &AtomicBool::new(false),
        &mut |at| match at {
            Step::OldAside => Err(anyhow::Error::new(Interrupted)),
            _ => Ok(()),
        },
    );
    assert!(cut.is_err());
    assert!(!here.path.exists());

    let (status, _) = merge_cancelled_at(copy_management::copies::PHASE_READING, &dto);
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
    let merged = scenes_at(&here.path);
    assert!(merged.contains("Written on the laptop."), "{merged}");
}

/// The reason a window shows under a tagged failure is read from the failure's
/// own account as the long operation sends it (`detail`, the error with its
/// causes, as `{:#}` writes it), produced by the merge itself, not by hand.
#[test]
fn the_reason_of_a_failed_merge_is_read_from_its_own_account() {
    let (dir, here, there) = each_wrote_a_scene();
    let plan = analyze(&here.path, &there.path);
    let not_a_folder = dir.path().join("not a folder");
    std::fs::write(&not_a_folder, b"x").unwrap();
    let dto = merging(&plan, &here.path, &there.path, &not_a_folder, &|_| None);

    let hub = Arc::new(EventHub::new());
    let sent = hub.subscribe_receiver();
    let desk = Desk::with(&here.path);
    let mut mgr = LongOperationManager::new();
    mgr.set_event_hub(&hub);
    let id = copies::apply_copy_merge(&desk.db, &desk.hub, &mut mgr, &dto).unwrap();
    assert!(mgr.wait_for_operation(&id, Some(Duration::from_secs(120))));
    let failed: serde_json::Value = sent
        .try_iter()
        .filter(|e| {
            e.origin
                == common::event::Origin::LongOperation(common::event::LongOperationEvent::Failed)
        })
        .find_map(|e| serde_json::from_str(e.data.as_deref()?).ok())
        .expect("the failure's event");
    let detail = failed["detail"].as_str().unwrap();
    assert!(!detail.contains('\n'), "one line: {detail}");
    let reason =
        common::refusal_tags::reason_after(detail, copy_management::copies::SET_ASIDE_FAILED_TAG)
            .expect("a reason");
    assert!(reason.contains("keeping"), "{reason}");
    assert_eq!(
        common::refusal_tags::path_after(
            failed["error"].as_str().unwrap(),
            copy_management::copies::SET_ASIDE_FAILED_TAG
        ),
        Some(s(&not_a_folder))
    );
}

// ── apply_copy_merge: the day's count ───────────────────────────────────────

/// The day these tests merge on, set for the test's thread
/// (`progress_management::writer_day`), so that a test running across midnight files
/// and reads the same day. Keep the guard for the test's length.
fn fixed_today() -> progress_management::writer_day::TodayGuard {
    progress_management::writer_day::override_today(
        chrono::NaiveDate::from_ymd_opt(2026, 11, 10).unwrap(),
    )
}

/// Today on the writer's calendar, as the window files a day: midnight UTC.
fn writer_today() -> chrono::DateTime<chrono::Utc> {
    progress_management::writer_day::today_key()
}

impl Desk {
    /// The project's counts, as the window takes them before a record.
    fn count(&self) -> progress_management::WordCountResultDto {
        let mut mgr = LongOperationManager::new();
        let id = progress_management::progress_management_controller::count_words(
            &self.db,
            &self.hub,
            &mut mgr,
            &progress_management::CountWordsDto {
                work_id: self.work_id(),
            },
        )
        .unwrap();
        finished(&mgr, &id).expect("count");
        progress_management::progress_management_controller::get_count_words_result(&mgr, &id)
            .unwrap()
            .unwrap()
    }

    /// Count the project and record the counts under `day`, as the window does
    /// after a save.
    fn record(
        &self,
        day: chrono::DateTime<chrono::Utc>,
    ) -> progress_management::WordCountResultDto {
        let counted = self.count();
        progress_management::progress_management_controller::record_progress_snapshot(
            &self.db,
            &self.hub,
            &progress_management::RecordProgressSnapshotDto {
                work_id: self.work_id(),
                day,
                total_word_count: counted.total_word_count,
                total_char_count: counted.total_char_count,
                book_item_ids: counted.book_item_ids.clone(),
                book_word_counts: counted.book_word_counts.clone(),
            },
        )
        .unwrap();
        counted
    }

    /// What the history shows as written on `day`, for the totals or one Book.
    fn written_on(&self, day: chrono::DateTime<chrono::Utc>, book: Option<u64>) -> i64 {
        let history = progress_management::progress_management_controller::get_progress_history(
            &self.db,
            &self.hub,
            &progress_management::GetProgressHistoryDto {
                work_id: self.work_id(),
                series: match book {
                    Some(_) => progress_management::ProgressSeries::Book,
                    None => progress_management::ProgressSeries::Total,
                },
                book_item_id: book.unwrap_or_default(),
                first_day: day,
                last_day: day,
            },
        )
        .unwrap();
        history.day_words.first().copied().unwrap_or(0)
    }
}

/// The words a copy brings in were filed on the other computer's own days,
/// and come over in its rows. The merge starts today again from the merged
/// text, so they are not counted a second time as written here today, and the
/// words written here earlier today stay counted.
#[test]
fn words_a_merge_brings_in_are_not_counted_again_as_written_today() {
    let _day = fixed_today();
    let today = writer_today();
    let yesterday = today - chrono::TimeDelta::days(1);
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("here")).unwrap();
    std::fs::create_dir_all(dir.path().join("there")).unwrap();
    let here = Desk::create(&dir.path().join("here").join("Novel.skrib"), false);
    let start = here.record(yesterday);
    here.save();
    let copy = dir.path().join("there").join("Novel.skrib");
    here.share(&copy);
    let there = Desk::open(&copy);

    // Yesterday, on the laptop: seven words, filed under its own day.
    there.write_scene(1, "One two three four five six seven.");
    let theirs = there.record(yesterday);
    there.save();
    // Today, at the desk: five words.
    here.write_scene(0, "Eight nine ten eleven twelve.");
    let mine = here.record(today);
    here.save();
    let typed_there = theirs.total_word_count - start.total_word_count;
    let typed_here = mine.total_word_count - start.total_word_count;
    assert_eq!((typed_there, typed_here), (7, 5));
    assert_eq!(here.written_on(today, None), typed_here);

    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let done = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| None)).unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);

    // The merged file holds one row for today, written by the merge: counted on
    // the merged text, for the totals and the Book, and measured so that today
    // shows what it showed before.
    let rows: Vec<_> = skrib::read_bundle(&s(&here.path))
        .unwrap()
        .progress_snapshots
        .into_iter()
        .filter(|r| r.day.starts_with(&today.date_naive().to_string()))
        .collect();
    assert_eq!(rows.len(), 1, "{rows:?}");
    let merged_total = start.total_word_count + typed_here + typed_there;
    assert_eq!(rows[0].total_word_count, merged_total);
    assert_eq!(rows[0].baseline_word_count, Some(merged_total - typed_here));
    let in_books: Vec<(i64, i64)> = rows[0]
        .book_word_counts
        .iter()
        .zip(&rows[0].baseline_book_word_counts)
        .map(|(count, baseline)| (*count, *baseline))
        .collect();
    assert!(
        in_books.contains(&(typed_here + typed_there, typed_there)),
        "{rows:?}"
    );

    // The merged project, opened and recorded as the window does.
    let merged = Desk::open(&here.path);
    let counted = merged.record(today);
    assert_eq!(
        counted.total_word_count,
        start.total_word_count + typed_here + typed_there
    );
    assert_eq!(merged.written_on(yesterday, None), typed_there);
    assert_eq!(
        merged.written_on(today, None),
        typed_here,
        "the laptop's words are yesterday's, not today's"
    );
    // The Book both scenes are in: the same for its own series.
    let grew: Vec<u64> = counted
        .book_item_ids
        .iter()
        .zip(&counted.book_word_counts)
        .filter(|(_, words)| **words == typed_here + typed_there)
        .map(|(book, _)| *book)
        .collect();
    assert_eq!(grew.len(), 1, "{counted:?}");
    assert_eq!(merged.written_on(yesterday, Some(grew[0])), typed_there);
    assert_eq!(merged.written_on(today, Some(grew[0])), typed_here);
}

impl Desk {
    /// A footnote of `words` anchored in the `nth` scene text, in the store.
    fn add_footnote(&self, nth: usize, words: &str) {
        let scene = {
            let store = self.db.get_store();
            let contents = store.contents.read().unwrap();
            let mut scenes: Vec<_> = contents
                .iter()
                .filter(|(_, c)| c.role == ContentRole::SceneText)
                .map(|(id, _)| *id)
                .collect();
            scenes.sort();
            scenes[nth]
        };
        direct_access::footnote::footnote_controller::create(
            &self.db,
            &self.hub,
            &mut common::undo_redo::UndoRedoManager::new(),
            None,
            &direct_access::footnote::dtos::CreateFootnoteDto {
                created_at: chrono::Utc::now(),
                updated_at: chrono::Utc::now(),
                uid: Default::default(),
                content: Some(scene),
                label: "1".into(),
                body: words.into(),
            },
            self.work_id(),
            -1,
        )
        .expect("footnote");
    }
}

/// Seven words written on the laptop and recorded `copy_day` days from today, five at
/// the desk recorded `desk_day` days from today, both after a count of two days ago,
/// then the two merged and the merged project recorded as the window does: what the
/// totals and the Book show on each of the last three days, oldest first. With
/// `footnote`, the laptop also wrote a footnote, which no daily count counts.
fn merged_days(copy_day: i64, desk_day: i64, footnote: bool) -> ([i64; 3], [i64; 3]) {
    let _day = fixed_today();
    let today = writer_today();
    let on = |n: i64| today + chrono::TimeDelta::days(n);
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("here")).unwrap();
    std::fs::create_dir_all(dir.path().join("there")).unwrap();
    let here = Desk::create(&dir.path().join("here").join("Novel.skrib"), false);
    let start = here.record(on(-2));
    here.save();
    let copy = dir.path().join("there").join("Novel.skrib");
    here.share(&copy);
    let there = Desk::open(&copy);

    there.write_scene(1, "One two three four five six seven.");
    if footnote {
        there.add_footnote(1, "A note of six words, not counted.");
    }
    let theirs = there.record(on(copy_day));
    there.save();
    here.write_scene(0, "Eight nine ten eleven twelve.");
    let mine = here.record(on(desk_day));
    here.save();
    assert_eq!(theirs.total_word_count - start.total_word_count, 7);
    assert_eq!(mine.total_word_count - start.total_word_count, 5);

    let aside = dir.path().join("set-aside");
    let plan = analyze(&here.path, &there.path);
    let done = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| None)).unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    let merged = Desk::open(&here.path);
    let counted = merged.record(today);
    assert_eq!(counted.total_word_count, start.total_word_count + 12);
    let book = counted
        .book_item_ids
        .iter()
        .zip(&counted.book_word_counts)
        .find(|(_, words)| **words == 12)
        .map(|(book, _)| *book)
        .expect("the Book both scenes are in");
    let totals = [-2, -1, 0].map(|n| merged.written_on(on(n), None));
    let books = [-2, -1, 0].map(|n| merged.written_on(on(n), Some(book)));
    (totals, books)
}

/// Whichever days the two wrote on, the merged history shows the seven words of the
/// laptop and the five of the desk, each on its own day, and nothing twice: on one
/// day both wrote, the twelve together. A merge made today of words both wrote
/// yesterday files nothing today.
#[test]
fn a_merge_shows_the_words_of_both_on_their_days_whatever_days_they_were() {
    for (copy_day, desk_day, expected) in [
        (-1, 0, [0, 7, 5]),
        (0, 0, [0, 0, 12]),
        (-1, -1, [0, 12, 0]),
        (0, -1, [0, 5, 7]),
    ] {
        let (totals, books) = merged_days(copy_day, desk_day, false);
        assert_eq!(
            totals, expected,
            "laptop {copy_day}, desk {desk_day}: totals"
        );
        assert_eq!(
            books, expected,
            "laptop {copy_day}, desk {desk_day}: the Book"
        );
    }
}

/// A footnote written on the laptop is counted by no daily count, before or after the
/// merge: the days show the same words as without it.
#[test]
fn a_footnote_brought_in_by_a_merge_adds_no_word_to_any_day() {
    let (totals, books) = merged_days(0, 0, true);
    assert_eq!(totals, [0, 0, 12]);
    assert_eq!(books, [0, 0, 12]);
}

/// The merge files today's row under the writer's calendar day, the one the window
/// files its rows under (`progress_management::writer_day`), whatever the machine's
/// other clocks say: with the writer's zone fourteen hours ahead of UTC, and twelve
/// behind (between them, one of the two is on another day than any other zone at
/// any moment), the merge's row is under that zone's today.
#[test]
fn a_merge_files_today_under_the_writers_calendar_day() {
    for hours in [14, -12] {
        let zone = jiff::tz::TimeZone::fixed(jiff::tz::offset(hours));
        let _zone = progress_management::writer_day::override_zone(zone);
        let today = progress_management::writer_day::today_key();
        let (dir, here, there) = each_wrote_a_scene();
        let aside = dir.path().join("set-aside");
        let plan = analyze(&here.path, &there.path);
        let done = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| None)).unwrap();
        assert_eq!(done.outcome, CopyMergeOutcome::Merged);
        let rows = skrib::read_bundle(&s(&here.path))
            .unwrap()
            .progress_snapshots;
        let written_last = rows
            .iter()
            .max_by_key(|r| r.updated_at.clone())
            .expect("the merge's row");
        assert_eq!(written_last.day, today.to_rfc3339(), "zone {hours:+}");
    }
}

// ── Carried files, through the files on disk ────────────────────────────────

/// Write `b` back at `path`, in the shape it has there.
fn write_back(path: &Path, b: &skrib::WorkBundle) {
    let folder = path.is_dir();
    let shape = if folder {
        SkribShape::ExplodedFolder
    } else {
        SkribShape::ZipFile
    };
    skrib::write_bundle(&s(path), shape, b).unwrap();
    // A folder is whole when the seal a save leaves says what it holds.
    if folder {
        let seal = skrib::seal::Seal::new(
            skrib::seal::SealState::Complete,
            &disk_baseline::identity(),
            &skrib::folder_state::Listing::scan(path).unwrap(),
            Vec::new(),
            &Default::default(),
        );
        skrib::seal::write(path, &seal).unwrap();
    }
}

/// Change the project file at `path`, as a save does: the state it leaves is on
/// record.
fn rewrite(path: &Path, change: impl FnOnce(&mut skrib::WorkBundle)) {
    let mut b = skrib::read_bundle(&s(path)).unwrap();
    change(&mut b);
    let state = lineage::state_fingerprint(&b);
    b.lineage.stamp(&state, &chrono::Utc::now().to_rfc3339());
    write_back(path, &b);
}

/// Change what the project file at `path` carries, as a save does.
fn carry(path: &Path, change: impl FnOnce(&mut std::collections::BTreeMap<String, Vec<u8>>)) {
    rewrite(path, |b| {
        let mut files = b
            .carried
            .iter()
            .map(|(path, f)| (path.clone(), f.bytes.clone()))
            .collect();
        change(&mut files);
        b.carried = files
            .into_iter()
            .map(|(path, bytes)| (path, skrib::CarriedFile::new(bytes)))
            .collect();
    });
}

fn carried_at(path: &Path) -> std::collections::BTreeMap<String, String> {
    skrib::read_bundle(&s(path))
        .unwrap()
        .carried
        .iter()
        .map(|(path, f)| (path.clone(), String::from_utf8_lossy(&f.bytes).into_owned()))
        .collect()
}

/// Bring `other` into `mine`, which must ask nothing.
fn merged_without_a_question(mine: &Path, other: &Path, aside: &Path) {
    let plan = analyze(mine, other);
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
    assert!(plan.conflict_keys.is_empty(), "{:?}", plan.conflict_keys);
    let done = try_apply(&merging(&plan, mine, other, aside, &|_| None)).unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
}

fn part(n: usize) -> String {
    format!("extension/parts/{n:03}.dat")
}

/// Forget what the file went through, as a build that keeps no record leaves it.
fn forget_the_past(path: &Path) {
    let mut b = skrib::read_bundle(&s(path)).unwrap();
    b.lineage = Default::default();
    b.history = Default::default();
    write_back(path, &b);
}

/// Fifty files made on each of two computers, and one copied before it was
/// finished: nothing is asked, whether or not the two files still say what they
/// had in common, and nothing is lost.
#[test]
fn a_hundred_carried_files_of_one_side_ask_nothing() {
    for known in [true, false] {
        let (dir, here, there) = two_computers();
        carry(&here.path, |files| {
            for n in 0..50 {
                files.insert(part(n), format!("here {n}\n").into_bytes());
            }
            files.insert(part(999), b"one\ntwo\n".to_vec());
        });
        carry(&there.path, |files| {
            for n in 50..100 {
                files.insert(part(n), format!("there {n}\n").into_bytes());
            }
            files.insert(part(999), b"one\n".to_vec());
        });
        if !known {
            forget_the_past(&here.path);
            forget_the_past(&there.path);
        }
        let base = analyze(&here.path, &there.path).base_kind;
        assert_eq!(base == CopyMergeBase::Snapshot, known);

        merged_without_a_question(&here.path, &there.path, &dir.path().join("aside"));
        let held = carried_at(&here.path);
        assert_eq!(held.len(), 101);
        assert_eq!(held[&part(3)], "here 3\n");
        assert_eq!(held[&part(73)], "there 73\n");
        assert_eq!(held[&part(999)], "one\ntwo\n");
    }
}

/// A file one computer removed and the other did not touch stays removed; one
/// the other added to is asked about.
#[test]
fn a_carried_file_removed_on_one_computer_is_not_brought_back_unasked() {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false).path;
    carry(&here, |files| {
        files.insert(part(1), b"one\n".to_vec());
        files.insert(part(2), b"one\n".to_vec());
    });
    let there = dir.path().join("Copy.skrib");
    Desk::open(&here).share(&there);
    carry(&here, |files| files.clear());
    carry(&there, |files| {
        files.insert(part(2), b"one\ntwo\n".to_vec());
        files.insert(part(3), b"new\n".to_vec());
    });
    let plan = analyze(&here, &there);
    assert_eq!(plan.base_kind, CopyMergeBase::Snapshot);
    assert_eq!(plan.conflict_keys, [format!("file/{}", part(2))]);
    let aside = dir.path().join("aside");
    let done = try_apply(&merging(&plan, &here, &there, &aside, &|_| Some("mine"))).unwrap();
    assert_eq!(done.outcome, CopyMergeOutcome::Merged);
    assert_eq!(carried_at(&here).into_keys().collect::<Vec<_>>(), [part(3)]);
}

/// Two files whose paths cannot stand side by side, one added on each computer,
/// are never both written, whatever is answered, in a project kept as one file
/// or as a folder, whether or not the two still say what they had in common.
#[test]
fn carried_files_that_cannot_stand_side_by_side_are_never_both_written() {
    const PAIRS: [[&str; 2]; 2] = [
        ["extension/a", "extension/a/b"],
        ["extension/A", "extension/a"],
    ];
    let mut merges = 0;
    for folder in [false, true] {
        for known in [true, false] {
            for (pair, turned) in [(0, false), (0, true), (1, false), (1, true)] {
                let [mut added_here, mut added_there] = PAIRS[pair];
                if turned {
                    std::mem::swap(&mut added_here, &mut added_there);
                }
                // Every combination of answers to what is asked about files:
                // none, and each side's.
                let mut combination = 0;
                loop {
                    let (dir, here, there) = if folder {
                        a_folder_and_its_copy()
                    } else {
                        two_computers()
                    };
                    let held = "extension/both".to_string();
                    for (path, added) in [(&here.path, added_here), (&there.path, added_there)] {
                        carry(path, |files| {
                            files.insert(held.clone(), b"both\n".to_vec());
                            files.insert(added.into(), format!("{added}\n").into_bytes());
                        });
                        if !known {
                            forget_the_past(path);
                        }
                    }
                    let plan = analyze(&here.path, &there.path);
                    assert_eq!(plan.base_kind == CopyMergeBase::Snapshot, known);
                    let asked: Vec<&String> = plan
                        .conflict_keys
                        .iter()
                        .filter(|key| key.starts_with("file/"))
                        .collect();
                    let answers = [None, Some("mine"), Some("other")];
                    let of = |key: &str| {
                        let n = asked.iter().position(|k| *k == key)?;
                        answers[combination / 3_usize.pow(n as u32) % 3]
                    };
                    let aside = dir.path().join("aside");
                    let dto = merging(&plan, &here.path, &there.path, &aside, &|key| {
                        if key.starts_with("file/") {
                            of(key)
                        } else {
                            Some("mine")
                        }
                    });
                    let case = format!(
                        "folder {folder}, known {known}, {added_here} and {added_there}, \
                         answers {:?}",
                        asked.iter().map(|k| of(k)).collect::<Vec<_>>()
                    );
                    let before = carried_at(&here.path);
                    let outcome = try_apply(&dto)
                        .unwrap_or_else(|e| panic!("{case}: {e}"))
                        .outcome;
                    let now = carried_at(&here.path);
                    if asked.iter().any(|key| of(key).is_none()) {
                        assert_eq!(outcome, CopyMergeOutcome::Unanswered, "{case}");
                        assert_eq!(now, before, "{case}");
                    } else {
                        assert_eq!(outcome, CopyMergeOutcome::Merged, "{case}");
                        let kept = match of(asked.first().expect(&case)) {
                            Some("other") => added_there,
                            _ => added_here,
                        };
                        let now: Vec<_> = now.into_keys().collect();
                        assert_eq!(now, [kept, "extension/both"], "{case}");
                    }
                    merges += 1;
                    combination += 1;
                    if combination == 3_usize.pow(asked.len() as u32) {
                        break;
                    }
                }
            }
        }
    }
    assert_eq!(merges, 2 * 2 * 4 * 3, "one question each time");
}

/// Three computers, each writing its own files and adding to one of them, whose
/// copies cross: each pair is brought together on two computers, and the results
/// are brought together again, twice over. Nothing is asked at any step, and in
/// the end each computer holds every file, whole.
#[test]
fn crossed_merges_between_three_copies_ask_nothing_and_lose_no_carried_file() {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name).join("Novel.skrib");
    let [one, two, three] = ["one", "two", "three"].map(|name| {
        std::fs::create_dir_all(dir.path().join(name)).unwrap();
        at(name)
    });
    let first = Desk::create(&one, false);
    first.share(&two);
    first.share(&three);
    drop(first);
    let aside = dir.path().join("aside");
    let own = |computer: usize| part(900 + computer);
    // What each has written in its own file so far.
    let mut whole = [String::new(), String::new(), String::new()];
    // Each computer writes: a new file, and one line more of the file of its own.
    let mut write = |computer: usize, path: &Path, round: usize| {
        whole[computer].push_str(&format!("round {round} of {computer}\n"));
        let mine = whole[computer].clone();
        carry(path, |files| {
            files.insert(part(100 * computer + round), b"done\n".to_vec());
            files.insert(own(computer), mine.into_bytes());
        });
    };
    // A file as it is now, carried to another computer.
    let sent = |from: &Path, n: usize| {
        let to = dir.path().join(format!("sent-{n}.skrib"));
        std::fs::copy(from, &to).unwrap();
        to
    };
    let paths = [&one, &two, &three];
    let mut copies = 0;
    let bring = |mine: &Path, other: &Path| {
        let plan = analyze(mine, other);
        if plan.outcome == CopyMergeAnalysis::NothingToMerge {
            return false;
        }
        merged_without_a_question(mine, other, &aside);
        true
    };
    let mut merges = 0;
    for round in 1..=3 {
        for (computer, path) in paths.iter().enumerate() {
            write(computer, path, round);
        }
        // Everyone sends its file, then goes on writing before the others' come.
        let as_sent: Vec<PathBuf> = paths
            .iter()
            .map(|path| {
                copies += 1;
                sent(path, copies)
            })
            .collect();
        for (computer, path) in paths.iter().enumerate() {
            write(computer, path, 10 + round);
        }
        for (computer, path) in paths.iter().enumerate() {
            for (from, copy) in as_sent.iter().enumerate() {
                if from != computer {
                    merges += bring(path, copy) as usize;
                }
            }
        }
    }
    assert!(merges >= 15, "the copies really crossed: {merges} merges");
    // At last nobody writes, and all is brought to each.
    let last: Vec<PathBuf> = paths
        .iter()
        .map(|path| {
            copies += 1;
            sent(path, copies)
        })
        .collect();
    for path in paths {
        for copy in &last {
            bring(path, copy);
        }
        let held = carried_at(path);
        assert_eq!(held.len(), 3 * 6 + 3, "{:?}", held.keys());
        for (computer, whole) in whole.iter().enumerate() {
            assert_eq!(&held[&own(computer)], whole);
        }
    }
}

// ── Being told of a merge ───────────────────────────────────────────────────

use copy_management::merge_events::{self, CopiesMerged, MergeListener};
use skrib::manuscript::fingerprint;

/// Hears the merges into one project. The registry is the process's, and other
/// tests merge at the same time.
struct Heard {
    path: String,
    events: std::sync::Mutex<Vec<CopiesMerged>>,
}

impl Heard {
    fn at(path: &Path) -> Arc<Self> {
        Arc::new(Heard {
            path: s(path),
            events: Default::default(),
        })
    }
    fn events(&self) -> Vec<CopiesMerged> {
        self.events.lock().unwrap().clone()
    }
}

impl MergeListener for Heard {
    fn on_merged(&self, event: &CopiesMerged) {
        if event.path == self.path {
            self.events.lock().unwrap().push(event.clone());
        }
    }
}

#[test]
fn a_merge_tells_which_manuscripts_went_in_and_which_came_out() {
    for (n, (dir, here, there)) in [each_wrote_a_scene(), a_folder_and_its_copy()]
        .into_iter()
        .enumerate()
    {
        let at = |path: &Path| fingerprint(&skrib::read_bundle(&s(path)).unwrap());
        let (mine, other) = (at(&here.path), at(&there.path));
        let heard = Heard::at(&here.path);
        let _listening = merge_events::register(format!("test.told.{n}"), heard.clone());
        // Another listener that breaks takes nothing from the merge, nor from
        // the one that hears.
        struct Broken(String);
        impl MergeListener for Broken {
            fn on_merged(&self, event: &CopiesMerged) {
                assert_ne!(event.path, self.0, "deliberately broken");
            }
        }
        let _broken = merge_events::register(
            format!("test.told.broken.{n}"),
            Arc::new(Broken(s(&here.path))),
        );

        // Asking what a merge would do is not one.
        let plan = analyze(&here.path, &there.path);
        assert!(heard.events().is_empty());
        let aside = dir.path().join("set-aside");
        let done = try_apply(&merging(&plan, &here.path, &there.path, &aside, &|_| None)).unwrap();
        assert_eq!(done.outcome, CopyMergeOutcome::Merged);

        let merged = at(&here.path);
        assert!(merged != mine && merged != other && mine != other);
        let unique_id = skrib::peek_manifest(&s(&here.path)).unwrap().work.unique_id;
        assert_eq!(
            heard.events(),
            [CopiesMerged {
                unique_id,
                path: s(&here.path),
                mine,
                other,
                merged,
            }]
        );
    }
}

/// A merge that wrote nothing tells nobody: refused because a file changed, left
/// with a question, or cancelled in time. One cancelled too late was made, and
/// is told.
#[test]
fn a_merge_that_was_not_made_is_not_told() {
    let (dir, here, there) = both_rewrote_a_scene();
    let aside = dir.path().join("set-aside");
    let heard = Heard::at(&here.path);
    let _listening = merge_events::register("test.not-told", heard.clone());
    let plan = analyze(&here.path, &there.path);
    let answered = merging(&plan, &here.path, &there.path, &aside, &|_| Some("both"));

    let mut stale = answered.clone();
    stale.plan_fingerprint = "0".repeat(32);
    let outcome = try_apply(&stale).unwrap().outcome;
    assert_eq!(outcome, CopyMergeOutcome::PlanChanged);

    let unanswered = merging(&plan, &here.path, &there.path, &aside, &|_| None);
    let outcome = try_apply(&unanswered).unwrap().outcome;
    assert_eq!(outcome, CopyMergeOutcome::Unanswered);

    let changed = apply_through(&answered, &|_| {
        Err(anyhow::Error::new(disk_baseline::Refused::bare(
            disk_baseline::Refusal::ChangedOnDisk,
        )))
    });
    assert_ne!(
        changed.map(|done| done.outcome).ok(),
        Some(CopyMergeOutcome::Merged)
    );

    use copy_management::merging::{PHASE_KEEPING_BOTH, PHASE_WRITING_MERGED};
    let (status, _) = merge_cancelled_at(PHASE_KEEPING_BOTH, &answered);
    assert_eq!(status, OperationStatus::Cancelled);
    assert!(heard.events().is_empty(), "{:?}", heard.events());

    let (status, _) = merge_cancelled_at(PHASE_WRITING_MERGED, &answered);
    assert_eq!(status, OperationStatus::Completed);
    assert_eq!(heard.events().len(), 1);
}

// ── What one side deleted, with no copy of the newest state they had in common ──

/// The first two scenes of `b`, by place.
fn scenes_of(b: &skrib::WorkBundle) -> Vec<(usize, usize)> {
    let scenes = b.binders.iter().enumerate().flat_map(|(at, binder)| {
        let rows = binder.items.iter().enumerate();
        rows.filter(|(_, it)| {
            let mut prose = it.item.prose_refs.iter();
            prose.any(|r| r.role == ContentRole::SceneText)
        })
        .map(move |(nth, _)| (at, nth))
    });
    scenes.take(2).collect()
}

/// The comments on the first scene of `b`.
fn comments_of(b: &mut skrib::WorkBundle) -> &mut Vec<skrib::CommentFile> {
    let (binder, nth) = scenes_of(b)[0];
    let row = &mut b.binders[binder].items[nth];
    let refs = &row.item.prose_refs;
    let text = refs.iter().find(|r| r.role == ContentRole::SceneText);
    let key = text.unwrap().file_id;
    row.comments.entry(key).or_default()
}

/// A project and its copy, with a comment on the first scene, "The harbour". Both then
/// made the same change to another scene, so no copy of the newest state they had in
/// common is kept. The comment is then deleted at the desk, or on the laptop.
fn a_comment_one_deleted(at_the_desk: bool) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let here = Desk::create(&dir.path().join("Novel.skrib"), false).path;
    rewrite(&here, |b| {
        let (binder, nth) = scenes_of(b)[0];
        b.binders[binder].items[nth].item.title = "The harbour".into();
        let now = "2026-08-04T09:00:00+00:00".to_string();
        comments_of(b).push(skrib::CommentFile {
            file_id: 1,
            uid: uuid::Uuid::from_u128(0xC0),
            created_at: now.clone(),
            updated_at: now,
            kind: common::entities::CommentAnchorKind::Document,
            author_name: "A. Writer".into(),
            author_initials: "AW".into(),
            body: "Is it late enough?".into(),
            resolved: false,
            orphaned: false,
            orphan_reason: common::entities::CommentOrphanReason::NotOrphaned,
            range_start: 0,
            range_length: 0,
            quote_prefix: String::new(),
            quote_exact: String::new(),
            quote_exact_truncated: false,
            quote_suffix: String::new(),
            block_ordinal_hint: 0,
            replies: Vec::new(),
        });
    });
    let there = dir.path().join("Copy.skrib");
    Desk::open(&here).share(&there);
    for path in [&here, &there] {
        rewrite(path, |b| {
            let (binder, nth) = scenes_of(b)[1];
            b.binders[binder].items[nth].item.title = "The storm".into();
        });
    }
    rewrite(if at_the_desk { &here } else { &there }, |b| {
        comments_of(b).clear()
    });
    let untouched = if at_the_desk { &there } else { &here };
    rewrite(untouched, |b| {
        let (binder, nth) = scenes_of(b)[1];
        b.binders[binder].items[nth].item.title = "The storm at night".into();
    });
    (dir, here, there)
}

/// The plan asks about a comment one of the two deleted: under its text, by what it
/// says, with a default that keeps it. It is kept until the writer says otherwise, and
/// goes when they do, whichever of the two deleted it.
#[test]
fn a_comment_one_side_deleted_is_a_question_of_the_plan() {
    for at_the_desk in [true, false] {
        for answer in [None, Some("mine"), Some("other")] {
            let case = format!("deleted at the desk: {at_the_desk}, answered {answer:?}");
            let (dir, here, there) = a_comment_one_deleted(at_the_desk);
            let plan = analyze(&here, &there);
            assert_eq!(plan.outcome, CopyMergeAnalysis::Ready, "{case}");
            assert_ne!(plan.base_kind, CopyMergeBase::Snapshot, "{case}");
            let at = plan
                .conflict_keys
                .iter()
                .position(|key| key.starts_with("notes/"))
                .unwrap_or_else(|| panic!("no question, {case}: {plan:?}"));
            let row = plan
                .row_keys
                .iter()
                .position(|key| *key == plan.conflict_row_keys[at])
                .unwrap();
            assert_eq!(plan.row_kinds[row], "note", "{case}");
            assert_eq!(plan.row_titles[row], "The harbour", "{case}");
            assert_eq!(plan.conflict_kinds[at], "removed_vs_changed", "{case}");
            assert_eq!(plan.conflict_allowed[at], "mine,other", "{case}");
            let (kept, holds, lacks) = if at_the_desk {
                ("other", &plan.conflict_other, &plan.conflict_mine)
            } else {
                ("mine", &plan.conflict_mine, &plan.conflict_other)
            };
            assert_eq!(plan.conflict_defaults[at], kept, "{case}");
            assert_eq!(holds[at], "Is it late enough?", "{case}");
            assert_eq!(lacks[at], "", "{case}");

            let key = plan.conflict_keys[at].clone();
            let aside = dir.path().join("aside");
            let dto = merging(&plan, &here, &there, &aside, &|k| {
                answer.filter(|_| k == key)
            });
            let done = try_apply(&dto).unwrap();
            assert_eq!(done.outcome, CopyMergeOutcome::Merged, "{case}");
            let mut merged = skrib::read_bundle(&s(&here)).unwrap();
            let held = comments_of(&mut merged).len();
            let expected = usize::from(answer.unwrap_or(kept) == kept);
            assert_eq!(held, expected, "{case}");
            assert!(merged.orphan_comments.is_empty(), "{case}");
        }
    }
}
