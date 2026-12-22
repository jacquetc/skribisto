// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The record of states (`skrib_format::lineage`) through the real write paths:
//! `save_work`, Save As, a backup, in both shapes, and through `load_work`.

use super::*;
use skrib::lineage;

/// The states of an ancestry, without their moments.
fn states(ancestry: &[lineage::Ancestor]) -> Vec<(String, u64)> {
    ancestry
        .iter()
        .map(|a| (a.fp.clone(), a.generation))
        .collect()
}

fn record_at(path: &str) -> lineage::Record {
    skrib::read_bundle(path)
        .unwrap()
        .lineage
        .record
        .expect("the file has a record")
}

fn state_at(path: &str) -> String {
    lineage::state_fingerprint(&skrib::read_bundle(path).unwrap())
}

/// A new project at `path`, saved once.
fn create(path: &std::path::Path, is_folder: bool) -> Computer {
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    new_work(
        &db,
        &hub,
        path.to_str().unwrap(),
        is_folder,
        NewWorkTemplate::Novel,
    );
    let c = Computer {
        db,
        hub,
        path: path.to_str().unwrap().to_string(),
    };
    assert_eq!(c.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    c
}

fn save_as(c: &Computer, target: &std::path::Path, as_folder: bool) {
    SaveAsUseCase::new(
        Box::new(SaveAsUnitOfWorkFactory::new(&c.db, &c.hub)),
        &SaveAsDto {
            media_root: String::new(),
            work_id: live_work_id(&c.db),
            file_name: target.to_str().unwrap().to_string(),
            as_folder,
            replace: String::new(),
        },
    )
    .execute(Box::new(|_| {}), Arc::new(AtomicBool::new(false)))
    .expect("save as");
}

fn backup(
    c: &Computer,
    into: &std::path::Path,
    known: Option<(&str, &str)>,
) -> crate::BackupResultDto {
    std::fs::create_dir_all(into).unwrap();
    let mut dto = plain_backup_dto(
        live_work_id(&c.db),
        vec![into.to_str().unwrap().to_string()],
        known.iter().map(|(hash, _)| hash.to_string()).collect(),
    );
    dto.last_known_paths = known.iter().map(|(_, path)| path.to_string()).collect();
    BackupNowUseCase::new(
        Box::new(BackupNowUnitOfWorkFactory::new(&c.db, &c.hub)),
        &dto,
    )
    .execute(Box::new(|_| {}), Arc::new(AtomicBool::new(false)))
    .expect("backup_now")
}

/// The sample project at `path`, as it reads once its file has settled: the
/// sample names one item in two binders, which the first read mends with a uid
/// of its own making. Written back, it reads the same every time.
fn settled_sample(path: &std::path::Path, shape: SkribShape) -> WorkBundle {
    let path = path.to_str().unwrap();
    let mut bundle = sample_bundle();
    bundle.manifest.shape = match shape {
        SkribShape::ExplodedFolder => ShapeTag::Folder,
        _ => ShapeTag::Zip,
    };
    skrib::write_bundle(path, shape, &bundle).unwrap();
    let mended = skrib::read_bundle(path).unwrap();
    skrib::write_bundle(path, shape, &mended).unwrap();
    skrib::read_bundle(path).unwrap()
}

#[test]
fn a_save_names_the_state_it_writes_in_both_shapes() {
    for is_folder in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir
            .path()
            .join(if is_folder { "Novel" } else { "Novel.skrib" });
        let here = create(&path, is_folder);

        let first = record_at(&here.path);
        assert_eq!(first.head.fp, state_at(&here.path), "folder: {is_folder}");
        assert_eq!(first.head.generation, 1);
        assert!(first.ancestry.is_empty());
        assert!(!first.head.at.is_empty());

        here.retitle("Second");
        assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
        let second = record_at(&here.path);
        assert_eq!(second.head.fp, state_at(&here.path));
        assert_ne!(second.head.fp, first.head.fp);
        assert_eq!(second.head.generation, 2);
        assert_eq!(states(&second.ancestry), vec![(first.head.fp.clone(), 1)]);

        // A save that changes nothing names the same state: the record stays as
        // it is, its moment included.
        assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
        assert_eq!(record_at(&here.path), second);

        // And so does opening the project and saving it.
        drop(here);
        let again = Computer::open(&path);
        assert_eq!(again.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
        assert_eq!(record_at(&again.path), second, "folder: {is_folder}");
        // Every state was named as it was saved: the record says it lacks none.
        assert_eq!(second.forgotten, lineage::Forgotten::default());
    }
}

#[test]
fn a_save_as_and_a_backup_carry_the_record() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Novel.skrib");
    let here = create(&path, false);
    here.retitle("Second");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    let record = record_at(&here.path);
    assert_eq!(record.head.generation, 2);

    // A backup of the saved project is that state, with its past.
    let kept = backup(&here, &dir.path().join("backups"), None);
    let kept_path = kept.succeeded_paths[0].clone();
    assert_eq!(record_at(&kept_path), record);
    assert_eq!(record.head.fp, state_at(&kept_path));

    // A backup of a project ahead of its file is the next state, and the file's
    // own record is left alone.
    here.retitle("Unsaved");
    let ahead = backup(&here, &dir.path().join("backups-ahead"), None);
    let ahead_record = record_at(&ahead.succeeded_paths[0]);
    assert_eq!(ahead_record.head.generation, 3);
    assert_eq!(ahead_record.head.fp, state_at(&ahead.succeeded_paths[0]));
    assert_eq!(ahead_record.ancestry.len(), 2);
    assert_eq!(ahead_record.forgotten, lineage::Forgotten::default());
    assert_eq!(record_at(&here.path), record);
    here.retitle("Second");

    // Save As, to a single file and to a folder: the same state under the same
    // name, with the same past. (The window follows the last one.)
    let single = dir.path().join("elsewhere").join("Copy.skrib");
    std::fs::create_dir_all(single.parent().unwrap()).unwrap();
    save_as(&here, &single, false);
    assert_eq!(record_at(single.to_str().unwrap()), record);
    let folder = dir.path().join("elsewhere").join("AsFolder");
    save_as(&here, &folder, true);
    let in_folder = record_at(folder.to_str().unwrap());
    assert_eq!(in_folder.head.fp, record.head.fp);
    assert_eq!(in_folder.head.generation, record.head.generation);
    assert_eq!(in_folder.ancestry, record.ancestry);
    assert_eq!(in_folder.forgotten, record.forgotten);
    assert_eq!(state_at(folder.to_str().unwrap()), record.head.fp);
}

