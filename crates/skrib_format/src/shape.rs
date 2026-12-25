// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Detect what a path holds: a zipped `.skrib`, an exploded folder, or a legacy
//! SQLite `.skrib`.

use anyhow::{Context, Result};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const MANIFEST_NAME: &str = "project.skrib";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkribShape {
    ZipFile,
    ExplodedFolder,
    LegacySqlite,
}

/// Classify `path`. Accepts a folder, a folder's `project.skrib`, a zip `.skrib`,
/// or a legacy SQLite `.skrib`.
pub fn detect_shape(path: &str) -> Result<SkribShape> {
    let p = Path::new(path);

    if p.is_dir() {
        return if p.join(MANIFEST_NAME).is_file() {
            Ok(SkribShape::ExplodedFolder)
        } else {
            anyhow::bail!("directory '{path}' is not a Skribisto project (no {MANIFEST_NAME})")
        };
    }

    if !p.exists() {
        anyhow::bail!("path '{path}' does not exist");
    }

    // A folder project's entry point is `project.skrib` (RON text).
    if p.file_name().and_then(|n| n.to_str()) == Some(MANIFEST_NAME) {
        return Ok(SkribShape::ExplodedFolder);
    }

    let mut magic = [0u8; 16];
    let n = {
        let mut f = std::fs::File::open(p).with_context(|| format!("opening '{path}'"))?;
        f.read(&mut magic)
            .with_context(|| format!("reading '{path}'"))?
    };
    match single_file_shape(&magic[..n]) {
        Some(shape) => Ok(shape),
        None => anyhow::bail!("'{path}' is not a recognised .skrib file (unknown header)"),
    }
}

/// The shape of a project kept as one file, told by the file's first bytes.
fn single_file_shape(head: &[u8]) -> Option<SkribShape> {
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        Some(SkribShape::ZipFile)
    } else if head.starts_with(b"SQLite format 3\0") {
        Some(SkribShape::LegacySqlite)
    } else {
        None
    }
}

/// The bundle root directory for an exploded-folder path (the folder itself, or
/// the parent of a `project.skrib`).
pub fn folder_root(path: &str) -> PathBuf {
    let p = Path::new(path);
    if p.is_dir() {
        p.to_path_buf()
    } else if p.file_name().and_then(|n| n.to_str()) == Some(MANIFEST_NAME) {
        p.parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        p.to_path_buf()
    }
}

/// Whether `path` is a place a new single file cannot take: a folder, or the name
/// `project.skrib`, there or not.
///
/// That name is always a folder project's list, wherever the path of a project is
/// read ([`folder_root`], [`canonical_project_path`]): by the name alone, since the
/// answer has to be the same before the file is there, once it is gone, and while its
/// data is not on this computer. One file written there over a folder project's list
/// would leave a folder that opens as neither project; one written in an empty folder
/// could be neither saved again nor opened. [`place_for_one_file`] is where such a
/// file goes instead.
///
/// Any other case of it (`Project.skrib`) is that name too where the file system ignores
/// case, and a project is carried from one computer to another: no new file takes it, on
/// any system. A file already there under such a name is what it is called on disk: that
/// list when it is called `project.skrib`, else a file like any other, which opens.
pub fn is_folder_or_its_manifest(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return path.is_dir();
    };
    path.is_dir()
        || name == MANIFEST_NAME
        || (is_manifest_in_any_case(path)
            && (std::fs::symlink_metadata(path).is_err()
                || path
                    .canonicalize()
                    .is_ok_and(|there| there.file_name().is_some_and(|n| n == MANIFEST_NAME))))
}

/// Whether `path` is called `project.skrib`, in any case.
pub fn is_manifest_in_any_case(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(MANIFEST_NAME))
}

/// Where a project kept as one file goes when it was to be called `path`: `path`
/// itself, or `project-1.skrib` beside it when that name is `project.skrib` in any case
/// (`Project-1.skrib` for `Project.skrib`), which a new single file cannot take
/// ([`is_folder_or_its_manifest`]). Nothing on disk is looked at, so a form shows the
/// name it will use as it is typed.
pub fn place_for_one_file(path: &Path) -> PathBuf {
    if is_manifest_in_any_case(path) {
        numbered(path, 1)
    } else {
        path.to_path_buf()
    }
}

/// [`place_for_one_file`] for a place picked in a file dialog, which has asked about
/// the file at `path` and about no other: the first `project-N.skrib` nothing is at.
/// When something is at `path`, that is what the writer picked, and `path` comes back
/// for the write to judge ([`is_folder_or_its_manifest`]).
pub fn free_place_for_one_file(path: &Path) -> PathBuf {
    let taken = |p: &Path| std::fs::symlink_metadata(p).is_ok();
    if !is_manifest_in_any_case(path) || taken(path) {
        return path.to_path_buf();
    }
    (1u32..)
        .map(|n| numbered(path, n))
        .find(|p| !taken(p))
        .unwrap_or_else(|| path.to_path_buf())
}

