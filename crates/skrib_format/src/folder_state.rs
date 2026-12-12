// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What is in a project folder, taken from a listing of the disk.
//!
//! A project in the folder shape is many files, and a sync service moves each
//! one separately: a save from another computer arrives a file at a time, in no
//! order, and may never arrive whole. So a session keeps the exact content of
//! the folder as it last read or wrote it (a [`Listing`]), and a save compares
//! the folder with that before it writes its first byte, and each file again
//! before it replaces or removes it (see `folder_io`).
//!
//! Names are taken from the disk and compared as the disk spells them: two
//! computers that disagree on normalisation or case see a difference, which is
//! what there is.
//!
//! # What a listing leaves out
//!
//! * Hidden entries (a name starting with a dot), whole: `.git`, a sync
//!   client's own folder and temporary files, the temporary files and the
//!   set-aside binder lists of a save of ours ([`crate::carry::is_hidden`]).
//! * Litter ([`crate::sync_names::is_litter`]) and an editing application's
//!   `~$name` and `name~`.
//! * Symbolic links, never followed (see the `folder_io` module docs).
//! * The seal ([`crate::seal`]), which is about the listing and so not in it.
//! * **What is inside an existing `resources/<uid>/`.** A stored file of a
//!   folder project is edited in place by other applications, by design, so a
//!   change there is that stored file changing, which the application already
//!   shows. The folder itself is listed ([`Listing::stored`]): one appearing or
//!   disappearing is a change to the project.
//!
//! # How a file is told
//!
//! By the blake3 of its bytes, with one exception: a picture in `assets/` is
//! named by the hash of its content when it is stored, so its name and its
//! length say what it is and a photograph is not read again at every save.
//! A file whose data is not on this computer (a cloud placeholder) is never
//! read: it is listed as [`NOT_DOWNLOADED`], which equals nothing a session
//! read.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::slug::{ASSETS_DIR, RESOURCES_DIR};

/// The digest of a file told by its name and length (see the module docs).
pub const BY_NAME: &str = "@name";
/// The digest of a file whose data is not on this computer.
pub const NOT_DOWNLOADED: &str = "@cloud";

/// What [`Listing::scan_every_file`] hands each file to: its path as the disk
/// spells it, its length, and the digest of its bytes (`None` for a placeholder).
pub type EveryFile<'a> = dyn FnMut(&[u8], u64, Option<&str>) + 'a;

/// One file of a listing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub len: u64,
    /// blake3 in hex, [`BY_NAME`] or [`NOT_DOWNLOADED`].
    pub digest: String,
}

/// The content of a project folder. See the module docs for what is in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    /// Every file, by its path under the project folder, `/`-separated, as the
    /// disk spells it.
    pub files: BTreeMap<String, Entry>,
    /// Every `resources/<uid>` folder.
    pub stored: BTreeSet<String>,
}

/// How a folder differs from a listing: paths, sorted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diff {
    /// On disk, not in the listing.
    pub added: Vec<String>,
    /// In the listing, not on disk.
    pub removed: Vec<String>,
    /// In both, with another content.
    pub changed: Vec<String>,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }

    /// How many paths differ.
    pub fn count(&self) -> usize {
        self.added.len() + self.removed.len() + self.changed.len()
    }

    /// Every path that differs, sorted.
    pub fn paths(&self) -> Vec<&str> {
        let mut all: Vec<&str> = self
            .added
            .iter()
            .chain(&self.removed)
            .chain(&self.changed)
            .map(String::as_str)
            .collect();
        all.sort_unstable();
        all
    }
}

/// Whether the entry named `name` is left out of every listing (see the module
/// docs). `at_root` is whether it sits directly in the project folder.
pub fn is_left_out(name: &str, at_root: bool) -> bool {
    name.starts_with('.')
        || crate::sync_names::is_litter(name)
        || name.starts_with("~$")
        || name.ends_with('~')
        || (at_root && name == crate::seal::SEAL_NAME)
}

/// The path under the project folder of the stored-file folder `rel` lies in:
/// `resources/<uid>/report.pdf` gives `resources/<uid>`.
fn stored_folder(rel: &str) -> Option<&str> {
    let rest = rel.strip_prefix(RESOURCES_DIR)?.strip_prefix('/')?;
    let end = rest.find('/')?;
    Some(&rel[..RESOURCES_DIR.len() + 1 + end])
}