/// The record grows while the content comes back to what a backup holds: the
/// backup is still skipped.
#[test]
fn a_backup_is_still_skipped_when_only_the_record_moved() {
    let dir = tempfile::tempdir().unwrap();
    let here = create(&dir.path().join("Novel.skrib"), false);
    let title = here.title_on_disk();
    let dest = dir.path().join("backups");
    let first = backup(&here, &dest, None);
    assert_eq!(first.succeeded_paths.len(), 1);

    here.retitle("Elsewhere for a moment");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    here.retitle(&title);
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    assert_eq!(record_at(&here.path).head.generation, 3);

    let second = backup(
        &here,
        &dest,
        Some((&first.content_hash, &first.succeeded_paths[0])),
    );
    assert_eq!(second.content_hash, first.content_hash);
    assert_eq!(second.skipped_directories.len(), 1, "{second:?}");
    assert!(second.succeeded_paths.is_empty());
}

/// The hash a backup is skipped by is the same for a file with a record, a
/// snapshot and a pinned text as for the same project without any.
#[test]
fn the_hash_a_backup_is_skipped_by_ignores_the_record() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("plain.skrib");
    let recorded = dir.path().join("recorded.skrib");
    let mut bundle = sample_bundle();
    bundle.manifest.shape = ShapeTag::Zip;
    skrib::write_bundle(plain.to_str().unwrap(), SkribShape::ZipFile, &bundle).unwrap();
    let state = lineage::state_fingerprint(&bundle);
    bundle.lineage.stamp(&state, "2026-01-01T00:00:00+00:00");
    let shared = bundle.clone();
    bundle
        .lineage
        .share(&shared, "the laptop", "2026-01-01T00:00:00+00:00");
    skrib::write_bundle(recorded.to_str().unwrap(), SkribShape::ZipFile, &bundle).unwrap();
    assert!(
        !skrib::read_bundle(recorded.to_str().unwrap())
            .unwrap()
            .lineage
            .snapshots
            .is_empty()
    );

    let hash = |path: &std::path::Path, into: &str| {
        let c = Computer::open(path);
        backup_hash(&c.db, &c.hub, live_work_id(&c.db), &dir.path().join(into))
    };
    assert_eq!(hash(&plain, "a"), hash(&recorded, "b"));
}

/// A save writes `lineage.ron` into the folder, and the folder is still the
/// one its seal describes: it opens for writing, here and for the look a
/// session takes every few seconds.
#[test]
fn a_folder_is_whole_after_a_save_that_writes_the_record() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Novel");
    let here = create(&root, true);
    here.retitle("Second");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    assert!(root.join(lineage::LINEAGE_FILE).is_file());
    assert_eq!(crate::disk_baseline::folder_reasons_now(&root), None);
    drop(here);

    let again = Computer::open(&root);
    let work = common::open_work::OpenWork::of(&again.db, live_work_id(&again.db));
    assert_eq!(crate::disk_baseline::reading(work), None);
    again.retitle("Third");
    assert_eq!(again.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    assert_eq!(record_at(&again.path).head.generation, 3);
    assert_eq!(crate::disk_baseline::folder_reasons_now(&root), None);
}

/// A project opened from a copy keeps what the copy came with through its own
/// saves: the mark, the snapshot, and the texts the snapshot names.
#[test]
fn a_save_keeps_the_snapshot_and_the_mark_a_copy_came_with() {
    for is_folder in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir
            .path()
            .join(if is_folder { "Copy" } else { "Copy.skrib" });
        let shape = if is_folder {
            SkribShape::ExplodedFolder
        } else {
            SkribShape::ZipFile
        };
        let mut bundle = settled_sample(&path, shape);
        let state = lineage::state_fingerprint(&bundle);
        bundle.lineage.stamp(&state, "2026-01-01T00:00:00+00:00");
        let shared = bundle.clone();
        bundle
            .lineage
            .share(&shared, "the laptop", "2026-01-01T00:00:00+00:00");
        let pinned = bundle.lineage.named_texts();
        assert!(!pinned.is_empty(), "the sample has texts to pin");
        skrib::write_bundle(path.to_str().unwrap(), shape, &bundle).unwrap();
        assert_eq!(state_at(path.to_str().unwrap()), state);

        if is_folder {
            crate::disk_baseline::decide_folder(&path, crate::disk_baseline::FolderDecision::Trust);
        }
        let here = Computer::open(&path);
        here.retitle("Changed on the laptop");
        assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);

        let saved = skrib::read_bundle(&here.path).unwrap();
        let record = saved.lineage.record.clone().expect("a record");
        assert_eq!(record.head.generation, 2, "folder: {is_folder}");
        assert_eq!(
            record.shared_mark(&state).map(|s| s.label.as_str()),
            Some("the laptop")
        );
        assert!(
            saved.lineage.snapshot(&state).is_some(),
            "the snapshot is gone"
        );
        for hash in &pinned {
            assert!(
                saved.lineage.texts.contains_key(hash) || saved.history.blobs.contains_key(hash),
                "a text the snapshot names is gone (folder: {is_folder})"
            );
        }
    }
}

