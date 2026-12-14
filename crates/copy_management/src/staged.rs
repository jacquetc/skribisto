// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A copy a caller put in a staging folder, looked at before anything is done
//! with it ([`inspect`]), and this program's presence file for a project,
//! written beside it there and removed again ([`write_presence`],
//! [`remove_presence`]).
//!
//! A caller that cannot open a project where it lives (a synced folder it
//! reaches only by copying files in and out) copies the project, and what lies
//! beside it, into a folder of its own, and asks here what it got. Every
//! decision about what is there is made here, on the staged paths: whether the
//! copy is whole, which project it is, whether it changed since the caller last
//! took it in (by its digest), which conflict copies a sync service made of it,
//! and which computers have it open. Comparing, replacing and merging are then
//! `compare_copies`, `replace_with_copy`, `analyze_copy_merge` and
//! `apply_copy_merge`, on the same paths.
//!
//! # How a path names a project
//!
//! A caller names the project as it is named in the synced folder its staging
//! folder mirrors, and the three operations here read the name alike
//! (`skrib_format::presence::anchor`):
//!
//! - a folder is the project kept as that folder;
//! - a path named `project.skrib` always names the folder it is in (the project
//!   kept as that folder), whatever is at it, as everywhere else in the program
//!   (`skrib_format::canonical_project_path`). A single-file project a writer
//!   named `project.skrib` is that folder's manifest, one that does not read:
//!   its folder is `Damaged`, shape `Folder`. A caller staging a single-file
//!   project does not name it `project.skrib`. A `project.skrib` that is not a
//!   regular file (a pipe, a folder) is no manifest: its folder is
//!   `NotAProject`, and it is never opened;
//! - any other path is a single file, there or not.
//!
//! Nothing at the path is read to say what it names, so conflict copies and
//! presence files are looked for, and a presence file is written and removed,
//! at the same place for the same path, whether anything is staged there yet or
//! not; never inside a project kept as a folder ([`crate::copies::INSIDE_TAG`],
//! told by a `project.skrib` entry being there, which is not opened). A link at the path given is followed
//! (the caller filled the staging folder: what it points at is what was staged),
//! and one that points at nothing is nothing there.
//!
//! # What is there is an answer
//!
//! An inspection fails only when it is cancelled. Nothing there, a file of zero
//! bytes, a placeholder whose data a file provider has not brought in, a file
//! that cannot be read, another project, a project cut short in transfer: each
//! is a [`StagedCopyCondition`], with what could be seen beside it.
//!
//! A placeholder is never read, not even its first bytes: reading one makes the
//! system fetch it, a blocking read nothing cancels. Whatever is a placeholder
//! (the file named, a file of the folder, a conflict copy or its manifest, a
//! presence file) is told from its metadata, and then neither read nor
//! measured further.
//!
//! # The digest
//!
//! The digest is of what a caller transfers to put what is there somewhere
//! else, so that two looks at the same bytes, here or wherever the caller took
//! them from, give the same digest, and a single byte changed gives another:
//!
//! - a single file: the blake3 of its bytes, in hex, as
//!   `skrib_format::disk_state::probe` takes it. It is the digest
//!   `replace_with_copy` and `write_shared_copy` take as the one file they may
//!   replace.
//! - the folder of a project: [`folder_digest`], over every file in it. A folder
//!   that holds no `project.skrib` is no project, and is not read to give one.
//!   A folder with a placeholder anywhere in it has no digest, since those bytes
//!   were not read, though the project may be whole: a placeholder makes it
//!   `NotDownloaded` only when opening the project needs it (a file a listing
//!   of the project holds), not one a listing leaves out (hidden files, an
//!   operating system's litter, what is inside a stored file's folder). Its
//!   identity is said all the same, from its manifest, when that is here.
//!
//! # The state
//!
//! The digest and the state are of the same bytes: what is at the path is first
//! copied, streamed once, into this computer's scratch folder, and both are taken
//! from that private copy. Read where it is, a copy replaced while it was read (a
//! sync service writing it) could give the digest of one version with the state of
//! another, even two digests taken before and after agreeing (A, then B, then A
//! again). A copy written into while it is copied is a torn read: it does not read
//! as a project, or reads as what was copied, and its digest is of those bytes.
//! The cost is disk, not memory: the copy is streamed 64 KiB at a time, and stays
//! in the scratch folder, where a single file is already unpacked to be read, only
//! while it is inspected. A placeholder is never copied (see below), and a folder
//! holding one is looked at where it is: it gives no digest.
//!
//! A copy that is whole also gives the name of the state it holds
//! (`skrib_format::lineage::state_fingerprint`, read from the project as the
//! inspection read it), the very value `compare_copies` gives for that copy. Two
//! files with different bytes can hold one state (a single file and a folder, or
//! a save that changed nothing but the archive's dates), and the digest tells
//! them apart where the state does not: the digest says whether the bytes moved,
//! the state whether what the project holds did. A copy that is not whole gives
//! no state.
//!
//! # What is read, and how often
//!
//! What is at the path is read once, where it is: streamed into the private copy
//! (above). Everything after reads that copy. A single file's copy is read twice:
//! once whole for its digest, and once by the reading of the project
//! (`skrib_format::read_bundle_until`), which extracts the archive to make sure
//! every part of it reads; its first sixteen bytes are also read to tell its kind,
//! and on a failure its directory, to tell an archive of something else from a
//! project cut short. A folder's copy is read once whole, for its listing and its
//! digest together (`Listing::scan_every_file`), then its text is read again by the
//! reading of the project, which points at its pictures and stored files without
//! reading them. The second reading cannot take the bytes of the first: it parses
//! them, by paths it learns as it goes. Both are of the copy, so of one version.
//!
//! # Cancelling
//!
//! An inspection writes nothing but its private copy, so it has no point of no
//! return. A cancel stops it at its next look at the flag: every 64 KiB of a file
//! it copies or hashes,
//! between two files of a folder, before each member of an archive it extracts
//! and every write of it, and between two steps. A folder's text is read
//! without a look inside it (pictures and stored files are not read there). It
//! ends [`crate::copies::CANCELLED_TAG`]. One that comes after its last look
//! changes nothing: the inspection returns what it saw, and the long operation
//! completes with it.
//!
//! # Presence files
//!
//! Written and removed as `skrib_format::presence` writes and removes the
//! files of a project open on this computer: through a temporary file and a
//! rename, never over another computer's file, and removed only when it is the
//! one this program wrote in the session given. "Never over another
//! computer's" holds for what is in the folder given: a caller first copies
//! there the presence file of that name found beside the project in the synced
//! folder, if any. Between the look that decides and the rename or the removal
//! there is a moment in which another computer's file arriving at that place
//! (one sharing this device id) would be written over or removed: no file
//! system here offers a compare and swap. Each operation looks once, and says
//! what that look decided.
//!
//! A caller gives its own device id and computer name: what makes a presence
//! file its own is its, not this process's. A device id that is not one is
//! refused, [`crate::copies::NOT_A_DEVICE_TAG`], and a project path that names
//! nothing a presence file could stand beside, [`crate::copies::NO_PLACE_TAG`].
//! The computer's name, the label and the session are kept to
//! [`MAX_TEXT_CHARS`] characters each, wherever they are written or compared,
//! so that the file stays one `skrib_format::presence` reads back. An empty
//! label is the computer's name, as the desktop names itself.