/// Whether the file at `rel` is told by its name and length.
fn told_by_name(rel: &str) -> bool {
    rel.strip_prefix(ASSETS_DIR)
        .and_then(|rest| rest.strip_prefix('/'))
        .is_some_and(|name| !name.contains('/'))
}

/// `path` under `root` as a listing spells it, or `None` for a path not under
/// `root`.
pub fn rel_of(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(parts.join("/"))
}

/// Where the listing path `rel` is on disk under `root`.
pub fn path_of(root: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .fold(root.to_path_buf(), |at, part| at.join(part))
}

/// Whether a listing would hold `rel` at all.
pub fn is_listed(rel: &str) -> bool {
    let mut parts = rel.split('/').peekable();
    let mut first = true;
    while let Some(part) = parts.next() {
        let last = parts.peek().is_none();
        if is_left_out(part, first && last) {
            return false;
        }
        first = false;
    }
    stored_folder(rel).is_none()
}

/// What the file at `path` (listed as `rel`) is, from metadata already read.
fn entry_from(path: &Path, rel: &str, md: &std::fs::Metadata) -> io::Result<Option<Entry>> {
    entry_for(path, rel, md, crate::disk_state::is_dataless(md), false)
}

/// [`entry_from`], told whether the file is a placeholder, and whether one is
/// to be fetched: reading a placeholder is what makes a sync service bring its
/// data down. One that cannot be read then (no network) stays
/// [`NOT_DOWNLOADED`].
fn entry_for(
    path: &Path,
    rel: &str,
    md: &std::fs::Metadata,
    dataless: bool,
    fetch: bool,
) -> io::Result<Option<Entry>> {
    if dataless {
        let cloud = Entry {
            len: md.len(),
            digest: NOT_DOWNLOADED.to_string(),
        };
        if !fetch {
            return Ok(Some(cloud));
        }
        let read = std::fs::File::open(path).and_then(crate::disk_state::digest_reader);
        return Ok(Some(match read {
            Ok((_, len)) if told_by_name(rel) => Entry {
                len,
                digest: BY_NAME.to_string(),
            },
            Ok((digest, len)) => Entry { len, digest },
            Err(_) => cloud,
        }));
    }
    if told_by_name(rel) {
        return Ok(Some(Entry {
            len: md.len(),
            digest: BY_NAME.to_string(),
        }));
    }
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        // Gone since it was listed: the same answer as never there.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let (digest, len) = crate::disk_state::digest_reader(file)?;
    Ok(Some(Entry { len, digest }))
}

/// What is at the listing path `rel` under `root` now: `None` for nothing, a
/// folder or a link. An error is a file that is there and cannot be read.
pub fn entry_at(root: &Path, rel: &str) -> io::Result<Option<Entry>> {
    let path = path_of(root, rel);
    let md = match std::fs::symlink_metadata(&path) {
        Ok(md) => md,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    if !md.is_file() {
        return Ok(None);
    }
    entry_from(&path, rel, &md)
}

/// The entry a file holding `bytes` at `rel` has.
pub fn entry_of_bytes(rel: &str, bytes: &[u8]) -> Entry {
    Entry {
        len: bytes.len() as u64,
        digest: if told_by_name(rel) {
            BY_NAME.to_string()
        } else {
            blake3::hash(bytes).to_hex().to_string()
        },
    }
}

/// Walk the project folder `root`, handing `visit` every listed file with its
/// metadata, and collecting the stored-file folders.
fn walk(
    root: &Path,
    mut visit: impl FnMut(String, &Path, &std::fs::Metadata) -> io::Result<()>,
) -> io::Result<BTreeSet<String>> {
    let mut stored = BTreeSet::new();
    let mut pending = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = pending.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            // A folder removed while the walk was on its way to it.
            Err(e) if e.kind() == io::ErrorKind::NotFound && !prefix.is_empty() => continue,
            Err(e) => return Err(e),
        };
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_left_out(&name, prefix.is_empty()) {
                continue;
            }
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            // Not followed: a link is neither a file nor a folder here.
            let md = match entry.metadata() {
                Ok(md) => md,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            if md.is_dir() {
                if prefix == RESOURCES_DIR {
                    // Listed as a folder; what is inside is not (module docs).
                    stored.insert(rel);
                } else {
                    pending.push((entry.path(), rel));
                }
            } else if md.is_file() {
                visit(rel, &entry.path(), &md)?;
            }
        }
    }
    Ok(stored)
}

