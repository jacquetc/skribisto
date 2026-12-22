// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Where a project's image bytes live while it is open.
//!
//! Assets are metadata-only rows in the store (see the `Asset` entity); their
//! bytes are files. This module decides *which* files, and it has to answer
//! differently for the two shapes a `.skrib` takes:
//!
//! * **Exploded folder** — the project already *is* a directory, so `assets/`
//!   inside it is the media directory. Nothing is copied on save, the bytes are
//!   already where they belong, and `git` sees them next to the prose that
//!   references them.
//! * **Zip** — a project file cannot be written into piecemeal, so the bytes are
//!   extracted to a working directory under the app's data root on load and read
//!   back from there when the archive is rewritten.
//!
//! The zip case is a *working directory*, not a cache: bytes land there the
//! moment an image is inserted, before any save, which is what makes an
//! unsaved image survive a crash. It is keyed by the Work's `unique_id` so two
//! projects open at once never share one.

use std::path::{Path, PathBuf};

/// Directory name for assets inside an exploded-folder project.
///
/// Re-exported from [`crate::slug`], which owns the bundle's directory names,
/// rather than declared again here: this module builds the `assets/…` paths the
/// prose and the UI parse, while `folder_io` writes and prunes the directory
/// itself. Two independent constants that happened to agree would let a rename
/// of one silently break the correspondence, with nothing to catch it.
pub use crate::slug::ASSETS_DIR;

/// Resolve the media directory for a project.
///
/// `project_path` is the `.skrib` file or folder; `unique_id` is the Work's
/// durable id; `data_root` is the app's per-user data directory.
///
/// A project with no usable `unique_id` — one that has never been saved — gets a
/// directory keyed by `fallback_key` instead. The caller supplies that (a
/// session-scoped id held on the Work's session) rather than this function
/// inventing one, because the same project must resolve to the same directory
/// for as long as it is open, and a value minted here could not do that.
pub fn media_dir(
    project_path: &Path,
    unique_id: &str,
    data_root: &Path,
    fallback_key: &str,
) -> PathBuf {
    if let Some(root) = folder_project_root(project_path) {
        return root.join(ASSETS_DIR);
    }
    let key = if unique_id.trim().is_empty() {
        fallback_key
    } else {
        unique_id
    };
    data_root.join("media").join(sanitize_key(key))
}

/// The bundle root of an exploded-folder project, under either spelling of its
/// path — the folder itself, or the `project.skrib` inside it (what a file
/// dialog picks; see [`crate::canonical_project_path`]). `None` for a zip, a
/// legacy file, or a path that is not on disk yet.
///
/// Decided by what is on disk, not by the extension: both shapes use `.skrib`,
/// which is the whole point of the format's "one name, two layouts" design.
/// A path that does not exist yet is treated as a zip, because that is what
/// `new_work` produces unless the writer asked otherwise. The manifest spelling
/// used to fall through to the zip branch here, so a folder project opened
/// through its manifest had every image copied into the app's data root on
/// open and read back from there on save — consistent, so nothing was lost,
/// but a shadow copy of every picture that outlived its deletion.
pub fn folder_project_root(path: &Path) -> Option<PathBuf> {
    if path.is_dir() {
        return Some(path.to_path_buf());
    }
    if path.file_name().and_then(|n| n.to_str()) == Some(crate::shape::MANIFEST_NAME) {
        return path.parent().filter(|p| p.is_dir()).map(Path::to_path_buf);
    }
    None
}

/// Whether `path` is an exploded-folder project rather than a zip — see
/// [`folder_project_root`].
pub fn is_folder_project(path: &Path) -> bool {
    folder_project_root(path).is_some()
}

/// Reduce a key to something safe to use as a single directory name.
///
/// A `unique_id` is a UUID in every project this ships with, but it is a plain
/// string in the schema, and a project file is user-supplied data — so a value
/// containing `/` or `..` must not be able to steer the media directory
/// somewhere else.
fn sanitize_key(key: &str) -> String {
    let cleaned: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    // An all-illegal key would collapse to an empty name and silently place the
    // directory at `media/` itself, shared by every such project.
    if cleaned.is_empty() {
        "unnamed".to_string()
    } else {
        cleaned
    }
}

