// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Which binder folder holds which binder of a project folder.
//!
//! The manifest lists the binders by number (`ProjectManifest::binder_order`), and each
//! folder under `binders/` holds a list, `items.ron`, that says the number of its binder.
//! The manifest is written last. As long as a binder keeps its number from one save to
//! the next, whatever mix of old and new lists a save cut short leaves is found by the
//! manifest beside it, and every save of this build keeps them (`row_numbers`).
//!
//! Builds up to 3.7.1 wrote the store's numbers, which are given anew at each opening. A
//! save of theirs cut short before the manifest leaves lists under two numberings at
//! once: a number of the manifest may be in no list, and the project was refused, or in
//! another binder's, and the project opened with a binder missing, there twice, or in
//! another's place. The numbers alone cannot tell; the places can. A binder's folder is
//! named by its place in the manifest (`01-`, `02-`…), the seal of a save that did not
//! finish lists the folders there were before it, and a list written over for another
//! binder was set aside first, under a name that says which folder it was in. So the
//! folder there was at each place, or what was set aside from it, holds the binder the
//! manifest means, and its `uid` says which of the lists on disk are that binder's.
//!
//! [`resolve`] is that reading. [`settle`] writes it down, so that a save over such a
//! folder starts from one where the numbers are right.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use uuid::Uuid;

use super::bundle::{BinderFile, ItemsFile, ProjectManifest};
use super::folder_io::{SET_ASIDE_PREFIX, remove_owned, ron_layout, set_aside_name, to_ron};
use super::folder_state::{Entry, Listing, entry_of_bytes};
use super::locate::nfc;
use super::seal::{Seal, SealState};
use super::shape::MANIFEST_NAME;
use super::slug::binder_dir_name;
use super::two_numberings::{Translation, translate};

/// One `items.ron` found under `binders/`.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub(crate) list: ItemsFile,
    /// Its bytes on disk.
    pub(crate) bytes: Vec<u8>,
    /// The name of its folder.
    pub(crate) folder: std::ffi::OsString,
    /// Whether it is one no list of the project named and the writer chose to keep
    /// (`seal::Seal::kept`): the folder a binder had before a save that was cut short,
    /// for one. Saves leave it there, as it was.
    pub(crate) kept: bool,
}

impl Found {
    /// Whether the folder is hidden: a list a save set aside before it wrote another
    /// binder's in its place (`folder_io::write_binder_lists`).
    pub(crate) fn set_aside(&self) -> bool {
        self.folder.as_encoded_bytes().starts_with(b".")
    }

    fn name(&self) -> Option<String> {
        self.folder.to_str().map(nfc)
    }

    /// Whether the folder is named as a save names that of the binder at `place`.
    fn named_as_saved(&self, place: usize) -> bool {
        self.name() == Some(nfc(&binder_dir_name(place, &self.list.binder.name)))
    }

    /// Its path in the project folder, as a listing has it.
    pub(crate) fn rel(&self) -> Option<String> {
        Some(format!("binders/{}/items.ron", self.folder.to_str()?))
    }

    fn path(&self, binders_dir: &Path) -> PathBuf {
        binders_dir.join(&self.folder).join("items.ron")
    }
}

/// Every binder list of the project at `root`, in the order of their folders' names,
/// those set aside last. `seal` is the folder's, which names the lists the writer keeps
/// beside the project's own. `read` takes one file: `None` for a list to leave out.
///
/// A row with no `uid`, from a project written before rows had one, is given the one
/// every read of it gives ([`give_uids`]).
pub(crate) fn find(
    root: &Path,
    manifest: Option<&ProjectManifest>,
    seal: Option<&Seal>,
    read: impl Fn(&Path) -> Result<Option<(Vec<u8>, ItemsFile)>>,
) -> Result<Vec<Found>> {
    let Ok(entries) = std::fs::read_dir(root.join("binders")) else {
        return Ok(Vec::new());
    };
    let work = manifest.map_or("", |m| m.work.unique_id.as_str());
    let mut found = Vec::new();
    for entry in entries.flatten() {
        if let Some((bytes, mut list)) = read(&entry.path().join("items.ron"))? {
            give_uids(work, &mut list);
            found.push(Found {
                list,
                bytes,
                kept: false,
                folder: entry.file_name(),
            });
        }
    }
    if let Some(seal) = seal {
        note_kept(&mut found, &seal.kept);
    }
    found.sort_by_key(|f| (f.set_aside(), f.folder.clone()));
    Ok(found)
}

