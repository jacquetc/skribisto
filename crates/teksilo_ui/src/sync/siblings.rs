// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The other versions of a project a sync service left beside it, and the file
//! a project that vanished from its path may have been renamed to.
//!
//! When two computers save the same file, a sync service keeps both: one under
//! the project's name and one under a decorated name ("Novel (conflicted copy
//! 2026-12-07 140200).skrib"). Nothing tells the writer, and the decorated file
//! holds work they believe is in the project.
//!
//! A file is "another version" only when **both** hold:
//!
//! - its name bears a sync mark that cannot be mistaken for a name a writer
//!   chose (`SyncScheme::is_unmistakable`), and the name it decorates is the
//!   project's own;
//! - its manifest holds the project's `unique_id`.
//!
//! The id alone is not enough: a Save As, a copy sent to an editor and a backup
//! all keep it, and none of them is a conflict. The name alone is not enough
//! either: a writer may keep "Novel (2024-01-01 draft).skrib" on purpose.
//!
//! Single files only: a sync service makes its copies file by file, so a folder
//! project gets them *inside* itself, which is the business of the folder's own
//! check.
//!
//! Not a view-model: pure functions over a folder, run off the UI thread.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use skrib_format::disk_state::{self, DiskState};
use skrib_format::sync_names;

/// Another version of the project, kept beside it by a sync service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sibling {
    pub path: PathBuf,
    /// Its file name, as shown.
    pub name: String,
    /// The blake3 of its content: what a dismissal is remembered by, and what
    /// "move it to my backups" checks before removing anything.
    pub digest: String,
    /// When it was last written, by the file's own date.
    pub modified: Option<SystemTime>,
}

/// The project's own file name, when `project` is a single-file project whose
/// siblings can be looked at.
fn own_name(project: &Path) -> Option<(&Path, &str)> {
    let dir = project.parent()?;
    let name = project.file_name()?.to_str()?;
    Some((dir, name))
}

/// The id the project file at `path` states, read from its manifest alone.
/// `None` for anything that is not a readable project.
fn unique_id_of(path: &Path) -> Option<String> {
    let manifest = skrib_format::peek_manifest(path.to_str()?).ok()?;
    Some(manifest.work.unique_id)
}

/// The other versions of `project` (whose id is `unique_id`) lying beside it,
/// sorted by name.
///
/// A file still arriving, one that is not on this computer, and one that cannot
/// be read are not listed: there is nothing to open yet, and the next look
/// finds them when they are whole.
pub fn find(project: &Path, unique_id: &str) -> Vec<Sibling> {
    let Some((dir, own)) = own_name(project) else {
        return Vec::new();
    };
    if unique_id.is_empty() {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<Sibling> = entries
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
            let DiskState::File { digest, .. } = disk_state::probe(&path).ok()? else {
                return None;
            };
            if unique_id_of(&path).as_deref() != Some(unique_id) {
                return None;
            }
            let modified = entry.metadata().ok().and_then(|md| md.modified().ok());
            Some(Sibling {
                path,
                name,
                digest,
                modified,
            })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// The file `project` may have been renamed to: it is gone from its path, and
/// exactly one project file with its id lies in the same folder.
///
/// Exactly one: with two there is no saying which, and a wrong guess opens the
/// wrong book. A sync copy counts like any other file: when the other computer
/// renamed the project and a copy of it is all that is here, that is still
/// where the text is.
pub fn renamed_candidate(project: &Path, unique_id: &str) -> Option<PathBuf> {
    let (dir, own) = own_name(project)?;
    if unique_id.is_empty() || project.exists() {
        return None;
    }
    let mut candidates = std::fs::read_dir(dir).ok()?.flatten().filter_map(|entry| {
        let name = entry.file_name().to_str()?.to_string();
        if name == own || !name.to_lowercase().ends_with(".skrib") {
            return None;
        }
        let path = entry.path();
        if !path.is_file() || unique_id_of(&path).as_deref() != Some(unique_id) {
            return None;
        }
        Some(path)
    });
    let first = candidates.next()?;
    candidates.next().is_none().then_some(first)
}

#[cfg(all(test, not(feature = "mocks")))]
mod tests {
    use super::*;
    use crate::test_support::RealProject;

    const MARKED: &str = "Novel (conflicted copy 2026-12-07 140200).skrib";

    /// A saved project named `Novel.skrib` in a folder of its own, and its id.
    fn novel() -> (RealProject, PathBuf, String) {
        let project = RealProject::empty_novel();
        project.save();
        let path = project.path.clone();
        let id = unique_id_of(&path).expect("a saved project states its id");
        (project, path, id)
    }

    #[test]
    fn a_marked_copy_with_the_same_id_is_another_version() {
        let (_project, path, id) = novel();
        let copy = path.with_file_name(MARKED);
        std::fs::copy(&path, &copy).unwrap();

        let found = find(&path, &id);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].name, MARKED);
        assert_eq!(found[0].path, copy);
        assert_eq!(
            Some(found[0].digest.as_str()),
            disk_state::probe(&copy).unwrap().digest()
        );
    }

    #[test]
    fn the_id_alone_is_not_enough() {
        // A Save As, a copy for an editor: same id, a name the writer chose.
        let (_project, path, id) = novel();
        std::fs::copy(&path, path.with_file_name("Novel for Anna.skrib")).unwrap();
        std::fs::copy(&path, path.with_file_name("Novel (2).skrib")).unwrap();
        assert_eq!(find(&path, &id), Vec::new());
    }

    #[test]
    fn the_name_alone_is_not_enough() {
        // A marked name over another project, and over something that is no
        // project at all.
        let (_project, path, id) = novel();
        let other = RealProject::empty_novel();
        other.save();
        std::fs::copy(&other.path, path.with_file_name(MARKED)).unwrap();
        std::fs::write(
            path.with_file_name("Novel (conflicted copy 2026-12-08 090000).skrib"),
            b"still arriving",
        )
        .unwrap();
        assert_eq!(find(&path, &id), Vec::new());
    }

    #[test]
    fn a_copy_of_another_file_s_name_is_not_this_project_s() {
        let (_project, path, id) = novel();
        std::fs::copy(
            &path,
            path.with_file_name("Draft (conflicted copy 2026-12-07 140200).skrib"),
        )
        .unwrap();
        assert_eq!(find(&path, &id), Vec::new());
    }

    #[test]
    fn a_project_gone_from_its_path_may_have_one_new_name() {
        let (_project, path, id) = novel();
        assert_eq!(
            renamed_candidate(&path, &id),
            None,
            "a project still at its path was not renamed"
        );
        let renamed = path.with_file_name("Novel, second draft.skrib");
        std::fs::rename(&path, &renamed).unwrap();
        assert_eq!(renamed_candidate(&path, &id), Some(renamed.clone()));

        // A second file with the id: no saying which.
        std::fs::copy(&renamed, path.with_file_name("Another.skrib")).unwrap();
        assert_eq!(renamed_candidate(&path, &id), None);
    }
}