/// Relative path of an asset inside a bundle, from its content hash and type.
///
/// The hash *is* the name: prose references `assets/<hash>.<ext>`, so
/// re-inserting the same picture costs nothing and an unchanged asset can be
/// recognised without reading its bytes.
pub fn asset_relpath(content_hash: &str, extension: &str) -> String {
    let ext = if extension.is_empty() {
        "bin"
    } else {
        extension
    };
    format!("{ASSETS_DIR}/{}.{ext}", sanitize_key(content_hash))
}

/// The folder holding a project's stored resources while it is open: one folder per
/// resource, named by its `uid`, holding the file under its own name, the same layout
/// as `resources/` inside the bundle (see [`crate::slug::resource_relpath`]).
///
/// The same two answers as [`media_dir`], for the same reasons: an exploded folder's
/// own `resources/`, where a resource opens in place and a save writes nothing; for a
/// zip, a working folder under the app's data root.
///
/// The zip's folder is keyed by the Work's `unique_id` (or `fallback_key` for a project
/// never saved) **and by the project's path**, unlike [`media_dir`]. A Save As, a backup
/// and a file-manager copy all keep the `unique_id`, and opening a project prunes its
/// working folder of what it does not list: keyed by the id alone, opening a copy while
/// the original is open deleted the files the original had added since its last save.
/// Pictures get away with one key because nothing prunes them and their names are their
/// hashes; a resource's file is neither.
pub fn resources_dir(
    project_path: &Path,
    unique_id: &str,
    data_root: &Path,
    fallback_key: &str,
) -> PathBuf {
    if let Some(root) = folder_project_root(project_path) {
        return root.join(crate::slug::RESOURCES_DIR);
    }
    data_root.join(crate::slug::RESOURCES_DIR).join(project_key(
        project_path,
        unique_id,
        fallback_key,
    ))
}

/// The one folder name a project goes by under the app's data while it is open: its
/// `unique_id` (or `fallback_key` for a project never saved) and the first 16 hex digits
/// of the blake3 of its path, `<id>-<place>`. What a single-file project's resources
/// folder is named ([`resources_dir`]), for the reason given there, and what the copies
/// handed to other applications are kept under, for either shape.
pub fn project_key(project_path: &Path, unique_id: &str, fallback_key: &str) -> String {
    let key = if unique_id.trim().is_empty() {
        fallback_key
    } else {
        unique_id
    };
    let place = crate::shape::canonical_project_path(&project_path.to_string_lossy());
    let place = blake3::hash(place.as_bytes()).to_hex();
    format!("{}-{}", sanitize_key(key), &place[..16])
}

/// Resource directories use exactly the lowercase, hyphenated UID written by the format.
pub(crate) fn resource_dir_uid(name: &str) -> Option<uuid::Uuid> {
    uuid::Uuid::parse_str(name)
        .ok()
        .filter(|uid| uid.hyphenated().to_string() == name)
}

/// Where one stored resource's file is in `resources_dir`: `<uid>/<safe name>`.
///
/// The name an earlier build gave the file when it is there and today's is not (see
/// [`crate::slug::legacy_safe_file_name`]): a project saved before the rule reserved
/// every Windows device name holds `COM¹.pdf` where today's rule says `_COM¹.pdf`, and
/// every reader, the open-time prune and the Resources panel go through here, so the
/// file is found where it is until opening the project renames it (see
/// [`prune_resources_dir`]), or wherever that rename could not be made. Only a file (or
/// a link, which the caller then judges) counts: on Windows, the earlier name may be a
/// device, which is not the writer's file.
pub fn resource_file(resources_dir: &Path, uid: uuid::Uuid, file_name: &str) -> PathBuf {
    let folder = resources_dir.join(uid.hyphenated().to_string());
    let locator = crate::locate::Locator::new();
    let path = locator.locate_child(&folder, &crate::slug::safe_file_name(file_name));
    if std::fs::symlink_metadata(&path).is_err()
        && let Some(legacy) = crate::slug::legacy_safe_file_name(file_name)
    {
        let legacy = locator.locate_child(&folder, &legacy);
        if std::fs::symlink_metadata(&legacy).is_ok_and(|m| m.is_file() || m.is_symlink()) {
            return legacy;
        }
    }
    path
}