use crate::copies::{
    INSIDE_TAG, NO_PLACE_TAG, NOT_A_DEVICE_TAG, PHASE_READING, refused, refused_alone,
};
use crate::{
    InspectStagedCopyDto, PresenceFileRemovedDto, PresenceFileWrittenDto, PresenceLiveness,
    PresenceRemoveOutcome, PresenceWriteOutcome, RemovePresenceFileDto, StagedCopyCondition,
    StagedCopyDto, StagedCopyShape, WritePresenceFileDto,
};
use anyhow::{Context, Result};
use common::long_operation::OperationProgress;
use skrib_format::disk_state::{self, DiskState};
use skrib_format::folder_state::Listing;
use skrib_format::presence::{self, Liveness, Presence};
use skrib_format::seal::{self, Health, Reason};
use skrib_format::{MANIFEST_NAME, SkribFormatError, SkribShape, sync_names};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The phase reported while the digest of what is there is taken.
pub const PHASE_DIGESTING: &str = "copies.digesting";
/// The phase reported while what lies beside it is looked at.
pub const PHASE_LOOKING_BESIDE: &str = "copies.looking_beside";

/// How many characters of a computer's name, a label and a session a presence
/// file keeps. Three of them, each written as JSON at most six bytes a
/// character, stay well under what `skrib_format::presence` reads back.
pub const MAX_TEXT_CHARS: usize = 256;

/// What opens the bytes [`folder_digest`] hashes: a name for the layout, so
/// that no single file's bytes can be taken for a folder's.
const FOLDER_DIGEST_HEADER: &[u8] = b"skribisto staged folder v1\n";

/// What was found at the path, before what lies beside it.
struct Found {
    condition: StagedCopyCondition,
    shape: StagedCopyShape,
    digest: String,
    unique_id: String,
    /// The name of the state it holds, when it is whole.
    state_fp: String,
}

impl Found {
    fn of(condition: StagedCopyCondition, shape: StagedCopyShape) -> Self {
        Found {
            condition,
            shape,
            digest: String::new(),
            unique_id: String::new(),
            state_fp: String::new(),
        }
    }
}

