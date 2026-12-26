// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A copy put in a staging folder, looked at through `inspect_staged_copy`, and
//! a presence file written and removed beside it through `write_presence_file`
//! and `remove_presence_file`: real projects, real files, in temporary folders.

use common::database::db_context::DbContext;
use common::event::EventHub;
use common::long_operation::{
    LongOperationManager, OperationError, OperationProgress, OperationStatus,
};
use copy_management::copies::{
    CANCELLED_TAG, INSIDE_TAG, NO_PLACE_TAG, NOT_A_DEVICE_TAG, PHASE_READING,
};
use copy_management::copy_management_controller as copies;
use copy_management::staged::{self, MAX_TEXT_CHARS, PHASE_DIGESTING, PHASE_LOOKING_BESIDE};
use copy_management::{
    InspectStagedCopyDto, PresenceLiveness, PresenceRemoveOutcome, PresenceWriteOutcome,
    RemovePresenceFileDto, StagedCopyCondition, StagedCopyDto, StagedCopyShape,
    WritePresenceFileDto,
};
use skrib_format as skrib;
use skrib_format::disk_state::{DiskState, probe};
use skrib_format::presence::{self, Presence};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use work_management::work_management_controller as works;
use work_management::{NewWorkDto, NewWorkTemplate, SaveWorkDto, disk_baseline};

/// This program, as it says who it is in its presence files.
const DEVICE: &str = "0a1b2c3d";
const HOST: &str = "atelier";

fn s(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

fn digest_of(path: &Path) -> String {
    match probe(path).unwrap() {
        DiskState::File { digest, .. } => digest,
        other => panic!("{} is {other:?}", path.display()),
    }
}

fn unique_id_at(path: &Path) -> String {
    skrib::peek_manifest(&s(path)).unwrap().work.unique_id
}

/// A new project at `path`, saved once, as a single file or as a folder.
fn project(path: &Path, is_folder: bool) -> PathBuf {
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    works::new_work(
        &db,
        &hub,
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
    let work_id = *db
        .get_store()
        .works
        .read()
        .unwrap()
        .keys()
        .next()
        .expect("a work is open");
    let mut mgr = LongOperationManager::new();
    let id = works::save_work(
        &db,
        &hub,
        &mut mgr,
        &SaveWorkDto {
            media_root: String::new(),
            work_id,
            file_name: String::new(),
            replace: String::new(),
            without_history: false,
        },
    )
    .unwrap();
    assert!(mgr.wait_for_operation(&id, Some(Duration::from_secs(120))));
    assert_eq!(
        mgr.get_operation_status(&id),
        Some(OperationStatus::Completed)
    );
    let saved = works::get_save_work_result(&mgr, &id).unwrap().unwrap();
    assert_eq!(saved.outcome, disk_baseline::OUTCOME_SAVED);
    path.to_path_buf()
}

fn ask(path: &Path) -> InspectStagedCopyDto {
    InspectStagedCopyDto {
        path: s(path),
        device: DEVICE.to_string(),
        host: HOST.to_string(),
    }
}

/// What the long operation says is at `path`.
fn inspect(path: &Path) -> StagedCopyDto {
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let mut mgr = LongOperationManager::new();
    let id = copies::inspect_staged_copy(&db, &hub, &mut mgr, &ask(path)).unwrap();
    assert!(mgr.wait_for_operation(&id, Some(Duration::from_secs(120))));
    assert_eq!(
        mgr.get_operation_status(&id),
        Some(OperationStatus::Completed),
        "an inspection fails only when cancelled"
    );
    copies::get_inspect_staged_copy_result(&mgr, &id)
        .unwrap()
        .unwrap()
}

fn staging() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let staging = dir.path().join("staging");
    std::fs::create_dir_all(&staging).unwrap();
    (dir, staging)
}

// ── What is there ───────────────────────────────────────────────────────────

#[test]
fn a_whole_single_file_project_is_whole_with_its_digest_and_identity() {
    let (_dir, staging) = staging();
    let path = project(&staging.join("Novel.skrib"), false);

    let seen = inspect(&path);
    assert_eq!(seen.condition, StagedCopyCondition::Whole);
    assert_eq!(seen.shape, StagedCopyShape::SingleFile);
    // The digest a replacement takes as the one file it may replace.
    assert_eq!(seen.digest, digest_of(&path));
    assert_eq!(seen.unique_id, unique_id_at(&path));
    assert!(!seen.unique_id.is_empty());
    assert!(seen.conflict_copy_paths.is_empty());
    assert!(seen.presence_devices.is_empty());
}

#[test]
fn a_whole_folder_project_is_whole_named_by_its_folder_or_its_manifest() {
    let (_dir, staging) = staging();
    let root = project(&staging.join("Novel"), true);

    let seen = inspect(&root);
    assert_eq!(seen.condition, StagedCopyCondition::Whole);
    assert_eq!(seen.shape, StagedCopyShape::Folder);
    assert_eq!(
        seen.digest,
        staged::folder_digest(&root).unwrap().unwrap(),
        "the digest of every file in the folder"
    );
    assert_ne!(seen.digest, digest_of(&root.join("project.skrib")));
    assert_eq!(seen.unique_id, unique_id_at(&root));

    // Its manifest names the folder: the same answer.
    assert_eq!(inspect(&root.join("project.skrib")), seen);
}

#[test]
fn a_folder_whose_seal_says_a_save_has_begun_is_a_save_in_progress() {
    let (_dir, staging) = staging();
    let root = project(&staging.join("Novel"), true);
    let listing = skrib::folder_state::Listing::scan(&root).unwrap();
    skrib::seal::write(
        &root,
        &skrib::seal::Seal::new(
            skrib::seal::SealState::Saving,
            &skrib::seal::Own {
                device: "9f8e7d6c".to_string(),
                host: "portable".to_string(),
                label: "the laptop".to_string(),
            },
            &listing,
            Vec::new(),
            &Default::default(),
        ),
    )
    .unwrap();

    let seen = inspect(&root);
    assert_eq!(seen.condition, StagedCopyCondition::SaveInProgress);
    assert_eq!(seen.shape, StagedCopyShape::Folder);
    assert_eq!(seen.unique_id, unique_id_at(&root), "whose it is, still");
    assert_eq!(seen.digest, staged::folder_digest(&root).unwrap().unwrap());
    assert_eq!(seen.state_fp, "", "nor one a save may be writing into");

    // Begun by this program, and never ended: a save in progress all the same.
    skrib::seal::write(
        &root,
        &skrib::seal::Seal::new(
            skrib::seal::SealState::Saving,
            &skrib::seal::Own {
                device: DEVICE.to_string(),
                host: HOST.to_string(),
                label: String::new(),
            },
            &listing,
            Vec::new(),
            &Default::default(),
        ),
    )
    .unwrap();
    assert_eq!(
        inspect(&root).condition,
        StagedCopyCondition::SaveInProgress
    );
}

/// A file arrived after the last save sealed the folder, with no mark of a
/// sync service: the folder is not as its seal says.
#[test]
fn a_folder_holding_a_file_its_seal_does_not_name_is_not_whole() {
    let (_dir, staging) = staging();
    let root = project(&staging.join("Novel"), true);
    std::fs::write(root.join("notes.txt"), b"from the other computer").unwrap();

    let seen = inspect(&root);
    assert_eq!(seen.condition, StagedCopyCondition::FolderNotWhole);
    assert_eq!(seen.unique_id, unique_id_at(&root));
    assert_eq!(seen.digest, staged::folder_digest(&root).unwrap().unwrap());
    assert_eq!(
        seen.state_fp, "",
        "a folder that is not whole names no state"
    );
}

/// Half of one save and half of another, with no seal to say so nor any record of
/// what was last saved: an item bears a tag no list has.
#[test]
fn a_folder_with_no_seal_whose_lists_do_not_agree_is_not_whole() {
    let (_dir, staging) = staging();
    let root = project(&staging.join("Novel"), true);
    std::fs::remove_file(root.join("seal.ron")).unwrap();
    std::fs::remove_file(root.join("lineage.ron")).unwrap();
    assert_eq!(inspect(&root).condition, StagedCopyCondition::Whole);
    let binders = std::fs::read_dir(root.join("binders")).unwrap();
    let mut lists = binders.map(|b| b.unwrap().path().join("items.ron"));
    let list = lists
        .find(|l| std::fs::read_to_string(l).unwrap().contains("tag_ids: []"))
        .expect("an item without a tag");
    let text = std::fs::read_to_string(&list).unwrap();
    let text = text.replacen("tag_ids: []", "tag_ids: [987654]", 1);
    std::fs::write(&list, text).unwrap();
    let seen = inspect(&root);
    assert_eq!(seen.condition, StagedCopyCondition::FolderNotWhole);
    assert_eq!(seen.state_fp, "");
}

/// With no seal at all, the folder is judged by what its lists name and by
/// the marks of a sync service: a conflict copy a sync service kept inside it
/// makes it not whole.
#[test]
fn a_folder_with_no_seal_holding_a_sync_services_conflict_copy_is_not_whole() {
    let (_dir, staging) = staging();
    let root = project(&staging.join("Novel"), true);
    std::fs::remove_file(root.join("seal.ron")).unwrap();
    assert_eq!(inspect(&root).condition, StagedCopyCondition::Whole);
    std::fs::write(
        root.join("Notes (conflicted copy 2026-12-07 140200).txt"),
        b"from the other computer",
    )
    .unwrap();
    assert_eq!(
        inspect(&root).condition,
        StagedCopyCondition::FolderNotWhole
    );
}

#[test]
fn a_file_of_zero_bytes_is_empty() {
    let (_dir, staging) = staging();
    let path = staging.join("Novel.skrib");
    std::fs::write(&path, b"").unwrap();

    let seen = inspect(&path);
    assert_eq!(seen.condition, StagedCopyCondition::Empty);
    assert_eq!(seen.shape, StagedCopyShape::SingleFile);
    assert_eq!(seen.digest, digest_of(&path), "the digest of no bytes");
    assert_eq!(seen.unique_id, "");
}

#[test]
fn what_is_not_a_project_is_said_so() {
    let (_dir, staging) = staging();

    let text = staging.join("Novel.skrib");
    std::fs::write(&text, b"Dear diary, today I wrote nothing.").unwrap();
    let seen = inspect(&text);
    assert_eq!(seen.condition, StagedCopyCondition::NotAProject);
    assert_eq!(seen.shape, StagedCopyShape::SingleFile);
    assert_eq!(seen.digest, digest_of(&text));

    // An archive of something else: it reads, and holds no project.skrib. The
    // smallest there is: an end of central directory record, and nothing in it.
    let archive = staging.join("Empty archive.skrib");
    let mut empty = b"PK\x05\x06".to_vec();
    empty.extend_from_slice(&[0u8; 18]);
    std::fs::write(&archive, &empty).unwrap();
    assert_eq!(
        inspect(&archive).condition,
        StagedCopyCondition::NotAProject
    );

    // An archive of something else, with members.
    let photos = staging.join("Photos.skrib");
    {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&photos).unwrap());
        zip.start_file("cat.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, b"a cat").unwrap();
        zip.finish().unwrap();
    }
    assert_eq!(inspect(&photos).condition, StagedCopyCondition::NotAProject);
    // The same cut in half: it starts like an archive and does not read.
    let bytes = std::fs::read(&photos).unwrap();
    std::fs::write(&photos, &bytes[..bytes.len() / 2]).unwrap();
    assert_eq!(inspect(&photos).condition, StagedCopyCondition::Damaged);

    // One to three bytes: nothing in them says they were ever a project.
    for cut in [&b"P"[..], b"PK", b"PK\x03"] {
        std::fs::write(&text, cut).unwrap();
        assert_eq!(
            inspect(&text).condition,
            StagedCopyCondition::NotAProject,
            "{cut:?}"
        );
    }

    // A folder with no project.skrib is no project, and is not read to say
    // so: a file in it nobody may read changes nothing.
    let folder = staging.join("Holidays");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("plan.txt"), b"the sea").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let locked = folder.join("locked.txt");
        std::fs::write(&locked, b"x").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    let seen = inspect(&folder);
    assert_eq!(seen.condition, StagedCopyCondition::NotAProject);
    assert_eq!(seen.shape, StagedCopyShape::Folder);
    assert_eq!(seen.digest, "", "not read");

    // A project of the first versions' format, told by its header alone.
    let legacy = staging.join("Old.skrib");
    std::fs::write(&legacy, b"SQLite format 3\0").unwrap();
    assert_eq!(
        inspect(&legacy).condition,
        StagedCopyCondition::LegacyProject
    );
}