/// Say of each of `found` whether it is among `kept`, the files the writer keeps though no
/// list of the project names them.
pub(crate) fn note_kept(found: &mut [Found], kept: &BTreeSet<String>) {
    let kept: BTreeSet<String> = kept.iter().map(|rel| nfc(rel)).collect();
    for f in found {
        let name = f.folder.to_str();
        f.kept = name.is_some_and(|name| kept.contains(&nfc(&format!("binders/{name}/items.ron"))));
    }
}

/// The `uid` of a row that has none on disk, the same at every read: made from what the
/// row says of itself that no save changes, its number in the file among it. Given the
/// same way when a save looks for the rows it is about to write over, so that a project
/// written before rows had a `uid` is known again by the save that gives it them.
pub(crate) fn uid_of_row(kind: &str, work: &str, uid: Uuid, number: u64, created: &str) -> Uuid {
    if !uid.is_nil() {
        return uid;
    }
    super::bundle::derived_uid(
        "skribisto row without a uid 2026-12",
        &[
            kind.as_bytes(),
            work.as_bytes(),
            &number.to_le_bytes(),
            created.as_bytes(),
        ],
    )
}

fn give_uids(work: &str, list: &mut ItemsFile) {
    let b = &mut list.binder;
    b.uid = uid_of_row("binder", work, b.uid, b.file_id, &b.created_at);
    for i in &mut list.items {
        i.uid = uid_of_row("item", work, i.uid, i.file_id, &i.created_at);
    }
}

/// What the seal says of a save that did not finish.
pub(crate) struct Unfinished {
    /// The files of the folder before that save.
    before: BTreeMap<String, Entry>,
    /// Those among them the writer had chosen to keep though no list named them: a
    /// binder list there is no binder's ([`Found::kept`]).
    kept: BTreeSet<String>,
    /// Whether it wrote its manifest: every list was written before that, and what is
    /// left of the folders there were is only what it had still to remove.
    committed: bool,
    keeps_numbers: bool,
    /// [`super::seal::Seal::ahead`].
    ahead: BTreeSet<String>,
    translation: Option<Translation>,
}

impl Unfinished {
    /// `None` when no save was cut short in the folder `seal` is of, whose manifest holds
    /// `manifest_text`.
    pub(crate) fn of(seal: Option<&Seal>, manifest_text: &str) -> Option<Unfinished> {
        let seal = seal?;
        let manifest = entry_of_bytes(MANIFEST_NAME, manifest_text.as_bytes());
        (seal.state == SealState::Saving).then(|| Unfinished {
            committed: seal.files.get(MANIFEST_NAME) != Some(&manifest),
            before: seal.files.clone(),
            kept: seal.kept.clone(),
            keeps_numbers: seal.keeps_numbers,
            ahead: seal.ahead.clone(),
            translation: seal.translation.clone(),
        })
    }

    /// For a folder whose manifest says an older format, so that no save of this build
    /// wrote it: whether the file `rel`, which holds `bytes`, is as this build writes it
    /// all the same, by that save or by one cut short before it.
    pub(crate) fn wrote_ahead(&self, rel: &str, bytes: &[u8]) -> bool {
        self.is_ahead(rel, &entry_of_bytes(rel, bytes))
    }

    fn is_ahead(&self, rel: &str, entry: &Entry) -> bool {
        self.ahead.contains(rel) || self.before.get(rel) != Some(entry)
    }

    /// Whether what it left names rows by two numberings (`two_numberings`).
    pub(crate) fn mixes_numbers(&self) -> bool {
        !self.keeps_numbers && !self.committed
    }

    pub(crate) fn before(&self) -> &BTreeMap<String, Entry> {
        &self.before
    }

    pub(crate) fn translation(&self) -> Option<&Translation> {
        self.translation.as_ref()
    }