#[test]
fn a_new_project_saved_over_another_keeps_no_record_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tidewrack.skrib");
    let mut replaced = sample_bundle();
    replaced.manifest.shape = ShapeTag::Zip;
    let state = lineage::state_fingerprint(&replaced);
    replaced.lineage.stamp(&state, "2026-01-01T00:00:00+00:00");
    let shared = replaced.clone();
    replaced
        .lineage
        .share(&shared, "the laptop", "2026-01-01T00:00:00+00:00");
    skrib::write_bundle(path.to_str().unwrap(), SkribShape::ZipFile, &replaced).unwrap();

    let here = create(&path, false);
    let saved = skrib::read_bundle(&here.path).unwrap();
    let record = saved.lineage.record.expect("its own record");
    assert_eq!(record.head.generation, 1);
    assert_eq!(record.generation_of(&state), None);
    assert!(record.shared.is_empty());
    assert!(saved.lineage.snapshots.is_empty());
    assert!(saved.lineage.texts.is_empty());
}

/// A file with no record, as every project saved before the record existed: the
/// session that opens it puts the state it found on record before the one it
/// writes, so that a copy taken of the file as it was is an earlier state.
#[test]
fn the_state_a_file_without_a_record_was_opened_on_is_put_on_record() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Old.skrib");
    settled_sample(&path, SkribShape::ZipFile);
    let found = state_at(path.to_str().unwrap());
    assert!(
        skrib::read_bundle(path.to_str().unwrap())
            .unwrap()
            .lineage
            .record
            .is_none()
    );

    let here = Computer::open(&path);
    here.retitle("Edited");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    let record = record_at(&here.path);
    assert_eq!(states(&record.ancestry), vec![(found, 1)]);
    assert_eq!(record.head.generation, 2);
    assert_eq!(record.head.fp, state_at(&here.path));
}

/// A file whose record stops one state short: a build that keeps no record
/// saved it, carrying `lineage.ron` as a file it does not know.
#[test]
fn the_state_a_stale_record_does_not_name_is_put_on_record() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Novel.skrib");
    let here = create(&path, false);
    let known = record_at(&here.path);
    drop(here);

    // That build's save: other content, the record as it was.
    let mut bundle = skrib::read_bundle(path.to_str().unwrap()).unwrap();
    bundle.manifest.work.title = "Saved by a build that keeps no record".into();
    skrib::write_bundle(path.to_str().unwrap(), SkribShape::ZipFile, &bundle).unwrap();
    let unnamed = state_at(path.to_str().unwrap());
    assert_eq!(record_at(path.to_str().unwrap()), known);
    assert_ne!(unnamed, known.head.fp);

    let here = Computer::open(&path);
    here.retitle("Edited");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    let record = record_at(&here.path);
    assert_eq!(
        states(&record.ancestry),
        vec![(known.head.fp.clone(), 1), (unnamed, 2),]
    );
    assert_eq!(record.head.generation, 3);
    // It may have saved others before that one.
    let marked = lineage::Forgotten {
        own: 2,
        unrecorded: 2,
        ..Default::default()
    };
    assert_eq!(record.forgotten, marked);
}

/// The same when the session saves without changing anything: the state written is the
/// one found, and nobody knows it any better.
#[test]
fn a_save_that_changes_nothing_says_a_state_found_was_nobodys() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Novel.skrib");
    drop(create(&path, false));
    let mut bundle = skrib::read_bundle(path.to_str().unwrap()).unwrap();
    bundle.manifest.work.title = "Saved by a build that keeps no record".into();
    skrib::write_bundle(path.to_str().unwrap(), SkribShape::ZipFile, &bundle).unwrap();
    let found = state_at(path.to_str().unwrap());

    let here = Computer::open(&path);
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    let record = record_at(&here.path);
    assert_eq!((record.head.fp.clone(), record.head.generation), (found, 2));
    assert!(record.head.at.is_empty(), "nobody knows when");
    assert_eq!((record.forgotten.own, record.forgotten.unrecorded), (2, 2));
}

/// What `stamp_lineage` would put on a record that knows nothing, for the
/// project `c` has open: the states before the head it is told.
fn would_put_on_record(c: &Computer, unique_id: &str) -> Vec<String> {
    let mut lineage = lineage::Lineage::default();
    crate::work_io::stamp_lineage(&mut lineage, c.work(), unique_id, &"f".repeat(32), "");
    lineage
        .record
        .unwrap()
        .ancestry
        .into_iter()
        .map(|a| a.fp)
        .collect()
}

fn unique_id_at(path: &str) -> String {
    skrib::read_bundle(path).unwrap().manifest.work.unique_id
}

/// The state a session was opened on is put on record by its first save, and
/// never again: a thousand saves later the ancestry has forgotten it, and a
/// record that does not know it must not be told it came just before the head.
#[test]
fn the_state_opened_on_is_put_on_record_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Old.skrib");
    settled_sample(&path, SkribShape::ZipFile);
    let found = state_at(path.to_str().unwrap());
    let uid = unique_id_at(path.to_str().unwrap());

    let here = Computer::open(&path);
    assert_eq!(would_put_on_record(&here, &uid), vec![found.clone()]);
    here.retitle("Edited");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    assert!(record_at(&here.path).generation_of(&found).is_some());
    assert_eq!(would_put_on_record(&here, &uid), Vec::<String>::new());
}

/// A backup or a copy written elsewhere does not put the project's own file
/// past the state it was opened on: the next save still has to.
#[test]
fn a_backup_does_not_settle_the_state_opened_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Old.skrib");
    settled_sample(&path, SkribShape::ZipFile);
    let found = state_at(path.to_str().unwrap());
    let uid = unique_id_at(path.to_str().unwrap());

    let here = Computer::open(&path);
    here.retitle("Edited");
    backup(&here, &dir.path().join("backups"), None);
    assert_eq!(would_put_on_record(&here, &uid), vec![found]);
}