#[test]
fn a_project_cut_short_in_transfer_is_damaged() {
    let (_dir, staging) = staging();
    let path = project(&staging.join("Novel.skrib"), false);
    let id = unique_id_at(&path);
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();

    let seen = inspect(&path);
    assert_eq!(seen.condition, StagedCopyCondition::Damaged);
    assert_eq!(seen.shape, StagedCopyShape::SingleFile);
    assert_eq!(seen.digest, digest_of(&path));
    assert!(!id.is_empty());
    assert_eq!(
        seen.unique_id, "",
        "a cut archive's manifest cannot be found"
    );
}

#[test]
fn a_project_in_a_later_format_needs_a_newer_version() {
    let (_dir, staging) = staging();
    let root = project(&staging.join("Novel"), true);
    let manifest = root.join("project.skrib");
    let text = std::fs::read_to_string(&manifest).unwrap();
    let now = format!("format_version: {}", skrib::FORMAT_VERSION);
    assert!(text.contains(&now), "{text}");
    let mut text = text.replace(&now, "format_version: 9999");
    let key = "format_min_read_version: Some(";
    if let Some(start) = text.find(key) {
        let end = start + key.len() + text[start + key.len()..].find(')').unwrap();
        text = format!("{}{key}9999{}", &text[..start], &text[end..]);
    }
    std::fs::write(&manifest, text).unwrap();
    assert!(matches!(
        skrib::read_bundle(&s(&root)),
        Err(skrib::SkribFormatError::TooNew { .. })
    ));

    let seen = inspect(&root);
    assert_eq!(seen.condition, StagedCopyCondition::NeedsNewerVersion);
    assert!(!seen.unique_id.is_empty(), "its manifest says whose it is");
}