/// Whether `path`, somewhere under `dir`, is reached through a symbolic link: the file
/// itself or any folder between `dir` and it. `false` for a path that does not exist
/// (it is missing, not linked) and for one not under `dir`.
///
/// A project's stored files and pictures are its own bytes, and every read of them
/// copies those bytes on: into a zip a Save As writes, into a backup, into a copy
/// another application opens. A folder project can arrive from anywhere (a shared
/// drive, an archive that keeps links, a synchronised folder), and a link in its
/// `resources/<uid>/` pointing at `~/.ssh/id_rsa` would have that file travel with the
/// next copy of the project the writer sends. So whatever reads them asks this first
/// and leaves a linked one out, reporting it. `dir` itself is not judged: the
/// project, or the app's data folder, may well sit behind a link the user made.
pub fn passes_through_link(dir: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(dir) else {
        return false;
    };
    let mut at = dir.to_path_buf();
    for component in rel.components() {
        at.push(component);
        match std::fs::symlink_metadata(&at) {
            Ok(meta) if meta.file_type().is_symlink() => return true,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
    false
}

/// Fail when `path`, under the project folder `dir`, is reached through a symbolic link
/// (see [`passes_through_link`]), naming it as `what` (`prose`, `tags.ron`).
///
/// For the files a project cannot open without: a manifest, a prose file, a footnote
/// list. Leaving one of those out would show the writer a book with words missing, and
/// the next save would write that loss into the project, so the read stops instead and
/// says which file to put back as a file of its own (see `folder_io`'s module docs for
/// what each kind gets). The check answers for the tree as it is now, like every
/// containment check here (see [`crate::safe_path`]): a link made between it and the
/// read is not caught, which is not the case it is for (a project folder that arrived
/// with links in it).
pub(crate) fn refuse_link(dir: &Path, path: &Path, what: &str) -> anyhow::Result<()> {
    if passes_through_link(dir, path) {
        let shown = path.strip_prefix(dir).unwrap_or(path);
        anyhow::bail!(
            "{what} {} is a symbolic link, or inside a linked folder: a project is read only \
             from its own folder, so put the file itself there in place of the link",
            shown.display()
        );
    }
    Ok(())
}

/// Remove from `resources_dir` what no resource of the project names any more: the
/// folder of a removed resource, and an old file left in a live resource's folder.
///
/// A file an earlier build stored under a name today's rule changes is renamed to
/// today's on the way (see [`crate::slug::legacy_safe_file_name`]), not removed.
///
/// Run when a project opens, never by a save. A resource removed during a session
/// keeps its file until the project is next opened, which is what lets Undo bring it
/// back whole: a save in between must not have deleted the bytes the restored row
/// names. Best effort, like every prune: what cannot be removed now is tried again
/// on the next open.
pub fn prune_resources_dir(resources_dir: &Path, keep: &[(uuid::Uuid, String)]) {
    prune_resources_except(resources_dir, keep, &std::collections::BTreeSet::new());
}

/// The renames of [`prune_resources_dir`] without its removals, for a project in the
/// folder shape: there the folder is the project itself, perhaps half arrived from
/// another computer, and what no row names yet may be an attachment whose row is on
/// its way. Nothing is removed when such a project opens; a later save removes what an
/// earlier session's writer removed (see [`crate::seal::Seal::removed`]).
pub fn rename_resources_to_current_names(resources_dir: &Path, keep: &[(uuid::Uuid, String)]) {
    if std::fs::symlink_metadata(resources_dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return;
    }
    for (uid, name) in keep {
        rename_to_current_name(resources_dir, *uid, name);
    }
}

/// Preserve directories the bundle reader identified as legacy extension data.
pub fn prune_resources_except(
    resources_dir: &Path,
    keep: &[(uuid::Uuid, String)],
    legacy: &std::collections::BTreeSet<uuid::Uuid>,
) {
    // The whole folder a link (a folder project's `resources/` pointing elsewhere):
    // listed, it would be the folder it points at, and every folder there not named by
    // a resource would go. The reader left every file under it out already.
    if std::fs::symlink_metadata(resources_dir).is_ok_and(|m| m.file_type().is_symlink()) {
        eprintln!(
            "skrib: {} is a link, not the project's resources folder; nothing in it is touched",
            resources_dir.display()
        );
        return;
    }
    let Ok(entries) = std::fs::read_dir(resources_dir) else {
        return;
    };
    let mut kept: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
        std::collections::BTreeMap::new();
    // Compared without case as well as without normalisation: on a volume that ignores
    // case (APFS, NTFS by default) a file renamed `village map.pdf` in the file manager
    // is still the resource's, and deleting it would delete its only copy.
    let fold = |name: &str| crate::locate::nfc(name).to_lowercase();
    // A file an earlier build stored under a name today's rule changed is renamed first,
    // so the session hands no other application the earlier name. Kept under whichever
    // name it is found under after that (see `resource_file`).
    for (uid, name) in keep {
        rename_to_current_name(resources_dir, *uid, name);
        let found = resource_file(resources_dir, *uid, name);
        let found = found
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| crate::slug::safe_file_name(name));
        kept.entry(uid.hyphenated().to_string())
            .or_default()
            .insert(fold(&found));
    }
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(dir_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(uid) = resource_dir_uid(dir_name) else {
            continue;
        };
        if legacy.contains(&uid) || !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let names = kept.get(dir_name);
        let Ok(files) = std::fs::read_dir(&path) else {
            continue;
        };
        for file in files.flatten() {
            // Only direct files belong to the format. Leave nested extension data alone.
            if file.file_type().is_ok_and(|t| t.is_file())
                && let Some(name) = file.file_name().to_str()
                && !names.is_some_and(|names| names.contains(&fold(name)))
            {
                let _ = std::fs::remove_file(file.path());
            }
        }
        if names.is_none() {
            let _ = std::fs::remove_dir(path);
        }
    }
}

/// Give a stored file that an earlier build named by the rule before today's (see
/// [`crate::slug::legacy_safe_file_name`]) today's name, when today's is not there yet.
///
/// Run as a project opens, with the prune, before the session hands any file to
/// another application: renamed later, an application still holding the earlier name
/// would save its edit where the project no longer looks. A rename in its own folder,
/// so no byte is copied. Nothing is done through a link (the folder or the file), and
/// a rename that fails leaves the file where [`resource_file`] still finds it.
fn rename_to_current_name(resources_dir: &Path, uid: uuid::Uuid, file_name: &str) {
    let Some(earlier) = crate::slug::legacy_safe_file_name(file_name) else {
        return;
    };
    let folder = resources_dir.join(uid.hyphenated().to_string());
    if std::fs::symlink_metadata(&folder).is_ok_and(|m| m.file_type().is_symlink()) {
        return;
    }
    let locator = crate::locate::Locator::new();
    let current = locator.locate_child(&folder, &crate::slug::safe_file_name(file_name));
    let earlier = locator.locate_child(&folder, &earlier);
    if std::fs::symlink_metadata(&current).is_ok()
        || !std::fs::symlink_metadata(&earlier).is_ok_and(|m| m.is_file())
    {
        return;
    }
    if let Err(e) = std::fs::rename(&earlier, &current) {
        eprintln!(
            "skrib: could not rename {} to {}: {e}",
            earlier.display(),
            current.display()
        );
    }
}

/// The folder a linked file's path is stored relative to: the folder that holds the
/// project. For a zip that is the `.skrib` file's folder; for an exploded folder the
/// folder around it, so converting a project between the two shapes moves no link.
/// `None` for a path with no parent (a bare file name, a root).
pub fn link_base(project_path: &Path) -> Option<PathBuf> {
    let project = folder_project_root(project_path).unwrap_or_else(|| project_path.to_path_buf());
    project
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
}

/// `absolute` as the bundle stores it: relative to `base`, with `/` separators, so the
/// link still resolves on another computer where the project and its research sit side
/// by side as they did here. A path that has no relative form from `base` (another
/// Windows drive) is kept absolute, which the writer is told in the resource's details.
pub fn relative_link(absolute: &Path, base: &Path) -> String {
    use std::path::Component;
    // Nothing leads from here to a Windows computer's share or drive.
    if !cfg!(windows)
        && let Some(stored) = absolute.to_str().filter(|s| of_windows(s))
    {
        return stored.replace('\\', "/");
    }
    // `..` applied first, on both sides: `/data/Books/../Research/map.pdf` is
    // `/data/Research/map.pdf`, and dropping the `..` instead would store a path into
    // the wrong folder.
    let absolute = lexical(absolute);
    let base = lexical(base);
    let absolute = absolute.as_path();
    let target: Vec<Component> = absolute.components().collect();
    let from: Vec<Component> = base.components().collect();
    // Both must start at the same root (and drive), or there is no way between them.
    let same_root = match (target.first(), from.first()) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    };
    if !absolute.is_absolute() || !same_root {
        return absolute.to_string_lossy().replace('\\', "/");
    }
    let common = target
        .iter()
        .zip(from.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let mut parts: Vec<String> = Vec::new();
    for c in &from[common..] {
        if matches!(c, Component::Normal(_)) {
            parts.push("..".to_string());
        }
    }
    for c in &target[common..] {
        if let Component::Normal(n) = c {
            parts.push(n.to_string_lossy().into_owned());
        }
    }
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

/// Whether `path` is one only Windows writes: a share, `//host/docs/plan.pdf`, or a
/// drive, `D:/Research/plan.pdf`, with either separator.
fn of_windows(path: &str) -> bool {
    let bytes = path.as_bytes();
    let slash = |at: usize| matches!(bytes.get(at), Some(b'/' | b'\\'));
    (slash(0) && slash(1))
        || (bytes.first().is_some_and(u8::is_ascii_alphabetic)
            && bytes.get(1) == Some(&b':')
            && slash(2))
}

/// `path` with `.` dropped and each `..` applied to the part before it, without asking
/// the file system (a link is a place the writer named, not wherever a symbolic link
/// leads). A `..` at the root stays at the root.
fn lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else if !out.has_root() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// A linked file's stored path as a path on this machine: an absolute one as it is, a
/// relative one joined onto `base` (see [`link_base`]). Lexically normalised, so a
/// stored `../Research/map.pdf` names the folder, not a `..` the file system resolves
/// through a symbolic link.
///
/// A path that is another system's is kept as it is stored: a share or a drive of a
/// Windows computer elsewhere ([`of_windows`]), and on Windows a path from the root of
/// a computer that has no drives, `/Users/a/plan.pdf`. Joined onto `base` it was stored
/// as a path under the project at the next save, and led nowhere on the computer it
/// came from either.
pub fn resolve_link(stored: &str, base: &Path) -> PathBuf {
    use std::path::Component;
    let stored_path = Path::new(stored);
    if stored_path.is_absolute() || stored.starts_with('/') || of_windows(stored) {
        return stored_path.to_path_buf();
    }
    let mut out = base.to_path_buf();
    for part in stored.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                if !matches!(
                    out.components().next_back(),
                    Some(Component::RootDir | Component::Prefix(_)) | None
                ) {
                    out.pop();
                }
            }
            p => out.push(p),
        }
    }
    out
}