/// What is at `dto.path`, and what lies beside it. Reads, writes nothing, and
/// fails only when cancelled (see the module docs).
pub fn inspect(
    dto: &InspectStagedCopyDto,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
) -> Result<StagedCopyDto> {
    crate::copies::stop_if_cancelled(cancel)?;
    if dto.path.is_empty() {
        return Ok(StagedCopyDto {
            condition: StagedCopyCondition::Missing,
            shape: StagedCopyShape::Unknown,
            ..Default::default()
        });
    }
    let path = Path::new(&dto.path);
    let own = seal::Own {
        device: bounded(&dto.device),
        host: bounded(&dto.host),
        label: String::new(),
    };
    // What the path names, read without reading a placeholder.
    let project = presence::anchor(path);
    let found = steady(path, &project, &own, progress, cancel)?;
    crate::copies::stop_if_cancelled(cancel)?;

    progress(OperationProgress::new(
        90.0,
        Some(PHASE_LOOKING_BESIDE.to_string()),
    ));
    let mut out = StagedCopyDto {
        condition: found.condition,
        shape: found.shape,
        digest: found.digest,
        unique_id: found.unique_id,
        state_fp: found.state_fp,
        ..Default::default()
    };
    for (copy, unique_id) in conflict_copies(&project) {
        out.conflict_copy_paths
            .push(copy.to_string_lossy().into_owned());
        out.conflict_copy_unique_ids.push(unique_id);
    }
    let now = chrono::Utc::now();
    for there in presence::list(&project) {
        out.presence_liveness
            .push(match presence::liveness(&there, None, now) {
                Liveness::Open => PresenceLiveness::Open,
                Liveness::LeftOpen => PresenceLiveness::LeftOpen,
            });
        out.presence_own
            .push(presence::is_own(&there, &own.device, &own.host));
        out.presence_names.push(there.display_name().to_string());
        out.presence_opened_at.push(there.opened_at);
        out.presence_seen_at.push(there.seen_at);
        out.presence_devices.push(there.device);
    }
    Ok(out)
}

/// What is at `path`, as one version of it: what is there is first copied into this
/// computer's scratch folder, its bytes streamed once, and the digest, condition,
/// identity and state are all taken from that private copy, which nothing else
/// writes. A copy replaced while it is read (a sync service writing it) can then
/// give a torn read, never the digest of one version with the state of another.
///
/// Not copied, and looked at where it is as before: nothing there, a placeholder
/// anywhere (never read: reading one makes the system fetch it), something that
/// cannot be read or copied. None of these gives a state.
fn steady(
    path: &Path,
    project: &Path,
    own: &seal::Own,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
) -> Result<Found> {
    let scratch = match skrib_format::scratch::tempdir() {
        Ok(scratch) => scratch,
        Err(e) => {
            eprintln!(
                "skrib: no scratch folder to read the copy at '{}' in: {e}",
                path.display()
            );
            return look_at(path, project, own, progress, cancel);
        }
    };
    // The copy is the reading the digest is taken from: it is that phase, and a
    // cancel asked for then stops it at its next 64 KiB.
    progress(OperationProgress::new(
        5.0,
        Some(PHASE_DIGESTING.to_string()),
    ));
    let stop = stop_of(cancel);
    let copied = if project.is_dir() {
        let to = scratch.path().join(
            project
                .file_name()
                .map(|n| n.to_os_string())
                .unwrap_or_else(|| "project".into()),
        );
        copy_tree_until(project, &to, &stop).map(|done| done.then_some((to.clone(), to)))
    } else {
        let to = scratch.path().join(
            path.file_name()
                .map(|n| n.to_os_string())
                .unwrap_or_else(|| "copy.skrib".into()),
        );
        copy_file_until(path, &to, &stop).map(|done| done.then(|| (to.clone(), to)))
    };
    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled());
    }
    match copied {
        Ok(Some((at, names))) => look_at(&at, &names, own, progress, cancel),
        // A placeholder, or nothing there: looked at where it is, read no further.
        Ok(None) => look_at(path, project, own, progress, cancel),
        Err(e) => {
            eprintln!(
                "skrib: the copy at '{}' could not be read whole: {e}",
                path.display()
            );
            look_at(path, project, own, progress, cancel)
        }
    }
}

/// The file at `from` streamed into `to`, looking at `stop` every 64 KiB. `false`,
/// with nothing copied, when it is not a regular file whose data is here (nothing
/// there, a folder, a placeholder).
fn copy_file_until(from: &Path, to: &Path, stop: &dyn Fn() -> bool) -> std::io::Result<bool> {
    use std::io::{Read, Write};
    let md = match std::fs::metadata(from) {
        Ok(md) => md,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if !md.is_file() || disk_state::is_dataless(&md) {
        return Ok(false);
    }
    let mut src = std::fs::File::open(from)?;
    let mut dst = std::fs::File::create(to)?;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        if stop() {
            return Err(std::io::Error::other("stopped"));
        }
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n])?;
    }
    dst.flush()?;
    Ok(true)
}