/// Nothing there and something there that cannot be read are two answers.
#[test]
fn a_missing_path_is_told_apart_from_one_that_cannot_be_read() {
    let (_dir, staging) = staging();
    let missing = staging.join("Novel.skrib");
    let seen = inspect(&missing);
    assert_eq!(seen.condition, StagedCopyCondition::Missing);
    assert_eq!(seen.shape, StagedCopyShape::Unknown);
    assert_eq!(seen.digest, "");
    assert_eq!(seen.unique_id, "");
    // A path through something that is no folder names nothing either.
    std::fs::write(staging.join("a file"), b"x").unwrap();
    assert_eq!(
        inspect(&staging.join("a file").join("Novel.skrib")).condition,
        StagedCopyCondition::Missing
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = project(&staging.join("Locked.skrib"), false);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Whoever may read anything (root) reads it anyway: nothing to see.
        if std::fs::read(&path).is_err() {
            let seen = inspect(&path);
            assert_eq!(seen.condition, StagedCopyCondition::Unreadable);
            assert_eq!(seen.shape, StagedCopyShape::SingleFile);
            assert_eq!(seen.digest, "");
        }
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
}

#[test]
fn the_digest_is_the_same_twice_and_changes_with_one_byte() {
    let (_dir, staging) = staging();

    let path = project(&staging.join("Novel.skrib"), false);
    let first = inspect(&path).digest;
    assert_eq!(inspect(&path).digest, first);
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(&path, &bytes).unwrap();
    assert_ne!(inspect(&path).digest, first);

    let root = project(&staging.join("Kept"), true);
    let first = inspect(&root).digest;
    assert_eq!(inspect(&root).digest, first);
    let manifest = root.join("project.skrib");
    let mut bytes = std::fs::read(&manifest).unwrap();
    bytes.push(b'\n');
    std::fs::write(&manifest, &bytes).unwrap();
    assert_ne!(inspect(&root).digest, first);
}

#[test]
fn two_projects_are_told_apart_by_their_identity() {
    let (_dir, staging) = staging();
    let one = project(&staging.join("Novel.skrib"), false);
    let other = project(&staging.join("Other.skrib"), false);
    let (one, other) = (inspect(&one), inspect(&other));
    assert_eq!(one.condition, StagedCopyCondition::Whole);
    assert_eq!(other.condition, StagedCopyCondition::Whole);
    assert_ne!(one.unique_id, other.unique_id);
    assert!(!one.unique_id.is_empty() && !other.unique_id.is_empty());
}

// ── What lies beside it ─────────────────────────────────────────────────────

#[test]
fn the_conflict_copies_a_sync_service_made_are_listed_with_their_identity() {
    let (_dir, staging) = staging();
    let path = project(&staging.join("Novel.skrib"), false);
    let id = unique_id_at(&path);
    let marked = [
        "Novel (conflicted copy 2026-12-07 140200).skrib",
        "Novel.sync-conflict-20261207-140200-ABCDEF7.skrib",
        "Novel_conflict-20261207-140200.skrib",
        "Novel [conflicted].skrib",
        "Novel_ATELIER_Dec-07-140200-2026_Conflict.skrib",
    ];
    for name in marked {
        std::fs::copy(&path, staging.join(name)).unwrap();
    }
    // One still arriving: listed, and it says no identity.
    std::fs::write(staging.join("Novel.Conflict.skrib"), b"").unwrap();
    // Not conflict copies of this project: a writer's second draft, another
    // file's conflict copy, another project's file.
    std::fs::copy(&path, staging.join("Novel (2).skrib")).unwrap();
    std::fs::copy(
        &path,
        staging.join("Draft (conflicted copy 2026-12-07 140200).skrib"),
    )
    .unwrap();
    project(&staging.join("Other.skrib"), false);

    let seen = inspect(&path);
    let mut expected: Vec<(String, String)> = marked
        .iter()
        .map(|name| (s(&staging.join(name)), id.clone()))
        .collect();
    expected.push((s(&staging.join("Novel.Conflict.skrib")), String::new()));
    expected.sort();
    let listed: Vec<(String, String)> = seen
        .conflict_copy_paths
        .iter()
        .cloned()
        .zip(seen.conflict_copy_unique_ids.iter().cloned())
        .collect();
    assert_eq!(listed, expected);

    // Beside a project that is not there, or not whole, all the same: what is
    // there is what a caller has to know.
    std::fs::remove_file(&path).unwrap();
    let seen = inspect(&path);
    assert_eq!(seen.condition, StagedCopyCondition::Missing);
    assert_eq!(seen.conflict_copy_paths.len(), marked.len() + 1);
}

fn presence(device: &str, host: &str, seen_at: &str) -> Presence {
    Presence {
        v: presence::VERSION,
        device: device.to_string(),
        host: host.to_string(),
        label: format!("{host}'s label"),
        session: "s1".to_string(),
        app: "3.7.0".to_string(),
        opened_at: "2026-12-07T13:02:00Z".to_string(),
        seen_at: seen_at.to_string(),
    }
}

#[test]
fn the_presences_beside_it_say_whose_and_whether_still_open() {
    let (_dir, staging) = staging();
    let path = project(&staging.join("Novel.skrib"), false);
    let now = chrono::Utc::now();
    let fresh = (now - chrono::Duration::minutes(2)).to_rfc3339();
    let stale = (now - chrono::Duration::hours(5)).to_rfc3339();
    presence::write(&path, &presence("11111111", "portable", &fresh)).unwrap();
    presence::write(&path, &presence("22222222", "bureau", &stale)).unwrap();
    presence::write(&path, &presence(DEVICE, HOST, &fresh)).unwrap();
    // Another project's presence is not this one's.
    presence::write(
        &staging.join("Other.skrib"),
        &presence("33333333", "salon", &fresh),
    )
    .unwrap();

    let seen = inspect(&path);
    assert_eq!(seen.presence_devices, [DEVICE, "11111111", "22222222"]);
    assert_eq!(
        seen.presence_names,
        ["atelier's label", "portable's label", "bureau's label"]
    );
    assert_eq!(
        seen.presence_liveness,
        [
            PresenceLiveness::Open,
            PresenceLiveness::Open,
            PresenceLiveness::LeftOpen
        ]
    );
    assert_eq!(seen.presence_own, [true, false, false]);
    assert_eq!(
        seen.presence_seen_at,
        [fresh.clone(), fresh.clone(), stale.clone()]
    );
    assert_eq!(seen.presence_opened_at, ["2026-12-07T13:02:00Z"; 3]);

    // The same device id on another computer (a cloned disk) is not this
    // program's.
    let clone = presence(DEVICE, "a-clone", &fresh);
    presence::write(&path, &clone).unwrap();
    assert_eq!(inspect(&path).presence_own, [false, false, false]);

    // Beside a project kept as a folder, outside it.
    let root = project(&staging.join("Kept"), true);
    presence::write(&root, &presence("11111111", "portable", &fresh)).unwrap();
    let seen = inspect(&root);
    assert_eq!(seen.condition, StagedCopyCondition::Whole);
    assert_eq!(seen.presence_devices, ["11111111"]);
}

// ── A cancel ────────────────────────────────────────────────────────────────

/// An inspection asked to cancel the moment it reports `phase`, as the long
/// operation runs it.
struct CancelledAt {
    phase: &'static str,
    dto: InspectStagedCopyDto,
}

impl common::long_operation::LongOperation for CancelledAt {
    type Output = StagedCopyDto;

    fn execute(
        &self,
        progress: Box<dyn Fn(OperationProgress) + Send>,
        cancel_flag: Arc<AtomicBool>,
    ) -> anyhow::Result<StagedCopyDto> {
        let flag = cancel_flag.clone();
        let phase = self.phase;
        let progress = move |p: OperationProgress| {
            if p.message.as_deref() == Some(phase) {
                flag.store(true, Ordering::SeqCst);
            }
            progress(p)
        };
        staged::inspect(&self.dto, &progress, &cancel_flag)
    }
}

fn inspect_cancelled_at(
    phase: &'static str,
    path: &Path,
) -> (OperationStatus, Option<StagedCopyDto>) {
    let mgr = LongOperationManager::new();
    let id = mgr.start_operation(CancelledAt {
        phase,
        dto: ask(path),
    });
    assert!(mgr.wait_for_operation(&id, Some(Duration::from_secs(120))));
    let status = mgr.get_operation_status(&id).unwrap();
    // A completed operation gives its result; a failed or cancelled one has none,
    // and its error says how it ended, as its status does.
    let result = match copies::get_inspect_staged_copy_result(&mgr, &id) {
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

#[test]
fn an_inspection_cancelled_before_it_starts_says_nothing() {
    let (_dir, staging) = staging();
    let path = project(&staging.join("Novel.skrib"), false);
    let said = staged::inspect(&ask(&path), &|_| {}, &AtomicBool::new(true)).unwrap_err();
    assert_eq!(said.to_string(), CANCELLED_TAG);
    assert!(!common::long_operation::is_past_no_return(&said));
}

#[test]
fn an_inspection_cancelled_while_it_runs_is_cancelled_with_no_result() {
    let (_dir, staging) = staging();
    let path = project(&staging.join("Novel.skrib"), false);
    let root = project(&staging.join("Kept"), true);
    let before = std::fs::read(&path).unwrap();

    // While the digest is taken, and while the project is read.
    for (phase, at) in [
        (PHASE_DIGESTING, &path),
        (PHASE_READING, &path),
        (PHASE_DIGESTING, &root),
        (PHASE_READING, &root),
    ] {
        let (status, result) = inspect_cancelled_at(phase, at);
        assert_eq!(status, OperationStatus::Cancelled, "{phase} {at:?}");
        assert!(result.is_none());
    }
    assert_eq!(std::fs::read(&path).unwrap(), before, "nothing written");

    // A cancel asked for at a phase never reached is no cancel.
    let (status, result) = inspect_cancelled_at("no such phase", &path);
    assert_eq!(status, OperationStatus::Completed);
    assert_eq!(result.unwrap().condition, StagedCopyCondition::Whole);
}

/// A cancel asked for once the inspection has looked at the flag for the
/// last time changes nothing: it completes with what it saw.
#[test]
fn an_inspection_cancelled_after_its_last_look_completes_with_what_it_saw() {
    let (_dir, staging) = staging();
    let path = project(&staging.join("Novel.skrib"), false);
    let (status, result) = inspect_cancelled_at(PHASE_LOOKING_BESIDE, &path);
    assert_eq!(status, OperationStatus::Completed);
    let seen = result.expect("its result");
    assert_eq!(seen.condition, StagedCopyCondition::Whole);
    assert_eq!(seen.digest, digest_of(&path));
}

/// A cancel stops the inspection inside the reading of a large file, not at
/// its end: a file of sixteen gibibytes (sparse: it takes no room) is not read
/// through. Single file and folder alike.
#[test]
fn a_cancel_stops_the_inspection_inside_a_large_file() {
    // In the temporary folder every other test here uses.
    let (_dir, staging) = staging();
    let large = staging.join("Large.skrib");
    let root = project(&staging.join("Kept"), true);
    let stored = root
        .join("resources")
        .join("11111111-1111-1111-1111-111111111111");
    std::fs::create_dir_all(&stored).unwrap();
    for file in [large.clone(), stored.join("film.mkv")] {
        if let Err(why) = sparse(&file, 16 << 30) {
            eprintln!("skipped: no sparse file of 16 GiB here ({why})");
            return;
        }
    }
    for at in [&large, &root] {
        let started = std::time::Instant::now();
        let (status, result) = inspect_cancelled_at(PHASE_DIGESTING, at);
        assert_eq!(status, OperationStatus::Cancelled, "{at:?}");
        assert!(result.is_none());
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{at:?} was read through: {:?}",
            started.elapsed()
        );
    }
}

/// A file of `len` bytes at `path` that takes next to no room, or why there is
/// none: `set_len` failed, or the file system wrote its bytes out.
fn sparse(path: &Path, len: u64) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    file.set_len(len).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let md = std::fs::metadata(path).map_err(|e| e.to_string())?;
        let allocated = md.blocks() * 512;
        if allocated > len / 1024 {
            let _ = std::fs::remove_file(path);
            return Err(format!("{allocated} bytes allocated"));
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = std::fs::remove_file(path);
        Err("allocation cannot be measured here".to_string())
    }
}

/// A folder holding a project's manifest whose lists do not read is damaged;
/// one that cannot be gone through is unreadable.
#[test]
fn a_folder_that_does_not_read_is_damaged_and_one_that_cannot_be_read_is_unreadable() {
    let (_dir, staging) = staging();
    let root = project(&staging.join("Kept"), true);
    std::fs::remove_file(root.join("seal.ron")).unwrap();
    std::fs::write(root.join("tags.ron"), b"not ron at all [").unwrap();
    let seen = inspect(&root);
    assert_eq!(seen.condition, StagedCopyCondition::Damaged);
    assert_eq!(seen.shape, StagedCopyShape::Folder);
    assert_eq!(seen.unique_id, unique_id_at(&root), "its manifest reads");
    assert!(!seen.digest.is_empty());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let root = project(&staging.join("Locked"), true);
        let binders = root.join("binders");
        std::fs::set_permissions(&binders, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Whoever may read anything (root) reads it anyway: nothing to see.
        if std::fs::read_dir(&binders).is_err() {
            let seen = inspect(&root);
            assert_eq!(seen.condition, StagedCopyCondition::Unreadable);
            assert_eq!(seen.shape, StagedCopyShape::Folder);
            assert_eq!(seen.digest, "");
        }
        std::fs::set_permissions(&binders, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// A link at the path is followed: what it points at is what was staged. One
/// that points at nothing is nothing there.
#[cfg(unix)]
#[test]
fn a_link_at_the_path_is_what_it_points_at_and_a_dangling_one_is_nothing() {
    let (_dir, staging) = staging();
    let path = project(&staging.join("Novel.skrib"), false);
    let link = staging.join("Linked.skrib");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    let seen = inspect(&link);
    assert_eq!(seen.condition, StagedCopyCondition::Whole);
    assert_eq!(seen.digest, digest_of(&path));

    let dangling = staging.join("Gone.skrib");
    std::os::unix::fs::symlink(staging.join("nothing.skrib"), &dangling).unwrap();
    let seen = inspect(&dangling);
    assert_eq!(seen.condition, StagedCopyCondition::Missing);
    assert_eq!(seen.shape, StagedCopyShape::Unknown);
}

// ── How a path names a project ──────────────────────────────────────────────

/// A path named `project.skrib` names the folder it is in, whatever is at it:
/// a single-file project a writer named so is that folder's manifest, one that
/// does not read. Its presence file is written, listed and removed at one
/// place, beside the folder, before anything is staged and after.
#[test]
fn a_path_named_project_skrib_always_names_its_folder() {
    let (_dir, staging) = staging();
    let folder = staging.join("Novel");
    let path = folder.join("project.skrib");
    let beside = s(&staging.join(format!("Novel.{DEVICE}.presence")));

    // Nothing staged yet.
    let written = staged::write_presence(&writing(&path, "s1")).unwrap();
    assert_eq!(written.presence_path, beside);
    assert_eq!(inspect(&path).presence_devices, [DEVICE]);

    // A single-file project staged under that name.
    std::fs::create_dir_all(&folder).unwrap();
    let novel = project(&staging.join("Novel.skrib"), false);
    std::fs::rename(&novel, &path).unwrap();
    let seen = inspect(&path);
    assert_eq!(seen.condition, StagedCopyCondition::Damaged);
    assert_eq!(seen.shape, StagedCopyShape::Folder);
    assert_eq!(
        seen.digest,
        staged::folder_digest(&folder).unwrap().unwrap()
    );
    assert_eq!(
        seen.presence_devices,
        [DEVICE],
        "listed where it was written"
    );
    assert_eq!(
        inspect(&folder),
        seen,
        "the folder's own name, the same answer"
    );
    let written = staged::write_presence(&writing(&path, "s1")).unwrap();
    assert_eq!(written.presence_path, beside);
    let removed = staged::remove_presence(&removing(&path, "s1")).unwrap();
    assert_eq!(removed.outcome, PresenceRemoveOutcome::Removed);
    assert_eq!(removed.presence_path, beside);
}

/// A `project.skrib` that is a pipe nobody writes to (as a file a slow
/// provider holds back would be) is never opened: the inspection says its
/// folder is no project, and the presence file is written and removed beside
/// the folder, none of the three waiting on it.
#[cfg(unix)]
#[test]
fn a_project_skrib_that_is_a_pipe_blocks_none_of_the_three() {
    let (_dir, staging) = staging();
    let folder = staging.join("Novel");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("project.skrib");
    let made = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    let (tx, rx) = std::sync::mpsc::channel();
    let at = path.clone();
    std::thread::spawn(move || {
        let seen = staged::inspect(&ask(&at), &|_| {}, &AtomicBool::new(false)).unwrap();
        let written = staged::write_presence(&writing(&at, "s1")).unwrap();
        let inside = staged::write_presence(&writing(&at.with_file_name("notes.txt"), "s1"))
            .unwrap_err()
            .to_string();
        let removed = staged::remove_presence(&removing(&at, "s1")).unwrap();
        let _ = tx.send((seen, written, inside, removed));
    });
    let (seen, written, inside, removed) = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("one of the three waited on the pipe");
    assert_eq!(seen.condition, StagedCopyCondition::NotAProject);
    assert_eq!(seen.shape, StagedCopyShape::Folder);
    assert_eq!(seen.digest, "");
    let beside = s(&staging.join(format!("Novel.{DEVICE}.presence")));
    assert_eq!(written.outcome, PresenceWriteOutcome::Written);
    assert_eq!(written.presence_path, beside);
    assert!(common::refusal_tags::opens(&inside, INSIDE_TAG), "{inside}");
    assert_eq!(removed.outcome, PresenceRemoveOutcome::Removed);
}

/// A `project.skrib` inside a folder, or one with nothing there yet, names the
/// folder: its presence file stands beside the folder, where an inspection of
/// either name lists it.
#[test]
fn a_manifest_path_names_its_folder_for_inspection_and_presence() {
    let (_dir, staging) = staging();
    // Not staged yet: the folder's.
    let later = staging.join("Later").join("project.skrib");
    let written = staged::write_presence(&writing(&later, "s1")).unwrap();
    assert_eq!(
        written.presence_path,
        s(&staging.join(format!("Later.{DEVICE}.presence")))
    );
    let seen = inspect(&later);
    assert_eq!(seen.condition, StagedCopyCondition::Missing);
    assert_eq!(seen.presence_devices, [DEVICE]);

    let root = project(&staging.join("Kept"), true);
    let manifest = root.join("project.skrib");
    let written = staged::write_presence(&writing(&manifest, "s1")).unwrap();
    assert_eq!(
        written.presence_path,
        s(&staging.join(format!("Kept.{DEVICE}.presence")))
    );
    assert_eq!(inspect(&root).presence_devices, [DEVICE]);
    assert_eq!(inspect(&manifest).presence_devices, [DEVICE]);
}

/// A presence file never stands inside a project kept as a folder: a path
/// that would put one there is refused by its tag, for writing and removing,
/// and nothing is written.
#[test]
fn a_presence_file_inside_a_folder_project_is_refused_by_its_tag() {
    let (_dir, staging) = staging();
    let root = project(&staging.join("Kept"), true);
    let before = staged::folder_digest(&root).unwrap();
    for inside in [
        root.join("seal.ron"),
        root.join("binders").join("Anything.skrib"),
        root.join("Nested.skrib"),
    ] {
        let said = staged::write_presence(&writing(&inside, "s1")).unwrap_err();
        assert_eq!(
            common::refusal_tags::path_after(&said.to_string(), INSIDE_TAG).as_deref(),
            Some(s(&inside).as_str()),
            "{said:#}"
        );
        let said = staged::remove_presence(&removing(&inside, "s1")).unwrap_err();
        assert!(common::refusal_tags::opens(&said.to_string(), INSIDE_TAG));
    }
    assert_eq!(
        staged::folder_digest(&root).unwrap(),
        before,
        "nothing inside"
    );
}

/// A label, a computer's name or a session too long for a presence file is
/// kept to its first characters, alike wherever it is written or compared:
/// the file reads back, is listed as this program's own, and is removed.
#[test]
fn a_presence_file_with_overlong_texts_still_reads_back_and_is_removed() {
    let (_dir, staging) = staging();
    let path = project(&staging.join("Novel.skrib"), false);
    let long = |c: char| -> String { std::iter::repeat_n(c, 20_000).collect() };
    let mut dto = writing(&path, &long('\u{1}'));
    dto.label = long('é');
    dto.host = long('\u{7}');
    let written = staged::write_presence(&dto).unwrap();
    assert_eq!(written.outcome, PresenceWriteOutcome::Written);
    let there = presence::read(Path::new(&written.presence_path)).expect("it reads back");
    assert_eq!(there.label.chars().count(), MAX_TEXT_CHARS);
    assert_eq!(there.host.chars().count(), MAX_TEXT_CHARS);
    assert_eq!(there.session.chars().count(), MAX_TEXT_CHARS);

    let seen = staged::inspect(
        &InspectStagedCopyDto {
            path: s(&path),
            device: DEVICE.to_string(),
            host: dto.host.clone(),
        },
        &|_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(seen.presence_own, [true]);
    // Refreshed: still this program's.
    assert_eq!(
        staged::write_presence(&dto).unwrap().outcome,
        PresenceWriteOutcome::Written
    );
    let removed = staged::remove_presence(&RemovePresenceFileDto {
        project_path: s(&path),
        device: DEVICE.to_string(),
        host: dto.host.clone(),
        session: dto.session.clone(),
    })
    .unwrap();
    assert_eq!(removed.outcome, PresenceRemoveOutcome::Removed);

    // An empty label is the computer's name, as the desktop names itself.
    let mut dto = writing(&path, "s1");
    dto.label = "   ".to_string();
    let written = staged::write_presence(&dto).unwrap();
    let there = presence::read(Path::new(&written.presence_path)).unwrap();
    assert_eq!(there.label, HOST);
}

// ── Placeholders ────────────────────────────────────────────────────────────

/// A named pipe nobody writes to, made to read as a placeholder: any read of
/// it would wait for ever, so an inspection that ends has not read it.
/// It reads as one while the guard returned lives.
#[cfg(unix)]
fn placeholder_pipe(path: &Path) -> skrib::disk_state::Pretended {
    let made = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .unwrap();
    assert!(made.success());
    skrib::disk_state::pretend_placeholder(path).unwrap()
}

/// What an inspection of `path` says, or a failure when it has not ended
/// after ten seconds: it waits on something it read.
fn inspect_or_hang(path: &Path) -> StagedCopyDto {
    let (tx, rx) = std::sync::mpsc::channel();
    let dto = ask(path);
    std::thread::spawn(move || {
        let _ = tx.send(staged::inspect(&dto, &|_| {}, &AtomicBool::new(false)));
    });
    rx.recv_timeout(Duration::from_secs(10))
        .expect("the inspection read a placeholder")
        .unwrap()
}

/// A placeholder is never read: the file named, one named project.skrib, a
/// conflict copy's manifest, a presence file. Each is told by its metadata.
#[cfg(unix)]
#[test]
fn no_placeholder_is_read() {
    let (_dir, staging) = staging();
    let path = staging.join("Novel.skrib");
    let _path = placeholder_pipe(&path);
    // A conflict copy kept as a folder whose manifest is a placeholder.
    let copy = staging.join("Novel (conflicted copy 2026-12-07 140200).skrib");
    std::fs::create_dir_all(&copy).unwrap();
    let _copy = placeholder_pipe(&copy.join("project.skrib"));
    // Another computer's presence, whose data is not here.
    let theirs = presence::write(
        &path,
        &presence("11111111", "portable", &chrono::Utc::now().to_rfc3339()),
    )
    .unwrap();
    let _theirs = skrib::disk_state::pretend_placeholder(&theirs).unwrap();

    let seen = inspect_or_hang(&path);
    assert_eq!(seen.condition, StagedCopyCondition::NotDownloaded);
    assert_eq!(seen.shape, StagedCopyShape::SingleFile);
    assert_eq!(seen.digest, "");
    assert_eq!(seen.conflict_copy_paths, [s(&copy)]);
    assert_eq!(seen.conflict_copy_unique_ids, [""]);
    assert!(seen.presence_devices.is_empty(), "not read, so nobody's");

    // Named project.skrib: the folder's manifest, never read to find out.
    let other = staging.join("Other");
    std::fs::create_dir_all(&other).unwrap();
    let manifest = other.join("project.skrib");
    let _manifest = placeholder_pipe(&manifest);
    let seen = inspect_or_hang(&manifest);
    assert_eq!(seen.condition, StagedCopyCondition::NotDownloaded);
    assert_eq!(seen.shape, StagedCopyShape::Folder);
    assert_eq!(seen.digest, "");
}

/// A file of a folder project whose data is not here: the folder is not
/// downloaded, and has no digest.
#[cfg(unix)]
#[test]
fn a_folder_with_a_placeholder_in_it_is_not_downloaded() {
    let (_dir, staging) = staging();
    let root = project(&staging.join("Kept"), true);
    let text = std::fs::read_dir(root.join("binders"))
        .unwrap()
        .flatten()
        .find(|e| e.path().is_dir())
        .map(|e| e.path().join("items.ron"))
        .unwrap();
    assert!(text.is_file(), "{text:?}");
    let _text = skrib::disk_state::pretend_placeholder(&text).unwrap();
    let seen = inspect(&root);
    assert_eq!(seen.condition, StagedCopyCondition::NotDownloaded);
    assert_eq!(seen.shape, StagedCopyShape::Folder);
    assert_eq!(seen.digest, "");
    // Whose it is, from its manifest, which is here.
    assert_eq!(seen.unique_id, unique_id_at(&root));
    assert!(!seen.unique_id.is_empty());
}

/// A placeholder opening the project does not need (a hidden file, an
/// operating system's litter, a file inside a stored file's folder) does not
/// make it not downloaded: it is whole, with its identity, and has no digest,
/// since those bytes were not read.
#[cfg(unix)]
#[test]
fn a_placeholder_the_project_does_not_need_leaves_it_whole_without_a_digest() {
    let (_dir, staging) = staging();
    let root = project(&staging.join("Kept"), true);
    // Files a listing leaves out, so a save's seal does not name them either.
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let mut guards = Vec::new();
    for file in [root.join(".DS_Store"), root.join(".git").join("HEAD")] {
        std::fs::write(&file, b"not here").unwrap();
        guards.push(skrib::disk_state::pretend_placeholder(&file).unwrap());
    }
    let seen = inspect(&root);
    assert_eq!(seen.condition, StagedCopyCondition::Whole, "{seen:?}");
    assert_eq!(seen.unique_id, unique_id_at(&root));
    assert_eq!(seen.digest, "");
    drop(guards);
    assert_eq!(
        inspect(&root).digest,
        staged::folder_digest(&root).unwrap().unwrap()
    );

    // A file inside a stored file's folder: opening points at it, never reads
    // it. The folder is new to the seal, so not whole for that, and still not
    // "not downloaded".
    let stored = root
        .join("resources")
        .join("11111111-1111-1111-1111-111111111111");
    std::fs::create_dir_all(&stored).unwrap();
    std::fs::write(stored.join("report.pdf"), b"not here").unwrap();
    let _stored = skrib::disk_state::pretend_placeholder(&stored.join("report.pdf")).unwrap();
    let seen = inspect(&root);
    assert_eq!(seen.condition, StagedCopyCondition::FolderNotWhole);
    assert_eq!(seen.unique_id, unique_id_at(&root));
    assert_eq!(seen.digest, "");
}

// ── Presence files ──────────────────────────────────────────────────────────

fn writing(project: &Path, session: &str) -> WritePresenceFileDto {
    WritePresenceFileDto {
        project_path: s(project),
        device: DEVICE.to_string(),
        host: HOST.to_string(),
        label: "Atelier".to_string(),
        session: session.to_string(),
    }
}

fn removing(project: &Path, session: &str) -> RemovePresenceFileDto {
    RemovePresenceFileDto {
        project_path: s(project),
        device: DEVICE.to_string(),
        host: HOST.to_string(),
        session: session.to_string(),
    }
}

fn presence_files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| !n.ends_with(".skrib"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_presence_file_is_written_refreshed_and_removed() {
    let (_dir, staging) = staging();
    // Nothing need be there: the file is named after the project.
    let project = staging.join("Novel.skrib");
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let expected = staging.join(format!("Novel.skrib.{DEVICE}.presence"));

    let written = copies::write_presence_file(&db, &hub, &writing(&project, "s1")).unwrap();
    assert_eq!(written.outcome, PresenceWriteOutcome::Written);
    assert_eq!(written.presence_path, s(&expected));
    let first = presence::read(&expected).expect("a presence file");
    assert_eq!(first.device, DEVICE);
    assert_eq!(first.host, HOST);
    assert_eq!(first.label, "Atelier");
    assert_eq!(first.session, "s1");
    assert_eq!(first.v, presence::VERSION);
    assert!(!first.app.is_empty());
    assert_eq!(first.opened_at, first.seen_at);
    assert!(first.seen().is_some(), "{}", first.seen_at);

    // Refreshed in the same session: one file, seen later, opened when it was.
    let later = "2099-01-01T10:00:00Z";
    let refreshed = staged::write_presence_at(&writing(&project, "s1"), later).unwrap();
    assert_eq!(refreshed.outcome, PresenceWriteOutcome::Written);
    let second = presence::read(&expected).unwrap();
    assert_eq!(second.seen_at, later);
    assert_ne!(second.seen_at, first.seen_at, "the time moved");
    assert_eq!(second.opened_at, first.opened_at);
    assert_eq!(
        presence_files(&staging),
        [format!("Novel.skrib.{DEVICE}.presence")]
    );
    // A new session opens it again.
    let even_later = "2099-01-02T10:00:00Z";
    staged::write_presence_at(&writing(&project, "s2"), even_later).unwrap();
    let third = presence::read(&expected).unwrap();
    assert_eq!(
        (third.opened_at.as_str(), third.seen_at.as_str()),
        (even_later, even_later)
    );

    // An earlier session's removal leaves the later one's file.
    let left = copies::remove_presence_file(&db, &hub, &removing(&project, "s1")).unwrap();
    assert_eq!(left.outcome, PresenceRemoveOutcome::LeftAsItIs);
    assert!(expected.exists());
    let removed = copies::remove_presence_file(&db, &hub, &removing(&project, "s2")).unwrap();
    assert_eq!(removed.outcome, PresenceRemoveOutcome::Removed);
    assert_eq!(removed.presence_path, s(&expected));
    assert!(!expected.exists());
    assert!(
        presence_files(&staging).is_empty(),
        "no temporary file left"
    );

    // Removed when nothing is there: said so, and no failure.
    let absent = copies::remove_presence_file(&db, &hub, &removing(&project, "s2")).unwrap();
    assert_eq!(absent.outcome, PresenceRemoveOutcome::NothingThere);
}

#[test]
fn another_computer_s_presence_file_is_neither_replaced_nor_removed() {
    let (_dir, staging) = staging();
    let project = staging.join("Novel.skrib");
    // A disk cloned onto another computer: the same device id, another name.
    let theirs = presence(DEVICE, "a-clone", "2026-12-07T13:05:00Z");
    let path = presence::write(&project, &theirs).unwrap();

    let written = staged::write_presence(&writing(&project, "s1")).unwrap();
    assert_eq!(written.outcome, PresenceWriteOutcome::LeftAsItIs);
    assert_eq!(written.presence_path, s(&path));
    assert_eq!(presence::read(&path), Some(theirs.clone()));
    let removed = staged::remove_presence(&removing(&project, "s1")).unwrap();
    assert_eq!(removed.outcome, PresenceRemoveOutcome::LeftAsItIs);
    assert_eq!(presence::read(&path), Some(theirs));

    // One that does not read may be another's, still arriving.
    std::fs::write(&path, b"{ half a fi").unwrap();
    assert_eq!(
        staged::write_presence(&writing(&project, "s1"))
            .unwrap()
            .outcome,
        PresenceWriteOutcome::LeftAsItIs
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"{ half a fi");
}

#[test]
fn a_presence_file_beside_a_folder_project_stands_outside_it() {
    let (_dir, staging) = staging();
    let root = project(&staging.join("Kept"), true);
    let before = staged::folder_digest(&root).unwrap();
    for named in [root.clone(), root.join("project.skrib")] {
        let written = staged::write_presence(&writing(&named, "s1")).unwrap();
        assert_eq!(
            written.presence_path,
            s(&staging.join(format!("Kept.{DEVICE}.presence")))
        );
    }
    assert_eq!(
        staged::folder_digest(&root).unwrap(),
        before,
        "nothing inside"
    );
    assert_eq!(
        staged::remove_presence(&removing(&root, "s1"))
            .unwrap()
            .outcome,
        PresenceRemoveOutcome::Removed
    );
}

/// What a caller sent that names no presence file is refused by its tag, and
/// nothing is written.
#[test]
fn a_device_id_that_is_not_one_or_no_project_is_refused_by_its_tag() {
    let (_dir, staging) = staging();
    let project = staging.join("Novel.skrib");
    for device in ["", "0A1B2C3D", "0a1b2c3", "../../x", "0a1b2c3d9"] {
        let mut dto = writing(&project, "s1");
        dto.device = device.to_string();
        let said = staged::write_presence(&dto).unwrap_err();
        assert_eq!(
            common::refusal_tags::path_after(&said.to_string(), NOT_A_DEVICE_TAG).as_deref(),
            Some(device)
        );
        let mut dto = removing(&project, "s1");
        dto.device = device.to_string();
        let said = staged::remove_presence(&dto).unwrap_err();
        assert!(common::refusal_tags::opens(
            &said.to_string(),
            NOT_A_DEVICE_TAG
        ));
    }
    let said = staged::write_presence(&writing(Path::new(""), "s1")).unwrap_err();
    assert_eq!(said.to_string(), NO_PLACE_TAG);
    let said = staged::remove_presence(&removing(Path::new("/"), "s1")).unwrap_err();
    assert_eq!(said.to_string(), NO_PLACE_TAG);
    assert!(presence_files(&staging).is_empty());
}

/// The presence written is the one an inspection reads as this program's own,
/// open.
#[test]
fn the_presence_written_is_read_back_as_its_own() {
    let (_dir, staging) = staging();
    let path = project(&staging.join("Novel.skrib"), false);
    staged::write_presence(&writing(&path, "s1")).unwrap();
    let seen = inspect(&path);
    assert_eq!(seen.presence_devices, [DEVICE]);
    assert_eq!(seen.presence_names, ["Atelier"]);
    assert_eq!(seen.presence_own, [true]);
    assert_eq!(seen.presence_liveness, [PresenceLiveness::Open]);
    // The presence file is no conflict copy, and changes nothing of the copy.
    assert!(seen.conflict_copy_paths.is_empty());
    assert_eq!(seen.digest, digest_of(&path));
}

/// The refusals of the two presence use cases open the error's text through
/// the controller, as the copies' tags do.
#[test]
fn the_presence_refusals_open_the_error_through_the_controller() {
    let (_dir, staging) = staging();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let mut bad = writing(&staging.join("Novel.skrib"), "s1");
    bad.device = "nope".to_string();
    let said = copies::write_presence_file(&db, &hub, &bad).unwrap_err();
    assert_eq!(
        common::refusal_tags::path_after(&said.to_string(), NOT_A_DEVICE_TAG).as_deref(),
        Some("nope")
    );
    let said = copies::write_presence_file(&db, &hub, &writing(Path::new(""), "s1")).unwrap_err();
    assert!(common::refusal_tags::opens(&said.to_string(), NO_PLACE_TAG));
    let mut bad = removing(&staging.join("Novel.skrib"), "s1");
    bad.device = "nope".to_string();
    let said = copies::remove_presence_file(&db, &hub, &bad).unwrap_err();
    assert!(common::refusal_tags::opens(
        &said.to_string(),
        NOT_A_DEVICE_TAG
    ));
    let said = copies::remove_presence_file(&db, &hub, &removing(Path::new(""), "s1")).unwrap_err();
    assert!(common::refusal_tags::opens(&said.to_string(), NO_PLACE_TAG));
}

// ── One version of a copy ───────────────────────────────────────────────────

/// Inspect `path`, running `between` each time the inspection starts reading the
/// project, after it took the digest: where a sync service could replace the copy.
fn inspect_with(path: &Path, between: &(dyn Fn() + Send + Sync)) -> StagedCopyDto {
    let progress = |p: OperationProgress| {
        if p.message.as_deref() == Some(PHASE_READING) {
            between();
        }
    };
    staged::inspect(&ask(path), &progress, &AtomicBool::new(false)).unwrap()
}

fn state_at(path: &Path) -> String {
    skrib::lineage::state_fingerprint(&skrib::read_bundle(&s(path)).unwrap())
}

/// A copy replaced by another version while the project is read, and put back, as a
/// sync service can (A, then B, then A): the inspection read one private copy of
/// what was there, so its digest, condition, identity and state are all of that one
/// version, whatever the place holds after.
#[test]
fn a_copy_replaced_while_it_is_read_is_answered_as_the_version_read() {
    let (dir, staging) = staging();
    let path = project(&staging.join("Novel.skrib"), false);
    let first = std::fs::read(&path).unwrap();
    let (first_digest, first_state) = (digest_of(&path), state_at(&path));
    let later = project(&dir.path().join("later.skrib"), false);
    let later_bytes = std::fs::read(&later).unwrap();
    let swaps = std::sync::atomic::AtomicUsize::new(0);
    let seen = inspect_with(&path, &|| {
        swaps.fetch_add(1, Ordering::SeqCst);
        std::fs::write(&path, &later_bytes).unwrap();
    });
    assert_eq!(swaps.load(Ordering::SeqCst), 1, "read once");
    assert_eq!(seen.condition, StagedCopyCondition::Whole);
    assert_eq!(seen.digest, first_digest);
    assert_eq!(seen.state_fp, first_state);
    assert_ne!(
        seen.state_fp,
        state_at(&path),
        "the place now holds the other"
    );
    // Put back: the place holds the first version again, and the answer still
    // pairs that version's digest with that version's state.
    std::fs::write(&path, &first).unwrap();
    assert_eq!(digest_of(&path), seen.digest);
    assert_eq!(state_at(&path), seen.state_fp);
}

/// The same for a project kept as a folder: a text of it rewritten while the project
/// is read changes nothing of the answer, whose digest and state are both of the
/// folder copied.
#[test]
fn a_folder_changed_while_it_is_read_is_answered_as_the_folder_read() {
    let (_dir, staging) = staging();
    let root = project(&staging.join("Novel"), true);
    let before = staged::folder_digest(&root).unwrap().unwrap();
    let state_before = state_at(&root);
    let mut texts = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.to_string_lossy().ends_with(".djot") {
                texts.push(path);
            }
        }
    }
    texts.sort();
    let text = texts.first().expect("a text of the project").clone();
    let seen = inspect_with(&root, &|| {
        std::fs::write(&text, "Rewritten while it was read.\n").unwrap();
    });
    assert_eq!(seen.condition, StagedCopyCondition::Whole);
    assert_eq!(seen.digest, before);
    assert_eq!(seen.state_fp, state_before);
    assert_ne!(
        state_at(&root),
        state_before,
        "the folder now holds another text"
    );
}

/// Grok round 2, finding 5: the private copy cannot be made (the scratch folder fills
/// while the copy is written), and a sync service replaces the file meanwhile. The
/// inspection never pairs the digest of one version with the state of another: it
/// says this computer's scratch folder failed, and reads no project.
#[test]
fn a_copy_that_cannot_be_made_private_gives_no_state_of_another_version() {
    let (dir, staging) = staging();
    let path = project(&staging.join("Novel.skrib"), false);
    let first_digest = digest_of(&path);
    let later = project(&dir.path().join("later.skrib"), false);
    let later_bytes = std::fs::read(&later).unwrap();
    // The scratch folder is full while the copy is written; by the time the project
    // would be read, it has room again (the fault is lifted), and the file is
    // another version.
    let fault = std::sync::Mutex::new(Some(skrib::scratch::fault_reads_in(
        &staging,
        skrib::scratch::Fault::FailWritesAfter(1024),
    )));
    let reads = std::sync::atomic::AtomicUsize::new(0);
    let progress = |p: OperationProgress| {
        if p.message.as_deref() == Some(PHASE_READING) {
            reads.fetch_add(1, Ordering::SeqCst);
            fault.lock().unwrap().take();
            std::fs::write(&path, &later_bytes).unwrap();
        }
    };
    let seen = staged::inspect(&ask(&path), &progress, &AtomicBool::new(false));
    match seen {
        Ok(seen) => {
            assert!(
                seen.state_fp.is_empty() || seen.digest != first_digest,
                "a mixed pair: the digest of the first version with a state ({:?})",
                seen.condition
            );
            panic!("an answer about the file, for a failure of the scratch folder: {seen:?}");
        }
        Err(e) => {
            assert_eq!(
                common::refusal_tags::path_after(
                    &e.to_string(),
                    copy_management::copies::SCRATCH_FAILED_TAG
                ),
                Some(s(&skrib::scratch::root())),
                "{e:#}"
            );
            assert_eq!(reads.load(Ordering::SeqCst), 0, "no project read");
        }
    }
}

// ── Links in a folder ───────────────────────────────────────────────────────────

/// The regular files under `root`, links neither followed nor counted: the tree the
/// folder's digest is of. Paths relative to `root`, with their lengths.
fn regular_files(root: &Path) -> std::collections::BTreeMap<PathBuf, u64> {
    let mut out = std::collections::BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            let entry = entry.unwrap();
            let md = std::fs::symlink_metadata(entry.path()).unwrap();
            if md.is_dir() {
                stack.push(entry.path());
            } else if md.is_file() {
                out.insert(
                    entry.path().strip_prefix(root).unwrap().to_path_buf(),
                    md.len(),
                );
            }
        }
    }
    out
}

/// What the inspection of the folder `root` copied into its scratch folder, read when
/// it starts reading the project: the regular files of the copy (found by the
/// folder's name, made unique by the test), and the answer.
fn copied_while_inspected(
    root: &Path,
) -> (
    Option<std::collections::BTreeMap<PathBuf, u64>>,
    anyhow::Result<StagedCopyDto>,
) {
    let name = root.file_name().unwrap().to_owned();
    let seen = std::sync::Mutex::new(None);
    let progress = |p: OperationProgress| {
        if p.message.as_deref() != Some(PHASE_READING) {
            return;
        }
        for entry in std::fs::read_dir(skrib::scratch::root()).unwrap().flatten() {
            let copy = entry.path().join(&name);
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with("skrib-scratch-")
                && copy.is_dir()
            {
                *seen.lock().unwrap() = Some(regular_files(&copy));
            }
        }
    };
    let answer = staged::inspect(&ask(root), &progress, &AtomicBool::new(false));
    (seen.into_inner().unwrap(), answer)
}

/// A folder project under a name no other test's has.
fn unique_folder(dir: &tempfile::TempDir, staging: &Path) -> PathBuf {
    let name = format!(
        "Linked-{}",
        dir.path().file_name().unwrap().to_string_lossy()
    );
    project(&staging.join(name), true)
}

/// Grok round 2, finding 4: a link inside the folder to the folder itself. The copy
/// is of exactly the files the folder's digest is of, links neither followed nor
/// copied: it does not grow with the link, and the answer is the folder's.
#[cfg(unix)]
#[test]
fn a_link_looping_back_into_the_folder_is_not_followed() {
    let (dir, staging) = staging();
    let root = unique_folder(&dir, &staging);
    let digest = staged::folder_digest(&root).unwrap().unwrap();
    let files = regular_files(&root);
    std::os::unix::fs::symlink(".", root.join("loop")).unwrap();
    let (copied, seen) = copied_while_inspected(&root);
    let seen = seen.unwrap();
    assert_eq!(copied, Some(files));
    assert_eq!(seen.condition, StagedCopyCondition::Whole);
    assert_eq!(seen.digest, digest);
}

/// A link to a tree outside the folder, holding a large file: not copied.
#[cfg(unix)]
#[test]
fn a_link_to_a_tree_outside_the_folder_is_not_copied() {
    let (dir, staging) = staging();
    let root = unique_folder(&dir, &staging);
    let files = regular_files(&root);
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("big.bin"), vec![7u8; 3 << 20]).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("assets-elsewhere")).unwrap();
    let (copied, seen) = copied_while_inspected(&root);
    assert_eq!(copied, Some(files));
    assert_eq!(seen.unwrap().condition, StagedCopyCondition::Whole);
}

