// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Dispatch a write to the right physical shape.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use std::fs::File;
use std::io;
use std::path::Path;
use tempfile::NamedTempFile;

use super::bundle::WorkBundle;
use super::shape::{SkribShape, folder_root};
use super::{folder_io, zip_io};

/// Write `bundle` to `path` in `shape`, atomically. The legacy SQLite shape is
/// never written (it is read-only legacy input).
pub fn write_bundle(path: &str, shape: SkribShape, bundle: &WorkBundle) -> Result<()> {
    write_bundle_checked(path, shape, bundle, &mut || Ok(())).map(|_| ())
}

/// What a write left on disk.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Written {
    /// The blake3, in hex, of the file a single-file write put in place. `None`
    /// for a folder, which is many files.
    pub digest: Option<String>,
}

/// [`write_bundle`], asking `before_replace` at the last moment a write can still
/// be called off.
///
/// For a single file that moment is after the new file is fully written and
/// synced beside the target and immediately before it is renamed over it: an
/// error from `before_replace` leaves the target exactly as it was and removes
/// the new file. That is where a save checks that the project on disk is still
/// the one it means to replace (see [`crate::disk_state`]); what is left between
/// the check and the replacement is one rename.
///
/// For a folder it is before the first file is written, which is as late as a
/// write of many files can be called off whole.
pub fn write_bundle_checked(
    path: &str,
    shape: SkribShape,
    bundle: &WorkBundle,
    before_replace: &mut dyn FnMut() -> Result<()>,
) -> Result<Written> {
    write_bundle_guarded(path, shape, bundle, before_replace, None)
}

/// [`write_bundle_checked`], with what a session knows of the project folder it
/// writes into (`folder`, for the folder shape): the write is then
/// [`crate::write_folder_checked`], which compares the whole folder first and
/// every file again before it replaces or removes it, and seals the folder.
/// `folder.known` is moved to the folder as the write left it, whether it
/// finished or not.
pub fn write_bundle_guarded(
    path: &str,
    shape: SkribShape,
    bundle: &WorkBundle,
    before_replace: &mut dyn FnMut() -> Result<()>,
    folder: Option<&mut crate::FolderTerms>,
) -> Result<Written> {
    match shape {
        SkribShape::ExplodedFolder => {
            before_replace()?;
            match folder {
                Some(terms) => folder_io::write_folder_checked(&folder_root(path), bundle, terms)?,
                None => folder_io::write_folder(&folder_root(path), bundle)?,
            }
            Ok(Written { digest: None })
        }
        SkribShape::ZipFile => {
            let digest = zip_io::write_zip(Path::new(path), bundle, before_replace)?;
            Ok(Written {
                digest: Some(digest),
            })
        }
        SkribShape::LegacySqlite => {
            anyhow::bail!("the legacy SQLite format is read-only; save as a .skrib zip or folder")
        }
    }
}

/// A project kept as one file written at `path`, into a folder that is there: the
/// folder is never made, and one that is gone is an error ([`write_bundle_checked`]
/// makes it). For a copy written where a writer chose.
pub fn write_zip_in_existing_folder(
    path: &str,
    bundle: &WorkBundle,
    before_replace: &mut dyn FnMut() -> Result<()>,
) -> Result<Written> {
    let digest = zip_io::write_zip_in_existing_folder(Path::new(path), bundle, before_replace)?;
    Ok(Written {
        digest: Some(digest),
    })
}

/// How every temporary file this crate writes beside its target is named:
/// `.~skrib-XXXXXX.tmp`.
///
/// The name is chosen for where projects live, a folder a sync service watches. It
/// is hidden, so a writer does not see it flash by; it starts with `.~`, which
/// Nextcloud's and ownCloud's clients (`*.~*` in their exclude list, read in the
/// client 4.0) and Dropbox leave alone; and it ends in `.tmp`, which OneDrive does
/// not upload. A temporary file that is synced reaches the other computer as a file
/// of the project, then as its deletion, for nothing. Measured with Nextcloud's
/// client 4.0.6 on 2026-12-07: `.tmpAbC123` and `.blobAbC123`, the names used before,
/// were uploaded; `.~skrib-AbC123.tmp` was not.
pub(crate) const TEMP_PREFIX: &str = ".~skrib-";
/// See [`TEMP_PREFIX`].
pub(crate) const TEMP_SUFFIX: &str = ".tmp";