/// The folder `from` copied into `to`, every file streamed as [`copy_file_until`]
/// does, links followed as the inspection follows them. `false`, with what was
/// copied left to the scratch folder's removal, when anything in it is a placeholder:
/// the folder is then looked at where it is, and none of it read.
fn copy_tree_until(from: &Path, to: &Path, stop: &dyn Fn() -> bool) -> std::io::Result<bool> {
    let md = std::fs::metadata(from)?;
    if disk_state::is_dataless(&md) {
        return Ok(false);
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        let target = to.join(entry.file_name());
        let link = entry.file_type()?.is_symlink();
        let md = if link {
            match std::fs::metadata(&path) {
                Ok(md) => md,
                // A link to nothing: there is nothing to copy.
                Err(_) => continue,
            }
        } else {
            entry.metadata()?
        };
        if disk_state::is_dataless(&md) {
            return Ok(false);
        }
        if md.is_dir() {
            if !copy_tree_until(&path, &target, stop)? {
                return Ok(false);
            }
        } else if md.is_file() && !copy_file_until(&path, &target, stop)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The error a cancelled inspection ends with, as every other look at the flag
/// ends it (`crate::copies::stop_if_cancelled`).
fn cancelled() -> anyhow::Error {
    anyhow::anyhow!("{}", crate::copies::CANCELLED_TAG)
}

/// The stop a read looks at: the cancel flag.
fn stop_of(cancel: &AtomicBool) -> impl Fn() -> bool + '_ {
    move || cancel.load(Ordering::Relaxed)
}

/// What is at `path`, which names `project` (see the module docs).
fn look_at(
    path: &Path,
    project: &Path,
    own: &seal::Own,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
) -> Result<Found> {
    progress(OperationProgress::new(
        5.0,
        Some(PHASE_DIGESTING.to_string()),
    ));
    let unreadable = |at: &Path, e: std::io::Error| {
        eprintln!(
            "skrib: the copy at '{}' cannot be looked at: {e}",
            at.display()
        );
        let shape = match std::fs::metadata(at) {
            Ok(md) if md.is_dir() => StagedCopyShape::Folder,
            Ok(_) => StagedCopyShape::SingleFile,
            Err(_) => StagedCopyShape::Unknown,
        };
        Found::of(StagedCopyCondition::Unreadable, shape)
    };
    // Nothing at the path is nothing there, whatever the name would name.
    match std::fs::metadata(path) {
        Ok(_) => {}
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(Found::of(
                StagedCopyCondition::Missing,
                StagedCopyShape::Unknown,
            ));
        }
        Err(e) => return Ok(unreadable(path, e)),
    }
    if project.is_dir() {
        return look_at_folder(project, own, progress, cancel);
    }
    let stop = stop_of(cancel);
    let (digest, len) = match disk_state::probe_until(path, &stop) {
        Err(_) if cancel.load(Ordering::Relaxed) => {
            return Err(cancelled());
        }
        Err(e) => return Ok(unreadable(path, e)),
        Ok(DiskState::Missing) => {
            return Ok(Found::of(
                StagedCopyCondition::Missing,
                StagedCopyShape::Unknown,
            ));
        }
        Ok(DiskState::NotDownloaded) => {
            return Ok(Found::of(
                StagedCopyCondition::NotDownloaded,
                StagedCopyShape::SingleFile,
            ));
        }
        // Made a folder since: what is there now is a folder of no project.
        Ok(DiskState::Folder) => {
            return Ok(Found::of(
                StagedCopyCondition::NotAProject,
                StagedCopyShape::Folder,
            ));
        }
        Ok(DiskState::File { digest, len }) => (digest, len),
    };
    let mut found = Found {
        digest,
        ..Found::of(StagedCopyCondition::Unreadable, StagedCopyShape::SingleFile)
    };
    if len == 0 {
        found.condition = StagedCopyCondition::Empty;
        return Ok(found);
    }
    let text = path.to_string_lossy();
    found.condition = match skrib_format::detect_shape(&text) {
        // The file read as bytes a moment ago: what does not name a shape is a
        // header that is no project's, one to three bytes included.
        Err(_) => StagedCopyCondition::NotAProject,
        Ok(SkribShape::LegacySqlite) => StagedCopyCondition::LegacyProject,
        // A file named project.skrib is no single file (`presence::anchor`
        // named its folder): what reads as a folder here was renamed so since.
        // What is there now is read as the reading of a project would read it.
        Ok(SkribShape::ExplodedFolder | SkribShape::ZipFile) => {
            crate::copies::stop_if_cancelled(cancel)?;
            progress(OperationProgress::new(
                40.0,
                Some(PHASE_READING.to_string()),
            ));
            match skrib_format::read_bundle_until(&text, &stop) {
                Ok(bundle) => {
                    found.state_fp = skrib_format::lineage::state_fingerprint(&bundle);
                    found.unique_id = bundle.manifest.work.unique_id;
                    StagedCopyCondition::Whole
                }
                Err(_) if cancel.load(Ordering::Relaxed) => {
                    return Err(cancelled());
                }
                Err(e) => {
                    // The identity, when its manifest reads though the rest
                    // does not.
                    if let Ok(manifest) = skrib_format::peek_manifest(&text) {
                        found.unique_id = manifest.work.unique_id;
                    }
                    match e {
                        SkribFormatError::TooNew { .. } => StagedCopyCondition::NeedsNewerVersion,
                        e => {
                            eprintln!("skrib: the copy at '{text}' does not read: {e}");
                            if skrib_format::is_archive_of_something_else(&text, &stop) {
                                StagedCopyCondition::NotAProject
                            } else {
                                StagedCopyCondition::Damaged
                            }
                        }
                    }
                }
            }
        }
    };
    Ok(found)
}