/// Closing a project forgets the state it was opened on: the key is used again
/// by whatever is opened next in the same store.
#[test]
fn a_closed_project_leaves_no_state_it_was_opened_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Old.skrib");
    settled_sample(&path, SkribShape::ZipFile);
    let found = state_at(path.to_str().unwrap());
    let uid = unique_id_at(path.to_str().unwrap());

    let here = Computer::open(&path);
    let key = here.work();
    assert_eq!(would_put_on_record(&here, &uid), vec![found]);
    work_management_controller::close_work(
        &here.db,
        &here.hub,
        &CloseWorkDto {
            work_id: live_work_id(&here.db),
        },
    )
    .expect("close_work");
    let mut lineage = lineage::Lineage::default();
    crate::work_io::stamp_lineage(&mut lineage, key, &uid, &"f".repeat(32), "");
    assert!(lineage.record.unwrap().ancestry.is_empty());
}

/// A project of the first Skribisto names no state. Opened where another
/// project was, it does not inherit that one's.
#[test]
fn a_project_that_names_no_state_does_not_keep_the_one_before_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Old.skrib");
    settled_sample(&path, SkribShape::ZipFile);
    let uid = unique_id_at(path.to_str().unwrap());
    let here = Computer::open(&path);
    let key = here.work();
    assert_eq!(would_put_on_record(&here, &uid).len(), 1);

    // What `load_work` does with a file that names no state, for the same key.
    crate::work_io::forget_opened(key);
    assert!(would_put_on_record(&here, &uid).is_empty());
}

// ── A file this session never held ───────────────────────────────────────────
//
// Saving is stopped on a file another computer's save put in the project's
// place. Whatever this session then writes is its own work, which does not come
// after the states that file went through (`work_io::own_line`).

/// Rewrite the first scene text of the project `c` has open.
fn rewrite_scene(c: &Computer, text: &str) {
    let store = c.db.get_store();
    let mut contents = store.contents.write().unwrap();
    let id = *contents
        .iter()
        .filter(|(_, content)| content.role == ContentRole::SceneText)
        .map(|(id, _)| id)
        .min()
        .expect("the project has a scene text");
    let mut content = contents.get(&id).cloned().unwrap();
    content.data = text.to_string();
    contents.insert(id, content);
}

/// The digest a stopped save says it found on disk: the writer's answer.
fn shown(refused: &crate::SaveResultDto) -> String {
    assert_eq!(
        refused.outcome,
        crate::disk_baseline::OUTCOME_CHANGED_ON_DISK
    );
    let detail: serde_json::Value = serde_json::from_str(&refused.detail).unwrap();
    detail["disk_digest"].as_str().unwrap().to_string()
}

fn relation(mine: &std::path::Path, other: &std::path::Path) -> lineage::Relation {
    let (m, o) = (
        skrib::read_bundle(mine.to_str().unwrap()).unwrap(),
        skrib::read_bundle(other.to_str().unwrap()).unwrap(),
    );
    let (mf, of) = (
        lineage::state_fingerprint(&m),
        lineage::state_fingerprint(&o),
    );
    lineage::relate(&lineage::Copy::of(&m, &mf), &lineage::Copy::of(&o, &of)).relation
}

/// Two computers on one project: `here` made it and saved a scene both know,
/// then `there` rewrote the scene and saved over the file. Returns the two and
/// a copy of the file as `there` left it.
fn another_computer_saved(dir: &std::path::Path) -> (Computer, Computer, std::path::PathBuf) {
    let path = dir.join("Novel.skrib");
    let here = create(&path, false);
    rewrite_scene(&here, "What both know.\n");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    let there = Computer::open(&path);
    rewrite_scene(&there, "Written there.\n");
    assert_eq!(there.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    let theirs = dir.join("theirs.skrib");
    std::fs::copy(&path, &theirs).unwrap();
    (here, there, theirs)
}

#[test]
fn a_version_kept_over_another_computers_is_not_a_later_state_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let (here, _there, theirs) = another_computer_saved(dir.path());
    let path = std::path::PathBuf::from(&here.path);
    let their_record = record_at(theirs.to_str().unwrap());

    here.retitle("Mine");
    let answer = shown(&here.save(""));
    assert_eq!(
        here.save(&answer).outcome,
        crate::disk_baseline::OUTCOME_SAVED
    );

    // The project never held the other computer's state, and says so.
    let mine = record_at(&here.path);
    assert!(mine.generation_of(&their_record.head.fp).is_none());
    assert_eq!(relation(&path, &theirs), lineage::Relation::BothChanged);
    assert_eq!(relation(&theirs, &path), lineage::Relation::BothChanged);

    // Its history keeps the text that computer wrote, as a version of another
    // line: the newest version both name is the one from before they parted,
    // and that is the base the two are brought together over.
    let (m, o) = (
        skrib::read_bundle(&here.path).unwrap(),
        skrib::read_bundle(theirs.to_str().unwrap()).unwrap(),
    );
    let theirs_in_mine: Vec<bool> = m
        .history
        .entries
        .iter()
        .filter(|e| e.at == their_record.head.at)
        .map(|e| e.another_line)
        .collect();
    assert!(
        !theirs_in_mine.is_empty(),
        "the other computer's version is gone"
    );
    assert!(
        theirs_in_mine.iter().all(|marked| *marked),
        "a version recorded by the other computer's save reads as this project's"
    );
    let base = lineage::base(
        &m,
        &lineage::state_fingerprint(&m),
        &o,
        &lineage::state_fingerprint(&o),
    );
    let scene: Vec<&str> = base
        .texts
        .iter()
        .filter(|((_, kind), _)| kind == "scene")
        .map(|(_, base)| base.text.as_str())
        .filter(|text| !text.is_empty())
        .collect();
    assert_eq!(scene, ["What both know.\n"]);

    // From then on the session saves as before, on its own line.
    here.retitle("Mine, later");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    assert_eq!(relation(&path, &theirs), lineage::Relation::BothChanged);
}

