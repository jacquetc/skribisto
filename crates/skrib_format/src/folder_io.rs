// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Exploded-folder read/write. Writes are atomic (tmp + rename), manifest-last
//! (the `project.skrib` is the commit point), and **diff-minimal**: a blob is
//! only touched when its bytes actually change, and orphaned blobs/dirs are
//! pruned — so an exploded project under git shows a tight diff.
//!
//! Every path a manifest names is resolved through [`super::locate`], on both the
//! read and the write side, and every prune compares names by NFC form: a folder
//! that crossed a Unicode-normalisation boundary (a sync client, HFS+) still opens,
//! and a save into it edits the files as they are spelled rather than writing twins.
//!
//! # Symbolic links
//!
//! A folder project can arrive from anywhere (a shared drive, an archive that keeps
//! links, a synchronised folder), and a link inside it can point at any file on the
//! disk. Whatever the reader takes in travels on: into the zip a Save As writes, into a
//! backup, into the copy a writer sends. So no file of the project is read through a
//! link, the file itself or any folder between the project folder and it
//! ([`crate::media::passes_through_link`]). The project folder itself is not judged:
//! the writer may well keep their books behind a link of their own.
//!
//! What a linked file gets depends on what leaving it out would cost:
//!
//! * **Refused, the project does not open**: `project.skrib`, every work-level `.ron`
//!   list, a binder's `items.ron`, a prose file, a footnote list, a note template's
//!   body. Each holds the writer's own words or the structure that places them. Left
//!   out, the book would open with a scene empty or a list gone, look like data loss,
//!   and the next autosave would write that loss into the project within seconds. A
//!   refusal names the file and keeps everything on disk as it is.
//! * **Left out, and said on stderr**: a comment list, the history index and its
//!   blobs, a stored resource's file, a picture, a file this build does not model.
//!   Each is something the format already reads as possibly absent (no comments yet, a
//!   thinned history, a resource shown as missing, a dropped picture row, nothing to
//!   carry), so the book opens whole. The link itself is never followed and nothing
//!   behind it is touched: a later save replaces it or prunes the link alone.
//!
//! The writer never writes through a link either. A link met on the way to a file it
//! writes, the file or a folder above it, is removed and a real folder or file written
//! in its place, by the same temporary file and rename as every write here; whatever
//! the link pointed at is left exactly as it was. A prune never lists a folder reached
//! through a link, so it cannot delete files elsewhere on the disk.

use anyhow::{Context, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::binder_lists::Found;
use super::bundle::*;
use super::folder_state::{Entry, Listing};
use super::history::{HISTORY_DIR, HISTORY_INDEX, blob_relpath};
use super::locate::{Locator, nfc};
use super::migration::COMMENT_BODIES_ARE_DJOT_FROM;
use super::seal::{Seal, SealState};
use super::shape::MANIFEST_NAME;
use super::slug::{ASSETS_DIR, TEMPLATES_DIR, binder_dir_name};
use super::two_numberings::{Links, Lists};
use super::version_gate::compute_min_read_version;
use super::writer::{discard, persist_durably};

/// Asked before each file or folder a save writes, renames or removes: only the tests of
/// a save cut short make it fail (see `cut_short`).
#[cfg(any(test, feature = "test-cuts"))]
pub(crate) use super::cut_short::step;
#[cfg(not(any(test, feature = "test-cuts")))]
#[inline]
pub(crate) fn step() -> std::io::Result<()> {
    Ok(())
}

/// How every list of a project is laid out. Lines end the same way whatever system
/// writes them: RON's own default is another on Windows, and a project two computers
/// share had all its lists written again by each in turn.
pub(crate) fn ron_layout() -> ron::ser::PrettyConfig {
    ron::ser::PrettyConfig::new().new_line("\n")
}

pub(crate) fn to_ron<T: Serialize>(value: &T) -> Result<String> {
    let cfg = ron_layout().struct_names(true);
    let mut s = ron::ser::to_string_pretty(value, cfg)?;
    s.push('\n');
    Ok(s)
}

fn from_ron<T: DeserializeOwned>(text: &str, what: &str) -> Result<T> {
    ron::from_str(text).with_context(|| format!("parsing {what}"))
}

/// Make the way from the project folder `root` down to `path` the project's own before
/// anything is written there: the first symbolic link on it, a folder or `path`
/// itself, is removed, so the write that follows creates a real folder or file in its
/// place instead of following the link out of the project (see the module docs).
/// Removing a link touches nothing it points at. A `path` not under `root` is left to
/// the caller, which never builds one.
fn own_way(root: &Path, path: &Path) -> Result<()> {
    if planning() {
        return Ok(());
    }
    let Ok(rel) = path.strip_prefix(root) else {
        return Ok(());
    };
    let mut at = root.to_path_buf();
    for component in rel.components() {
        at.push(component);
        match fs::symlink_metadata(&at) {
            Ok(meta) if meta.file_type().is_symlink() => {
                eprintln!(
                    "skrib: {} is a link; it is replaced by the project's own, and what it \
                     points at is left alone",
                    at.display()
                );
                // `remove_file` takes a link to a folder on Unix; Windows wants
                // `remove_dir` for one. Neither follows the link.
                step()?;
                fs::remove_file(&at)
                    .or_else(|_| fs::remove_dir(&at))
                    .with_context(|| format!("removing the link {}", at.display()))?;
                // Everything below it is gone from the project's view, to be created.
                return Ok(());
            }
            Ok(_) => {}
            Err(_) => return Ok(()),
        }
    }
    Ok(())
}

/// [`own_way`], then create the folder `dir` of the project.
fn own_dir(root: &Path, dir: &Path) -> Result<()> {
    if planning() {
        return Ok(());
    }
    own_way(root, dir)?;
    if !dir.is_dir() {
        step()?;
    }
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))
}

/// Write `bytes` to `path`, under the project folder `root`, only if the on-disk
/// content differs. Returns whether a write happened. Uses a same-dir temp file +
/// atomic rename, in a folder of the project's own (see [`own_way`]).
pub(crate) fn write_if_changed(root: &Path, path: &Path, bytes: &[u8]) -> Result<bool> {
    if planning() {
        return Ok(false);
    }
    let spelled = door_spelling(root, path);
    let path = spelled.as_deref().unwrap_or(path);
    own_way(root, path)?;
    let entry = |rel: &str| Some(crate::folder_state::entry_of_bytes(rel, bytes));
    if let Ok(existing) = fs::read(path)
        && existing == bytes
    {
        // What the save wants there is there, whoever put it.
        door_wrote(root, path, entry, false);
        return Ok(false);
    }
    door_before_write(root, path)?;
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("no parent dir for {}", path.display()))?;
    fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    step()?;
    let mut tmp = super::writer::temp_file_in(parent)
        .with_context(|| format!("temp file in {}", parent.display()))?;
    if let Err(e) = tmp.write_all(bytes) {
        discard(tmp);
        return Err(e).with_context(|| format!("writing {}", path.display()));
    }
    persist_durably(tmp, path)?;
    door_wrote(root, path, entry, true);
    Ok(true)
}

/// Bundle-root-relative path of `path`, `/`-separated, or `None` if `path` is
/// not under `root` (or is not UTF-8). The key shape [`WorkBundle::carried`]
/// uses, and the one the prunes below compare against.
fn rel_key(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    Some(rel.to_str()?.replace('\\', "/"))
}

/// The set of paths a write is carrying through untouched, in the form the
/// prunes need: "is this file on disk one I must not delete?".
///
/// The prunes exist to remove *stale modelled* files — a renamed template's old
/// blob, a replaced image, a thinned history blob. A carried file is by
/// definition none of those: this build did not write it and cannot judge it, so
/// deleting it would be exactly the silent destruction carrying exists to stop.
struct Carried<'a> {
    root: &'a Path,
    paths: &'a BTreeMap<String, &'a CarriedFile>,
}

/// Where each carried file goes in this write, keyed as [`WorkBundle::carried`] is.
///
/// A binder's folder is named by its position and its name (`02-notes`), so a binder
/// renamed or moved gets another folder, and [`prune_binder_dirs`] removes the one it
/// had. A file carried from a binder's folder knows which binder that was
/// ([`CarriedFile::binder`]) and goes into that binder's folder of today:
/// `binders/02-notes/structure.ron` becomes `binders/01-notes/structure.ron`. One whose
/// binder is no longer in the bundle, because the writer deleted it, is not written: it
/// goes with its binder. Every other file is written where it was found.
///
/// Where a file is already found at the place another would move to, it keeps that
/// place: it is either an extension's current copy, written for the binder's folder of
/// today, or the file of the binder that holds the folder now.
///
/// Also returns the places files moved away from that nothing is written to. Most are
/// in a folder the write prunes whole, but not all: two binders of the same name that
/// swap places swap folders, and a file left behind would be read next time as the
/// other binder's.
fn place_carried(bundle: &WorkBundle) -> (BTreeMap<String, &CarriedFile>, Vec<&str>) {
    let folders: BTreeMap<uuid::Uuid, String> = bundle
        .binders
        .iter()
        .enumerate()
        .filter(|(_, bb)| !bb.binder.uid.is_nil())
        .map(|(index, bb)| (bb.binder.uid, binder_dir_name(index, &bb.binder.name)))
        .collect();
    let mut placed = BTreeMap::new();
    let mut moved = Vec::new();
    let mut left = Vec::new();
    for (rel, file) in &bundle.carried {
        let (Some(uid), Some((_, rest))) = (file.binder, super::carry::binder_folder(rel)) else {
            placed.insert(rel.clone(), file);
            continue;
        };
        let Some(folder) = folders.get(&uid) else {
            left.push(rel.as_str());
            continue;
        };
        let to = format!("binders/{folder}/{rest}");
        if nfc(&to) == nfc(rel) {
            placed.insert(rel.clone(), file);
        } else {
            moved.push((to, file));
            left.push(rel.as_str());
        }
    }
    for (to, file) in moved {
        placed.entry(to).or_insert(file);
    }
    let placed_nfc: BTreeSet<String> = placed.keys().map(|k| nfc(k)).collect();
    left.retain(|rel| !placed_nfc.contains(&nfc(rel)));
    (placed, left)
}

impl Carried<'_> {
    fn holds(&self, path: &Path) -> bool {
        rel_key(self.root, path).is_some_and(|k| self.paths.contains_key(&k))
    }
}

// ── The door ────────────────────────────────────────────────────────────────
//
// A save into a project folder that a session knows (see `folder_state`) goes
// through a door: every file it is about to replace or remove is compared, at
// that moment, with what the session knows to be there, and the save stops at
// the first one that is something else. What the save writes is recorded as it
// goes, so that the session knows the folder as the save left it, whether it
// finished or not.
//
// The same door, in its planning mode, runs a save without touching the disk
// and records what it would remove: the files no list of the project names.
//
// The door is the thread's, set for the length of one `write_folder_placing`:
// the writer's forty-odd writes and prunes reach it through the three
// primitives below (`write_if_changed`, `place`, `remove_owned`) and through
// nothing else.

/// A file of the project that is not what the session knows, met during a save.
/// The save stopped there; nothing of that file was touched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderChanged {
    /// Paths that differ, as a listing spells them.
    pub diff: crate::folder_state::Diff,
    /// How many files the folder holds, for "12 of 146".
    pub total: usize,
    /// Files whose data is not on this computer.
    pub not_downloaded: usize,
    /// Whether any file there bears a sync service's mark.
    pub sync_marked: bool,
    /// Whether the save had already written something when it stopped.
    pub partly_written: bool,
}

impl std::fmt::Display for FolderChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the project folder is not as this session knows it ({} of {} files differ)",
            self.diff.count(),
            self.total
        )
    }
}