    /// Whether the list is not what its folder held before that save.
    pub(crate) fn wrote_list(&self, f: &Found) -> bool {
        f.folder.to_str().is_some_and(|folder| {
            let rel = format!("binders/{folder}/items.ron");
            self.before.get(&rel) != Some(&entry_of_bytes(&rel, &f.bytes))
        })
    }

    /// The folders there were at each of `places` places, by the number their names
    /// start with.
    fn folders(&self, places: usize) -> Vec<Vec<&str>> {
        let mut out = vec![Vec::new(); places];
        for folder in self.folders_of_lists() {
            if let Some(at) = place_of(folder).and_then(|place| out.get_mut(place)) {
                at.push(folder);
            }
        }
        out
    }
}

impl Unfinished {
    /// The number the list in `folder` had before that save, when it is still to be seen. A
    /// list in a folder no save names so was never written over, but for the mark of what
    /// leaves it.
    fn number_before(&self, folder: &str, found: &[Found]) -> Option<u64> {
        let aside = set_aside_name(std::ffi::OsStr::new(folder));
        let as_it_was = |f: &&Found| {
            f.folder == aside
                || f.folder == folder && (place_of(folder).is_none() || !self.wrote_list(f))
        };
        let f = found.iter().find(as_it_was)?;
        Some(f.list.binder.file_id)
    }

    /// The folder there was of the binder the manifest numbers `number`, `here` being
    /// those at its place. Nearly always one, and that is it. When somebody renamed a
    /// folder, or there are two at one place, the list that still has the number says it,
    /// or else what the lists that have another leave.
    fn folder_of<'a>(&'a self, number: u64, here: &[&'a str], found: &[Found]) -> Option<&'a str> {
        let only = |mut folders: Vec<&'a str>| folders.pop().filter(|_| folders.is_empty());
        let before = |folder: &str| self.number_before(folder, found);
        let left = here.iter().copied();
        let left = only(
            left.filter(|f| before(f).is_none_or(|n| n == number))
                .collect(),
        );
        if here.len() == 1 && left.is_some() {
            return left;
        }
        let numbered = self
            .folders_of_lists()
            .filter(|f| before(f) == Some(number));
        only(numbered.collect()).or(left)
    }

    /// The folders of binders there were before that save.
    fn folders_of_lists(&self) -> impl Iterator<Item = &str> {
        let lists = self.before.keys().filter(|rel| !self.kept.contains(*rel));
        lists.filter_map(|rel| {
            rel.strip_prefix("binders/")?
                .strip_suffix("/items.ron")
                .filter(|folder| !folder.contains('/'))
        })
    }
}

/// For the seal a save is about to write in the project folder `root`, which holds
/// `listing`: see [`super::seal::Seal::ahead`]. Empty in nearly every folder, whose
/// manifest says the format of today, or which no save was cut short in.
pub(crate) fn written_ahead(root: &Path, listing: &Listing) -> BTreeSet<String> {
    let Ok(text) = super::shape::read_manifest_text(root) else {
        return BTreeSet::new();
    };
    let older = ron::from_str::<ProjectManifest>(&text)
        .is_ok_and(|manifest| manifest.format_version < super::bundle::FORMAT_VERSION);
    if !older {
        return BTreeSet::new();
    }
    let Some(cut) = Unfinished::of(super::seal::read(root).as_ref(), &text) else {
        return BTreeSet::new();
    };
    // Only what a step of `migration` could not be run on twice.
    let turned_once = |rel: &str| rel.ends_with("comments.ron") || rel == "paces.ron";
    listing
        .files
        .iter()
        .filter(|(rel, entry)| turned_once(rel) && cut.is_ahead(rel, entry))
        .map(|(rel, _)| rel.clone())
        .collect()
}

/// The place, from 0, a folder's name starts with (see [`binder_dir_name`]).
pub(crate) fn place_of(folder: &str) -> Option<usize> {
    let (digits, _) = folder.split_once('-')?;
    digits.parse::<usize>().ok()?.checked_sub(1)
}

/// The binders of a project folder, each with its number and the position in what was
/// found of the list to read it from.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Resolved {
    pub(crate) binders: Vec<(u64, usize)>,
    /// Whether the numbers on disk were left aside, for the places.
    pub(crate) by_place: bool,
}