/// A folder as seen without reading a file: enough to say that nothing was
/// touched since an earlier glance, never that two folders hold the same.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Glance {
    files: BTreeMap<String, (u64, Option<std::time::SystemTime>)>,
    stored: BTreeSet<String>,
}

impl Glance {
    /// Glance at the project folder `root`.
    pub fn take(root: &Path) -> io::Result<Glance> {
        let mut files = BTreeMap::new();
        let stored = walk(root, |rel, _, md| {
            files.insert(rel, (md.len(), md.modified().ok()));
            Ok(())
        })?;
        Ok(Glance { files, stored })
    }

    /// When the file touched last was touched.
    pub fn latest(&self) -> Option<std::time::SystemTime> {
        self.files.values().filter_map(|(_, at)| *at).max()
    }
}

impl Listing {
    /// List the project folder `root`, reading every file a listing tells by
    /// its content. An error is the folder, or a file in it, that cannot be
    /// read.
    pub fn scan(root: &Path) -> io::Result<Listing> {
        let mut files = BTreeMap::new();
        let stored = walk(root, |rel, path, md| {
            if let Some(entry) = entry_from(path, &rel, md)? {
                files.insert(rel, entry);
            }
            Ok(())
        })?;
        Ok(Listing { files, stored })
    }

    /// [`Self::scan`], reading each file once for the listing and for `every`,
    /// and looking at `stop` before each file and every
    /// [`crate::disk_state::READ_STEP`] bytes: once `stop` says so, it ends with
    /// an error [`crate::disk_state::is_stopped`] tells.
    ///
    /// `every` is handed each regular file under `root`, at any depth, whatever
    /// its name and whether or not a listing holds it (hidden, litter, the seal,
    /// what is inside a stored file's folder), in no set order: its path under
    /// `root`, its components joined by `/` as the disk spells them
    /// (`OsStr::as_encoded_bytes`), its length, and the blake3 of its bytes in
    /// hex, or `None` for a file or a folder whose data is not on this computer,
    /// which is neither read nor entered. Symbolic links are neither followed
    /// nor handed over.
    ///
    /// The listing is the one [`Self::scan`] gives: a file a listing tells by
    /// its name is read for `every` and still listed by its name.
    pub fn scan_every_file(
        root: &Path,
        stop: &dyn Fn() -> bool,
        every: &mut EveryFile<'_>,
    ) -> io::Result<Listing> {
        let mut files = BTreeMap::new();
        let mut stored = BTreeSet::new();
        // A folder, its path as a listing spells it, and as the disk does.
        let mut pending = vec![(root.to_path_buf(), String::new(), Vec::new())];
        while let Some((dir, prefix, raw)) = pending.pop() {
            if stop() {
                return Err(crate::disk_state::stopped());
            }
            let entries = match std::fs::read_dir(&dir) {
                Ok(entries) => entries,
                // A folder removed while the walk was on its way to it.
                Err(e) if e.kind() == io::ErrorKind::NotFound && !prefix.is_empty() => continue,
                Err(e) => return Err(e),
            };
            for entry in entries {
                let entry = entry?;
                let name = entry.file_name();
                let rel = if prefix.is_empty() {
                    name.to_string_lossy().into_owned()
                } else {
                    format!("{prefix}/{}", name.to_string_lossy())
                };
                let mut raw_rel = raw.clone();
                if !raw_rel.is_empty() {
                    raw_rel.push(b'/');
                }
                raw_rel.extend_from_slice(name.as_encoded_bytes());
                // Not followed: a link is neither a file nor a folder here.
                let md = match entry.metadata() {
                    Ok(md) => md,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(e),
                };
                let listed = is_listed(&rel);
                if md.is_dir() {
                    if listed && prefix == RESOURCES_DIR {
                        stored.insert(rel.clone());
                    }
                    if crate::disk_state::is_dataless(&md) {
                        every(&raw_rel, 0, None);
                        continue;
                    }
                    pending.push((entry.path(), rel, raw_rel));
                } else if md.is_file() {
                    if stop() {
                        return Err(crate::disk_state::stopped());
                    }
                    if crate::disk_state::is_dataless(&md) {
                        every(&raw_rel, md.len(), None);
                        if listed {
                            files.insert(
                                rel,
                                Entry {
                                    len: md.len(),
                                    digest: NOT_DOWNLOADED.to_string(),
                                },
                            );
                        }
                        continue;
                    }
                    let read = std::fs::File::open(entry.path())
                        .and_then(|file| crate::disk_state::digest_reader_until(file, stop));
                    let (digest, len) = match read {
                        Ok(read) => read,
                        // Gone since it was listed: the same answer as never there.
                        Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                        Err(e) => return Err(e),
                    };
                    every(&raw_rel, len, Some(&digest));
                    if listed {
                        let digest = if told_by_name(&rel) {
                            BY_NAME.to_string()
                        } else {
                            digest
                        };
                        files.insert(rel, Entry { len, digest });
                    }
                }
            }
        }
        Ok(Listing { files, stored })
    }