/// Make every linked file's path in `bundle` relative to `base` (see [`link_base`]),
/// as the bundle stores it. Called by each write path with the base of where the
/// bundle goes, after `from_entities`, which writes the store's absolute paths.
/// `None` (a target with no parent folder) leaves the paths absolute.
pub fn relativise_links(bundle: &mut crate::WorkBundle, base: Option<&Path>) {
    let Some(base) = base else {
        return;
    };
    for r in &mut bundle.resources {
        if r.kind == common::entities::ResourceKind::LinkedFile && !r.location.is_empty() {
            r.location = relative_link(Path::new(&r.location), base);
        }
    }
}

/// Escape a string for use as an image's alt text in Djot.
///
/// The alt runs inside `![…]`, so `]` would close it early and turn the rest of
/// the text into stray markup — a book called *The Lighthouse \[Revised\]* is not
/// exotic. And the parser reads it like any other inline text, so it rewrites it
/// the same way: a description typed as `Anna's house at 10:30:45` came back as
/// `Anna’s house at 1045`, the quote curled and `:30:` dropped as a Djot symbol.
/// This is therefore `text-document`'s own inline escaper, the one its Djot
/// exporter applies to an alt when the editor saves, so the text the writer typed
/// is the text the parse holds from the first insertion on.
///
/// Escaped, never *stripped*: a title is the writer's, and silently deleting
/// characters from it to make it safe to embed loses the text while looking like
/// it worked. Lives here rather than in either caller because both the editor
/// (writing prose) and the compiler (writing a cover) must agree — two
/// same-named copies had already drifted into escaping and deleting.
pub fn escape_djot_alt(alt: &str) -> String {
    text_document::escape_djot_inline(alt)
}