impl std::error::Error for FolderChanged {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DoorMode {
    /// Compare before each replacement or removal, and record.
    Checked,
    /// Touch nothing; record what would be removed.
    Plan,
}

struct Door {
    root: PathBuf,
    mode: DoorMode,
    /// What the session knows to be in the folder, moved as the save goes.
    known: Listing,
    /// Files the writer chose to keep though no list names them: never removed.
    unnamed: BTreeSet<String>,
    /// Planning: what a save would remove.
    removals: Vec<String>,
    /// Whether anything was written or removed.
    touched: bool,
    /// How the folder spells what the session knows (see [`Spellings`]).
    spellings: Spellings,
}

impl Door {
    fn new(root: &Path, mode: DoorMode, known: Listing, unnamed: BTreeSet<String>) -> Door {
        Door {
            root: root.to_path_buf(),
            mode,
            spellings: Spellings::of(&known),
            known,
            unnamed,
            removals: Vec::new(),
            touched: false,
        }
    }
}

/// `name` as two spellings of one name agree: composed, lowercase. Only ever
/// a way to find a candidate; whether two names are one file is the file
/// system's to say ([`same_file`]).
fn fold(name: &str) -> String {
    nfc(&nfc(name).to_lowercase())
}

/// Whether `a` and `b` are one file or folder on disk, reached by two names.
///
/// True on a volume that looks names up without regard to case or to Unicode
/// normalisation (APFS, HFS+, NTFS, exFAT) for two spellings of one name; never
/// on a byte-exact one, where they are two files.
///
/// `false` when it cannot be told (a file that does not open): right for
/// choosing where to write, where the doubt then stops the save at the door.
/// A prune asks [`may_be_same_file`] instead.
fn same_file(a: &Path, b: &Path) -> bool {
    same_file::is_same_file(a, b).unwrap_or(false)
}

/// [`same_file`] for a prune: `true` too when it cannot be told while both
/// names are there. A file held open by a sync client or an antivirus does
/// not open for the comparison, and taken for another file it would be
/// removed: the very file the save has just written to.
fn may_be_same_file(a: &Path, b: &Path) -> bool {
    match same_file::is_same_file(a, b) {
        Ok(same) => same,
        Err(_) => fs::symlink_metadata(a).is_ok() && fs::symlink_metadata(b).is_ok(),
    }
}

/// How the folder spells the files and folders a session knows, by folded
/// path.
///
/// The writer builds a path from the project's lists, which spell names
/// composed and lowercase ([`crate::slug::slugify`]). The folder may spell the
/// same name otherwise: decomposed, because a sync client or an HFS+ volume
/// handed it over that way, or in another case. On a volume that folds names
/// the two are one file, and [`super::locate`] returns the writer's spelling
/// for it, since that spelling "exists". The listing the session knows the
/// folder by spells it as the folder does. Compared as text, the save would
/// take its own file for one it does not know and stop, or record it under a
/// second name, and a prune would remove the first as stale: the file itself.
///
/// So every path that reaches the door is first turned into the folder's own
/// spelling of it ([`Door::on_disk`]), and the write goes to that spelling:
/// nothing is renamed, which is also what a sync client handles best.
#[derive(Default)]
pub(crate) struct Spellings {
    files: std::collections::HashMap<String, Vec<String>>,
    folders: std::collections::HashMap<String, Vec<String>>,
    /// The folders, as spelled.
    exact: BTreeSet<String>,
}

impl Spellings {
    pub(crate) fn of(known: &Listing) -> Spellings {
        let mut out = Spellings::default();
        let folder = |out: &mut Spellings, rel: &str| {
            let mut at = rel;
            while !at.is_empty() && out.exact.insert(at.to_string()) {
                out.folders
                    .entry(fold(at))
                    .or_default()
                    .push(at.to_string());
                at = at.rsplit_once('/').map_or("", |(parent, _)| parent);
            }
        };
        for rel in known.files.keys() {
            out.files.entry(fold(rel)).or_default().push(rel.clone());
            if let Some((parent, _)) = rel.rsplit_once('/') {
                folder(&mut out, parent);
            }
        }
        for rel in &known.stored {
            folder(&mut out, rel);
        }
        out
    }

    /// The known folder that is `want` under another spelling, if the disk
    /// says they are one.
    fn folder(&self, want: &str, same: &dyn Fn(&str, &str) -> bool) -> Option<&String> {
        if self.exact.contains(want) {
            return None;
        }
        self.folders
            .get(&fold(want))?
            .iter()
            .find(|have| same(want, have))
    }

    /// `rel` as the folder spells it: each folder on the way, then the file.
    /// `is_known` says whether a file path is one the session knows as
    /// spelled; `same` whether two paths under the project are one on disk.
    pub(crate) fn on_disk(
        &self,
        rel: &str,
        is_known: &dyn Fn(&str) -> bool,
        same: &dyn Fn(&str, &str) -> bool,
    ) -> String {
        if is_known(rel) || (self.files.is_empty() && self.folders.is_empty()) {
            return rel.to_string();
        }
        let (parents, name) = rel.rsplit_once('/').unwrap_or(("", rel));
        let mut at = String::new();
        for part in parents.split('/').filter(|part| !part.is_empty()) {
            let want = if at.is_empty() {
                part.to_string()
            } else {
                format!("{at}/{part}")
            };
            at = self.folder(&want, same).cloned().unwrap_or(want);
        }
        let want = if at.is_empty() {
            name.to_string()
        } else {
            format!("{at}/{name}")
        };
        if is_known(&want) {
            return want;
        }
        self.files
            .get(&fold(&want))
            .and_then(|spelled| spelled.iter().find(|have| same(&want, have)))
            .cloned()
            .unwrap_or(want)
    }
}

/// `rel`, a path under the project folder `root`, as the folder itself spells
/// it: each part replaced by the directory entry that is the same file under
/// another case or normalisation, where there is one. Reads each folder on
/// the way, so only for the few paths a planned save would remove; a save
/// under a checking door asks its listing instead ([`Spellings`]).
fn spelling_on_disk(root: &Path, rel: &str) -> String {
    let mut at = root.to_path_buf();
    let mut spelled: Vec<String> = Vec::new();
    for part in rel.split('/') {
        let wanted = at.join(part);
        let names: Vec<String> = fs::read_dir(&at)
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        let folded = fold(part);
        let name = if names.iter().any(|name| name == part) {
            part.to_string()
        } else {
            names
                .into_iter()
                .find(|name| fold(name) == folded && same_file(&at.join(name), &wanted))
                .unwrap_or_else(|| part.to_string())
        };
        at.push(&name);
        spelled.push(name);
    }
    spelled.join("/")
}

/// `path`, under the project folder `root`, as the folder spells it, when the
/// thread's door knows it under another spelling than the writer's. `None`
/// for a path to use as it is: no door, a planning door, or nothing to change.
fn door_spelling(root: &Path, path: &Path) -> Option<PathBuf> {
    DOOR.with(|d| {
        let d = d.borrow();
        let door = d
            .as_ref()
            .filter(|door| door.root == root && door.mode == DoorMode::Checked)?;
        let rel = crate::folder_state::rel_of(root, path)?;
        let spelled =
            door.spellings
                .on_disk(&rel, &|rel| door.known.files.contains_key(rel), &|a, b| {
                    same_file(
                        &crate::folder_state::path_of(root, a),
                        &crate::folder_state::path_of(root, b),
                    )
                });
        (spelled != rel).then(|| crate::folder_state::path_of(root, &spelled))
    })
}

thread_local! {
    static DOOR: std::cell::RefCell<Option<Door>> = const { std::cell::RefCell::new(None) };
}

/// Sets the thread's door and takes it back when dropped, whatever way the
/// write ends.
struct DoorSet;

impl DoorSet {
    fn new(door: Door) -> DoorSet {
        DOOR.with(|d| *d.borrow_mut() = Some(door));
        DoorSet
    }

