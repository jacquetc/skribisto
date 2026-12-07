// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Project folders the writer chose never to check.
//!
//! A project kept as a folder is judged as it is opened: a save still arriving
//! from another computer, a file left in the cloud, or files that are not the
//! ones its last save wrote open it for reading
//! (`work_management::disk_baseline::open_folder`). A writer who keeps such a
//! folder under version control changes its files on purpose, with a tool that
//! writes no seal, and would be asked at every open. "Never check this folder"
//! on the banner is remembered here, per installation
//! ([`super::local_state`]), and told to each open of that folder before it
//! runs ([`before_load`]). Settings ▸ Sync takes it back for all of them.
//!
//! Files that are not on this computer still open the folder for reading:
//! that is not a matter of trust, nothing can be written beside them.
//!
//! Not a view-model: a few functions over a file.

use std::path::Path;

use frontend::work_management::disk_baseline::{self, FolderDecision};

use super::{device, local_state};

/// The installation's memory, or none in a test: a test must never read or
/// write the developer's own data directory.
fn dir() -> Option<std::path::PathBuf> {
    if cfg!(test) { None } else { device::sync_dir() }
}

/// Before the project at `path` is loaded: if the writer chose never to check
/// its folder, say so to the open that follows.
pub fn before_load(path: &str) {
    if let Some(dir) = dir() {
        before_load_in(&dir, path);
    }
}

/// [`before_load`] with the memory kept in `dir`.
pub fn before_load_in(dir: &Path, path: &str) {
    let project = Path::new(path);
    let root = disk_baseline::folder_root(project);
    if local_state::load_in(dir).is_trusted(&root) {
        disk_baseline::decide_folder(project, FolderDecision::Trust);
    }
}

/// After the load of the project at `path` returned: what was said to it and
/// it did not take (it failed before judging the folder) is taken back, so
/// that no later open of that folder finds it.
pub fn after_load(path: &str) {
    disk_baseline::forget_folder_decision(Path::new(path));
}

/// Remember that the project folder holding `path` is never checked.
pub fn trust(path: &Path) {
    if let Some(dir) = dir() {
        trust_in(&dir, path);
    }
}

/// [`trust`] with the memory kept in `dir`.
pub fn trust_in(dir: &Path, path: &Path) {
    let root = disk_baseline::folder_root(path);
    local_state::update_in(dir, |c| c.trust(&root));
}

/// How many folders are never checked.
pub fn count() -> usize {
    dir().map_or(0, |dir| local_state::load_in(&dir).trusted.len())
}

/// Check every folder again: the memory, and whatever is waiting for an open.
pub fn forget_all() {
    disk_baseline::forget_folder_decisions();
    if let Some(dir) = dir() {
        local_state::update_in(&dir, |c| c.forget_trusted());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trusted_folder_is_told_to_its_next_open_and_no_other() {
        let memory = tempfile::tempdir().unwrap();
        let projects = tempfile::tempdir().unwrap();
        let trusted = projects.path().join("Novel");
        let other = projects.path().join("Other");
        std::fs::create_dir_all(&trusted).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        // Named by the manifest inside, as an open names it.
        let manifest = trusted.join("project.skrib");
        std::fs::write(&manifest, b"").unwrap();

        trust_in(memory.path(), &manifest);
        assert!(local_state::load_in(memory.path()).is_trusted(&trusted));

        before_load_in(memory.path(), &manifest.to_string_lossy());
        assert_eq!(
            disk_baseline::take_folder_decision(&manifest),
            Some(FolderDecision::Trust)
        );
        before_load_in(memory.path(), &other.to_string_lossy());
        assert_eq!(disk_baseline::take_folder_decision(&other), None);

        // Taken back: the next open is judged again.
        local_state::update_in(memory.path(), |c| c.forget_trusted());
        before_load_in(memory.path(), &manifest.to_string_lossy());
        assert_eq!(disk_baseline::take_folder_decision(&manifest), None);
    }
}