#[test]
fn a_copy_written_while_another_computers_file_is_there_is_not_a_later_state_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let (here, _there, theirs) = another_computer_saved(dir.path());
    let path = std::path::PathBuf::from(&here.path);

    here.retitle("Mine");
    let _ = shown(&here.save(""));
    // A rescue copy, and Save As: both leave the project as it was found.
    let rescue = dir.path().join("rescue.skrib");
    assert_eq!(
        here.save_to(&rescue, "").outcome,
        crate::disk_baseline::OUTCOME_SAVED
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        std::fs::read(&theirs).unwrap()
    );
    assert_eq!(relation(&path, &rescue), lineage::Relation::BothChanged);

    let copy = dir.path().join("Mine.skrib");
    here.save_as(&copy, "").expect("save as");
    assert_eq!(relation(&theirs, &copy), lineage::Relation::BothChanged);
}

/// Something puts an earlier file of the project back while the session is
/// open (a sync service, a restore done by hand). Every state it names is one
/// this session held: the session's record goes on, with the mark of the copy
/// written meanwhile, and the generation never goes back.
#[test]
fn an_earlier_state_put_back_is_gone_on_from_the_sessions_record() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Novel.skrib");
    let mut bundle = settled_sample(&path, SkribShape::ZipFile);
    let first = lineage::state_fingerprint(&bundle);
    bundle.lineage.stamp(&first, "2026-01-01T00:00:00+00:00");
    skrib::write_bundle(path.to_str().unwrap(), SkribShape::ZipFile, &bundle).unwrap();
    let earlier = std::fs::read(&path).unwrap();
    // A copy for another computer was written of that state: the project's own
    // record says so.
    bundle
        .lineage
        .mark_copied_out("the laptop", "2026-01-01T00:00:01+00:00");
    skrib::write_bundle(path.to_str().unwrap(), SkribShape::ZipFile, &bundle).unwrap();

    let here = Computer::open(&path);
    here.retitle("Second");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    let second = record_at(&here.path);
    assert_eq!(second.head.generation, 2);
    std::fs::write(&path, &earlier).unwrap();

    here.retitle("Third");
    let answer = shown(&here.save(""));
    assert_eq!(
        here.save(&answer).outcome,
        crate::disk_baseline::OUTCOME_SAVED
    );
    let third = record_at(&here.path);
    assert_eq!(
        states(&third.ancestry),
        vec![(first.clone(), 1), (second.head.fp.clone(), 2)]
    );
    assert_eq!(third.head.generation, 3, "the generation went back");
    assert_eq!(
        third.shared_mark(&first).map(|s| s.label.as_str()),
        Some("the laptop"),
        "the mark of the copy written is gone"
    );
}

// ── Versions of another line ─────────────────────────────────────────────────

/// Each version of the first scene text in the history at `path`, oldest
/// first: its text, and whether it is marked as recorded on another line.
fn scene_versions(path: &str) -> Vec<(String, bool)> {
    let file = skrib::read_bundle(path).unwrap();
    let scene = file.binders.iter().flat_map(|b| &b.items).find_map(|item| {
        item.item
            .prose_refs
            .iter()
            .any(|r| r.role == ContentRole::SceneText)
            .then_some(item.item.uid)
    });
    file.history
        .entries
        .iter()
        .filter(|e| Some(e.item_uid) == scene && e.role == ContentRole::SceneText)
        .map(|e| {
            (
                file.history.blobs.get(&e.hash).cloned().unwrap_or_default(),
                e.another_line,
            )
        })
        .collect()
}

/// The version of the scene text two files would be brought together over.
fn scene_base(mine: &std::path::Path, other: &std::path::Path) -> Vec<String> {
    let (m, o) = (
        skrib::read_bundle(mine.to_str().unwrap()).unwrap(),
        skrib::read_bundle(other.to_str().unwrap()).unwrap(),
    );
    let base = lineage::base(
        &m,
        &lineage::state_fingerprint(&m),
        &o,
        &lineage::state_fingerprint(&o),
    );
    base.texts
        .iter()
        .filter(|((_, kind), _)| kind == "scene")
        .map(|(_, base)| base.text.clone())
        .filter(|text| !text.is_empty())
        .collect()
}

/// Whether the history at `path` holds `text` for the scene, and how.
fn holds(path: &str, text: &str) -> Option<bool> {
    scene_versions(path)
        .into_iter()
        .find(|(t, _)| t == text)
        .map(|(_, other)| other)
}

/// Both computers have the project open. Here saves two more drafts. There,
/// whose window is behind, keeps its version over the file; that file comes
/// back, and here keeps its version in turn. Neither computer's drafts are
/// ever taken out of a history: each file holds its own drafts as its own,
/// and the other's as versions of another line.
#[test]
fn a_round_trip_between_two_computers_keeps_each_ones_own_drafts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Novel.skrib");
    let here = create(&path, false);
    rewrite_scene(&here, "What both know.\n");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    let there = Computer::open(&path);
    rewrite_scene(&here, "Here, second draft.\n");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    rewrite_scene(&here, "Here, third draft.\n");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);

    rewrite_scene(&there, "There.\n");
    let answer = shown(&there.save(""));
    assert_eq!(
        there.save(&answer).outcome,
        crate::disk_baseline::OUTCOME_SAVED
    );
    // There's file: here's drafts are kept, as versions of another line.
    assert_eq!(holds(&path_str(&path), "Here, second draft.\n"), Some(true));
    assert_eq!(holds(&path_str(&path), "Here, third draft.\n"), Some(true));
    assert_eq!(holds(&path_str(&path), "There.\n"), Some(false));
    let theirs = dir.path().join("theirs.skrib");
    std::fs::copy(&path, &theirs).unwrap();

    rewrite_scene(&here, "Here, fourth draft.\n");
    let answer = shown(&here.save(""));
    assert_eq!(
        here.save(&answer).outcome,
        crate::disk_baseline::OUTCOME_SAVED
    );
    // Here's file: its own drafts are its own again, there's is kept marked.
    // (The version both knew is older than the three newest of here's own, all
    // saved within the hour: retention has let it go, as it would have with no
    // other computer.)
    for draft in [
        "Here, second draft.\n",
        "Here, third draft.\n",
        "Here, fourth draft.\n",
    ] {
        assert_eq!(holds(&here.path, draft), Some(false), "{draft:?}");
    }
    assert_eq!(holds(&here.path, "There.\n"), Some(true));
    assert_eq!(relation(&path, &theirs), lineage::Relation::BothChanged);
    assert_eq!(relation(&theirs, &path), lineage::Relation::BothChanged);
    // Neither side's draft is ever taken for the version both had: with the
    // one they shared thinned away here, the scene has no base, and bringing
    // the two together asks.
    let base = scene_base(&path, &theirs);
    assert!(
        base.iter().all(|text| text == "What both know.\n"),
        "{base:?}"
    );
}