    fn take(self) -> Option<Door> {
        DOOR.with(|d| d.borrow_mut().take())
    }
}

impl Drop for DoorSet {
    fn drop(&mut self) {
        DOOR.with(|d| *d.borrow_mut() = None);
    }
}

/// Whether the thread's door is planning: nothing may touch the disk.
fn planning() -> bool {
    DOOR.with(|d| {
        d.borrow()
            .as_ref()
            .is_some_and(|door| door.mode == DoorMode::Plan)
    })
}

fn changed_at(door: &Door, rel: &str) -> anyhow::Error {
    let mut diff = crate::folder_state::Diff::default();
    diff.changed.push(rel.to_string());
    anyhow::Error::new(FolderChanged {
        diff,
        total: door.known.len(),
        not_downloaded: 0,
        sync_marked: false,
        partly_written: door.touched,
    })
}

/// Before `path` is replaced: under a checking door, what is there must be what
/// the session knows to be there (nothing, for a file it does not know).
fn door_before_write(root: &Path, path: &Path) -> Result<()> {
    DOOR.with(|d| {
        let d = d.borrow();
        let Some(door) = d.as_ref().filter(|door| door.root == root) else {
            return Ok(());
        };
        let Some(rel) = crate::folder_state::rel_of(root, path) else {
            return Ok(());
        };
        if !crate::folder_state::is_listed(&rel) {
            return Ok(());
        }
        let now = crate::folder_state::entry_at(root, &rel)
            .with_context(|| format!("reading {}", path.display()))?;
        if now.as_ref() != door.known.files.get(&rel) {
            return Err(changed_at(door, &rel));
        }
        Ok(())
    })
}

/// After `path` holds `entry` by this save's doing, or was found to.
fn door_wrote(root: &Path, path: &Path, entry: impl FnOnce(&str) -> Option<Entry>, wrote: bool) {
    DOOR.with(|d| {
        let mut d = d.borrow_mut();
        let Some(door) = d.as_mut().filter(|door| door.root == root) else {
            return;
        };
        let Some(rel) = crate::folder_state::rel_of(root, path) else {
            return;
        };
        door.touched |= wrote;
        if let Some(folder) = stored_folder_of(&rel) {
            door.known.stored.insert(folder);
            return;
        }
        if !crate::folder_state::is_listed(&rel) {
            return;
        }
        if let Some(entry) = entry(&rel) {
            // A name this save has just created may not be stored as given: a
            // volume that keeps names decomposed (HFS+) hands back another
            // spelling, and the next save's listing would not find the one
            // recorded here. Only a new name with letters outside ASCII can be
            // respelled so, and only that pays the look at its folder.
            let rel = if wrote && !rel.is_ascii() && !door.known.files.contains_key(&rel) {
                spelling_on_disk(root, &rel)
            } else {
                rel
            };
            door.known.files.insert(rel, entry);
        }
    });
}

/// `resources/<uid>` for a path inside one.
fn stored_folder_of(rel: &str) -> Option<String> {
    let mut parts = rel.split('/');
    (parts.next() == Some(crate::slug::RESOURCES_DIR))
        .then(|| parts.next())
        .flatten()
        .filter(|_| parts.next().is_some())
        .map(|uid| format!("{}/{uid}", crate::slug::RESOURCES_DIR))
}

/// Remove the file `path` of the project at `root`, as every prune here does.
///
/// With no door this is `remove_file`, its failure ignored: a file that cannot
/// be removed now is met again by the next save.
///
/// Under a checking door, only a file the session knows is removed, and only
/// if it is still that file: one that is not stops the save
/// ([`FolderChanged`]). A file the session does not know is not this save's to
/// remove (a hidden file, litter, something that appeared), nor is one the
/// writer chose to keep. Under a planning door nothing is removed and the path
/// is recorded.
pub(crate) fn remove_owned(root: &Path, path: &Path) -> Result<()> {
    let spelled = door_spelling(root, path);
    let path = spelled.as_deref().unwrap_or(path);
    DOOR.with(|d| {
        let mut d = d.borrow_mut();
        let Some(door) = d.as_mut().filter(|door| door.root == root) else {
            if fs::symlink_metadata(path).is_ok() && step().is_ok() {
                fs::remove_file(path).ok();
            }
            return Ok(());
        };
        let Some(rel) = crate::folder_state::rel_of(root, path) else {
            return Ok(());
        };
        if !crate::folder_state::is_listed(&rel) || door.unnamed.contains(&rel) {
            return Ok(());
        }
        if door.mode == DoorMode::Plan {
            if fs::symlink_metadata(path).is_ok_and(|md| md.is_file()) {
                // As the folder spells it: the writer keeps these by name, and
                // the save that honours the keeping knows the folder by its
                // listing.
                door.removals.push(spelling_on_disk(root, &rel));
            }
            return Ok(());
        }
        let now = crate::folder_state::entry_at(root, &rel)
            .with_context(|| format!("reading {}", path.display()))?;
        if now.as_ref() != door.known.files.get(&rel) {
            return Err(changed_at(door, &rel));
        }
        if now.is_some() && step().is_ok() && fs::remove_file(path).is_ok() {
            door.known.files.remove(&rel);
            door.touched = true;
        }
        Ok(())
    })
}

/// What a save into a folder project must find and may do. See
/// [`write_folder_checked`].
#[derive(Debug, Clone, Default)]
pub struct FolderTerms {
    /// The folder as the session knows it. **Moved by the write** to the folder
    /// as the write left it, whether it finished or stopped half way: the
    /// session's next save compares with that.
    pub known: Listing,
    /// Files the writer chose to keep though no list names them.
    pub unnamed: BTreeSet<String>,
    /// Paths this process wrote into the folder outside a save (a picture
    /// pasted, a stored file added): found there and not in `known`, they are
    /// the session's own.
    ///
    /// Each with the file written, `None` for a folder (see
    /// [`crate::folder_state::own_writes_under`]).
    pub own_writes: std::collections::BTreeMap<String, Option<crate::folder_state::OwnWrite>>,
    /// Stored-file folders an earlier session marked as removed
    /// ([`crate::seal::Seal::removed`]): removed by this save if no row of the
    /// bundle names them. Emptied by a save that finished.
    pub remove_stored: Vec<String>,
    /// Who writes the seal.
    pub own: crate::seal::Own,
}

/// Compare the folder at `root` with what `terms` knows, both ways, before a
/// save writes its first byte. Files of the session's own writing are taken
/// into `terms.known`.
fn check_whole(root: &Path, terms: &mut FolderTerms) -> Result<()> {
    let disk = match Listing::scan(root) {
        Ok(disk) => disk,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && terms.known.is_empty() => {
            Listing::default()
        }
        Err(e) => return Err(e).with_context(|| format!("listing {}", root.display())),
    };
    let mut diff = terms.known.diff(&disk);
    let mut taken = Vec::new();
    diff.added.retain(|rel| {
        let own = crate::folder_state::is_own_write(root, &terms.own_writes, &disk, rel);
        if own {
            taken.push(rel.clone());
        }
        !own
    });
    if diff.is_empty() {
        // The session knows them from here on, so their records are used: the
        // same name found again after this session removed its own file is
        // another computer's.
        for rel in taken {
            match disk.files.get(&rel) {
                Some(entry) => {
                    terms.known.files.insert(rel.clone(), entry.clone());
                }
                None => {
                    terms.known.stored.insert(rel.clone());
                }
            }
            terms.own_writes.remove(&rel);
            crate::folder_state::forget_own_write(&crate::folder_state::path_of(root, &rel));
        }
        return Ok(());
    }
    Err(anyhow::Error::new(FolderChanged {
        diff,
        total: disk.len().max(terms.known.len()),
        not_downloaded: disk.not_downloaded().len(),
        sync_marked: !disk.sync_marked().is_empty(),
        partly_written: false,
    }))
}

/// The stored-file folders of `known` no row of `bundle` names.
fn unreferenced_stored(known: &Listing, bundle: &WorkBundle) -> Vec<String> {
    let live: BTreeSet<String> = bundle
        .resources
        .iter()
        .filter(|r| r.kind == common::entities::ResourceKind::StoredFile)
        .map(|r| format!("{}/{}", crate::slug::RESOURCES_DIR, r.uid.hyphenated()))
        .collect();
    // A uid is the same uid in capitals: a folder spelled so by another tool
    // is still its row's, and is not handed to the next session to remove.
    let names = |set: &BTreeSet<String>, rel: &str| {
        set.contains(rel) || set.iter().any(|have| have.eq_ignore_ascii_case(rel))
    };
    let legacy: BTreeSet<String> = bundle
        .manifest
        .legacy_resource_dirs
        .iter()
        .chain(
            bundle
                .carried
                .keys()
                .filter_map(|rel| super::carry::resource_owner(rel))
                .collect::<Vec<_>>()
                .iter(),
        )
        .map(|uid| format!("{}/{uid}", crate::slug::RESOURCES_DIR))
        .collect();
    known
        .stored
        .iter()
        // Only a folder named as the format names a stored file's: anything
        // else under `resources/` is not this build's to judge.
        .filter(|rel| {
            rel.rsplit('/')
                .next()
                .is_some_and(|name| crate::media::resource_dir_uid(name).is_some())
        })
        .filter(|rel| !names(&live, rel) && !names(&legacy, rel))
        .cloned()
        .collect()
}

/// [`write_folder`] for a project folder a session knows, or creates.
///
/// 1. The whole folder is compared with `terms.known`, both ways, before the
///    first byte. Anything else there: nothing is written, and the error is a
///    [`FolderChanged`]. A new project has an empty `known`, so it is written
///    only where nothing is.
/// 2. In a folder an earlier save was cut short in, the binders' numbers are set
///    right ([`super::binder_lists::settle`]), while that save's seal still tells
///    which they are.
/// 3. The seal is written as `Saving` ([`crate::seal`]).
/// 4. The write, each file compared again right before it is replaced or
///    removed. A difference stops the save there ([`FolderChanged`], with
///    `partly_written`); the seal stays `Saving`.
/// 5. The stored-file folders an earlier session removed go.
/// 6. The seal is written as `Complete`, with the folder as it now is.
///
/// `terms.known` is moved in every case: see [`FolderTerms::known`].
pub fn write_folder_checked(
    root: &Path,
    bundle: &WorkBundle,
    terms: &mut FolderTerms,
) -> Result<()> {
    check_whole(root, terms)?;
    fs::create_dir_all(root).with_context(|| format!("creating {}", root.display()))?;
    let kept = terms.unnamed.clone();
    let mut settled = under_door(root, terms, || super::binder_lists::settle(root, &kept))?;
    let removed_before = unreferenced_stored(&terms.known, bundle);
    let mut opening = Seal::new(
        SealState::Saving,
        &terms.own,
        &terms.known,
        removed_before,
        &settled.kept,
    );
    opening.ahead = super::binder_lists::written_ahead(root, &terms.known);
    crate::seal::write(root, &opening)?;
    // What the writer chose to keep since the seal before that one.
    if let Some(found) = &mut settled.found {
        super::binder_lists::note_kept(found, &settled.kept);
    }

    under_door(root, terms, || {
        write_folder_placing(root, bundle, Placing::Keep, settled.found)
    })?;

    // What an earlier session's writer removed, now that no Undo can want it.
    for rel in std::mem::take(&mut terms.remove_stored) {
        let dir = crate::folder_state::path_of(root, &rel);
        let unreferenced = unreferenced_stored(&terms.known, bundle).contains(&rel);
        if unreferenced
            && stored_folder_of(&format!("{rel}/x")).as_deref() == Some(rel.as_str())
            && !crate::media::passes_through_link(root, &dir)
            && step().is_ok()
            && fs::remove_dir_all(&dir).is_ok()
        {
            terms.known.stored.remove(&rel);
        }
    }
    // What the writer kept goes into the seal, for the sessions after this
    // one; a kept name the folder no longer holds leaves the list there.
    terms
        .unnamed
        .retain(|rel| terms.known.files.contains_key(rel));
    let removed_now = unreferenced_stored(&terms.known, bundle);
    crate::seal::write(
        root,
        &Seal::new(
            SealState::Complete,
            &terms.own,
            &terms.known,
            removed_now,
            &terms.unnamed,
        ),
    )
}

/// Run `write` with every replacement and removal it makes in the project folder `root`
/// compared with `terms.known`, which is moved as it goes, whether it finishes or not.
fn under_door<T>(
    root: &Path,
    terms: &mut FolderTerms,
    write: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let set = DoorSet::new(Door::new(
        root,
        DoorMode::Checked,
        std::mem::take(&mut terms.known),
        terms.unnamed.clone(),
    ));
    let written = write();
    if let Some(door) = set.take() {
        terms.known = door.known;
    }
    written
}

/// The write of [`write_folder_checked`] without its look at the whole folder:
/// a test's way to stand where a file lands between that look and its own turn.
#[cfg(test)]
pub(crate) fn write_under_door_for_tests(
    root: &Path,
    bundle: &WorkBundle,
    known: Listing,
    terms: &mut FolderTerms,
) -> Result<()> {
    let set = DoorSet::new(Door::new(
        root,
        DoorMode::Checked,
        known,
        terms.unnamed.clone(),
    ));
    let written = write_folder_placing(root, bundle, Placing::Keep, None);
    if let Some(door) = set.take() {
        terms.known = door.known;
    }
    written
}

/// The files of the project folder `root` a save of `bundle` would remove:
/// those no list of the project names. Nothing is touched.
///
/// For a folder just read: a text that arrived before the list naming it, the
/// folder of a binder another folder also holds, a file left by a save from
/// elsewhere that this computer has only half of.
pub fn plan_removals(root: &Path, bundle: &WorkBundle) -> Result<Vec<String>> {
    let set = DoorSet::new(Door::new(
        root,
        DoorMode::Plan,
        Listing::default(),
        BTreeSet::new(),
    ));
    let planned = write_folder_placing(root, bundle, Placing::Keep, None);
    let door = set.take();
    planned?;
    let mut removals = door.map(|door| door.removals).unwrap_or_default();
    removals.sort_unstable();
    removals.dedup();
    Ok(removals)
}

/// Every file under `dir`, and every folder, deepest first. Hidden entries and
/// links are neither listed nor entered.
fn files_and_folders_under(dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut files = Vec::new();
    let mut folders = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(at) = pending.pop() {
        let Ok(entries) = fs::read_dir(&at) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            // Not followed: a link is neither here.
            let Ok(md) = entry.metadata() else {
                continue;
            };
            if md.is_dir() {
                pending.push(entry.path());
            } else if md.is_file() {
                files.push(entry.path());
            }
        }
        folders.push(at);
    }
    folders.reverse();
    (files, folders)
}

/// Remove what operating systems leave in the folder `dir`, so that a folder
/// emptied of the project's files can go: nothing a writer made.
fn remove_os_litter(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let litter = crate::sync_names::is_os_litter(name) || name.starts_with("._");
        if litter && entry.metadata().is_ok_and(|md| md.is_file()) && step().is_ok() {
            fs::remove_file(entry.path()).ok();
        }
    }
}

pub fn write_folder(root: &Path, bundle: &WorkBundle) -> Result<()> {
    let settled = super::binder_lists::settle(root, &BTreeSet::new())?;
    write_folder_placing(root, bundle, Placing::Keep, settled.found)
}

/// [`write_folder`] into a folder that is thrown away once the write is done (a zip's
/// staging): pictures and stored files are hard-linked rather than copied where the
/// file system allows, which is what keeps a zip save of a large project affordable.
pub(crate) fn write_folder_staged(root: &Path, bundle: &WorkBundle) -> Result<()> {
    write_folder_placing(root, bundle, Placing::Throwaway, None)
}

/// Whether the folder written outlives the write. See [`crate::Blob::place_at`].
#[derive(Clone, Copy)]
enum Placing {
    Keep,
    Throwaway,
}

/// Put `blob` at `dest`, under the project folder `root`, never through a link (see
/// [`own_way`]): a link left at `dest` would otherwise be kept whenever what it points
/// at already holds the bytes.
fn place(root: &Path, blob: &crate::Blob, dest: &Path, placing: Placing) -> Result<bool> {
    if planning() {
        return Ok(false);
    }
    let spelled = door_spelling(root, dest);
    let dest = spelled.as_deref().unwrap_or(dest);
    own_way(root, dest)?;
    door_before_write(root, dest)?;
    step()?;
    let placed = match placing {
        Placing::Keep => blob.place_at(dest)?,
        Placing::Throwaway => blob.link_or_place_at(dest)?,
    };
    // A picture is told by its name and its length (see `folder_state`), so what
    // is there now is read from the disk, not from the blob.
    door_wrote(
        root,
        dest,
        |rel| crate::folder_state::entry_at(root, rel).ok().flatten(),
        placed,
    );
    Ok(placed)
}