/// The binders `manifest` lists, among `found`. An error when one is in no list.
///
/// `unfinished` is what a save cut short left word of. `may_guess` is for a folder with
/// no seal at all, where a build that wrote none may have been cut short: the names of
/// the folders are then asked before the project is refused.
pub(crate) fn resolve(
    manifest: &ProjectManifest,
    found: &[Found],
    unfinished: Option<&Unfinished>,
    may_guess: bool,
) -> Result<Resolved> {
    if let Some(cut) = unfinished.filter(|cut| cut.mixes_numbers())
        && let Some(binders) = by_places_before(manifest, found, cut)
    {
        return Ok(Resolved {
            binders,
            by_place: true,
        });
    }
    match by_number(manifest, found, unfinished) {
        Ok(binders) => Ok(Resolved {
            binders,
            by_place: false,
        }),
        Err(refused) => match may_guess
            .then(|| by_folder_names(manifest, found))
            .flatten()
        {
            Some(binders) => Ok(Resolved {
                binders,
                by_place: true,
            }),
            None => Err(refused),
        },
    }
}

/// By the numbers, which are right in every folder but one a build up to 3.7.1 left half
/// written.
///
/// Two folders can hold lists of one number: the folder a binder had before it was
/// renamed, when the save was stopped before it removed that list, one a sync service
/// brought back, or one copied by hand. One the writer chose to keep as it was comes
/// after any other. The binder's own is then the folder named as a save names it, from
/// the binder's place and the name its own list gives; of several so named, one the
/// stopped save wrote, then the one changed last. With none so named (a folder renamed by
/// hand) the first by name is taken, so that the same folder opens the same way every
/// time and on every computer.
fn by_number(
    manifest: &ProjectManifest,
    found: &[Found],
    unfinished: Option<&Unfinished>,
) -> Result<Vec<(u64, usize)>> {
    // A copy the writer keeps does not stand for the binder's own: with the binder's folder
    // written over, what was set aside from it is the newer of the two.
    let in_a_folder: BTreeSet<Uuid> = found
        .iter()
        .filter(|f| !f.set_aside() && !f.kept)
        .map(|f| f.list.binder.uid)
        .collect();
    let mut taken = BTreeSet::new();
    manifest
        .binder_order
        .iter()
        .enumerate()
        .map(|(place, number)| {
            let candidates: Vec<usize> = (0..found.len())
                .filter(|at| {
                    let f = &found[*at];
                    f.list.binder.file_id == *number
                        && !taken.contains(at)
                        && !(f.set_aside() && in_a_folder.contains(&f.list.binder.uid))
                })
                .collect();
            let chosen = first_max(&candidates, |at| {
                let f = &found[at];
                let named = f.named_as_saved(place);
                (
                    !f.kept,
                    !f.set_aside(),
                    named,
                    named && unfinished.is_some_and(|cut| cut.wrote_list(f)),
                    named.then(|| changed(&f.list.binder)),
                )
            })
            .ok_or_else(|| {
                anyhow::anyhow!("binder {number} listed in manifest but no items.ron found")
            })?;
            for other in candidates.iter().filter(|at| **at != chosen) {
                eprintln!(
                    "skrib: ignoring binder folder {}: another folder holds the same binder",
                    found[*other].folder.display()
                );
            }
            taken.extend(candidates);
            Ok((*number, chosen))
        })
        .collect()
}

