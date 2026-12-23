// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The copies kept when a project changed on disk under an open session: the
//! version found there that the writer set aside to keep their own
//! (`<backups>/set-aside`), and the rescue copies of the writer's own version
//! taken while saving was stopped (`<backups>/rescue`).
//!
//! Neither is a backup: a version set aside is a raw copy of a file this build may
//! not even read, and a rescue copy is an ordinary project. What makes each what it
//! is, is **where it lies**, and the note beside it naming the project it is a copy
//! of (`work_management::disk_baseline::origin_sidecar`). So the Backups list finds
//! them by folder and note, and a window opened on one is a backup window: it does
//! not save, and offers Save As or putting the copy back as the project.
//!
//! Not a view-model: file listing and arithmetic on dates.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use frontend::work_management::disk_baseline;

/// What a kept copy is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeptKind {
    /// The version that was on disk when the writer kept their own.
    #[default]
    SetAside,
    /// The writer's own version, taken while saving was stopped.
    Rescue,
}

/// One kept copy of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptCopy {
    pub path: PathBuf,
    pub kind: KeptKind,
    /// When it was taken: the file's own time, which a raw copy and a rescue copy
    /// both get at the moment they are written.
    pub taken: SystemTime,
}

/// How long a version set aside is kept.
pub const SET_ASIDE_KEPT_FOR: Duration = Duration::from_secs(90 * 24 * 60 * 60);
/// How many versions set aside of one project are kept whatever their age.
pub const SET_ASIDE_KEPT_AT_LEAST: usize = 5;

/// The two folders kept copies lie in, with what a copy found there is.
pub fn folders() -> Vec<(PathBuf, KeptKind)> {
    [
        (crate::backup_paths::set_aside_dir(), KeptKind::SetAside),
        (crate::backup_paths::rescue_dir(), KeptKind::Rescue),
    ]
    .into_iter()
    .filter_map(|(dir, kind)| Some((dir?, kind)))
    .collect()
}

/// What `path` is if it lies directly in one of `folders`.
pub fn kind_in(path: &Path, folders: &[(PathBuf, KeptKind)]) -> Option<KeptKind> {
    let parent = path.parent()?;
    let here = parent
        .canonicalize()
        .unwrap_or_else(|_| parent.to_path_buf());
    folders.iter().find_map(|(dir, kind)| {
        let dir = dir.canonicalize().unwrap_or_else(|_| dir.clone());
        (dir == here).then_some(*kind)
    })
}

/// What `path` is if it is a kept copy of this installation's.
pub fn kind_of(path: &Path) -> Option<KeptKind> {
    kind_in(path, &folders())
}

/// The project `copy` is a copy of.
pub fn origin_of(copy: &Path) -> Option<String> {
    disk_baseline::read_origin(copy)
}

/// Whether two paths name one place, however each is spelt.
fn same_place(a: &Path, b: &Path) -> bool {
    disk_baseline::key(a) == disk_baseline::key(b)
}

/// The kept copies of the project at `project`, in `folders`, newest first.
///
/// A copy belongs to the project its note names. One with no note is nobody's and
/// is not listed: it stays on disk, in a folder the writer can open.
pub fn list(project: &Path, folders: &[(PathBuf, KeptKind)]) -> Vec<KeptCopy> {
    let mut copies: Vec<KeptCopy> = folders
        .iter()
        .flat_map(|(dir, kind)| {
            std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(move |entry| {
                    let path = entry.path();
                    if path
                        .extension()
                        .is_some_and(|e| e == "origin" || e == SEEN_EXTENSION)
                    {
                        return None;
                    }
                    // A version still being written, or one a stop left
                    // half written: never a kept copy (`disk_baseline::partial_of`).
                    if entry
                        .file_name()
                        .to_str()
                        .and_then(disk_baseline::partial_for)
                        .is_some()
                    {
                        return None;
                    }
                    let origin = origin_of(&path)?;
                    if !same_place(Path::new(&origin), project) {
                        return None;
                    }
                    let taken = entry.metadata().ok()?.modified().ok()?;
                    Some(KeptCopy {
                        path,
                        kind: *kind,
                        taken,
                    })
                })
        })
        .collect();
    copies.sort_by(|a, b| b.taken.cmp(&a.taken).then_with(|| b.path.cmp(&a.path)));
    copies
}

/// Remove a kept copy (a file, or the folder a folder project's history was kept
/// in) and its note.
pub fn remove(copy: &Path) -> std::io::Result<()> {
    let removed = if copy.is_dir() {
        std::fs::remove_dir_all(copy)
    } else {
        std::fs::remove_file(copy)
    };
    // The notes go with the copy, and are nothing without it.
    let _ = std::fs::remove_file(disk_baseline::origin_sidecar(copy));
    let _ = std::fs::remove_file(seen_sidecar(copy));
    removed
}

