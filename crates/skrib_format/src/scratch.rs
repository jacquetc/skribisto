// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Where a zip read extracts and a zip write stages.
//!
//! Both used to go to the system's temporary folder, which on many Linux systems
//! is a RAM file system: a project with a few hundred megabytes of pictures and
//! attached files cost that much memory on every open and on every autosave.
//! The app points this at a folder under its own data directory instead
//! ([`set_root`](crate::scratch::set_root)), which is on a disk, and on the same
//! file system as the media directory, so a [`Blob`] moves between the two as a
//! hard link rather than a copy.
//!
//! A program that never calls [`set_root`](crate::scratch::set_root) (a test, a
//! command-line tool) keeps the system's temporary folder.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use tempfile::TempDir;

/// Name prefix of every scratch folder, so the sweep removes only its own.
const PREFIX: &str = "skrib-scratch-";

/// How old a scratch folder must be before the sweep takes it for one a crash
/// left behind. Far longer than any read or write runs.
const STALE_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

static ROOT: OnceLock<PathBuf> = OnceLock::new();

/// Put every scratch folder under `dir` from now on, and remove the ones a crash
/// left there.
///
/// Set once per process: a second call keeps the first folder, since folders
/// already handed out live under it.
pub fn set_root(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    if ROOT.set(dir.to_path_buf()).is_ok() {
        sweep(dir);
    }
    Ok(())
}

/// This computer's scratch folder failed: it could not be made, or what is
/// unpacked into it could not be written there (a full disk or quota, a folder
/// whose write permission went). A failure of the place reads and writes work in,
/// not of the project read or written. Found in an error's chain with
/// `chain().any(|c| c.is::<ScratchFailed>())`, so a caller can tell a project that
/// does not read from a folder that cannot be written.
///
/// Only a failure whose cause is that folder is said so: one that reading the
/// project's own bytes met (a truncated or damaged archive, a refused entry, two
/// entries that collide) is the project's.
#[derive(Debug)]
pub struct ScratchFailed {
    /// What was being done.
    pub step: ScratchStep,
    /// Where: the folder scratch folders are made in, for [`ScratchStep::Make`];
    /// the folder or file inside a scratch folder otherwise.
    pub path: PathBuf,
    pub source: io::Error,
}

/// The step of [`ScratchFailed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScratchStep {
    /// Making the scratch folder itself.
    Make,
    /// Making a folder inside it.
    Folder,
    /// Creating a file inside it.
    File,
    /// Writing a file inside it.
    Write,
}

impl std::fmt::Display for ScratchFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = self.path.display();
        match self.step {
            ScratchStep::Make => write!(f, "making a scratch folder in '{path}'"),
            ScratchStep::Folder => write!(f, "making the folder '{path}' in a scratch folder"),
            ScratchStep::File => write!(f, "creating the file '{path}' in a scratch folder"),
            ScratchStep::Write => write!(f, "writing the file '{path}' in a scratch folder"),
        }
    }
}

impl std::error::Error for ScratchFailed {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// The folder scratch folders are made in.
pub fn root() -> PathBuf {
    ROOT.get().cloned().unwrap_or_else(std::env::temp_dir)
}

/// [`tempdir`], its failure said as [`ScratchFailed`].
pub fn tempdir_or_scratch_failed() -> Result<TempDir, ScratchFailed> {
    tempdir().map_err(|source| ScratchFailed {
        step: ScratchStep::Make,
        path: root(),
        source,
    })
}

/// A fresh scratch folder, removed when the returned handle is dropped.
pub fn tempdir() -> io::Result<TempDir> {
    let builder = {
        let mut b = tempfile::Builder::new();
        b.prefix(PREFIX);
        b
    };
    match ROOT.get() {
        Some(root) => builder.tempdir_in(root),
        None => builder.tempdir(),
    }
}

/// Remove the scratch folders under `dir` older than [`STALE_AFTER`]. Best effort:
/// a folder that cannot be removed now is tried again on the next start.
fn sweep(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with(PREFIX) {
            continue;
        }
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > STALE_AFTER);
        if old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// For tests (feature `test-scratch-faults`): a failure of the scratch folder made
/// on purpose, for the reads of archives in one folder (`fault_reads_in`). Without
/// the feature none is ever made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// The scratch folder, once made, loses its write permission (Unix): what is
    /// unpacked into it cannot be made there, as the system says.
    LockAfterMake,
    /// Every write into the scratch folder past this many bytes of the read fails
    /// as a full disk does.
    FailWritesAfter(u64),
}

#[cfg(any(test, feature = "test-scratch-faults"))]
fn faults() -> &'static std::sync::Mutex<Vec<(PathBuf, Fault)>> {
    static FAULTS: OnceLock<std::sync::Mutex<Vec<(PathBuf, Fault)>>> = OnceLock::new();
    FAULTS.get_or_init(Default::default)
}

/// For tests: make `fault` happen to every read of an archive in `folder` (or
/// below it), in this process, until the guard returned is dropped. Keyed by the
/// folder, so tests reading other archives at the same time are untouched.
#[cfg(any(test, feature = "test-scratch-faults"))]
pub fn fault_reads_in(folder: &Path, fault: Fault) -> Faulted {
    let folder = folder.to_path_buf();
    faults()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .push((folder.clone(), fault));
    Faulted { folder }
}

/// A fault in place while this lives ([`fault_reads_in`]).
#[cfg(any(test, feature = "test-scratch-faults"))]
#[must_use = "the fault is made only while the guard lives"]
pub struct Faulted {
    folder: PathBuf,
}

#[cfg(any(test, feature = "test-scratch-faults"))]
impl Drop for Faulted {
    fn drop(&mut self) {
        faults()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|(f, _)| f != &self.folder);
    }
}

/// For tests (feature `test-scratch-faults`): after how many bytes a copy of `source`
/// written into a scratch folder fails as a full disk does, when a
/// [`Fault::FailWritesAfter`] was made for a folder holding it ([`fault_reads_in`]).
/// Always `None` without the feature: a caller copying into a scratch folder asks
/// this, and no fault is ever made outside the tests.
pub fn copy_writes_fail_after(source: &Path) -> Option<u64> {
    #[cfg(any(test, feature = "test-scratch-faults"))]
    {
        faults()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .find(|(folder, _)| source.starts_with(folder))
            .and_then(|(_, fault)| match fault {
                Fault::FailWritesAfter(n) => Some(*n),
                Fault::LockAfterMake => None,
            })
    }
    #[cfg(not(any(test, feature = "test-scratch-faults")))]
    {
        let _ = source;
        None
    }
}

/// The fault for a read of the archive at `archive`, unpacked into the scratch
/// folder `dir` just made: [`Fault::LockAfterMake`] is made here.
#[cfg(any(test, feature = "test-scratch-faults"))]
pub(crate) fn fault_for(archive: &Path, dir: &Path) -> Option<Fault> {
    let fault = faults()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .find(|(folder, _)| archive.starts_with(folder))
        .map(|(_, fault)| *fault)?;
    #[cfg(unix)]
    if fault == Fault::LockAfterMake {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o500))
            .expect("a test's fault: locking the scratch folder");
    }
    #[cfg(not(unix))]
    let _ = dir;
    Some(fault)
}