/// By the folders there were before a save of a build up to 3.7.1 that stopped before
/// its manifest: the manifest is the one those folders were written with.
///
/// `None` when they do not say it: a place whose folder is not known for certain
/// ([`Unfinished::folder_of`]), or two places of one binder.
fn by_places_before(
    manifest: &ProjectManifest,
    found: &[Found],
    cut: &Unfinished,
) -> Option<Vec<(u64, usize)>> {
    let numbers = &manifest.binder_order;
    let mut binders: Vec<(u64, usize)> = Vec::new();
    let mut own: Vec<(Uuid, String)> = Vec::new();
    for (place, folders) in cut.folders(numbers.len()).into_iter().enumerate() {
        let folder = cut.folder_of(numbers[place], &folders, found)?;
        let aside = set_aside_name(std::ffi::OsStr::new(folder));
        let f = found
            .iter()
            .find(|f| f.folder == aside)
            .or_else(|| found.iter().find(|f| f.folder == folder))?;
        let uid = f.list.binder.uid;
        if own.iter().any(|(other, _)| *other == uid) {
            return None;
        }
        own.push((uid, folder.to_string()));
    }
    for ((uid, folder), number) in own.iter().zip(numbers) {
        // A binder that has a list in another folder than the one it had was written
        // there by the save: that is the newer one, and holds what was moved into it.
        let lists: Vec<usize> = (0..found.len())
            .filter(|at| found[*at].list.binder.uid == *uid)
            .collect();
        let chosen = first_max(&lists, |at| {
            let f = &found[at];
            (
                !f.kept,
                !f.set_aside(),
                f.folder != folder.as_str(),
                changed(&f.list.binder),
            )
        })?;
        binders.push((*number, chosen));
    }

    // A binder the stopped save was adding, when it holds an item no other list does any
    // more: those builds took an item out of its old binder's list before the manifest
    // named the new one. Without it the item would be lost.
    if manifest.format_version >= 3 {
        let mut held: BTreeSet<Uuid> = binders
            .iter()
            .flat_map(|(_, at)| &found[*at].list.items)
            .map(|item| item.uid)
            .collect();
        for (at, f) in found.iter().enumerate() {
            let new = !f.set_aside()
                && cut.wrote_list(f)
                && !own.iter().any(|(uid, _)| *uid == f.list.binder.uid)
                && f.list.items.iter().any(|item| !held.contains(&item.uid));
            if !new {
                continue;
            }
            held.extend(f.list.items.iter().map(|item| item.uid));
            let number = 1 + binders
                .iter()
                .map(|(number, _)| *number)
                .chain(found.iter().map(|f| f.list.binder.file_id))
                .max()
                .unwrap_or(0)
                .min(i64::MAX as u64);
            let place = f.name().and_then(|name| place_of(&name));
            let place = place.unwrap_or(binders.len()).min(binders.len());
            binders.insert(place, (number, at));
        }
    }
    Some(binders)
}

/// By the names of the folders alone, for a folder with no seal, left half written by a
/// build that wrote none: one binder to each place, in folders named as a save names
/// them.
fn by_folder_names(manifest: &ProjectManifest, found: &[Found]) -> Option<Vec<(u64, usize)>> {
    let mut seen = BTreeSet::new();
    let mut binders = Vec::new();
    for (place, number) in manifest.binder_order.iter().enumerate() {
        let here: Vec<usize> = (0..found.len())
            .filter(|at| !found[*at].set_aside() && found[*at].named_as_saved(place))
            .collect();
        let uid = found[*here.first()?].list.binder.uid;
        let same = here.iter().all(|at| found[*at].list.binder.uid == uid);
        if !same || !seen.insert(uid) {
            return None;
        }
        let chosen = first_max(&here, |at| changed(&found[at].list.binder))?;
        binders.push((*number, chosen));
    }
    Some(binders)
}

/// When `binder` was last changed, for choosing between two lists of it.
fn changed(binder: &BinderFile) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    chrono::DateTime::parse_from_rfc3339(&binder.updated_at).ok()
}

/// The first of `among` that no other ranks above.
fn first_max<K: Ord>(among: &[usize], rank: impl Fn(usize) -> K) -> Option<usize> {
    let best = among.iter().map(|at| rank(*at)).max()?;
    among.iter().copied().find(|at| rank(*at) == best)
}

/// What [`settle`] says of the folder.
pub(crate) struct Settled {
    pub(crate) found: Option<Vec<Found>>,
    pub(crate) kept: BTreeSet<String>,
}