/// A new temporary file in `dir`, named as [`TEMP_PREFIX`] says. Always beside its
/// target: the rename that ends every write here cannot cross a file system.
pub fn temp_file_in(dir: &Path) -> io::Result<NamedTempFile> {
    tempfile::Builder::new()
        .prefix(TEMP_PREFIX)
        .suffix(TEMP_SUFFIX)
        .tempfile_in(dir)
}

/// Whether `name` is one this crate gives, or ever gave, a temporary file beside its
/// target: [`TEMP_PREFIX`], six letters or digits, [`TEMP_SUFFIX`]; and the four an
/// earlier build wrote, `.tmp`, `.blob`, `.storing` and `.replacing` followed by six
/// letters or digits. Nothing else is ever taken for a leftover, however it is named.
pub(crate) fn is_temp_name(name: &str) -> bool {
    is_current_temp_name(name)
        || [".tmp", ".blob", ".storing", ".replacing"]
            .iter()
            .any(|prefix| name.strip_prefix(prefix).is_some_and(is_six_alphanumerics))
}

/// Whether `name` is [`temp_file_in`]'s: the one shape no other program writes, and
/// so the only one removed from a folder that is not a project's own.
pub(crate) fn is_current_temp_name(name: &str) -> bool {
    name.strip_prefix(TEMP_PREFIX)
        .and_then(|rest| rest.strip_suffix(TEMP_SUFFIX))
        .is_some_and(is_six_alphanumerics)
}