/// `path` with `-n` before its extension.
fn numbered(path: &Path, n: u32) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{stem}-{n}.skrib"))
}

/// Whether the folder `root` shows it holds a folder project by what is in it, whatever
/// became of its list: a binder's folder with its items. For a list that does not read.
pub fn holds_a_binder(root: &Path) -> bool {
    std::fs::read_dir(root.join("binders")).is_ok_and(|binders| {
        binders
            .flatten()
            .any(|binder| binder.path().join("items.ron").is_file())
    })
}

/// The text of the manifest of the project kept as the folder `root`.
///
/// Refused through a link before a byte of it is read. A whole project in one file
/// under that name (one renamed so, or written so before that was refused) is told
/// apart, with what to do about it: the file is sound, and opens under another name.
pub(crate) fn read_manifest_text(root: &Path) -> Result<String> {
    let manifest = root.join(MANIFEST_NAME);
    crate::media::refuse_link(root, &manifest, "the manifest")?;
    let bytes =
        std::fs::read(&manifest).with_context(|| format!("reading {}", manifest.display()))?;
    if single_file_shape(&bytes).is_some() {
        return Err(crate::SkribFormatError::OneFileNamedAsManifest { path: manifest }.into());
    }
    String::from_utf8(bytes).with_context(|| format!("reading {}", manifest.display()))
}

/// Whether the file at `path` is a whole project in one file, whatever its name. Not
/// for a file whose data is not on this computer, which is not read.
pub fn is_whole_project(path: &Path) -> bool {
    let here = std::fs::metadata(path)
        .is_ok_and(|md| md.is_file() && !crate::disk_state::is_dataless(&md));
    let mut head = Vec::new();
    if here && let Ok(file) = crate::regular_file::open_regular(path) {
        // Unreadable is left to whatever reads or writes it next, which says why.
        let _ = file.take(16).read_to_end(&mut head);
    }
    single_file_shape(&head).is_some()
}

/// The file called `project.skrib` that is a whole project in one file and not the
/// list of the folder project `path` names: the folder is then the writer's own, and
/// is not to be replaced as a project. `None` for anything else, and for a file whose
/// data is not on this computer ([`is_whole_project`]).
pub fn one_file_named_as_a_manifest(path: &str) -> Option<PathBuf> {
    Some(folder_root(path).join(MANIFEST_NAME)).filter(|manifest| is_whole_project(manifest))
}