fn path_str(path: &std::path::Path) -> String {
    path.to_str().unwrap().to_string()
}

/// A backup written while another computer's file is where the project lives
/// is a state of this session's line, not a later state of that file.
#[test]
fn a_backup_written_over_another_computers_file_is_not_a_later_state_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let (here, _there, theirs) = another_computer_saved(dir.path());
    here.retitle("Mine");
    let _ = shown(&here.save(""));
    let into = dir.path().join("backups");
    let kept = backup(&here, &into, None);
    let file = std::path::PathBuf::from(&kept.succeeded_paths[0]);
    assert_eq!(relation(&file, &theirs), lineage::Relation::BothChanged);
    assert_eq!(relation(&theirs, &file), lineage::Relation::BothChanged);
    assert_eq!(holds(&path_str(&file), "Written there.\n"), Some(true));
    assert_eq!(holds(&path_str(&file), "What both know.\n"), Some(false));
    assert_eq!(scene_base(&file, &theirs), ["What both know.\n"]);
}

/// A file with no record, as every project saved before the record existed,
/// open on two computers. There saves first, with a record; here keeps its
/// version: it is not a later state of there's.
#[test]
fn a_file_without_a_record_kept_over_another_computers_stays_on_its_own_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Novel.skrib");
    {
        let first = create(&path, false);
        rewrite_scene(&first, "What both know.\n");
        assert_eq!(first.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    }
    // As a build that keeps no record left it.
    let mut bundle = skrib::read_bundle(path.to_str().unwrap()).unwrap();
    bundle.lineage = Default::default();
    skrib::write_bundle(path.to_str().unwrap(), SkribShape::ZipFile, &bundle).unwrap();
    let opened = state_at(path.to_str().unwrap());

    let here = Computer::open(&path);
    let there = Computer::open(&path);
    rewrite_scene(&there, "Written there.\n");
    assert_eq!(there.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    let theirs = dir.path().join("theirs.skrib");
    std::fs::copy(&path, &theirs).unwrap();

    here.retitle("Mine");
    let answer = shown(&here.save(""));
    assert_eq!(
        here.save(&answer).outcome,
        crate::disk_baseline::OUTCOME_SAVED
    );
    let mine = record_at(&here.path);
    assert_eq!(states(&mine.ancestry), vec![(opened, 1)]);
    assert_eq!(mine.head.generation, 2);
    assert_eq!(relation(&path, &theirs), lineage::Relation::BothChanged);
    assert_eq!(relation(&theirs, &path), lineage::Relation::BothChanged);
    assert_eq!(holds(&here.path, "Written there.\n"), Some(true));
}

/// A copy holding the snapshot of the state it was written at is open here.
/// The project it was written from (which never holds that snapshot) is put
/// in its place by a sync service, and the writer keeps their version: the
/// snapshot of the state both started from is still in the file.
#[test]
fn keeping_my_version_keeps_the_snapshot_this_file_came_with() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Copy.skrib");
    let mut bundle = settled_sample(&path, SkribShape::ZipFile);
    let state = lineage::state_fingerprint(&bundle);
    bundle.lineage.stamp(&state, "2026-01-01T00:00:00+00:00");
    let mut desk = bundle.clone();
    desk.lineage
        .mark_copied_out("the laptop", "2026-01-01T00:00:00+00:00");
    desk.manifest.work.title = "Changed at the desk".into();
    let desk_state = lineage::state_fingerprint(&desk);
    desk.lineage.stamp(&desk_state, "2026-01-02T00:00:00+00:00");
    let desk_path = dir.path().join("desk.skrib");
    skrib::write_bundle(desk_path.to_str().unwrap(), SkribShape::ZipFile, &desk).unwrap();
    let shared = bundle.clone();
    bundle
        .lineage
        .share(&shared, "the laptop", "2026-01-01T00:00:00+00:00");
    skrib::write_bundle(path.to_str().unwrap(), SkribShape::ZipFile, &bundle).unwrap();

    let here = Computer::open(&path);
    std::fs::copy(&desk_path, &path).unwrap();
    here.retitle("Changed on the laptop");
    let answer = shown(&here.save(""));
    assert_eq!(
        here.save(&answer).outcome,
        crate::disk_baseline::OUTCOME_SAVED
    );
    let saved = skrib::read_bundle(&here.path).unwrap();
    assert!(
        saved.lineage.snapshot(&state).is_some(),
        "the snapshot is gone"
    );
    let (m, o) = (
        saved,
        skrib::read_bundle(desk_path.to_str().unwrap()).unwrap(),
    );
    let base = lineage::base(
        &m,
        &lineage::state_fingerprint(&m),
        &o,
        &lineage::state_fingerprint(&o),
    );
    assert_eq!(base.kind, lineage::BaseKind::Snapshot);
    assert_eq!(relation(&path, &desk_path), lineage::Relation::BothChanged);
}