    /// [`Self::scan`] for a project that is being **opened**: a file whose data
    /// is still in the cloud is read, which brings it down, and is listed as
    /// not downloaded only when that fails.
    ///
    /// A sync service that keeps files online until they are used (Nextcloud
    /// and iCloud on macOS, OneDrive on Windows) hands a whole project over as
    /// placeholders. Opening the project is using it: measured with Nextcloud
    /// on macOS, a folder of 133 files arrived as 133 placeholders, each
    /// fetched by its first read. Only an open does this. A look between two
    /// saves never fetches: it runs unasked, every few seconds.
    pub fn scan_fetching(root: &Path) -> io::Result<Listing> {
        let mut files = BTreeMap::new();
        let stored = walk(root, |rel, path, md| {
            let dataless = crate::disk_state::is_dataless(md);
            if let Some(entry) = entry_for(path, &rel, md, dataless, true)? {
                files.insert(rel, entry);
            }
            Ok(())
        })?;
        Ok(Listing { files, stored })
    }

    /// How `disk`, a later listing of the same folder, differs from this one.
    pub fn diff(&self, disk: &Listing) -> Diff {
        let mut diff = Diff::default();
        for (rel, entry) in &disk.files {
            match self.files.get(rel) {
                None => diff.added.push(rel.clone()),
                Some(known) if known != entry => diff.changed.push(rel.clone()),
                Some(_) => {}
            }
        }
        for rel in self.files.keys() {
            if !disk.files.contains_key(rel) {
                diff.removed.push(rel.clone());
            }
        }
        diff.added
            .extend(disk.stored.difference(&self.stored).cloned());
        diff.removed
            .extend(self.stored.difference(&disk.stored).cloned());
        diff.added.sort_unstable();
        diff.removed.sort_unstable();
        diff
    }

    /// The files whose data is not on this computer.
    pub fn not_downloaded(&self) -> Vec<&str> {
        self.files
            .iter()
            .filter(|(_, entry)| entry.digest == NOT_DOWNLOADED)
            .map(|(rel, _)| rel.as_str())
            .collect()
    }

    /// The files whose name bears a mark no writer gives: a copy a sync
    /// service kept because two computers changed the same file.
    pub fn sync_marked(&self) -> Vec<&str> {
        self.files
            .keys()
            .filter(|rel| {
                let base = rel.rsplit('/').next().unwrap_or(rel);
                crate::sync_names::conflict_original(base)
                    .is_some_and(|(scheme, _)| scheme.is_unmistakable())
            })
            .map(String::as_str)
            .collect()
    }

    /// How many files and stored-file folders it holds.
    pub fn len(&self) -> usize {
        self.files.len() + self.stored.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.stored.is_empty()
    }
}

// ── What this process wrote outside a save ──────────────────────────────────

/// What this process wrote at a path: the file's length and blake3 (hex).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnWrite {
    pub len: u64,
    pub digest: String,
}