const SEEN_EXTENSION: &str = "seen";

/// The mark beside a rescue copy saying the writer need not be told of it again:
/// `<copy's name>.seen`. Beside it and not in the settings, so that it goes when
/// the copy goes and no list of paths has to be kept in step with a folder.
fn seen_sidecar(copy: &Path) -> PathBuf {
    let mut name = copy
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".");
    name.push(SEEN_EXTENSION);
    copy.with_file_name(name)
}

/// The newest rescue copy of the project at `project` the writer has not been
/// told of: changes made in a session that ended without saving them into the
/// project, because it had changed on disk.
pub fn unseen_rescue(project: &Path, folders: &[(PathBuf, KeptKind)]) -> Option<KeptCopy> {
    list(project, folders)
        .into_iter()
        .find(|c| c.kind == KeptKind::Rescue && !seen_sidecar(&c.path).exists())
}

/// The rescue copies of the project at `project` need not be announced: the
/// writer was told, or what they hold is in the project now. Best effort: a mark
/// that cannot be written means being told once more.
pub fn mark_rescues_seen(project: &Path, folders: &[(PathBuf, KeptKind)]) {
    for copy in list(project, folders) {
        if copy.kind == KeptKind::Rescue {
            let _ = std::fs::write(seen_sidecar(&copy.path), b"");
        }
    }
}

/// [`mark_rescues_seen`] for the copies taken since `since` only: those of the
/// session that is settling them. A copy an earlier session left, which the
/// writer has not answered about, is still theirs to be told of.
///
/// A copy's time is its file's, which some volumes keep to two seconds: one
/// dated that little before `since` is still taken for the session's own.
pub fn mark_rescues_seen_since(project: &Path, folders: &[(PathBuf, KeptKind)], since: SystemTime) {
    let since = since.checked_sub(Duration::from_secs(2)).unwrap_or(since);
    for copy in list(project, folders) {
        if copy.kind == KeptKind::Rescue && copy.taken >= since {
            let _ = std::fs::write(seen_sidecar(&copy.path), b"");
        }
    }
}

/// Which of `copies` (one project's versions set aside) have outlived their keep:
/// those older than [`SET_ASIDE_KEPT_FOR`] at `now`, the newest
/// [`SET_ASIDE_KEPT_AT_LEAST`] excepted whatever their age.
pub fn outlived(mut copies: Vec<KeptCopy>, now: SystemTime) -> Vec<PathBuf> {
    copies.sort_by_key(|c| std::cmp::Reverse(c.taken));
    copies
        .into_iter()
        .skip(SET_ASIDE_KEPT_AT_LEAST)
        .filter(|c| {
            now.duration_since(c.taken)
                .is_ok_and(|age| age > SET_ASIDE_KEPT_FOR)
        })
        .map(|c| c.path)
        .collect()
}