/// `found` is the folder's binder lists, when they have just been read.
fn write_folder_placing(
    root: &Path,
    bundle: &WorkBundle,
    placing: Placing,
    found: Option<Vec<Found>>,
) -> Result<()> {
    if !planning() {
        fs::create_dir_all(root).with_context(|| format!("creating {}", root.display()))?;
    }
    let binders_dir = root.join("binders");
    // A link here is replaced, not followed (see the module docs); a failure to is met
    // again, and reported, by the first write below it.
    own_dir(root, &binders_dir).ok();

    let (placed, left) = place_carried(bundle);
    let carried = Carried {
        root,
        paths: &placed,
    };
    let locator = Locator::new();

    // The rows under the numbers the folder gives them, not the store's of the day:
    // whatever file this write is stopped at, the others still name the same rows. A
    // staging folder is new, and a plan writes nothing.
    let source = bundle;
    let (numbered, found) = match placing {
        Placing::Keep if !planning() => {
            super::row_numbers::as_the_folder_has_them(root, bundle, found)?.unzip()
        }
        _ => (None, None),
    };
    let bundle = numbered.as_ref().unwrap_or(source);

    // Carried files go down **first**, so that anything this build also models
    // overwrites them with its own authoritative bytes rather than the other way
    // round. `write_if_changed` keeps the exploded shape diff-minimal: a carried
    // file whose bytes did not change is not rewritten, so it stays out of the
    // git diff exactly like modelled content.
    for (rel, file) in &placed {
        // A carried path is a zip entry name this build did not recognise, so it
        // is the least trusted string in the whole bundle — `carry` keeps it
        // verbatim by design. `read_zip` already refuses an escaping entry, but
        // a `WorkBundle` can also be built by hand (both project importers do),
        // so the write side checks rather than assuming.
        let target = locator.locate(root, rel, "carried file")?;
        write_if_changed(root, &target, &file.bytes)
            .with_context(|| format!("writing carried file {rel}"))?;
    }

    // Work-level manifests.
    write_if_changed(
        root,
        &root.join("tags.ron"),
        to_ron(&bundle.tags)?.as_bytes(),
    )?;
    write_if_changed(
        root,
        &root.join("dictionary.ron"),
        to_ron(&bundle.dict_words)?.as_bytes(),
    )?;
    write_if_changed(
        root,
        &root.join("replacements.ron"),
        to_ron(&bundle.text_replacement_rules)?.as_bytes(),
    )?;
    // A trashed item is found through its record alone. A record this save drops, of an
    // item brought back or deleted for good, stays beside the new ones until the lists
    // that said the item is trashed are gone: the final list is written after them.
    let mut records = bundle.trash_infos.clone();
    if !planning() {
        let target = |t: &TrashInfoFile| (t.trashed_binder, t.trashed_binder_item);
        let known: BTreeSet<_> = records.iter().map(target).collect();
        records.extend(
            super::row_numbers::rows_on_disk::<TrashInfoFile>(root, "trash.ron")
                .into_iter()
                .filter(|t| !known.contains(&target(t))),
        );
    }
    write_if_changed(root, &root.join("trash.ron"), to_ron(&records)?.as_bytes())?;
    write_if_changed(
        root,
        &root.join("paces.ron"),
        to_ron(&bundle.paces)?.as_bytes(),
    )?;
    write_if_changed(
        root,
        &root.join("snapshots.ron"),
        to_ron(&bundle.progress_snapshots)?.as_bytes(),
    )?;
    // Only materialise the orphanage when it has something in it, so a project that
    // has never lost a comment's anchor carries no extra file at all. When it empties
    // again, remove the file rather than leaving an empty list behind.
    let orphans_path = root.join("orphan_comments.ron");
    if bundle.orphan_comments.is_empty() {
        remove_owned(root, &orphans_path)?;
    } else {
        write_if_changed(
            root,
            &orphans_path,
            to_ron(&bundle.orphan_comments)?.as_bytes(),
        )?;
    }

    // The same for footnotes whose annotated content is gone. Kept, not dropped:
    // a comment's loss costs a remark, a footnote's costs words from the book.
    let orphan_notes_path = root.join("orphan_footnotes.ron");
    if bundle.orphan_footnotes.is_empty() {
        remove_owned(root, &orphan_notes_path)?;
    } else {
        write_if_changed(
            root,
            &orphan_notes_path,
            to_ron(&bundle.orphan_footnotes)?.as_bytes(),
        )?;
    }

    // Note templates: an index plus one Djot blob each, mirroring the prose split.
    //
    // The prune is not optional bookkeeping. A rename changes the slug and therefore the
    // blob's filename, and a delete drops the row entirely — without this, every rename
    // and every delete would leave an orphan `.djot` behind for good, growing the
    // git-tracked tree and undoing the whole reason the bodies are separate files.
    //
    // Bodies first, then the index naming them, then the prune: a save cut short at any
    // point (a crash, a full disk) leaves an index whose every body is on disk, since a
    // new body is there before the index names it and an old one goes only once no
    // index does. The same order holds for every index and its files below.
    let templates_dir = root.join(TEMPLATES_DIR);
    let mut expected_templates: BTreeSet<String> = BTreeSet::new();
    if !bundle.note_templates.is_empty() {
        own_dir(root, &templates_dir)?;
    }
    for t in &bundle.note_templates {
        let rel = Path::new(&t.path);
        let fname = rel
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| anyhow::anyhow!("bad note-template path '{}'", t.path))?
            .to_string();
        let body = bundle
            .note_template_bodies
            .get(&t.file_id)
            .ok_or_else(|| anyhow::anyhow!("missing body blob for note template {}", t.file_id))?;
        write_if_changed(
            root,
            &locator.locate(root, &t.path, "note-template body")?,
            body.as_bytes(),
        )?;
        expected_templates.insert(nfc(&fname));
    }
    write_if_changed(
        root,
        &root.join("templates.ron"),
        to_ron(&bundle.note_templates)?.as_bytes(),
    )?;
    prune_dir(&templates_dir, &expected_templates, "djot", &carried)?;

    // Assets: an index plus one blob each, the same split templates use — but
    // placed as files, not text. `Blob::place_at` leaves a file that already holds
    // the bytes alone (a folder project saved in place reads its blobs from the
    // very files it would write), so an unchanged image is not rewritten and the
    // exploded shape stays diff-minimal even with photographs in it.
    //
    // The prune matters more here than anywhere else: assets are content-
    // addressed, so *replacing* an image writes a new name and leaves the old
    // blob behind. Without this a project would accumulate every version of
    // every picture a writer ever swapped out, forever.
    write_if_changed(
        root,
        &root.join("statuses.ron"),
        to_ron(&bundle.statuses)?.as_bytes(),
    )?;
    let assets_dir = root.join(ASSETS_DIR);
    let mut expected_assets: BTreeSet<String> = BTreeSet::new();
    if !bundle.assets.is_empty() {
        own_dir(root, &assets_dir)?;
    }
    for a in &bundle.assets {
        let rel = Path::new(&a.path);
        let fname = rel
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| anyhow::anyhow!("bad asset path '{}'", a.path))?
            .to_string();
        let blob = source.asset_blobs.get(&a.content_hash).ok_or_else(|| {
            anyhow::anyhow!(
                "missing bytes for asset {} ({})",
                a.file_name,
                a.content_hash
            )
        })?;
        let dest = locator.locate(root, &a.path, "asset")?;
        place(root, blob, &dest, placing)
            .with_context(|| format!("writing asset {} to {}", a.file_name, dest.display()))?;
        expected_assets.insert(nfc(&fname));
    }
    // After the pictures it names: the reader refuses a project whose index names a
    // picture that is not there. One this save drops stays named, and there, until no
    // text and no cover on disk can want it: the final index and the prune come last.
    let mut pictures = bundle.assets.clone();
    if !planning() {
        let known: BTreeSet<&str> = bundle
            .assets
            .iter()
            .map(|a| a.content_hash.as_str())
            .collect();
        pictures.extend(
            super::row_numbers::rows_on_disk::<AssetFile>(root, "assets.ron")
                .into_iter()
                .filter(|a| !known.contains(a.content_hash.as_str()))
                .filter(|a| {
                    locator
                        .locate(root, &a.path, "asset")
                        .is_ok_and(|file| file.is_file())
                }),
        );
    }
    write_if_changed(
        root,
        &root.join("assets.ron"),
        to_ron(&pictures)?.as_bytes(),
    )?;

    // Resources: each stored file in its own `resources/<uid>/` folder under its own
    // name, then the index. Placed like assets (a folder project saved in place
    // writes nothing), and the path always rebuilt from `uid` and `file_name` here,
    // never taken from the row, so a crafted `path` cannot steer a write.
    //
    // No prune, unlike assets: a resource removed during a session keeps its file
    // until the project is next opened (`media::prune_resources_dir`), which is what
    // lets Undo bring it back with its bytes. A zip is staged afresh and so never
    // carries a removed one anyway. A stored resource with no blob is written as a
    // row only: shown as missing, not dropped.
    for r in &bundle.resources {
        if r.kind != common::entities::ResourceKind::StoredFile {
            continue;
        }
        let Some(blob) = source.resource_blobs.get(&r.uid.hyphenated().to_string()) else {
            continue;
        };
        let rel = crate::slug::resource_relpath(r.uid, &r.file_name);
        let dest = locator.locate(root, &rel, "resource")?;
        place(root, blob, &dest, placing)
            .with_context(|| format!("writing resource {} to {}", r.file_name, dest.display()))?;
    }
    write_if_changed(
        root,
        &root.join("resources.ron"),
        to_ron(&bundle.resources)?.as_bytes(),
    )?;

    // The history log: an index plus one content-addressed blob per recorded
    // state, the same split assets use. Written only when the log is non-empty, so
    // a project that predates the feature (or one whose log was thinned to nothing)
    // grows no directory at all.
    //
    // The prune is the blob GC: `history::thin` drops index entries, and the blobs
    // they referenced have to follow, or the directory only ever grows.
    let history_dir = root.join(HISTORY_DIR);
    // The texts the lineage's snapshots name are `history/` blobs too, which the
    // log does not reference: written here and kept by both prunes below, or the
    // thinning of the log would take a snapshot's texts with it.
    let mut pinned_blobs: BTreeSet<String> = BTreeSet::new();
    if !source.lineage.texts.is_empty() {
        own_dir(root, &history_dir)?;
        for (hash, text) in &source.lineage.texts {
            write_if_changed(root, &root.join(blob_relpath(hash)), text.as_bytes())?;
            pinned_blobs.insert(format!("{hash}.djot"));
        }
    }
    write_lineage(root, source, &carried)?;
    if source.history.is_empty() {
        // Nothing to keep — remove any index left from a previous save so the
        // on-disk state matches the bundle rather than resurrecting a stale log.
        // Not through a linked `history/`: the index it would remove is elsewhere.
        if !crate::media::passes_through_link(root, &root.join(HISTORY_INDEX)) {
            remove_owned(root, &root.join(HISTORY_INDEX))?;
        }
        prune_dir(&history_dir, &pinned_blobs, "djot", &carried)?;
    } else {
        own_dir(root, &history_dir)?;
        let mut expected_blobs: BTreeSet<String> = pinned_blobs;
        for hash in source.history.referenced_hashes() {
            let text = source.history.blobs.get(&hash).ok_or_else(|| {
                anyhow::anyhow!("history index references blob {hash} with no bytes in the bundle")
            })?;
            write_if_changed(root, &root.join(blob_relpath(&hash)), text.as_bytes())?;
            expected_blobs.insert(format!("{hash}.djot"));
        }
        write_if_changed(
            root,
            &root.join(HISTORY_INDEX),
            to_ron(&source.history.entries)?.as_bytes(),
        )?;
        prune_dir(&history_dir, &expected_blobs, "djot", &carried)?;
    }

    // Binders, in four steps across all of them, so that a save cut short anywhere
    // leaves every item named by some binder's `items.ron`, with its prose on disk:
    //
    // 1. every binder's prose and sidecars, deleting nothing;
    // 2. every binder's `items.ron` ([`write_binder_lists`]), still holding what moves
    //    out of it;
    // 3. after the manifest, those lists without it;
    // 4. the prunes of every `text/` and of the binder folders.
    //
    // Binder by binder, an item moved from the first binder to the second was dropped
    // from the first `items.ron` and its prose pruned before the second `items.ron`
    // named it: a save stopped between the two lost the item.
    let mut expected_binder_dirs: BTreeSet<String> = BTreeSet::new();
    let mut lists: Vec<(PathBuf, ItemsFile)> = Vec::with_capacity(bundle.binders.len());
    let mut text_prunes: Vec<(PathBuf, BTreeSet<String>, BTreeSet<String>)> =
        Vec::with_capacity(bundle.binders.len());

    for (index, bb) in bundle.binders.iter().enumerate() {
        let dir_name = binder_dir_name(index, &bb.binder.name);
        expected_binder_dirs.insert(nfc(&dir_name));
        // The directory as it is already spelled on disk (see `locate`): a twin
        // beside it would be pruned as stale on a byte-exact filesystem and would
        // collide with it on a normalisation-insensitive one.
        let bdir = locator.locate_child(&binders_dir, &dir_name);
        let tdir = bdir.join("text");
        own_dir(root, &tdir)?;

        // Prose blobs + the set of expected `.djot` file names, and beside each one
        // its `.comments.ron` sidecar (written only when that content actually has
        // comments, so an uncommented project grows no files at all).
        let mut expected_prose: BTreeSet<String> = BTreeSet::new();
        // ONE expected-set for every `.ron` sidecar in this directory, not one per
        // kind. `prune_dir` matches by bare extension, so a second call carrying only
        // the footnote names would delete every `.comments.ron` beside them, and a
        // reciprocal call would delete every `.footnotes.ron`. The union is the only
        // shape that is right for both.
        let mut expected_sidecars: BTreeSet<String> = BTreeSet::new();
        for item in &bb.items {
            for pr in &item.item.prose_refs {
                let rel = Path::new(&pr.path);
                let fname = rel
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(|| anyhow::anyhow!("bad prose path '{}'", pr.path))?
                    .to_string();
                let data = item.prose.get(&pr.file_id).ok_or_else(|| {
                    anyhow::anyhow!("missing prose blob for content {}", pr.file_id)
                })?;
                write_if_changed(
                    root,
                    &locator.locate(root, &pr.path, "prose")?,
                    data.as_bytes(),
                )?;
                expected_prose.insert(nfc(&fname));

                if let Some(comments) = item.comments.get(&pr.file_id)
                    && !comments.is_empty()
                {
                    let cname = comments_file_name(&fname);
                    write_if_changed(
                        root,
                        &locator.locate_child(&tdir, &cname),
                        to_ron(comments)?.as_bytes(),
                    )?;
                    expected_sidecars.insert(nfc(&cname));
                }

                if let Some(footnotes) = item.footnotes.get(&pr.file_id)
                    && !footnotes.is_empty()
                {
                    let fnname = footnotes_file_name(&fname);
                    write_if_changed(
                        root,
                        &locator.locate_child(&tdir, &fnname),
                        to_ron(footnotes)?.as_bytes(),
                    )?;
                    expected_sidecars.insert(nfc(&fnname));
                }
            }
        }
        let items_file = ItemsFile {
            binder: bb.binder.clone(),
            items: bb.items.iter().map(|i| i.item.clone()).collect(),
            moving_out: Vec::new(),
        };
        lists.push((bdir, items_file));
        text_prunes.push((tdir, expected_prose, expected_sidecars));
    }
    // Every `items.ron` after all the prose exists, and before any prune: until it is
    // written the `items.ron` on disk still names the old files (a renamed scene's file
    // name changes, a moved scene's folder does), and a save cut short with those gone
    // would leave a project that does not open, or opens without the scene.
    let losing_items = write_binder_lists(root, &binders_dir, &lists, found)?;

    // Commit point — written last.
    //
    // The content-derived read floor is stamped **here**, not by whoever built the
    // bundle. This is the single site every write path funnels through — `save_work` /
    // `save_as` / `backup_now` via `from_entities`, the Plume importer via its own
    // hand-written manifest literal, `mark_existing_as_backup` via read-modify-write,
    // and the zip shape via `write_zip`'s staging dir — so a producer cannot forget it,
    // and a future producer gets it for free. Doing it at the construction sites instead
    // would mean one more place to wire up (and to notice was missing) per producer.
    //
    // Only the manifest is cloned, so this costs nothing measurable next to the prose
    // blobs already written above.
    let mut manifest = bundle.manifest.clone();
    manifest.format_min_read_version = Some(compute_min_read_version(source));
    manifest.legacy_resource_dirs = source
        .carried
        .keys()
        .filter_map(|rel| super::carry::resource_owner(rel))
        .collect();
    write_if_changed(
        root,
        &root.join(MANIFEST_NAME),
        to_ron(&manifest)?.as_bytes(),
    )?;

    // After the commit point: every binder an item moved into is in the manifest, so the
    // binder it left can let it go. Before, one moved into a binder made since the last
    // save was in no list the project read.
    for index in losing_items {
        let (bdir, list) = &lists[index];
        write_if_changed(root, &bdir.join("items.ron"), to_ron(list)?.as_bytes())?;
    }
    write_if_changed(
        root,
        &root.join("trash.ron"),
        to_ron(&bundle.trash_infos)?.as_bytes(),
    )?;
    write_if_changed(
        root,
        &root.join("assets.ron"),
        to_ron(&bundle.assets)?.as_bytes(),
    )?;
    prune_assets_dir(&assets_dir, &expected_assets, &carried)?;

    // Every `items.ron` is as it is to stay by now, so no file pruned
    // below is one an `items.ron` on disk still names.
    for (tdir, expected_prose, expected_sidecars) in &text_prunes {
        prune_dir(tdir, expected_prose, "djot", &carried)?;
        // Prunes a sidecar whose last comment or footnote was deleted, too —
        // `expected_sidecars` only holds the ones that still have content.
        // `items.ron` lives in the binder dir, not `text/`, so pruning "ron" here
        // cannot reach it.
        prune_dir(tdir, expected_sidecars, "ron", &carried)?;
    }
    // Until the manifest is written, the one on disk still lists a binder the writer
    // deleted, and the reader refuses a project whose manifest names a binder with no
    // folder. This also removes the lists [`write_binder_lists`] set aside.
    prune_binder_dirs(root, &binders_dir, &expected_binder_dirs)?;
    // What a carried file left behind where it moved from (see `place_carried`), once
    // its new copy is down. Never through a link, like every prune here.
    for rel in left {
        if let Ok(old) = locator.locate(root, rel, "carried file")
            && !crate::media::passes_through_link(root, &old)
        {
            remove_owned(root, &old)?;
        }
    }

    // A staging folder is new, so it holds no leftover from an earlier write.
    if let (Placing::Keep, false) = (placing, planning()) {
        let mut written: BTreeSet<PathBuf> = [
            root.to_path_buf(),
            root.join(TEMPLATES_DIR),
            assets_dir,
            history_dir,
            root.join(crate::lineage::LINEAGE_DIR),
            binders_dir,
        ]
        .into_iter()
        .collect();
        for (bdir, _) in &lists {
            written.insert(bdir.join("text"));
            written.insert(bdir.clone());
        }
        for r in &bundle.resources {
            let rel = crate::slug::resource_relpath(r.uid, &r.file_name);
            if let Ok(file) = locator.locate(root, &rel, "resource")
                && let Some(parent) = file.parent()
            {
                written.insert(parent.to_path_buf());
            }
        }
        for rel in placed.keys() {
            if let Ok(file) = locator.locate(root, rel, "carried file")
                && let Some(parent) = file.parent()
            {
                written.insert(parent.to_path_buf());
            }
        }
        for dir in &written {
            sweep_temp_leftovers(root, dir);
        }
    }
    Ok(())
}