/// Path → the file written there, or `None` for a folder.
type OwnWrites = BTreeMap<PathBuf, Option<OwnWrite>>;

fn own_write_at(path: &Path) -> Option<OwnWrite> {
    let md = std::fs::symlink_metadata(path).ok()?;
    if !md.is_file() {
        return None;
    }
    let (digest, len) = crate::disk_state::digest_reader(std::fs::File::open(path).ok()?).ok()?;
    Some(OwnWrite { len, digest })
}

fn own_writes() -> std::sync::MutexGuard<'static, OwnWrites> {
    static SET: std::sync::OnceLock<std::sync::Mutex<OwnWrites>> = std::sync::OnceLock::new();
    SET.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// `path` with its folder resolved, so that two spellings of one place are one.
fn resolved(path: &Path) -> PathBuf {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => std::fs::canonicalize(parent)
            .map(|parent| parent.join(name))
            .unwrap_or_else(|_| path.to_path_buf()),
        _ => path.to_path_buf(),
    }
}

/// Record that this process has just written the file, or made the folder, at
/// `path`, outside a save: a picture pasted into a project's `assets/`, a
/// stored file's folder in its `resources/`.
///
/// A project in the folder shape keeps those in its own folder, so they are
/// there before the save that names them, and a save finding a file its
/// session does not know would otherwise take it for another computer's. The
/// save asks [`own_writes_under`]. Recorded whatever the project's shape: the
/// writer of a picture does not know it, and a path under no project folder is
/// never asked for.
///
/// The record says what was written, not only where: a file of other bytes
/// found there later is not this process's, whatever its length. And it is used once: the save that
/// takes the file into what its session knows drops it
/// ([`forget_own_write`]), so the same name arriving again from another
/// computer, after this session removed its own, is not excused.
pub fn note_own_write(path: &Path) {
    let written = own_write_at(path);
    own_writes().insert(resolved(path), written);
}

/// `root` as the records spell it, and as given: a folder that is gone does
/// not resolve, and its records were made while it did.
fn roots(root: &Path) -> [PathBuf; 2] {
    [
        std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf()),
        root.to_path_buf(),
    ]
}

/// The paths recorded by [`note_own_write`] under the project folder `root`, as
/// a listing spells them, each with the file written (`None` for a folder).
pub fn own_writes_under(root: &Path) -> BTreeMap<String, Option<OwnWrite>> {
    let roots = roots(root);
    own_writes()
        .iter()
        .filter_map(|(path, len)| {
            let rel = roots.iter().find_map(|root| rel_of(root, path))?;
            (!rel.is_empty()).then(|| (rel, len.clone()))
        })
        .collect()
}

/// Whether what the project folder `root` holds at `rel` (`disk` is its
/// listing) is what `own` recorded this process writing there: the folder, or
/// a file of those very bytes. The length is asked of the listing first; the
/// file is read only when it agrees.
pub fn is_own_write(
    root: &Path,
    own: &BTreeMap<String, Option<OwnWrite>>,
    disk: &Listing,
    rel: &str,
) -> bool {
    match own.get(rel) {
        Some(Some(written)) => {
            disk.files
                .get(rel)
                .is_some_and(|entry| entry.len == written.len)
                && own_write_at(&path_of(root, rel)).as_ref() == Some(written)
        }
        Some(None) => disk.stored.contains(rel),
        None => false,
    }
}

/// Forget the record of `path`: a save has taken it into what its session
/// knows, or the write it stood for was undone.
pub fn forget_own_write(path: &Path) {
    own_writes().remove(&resolved(path));
}