/// What is in the folder `root`: whether it holds a project's manifest first,
/// then, in one reading of every file, its listing and its digest, then which
/// project it is and whether it is whole, judged as opening it judges it
/// (`skrib_format::seal::judge`).
fn look_at_folder(
    root: &Path,
    own: &seal::Own,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
) -> Result<Found> {
    let folder = |condition| Found::of(condition, StagedCopyShape::Folder);
    let unreadable = |e: std::io::Error| {
        eprintln!(
            "skrib: the folder '{}' cannot be looked at: {e}",
            root.display()
        );
        folder(StagedCopyCondition::Unreadable)
    };
    match std::fs::symlink_metadata(root) {
        Ok(md) if disk_state::is_dataless(&md) => {
            return Ok(folder(StagedCopyCondition::NotDownloaded));
        }
        Ok(_) => {}
        Err(e) => return Ok(unreadable(e)),
    }
    // No manifest, no project: nothing more is read.
    let manifest = root.join(MANIFEST_NAME);
    match std::fs::symlink_metadata(&manifest) {
        // The manifest itself is not here: nothing is read to say more.
        Ok(md) if disk_state::is_dataless(&md) => {
            return Ok(folder(StagedCopyCondition::NotDownloaded));
        }
        Ok(md) if md.is_file() => {}
        Ok(_) => return Ok(folder(StagedCopyCondition::NotAProject)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(folder(StagedCopyCondition::NotAProject));
        }
        Err(e) => return Ok(unreadable(e)),
    }
    // The folder as it is before anything of it is read as a project, as an
    // open takes it, and its digest, in one reading.
    let stop = stop_of(cancel);
    let mut records = FolderRecords::default();
    let listing = match Listing::scan_every_file(root, &stop, &mut |rel, len, digest| {
        records.add(rel, len, digest)
    }) {
        Ok(listing) => listing,
        Err(_) if cancel.load(Ordering::Relaxed) => {
            return Err(cancelled());
        }
        Err(e) => return Ok(unreadable(e)),
    };
    let needed = records.needs_a_placeholder();
    let mut found = Found {
        digest: records.digest().unwrap_or_default(),
        ..folder(StagedCopyCondition::Unreadable)
    };
    crate::copies::stop_if_cancelled(cancel)?;
    if needed {
        // Not all here: no more is read than the manifest, which is (it was
        // found a regular file, and no placeholder, above), for whose it is.
        if let Ok(manifest) = skrib_format::peek_manifest(&root.to_string_lossy()) {
            found.unique_id = manifest.work.unique_id;
        }
        found.condition = StagedCopyCondition::NotDownloaded;
        return Ok(found);
    }

    progress(OperationProgress::new(
        40.0,
        Some(PHASE_READING.to_string()),
    ));
    let text = root.to_string_lossy();
    let manifest = skrib_format::peek_manifest(&text).ok();
    let format_version = manifest.as_ref().map(|m| m.format_version).unwrap_or(0);
    if let Some(manifest) = manifest {
        found.unique_id = manifest.work.unique_id;
    }
    let sealed = seal::read(root);
    let believed = seal::believed(sealed.as_ref(), format_version);
    // A save that has begun may have left files of two saves: whatever they
    // read as, that is what is to be said.
    if believed.is_some_and(|s| s.state == seal::SealState::Saving) {
        found.condition = StagedCopyCondition::SaveInProgress;
        return Ok(found);
    }
    let bundle = match skrib_format::read_bundle_until(&text, &stop) {
        Ok(bundle) => bundle,
        Err(_) if cancel.load(Ordering::Relaxed) => {
            return Err(cancelled());
        }
        Err(SkribFormatError::TooNew { .. }) => {
            found.condition = StagedCopyCondition::NeedsNewerVersion;
            return Ok(found);
        }
        Err(e) => {
            eprintln!("skrib: the folder '{text}' does not read: {e}");
            found.condition = StagedCopyCondition::Damaged;
            return Ok(found);
        }
    };
    found.unique_id = bundle.manifest.work.unique_id.clone();
    crate::copies::stop_if_cancelled(cancel)?;
    let orphans = match skrib_format::plan_removals(root, &bundle) {
        Ok(orphans) => orphans,
        Err(e) => {
            eprintln!("skrib: the folder '{text}' cannot be looked at: {e:#}");
            found.condition = StagedCopyCondition::Unreadable;
            return Ok(found);
        }
    };
    // What an earlier session's writer kept, on the word of a seal believed.
    let kept: BTreeSet<String> = believed
        .map(|s| {
            s.kept
                .iter()
                .filter(|rel| listing.files.contains_key(*rel))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    found.condition = match seal::judge(
        &listing,
        sealed.as_ref(),
        format_version,
        own,
        &orphans,
        &kept,
    ) {
        Health::Whole => {
            found.state_fp = skrib_format::lineage::state_fingerprint(&bundle);
            StagedCopyCondition::Whole
        }
        Health::Reading(reasons) => condition_of(&reasons),
    };
    Ok(found)
}

/// The one condition said for the reasons a folder is not whole: what is not
/// here first, then a save under way, then the rest.
fn condition_of(reasons: &[Reason]) -> StagedCopyCondition {
    if reasons
        .iter()
        .any(|r| matches!(r, Reason::NotDownloaded { .. }))
    {
        return StagedCopyCondition::NotDownloaded;
    }
    if reasons
        .iter()
        .any(|r| matches!(r, Reason::SavingElsewhere { .. } | Reason::InterruptedHere))
    {
        return StagedCopyCondition::SaveInProgress;
    }
    StagedCopyCondition::FolderNotWhole
}

/// The records of [`folder_digest`], gathered as the files come, and the
/// placeholders met, which are not read.
#[derive(Default)]
struct FolderRecords {
    records: Vec<(Vec<u8>, u64, String)>,
    placeholders: Vec<String>,
}

impl FolderRecords {
    fn add(&mut self, rel: &[u8], len: u64, digest: Option<&str>) {
        match digest {
            Some(digest) => self.records.push((rel.to_vec(), len, digest.to_string())),
            None => self
                .placeholders
                .push(String::from_utf8_lossy(rel).into_owned()),
        }
    }

    /// Whether a placeholder met is one opening the project needs: a file or
    /// a folder a listing of the project holds (`folder_state::is_listed`).
    /// What a listing leaves out (hidden entries, an operating system's litter,
    /// what is inside a stored file's folder) and a stored file's folder itself
    /// (pointed at, never entered, by opening) are not.
    fn needs_a_placeholder(&self) -> bool {
        self.placeholders.iter().any(|rel| {
            let stored_folder = rel
                .strip_prefix(skrib_format::slug::RESOURCES_DIR)
                .and_then(|rest| rest.strip_prefix('/'))
                .is_some_and(|name| !name.contains('/'));
            skrib_format::folder_state::is_listed(rel) && !stored_folder
        })
    }

    /// The digest, or `None` when any placeholder was met, needed or not: its
    /// bytes, which a caller transfers, were not read.
    fn digest(mut self) -> Option<String> {
        if !self.placeholders.is_empty() {
            return None;
        }
        self.records.sort_by(|a, b| a.0.cmp(&b.0));
        let mut hasher = blake3::Hasher::new();
        hasher.update(FOLDER_DIGEST_HEADER);
        for (name, len, digest) in &self.records {
            hasher.update(&(name.len() as u64).to_le_bytes());
            hasher.update(name);
            hasher.update(&len.to_le_bytes());
            hasher.update(digest.as_bytes());
        }
        Some(hasher.finalize().to_hex().to_string())
    }
}

/// The digest of the folder `root`: what a caller transfers to put the folder
/// elsewhere, whatever is in it.
///
/// Every file under `root`, at any depth, whatever its name (hidden, a sync
/// service's, one no list of the project names): one record each, in the byte
/// order of its path relative to `root`, its components joined by `/` as the
/// disk spells them (`OsStr::as_encoded_bytes`). A record is the length of that
/// path as a little-endian `u64`, the path, the file's length as a
/// little-endian `u64`, and the blake3 of its bytes as a single file's digest
/// is said: in lower-case hex, 64 bytes. The digest is the blake3, in hex, of
/// `skribisto staged folder v1\n` followed by every record. A folder counts for
/// nothing in itself (an empty one adds nothing), and a symbolic link is
/// neither followed nor counted: a project's reader refuses one.
///
/// `Ok(None)` when a file or a folder under `root` is a placeholder whose data
/// is not on this computer: it is not read, and there is no digest. An error is
/// a folder or a file that cannot be read.
pub fn folder_digest(root: &Path) -> std::io::Result<Option<String>> {
    let mut records = FolderRecords::default();
    Listing::scan_every_file(root, &|| false, &mut |rel, len, digest| {
        records.add(rel, len, digest)
    })?;
    Ok(records.digest())
}

/// The conflict copies of the project `project` lying beside it, each with the
/// identity it states (empty for one that does not read as a project), sorted
/// by name.
///
/// A conflict copy is an entry, file or folder, whose name is the project's own
/// as a sync service decorates a copy, with a mark no writer gives
/// (`sync_names::SyncScheme::is_unmistakable`): "Novel (2).skrib" is a name a
/// writer gives a second draft, and is not one. One whose data is not on this
/// computer, or a folder whose manifest's is not, is listed and not read. The
/// name proves nothing alone: the identity is what a caller filters by.
fn conflict_copies(project: &Path) -> Vec<(PathBuf, String)> {
    let (Some(dir), Some(own)) = (
        project.parent().map(|p| {
            if p.as_os_str().is_empty() {
                Path::new(".")
            } else {
                p
            }
        }),
        project.file_name().and_then(|n| n.to_str()),
    ) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let not_a_placeholder =
        |at: &Path| std::fs::metadata(at).is_ok_and(|md| !disk_state::is_dataless(&md));
    let mut found: Vec<(String, PathBuf, String)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            if name == own {
                return None;
            }
            let (scheme, original) = sync_names::conflict_original(&name)?;
            if !scheme.is_unmistakable() || original != own {
                return None;
            }
            let path = entry.path();
            let readable = not_a_placeholder(&path)
                && (!path.is_dir() || not_a_placeholder(&path.join(MANIFEST_NAME)));
            let unique_id = if readable {
                skrib_format::peek_manifest(&path.to_string_lossy())
                    .map(|m| m.work.unique_id)
                    .unwrap_or_default()
            } else {
                String::new()
            };
            Some((name, path, unique_id))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
        .into_iter()
        .map(|(_, path, unique_id)| (path, unique_id))
        .collect()
}

/// `text`, kept to its first [`MAX_TEXT_CHARS`] characters.
fn bounded(text: &str) -> String {
    text.chars().take(MAX_TEXT_CHARS).collect()
}

/// Where the presence file of `device` for the project at `project_path` lies,
/// once the two are found fit: a device id ([`NOT_A_DEVICE_TAG`]), a path with a
/// name to stand beside ([`NO_PLACE_TAG`]), and a place outside every project
/// kept as a folder ([`INSIDE_TAG`]).
fn presence_place(project_path: &str, device: &str) -> Result<PathBuf> {
    if !presence::is_device_id(device) {
        return Err(refused(
            NOT_A_DEVICE_TAG,
            device,
            format!(
                "'{device}' is not a device id: {} lower-case hexadecimal digits",
                presence::DEVICE_LEN
            ),
        ));
    }
    if project_path.is_empty() {
        return Err(refused_alone(
            NO_PLACE_TAG,
            "no project was given to write a presence file beside",
        ));
    }
    let place = presence::path_for(Path::new(project_path), device).ok_or_else(|| {
        refused_alone(
            NO_PLACE_TAG,
            &format!("'{project_path}' names nothing a presence file can stand beside"),
        )
    })?;
    if let Some(folder) = place.parent().and_then(enclosing_project) {
        return Err(refused(
            INSIDE_TAG,
            project_path,
            format!(
                "a presence file for '{project_path}' would stand inside the project kept as the folder '{}'",
                folder.display()
            ),
        ));
    }
    Ok(place)
}

/// The project kept as a folder that `dir` is, or lies in: the nearest folder,
/// `dir` or above, with a `project.skrib` entry in it. Told by the entry being
/// there, from its metadata: nothing is opened, so this never waits on a file
/// a provider holds back.
fn enclosing_project(dir: &Path) -> Option<PathBuf> {
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let dir = std::path::absolute(dir).ok()?;
    dir.ancestors()
        .find(|at| std::fs::symlink_metadata(at.join(MANIFEST_NAME)).is_ok())
        .map(Path::to_path_buf)
}

/// Write, or refresh, this program's presence file for the project at
/// `dto.project_path` (see the module docs), dated now.
pub fn write_presence(dto: &WritePresenceFileDto) -> Result<PresenceFileWrittenDto> {
    write_presence_at(
        dto,
        &chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    )
}

/// [`write_presence`], dated `now` (RFC 3339). For tests, which cannot wait for
/// the clock to move.
#[doc(hidden)]
pub fn write_presence_at(dto: &WritePresenceFileDto, now: &str) -> Result<PresenceFileWrittenDto> {
    let path = presence_place(&dto.project_path, &dto.device)?;
    let project = Path::new(&dto.project_path);
    let host = bounded(&dto.host);
    let session = bounded(&dto.session);
    let label = match bounded(dto.label.trim()) {
        label if label.is_empty() => host.clone(),
        label => label,
    };
    // A refresh in the session that opened the project keeps when it was
    // opened; another session, or no file of its own, starts it now.
    let opened_at = presence::read(&path)
        .filter(|there| {
            presence::is_own(there, &dto.device, &host)
                && there.session == session
                && !there.opened_at.is_empty()
        })
        .map(|there| there.opened_at)
        .unwrap_or_else(|| now.to_string());
    let own = Presence {
        v: presence::VERSION,
        device: dto.device.clone(),
        host,
        label,
        session,
        app: env!("CARGO_PKG_VERSION").to_string(),
        opened_at,
        seen_at: now.to_string(),
    };
    let written = presence::write_own(project, &own)
        .with_context(|| format!("writing the presence file '{}'", path.display()))?;
    Ok(PresenceFileWrittenDto {
        outcome: if written {
            PresenceWriteOutcome::Written
        } else {
            PresenceWriteOutcome::LeftAsItIs
        },
        presence_path: path.to_string_lossy().into_owned(),
    })
}

/// Remove this program's presence file for the project at `dto.project_path`,
/// only if it is the one it wrote in `dto.session` (see the module docs).
pub fn remove_presence(dto: &RemovePresenceFileDto) -> Result<PresenceFileRemovedDto> {
    let path = presence_place(&dto.project_path, &dto.device)?;
    let presence_path = path.to_string_lossy().into_owned();
    let outcome = |outcome| PresenceFileRemovedDto {
        outcome,
        presence_path: presence_path.clone(),
    };
    if std::fs::symlink_metadata(&path).is_err() {
        return Ok(outcome(PresenceRemoveOutcome::NothingThere));
    }
    // One look decides, and the outcome is that decision's: what
    // `presence::remove_own` does, said here since it does not say which way
    // it went.
    let own = presence::read(&path).is_some_and(|there| {
        presence::is_own(&there, &dto.device, &bounded(&dto.host))
            && there.session == bounded(&dto.session)
    });
    if !own {
        return Ok(outcome(PresenceRemoveOutcome::LeftAsItIs));
    }
    presence::remove(Path::new(&dto.project_path), &dto.device)
        .with_context(|| format!("removing the presence file '{}'", path.display()))?;
    Ok(outcome(PresenceRemoveOutcome::Removed))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The digest is of the files' paths and bytes, in one order whatever order
    /// the disk lists them in; a folder adds nothing by itself. The bytes hashed
    /// are the layout `folder_digest` documents, rebuilt here from the files'
    /// bytes alone.
    #[test]
    fn a_folder_s_digest_is_of_its_files_paths_and_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        for root in [&a, &b] {
            std::fs::create_dir_all(root.join("texts")).unwrap();
        }
        std::fs::write(a.join("project.skrib"), b"m").unwrap();
        std::fs::write(a.join("texts").join("one.djot"), b"one").unwrap();
        // The same files, written in the other order.
        std::fs::write(b.join("texts").join("one.djot"), b"one").unwrap();
        std::fs::write(b.join("project.skrib"), b"m").unwrap();
        let digest = folder_digest(&a).unwrap().unwrap();
        assert_eq!(folder_digest(&b).unwrap().unwrap(), digest);
        assert_eq!(digest.len(), 64);

        std::fs::create_dir_all(b.join("empty")).unwrap();
        assert_eq!(folder_digest(&b).unwrap().unwrap(), digest);

        // A file moved keeps its bytes and changes the digest.
        std::fs::rename(b.join("texts").join("one.djot"), b.join("one.djot")).unwrap();
        assert_ne!(folder_digest(&b).unwrap().unwrap(), digest);

        let mut hasher = blake3::Hasher::new();
        hasher.update(b"skribisto staged folder v1\n");
        for (name, bytes) in [
            (&b"project.skrib"[..], &b"m"[..]),
            (&b"texts/one.djot"[..], &b"one"[..]),
        ] {
            hasher.update(&(name.len() as u64).to_le_bytes());
            hasher.update(name);
            hasher.update(&(bytes.len() as u64).to_le_bytes());
            let hex = blake3::hash(bytes).to_hex();
            assert_eq!(hex.len(), 64, "the digest in lower-case hex");
            hasher.update(hex.as_bytes());
        }
        assert_eq!(hasher.finalize().to_hex().to_string(), digest);
    }

    /// A folder's reasons for not being whole come down to one condition, what
    /// is not here before a save under way, and that before the rest.
    #[test]
    fn the_reasons_a_folder_is_not_whole_come_down_to_one_condition() {
        let marks = Reason::SyncMarks {
            count: 1,
            names: vec!["a (conflicted copy 2026-12-07).djot".into()],
        };
        assert_eq!(
            condition_of(std::slice::from_ref(&marks)),
            StagedCopyCondition::FolderNotWhole
        );
        assert_eq!(
            condition_of(&[
                marks.clone(),
                Reason::SavingElsewhere {
                    label: "the laptop".into()
                }
            ]),
            StagedCopyCondition::SaveInProgress
        );
        assert_eq!(
            condition_of(&[Reason::InterruptedHere]),
            StagedCopyCondition::SaveInProgress
        );
        assert_eq!(
            condition_of(&[
                Reason::InterruptedHere,
                Reason::NotDownloaded { count: 2 },
                marks
            ]),
            StagedCopyCondition::NotDownloaded
        );
    }

    #[test]
    fn a_text_is_kept_to_its_first_characters_at_a_character_boundary() {
        let long = "é".repeat(MAX_TEXT_CHARS + 10);
        let kept = bounded(&long);
        assert_eq!(kept.chars().count(), MAX_TEXT_CHARS);
        assert!(long.starts_with(&kept));
        assert_eq!(bounded("Atelier"), "Atelier");
    }
}