/// Every `assets/…` path an image in this Djot references, in first-seen order
/// and without repeats.
///
/// A deliberately narrow scan rather than a parse. It runs on every document
/// open and on every export, and the only thing either needs is the set of
/// names to resolve — parsing the prose to learn them would cost the whole
/// document for a list that is almost always empty.
///
/// The `assets/` prefix is the filter: an ordinary Markdown link, an `http://`
/// image, or a path the writer typed pointing outside the project is not
/// something this project stores bytes for, so none of them are returned.
pub fn referenced_paths(djot: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = djot;
    let prefix = format!("{ASSETS_DIR}/");
    while let Some(open) = rest.find("![") {
        rest = &rest[open + 2..];
        let Some(close) = rest.find("](") else { break };
        let after = &rest[close + 2..];
        let Some(end) = after.find(')') else { break };
        let path = &after[..end];
        if path.starts_with(&prefix) && !out.iter().any(|p| p == path) {
            out.push(path.to_string());
        }
        rest = &after[end..];
    }
    out
}

/// The media type of a stored resource's file, from its extension. What decides how the
/// app shows it (its icon, whether it has a thumbnail, whether it opens in the image
/// viewer) and nothing else: it is never trusted to say whether a file is safe to open.
///
/// One table for every way a file becomes a resource: attached by the writer, or stored
/// by an import.
pub fn mime_for(file_name: &str) -> &'static str {
    let ext = file_name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "tif" | "tiff" => "image/tiff",
        "bmp" => "image/bmp",
        "heic" | "heif" => "image/heic",
        "avif" => "image/avif",
        "pdf" => "application/pdf",
        "epub" => "application/epub+zip",
        "txt" | "text" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "rtf" => "application/rtf",
        "html" | "htm" => "text/html",
        "csv" => "text/csv",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Filename extension for a media type, used when naming an asset's blob.