use super::writer::{TEMP_LEFTOVER_AGE, is_temp_name as is_temp_leftover_name};

/// Remove from the folder `dir` of the project at `root` the temporary files a write cut
/// short (a crash, a power cut) left there: names [`is_temp_leftover_name`] accepts, on
/// plain files not modified for [`TEMP_LEFTOVER_AGE`]. The prunes match the names the
/// format writes and a temporary name is none of them, and since such names are hidden they are not carried
/// either (see [`super::carry::is_hidden`]), so without this they stayed for good.
///
/// The age is the modification time: the temporary files written into a project folder
/// are filled as they are written. The one kind that is not, the hard link
/// [`crate::Blob::link_or_place_at`] makes under a temporary name, is made only in a
/// zip's staging folder or outside the project folder, never in a folder swept here.
///
/// Best effort: a leftover that cannot be removed now is met again by the next save.
/// Never through a link, like every prune here.
fn sweep_temp_leftovers(root: &Path, dir: &Path) {
    if crate::media::passes_through_link(root, dir) {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        if !entry
            .file_name()
            .to_str()
            .is_some_and(is_temp_leftover_name)
        {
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
        if meta.is_file() && old_enough && step().is_ok() {
            fs::remove_file(entry.path()).ok();
        }
    }
}

/// Whether two binder rows name the same binder: by `uid` when both have one, else by
/// `file_id` (a project written before binders had a uid).
fn same_binder(a: &BinderFile, b: &BinderFile) -> bool {
    if a.uid.is_nil() || b.uid.is_nil() {
        a.file_id == b.file_id
    } else {
        a.uid == b.uid
    }
}

/// How [`set_aside_name`] starts.
pub(crate) const SET_ASIDE_PREFIX: &str = ".set-aside-";

/// The name, in the folder `binders/`, of the folder that keeps, until the next manifest
/// is written, a binder list a save had to write over in the folder `folder`. Hidden, so
/// it is neither carried nor read before a binder's own folder.
pub(crate) fn set_aside_name(folder: &std::ffi::OsStr) -> std::ffi::OsString {
    let mut name = std::ffi::OsString::from(SET_ASIDE_PREFIX);
    name.push(folder);
    name
}

/// The binder list `path` of the project at `root` as it is on disk: its bytes and what
/// they hold. `None` when there is none, when it is reached through a
/// link, or when it does not parse, which the reader could not take either. One that
/// cannot be read is an error: the save stops before it writes over it.
pub(crate) fn list_on_disk(root: &Path, path: &Path) -> Result<Option<(Vec<u8>, ItemsFile)>> {
    if crate::media::passes_through_link(root, path) {
        return Ok(None);
    }
    match fs::read(path) {
        Ok(bytes) => {
            let parsed = std::str::from_utf8(&bytes)
                .ok()
                .and_then(|text| ron::from_str::<ItemsFile>(text).ok());
            Ok(parsed.map(|list| (bytes, list)))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// Write each binder's `items.ron` (`lists`: the binder's folder and its list), so that
/// at every moment of the write every item is named by some `items.ron` on disk, and
/// every binder the manifest on disk lists is found.
///
/// Two things would break that, written one binder after the other:
///
/// * **An item moved between binders.** Its old binder's list drops it, its new
///   binder's list names it, and whichever is written first, there is a moment when
///   the other is not, or when both are. So it goes in three steps. First every list on
///   disk that holds items now another binder's is rewritten where it is, the same
///   items, with those marked as moving out ([`ItemsFile::moving_out`]). Then every
///   binder gets its new list, a binder that loses items *with those items still in
///   it*, still marked. Last, once the manifest is written, those binders get their
///   lists without them: their positions in `lists` are returned, for the caller to do
///   it. Cut short anywhere, a moved item is in its old binder's list or its new one,
///   often both, and whenever it is in both, the copy in the old binder's is marked: the
///   reader keeps only the other ([`drop_interrupted_moves`]).
/// * **A folder that holds another binder's list.** A binder's folder is named by its
///   position and its name, so two binders of the same name that swap places swap
///   folders, and a binder made where a deleted one was takes its folder. Before
///   writing over another binder's list, the save keeps a copy of it in a hidden
///   folder beside ([`set_aside_name`]), which the reader takes only for a binder no
///   other folder holds, and which the prune of binder folders removes once the
///   manifest is written.
///
/// And a binder renamed or moved leaves its list in the folder it had. That one names
/// what the binder held before, so it goes as soon as every new list is there: beside
/// the new one it could be taken for the binder's own.
///
/// The prose these lists name is already on disk, and nothing is pruned until the
/// manifest is written, so every list on disk, old or new, names files that are there.
fn write_binder_lists(
    root: &Path,
    binders_dir: &Path,
    lists: &[(PathBuf, ItemsFile)],
    found: Option<Vec<Found>>,
) -> Result<Vec<usize>> {
    // The binder each item now belongs to, by its position in `lists`.
    let mut home: BTreeMap<uuid::Uuid, usize> = BTreeMap::new();
    for (index, (_, list)) in lists.iter().enumerate() {
        for item in &list.items {
            if !item.uid.is_nil() {
                home.insert(item.uid, index);
            }
        }
    }
    // Every list on disk now, by its folder's name, before anything is written. No two
    // binders of `lists` share a folder, so each folder's entry is still what is on disk
    // when its binder is written below. One an earlier save cut short had set aside is
    // among them when it is the only one of its binder: it is read, and so marked and
    // kept, like any other.
    let found = match found {
        Some(found) => found,
        None => {
            let manifest = crate::shape::read_manifest_text(root)
                .ok()
                .and_then(|text| ron::from_str::<ProjectManifest>(&text).ok());
            let read = |path: &Path| list_on_disk(root, path);
            super::binder_lists::find(root, manifest.as_ref(), None, read)?
        }
    };
    let in_a_folder: BTreeSet<uuid::Uuid> = found
        .iter()
        .filter(|f| !f.set_aside())
        .map(|f| f.list.binder.uid)
        .collect();
    let mut on_disk: BTreeMap<std::ffi::OsString, (Vec<u8>, ItemsFile)> = found
        .into_iter()
        .filter(|f| !f.set_aside() || !in_a_folder.contains(&f.list.binder.uid))
        .map(|f| (f.folder, (f.bytes, f.list)))
        .collect();

    // Step one: mark, in place, every list on disk holding items that now belong to
    // another binder, before any list names one of them anew. A binder the writer
    // deleted is marked too: until the manifest is written, it is still read.
    for (folder, (bytes, old)) in on_disk.iter_mut() {
        let moving: Vec<uuid::Uuid> = old
            .items
            .iter()
            .filter(|item| {
                home.get(&item.uid)
                    .is_some_and(|&to| !same_binder(&lists[to].1.binder, &old.binder))
            })
            .map(|item| item.uid)
            .filter(|uid| !old.moving_out.contains(uid))
            .collect();
        if moving.is_empty() {
            continue;
        }
        old.moving_out.extend(moving);
        let marked = to_ron(&*old)?.into_bytes();
        write_if_changed(root, &binders_dir.join(folder).join("items.ron"), &marked)?;
        *bytes = marked;
    }

    // Step two: every binder's new list, still holding, marked, what it loses.
    let mut second_pass = Vec::new();
    for (index, (bdir, list)) in lists.iter().enumerate() {
        // The items this binder's list on disk holds that are now another binder's.
        let mut seen = BTreeSet::new();
        let moved_out: Vec<BinderItemFile> = on_disk
            .values()
            .map(|(_, old)| old)
            .filter(|old| same_binder(&old.binder, &list.binder))
            .flat_map(|old| &old.items)
            .filter(|item| home.get(&item.uid).is_some_and(|&to| to != index))
            .filter(|item| seen.insert(item.uid))
            .cloned()
            .collect();
        let first = if moved_out.is_empty() {
            to_ron(list)?
        } else {
            second_pass.push(index);
            // Marked, so that a reader meeting a copy in the item's new binder too knows
            // this one for the leftover (see `drop_interrupted_moves`).
            to_ron(&ItemsFile {
                binder: list.binder.clone(),
                moving_out: moved_out.iter().map(|item| item.uid).collect(),
                items: list.items.iter().cloned().chain(moved_out).collect(),
            })?
        };
        // Another binder's list in this folder is copied aside before it is written over.
        if let Some(folder) = bdir.file_name()
            && let Some((bytes, old)) = on_disk.get(folder)
            && !same_binder(&old.binder, &list.binder)
        {
            let aside = binders_dir
                .join(super::binder_lists::free_set_aside_name(folder, |name| {
                    on_disk.contains_key(name)
                }));
            own_dir(root, &aside)?;
            write_if_changed(root, &aside.join("items.ron"), bytes)?;
        }
        write_if_changed(root, &bdir.join("items.ron"), first.as_bytes())?;
    }
    // The list a binder of `lists` left in a folder it no longer has.
    for (folder, (_, old)) in &on_disk {
        let path = binders_dir.join(folder).join("items.ron");
        let left = !folder.as_encoded_bytes().starts_with(b".")
            && lists
                .iter()
                .any(|(_, list)| same_binder(&old.binder, &list.binder))
            && !lists.iter().any(|(bdir, _)| {
                bdir.file_name() == Some(folder) || may_be_same_file(&bdir.join("items.ron"), &path)
            });
        if left {
            remove_owned(root, &path)?;
        }
    }
    Ok(second_pass)
}

/// The comment sidecar's name for a prose blob: `12-the-lamp.djot` →
/// `12-the-lamp.comments.ron`. Derived from the blob's own file name so the two
/// always sort together and a reader can find one from the other without a lookup
/// table — the same reason the prose name already carries its content `file_id`.
///
/// Only the suffix changes, so a blob's bundle-relative path gives the sidecar's,
/// which is how a refusal names it.
pub(crate) fn comments_file_name(prose_file_name: &str) -> String {
    let stem = prose_file_name
        .strip_suffix(".djot")
        .unwrap_or(prose_file_name);
    format!("{stem}.comments.ron")
}

/// The footnote sidecar beside a prose blob: `<stem>.footnotes.ron`.
pub(crate) fn footnotes_file_name(prose_file_name: &str) -> String {
    let stem = prose_file_name
        .strip_suffix(".djot")
        .unwrap_or(prose_file_name);
    format!("{stem}.footnotes.ron")
}

/// Whether a prune may list `dir`, under the project folder `root`: not when it is
/// reached through a link, whose listing is a folder elsewhere on the disk, and whose
/// files the prune would delete. A write into it replaces the link first (see
/// [`own_way`]), so this only meets one the save had nothing to write into. An entry
/// that is itself a link is removed as one, which removes only the link.
fn prunable(root: &Path, dir: &Path) -> bool {
    if crate::media::passes_through_link(root, dir) {
        eprintln!(
            "skrib: not pruning {}: it is a link, not a folder of the project",
            dir.display()
        );
        return false;
    }
    true
}

/// Whether the entry `name` of `dir` is one `keep` names: by NFC form, or
/// because a kept name that differs from it only by case or normalisation is,
/// on this disk, the same file. On a byte-exact volume the second never holds
/// for two files side by side, so a stale twin is still pruned.
pub(crate) fn is_kept(dir: &Path, keep: &BTreeSet<String>, name: &str) -> bool {
    if keep.contains(&nfc(name)) {
        return true;
    }
    let folded = fold(name);
    let entry = dir.join(name);
    keep.iter()
        .any(|kept| fold(kept) == folded && may_be_same_file(&dir.join(kept), &entry))
}

/// Remove files in `dir` with extension `ext` whose name is not in `keep` — and
/// which this write is not carrying through (see [`Carried`]).
///
/// `keep` holds NFC names and the comparison is by NFC form, like every prune here:
/// a file whose name reached this machine in another normalisation is the file the
/// bundle means, not a stale one (see [`super::locate`]).
///
/// And an entry is kept when the disk says it *is* a kept name under another
/// spelling ([`is_kept`]): on a volume that folds case, the file the save has
/// just written to.
fn prune_dir(dir: &Path, keep: &BTreeSet<String>, ext: &str, carried: &Carried) -> Result<()> {
    if !prunable(carried.root, dir) {
        return Ok(());
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some(ext)
            && let Some(name) = p.file_name().and_then(|n| n.to_str())
            && !is_kept(dir, keep, name)
            && !carried.holds(&p)
        {
            remove_owned(carried.root, &p)?;
        }
    }
    Ok(())
}

/// Delete any file in the assets directory that the bundle no longer lists.
///
/// Unlike [`prune_dir`] this does not filter by extension: assets are `.png`,
/// `.jpg`, `.webp` — whatever the writer inserted — so the keep-set is the only
/// thing that can decide. It matters more than the other prunes, too: assets are
/// content-addressed, so *replacing* an image writes a new filename and orphans
/// the old blob. Without this a project would keep every version of every
/// picture ever swapped out.
fn prune_assets_dir(dir: &Path, keep: &BTreeSet<String>, carried: &Carried) -> Result<()> {
    if !prunable(carried.root, dir) {
        return Ok(());
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file()
            && let Some(name) = p.file_name().and_then(|n| n.to_str())
            && !is_kept(dir, keep, name)
            && !carried.holds(&p)
        {
            remove_owned(carried.root, &p)?;
        }
    }
    Ok(())
}

/// Remove whole binder directories the bundle no longer lists.
///
/// Deliberately **not** carry-aware, unlike its two neighbours. A directory is left
/// over here for one of two reasons. Its binder was renamed or moved, and has a new
/// folder: the files carried from the old one were already written into the new one
/// ([`place_carried`]), so removing the old folder loses nothing. Or its binder is gone
/// from the bundle, because the writer deleted it: an unmodelled sidecar that belonged
/// to a deleted binder has nothing left to annotate, and carrying it would resurrect a
/// file for a binder that no longer exists, growing the project forever. Carrying
/// protects data whose *meaning* this build cannot judge; it does not override a
/// deletion the writer actually asked for.
///
/// Run after the manifest is written, never before (see `write_folder_placing`).
fn prune_binder_dirs(root: &Path, binders_dir: &Path, keep: &BTreeSet<String>) -> Result<()> {
    if !prunable(root, binders_dir) {
        return Ok(());
    }
    let Ok(entries) = fs::read_dir(binders_dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let p = entry.path();
        // Not a link to a folder: removing through one would empty a folder
        // elsewhere on the disk.
        let is_folder = entry.metadata().is_ok_and(|md| md.is_dir());
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !is_folder || is_kept(binders_dir, keep, name) {
            continue;
        }
        if name.starts_with(SET_ASIDE_PREFIX) {
            // Ours, hidden, and of no use once the manifest is written.
            if !planning() && step().is_ok() {
                fs::remove_dir_all(&p).ok();
            }
            continue;
        }
        if name.starts_with('.') {
            // Another tool's folder (a sync client's, a version control's).
            continue;
        }
        // File by file, each one through the door: a folder is not removed
        // whole on the word of its name. Then the folders, deepest first, each
        // only if it is empty by then: a file the save did not know stays, in
        // its folder.
        let (files, folders) = files_and_folders_under(&p);
        for file in &files {
            remove_owned(root, file)?;
        }
        if !planning() {
            for folder in &folders {
                remove_os_litter(folder);
                if step().is_ok() {
                    fs::remove_dir(folder).ok();
                }
            }
        }
    }
    Ok(())
}

pub fn read_folder(root: &Path) -> Result<WorkBundle> {
    read_folder_kept(root, None)
}

/// [`read_folder`], for a folder that is a scratch extraction: every blob the bundle
/// points into it keeps `keep` alive, so the folder outlives the read for exactly as
/// long as a blob still needs it.
pub(crate) fn read_folder_kept(
    root: &Path,
    keep: Option<std::sync::Arc<tempfile::TempDir>>,
) -> Result<WorkBundle> {
    Ok(read_folder_noting(root, keep)?.0)
}

/// What of the project folder at `root` is attached by numbers that had to be guessed, by
/// the kinds of what may be wrong: see [`super::two_numberings`]. Empty for any folder but
/// one a build up to 3.7.1 left half written, and for most of those.
///
/// Reads the folder again when there is anything to look for, which its `seal` tells.
pub fn doubtful_links(root: &Path, seal: Option<&Seal>) -> Vec<Links> {
    if seal.is_some_and(|seal| {
        seal.state == SealState::Complete || (seal.keeps_numbers && seal.translation.is_none())
    }) {
        return Vec::new();
    }
    read_folder_noting(root, None).map_or_else(|_| Vec::new(), |(_, doubtful)| doubtful)
}

pub(crate) fn read_folder_noting(
    root: &Path,
    keep: Option<std::sync::Arc<tempfile::TempDir>>,
) -> Result<(WorkBundle, Vec<Links>)> {
    let manifest_text = crate::shape::read_manifest_text(root)?;
    let mut manifest: ProjectManifest = from_ron(&manifest_text, "project.skrib")?;
    let locator = Locator::new();
    // What a save cut short left word of. An archive is never written over, and never
    // half written.
    let seal = match keep {
        None => crate::seal::read(root),
        Some(_) => None,
    };
    let sealed = keep.is_some() || seal.is_some();
    let unfinished = super::binder_lists::Unfinished::of(seal.as_ref(), &manifest_text);

    let mut tags: Vec<BinderTagFile> = read_ron_vec(root, "tags.ron")?;
    // A row written before rows had a uid is given the same one at every read, by which
    // the save that writes it knows the row again (see `row_numbers`).
    for t in &mut tags {
        t.uid = super::binder_lists::uid_of_row(
            "tag",
            &manifest.work.unique_id,
            t.uid,
            t.file_id,
            &t.created_at,
        );
    }
    let dict_words = read_ron_vec(root, "dictionary.ron")?;
    // Additive: a pre-feature bundle has no `replacements.ron`; `read_ron_vec` treats a
    // missing file as an empty vec, so old projects load with zero rules (no version bump).
    let text_replacement_rules = read_ron_vec(root, "replacements.ron")?;
    let trash: Vec<TrashInfoFile> = read_ron_vec(root, "trash.ron")?;
    // Additive: a pre-Pace bundle has no `paces.ron`; `read_ron_vec` treats a missing
    // file as an empty vec, so old projects load with zero paces (no version bump).
    let paces: Vec<PaceFile> = read_ron_vec(root, "paces.ron")?;
    let snapshots: Vec<ProgressSnapshotFile> = read_ron_vec(root, "snapshots.ron")?;
    // Additive: a bundle written before comments existed has no orphanage, which
    // `read_ron_vec` reads back as an empty vec — no `format_version` bump needed.
    //
    // The bodies are Djot the comment and footnote cards parse, so they are held to
    // the same ceiling as the prose below, and refused the same way.
    let mut orphan_comments: Vec<CommentFile> = read_ron_vec(root, "orphan_comments.ron")?;
    // A project written before comment bodies were Djot, over which a save was cut short:
    // some files of comments are Djot by now and some are not, and only here, file by
    // file, can it be told which (see `migration::Ahead`).
    let mixed_bodies = unfinished
        .as_ref()
        .filter(|_| manifest.format_version < COMMENT_BODIES_ARE_DJOT_FROM);
    let turn_plain_bodies = |path: &Path, text: &str, threads: &mut [CommentFile]| {
        let rel = crate::folder_state::rel_of(root, path);
        if let (Some(cut), Some(rel)) = (mixed_bodies, rel)
            && !cut.wrote_ahead(&rel, text.as_bytes())
        {
            super::migration::bodies_to_djot(threads);
        }
    };
    if mixed_bodies.is_some() {
        let path = root.join("orphan_comments.ron");
        if let Ok(text) = fs::read_to_string(&path) {
            turn_plain_bodies(&path, &text, &mut orphan_comments);
        }
    }
    admit_comment_bodies(&manifest, &mut orphan_comments, "orphan_comments.ron")?;
    let mut orphan_footnotes: Vec<FootnoteFile> = read_ron_vec(root, "orphan_footnotes.ron")?;
    crate::djot_depth::admit_footnotes(&mut orphan_footnotes)
        .context("footnotes orphan_footnotes.ron")?;
    // Additive like its neighbours: a pre-v5 bundle has no `templates.ron` and reads back
    // as zero templates. A *malformed* one is a hard error, matching every sibling here —
    // and for a sharper reason than consistency. Degrading to "no templates" would let
    // autosave rewrite the file from that empty state within seconds of opening, so a
    // typo in a hand-edited manifest would cost the writer every template permanently.
    // Refusing to open keeps the bytes on disk and is recoverable.
    let mut note_templates: Vec<NoteTemplateFile> = read_ron_vec(root, "templates.ron")?;
    for t in &mut note_templates {
        t.uid = super::binder_lists::uid_of_row(
            "template",
            &manifest.work.unique_id,
            t.uid,
            t.file_id,
            &t.created_at,
        );
    }
    let mut note_template_bodies = std::collections::BTreeMap::new();
    for t in &note_templates {
        let path = locator.locate(root, &t.path, "note-template body")?;
        crate::media::refuse_link(root, &path, "the note template")?;
        let text = fs::read_to_string(&path)
            .with_context(|| format!("reading note-template body {}", t.path))?;
        let text = crate::djot_depth::admit(text)
            .with_context(|| format!("note-template body {}", t.path))?;
        note_template_bodies.insert(t.file_id, text);
    }

    // The history log.
    //
    // **Deliberately not `read_ron_vec`**, whose contract is a hard error on
    // malformed input. Every sibling above holds manuscript content, where
    // refusing to open is the recoverable outcome. This file holds a convenience,
    // and a truncated index is not a reason to lock a writer out of their book —
    // so it degrades to an empty log.
    //
    // Blobs are loaded **eagerly**, not on demand, and that is load-bearing for
    // the zip shape: `read_zip` extracts into a tempdir that is gone by the time
    // `write_zip` packs a *fresh* staging directory, so a blob left on disk rather
    // than carried in memory would simply not be in the next archive. Thinning is
    // what bounds the cost; a blob whose file has vanished is skipped rather than
    // failing the open, and the next write prunes its index entry's claim on it.
    let history = {
        let index_path = root.join(HISTORY_INDEX);
        // A link is left out, like an unreadable index: the log is a convenience.
        let linked = crate::media::passes_through_link(root, &index_path);
        if linked {
            eprintln!(
                "skrib: ignoring history index {}: it is a link, not a file of the project",
                index_path.display()
            );
        }
        let read = if linked {
            Err(std::io::ErrorKind::NotFound.into())
        } else {
            fs::read_to_string(&index_path)
        };
        let entries: Vec<super::history::HistoryEntry> = match read {
            Err(_) => Vec::new(),
            Ok(text) => ron::from_str(&text).unwrap_or_else(|e| {
                eprintln!(
                    "skrib: ignoring unreadable history index {}: {e}",
                    index_path.display()
                );
                Vec::new()
            }),
        };
        let mut blobs = std::collections::BTreeMap::new();
        for hash in entries.iter().map(|e| e.hash.clone()) {
            if blobs.contains_key(&hash) {
                continue;
            }
            // Bounded like every other prose blob: the Versions pane parses
            // these, so an unbounded one aborts the process from there.
            // Dropping the blob rather than failing the open matches the rest of
            // the history reader, which treats a missing blob as a thinned entry
            // — a convenience file must not lock a writer out of their book.
            let blob_path = root.join(blob_relpath(&hash));
            if crate::media::passes_through_link(root, &blob_path) {
                eprintln!(
                    "skrib: ignoring history blob {}: it is a link, not a file of the project",
                    blob_path.display()
                );
                continue;
            }
            if let Ok(text) = fs::read_to_string(&blob_path)
                && let Ok(text) = crate::djot_depth::admit(text)
            {
                blobs.insert(hash, text);
            }
        }
        // Drop entries whose blob is gone, so the in-memory log never claims prose
        // it cannot produce — which is exactly what `write_folder` asserts.
        let entries = entries
            .into_iter()
            .filter(|e| blobs.contains_key(&e.hash))
            .collect();
        super::history::HistoryLog { entries, blobs }
    };

    // Assets. `fs::read`, not `read_to_string` — this is the one part of a
    // bundle that is not UTF-8, and every other reader here would reject it.
    let assets: Vec<AssetFile> = read_ron_vec(root, "assets.ron")?;
    // Absent before v14, and an absent ladder is a legitimate "no statuses" state, so
    // `read_ron_vec` returning empty for a missing file is exactly right here.
    let statuses: Vec<BinderStatusFile> = read_ron_vec(root, "statuses.ron")?;
    // Absent before v17, and an absent list is the "nothing attached" state.
    let resources: Vec<ResourceFile> = read_ron_vec(root, "resources.ron")?;
    // Each stored file pointed at, never read. A missing one is not an error, unlike a
    // missing asset: the resource's card loads and shows its file as missing, and the
    // writer can locate it or remove it. Its path is rebuilt from `uid` and `file_name`,
    // the same rule the writer follows, rather than trusted from the row. One reached
    // through a symbolic link is left out the same way, and said: its bytes are not the
    // project's, and a blob over it would copy them into the next archive or backup
    // (see `media::passes_through_link`).
    let mut resource_blobs = std::collections::BTreeMap::new();
    for r in &resources {
        if r.kind != common::entities::ResourceKind::StoredFile {
            continue;
        }
        let rel = crate::slug::resource_relpath(r.uid, &r.file_name);
        let Ok(mut path) = locator.locate(root, &rel, "resource") else {
            continue;
        };
        // Under the name an earlier build gave it, when today's is not there: see
        // `slug::legacy_safe_file_name` for the rules that changed. Opening the project
        // renames it (`media::prune_resources_dir`), and a save writes today's name.
        if fs::symlink_metadata(&path).is_err()
            && let Some(legacy) = crate::slug::legacy_resource_relpath(r.uid, &r.file_name)
            && let Ok(found) = locator.locate(root, &legacy, "resource")
            && fs::symlink_metadata(&found).is_ok_and(|m| m.is_file() || m.is_symlink())
        {
            path = found;
        }
        if crate::media::passes_through_link(root, &path) {
            eprintln!(
                "skrib: ignoring resource {}: it is a link, not a file of the project",
                path.display()
            );
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let blob = match &keep {
            Some(keep) => crate::Blob::file_in(path, std::sync::Arc::clone(keep)),
            None => crate::Blob::file(path),
        };
        resource_blobs.insert(r.uid.hyphenated().to_string(), blob);
    }
    // Each asset is checked to be there, never read: its blob points at the file,
    // and only a writer that copies it somewhere opens it.
    let mut asset_blobs = std::collections::BTreeMap::new();
    for a in &assets {
        let path = locator.locate(root, &a.path, "asset")?;
        // A picture reached through a link is left out, like a stored resource above,
        // rather than refused: the project still opens, and its next save drops the row
        // whose bytes it never had (`from_entities` keeps only assets with a blob).
        if crate::media::passes_through_link(root, &path) {
            eprintln!(
                "skrib: ignoring asset {}: it is a link, not a file of the project",
                path.display()
            );
            continue;
        }
        let meta = fs::metadata(&path)
            .with_context(|| format!("reading asset {} ({})", a.file_name, a.path))?;
        if !meta.is_file() {
            anyhow::bail!("reading asset {} ({}): not a file", a.file_name, a.path);
        }
        let blob = match &keep {
            Some(keep) => crate::Blob::file_in(path, std::sync::Arc::clone(keep)),
            None => crate::Blob::file(path),
        };
        asset_blobs.insert(a.content_hash.clone(), blob);
    }

    // Every binder folder's list, then which of them are the manifest's binders (see
    // `binder_lists`): never decided by the order the disk lists the folders in.
    let mut found =
        super::binder_lists::find(root, Some(&manifest), seal.as_ref(), |items_path| {
            crate::media::refuse_link(root, items_path, "the binder list")?;
            if !items_path.is_file() {
                return Ok(None);
            }
            let text = fs::read_to_string(items_path)
                .with_context(|| format!("reading {}", items_path.display()))?;
            let list: ItemsFile = from_ron(&text, "items.ron")?;
            Ok(Some((text.into_bytes(), list)))
        })?;
    let resolved = super::binder_lists::resolve(&manifest, &found, unfinished.as_ref(), !sealed)?;
    let mut lists = Lists {
        tags,
        templates: note_templates,
        statuses,
        assets,
        resources,
        trash,
        paces,
        snapshots,
    };
    let mut doubtful = match unfinished.as_ref().filter(|cut| cut.mixes_numbers()) {
        Some(cut) => {
            super::two_numberings::translate(
                root, &manifest, cut, &mut lists, &mut found, &resolved,
            )
            .doubtful
        }
        // Without a seal nothing tells which file is of which save.
        None if !sealed => super::two_numberings::unsealed(&lists, &found, &resolved),
        None => Default::default(),
    };
    let Lists {
        tags,
        templates: note_templates,
        statuses,
        assets,
        resources,
        trash: mut trash_infos,
        paces,
        snapshots: progress_snapshots,
    } = lists;
    let mut lists: Vec<ItemsFile> = resolved
        .binders
        .iter()
        .map(|(number, at)| {
            let mut list = found[*at].list.clone();
            list.binder.file_id = *number;
            list
        })
        .collect();
    if resolved.by_place {
        manifest.binder_order = resolved.binders.iter().map(|(number, _)| *number).collect();
    }
    drop(found);
    // Before any prose is read: a leftover copy is not read at all.
    drop_interrupted_moves(&mut lists);

    let mut binders = Vec::with_capacity(lists.len());
    for itf in lists {
        let mut items = Vec::with_capacity(itf.items.len());
        for item in itf.items {
            let mut prose = std::collections::BTreeMap::new();
            let mut comments = std::collections::BTreeMap::new();
            let mut footnotes = std::collections::BTreeMap::new();
            for pr in &item.prose_refs {
                let prose_path = locator.locate(root, &pr.path, "prose")?;
                crate::media::refuse_link(root, &prose_path, "the prose file")?;
                let text = fs::read_to_string(&prose_path)
                    .with_context(|| format!("reading prose {}", pr.path))?;
                // Refuse before the prose can reach an editor or an exporter: the
                // Djot parser's recursion is unbounded and a stack overflow is an
                // abort, not a panic, so there is no later place to catch this.
                let text =
                    crate::djot_depth::admit(text).with_context(|| format!("prose {}", pr.path))?;
                prose.insert(pr.file_id, text);

                // Additive and optional: a bundle written before comments existed —
                // or any content the writer never annotated — simply has no sidecar,
                // which reads back as "no comments" rather than as an error. That is
                // what lets this ship without a `format_version` bump.
                //
                // Every body in a sidecar is Djot, parsed by the comment and footnote
                // cards and by the exporter, so it is refused here for the same reason
                // and in the same words as the prose beside it, naming the sidecar.
                if let (Some(dir), Some(fname)) = (
                    prose_path.parent(),
                    prose_path.file_name().and_then(|n| n.to_str()),
                ) {
                    // A comment list reached through a link is left out, a footnote list
                    // refused: a remark can be missing, words of the book cannot (see
                    // the module docs).
                    let cpath = locator.locate_child(dir, &comments_file_name(fname));
                    let linked = crate::media::passes_through_link(root, &cpath);
                    if linked {
                        eprintln!(
                            "skrib: ignoring comments {}: it is a link, not a file of the project",
                            cpath.display()
                        );
                    }
                    let ctext = if linked {
                        None
                    } else {
                        read_if_present(&cpath).with_context(|| {
                            format!("reading comments {}", comments_file_name(&pr.path))
                        })?
                    };
                    if let Some(ctext) = ctext {
                        let mut list: Vec<CommentFile> = from_ron(&ctext, "comments.ron")?;
                        turn_plain_bodies(&cpath, &ctext, &mut list);
                        admit_comment_bodies(&manifest, &mut list, &comments_file_name(&pr.path))?;
                        if !list.is_empty() {
                            comments.insert(pr.file_id, list);
                        }
                    }
                    let fpath = locator.locate_child(dir, &footnotes_file_name(fname));
                    crate::media::refuse_link(root, &fpath, "the footnote list")?;
                    let ftext = read_if_present(&fpath).with_context(|| {
                        format!("reading footnotes {}", footnotes_file_name(&pr.path))
                    })?;
                    if let Some(ftext) = ftext {
                        let mut list: Vec<FootnoteFile> = from_ron(&ftext, "footnotes.ron")?;
                        crate::djot_depth::admit_footnotes(&mut list).with_context(|| {
                            format!("footnotes {}", footnotes_file_name(&pr.path))
                        })?;
                        if !list.is_empty() {
                            footnotes.insert(pr.file_id, list);
                        }
                    }
                }
            }
            items.push(BundledItem {
                item,
                footnotes,
                prose,
                comments,
            });
        }
        binders.push(BundledBinder {
            binder: itf.binder,
            items,
        });
    }

    super::row_numbers::part_shared_text_numbers(&mut binders);
    if unfinished.is_some() || !doubtful.is_empty() {
        // A save cut short leaves the records of the trash as they were beside those it
        // was adding (see `write_folder_placing`): which of them hold is for the lists
        // to say.
        super::two_numberings::records_of_the_trashed(&binders, &mut trash_infos);
    }

    // Everything on disk the reader above did not claim. Walking the tree once,
    // *after* the modelled reads, is what makes this self-maintaining: a file
    // kind added to the format later needs no entry in a list here, and a file
    // kind this build has never heard of is preserved rather than dropped.
    //
    // Directories are not carried — only files. An empty directory holds no
    // data, and `write_if_changed` recreates any parent a carried file needs.
    //
    // Nor is anything under a hidden name, which is not entered at all: a `.git`
    // folder, a crash's leftover temporary file (see `carry::is_hidden`).
    let mut carried: BTreeMap<String, CarriedFile> = BTreeMap::new();
    let live = super::carry::stored_uids(&resources);
    let walk = walkdir::WalkDir::new(root)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(super::carry::walk_enters);
    for entry in walk {
        let entry = entry.with_context(|| format!("walking {}", root.display()))?;
        // The walk does not follow links (`WalkDir`'s default; only the project folder
        // itself is), so neither a linked file nor anything under a linked folder is
        // carried: its bytes are not the project's. A link is neither a file nor a
        // folder to the walk, and is said once here when nothing above reported it.
        let linked = entry.depth() > 0 && entry.path_is_symlink();
        if !linked && !entry.file_type().is_file() {
            continue;
        }
        let Some(key) = rel_key(root, entry.path()) else {
            continue;
        };
        if super::carry::modelled_in(&key, || Some(&manifest), &live)
            || super::carry::is_stray_bundle(&key)
        {
            continue;
        }
        if linked {
            eprintln!("skrib: not carrying {key}: it is a link, not a file of the project");
            continue;
        }
        let bytes = fs::read(entry.path())
            .with_context(|| format!("reading unmodelled bundle file {key}"))?;
        // Not told which binder it came from (`CarriedFile::binder`). Every save the
        // application makes reads what it carries from disk again, binder and all
        // (`carry::load_for_save`), and none uses this map. A tool that writes back a
        // bundle read here after renaming or moving a binder has to do the same, or
        // the files carried from that binder's folder go with the old folder.
        carried.insert(key, CarriedFile::new(bytes));
    }

    manifest.legacy_resource_dirs = carried
        .keys()
        .filter_map(|rel| super::carry::resource_owner(rel))
        .collect();
    let mut lineage = crate::lineage::load_folder(root);
    lineage.seen_beside(&progress_snapshots);
    let ahead = super::migration::Ahead {
        bodies: mixed_bodies.is_some(),
        milestones: unfinished
            .as_ref()
            .zip(fs::read(root.join("paces.ron")).ok())
            .is_some_and(|(cut, bytes)| cut.wrote_ahead("paces.ron", &bytes)),
    };
    let mut bundle = WorkBundle {
        manifest,
        tags,
        dict_words,
        text_replacement_rules,
        note_templates,
        statuses,
        note_template_bodies,
        assets,
        asset_blobs,
        resources,
        resource_blobs,
        trash_infos,
        paces,
        progress_snapshots,
        orphan_comments,
        orphan_footnotes,
        history,
        lineage,
        binders,
        carried,
    };
    let older = bundle.manifest.format_version < super::migration::MILESTONES_SAY_THEIR_KIND_FROM;
    if older && (ahead.bodies || ahead.milestones) {
        super::migration::advance(&mut bundle, ahead)?;
    }
    // The save that was cut short had named the state it was writing. If this is that
    // state, nothing in it was guessed wrongly.
    if !doubtful.is_empty()
        && let Some(record) = &bundle.lineage.record
        && record.head.fp == crate::lineage::state_fingerprint(&bundle)
    {
        doubtful.clear();
    }
    Ok((bundle, doubtful.into_iter().collect()))
}

/// Write the lineage record and its snapshots, and remove what is left of an
/// earlier one: `lineage.ron` when the bundle has none, every snapshot file the
/// bundle does not hold.
fn write_lineage(root: &Path, bundle: &WorkBundle, carried: &Carried) -> Result<()> {
    use crate::lineage::{LINEAGE_DIR, LINEAGE_FILE, snapshot_relpath};
    let lineage = &bundle.lineage;
    let record_path = root.join(LINEAGE_FILE);
    let record = match (&lineage.record, &lineage.unread_record) {
        (Some(record), _) => {
            let mut text = ron::ser::to_string_pretty(record, ron_layout())?;
            text.push('\n');
            Some(text)
        }
        (None, Some(text)) => Some(text.clone()),
        (None, None) => None,
    };
    match record {
        Some(text) => {
            write_if_changed(root, &record_path, text.as_bytes())?;
        }
        // Not through a link: the file it would remove is elsewhere.
        None if !crate::media::passes_through_link(root, &record_path) => {
            remove_owned(root, &record_path)?;
        }
        None => {}
    }
    let dir = root.join(LINEAGE_DIR);
    let mut expected: BTreeSet<String> = BTreeSet::new();
    if !lineage.snapshots.is_empty() {
        own_dir(root, &dir)?;
    }
    for (fp, text) in &lineage.snapshots {
        if !crate::lineage::is_fp(fp) {
            continue;
        }
        write_if_changed(root, &root.join(snapshot_relpath(fp)), text.as_bytes())?;
        expected.insert(format!("{fp}.ron"));
        // The texts it names, beside it: what the next save reads to know what
        // to keep of `history/`.
        if let Some(named) = lineage.pins.get(fp) {
            let mut list = String::with_capacity(named.len() * 65);
            for hash in named {
                list.push_str(hash);
                list.push('\n');
            }
            write_if_changed(
                root,
                &root.join(crate::lineage::pins_relpath(fp)),
                list.as_bytes(),
            )?;
            expected.insert(format!("{fp}.texts"));
        }
    }
    prune_dir(&dir, &expected, "ron", carried)?;
    prune_dir(&dir, &expected, "texts", carried)
}

/// Leave every binder item in one binder's list only, for `lists` read in manifest order.
///
/// A save cut short while it moved an item between binders leaves it in both lists: the
/// old binder's list still holds it, marked as moving out ([`ItemsFile::moving_out`]),
/// and the new binder's may name it already (see `write_binder_lists`). Read as it is,
/// the project would hold two items with one uid, and everything that finds an item by
/// its uid (an open tab, a mention, the version history, an extension) would find either
/// one. So a marked copy is dropped wherever another copy of the item is: the one in the
/// new binder is the one the writer last saw. A marked copy that is the only one is kept,
/// since the new binder's list does not name the item yet, and the marks themselves are
/// never kept past the read.
///
/// An item that is still in two lists after that was not put there by a save cut short
/// (a hand edit, say), and nothing tells which copy is stale. Both are kept, so no words
/// are lost, and each later copy gets a uid of its own, derived from its binder, its
/// place and its old uid (`bundle::derived_uid`), so that reading the same lists again
/// gives the same uid until a save writes it. Only the item's own uid is given anew.
///
/// A pure function of the lists: a second read of the same folder gives the same result.
fn drop_interrupted_moves(lists: &mut [ItemsFile]) {
    let mut copies: BTreeMap<uuid::Uuid, usize> = BTreeMap::new();
    for item in lists.iter().flat_map(|list| &list.items) {
        if !item.uid.is_nil() {
            *copies.entry(item.uid).or_default() += 1;
        }
    }
    for list in lists.iter_mut() {
        let moving: BTreeSet<uuid::Uuid> =
            std::mem::take(&mut list.moving_out).into_iter().collect();
        if moving.is_empty() {
            continue;
        }
        list.items.retain(|item| {
            let left_over =
                moving.contains(&item.uid) && copies.get(&item.uid).is_some_and(|&count| count > 1);
            if left_over && let Some(count) = copies.get_mut(&item.uid) {
                *count -= 1;
            }
            !left_over
        });
    }

    let mut seen: BTreeSet<uuid::Uuid> = BTreeSet::new();
    for list in lists.iter_mut() {
        for (row, item) in list.items.iter_mut().enumerate() {
            if item.uid.is_nil() || seen.insert(item.uid) {
                continue;
            }
            let old = item.uid;
            item.uid = (0u32..)
                .map(|attempt| {
                    super::bundle::derived_uid(
                        "skribisto binder item uid heal 2026-11",
                        &[
                            list.binder.uid.as_bytes(),
                            &list.binder.file_id.to_le_bytes(),
                            &(row as u64).to_le_bytes(),
                            old.as_bytes(),
                            &attempt.to_le_bytes(),
                        ],
                    )
                })
                .find(|uid| !copies.contains_key(uid) && !seen.contains(uid))
                .unwrap_or_else(uuid::Uuid::new_v4);
            seen.insert(item.uid);
            eprintln!(
                "skrib: the item {old} is in more than one binder; the copy in binder {} is \
                 given the uid {}",
                list.binder.file_id, item.uid
            );
        }
    }
}

/// Hold the bodies in one file of comment threads to what the Djot parser can be given
/// (`djot_depth::admit`, which may join a body's lines in place), naming `file` when one
/// cannot be, if `manifest`'s bundle stores them as Djot.
///
/// A bundle stamped before [`COMMENT_BODIES_ARE_DJOT_FROM`] stores them as plain text,
/// which nothing parses as it stands: `migrate_bundle` rewrites each one as the Djot that
/// reads back as the same words, and that Djot is within the ceiling whatever the words
/// were (`plain_text_to_djot_verbatim`). Refusing such a body for looking nested would lock
/// a writer out of an older project over a remark that could never have reached the
/// parser as nesting.
fn admit_comment_bodies(
    manifest: &ProjectManifest,
    threads: &mut [CommentFile],
    file: &str,
) -> Result<()> {
    if manifest.format_version < COMMENT_BODIES_ARE_DJOT_FROM {
        return Ok(());
    }
    crate::djot_depth::admit_comments(threads).with_context(|| format!("comments {file}"))
}

/// The list in the work-level manifest `name` of the project folder `root`, empty when
/// the file is not there. One reached through a link is refused like every manifest
/// (see the module docs): read as missing, its list would be saved back empty.
///
/// Only a file that is not there reads as empty. One that is there and cannot be read
/// (see [`read_if_present`]) refuses the project, like one that does not parse.
fn read_ron_vec<T: DeserializeOwned>(root: &Path, name: &str) -> Result<Vec<T>> {
    let path = root.join(name);
    crate::media::refuse_link(root, &path, "the list")?;
    match read_if_present(&path).with_context(|| format!("reading {name}"))? {
        Some(text) => from_ron(&text, name),
        None => Ok(Vec::new()), // a missing optional manifest = empty
    }
}

/// The text of the file at `path`, or `None` when there is no file there.
///
/// Every other failure is an error: a byte that is not UTF-8, a permission refused, a
/// file a sync client holds locked. Read as missing, the list in such a file would open
/// empty, and the next save, seeing nothing to keep, would delete the file and the
/// comments, footnotes or tags in it. Refused, the file stays on disk as it is, the
/// same as a file that does not parse.
fn read_if_present(path: &Path) -> std::io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