/// The one spelling of a project's path everything keyed on that path agrees on.
///
/// A folder-shaped project can be named two ways: by its folder, or by the
/// `project.skrib` manifest inside it. The second is what a file dialog can pick
/// (a dialog picks files), the first is what Save As ▸ folder records — and every
/// consumer that keys on the path has to agree, or the same book is two projects:
/// `WorkInfo.file_name`, the recents list, the open registry, a window's
/// persistence id, where a backup goes and what it is named. Before this
/// existed, a folder project created in one session and reopened through its
/// manifest in the next was loaded a second time into an independent Work, with
/// two sessions autosaving one folder, and a backup written "next to the
/// project" landed *inside* it.
///
/// Collapses the manifest spelling onto the folder; every other path (a zip, a
/// legacy file, a path that does not exist yet) comes back unchanged. Purely
/// syntactic — no filesystem access — so it answers the same for a path that is
/// not on disk yet and is cheap enough to call at every door.
pub fn canonical_project_path(path: &str) -> String {
    let p = Path::new(path);
    if p.file_name().and_then(|n| n.to_str()) == Some(MANIFEST_NAME)
        && let Some(parent) = p.parent().filter(|d| !d.as_os_str().is_empty())
    {
        return parent.to_string_lossy().into_owned();
    }
    path.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_path_collapses_onto_its_folder() {
        assert_eq!(
            canonical_project_path("/home/j/Textes/raphaël-et-mireïa/project.skrib"),
            "/home/j/Textes/raphaël-et-mireïa"
        );
    }

    #[test]
    fn every_other_spelling_is_returned_unchanged() {
        for p in [
            "/home/j/Textes/raphaël-et-mireïa",
            "/home/j/Novel.skrib",
            "relative/Novel.skrib",
            "project.skrib",
        ] {
            assert_eq!(canonical_project_path(p), p, "{p}");
        }
    }

    #[test]
    fn it_is_idempotent() {
        let once = canonical_project_path("/x/Novel/project.skrib");
        assert_eq!(canonical_project_path(&once), once);
    }

    /// One file never goes by the name of a folder project's list: a form takes the
    /// name beside it, a dialog the first one free there, and what was picked over a
    /// file already there is left for the write to refuse.
    #[test]
    fn one_file_takes_the_name_beside_the_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        let named = at(MANIFEST_NAME);
        for other in ["Novel.skrib", "project-1.skrib", "my project.skrib"] {
            assert_eq!(place_for_one_file(&at(other)), at(other));
            assert_eq!(free_place_for_one_file(&at(other)), at(other));
            assert!(!is_folder_or_its_manifest(&at(other)));
        }
        assert!(is_folder_or_its_manifest(&named), "nothing there yet");
        assert_eq!(place_for_one_file(&named), at("project-1.skrib"));
        assert_eq!(free_place_for_one_file(&named), at("project-1.skrib"));
        std::fs::write(at("project-1.skrib"), b"PK").unwrap();
        assert_eq!(free_place_for_one_file(&named), at("project-2.skrib"));
        std::fs::write(&named, b"()").unwrap();
        assert_eq!(
            free_place_for_one_file(&named),
            named,
            "for the write to refuse"
        );
        assert!(is_folder_or_its_manifest(&named));
    }

    /// No new file takes the name in another case either: it is that name on a file
    /// system that ignores case. The case the writer gave is kept in the name used.
    #[test]
    fn no_new_file_takes_the_name_in_another_case() {
        let dir = tempfile::tempdir().unwrap();
        for (name, beside) in [
            ("Project.skrib", "Project-1.skrib"),
            ("PROJECT.SKRIB", "PROJECT-1.skrib"),
        ] {
            let at = dir.path().join(name);
            assert!(is_folder_or_its_manifest(&at), "{name}");
            assert_eq!(place_for_one_file(&at), dir.path().join(beside));
            assert_eq!(free_place_for_one_file(&at), dir.path().join(beside));
        }
    }

    /// A file there in another case is the manifest where the file system says it is one
    /// file (a link stands for that here), and a file like any other elsewhere.
    #[cfg(unix)]
    #[test]
    fn another_case_is_the_manifest_only_where_it_is_that_file() {
        let dir = tempfile::tempdir().unwrap();
        let other_case = dir.path().join("Project.skrib");
        std::fs::write(&other_case, b"PK").unwrap();
        assert!(!is_folder_or_its_manifest(&other_case));
        assert_eq!(free_place_for_one_file(&other_case), other_case);
        std::fs::remove_file(&other_case).unwrap();
        std::fs::write(dir.path().join(MANIFEST_NAME), b"()").unwrap();
        if !other_case.exists() {
            std::os::unix::fs::symlink(dir.path().join(MANIFEST_NAME), &other_case).unwrap();
        }
        assert!(is_folder_or_its_manifest(&other_case));
    }

    /// A whole project in one file called `project.skrib` is told apart from a list,
    /// by whichever name it is reached, with the way out; a list, a damaged one, no
    /// file and a pipe are not taken for one.
    #[test]
    fn one_file_named_as_a_manifest_is_told_apart() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join(MANIFEST_NAME);
        let spellings = [dir.path(), &manifest].map(|p| p.to_string_lossy().into_owned());
        for (content, whole) in [
            (&b"PK\x03\x04rest"[..], true),
            (b"SQLite format 3\0rest", true),
            (b"(format_version: 1)", false),
            (b"PK", false),
            (b"", false),
        ] {
            std::fs::write(&manifest, content).unwrap();
            for path in &spellings {
                let found = one_file_named_as_a_manifest(path);
                assert_eq!(found, whole.then(|| manifest.clone()), "{content:?}");
            }
            let read = read_manifest_text(dir.path());
            assert_eq!(read.is_err(), whole, "{content:?}");
            if let Err(e) = read {
                assert!(matches!(
                    crate::SkribFormatError::from(e.context("on the way")),
                    crate::SkribFormatError::OneFileNamedAsManifest { path } if path == manifest
                ));
            }
        }
        std::fs::remove_file(&manifest).unwrap();
        assert_eq!(one_file_named_as_a_manifest(&spellings[0]), None);
    }

    /// A path named `project.skrib` is a folder's manifest by its name alone:
    /// nothing at it is read, so a pipe nobody writes to (as a file a slow
    /// provider holds back would) blocks neither the shape nor the folder.
    #[cfg(unix)]
    #[test]
    fn a_manifest_is_told_by_its_name_and_never_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MANIFEST_NAME);
        let made = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap();
        assert!(made.success());
        let (tx, rx) = std::sync::mpsc::channel();
        let looked = path.to_string_lossy().into_owned();
        std::thread::spawn(move || {
            let _ = tx.send((detect_shape(&looked).ok(), folder_root(&looked)));
        });
        let (shape, root) = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the manifest was read");
        assert_eq!(shape, Some(SkribShape::ExplodedFolder));
        assert_eq!(root, dir.path());
    }
}