/// The manifest is a link to a file outside the folder. Looked at where it is, that
/// is no manifest (`NotAProject`); the copy says the same, never `Whole` from bytes
/// the folder does not hold.
#[cfg(unix)]
#[test]
fn a_manifest_that_is_a_link_outside_is_no_manifest() {
    let (dir, staging) = staging();
    let root = unique_folder(&dir, &staging);
    let manifest = root.join(skrib::MANIFEST_NAME);
    let outside = dir.path().join("manifest-elsewhere");
    std::fs::rename(&manifest, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &manifest).unwrap();
    let seen = staged::inspect(&ask(&root), &|_| {}, &AtomicBool::new(false)).unwrap();
    assert_eq!(seen.condition, StagedCopyCondition::NotAProject);
    assert!(seen.state_fp.is_empty());
}

/// What is there is larger than a project is read up to (here a test's ceiling of
/// 4 KiB): it is not copied, and nothing is said of the file, a single file or a
/// folder; the error names it. Under the ceiling, the same copies are inspected.
#[test]
fn a_copy_larger_than_a_project_is_read_up_to_is_refused_by_name() {
    let (_dir, staging) = staging();
    let file = project(&staging.join("Novel.skrib"), false);
    let folder = project(&staging.join("Novel"), true);
    {
        let _ceiling = staged::ceiling_for_tests(4 << 10);
        for path in [&file, &folder] {
            let failed = staged::inspect(&ask(path), &|_| {}, &AtomicBool::new(false))
                .unwrap_err()
                .to_string();
            assert_eq!(
                common::refusal_tags::path_after(&failed, copy_management::copies::TOO_LARGE_TAG),
                Some(s(path)),
                "{failed}"
            );
        }
    }
    for path in [&file, &folder] {
        assert_eq!(inspect(path).condition, StagedCopyCondition::Whole);
    }
}

/// The scratch folder fills while a folder is copied: this computer's failure, said
/// as such, nothing said of the folder.
#[test]
fn a_folder_that_cannot_be_copied_for_the_scratch_folders_sake_says_so() {
    let (_dir, staging) = staging();
    let folder = project(&staging.join("Novel"), true);
    let _fault =
        skrib::scratch::fault_reads_in(&staging, skrib::scratch::Fault::FailWritesAfter(1024));
    let failed = staged::inspect(&ask(&folder), &|_| {}, &AtomicBool::new(false))
        .unwrap_err()
        .to_string();
    assert_eq!(
        common::refusal_tags::path_after(&failed, copy_management::copies::SCRATCH_FAILED_TAG),
        Some(s(&skrib::scratch::root())),
        "{failed}"
    );
}