///
/// Falls back to `bin` rather than guessing from the original filename: a
/// wrong extension inside the bundle would mislabel the bytes for every reader
/// that dispatches on it, and a visible `bin` is easier to diagnose than a
/// `.png` that is not a PNG.
pub fn extension_for(mime_type: &str) -> String {
    match mime_type {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/svg+xml" => "svg",
        _ => "bin",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_project_keeps_its_assets_beside_its_prose() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Novel.skrib");
        std::fs::create_dir(&project).unwrap();
        let got = media_dir(&project, "uid-1", Path::new("/data"), "session");
        assert_eq!(got, project.join("assets"));
    }

    #[test]
    fn a_folder_project_named_by_its_manifest_keeps_its_assets_beside_its_prose() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Novel");
        std::fs::create_dir(&project).unwrap();
        std::fs::write(project.join("project.skrib"), b"(manifest)").unwrap();
        let got = media_dir(
            &project.join("project.skrib"),
            "uid-1",
            Path::new("/data"),
            "session",
        );
        assert_eq!(got, project.join("assets"));
        assert!(is_folder_project(&project.join("project.skrib")));
    }

    #[test]
    fn a_zip_project_uses_a_working_directory_keyed_by_its_uid() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Novel.skrib");
        std::fs::write(&project, b"zip").unwrap();
        let got = media_dir(&project, "uid-1", Path::new("/data"), "session");
        assert_eq!(got, Path::new("/data/media/uid-1"));
    }

    #[test]
    fn a_never_saved_project_falls_back_to_the_session_key() {
        // No file on disk and no uid yet — the shape `new_work` starts from.
        let got = media_dir(
            Path::new("/nowhere/Untitled.skrib"),
            "",
            Path::new("/data"),
            "session-abc",
        );
        assert_eq!(got, Path::new("/data/media/session-abc"));
    }

    #[test]
    fn a_hostile_uid_cannot_escape_the_media_root() {
        // `unique_id` is a plain string in the schema and arrives from a project
        // file, so traversal has to be impossible rather than unlikely.
        let got = media_dir(
            Path::new("/nowhere/P.skrib"),
            "../../etc",
            Path::new("/data"),
            "session",
        );
        assert_eq!(got, Path::new("/data/media/______etc"));
        assert!(got.starts_with("/data/media"));
    }

    #[test]
    fn an_empty_key_does_not_collapse_onto_the_shared_root() {
        // Both keys empty is the only way a name collapses to nothing; without
        // the guard the directory would be `media/` itself, shared by every
        // such project.
        let got = media_dir(Path::new("/nowhere/P.skrib"), "", Path::new("/data"), "");
        assert_eq!(got, Path::new("/data/media/unnamed"));
    }

    #[test]
    fn every_referenced_image_is_found_once() {
        let djot =
            "a ![one](assets/a.png) b ![two](assets/b.jpg){width=4} c ![again](assets/a.png)";
        assert_eq!(
            referenced_paths(djot),
            vec!["assets/a.png".to_string(), "assets/b.jpg".to_string()]
        );
    }

    #[test]
    fn a_link_is_not_an_image_and_an_outside_path_is_not_ours() {
        // `[text](assets/x.png)` is a link, not an image: no bytes to resolve.
        // An absolute or remote path names something this project does not store.
        let djot = "[a link](assets/x.png) ![web](https://example.com/y.png) ![abs](/etc/z.png)";
        assert!(referenced_paths(djot).is_empty());
    }

    #[test]
    fn malformed_markup_does_not_hang_or_panic() {
        // The scan advances on every branch; an unterminated image must end it.
        assert!(referenced_paths("![unclosed").is_empty());
        assert!(referenced_paths("![alt](assets/a.png").is_empty());
        assert_eq!(referenced_paths("![](assets/a.png)").len(), 1);
    }

    #[test]
    fn an_asset_is_named_by_its_content_hash() {
        assert_eq!(asset_relpath("abc123", "png"), "assets/abc123.png");
        assert_eq!(asset_relpath("abc123", ""), "assets/abc123.bin");
        // Four illegal characters in `a/../b` → four underscores.
        assert_eq!(asset_relpath("a/../b", "jpg"), "assets/a____b.jpg");
    }

    /// A title's brackets must survive into the alt text, escaped rather than
    /// deleted. Stripping them loses the writer's words while looking like it
    /// worked — and the two copies of this function that used to exist disagreed
    /// on exactly this.
    #[test]
    fn escape_djot_alt_escapes_rather_than_strips() {
        assert_eq!(
            escape_djot_alt("The Lighthouse [Revised]"),
            "The Lighthouse \\[Revised\\]"
        );
        assert_eq!(escape_djot_alt("back\\slash"), "back\\\\slash");
        assert_eq!(escape_djot_alt("plain title"), "plain title");
    }

    /// A description is parsed like any other text, so it has to be escaped for
    /// everything the parser acts on, not only for its closing bracket. Typed as
    /// `Anna's house at 10:30:45`, it read back as `Anna’s house at 1045`, the quote
    /// curled and `:30:` dropped as a Djot symbol; `*not bold*` lost its stars.
    #[test]
    fn a_description_reads_back_exactly_as_typed() {
        for alt in [
            "Anna's house at 10:30:45",
            "a--b... \"so\"",
            "*not bold* and _not italic_",
            "std::vector :smile:",
            "The Lighthouse [Revised]",
            "a [ b",
            "back\\slash",
            "plain title",
        ] {
            let djot = format!("![{}](assets/a.png)", escape_djot_alt(alt));
            let doc = text_document::TextDocument::new();
            doc.set_djot(&djot)
                .expect("parse")
                .wait_timeout(std::time::Duration::from_secs(30))
                .expect("the text-document operation did not finish within 30 s")
                .expect("parsed");
            let read: Vec<String> = doc
                .blocks()
                .iter()
                .flat_map(|block| block.fragments())
                .filter_map(|fragment| match fragment {
                    text_document::FragmentContent::Image { alt, .. } => Some(alt),
                    _ => None,
                })
                .collect();
            assert_eq!(read, vec![alt.to_string()], "written as {djot:?}");
        }
    }
}