fn is_six_alphanumerics(rest: &str) -> bool {
    rest.len() == 6 && rest.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// How long a temporary file must have been left alone before it is taken for a
/// crash's leftover. A write in progress keeps touching its file, and every write here
/// renames its file into place the moment it is done, so a file this old belongs to no
/// write still running, in this process or another.
pub(crate) const TEMP_LEFTOVER_AGE: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// Remove from `dir`, the folder a single-file project lives in, the temporary files
/// a save of ours cut short (a crash, a power cut) left there: names
/// [`is_current_temp_name`] accepts, on plain files not modified for
/// [`TEMP_LEFTOVER_AGE`]. The folder is the writer's, not the project's, so the names
/// of earlier builds are left alone there: `.tmpXXXXXX` is what any program built on
/// the same library writes.
///
/// Best effort: a leftover that cannot be removed now is met again by the next save.
pub(crate) fn sweep_beside_single_file(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        if !entry.file_name().to_str().is_some_and(is_current_temp_name) {
            continue;
        }
        // `DirEntry::metadata` does not follow a link, so a link is never a file here.
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let old_enough = meta
            .modified()
            .ok()
            .and_then(|touched| now.duration_since(touched).ok())
            .is_some_and(|age| age >= TEMP_LEFTOVER_AGE);
        if meta.is_file() && old_enough {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Persist a [`NamedTempFile`] over `target` **durably**: sync the temp file's
/// own contents (propagating any real failure, never swallowing one), close it,
/// atomically rename it over `target`, then sync the *parent directory* so the
/// rename entry itself survives a crash.
///
/// `tempfile::persist` gives atomicity only: its own docs say "neither the
/// file contents nor the containing directory are synchronized". Without this
/// a power cut can leave a valid-looking but empty/truncated backup on disk,
/// one that retention would happily count as a real, restorable backup.
///
/// The directory step comes after the file is already in place, so what it can
/// no longer do is report a failed save for a save that landed: see
/// [`sync_directory`].
pub(crate) fn persist_durably(tmp: NamedTempFile, target: &Path) -> Result<()> {
    if let Err(e) = sync_file(tmp.as_file()) {
        discard(tmp);
        anyhow::bail!("fsyncing temp file for {}: {e}", target.display());
    }
    persist_synced(tmp, target)
}

/// The second half of [`persist_durably`], for a caller that has synced the file's
/// contents itself and has something to do between that and the rename (the last
/// look at the target, in a checked save): rename, then sync the parent directory.
pub(crate) fn persist_synced(tmp: NamedTempFile, target: &Path) -> Result<()> {
    persist_synced_rechecked(tmp, target, &mut || Ok(()))
}

/// [`persist_synced`] for a write that was allowed only because of what the
/// target was a moment ago: `still_allowed` is asked again before every **retry**
/// of the rename.
///
/// The first attempt follows the caller's own last look directly. A retry does
/// not: it comes after a wait, on Windows, during which the very program that
/// held the target (a sync client, more often than not) may have put another
/// file in its place. Renaming over that one would replace a version nobody
/// looked at. An error from `still_allowed` ends the write with the target as it
/// is and the temporary file removed.
pub(crate) fn persist_synced_rechecked(
    tmp: NamedTempFile,
    target: &Path,
    still_allowed: &mut dyn FnMut() -> Result<()>,
) -> Result<()> {
    // Closed before the rename, not after it. macOS's WebDAV client holds a lock on a
    // file it has open, so renaming one fails: the server answers the MOVE with 424,
    // which reaches us as `EBUSY`. The contents are already synced, so nothing is lost.
    let (file, path) = tmp.into_parts();
    drop(file);
    match persist_retrying_while(path, target, passes_by_itself, still_allowed) {
        Ok(()) => {}
        Err(RetryEnd::Refused(e)) => {
            let reason = e.error.to_string();
            // Nothing a caller could do differently: it is about to report the failure.
            let _ = e.path.close();
            anyhow::bail!("persisting {}: {reason}", target.display());
        }
        // The caller's own refusal, passed on as it is: a stopped save is typed.
        Err(RetryEnd::CalledOff(path, why)) => {
            let _ = path.close();
            return Err(why);
        }
    }

    #[cfg(unix)]
    if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
        sync_directory(parent)?;
    }

    Ok(())
}

/// How long a rename is tried again while Windows answers that another program has
/// the target open.
const RENAME_RETRY_BUDGET: std::time::Duration = std::time::Duration::from_secs(2);
/// The pause between two tries of [`RENAME_RETRY_BUDGET`].
const RENAME_RETRY_STEP: std::time::Duration = std::time::Duration::from_millis(50);

/// Rename the temporary file at `path` over `target`, trying again for a short while
/// when the refusal is one that passes by itself.
///
/// On Windows a file another program has open without sharing deletion cannot be
/// replaced, and the programs that open a project the moment it changes are exactly
/// the ones a synced folder has: the sync client reading it to upload, an antivirus
/// scanning it, the search indexer. Each lets go within milliseconds. Without the
/// retry such a save fails, the writer is told the project could not be saved, and
/// the next autosave succeeds: an alarm with no cause, every few saves. Elsewhere a
/// rename over an open file succeeds, and nothing is retried.
pub(crate) fn persist_retrying(
    path: tempfile::TempPath,
    target: &Path,
) -> std::result::Result<(), tempfile::PathPersistError> {
    match persist_retrying_while(path, target, passes_by_itself, &mut || Ok(())) {
        Ok(()) => Ok(()),
        Err(RetryEnd::Refused(e)) => Err(e),
        // The check above never refuses.
        Err(RetryEnd::CalledOff(path, why)) => Err(tempfile::PathPersistError {
            error: io::Error::other(why.to_string()),
            path,
        }),
    }
}

/// How a rename that was tried again ended without renaming.
enum RetryEnd {
    /// The system refused it, for good or for longer than the budget.
    Refused(tempfile::PathPersistError),
    /// The caller called it off before a retry: the temporary file, and why.
    CalledOff(tempfile::TempPath, anyhow::Error),
}

fn persist_retrying_while(
    mut path: tempfile::TempPath,
    target: &Path,
    transient: impl Fn(&io::Error) -> bool,
    before_retry: &mut dyn FnMut() -> Result<()>,
) -> std::result::Result<(), RetryEnd> {
    let mut waited = std::time::Duration::ZERO;
    loop {
        match path.persist(target) {
            Ok(()) => return Ok(()),
            Err(e) if transient(&e.error) && waited < RENAME_RETRY_BUDGET => {
                std::thread::sleep(RENAME_RETRY_STEP);
                waited += RENAME_RETRY_STEP;
                path = e.path;
                if let Err(why) = before_retry() {
                    return Err(RetryEnd::CalledOff(path, why));
                }
            }
            Err(e) => return Err(RetryEnd::Refused(e)),
        }
    }
}

/// `ERROR_ACCESS_DENIED`, `ERROR_SHARING_VIOLATION` and `ERROR_LOCK_VIOLATION`: what
/// `MoveFileEx` answers while another handle on the target forbids its replacement.
/// The first is also the answer for a target that is read-only for good; that save
/// then fails two seconds later than it would have.
#[cfg(windows)]
fn passes_by_itself(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

/// Off Windows a rename over a file someone has open succeeds.
#[cfg(not(windows))]
fn passes_by_itself(_: &io::Error) -> bool {
    false
}

/// Remove a temp file that will not be used, closing it **first**.
///
/// Dropping a [`NamedTempFile`] removes the name while the file is still open,
/// and a network volume can refuse that: macOS's WebDAV client answers `EBUSY`,
/// so every failed save used to leave a `.tmpXXXXXX` beside the project.
pub(crate) fn discard(tmp: NamedTempFile) {
    let (file, path) = tmp.into_parts();
    drop(file);
    // Nothing a caller could do differently: it is already reporting the failure
    // that brought it here.
    let _ = path.close();
}

/// Sync `file` to its storage, as far as its file system can be asked to.
///
/// On Apple platforms [`File::sync_all`] is `fcntl(F_FULLFSYNC)` with no
/// fallback, and that is a request a file system has to implement: a WebDAV
/// mount answers `ENOTTY`, which made every save on one fail. Plain `fsync` is
/// the most such a volume offers, so it is what gets asked next, as SQLite does.
#[cfg(unix)]
pub(crate) fn sync_file(file: &File) -> io::Result<()> {
    sync_with_fallback(|| file.sync_all(), || plain_fsync(file))
}

/// There is only the one request to make off Unix.
#[cfg(not(unix))]
pub(crate) fn sync_file(file: &File) -> io::Result<()> {
    file.sync_all()
}

/// `full`, then `plain` only if the file system does not implement `full`. A
/// real failure (an I/O error, a full disk) is the answer and is never retried.
#[cfg(unix)]
fn sync_with_fallback(
    full: impl FnOnce() -> io::Result<()>,
    plain: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    match full() {
        Err(e) if sync_not_implemented(&e) => plain(),
        other => other,
    }
}

/// The answers meaning "this file system has no such request", as opposed to
/// "the request failed".
#[cfg(unix)]
fn sync_not_implemented(e: &io::Error) -> bool {
    // Not a `match`: `ENOTSUP` and `EOPNOTSUPP` are one value on Linux and two
    // on Apple platforms.
    e.raw_os_error().is_some_and(|code| {
        [
            libc::ENOTTY,
            libc::ENOTSUP,
            libc::EOPNOTSUPP,
            libc::ENOSYS,
            libc::EINVAL,
        ]
        .contains(&code)
    })
}

#[cfg(unix)]
fn plain_fsync(file: &File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: `file` is borrowed for the whole call, so the descriptor is open,
    // and `fsync` reads nothing but that integer.
    if unsafe { libc::fsync(file.as_raw_fd()) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Ask for the rename in `dir` to survive a crash. By now the file is in place,
/// so being unable to *ask* is no failure of the save: a folder macOS refuses
/// to open (a File Provider drive the writer denied) or a file system with no
/// directory sync (WebDAV, some network mounts) changes nothing for what was
/// written, and calling it failed would leave the project marked unsaved and the
/// writer unable to quit. A real failure of the sync is still reported.
///
/// Directory sync is a POSIX-only concept (Windows has no directory handle to
/// sync), so there the rename is atomic but not additionally journaled by us.
#[cfg(unix)]
pub(crate) fn sync_directory(dir: &Path) -> Result<()> {
    let Ok(handle) = File::open(dir) else {
        return Ok(());
    };
    match sync_file(&handle) {
        Err(e) if !sync_not_implemented(&e) => {
            anyhow::bail!("fsyncing directory {}: {e}", dir.display())
        }
        _ => Ok(()),
    }
}

/// Verify that the bundle at `path` really is a backup, and (unless
/// `expect_unique_id` is empty) that it backs up the project with that
/// `unique_id`.
///
/// A backup nobody has ever read back is a hypothesis, not a backup: this is
/// the cheap verify-after-write check a backup routine should run immediately
/// after writing, so a corrupt/truncated/wrongly-tagged file is caught the
/// moment it's produced rather than the moment someone needs it. It uses the
/// existing [`super::peek_manifest`] (reads only the manifest entry — no full
/// extract), so it stays cheap enough to run on every backup.
///
/// Errors, with a clear message, when: the manifest can't be read or parsed,
/// `kind != BundleKind::Backup`, or (when `expect_unique_id` is non-empty)
/// `work.unique_id != expect_unique_id`.
pub fn verify_backup_at(path: &str, expect_unique_id: &str) -> Result<()> {
    let manifest = super::peek_manifest(path)
        .with_context(|| format!("verifying backup at '{path}': manifest unreadable"))?;

    if manifest.kind != super::BundleKind::Backup {
        anyhow::bail!(
            "verifying backup at '{path}': expected kind Backup, found {:?}",
            manifest.kind
        );
    }

    if !expect_unique_id.is_empty() && manifest.work.unique_id != expect_unique_id {
        anyhow::bail!(
            "verifying backup at '{path}': unique_id mismatch (expected '{expect_unique_id}', found '{}')",
            manifest.work.unique_id
        );
    }

    Ok(())
}

/// Mark an *existing* bundle at `path` as a backup of `backup_of`, in place.
///
/// The restore flow's "safety copy" (the copy of the current project taken
/// before overwriting it with the restored one) is a raw byte copy of the
/// original file, so as written it still carries `kind: Regular` — meaning
/// retention never prunes it and the backups list never shows it: every
/// restore would otherwise leave a permanent, invisible orphan on disk.
///
/// This does a read-modify-write: [`super::read_bundle`] the bundle,
/// apply the same marking [`super::mark_as_backup`] uses, then
/// [`write_bundle`] it back in its original physical shape
/// ([`super::detect_shape`]). Restores are rare, so the cost of a full
/// read+rewrite (rather than a cheap manifest-only patch) is acceptable, and
/// it reuses the exact same marking logic as a freshly-taken backup instead of
/// duplicating it.
pub fn mark_existing_as_backup(path: &str, backup_of: &str, when: DateTime<Utc>) -> Result<()> {
    let shape = super::detect_shape(path)
        .with_context(|| format!("detecting shape of '{path}' to mark it as a backup"))?;
    let mut bundle = super::read_bundle(path)
        .with_context(|| format!("reading '{path}' to mark it as a backup"))?;
    super::mark_as_backup(&mut bundle, backup_of.to_string(), when);
    write_bundle(path, shape, &bundle)
        .with_context(|| format!("writing '{path}' back as a marked backup"))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::os::unix::fs::PermissionsExt;

    fn os(code: i32) -> io::Result<()> {
        Err(io::Error::from_raw_os_error(code))
    }

    #[test]
    fn a_file_system_without_the_full_sync_gets_a_plain_one() {
        for code in [
            libc::ENOTTY,
            libc::ENOTSUP,
            libc::EOPNOTSUPP,
            libc::ENOSYS,
            libc::EINVAL,
        ] {
            let plain = Cell::new(false);
            let got = sync_with_fallback(
                || os(code),
                || {
                    plain.set(true);
                    Ok(())
                },
            );
            assert!(got.is_ok(), "errno {code}: {got:?}");
            assert!(plain.get(), "errno {code} never reached the plain sync");
        }
    }

    #[test]
    fn a_real_sync_failure_is_never_retried_or_swallowed() {
        for code in [libc::EIO, libc::ENOSPC, libc::EDQUOT, libc::EROFS] {
            let got = sync_with_fallback(|| os(code), || panic!("errno {code} was retried"));
            assert_eq!(got.err().and_then(|e| e.raw_os_error()), Some(code));
        }
    }

    #[test]
    fn a_plain_sync_that_fails_is_the_answer() {
        let got = sync_with_fallback(|| os(libc::ENOTTY), || os(libc::EIO));
        assert_eq!(got.err().and_then(|e| e.raw_os_error()), Some(libc::EIO));
    }

    /// The File Provider case: the rename landed, then the folder cannot be
    /// opened for the directory sync. The save must be reported as what it was.
    #[test]
    fn a_save_that_landed_is_not_failed_by_a_folder_that_cannot_be_opened() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Novel.skrib");
        let mut tmp = NamedTempFile::new_in(dir.path()).unwrap();
        io::Write::write_all(&mut tmp, b"the edit").unwrap();

        // Write and enter, but not read: `open` on the folder is refused, while
        // the rename inside it still works. Running as root the folder opens,
        // and this then proves less but still holds.
        let set = |mode| {
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(mode)).unwrap()
        };
        set(0o300);
        let got = persist_durably(tmp, &target);
        set(0o700);

        assert!(got.is_ok(), "{got:?}");
        assert_eq!(std::fs::read(&target).unwrap(), b"the edit");
    }

    /// The Windows case, played with an error this platform can produce: a rename
    /// refused for a moment goes through once the cause is gone.
    #[test]
    fn a_rename_refused_for_a_moment_is_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("not yet");
        let target = folder.join("Novel.skrib");
        let mut tmp = temp_file_in(dir.path()).unwrap();
        io::Write::write_all(&mut tmp, b"the edit").unwrap();
        let (file, path) = tmp.into_parts();
        drop(file);

        let later = {
            let folder = folder.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(200));
                std::fs::create_dir(folder).unwrap();
            })
        };
        let mut asked = 0;
        let got = persist_retrying_while(
            path,
            &target,
            |e| e.kind() == io::ErrorKind::NotFound,
            &mut || {
                asked += 1;
                Ok(())
            },
        );
        later.join().unwrap();

        assert!(got.is_ok(), "the rename was given up");
        assert!(asked >= 1, "each retry is preceded by the caller's look");
        assert_eq!(std::fs::read(&target).unwrap(), b"the edit");
    }

    /// A refusal that is not of the passing kind is the answer at once, and one that
    /// never passes stops being retried.
    #[test]
    fn a_rename_refused_for_good_is_not_retried_for_ever() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("nowhere").join("Novel.skrib");
        let path = temp_file_in(dir.path()).unwrap().into_temp_path();

        let started = std::time::Instant::now();
        let Err(RetryEnd::Refused(err)) =
            persist_retrying_while(path, &target, |_| false, &mut || Ok(()))
        else {
            panic!("a rename into a folder that is not there cannot succeed");
        };
        assert!(started.elapsed() < RENAME_RETRY_STEP, "it waited");

        let started = std::time::Instant::now();
        let Err(RetryEnd::Refused(err)) =
            persist_retrying_while(err.path, &target, |_| true, &mut || Ok(()))
        else {
            panic!("a rename into a folder that is not there cannot succeed");
        };
        assert!(started.elapsed() >= RENAME_RETRY_BUDGET);
        assert!(started.elapsed() < RENAME_RETRY_BUDGET * 3);
        assert_eq!(err.error.kind(), io::ErrorKind::NotFound);
    }

    /// The wait before a retry is long enough for another program to change the
    /// target: the caller looks again, and its refusal ends the write with nothing
    /// renamed and no temporary file left.
    #[test]
    fn a_retry_the_caller_calls_off_renames_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("later");
        let target = folder.join("Novel.skrib");
        let mut tmp = temp_file_in(dir.path()).unwrap();
        io::Write::write_all(&mut tmp, b"the edit").unwrap();
        let (file, path) = tmp.into_parts();
        drop(file);
        let kept = path.to_path_buf();

        let Err(RetryEnd::CalledOff(path, why)) =
            persist_retrying_while(path, &target, |_| true, &mut || {
                // What a sync client does during the wait.
                std::fs::create_dir_all(&folder).unwrap();
                std::fs::write(&target, b"the other computer's").unwrap();
                anyhow::bail!("the target changed")
            })
        else {
            panic!("the caller's refusal must end the write");
        };
        assert_eq!(why.to_string(), "the target changed");
        assert_eq!(std::fs::read(&target).unwrap(), b"the other computer's");
        drop(path);
        assert!(!kept.exists(), "the temporary file is removed");
    }

    /// A save's own leftover beside a single-file project goes once it is old; a
    /// fresh one, and any other program's temporary file, stay.
    #[test]
    fn a_single_file_s_folder_loses_only_our_old_leftovers() {
        let dir = tempfile::tempdir().unwrap();
        let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let plant = |name: &str, old: bool| {
            let path = dir.path().join(name);
            std::fs::write(&path, b"half written").unwrap();
            if old {
                File::options()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_modified(hour_ago)
                    .unwrap();
            }
            path
        };
        let gone = plant(".~skrib-Ab12Cd.tmp", true);
        let kept = [
            plant(".~skrib-Fresh1.tmp", false),
            // Another program's: the name any user of the same library writes.
            plant(".tmpAb12Cd", true),
            plant(".~skrib-toolong1.tmp", true),
            plant(".~skrib-Ab12Cd.tmp.bak", true),
            plant("Novel.skrib", true),
        ];

        sweep_beside_single_file(dir.path());

        assert!(!gone.exists());
        for path in kept {
            assert!(path.exists(), "{} was removed", path.display());
        }
    }

    #[test]
    fn temporary_names_are_told_from_every_other() {
        let made = temp_file_in(std::env::temp_dir().as_path()).unwrap();
        let name = made
            .path()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(is_current_temp_name(&name), "{name}");
        assert!(is_temp_name(&name));
        for old in [
            ".tmpAb12Cd",
            ".blobAb12Cd",
            ".storingAb12Cd",
            ".replacingAb12Cd",
        ] {
            assert!(is_temp_name(old), "{old}");
            assert!(!is_current_temp_name(old), "{old}");
        }
        for other in [
            ".tmp",
            ".tmp-notes",
            ".~skrib-.tmp",
            "Novel.skrib",
            ".~lock.Novel.odt#",
        ] {
            assert!(!is_temp_name(other), "{other}");
        }
    }

    /// A failure must not leave the temp file beside the project.
    #[test]
    fn a_failed_persist_leaves_no_temp_file_behind() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("taken");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("keeps it non-empty"), b"x").unwrap();
        let tmp = NamedTempFile::new_in(dir.path()).unwrap();

        let err = persist_durably(tmp, &target).unwrap_err().to_string();

        assert!(err.contains("persisting"), "{err}");
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| Some(e.ok()?.file_name().to_str()?.to_string()))
            .collect();
        assert_eq!(left, ["taken"]);
    }
}