/// The other computer's file has lost its record (a build that keeps none
/// wrote it, or the record was damaged): its saves' versions are still not
/// this project's.
#[test]
fn versions_of_another_computers_file_without_a_record_are_not_this_projects() {
    let dir = tempfile::tempdir().unwrap();
    let (here, _there, theirs) = another_computer_saved(dir.path());
    let path = std::path::PathBuf::from(&here.path);
    let mut found = skrib::read_bundle(&here.path).unwrap();
    found.lineage = Default::default();
    skrib::write_bundle(&here.path, SkribShape::ZipFile, &found).unwrap();

    here.retitle("Mine");
    let answer = shown(&here.save(""));
    assert_eq!(
        here.save(&answer).outcome,
        crate::disk_baseline::OUTCOME_SAVED
    );
    assert_eq!(holds(&here.path, "Written there.\n"), Some(true));
    assert_eq!(holds(&here.path, "What both know.\n"), Some(false));
    assert_eq!(scene_base(&path, &theirs), ["What both know.\n"]);
}

/// The other computer saved so often that its record no longer names the
/// state the two shared, nor its own first saves after it: their versions are
/// still not this project's.
#[test]
fn versions_of_saves_another_computers_record_forgot_are_not_this_projects() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Novel.skrib");
    let here = create(&path, false);
    rewrite_scene(&here, "What both know.\n");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    let there = Computer::open(&path);
    rewrite_scene(&there, "There, first.\n");
    assert_eq!(there.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    rewrite_scene(&there, "There, second.\n");
    assert_eq!(there.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    // As the cap leaves it: the head alone.
    let mut found = skrib::read_bundle(&here.path).unwrap();
    if let Some(record) = &mut found.lineage.record {
        record.ancestry.clear();
    }
    skrib::write_bundle(&here.path, SkribShape::ZipFile, &found).unwrap();

    here.retitle("Mine");
    let answer = shown(&here.save(""));
    assert_eq!(
        here.save(&answer).outcome,
        crate::disk_baseline::OUTCOME_SAVED
    );
    assert_eq!(holds(&here.path, "There, first.\n"), Some(true));
    assert_eq!(holds(&here.path, "There, second.\n"), Some(true));
    assert_eq!(holds(&here.path, "What both know.\n"), Some(false));
}

/// A folder save stopped half way has already put down its record and its
/// history. The retry goes on from it: the stopped save's versions are this
/// session's own, not another computer's.
#[cfg(unix)]
#[test]
fn a_folder_save_stopped_half_way_is_this_sessions_own_on_the_retry() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Novel");
    let here = create(&root, true);
    rewrite_scene(&here, "First.\n");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    let before = record_at(&here.path);

    // Every folder holding a text is closed to writing: the save puts down its
    // record and history, then stops at the first text.
    let mut closed = Vec::new();
    let binders = root.join("binders");
    for binder in std::fs::read_dir(&binders).unwrap() {
        let text = binder.unwrap().path().join("text");
        if text.is_dir() {
            std::fs::set_permissions(&text, std::fs::Permissions::from_mode(0o555)).unwrap();
            closed.push(text);
        }
    }
    assert!(!closed.is_empty(), "the project has a folder of texts");
    rewrite_scene(&here, "Second.\n");
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| here.save("")));
    for text in &closed {
        std::fs::set_permissions(text, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert!(
        stopped
            .as_ref()
            .map_or(true, |r| r.outcome != crate::disk_baseline::OUTCOME_SAVED),
        "the save was meant to stop half way"
    );
    let half = record_at(&here.path);
    assert_ne!(half, before, "the stopped save left its record down");
    assert_eq!(holds(&here.path, "Second.\n"), Some(false));

    // The writer goes on typing before the retry.
    rewrite_scene(&here, "Third.\n");
    let retried = here.save("");
    let retried = if retried.outcome == crate::disk_baseline::OUTCOME_CHANGED_ON_DISK {
        here.save(&shown(&retried))
    } else {
        retried
    };
    assert_eq!(retried.outcome, crate::disk_baseline::OUTCOME_SAVED);
    for draft in ["First.\n", "Second.\n", "Third.\n"] {
        assert_eq!(holds(&here.path, draft), Some(false), "{draft:?}");
    }
    let after = record_at(&here.path);
    assert!(after.head.generation > half.head.generation);
    assert!(after.generation_of(&half.head.fp).is_some());
}

/// A save whose history could not be read, left behind at the writer's word,
/// records every text again at its own moment without moving the head when
/// nothing else changed. Those versions are this session's own all the same:
/// another computer's save over the file does not make them its.
#[test]
fn versions_a_save_recorded_without_moving_the_head_stay_this_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Novel");
    {
        let first = create(&root, true);
        rewrite_scene(&first, "Mine.\n");
        assert_eq!(first.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    }
    std::fs::write(root.join(skrib::history::HISTORY_INDEX), b"{ not ron").unwrap();
    crate::disk_baseline::decide_folder(&root, crate::disk_baseline::FolderDecision::Trust);
    let here = Computer::open(&root);
    let head = record_at(&here.path).head;
    let left_behind = SaveWorkUseCase::new(
        Box::new(SaveWorkUnitOfWorkFactory::new(&here.db, &here.hub)),
        &SaveWorkDto {
            media_root: String::new(),
            work_id: live_work_id(&here.db),
            file_name: String::new(),
            replace: String::new(),
            without_history: true,
        },
    )
    .execute(Box::new(|_| {}), Arc::new(AtomicBool::new(false)))
    .unwrap();
    assert_eq!(left_behind.outcome, crate::disk_baseline::OUTCOME_SAVED);
    assert_eq!(record_at(&here.path).head, head, "the head did not move");
    assert_eq!(holds(&here.path, "Mine.\n"), Some(false));

    let there = Computer::open(&root);
    rewrite_scene(&there, "There.\n");
    assert_eq!(there.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);

    // A backup of here's window, taken while there's folder is in place.
    here.retitle("Mine, later");
    let kept = backup(&here, &dir.path().join("backups"), None);
    let file = kept.succeeded_paths[0].clone();
    assert_eq!(holds(&file, "Mine.\n"), Some(false));
    assert_eq!(holds(&file, "There.\n"), Some(true));
}

/// Another computer saved its own draft, then came back to the state both
/// knew, and its record has since forgotten the draft's state (the cap).
/// Every state the file names is one this session knows, yet the file is not
/// the one it left: the draft is another line's version, not this project's.
#[test]
fn versions_of_another_computer_that_came_back_to_a_known_state_are_not_this_projects() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Novel.skrib");
    let here = create(&path, false);
    rewrite_scene(&here, "What both know.\n");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    let there = Computer::open(&path);
    rewrite_scene(&there, "There, a draft it gave up.\n");
    assert_eq!(there.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    rewrite_scene(&there, "What both know.\n");
    assert_eq!(there.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    // As the cap leaves it: the draft's state is forgotten.
    let mut found = skrib::read_bundle(&here.path).unwrap();
    let draft = record_at(&here.path).ancestry.last().unwrap().fp.clone();
    if let Some(record) = &mut found.lineage.record {
        record.ancestry.retain(|a| a.fp != draft);
    }
    skrib::write_bundle(&here.path, SkribShape::ZipFile, &found).unwrap();
    let known = record_at(&here.path);
    assert!(
        std::iter::once(&known.head.fp)
            .chain(known.ancestry.iter().map(|a| &a.fp))
            .all(|fp| fp != &draft)
    );

    here.retitle("Mine");
    let answer = shown(&here.save(""));
    assert_eq!(
        here.save(&answer).outcome,
        crate::disk_baseline::OUTCOME_SAVED
    );
    assert_eq!(
        holds(&here.path, "There, a draft it gave up.\n"),
        Some(true)
    );
    assert_eq!(holds(&here.path, "What both know.\n"), Some(false));
}

/// A session opened on a file with snapshots and no record numbers the state
/// it was opened on above the snapshots. A file found later that knows that
/// state at a lower generation never takes the line below them.
#[test]
fn a_generation_the_snapshots_gave_never_goes_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Copy.skrib");
    let mut bundle = settled_sample(&path, SkribShape::ZipFile);
    let state = lineage::state_fingerprint(&bundle);
    bundle.lineage.stamp(&state, "2026-01-01T00:00:00+00:00");
    if let Some(record) = &mut bundle.lineage.record {
        record.head.generation = 5;
    }
    let shared = bundle.clone();
    bundle
        .lineage
        .share(&shared, "the laptop", "2026-01-01T00:00:00+00:00");
    // The record is lost; the snapshot of generation 5 stays.
    bundle.lineage.record = None;
    skrib::write_bundle(path.to_str().unwrap(), SkribShape::ZipFile, &bundle).unwrap();
    assert!(
        skrib::read_bundle(path.to_str().unwrap())
            .unwrap()
            .lineage
            .record
            .is_none()
    );
    let here = Computer::open(&path);

    // Another computer's file, which knows that state at generation 1.
    let mut theirs = skrib::read_bundle(path.to_str().unwrap()).unwrap();
    theirs.lineage = Default::default();
    theirs.lineage.stamp(&state, "2026-01-02T00:00:00+00:00");
    theirs.manifest.work.title = "Changed there".into();
    let changed = lineage::state_fingerprint(&theirs);
    theirs.lineage.stamp(&changed, "2026-01-03T00:00:00+00:00");
    assert_eq!(
        theirs
            .lineage
            .record
            .as_ref()
            .unwrap()
            .generation_of(&state),
        Some(1)
    );
    skrib::write_bundle(path.to_str().unwrap(), SkribShape::ZipFile, &theirs).unwrap();

    here.retitle("Mine");
    let answer = shown(&here.save(""));
    assert_eq!(
        here.save(&answer).outcome,
        crate::disk_baseline::OUTCOME_SAVED
    );
    let mine = record_at(&here.path);
    assert!(
        mine.generation_of(&state).is_some_and(|g| g > 5),
        "{mine:?}"
    );
    assert!(mine.head.generation > 6, "{mine:?}");
}

/// The same, with this computer's own saves later than the other's draft:
/// a version is another line's because it is not one of this line's, not
/// because it is later than this line's last save.
#[test]
fn a_draft_of_another_computer_older_than_this_ones_last_save_is_not_this_projects() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Novel.skrib");
    let here = create(&path, false);
    rewrite_scene(&here, "What both know.\n");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let carried = elsewhere.join("Novel.skrib");
    std::fs::copy(&path, &carried).unwrap();
    let there = Computer::open(&carried);
    rewrite_scene(&there, "There, a draft it gave up.\n");
    assert_eq!(there.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    rewrite_scene(&there, "What both know.\n");
    assert_eq!(there.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    // Here saves after that draft.
    here.retitle("Mine");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    here.retitle("What both know");
    assert_eq!(here.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
    // There's file, its draft's state forgotten, arrives in place.
    let mut found = skrib::read_bundle(carried.to_str().unwrap()).unwrap();
    let draft = record_at(carried.to_str().unwrap())
        .ancestry
        .last()
        .unwrap()
        .fp
        .clone();
    if let Some(record) = &mut found.lineage.record {
        record.ancestry.retain(|a| a.fp != draft);
    }
    skrib::write_bundle(&here.path, SkribShape::ZipFile, &found).unwrap();

    rewrite_scene(&here, "Mine, later.\n");
    let answer = shown(&here.save(""));
    assert_eq!(
        here.save(&answer).outcome,
        crate::disk_baseline::OUTCOME_SAVED
    );
    assert_eq!(
        holds(&here.path, "There, a draft it gave up.\n"),
        Some(true)
    );
}