/// Forget the records under `root`: its project is closed. And those of paths
/// that are known to be gone, under any project: what was written there is no
/// more, and a record left behind would excuse whatever takes the name next.
/// A path that merely cannot be looked at (a volume asleep, a refusal) keeps
/// its record: it may be another open project's picture, not yet saved.
pub fn forget_own_writes(root: &Path) {
    let roots = roots(root);
    own_writes().retain(|path, _| {
        !roots.iter().any(|root| path.starts_with(root))
            && !matches!(
                std::fs::symlink_metadata(path),
                Err(e) if e.kind() == io::ErrorKind::NotFound
            )
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let path = path_of(root, rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn folder() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "project.skrib", b"manifest");
        put(dir.path(), "binders/00-book/items.ron", b"items");
        put(dir.path(), "binders/00-book/text/1-one.djot", b"one");
        put(dir.path(), "assets/abcdef.png", b"\x89PNG....");
        put(
            dir.path(),
            "resources/11111111-1111-1111-1111-111111111111/report.pdf",
            b"%PDF",
        );
        dir
    }

    /// One pass gives the listing a scan gives, and every file under the
    /// folder, whatever a listing leaves out, each with the digest of its bytes.
    #[test]
    fn one_pass_lists_the_project_and_hands_over_every_file() {
        let dir = folder();
        put(dir.path(), ".git/HEAD", b"ref");
        put(dir.path(), ".DS_Store", b"x");
        put(dir.path(), "seal.ron", b"seal");
        put(dir.path(), "resources/.tmp/partial", b"p");
        let mut every = Vec::new();
        let listing = Listing::scan_every_file(dir.path(), &|| false, &mut |rel, len, digest| {
            every.push((
                String::from_utf8(rel.to_vec()).unwrap(),
                len,
                digest.map(str::to_string),
            ))
        })
        .unwrap();
        assert_eq!(listing, Listing::scan(dir.path()).unwrap());
        every.sort();
        let names: Vec<&str> = every.iter().map(|(rel, _, _)| rel.as_str()).collect();
        assert_eq!(
            names,
            [
                ".DS_Store",
                ".git/HEAD",
                "assets/abcdef.png",
                "binders/00-book/items.ron",
                "binders/00-book/text/1-one.djot",
                "project.skrib",
                "resources/.tmp/partial",
                "resources/11111111-1111-1111-1111-111111111111/report.pdf",
                "seal.ron",
            ]
        );
        let png = every
            .iter()
            .find(|(rel, _, _)| rel == "assets/abcdef.png")
            .unwrap();
        assert_eq!(
            png.2.as_deref(),
            Some(blake3::hash(b"\x89PNG....").to_hex().as_str()),
            "read for every file, though listed by its name"
        );
        assert_eq!(png.1, 8);

        let looks = std::cell::Cell::new(0);
        let e = Listing::scan_every_file(
            dir.path(),
            &|| {
                looks.set(looks.get() + 1);
                looks.get() > 3
            },
            &mut |_, _, _| {},
        )
        .unwrap_err();
        assert!(crate::disk_state::is_stopped(&e), "{e}");
    }

    #[test]
    fn a_listing_holds_the_project_s_files_and_nothing_else() {
        let dir = folder();
        put(dir.path(), ".git/HEAD", b"ref");
        put(dir.path(), ".DS_Store", b"x");
        put(dir.path(), "binders/00-book/text/._1-one.djot", b"x");
        put(dir.path(), "binders/00-book/text/.~skrib-ab12cd.tmp", b"x");
        put(dir.path(), "binders/.set-aside-00-book/items.ron", b"x");
        put(dir.path(), "binders/00-book/text/1-one.djot~", b"x");
        put(dir.path(), "seal.ron", b"x");
        let listing = Listing::scan(dir.path()).unwrap();
        let names: Vec<&str> = listing.files.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "assets/abcdef.png",
                "binders/00-book/items.ron",
                "binders/00-book/text/1-one.djot",
                "project.skrib",
            ]
        );
        assert_eq!(
            listing.stored.iter().collect::<Vec<_>>(),
            ["resources/11111111-1111-1111-1111-111111111111"]
        );
        for rel in listing.files.keys() {
            assert!(is_listed(rel), "{rel}");
        }
        assert!(!is_listed("seal.ron"));
        assert!(
            is_listed("binders/00-book/seal.ron"),
            "the seal is the root's"
        );
        assert!(!is_listed("binders/.set-aside-00-book/items.ron"));
        assert!(!is_listed(
            "resources/11111111-1111-1111-1111-111111111111/report.pdf"
        ));
    }

    #[test]
    fn a_file_is_told_by_its_bytes_and_a_picture_by_its_name() {
        let dir = folder();
        let listing = Listing::scan(dir.path()).unwrap();
        assert_eq!(
            listing.files["binders/00-book/text/1-one.djot"],
            entry_of_bytes("binders/00-book/text/1-one.djot", b"one")
        );
        assert_eq!(listing.files["assets/abcdef.png"].digest, BY_NAME);
        assert_eq!(
            entry_at(dir.path(), "binders/00-book/text/1-one.djot").unwrap(),
            Some(entry_of_bytes("x.djot", b"one"))
        );
        assert_eq!(entry_at(dir.path(), "binders/nothing.djot").unwrap(), None);
        assert_eq!(entry_at(dir.path(), "binders").unwrap(), None);
    }

    #[test]
    fn every_kind_of_difference_is_named() {
        let dir = folder();
        let before = Listing::scan(dir.path()).unwrap();
        assert!(before.diff(&before).is_empty());

        put(dir.path(), "binders/00-book/text/1-one.djot", b"ONE");
        put(dir.path(), "binders/00-book/text/2-two.djot", b"two");
        std::fs::remove_file(dir.path().join("binders/00-book/items.ron")).unwrap();
        put(
            dir.path(),
            "resources/22222222-2222-2222-2222-222222222222/a.txt",
            b"a",
        );
        let after = Listing::scan(dir.path()).unwrap();
        let diff = before.diff(&after);
        assert_eq!(
            diff.added,
            [
                "binders/00-book/text/2-two.djot",
                "resources/22222222-2222-2222-2222-222222222222"
            ]
        );
        assert_eq!(diff.removed, ["binders/00-book/items.ron"]);
        assert_eq!(diff.changed, ["binders/00-book/text/1-one.djot"]);
        assert_eq!(diff.count(), 4);
    }

    #[test]
    fn a_stored_file_edited_in_place_is_no_difference() {
        let dir = folder();
        let before = Listing::scan(dir.path()).unwrap();
        put(
            dir.path(),
            "resources/11111111-1111-1111-1111-111111111111/report.pdf",
            b"%PDF edited by another application",
        );
        put(
            dir.path(),
            "resources/11111111-1111-1111-1111-111111111111/.~lock.report.pdf#",
            b"",
        );
        assert!(before.diff(&Listing::scan(dir.path()).unwrap()).is_empty());
    }

    #[test]
    fn a_sync_service_s_copy_is_found_by_its_name() {
        let dir = folder();
        put(
            dir.path(),
            "binders/00-book/text/1-one (conflicted copy 2026-12-07 140200).djot",
            b"theirs",
        );
        put(
            dir.path(),
            "binders/00-book/text/1-one (1).djot",
            b"a draft",
        );
        let listing = Listing::scan(dir.path()).unwrap();
        assert_eq!(
            listing.sync_marked(),
            ["binders/00-book/text/1-one (conflicted copy 2026-12-07 140200).djot"]
        );
    }

    #[test]
    fn a_glance_moves_when_a_file_does() {
        let dir = folder();
        let first = Glance::take(dir.path()).unwrap();
        assert_eq!(first, Glance::take(dir.path()).unwrap());
        put(
            dir.path(),
            "binders/00-book/text/1-one.djot",
            b"longer than before",
        );
        assert_ne!(first, Glance::take(dir.path()).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_not_listed_and_not_followed() {
        let dir = folder();
        let outside = tempfile::tempdir().unwrap();
        put(outside.path(), "secret.djot", b"elsewhere");
        std::os::unix::fs::symlink(
            outside.path().join("secret.djot"),
            dir.path().join("binders/00-book/text/9-link.djot"),
        )
        .unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("binders/99-linked")).unwrap();
        let listing = Listing::scan(dir.path()).unwrap();
        assert!(listing.files.keys().all(|rel| !rel.contains("link")));
        assert_eq!(
            entry_at(dir.path(), "binders/00-book/text/9-link.djot").unwrap(),
            None
        );
    }

    #[test]
    fn what_this_process_wrote_is_found_under_its_project_and_no_other() {
        let dir = folder();
        let other = folder();
        let picture = dir.path().join("assets/0011.png");
        put(dir.path(), "assets/0011.png", b"png");
        note_own_write(&picture);
        let stored = dir
            .path()
            .join("resources/33333333-3333-3333-3333-333333333333");
        std::fs::create_dir_all(&stored).unwrap();
        note_own_write(&stored);
        let own = own_writes_under(dir.path());
        assert_eq!(
            own.clone().into_iter().collect::<Vec<_>>(),
            [
                (
                    "assets/0011.png".to_string(),
                    Some(OwnWrite {
                        len: 3,
                        digest: blake3::hash(b"png").to_hex().to_string()
                    })
                ),
                (
                    "resources/33333333-3333-3333-3333-333333333333".to_string(),
                    None
                )
            ]
        );
        assert!(own_writes_under(other.path()).is_empty());
        let disk = Listing::scan(dir.path()).unwrap();
        assert!(is_own_write(dir.path(), &own, &disk, "assets/0011.png"));
        assert!(is_own_write(
            dir.path(),
            &own,
            &disk,
            "resources/33333333-3333-3333-3333-333333333333"
        ));
        assert!(!is_own_write(dir.path(), &own, &disk, "assets/0022.png"));
        forget_own_writes(dir.path());
        assert!(own_writes_under(dir.path()).is_empty());
    }

    #[test]
    fn a_record_excuses_the_file_written_and_no_other_under_its_name() {
        let dir = folder();
        let picture = dir.path().join("assets/0033.png");
        put(dir.path(), "assets/0033.png", b"png");
        note_own_write(&picture);
        let own = own_writes_under(dir.path());
        // Another computer's file of that name, of another length.
        put(dir.path(), "assets/0033.png", b"another picture");
        let disk = Listing::scan(dir.path()).unwrap();
        assert!(!is_own_write(dir.path(), &own, &disk, "assets/0033.png"));
        // And one of the same length: a picture's listing says its name and
        // its length, so only the bytes tell them apart.
        put(dir.path(), "assets/0033.png", b"gif");
        let disk = Listing::scan(dir.path()).unwrap();
        assert!(!is_own_write(dir.path(), &own, &disk, "assets/0033.png"));
        put(dir.path(), "assets/0033.png", b"png");
        assert!(is_own_write(dir.path(), &own, &disk, "assets/0033.png"));
        // Taken by a save: the record is used.
        forget_own_write(&picture);
        assert!(own_writes_under(dir.path()).is_empty());
    }

    #[test]
    fn the_records_of_a_folder_that_is_gone_are_forgotten_with_it() {
        let dir = folder();
        let root = dir.path().join("Novel");
        put(&root, "assets/0044.png", b"png");
        note_own_write(&root.join("assets/0044.png"));
        assert_eq!(own_writes_under(&root).len(), 1);
        std::fs::remove_dir_all(&root).unwrap();
        forget_own_writes(&root);
        assert!(own_writes_under(&root).is_empty());
        // Nor is a record kept for a path that no longer exists anywhere.
        assert!(
            !own_writes()
                .keys()
                .any(|path| path.ends_with("assets/0044.png"))
        );
    }

    #[test]
    fn a_placeholder_is_fetched_only_when_asked_and_stays_one_when_it_cannot_be() {
        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().join("a.scene.djot");
        std::fs::write(&text, b"prose").unwrap();
        let md = std::fs::metadata(&text).unwrap();
        // Looked at: not read.
        let looked = entry_for(&text, "a.scene.djot", &md, true, false)
            .unwrap()
            .unwrap();
        assert_eq!(looked.digest, NOT_DOWNLOADED);
        // Opened: read, and listed by its content like any file.
        let fetched = entry_for(&text, "a.scene.djot", &md, true, true)
            .unwrap()
            .unwrap();
        assert_eq!(fetched, entry_of_bytes("a.scene.djot", b"prose"));
        // A picture is told by its name once it is here.
        let picture = entry_for(&text, "assets/0123.png", &md, true, true)
            .unwrap()
            .unwrap();
        assert_eq!(picture.digest, BY_NAME);
        // One that cannot be fetched is still in the cloud, not an error.
        let gone = dir.path().join("gone.scene.djot");
        let unfetched = entry_for(&gone, "gone.scene.djot", &md, true, true)
            .unwrap()
            .unwrap();
        assert_eq!(unfetched.digest, NOT_DOWNLOADED);
    }
}