/// Remove the versions set aside of the project at `project` that have outlived
/// their keep. Run when another one is set aside. Best effort.
pub fn prune_set_aside(project: &Path, dir: &Path) {
    let copies = list(project, &[(dir.to_path_buf(), KeptKind::SetAside)]);
    for old in outlived(copies, SystemTime::now()) {
        let _ = remove(&old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keep(dir: &Path, name: &str, project: &Path, age: Duration) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, b"a version").unwrap();
        disk_baseline::write_origin(&path, project).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::now() - age)
            .unwrap();
        path
    }

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    #[test]
    fn a_project_lists_its_own_copies_newest_first_and_no_one_else_s() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("docs").join("Novel.skrib");
        let other = dir.path().join("elsewhere").join("Novel.skrib");
        let aside = dir.path().join("set-aside");
        let rescue = dir.path().join("rescue");
        let old = keep(&aside, "Novel (set aside a).skrib", &project, 3 * DAY);
        let new = keep(&rescue, "Novel (rescued b) abc123.skrib", &project, DAY);
        keep(&aside, "Novel (set aside c).skrib", &other, DAY);
        // No note: nobody's.
        std::fs::write(aside.join("Novel (set aside d).skrib"), b"x").unwrap();

        let folders = [
            (aside.clone(), KeptKind::SetAside),
            (rescue.clone(), KeptKind::Rescue),
        ];
        let found = list(&project, &folders);
        assert_eq!(
            found
                .iter()
                .map(|c| (c.path.clone(), c.kind))
                .collect::<Vec<_>>(),
            vec![(new.clone(), KeptKind::Rescue), (old, KeptKind::SetAside)]
        );
        // A rescue copy is announced until it is marked, and the mark is no copy.
        assert_eq!(
            unseen_rescue(&project, &folders).map(|c| c.path),
            Some(new.clone())
        );
        mark_rescues_seen(&project, &folders);
        assert_eq!(unseen_rescue(&project, &folders), None);
        assert_eq!(list(&project, &folders).len(), 2);
        remove(&new).unwrap();
        assert!(!seen_sidecar(&new).exists());
        let new = keep(&rescue, "Novel (rescued b) abc123.skrib", &project, DAY);
        assert_eq!(kind_in(&new, &folders), Some(KeptKind::Rescue));
        assert_eq!(kind_in(&project, &folders), None);
        assert_eq!(origin_of(&new).as_deref(), project.to_str());
    }

    /// A version still being written under its hidden name, or one a stop left
    /// there, is never listed, whatever note lies beside it.
    #[test]
    fn a_version_not_yet_named_is_not_listed() {
        let d = tempfile::tempdir().unwrap();
        let aside = d.path().join("set-aside");
        std::fs::create_dir_all(&aside).unwrap();
        let project = d.path().join("Novel.skrib");
        let kept = keep(&aside, "Novel (set aside a).skrib", &project, DAY);
        let partial = disk_baseline::partial_of(&aside.join("Novel (set aside b).skrib"));
        std::fs::write(&partial, b"half").unwrap();
        disk_baseline::write_origin(&partial, &project).unwrap();
        let listed: Vec<PathBuf> = list(&project, &[(aside.clone(), KeptKind::SetAside)])
            .into_iter()
            .map(|c| c.path)
            .collect();
        assert_eq!(listed, vec![kept]);
    }

    #[test]
    fn a_version_set_aside_goes_only_when_old_and_beyond_the_last_five() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Novel.skrib");
        let aside = dir.path().join("set-aside");
        // Seven, all long past the keep: the five newest stay.
        let all: Vec<PathBuf> = (0..7)
            .map(|n| {
                keep(
                    &aside,
                    &format!("Novel (set aside {n}).skrib"),
                    &project,
                    (100 + n) * DAY,
                )
            })
            .collect();
        // And a recent one of another project is not counted among them.
        let other = keep(
            &aside,
            "Other.skrib",
            &dir.path().join("Other.skrib"),
            200 * DAY,
        );

        prune_set_aside(&project, &aside);

        for kept in &all[..5] {
            assert!(kept.exists(), "{}", kept.display());
        }
        for gone in &all[5..] {
            assert!(!gone.exists(), "{}", gone.display());
            assert!(!disk_baseline::origin_sidecar(gone).exists());
        }
        assert!(other.exists());
    }

    #[test]
    fn a_recent_version_set_aside_stays_however_many_there_are() {
        let copies: Vec<KeptCopy> = (0..9)
            .map(|n| KeptCopy {
                path: PathBuf::from(format!("{n}")),
                kind: KeptKind::SetAside,
                taken: SystemTime::now() - n * DAY,
            })
            .collect();
        assert!(outlived(copies, SystemTime::now()).is_empty());
    }

    /// A project folder kept aside holds what the writer's tools left in it
    /// (a link to a file elsewhere, a version-control folder). Removing the
    /// kept folder once it has outlived its keep removes it and nothing it
    /// points to; a folder kept beside the project, which names no project,
    /// is never removed.
    #[test]
    fn pruning_a_kept_folder_removes_nothing_outside_it() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("docs").join("Novel");
        let aside = dir.path().join("set-aside");
        let outside = dir.path().join("docs").join("only-copy.txt");
        std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
        std::fs::write(&outside, "the writer's only copy").unwrap();
        let mut kept = Vec::new();
        for n in 0..6 {
            let folder = aside.join(format!("Novel (set aside {n})"));
            std::fs::create_dir_all(folder.join(".git")).unwrap();
            std::fs::write(folder.join(".git").join("HEAD"), "ref").unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(&outside, folder.join("linked.txt")).unwrap();
            disk_baseline::write_origin(&folder, &project).unwrap();
            let when = SystemTime::now() - (200 + n) * DAY;
            let mut options = std::fs::OpenOptions::new();
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                // FILE_FLAG_BACKUP_SEMANTICS: Windows opens no folder without it.
                options.write(true).custom_flags(0x0200_0000);
            }
            #[cfg(not(windows))]
            options.read(true);
            options.open(&folder).unwrap().set_modified(when).unwrap();
            kept.push(folder);
        }
        // Kept beside the project when it could not go where versions are
        // kept: no note, nobody's to prune.
        let beside = dir.path().join("docs").join("Novel (set aside 9)");
        std::fs::create_dir_all(&beside).unwrap();

        prune_set_aside(&project, &aside);

        assert!(!kept[5].exists(), "the oldest has outlived its keep");
        assert!(kept[..5].iter().all(|k| k.exists()));
        assert_eq!(
            std::fs::read_to_string(&outside).unwrap(),
            "the writer's only copy"
        );
        assert!(beside.exists());
    }
}