/// Before a save writes into the project folder `root`: when an earlier one was cut
/// short there, write down how the folder is read ([`resolve`], and
/// [`super::two_numberings`] for one an earlier build left), so that every binder's
/// lists bear the number the manifest on disk gives it, no two binders one number, and
/// every number means one thing in every file.
///
/// From there on the numbers are right whatever this save is stopped at, and the seal it
/// is about to write, which takes the place of the one that told of the earlier save, is
/// no longer needed to read the folder.
///
/// Each write leaves a folder that reads as before: first that seal, with how the numbers
/// of the files to come are to be read; then these files, during which the seal still
/// tells the places; then the manifest, only when a binder is added to it; then the seal
/// says that the numbers are right, and which files the writer keeps; and last the second
/// lists of a binder go. Of the files kept, `kept` are those no seal says yet: a list among
/// them can be of the same binder as one the project reads.
///
/// The lists, when they are as they were found: nearly always, and the save that follows
/// has no need to read them again. And `kept`, less the lists the project is read from.
pub(crate) fn settle(root: &Path, kept: &BTreeSet<String>) -> Result<Settled> {
    let nothing_to_settle = |found| Settled {
        found,
        kept: kept.clone(),
    };
    let Ok(text) = super::shape::read_manifest_text(root) else {
        return Ok(nothing_to_settle(None));
    };
    let Ok(mut manifest) = ron::from_str::<ProjectManifest>(&text) else {
        return Ok(nothing_to_settle(None));
    };
    let seal = super::seal::read(root);
    let mut found = find(root, Some(&manifest), seal.as_ref(), |path| {
        super::folder_io::list_on_disk(root, path)
    })?;
    let unsealed = seal.is_none();
    let cut = Unfinished::of(seal.as_ref(), &text);
    // A folder that does not read has no numbers to keep: the save gives every row a new
    // one (`row_numbers`), and what is there stays unread until the manifest is written.
    let Ok(resolved) = resolve(&manifest, &found, cut.as_ref(), unsealed) else {
        return Ok(nothing_to_settle(Some(found)));
    };
    // A list the project is read from is no leftover yet, though the writer was told that a
    // save leaves it: a binder that changed place is read from the folder it had.
    let read_from: BTreeSet<String> = resolved
        .binders
        .iter()
        .filter_map(|(_, at)| Some(format!("binders/{}/items.ron", found[*at].name()?)))
        .collect();
    let left_over = |rel: &&String| !read_from.contains(&nfc(rel));
    let kept: BTreeSet<String> = kept.iter().filter(left_over).cloned().collect();
    if cut.is_none() && !resolved.by_place {
        return Ok(Settled {
            found: Some(found),
            kept,
        });
    }

    let mixed = cut.as_ref().is_some_and(Unfinished::mixes_numbers);
    if let Some(cut) = cut.as_ref().filter(|cut| cut.mixes_numbers()) {
        let mut lists = super::row_numbers::lists_on_disk(root, &manifest);
        let was = lists.clone();
        let mut translation = translate(root, &manifest, cut, &mut lists, &mut found, &resolved);
        if cut.translation().is_none() {
            // As the project reads whole, which can take a doubt away.
            translation.doubtful = super::folder_io::read_folder_noting(root, None)
                .map(|(_, doubtful)| doubtful.into_iter().collect())
                .unwrap_or(translation.doubtful);
            if let Some(mut seal) = super::seal::read(root) {
                seal.translation = Some(translation);
                super::seal::write(root, &seal)?;
            }
        }
        // Written over by this build, the goals are as it writes them, and a milestone says
        // its kind (`migration::Ahead`).
        if manifest.format_version < super::migration::MILESTONES_SAY_THEIR_KIND_FROM
            && lists.paces != was.paces
        {
            super::migration::kinds_of_milestones(&mut lists.paces);
        }
        let write = |name: &str, text: String| {
            super::folder_io::write_if_changed(root, &root.join(name), text.as_bytes())
        };
        if lists.tags != was.tags {
            write("tags.ron", to_ron(&lists.tags)?)?;
        }
        if lists.trash != was.trash {
            write("trash.ron", to_ron(&lists.trash)?)?;
        }
        if lists.paces != was.paces {
            write("paces.ron", to_ron(&lists.paces)?)?;
        }
        if lists.snapshots != was.snapshots {
            write("snapshots.ron", to_ron(&lists.snapshots)?)?;
        }
    }

    // Only now that the old numbers are known: a list left over is what tells some of them,
    // and what the reader went by. From here on it is not to be given its binder's number,
    // or it would pass for one that save wrote.
    let known = seal.iter().flat_map(|seal| &seal.kept).filter(left_over);
    let all_kept: BTreeSet<String> = known.chain(&kept).cloned().collect();
    note_kept(&mut found, &all_kept);
    let mut numbers: HashMap<Uuid, u64> = HashMap::new();
    for (number, at) in &resolved.binders {
        numbers.insert(found[*at].list.binder.uid, *number);
    }
    let mut used: BTreeSet<u64> = numbers.values().copied().collect();
    let mut next = found
        .iter()
        .map(|f| f.list.binder.file_id)
        .chain(used.iter().copied())
        .max()
        .unwrap_or(0);
    let mut unused = |used: &mut BTreeSet<u64>| {
        next = next.wrapping_add(1).max(1);
        while !used.insert(next) {
            next = next.wrapping_add(1).max(1);
        }
        next
    };
    for f in &found {
        let binder = &f.list.binder;
        numbers.entry(binder.uid).or_insert_with(|| {
            if used.insert(binder.file_id) {
                return binder.file_id;
            }
            unused(&mut used)
        });
    }
    // A second list of a binder, which is read from another. It goes in the end, unless the
    // writer keeps it, and has a number of its own from now on: were it to keep its
    // binder's, one that is where a save would put it would be read again as soon as the
    // numbers are gone by. One set aside still tells a place there was: it gets its own
    // only when no place is needed.
    let is_second = |at: usize, f: &Found| {
        let elsewhere = |(_, chosen): &(u64, usize)| {
            *chosen != at && found[*chosen].list.binder.uid == f.list.binder.uid
        };
        resolved.binders.iter().any(elsewhere)
    };
    let binders_dir = root.join("binders");
    for (at, f) in found.iter().enumerate() {
        let number = if is_second(at, f) && !f.set_aside() {
            unused(&mut used)
        } else {
            numbers[&f.list.binder.uid]
        };
        if mixed || f.list.binder.file_id != number {
            let mut list = f.list.clone();
            list.binder.file_id = number;
            let text = to_ron(&list)?;
            super::folder_io::write_if_changed(root, &f.path(&binders_dir), text.as_bytes())?;
        }
    }

    let order: Vec<u64> = resolved.binders.iter().map(|(number, _)| *number).collect();
    if order != manifest.binder_order {
        manifest.binder_order = order;
        let mut text = ron::ser::to_string_pretty(&manifest, ron_layout().struct_names(true))
            .context("writing the manifest")?;
        text.push('\n');
        super::folder_io::write_if_changed(root, &root.join(MANIFEST_NAME), text.as_bytes())?;
    }

    if mixed && let Some(mut seal) = super::seal::read(root) {
        let listing = Listing::scan(root).with_context(|| format!("listing {}", root.display()))?;
        seal.ahead = written_ahead(root, &listing);
        seal.files = listing.files;
        seal.stored = listing.stored;
        seal.kept = all_kept;
        seal.keeps_numbers = true;
        seal.translation = None;
        super::seal::write(root, &seal)?;
    }
    for (_, f) in found
        .iter()
        .enumerate()
        .filter(|(at, f)| !f.kept && is_second(*at, f))
    {
        let path = f.path(&binders_dir);
        if f.set_aside() {
            // Not to be read for the binder's own while the save has its list set aside
            // anew. The folder goes with that save, which alone removes hidden ones.
            let mut list = f.list.clone();
            list.binder.file_id = unused(&mut used);
            super::folder_io::write_if_changed(root, &path, to_ron(&list)?.as_bytes())?;
        } else {
            remove_owned(root, &path)?;
        }
    }
    Ok(Settled { found: None, kept })
}

/// A name for the hidden folder that keeps the list in `folder`, that no list still
/// needed is under: `needed` says so.
pub(crate) fn free_set_aside_name(
    folder: &std::ffi::OsStr,
    needed: impl Fn(&std::ffi::OsStr) -> bool,
) -> std::ffi::OsString {
    let first = set_aside_name(folder);
    if !needed(&first) {
        return first;
    }
    (2u32..)
        .map(|n| {
            let mut name = std::ffi::OsString::from(format!("{SET_ASIDE_PREFIX}{n}-"));
            name.push(folder);
            name
        })
        .find(|name| !needed(name))
        .unwrap_or(first)
}
