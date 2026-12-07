// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What this installation remembers about sync copies: the ones the writer
//! chose to leave where they are, and the files this installation itself wrote.
//!
//! Both are kept in one small file in the data directory (`sync/copies.json`),
//! never beside a project, where a sync service would carry one computer's
//! answers to the other.
//!
//! - A copy the writer **left** is remembered by its path and its content. A
//!   file that later appears under the same name with other content is another
//!   copy, and is announced.
//! - The content of every project file this installation **wrote** is
//!   remembered (the newest [`WRITTEN_KEPT`]). Nextcloud keeps the *local*
//!   version as the conflict copy, so a copy whose content is in that list is
//!   this computer's own version, and the banner says so.
//!
//! - A project folder the writer chose **never to check** (one kept under
//!   version control, which changes files on its own) is remembered by its
//!   path. See [`super::trusted`].
//!
//! Not a view-model: a file, read and written whole.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The file's name, in `sync::device::sync_dir`.
const FILE: &str = "copies.json";
/// How many written contents are remembered. A conflict copy is made of the
/// version on disk when the other one arrives, so it is always among the last
/// few saves; the margin is for several projects saved in turn.
const WRITTEN_KEPT: usize = 400;
/// How many left copies are remembered.
const LEFT_KEPT: usize = 400;
/// How many folders never to check are remembered.
const TRUSTED_KEPT: usize = 400;

/// A copy the writer chose to leave where it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Left {
    pub path: String,
    pub digest: String,
}

/// The whole file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Copies {
    #[serde(default)]
    pub left: Vec<Left>,
    /// The blake3 of project files this installation wrote, oldest first.
    #[serde(default)]
    pub written: Vec<String>,
    /// Project folders opened for writing whatever state they are in.
    #[serde(default)]
    pub trusted: Vec<String>,
}

/// The one spelling a never-checked folder is remembered and looked up by.
fn trusted_key(root: &Path) -> String {
    frontend::work_management::disk_baseline::key(root)
        .to_string_lossy()
        .into_owned()
}

impl Copies {
    /// Whether the writer left the copy at `path` holding `digest`.
    pub fn is_left(&self, path: &Path, digest: &str) -> bool {
        let path = path.to_string_lossy();
        self.left
            .iter()
            .any(|l| l.path == path && l.digest == digest)
    }

    /// Whether this installation wrote a project file holding `digest`.
    pub fn wrote(&self, digest: &str) -> bool {
        self.written.iter().any(|d| d == digest)
    }

    /// Remember that the copy at `path` holding `digest` is left where it is.
    /// Returns whether anything changed.
    pub fn leave(&mut self, path: &Path, digest: &str) -> bool {
        if self.is_left(path, digest) {
            return false;
        }
        let path = path.to_string_lossy().into_owned();
        // One answer per path: an older content under the same name is gone.
        self.left.retain(|l| l.path != path);
        self.left.push(Left {
            path,
            digest: digest.to_string(),
        });
        trim(&mut self.left, LEFT_KEPT);
        true
    }

    /// Remember that this installation wrote a project file holding `digest`.
    /// Returns whether anything changed.
    pub fn note_written(&mut self, digest: &str) -> bool {
        if self.written.last().is_some_and(|d| d == digest) {
            return false;
        }
        self.written.retain(|d| d != digest);
        self.written.push(digest.to_string());
        trim(&mut self.written, WRITTEN_KEPT);
        true
    }

    /// Whether the project folder at `root` is never checked.
    ///
    /// Compared as one place: the folder holding it resolved through its
    /// links, the way a decision waiting for an open is keyed
    /// (`disk_baseline::key`), so that the same folder reached by a link or
    /// by another spelling of its parents is the same folder.
    pub fn is_trusted(&self, root: &Path) -> bool {
        let key = trusted_key(root);
        self.trusted.contains(&key)
    }

    /// Remember that the project folder at `root` is never checked. Returns
    /// whether anything changed.
    pub fn trust(&mut self, root: &Path) -> bool {
        if self.is_trusted(root) {
            return false;
        }
        self.trusted.push(trusted_key(root));
        trim(&mut self.trusted, TRUSTED_KEPT);
        true
    }

    /// Check every folder again. Returns whether anything changed.
    pub fn forget_trusted(&mut self) -> bool {
        let had = !self.trusted.is_empty();
        self.trusted.clear();
        had
    }

    /// [`Self::note_written`] for each of `digests`, in order. Returns whether
    /// anything changed.
    pub fn note_all_written(&mut self, digests: &[String]) -> bool {
        let mut changed = false;
        for digest in digests {
            // Every one is noted: not `any`, which stops at the first.
            changed |= self.note_written(digest);
        }
        changed
    }
}

fn trim<T>(list: &mut Vec<T>, keep: usize) {
    if list.len() > keep {
        list.drain(..list.len() - keep);
    }
}

fn file_in(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// Read what `dir` holds. Nothing there, or something unreadable, is an empty
/// memory: the worst it costs is a banner shown a second time.
pub fn load_in(dir: &Path) -> Copies {
    std::fs::read(file_in(dir))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Write `copies` into `dir`, whole, through a temporary file.
pub fn store_in(dir: &Path, copies: &Copies) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let bytes = serde_json::to_vec_pretty(copies).map_err(std::io::Error::other)?;
    let tmp = dir.join(format!("{FILE}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, file_in(dir)).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Read, change, and write back when `change` says something changed. A failure
/// to write is not reported: this is a memory of answers, not the writer's work.
pub fn update_in(dir: &Path, change: impl FnOnce(&mut Copies) -> bool) {
    let mut copies = load_in(dir);
    if change(&mut copies) {
        let _ = store_in(dir, &copies);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_left_copy_is_remembered_by_path_and_content() {
        let dir = tempfile::tempdir().unwrap();
        let copy = Path::new("/sync/Novel (conflicted copy).skrib");
        update_in(dir.path(), |c| c.leave(copy, "aa"));
        let copies = load_in(dir.path());
        assert!(copies.is_left(copy, "aa"));
        assert!(
            !copies.is_left(copy, "bb"),
            "other content under the same name is another copy"
        );
        assert!(!copies.is_left(Path::new("/sync/Other.skrib"), "aa"));
    }

    #[test]
    fn a_new_answer_for_a_path_replaces_the_old_one() {
        let mut copies = Copies::default();
        let copy = Path::new("/sync/a.skrib");
        assert!(copies.leave(copy, "aa"));
        assert!(!copies.leave(copy, "aa"), "nothing changed");
        assert!(copies.leave(copy, "bb"));
        assert_eq!(copies.left.len(), 1);
        assert!(copies.is_left(copy, "bb"));
    }

    #[test]
    fn written_contents_are_bounded_and_keep_the_newest() {
        let mut copies = Copies::default();
        for n in 0..WRITTEN_KEPT + 10 {
            assert!(copies.note_written(&format!("d{n}")));
        }
        assert_eq!(copies.written.len(), WRITTEN_KEPT);
        assert!(!copies.wrote("d0"));
        assert!(copies.wrote(&format!("d{}", WRITTEN_KEPT + 9)));
        // Written again: moved to the newest end, not counted twice.
        assert!(copies.note_written("d20"));
        assert_eq!(copies.written.len(), WRITTEN_KEPT);
        assert_eq!(copies.written.last().map(String::as_str), Some("d20"));
        assert!(!copies.note_written("d20"));
    }

    #[test]
    fn an_unreadable_file_is_an_empty_memory() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(file_in(dir.path()), b"{ not json").unwrap();
        assert_eq!(load_in(dir.path()), Copies::default());
    }
}
