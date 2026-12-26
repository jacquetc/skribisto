// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The numbers rows are written under in a project folder.
//!
//! Rows of the format name each other by number (`file_id`): an item its tags, the
//! manifest its binders. A bundle gathered from the store bears the store's numbers, and
//! the store gives every row a new one each time a project is opened. Written as they
//! are, each file of the folder would change its numbering on its own, one after the
//! other, and a save cut short would leave files that name rows by numbers another file
//! has already given away: a binder not found, a scene under another tag, a reference to
//! another character.
//!
//! So a save into a folder writes every row under the number the folder already gives it,
//! known by what lasts (its `uid`, a picture's content), and a row the folder does not
//! know under one nothing there uses, not even to name a row that is gone. Any mix of the
//! files before and after such a save then means one thing. An archive is written whole
//! and replaced whole, and needs none of this.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use anyhow::Result;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use super::binder_lists::{Found, find, resolve, uid_of_row};
use super::bundle::*;
use super::two_numberings::Lists;

/// The numbers of one kind of row.
#[derive(Default)]
struct Numbers {
    /// The number each row on disk has, by what lasts of it.
    held: HashMap<String, u64>,
    /// The numbers of rows, on disk or given out here.
    rows: BTreeSet<u64>,
    /// Those, and every number that names one, or a row that is gone.
    used: BTreeSet<u64>,
    /// What each number of the bundle is written as.
    written: HashMap<u64, u64>,
}

impl Numbers {
    /// A row on disk. Of two rows under one number, which only a folder an earlier build
    /// left half written has, the first keeps it.
    fn on_disk(&mut self, key: String, number: u64) {
        self.used.insert(number);
        if self.rows.insert(number) {
            self.held.entry(key).or_insert(number);
        }
    }

    fn named_on_disk(&mut self, numbers: impl IntoIterator<Item = u64>) {
        self.used.extend(numbers);
    }

    fn fresh(&mut self) -> u64 {
        // The numbers of trashed binders are stored signed, so none goes past that. A
        // folder edited by hand up to there is filled from the bottom.
        let top = self.used.last().copied().unwrap_or(0);
        let mut number = if top < i64::MAX as u64 { top + 1 } else { 1 };
        while !self.used.insert(number) {
            number += 1;
        }
        self.rows.insert(number);
        number
    }

    /// Number the rows of the bundle: call it once, with all of them.
    fn give(&mut self, rows: impl IntoIterator<Item = (u64, String)>) {
        for (number, key) in rows {
            if self.written.contains_key(&number) {
                continue;
            }
            // Taken out: a second row of the same uid is another row.
            let given = self.held.remove(&key).unwrap_or_else(|| self.fresh());
            self.written.insert(number, given);
        }
    }

    /// `number`, which names a row, as it is written. One that names no row of the
    /// bundle keeps naming none.
    fn of(&mut self, number: u64) -> u64 {
        if let Some(given) = self.written.get(&number) {
            return *given;
        }
        if number == 0 {
            return 0;
        }
        let given = if self.rows.contains(&number) {
            self.fresh()
        } else {
            number
        };
        self.written.insert(number, given);
        given
    }

    fn one(&mut self, number: &mut u64) {
        *number = self.of(*number);
    }

    fn all(&mut self, numbers: &mut [u64]) {
        numbers.iter_mut().for_each(|number| self.one(number));
    }

    fn keys<V>(&mut self, map: &mut BTreeMap<u64, V>) {
        *map = std::mem::take(map)
            .into_iter()
            .map(|(number, value)| (self.of(number), value))
            .collect();
    }
}

#[derive(Default)]
struct AllNumbers {
    tags: Numbers,
    templates: Numbers,
    statuses: Numbers,
    assets: Numbers,
    resources: Numbers,
    binders: Numbers,
    items: Numbers,
    contents: Numbers,
}

fn key(uid: Uuid) -> String {
    uid.to_string()
}

fn contents(item: &BinderItemFile) -> impl Iterator<Item = (u64, Uuid)> {
    let inline = item.inline_contents.iter().map(|c| (c.file_id, c.uid));
    inline.chain(item.prose_refs.iter().map(|c| (c.file_id, c.uid)))
}

/// What lasts of a text: its uid, and for one that has none, from a project written
/// before texts had one, the item it is in and its part there.
fn content_key(item: &BinderItemFile, uid: Uuid, nth: usize) -> String {
    if uid.is_nil() {
        format!("{}:{nth}", item.uid)
    } else {
        key(uid)
    }
}

/// The rows of the list `name` on disk; none for a list that is not there, is a link or
/// does not parse, which the save writes over whole.
pub(crate) fn rows_on_disk<T: DeserializeOwned>(root: &Path, name: &str) -> Vec<T> {
    let path = root.join(name);
    if crate::media::passes_through_link(root, &path) {
        return Vec::new();
    }
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| ron::from_str(&text).ok())
        .unwrap_or_default()
}

/// The lists of the project folder `root`, but for the binders', each as
/// [`rows_on_disk`] gives it, and every row by the uid every read gives it.
pub(crate) fn lists_on_disk(root: &Path, manifest: &ProjectManifest) -> Lists {
    let work = manifest.work.unique_id.as_str();
    let mut lists = Lists {
        tags: rows_on_disk(root, "tags.ron"),
        templates: rows_on_disk(root, "templates.ron"),
        statuses: rows_on_disk(root, "statuses.ron"),
        assets: rows_on_disk(root, "assets.ron"),
        resources: rows_on_disk(root, "resources.ron"),
        trash: rows_on_disk(root, "trash.ron"),
        paces: rows_on_disk(root, "paces.ron"),
        snapshots: rows_on_disk(root, "snapshots.ron"),
    };
    for t in &mut lists.tags {
        t.uid = uid_of_row("tag", work, t.uid, t.file_id, &t.created_at);
    }
    for t in &mut lists.templates {
        t.uid = uid_of_row("template", work, t.uid, t.file_id, &t.created_at);
    }
    lists
}

impl AllNumbers {
    /// The numbers of the folder at `root`, whose binder lists are `lists`. Those the
    /// reader takes are put first.
    fn read(root: &Path, manifest: &ProjectManifest, lists: &mut [Found]) -> AllNumbers {
        let mut n = AllNumbers::default();
        let Lists {
            tags,
            templates,
            statuses,
            assets,
            resources,
            trash,
            paces,
            snapshots,
        } = lists_on_disk(root, manifest);
        // The lists the reader takes come first, whatever the names of their folders: a
        // copy of a binder's folder the writer keeps, or the one it had before, bears
        // numbers of another day, and none of them may stand for a row that is read.
        // `settle` ran before, so nothing of an earlier save is needed to tell which.
        let read = resolve(manifest, lists, None, true);
        if let Ok(read) = &read {
            let read: BTreeSet<_> = read
                .binders
                .iter()
                .map(|(_, at)| lists[*at].folder.clone())
                .collect();
            lists.sort_by_key(|f| !read.contains(&f.folder));
        }

        // Every row first, then every number that names one: a number in use for a row
        // is that row's.
        for t in &tags {
            n.tags.on_disk(key(t.uid), t.file_id);
        }
        for t in &templates {
            n.templates.on_disk(key(t.uid), t.file_id);
        }
        for s in &statuses {
            n.statuses.on_disk(key(s.uid), s.file_id);
        }
        for a in &assets {
            n.assets.on_disk(a.content_hash.clone(), a.file_id);
        }
        for r in &resources {
            n.resources.on_disk(key(r.uid), r.file_id);
        }
        for f in &*lists {
            // One binder can have two lists, under one number.
            n.binders
                .on_disk(key(f.list.binder.uid), f.list.binder.file_id);
            for item in &f.list.items {
                n.items.on_disk(key(item.uid), item.file_id);
                for (nth, (number, uid)) in contents(item).enumerate() {
                    n.contents.on_disk(content_key(item, uid, nth), number);
                }
            }
        }

        n.binders
            .named_on_disk(manifest.binder_order.iter().copied());
        n.tags.named_on_disk(manifest.work.tag_ids.iter().copied());
        for t in &tags {
            n.items.named_on_disk(t.creates_in);
            n.templates.named_on_disk(t.note_template);
        }
        for t in &trash {
            n.binders
                .named_on_disk(u64::try_from(t.origin_binder_id).ok());
            n.binders.named_on_disk(t.trashed_binder);
            n.items.named_on_disk(t.trashed_binder_item);
        }
        for p in &paces {
            n.items.named_on_disk(p.book_item);
            n.items
                .named_on_disk(p.milestones.iter().filter_map(|m| m.target_item));
        }
        for s in &snapshots {
            n.items.named_on_disk(s.book_item_ids.iter().copied());
            for part in &s.joined {
                n.items.named_on_disk(part.book_item_ids.iter().copied());
            }
        }
        for f in &*lists {
            n.items
                .named_on_disk(f.list.binder.item_order.iter().copied());
            for item in &f.list.items {
                n.statuses.named_on_disk(item.status_id);
                n.assets.named_on_disk(item.cover_id);
                n.resources.named_on_disk(item.resource_ids.iter().copied());
                n.tags.named_on_disk(item.tag_ids.iter().copied());
                for named in [&item.reference_ids, &item.point_of_view_ids, &item.book_ids] {
                    n.items.named_on_disk(named.iter().copied());
                }
            }
        }
        // A folder that does not read, which a save goes over only when the writer said to
        // replace it. Its numbers cannot be believed, so no row goes on under one: its
        // lists then name none of the rows written, and its manifest none of the binders,
        // until each is replaced.
        if read.is_err() {
            n.each(|kind| kind.held.clear());
        }
        n
    }

    fn each(&mut self, mut what: impl FnMut(&mut Numbers)) {
        for kind in [
            &mut self.tags,
            &mut self.templates,
            &mut self.statuses,
            &mut self.assets,
            &mut self.resources,
            &mut self.binders,
            &mut self.items,
            &mut self.contents,
        ] {
            what(kind);
        }
    }

    fn give(&mut self, b: &WorkBundle) {
        self.tags
            .give(b.tags.iter().map(|t| (t.file_id, key(t.uid))));
        self.templates
            .give(b.note_templates.iter().map(|t| (t.file_id, key(t.uid))));
        self.statuses
            .give(b.statuses.iter().map(|s| (s.file_id, key(s.uid))));
        self.assets
            .give(b.assets.iter().map(|a| (a.file_id, a.content_hash.clone())));
        self.resources
            .give(b.resources.iter().map(|r| (r.file_id, key(r.uid))));
        self.binders.give(
            b.binders
                .iter()
                .map(|bb| (bb.binder.file_id, key(bb.binder.uid))),
        );
        let items = || {
            b.binders
                .iter()
                .flat_map(|bb| bb.items.iter().map(|it| &it.item))
        };
        self.items
            .give(items().map(|item| (item.file_id, key(item.uid))));
        self.contents.give(items().flat_map(|item| {
            contents(item)
                .enumerate()
                .map(move |(nth, (number, uid))| (number, content_key(item, uid, nth)))
        }));
    }
}

/// The rows of `bundle` under the numbers a save into the project folder `root` writes
/// them with. `None` when there is no project there yet: the bundle's own are as good.
///
/// `found` is the folder's binder lists when the caller has just read them
/// ([`super::binder_lists::settle`]). They are given back for the write that follows.
///
/// Only what names rows is copied: the history, the lineage, the files carried and the
/// bytes of pictures and stored files are left empty, to be taken from `bundle`.
///
/// Rows nothing names (comments, footnotes, words, trash records and the like) keep the
/// numbers they have.
///
/// A field added to the format that names a row has to be written here too, as in
/// `fingerprint::canonicalise_ids`, which does not compile until it is told of the
/// field: `every_reference_is_renumbered` then fails until this function is.
pub(crate) fn as_the_folder_has_them(
    root: &Path,
    bundle: &WorkBundle,
    found: Option<Vec<Found>>,
) -> Result<Option<(WorkBundle, Vec<Found>)>> {
    let Some(manifest) = super::shape::read_manifest_text(root)
        .ok()
        .and_then(|text| ron::from_str::<ProjectManifest>(&text).ok())
    else {
        return Ok(None);
    };
    let mut found = match found {
        Some(found) => found,
        None => {
            let seal = super::seal::read(root);
            find(root, Some(&manifest), seal.as_ref(), |path| {
                super::folder_io::list_on_disk(root, path)
            })?
        }
    };
    let mut n = AllNumbers::read(root, &manifest, &mut found);
    n.give(bundle);
    Ok(Some((renumbered(bundle, &mut n), found)))
}

fn renumbered(bundle: &WorkBundle, n: &mut AllNumbers) -> WorkBundle {
    let mut b = WorkBundle {
        manifest: bundle.manifest.clone(),
        tags: bundle.tags.clone(),
        dict_words: bundle.dict_words.clone(),
        text_replacement_rules: bundle.text_replacement_rules.clone(),
        note_templates: bundle.note_templates.clone(),
        note_template_bodies: bundle.note_template_bodies.clone(),
        statuses: bundle.statuses.clone(),
        assets: bundle.assets.clone(),
        asset_blobs: Default::default(),
        resources: bundle.resources.clone(),
        resource_blobs: Default::default(),
        trash_infos: bundle.trash_infos.clone(),
        paces: bundle.paces.clone(),
        progress_snapshots: bundle.progress_snapshots.clone(),
        orphan_comments: bundle.orphan_comments.clone(),
        orphan_footnotes: bundle.orphan_footnotes.clone(),
        binders: bundle.binders.clone(),
        history: Default::default(),
        lineage: Default::default(),
        carried: Default::default(),
    };

    n.binders.all(&mut b.manifest.binder_order);
    n.tags.all(&mut b.manifest.work.tag_ids);
    for t in &mut b.tags {
        n.tags.one(&mut t.file_id);
        t.creates_in.iter_mut().for_each(|id| n.items.one(id));
        t.note_template
            .iter_mut()
            .for_each(|id| n.templates.one(id));
    }
    for t in &mut b.note_templates {
        n.templates.one(&mut t.file_id);
    }
    n.templates.keys(&mut b.note_template_bodies);
    for s in &mut b.statuses {
        n.statuses.one(&mut s.file_id);
    }
    for a in &mut b.assets {
        n.assets.one(&mut a.file_id);
    }
    for r in &mut b.resources {
        n.resources.one(&mut r.file_id);
    }
    for t in &mut b.trash_infos {
        // Zero is "no binder of origin", and a negative one names none either.
        if let Ok(origin) = u64::try_from(t.origin_binder_id) {
            t.origin_binder_id = i64::try_from(n.binders.of(origin)).unwrap_or(0);
        }
        t.trashed_binder.iter_mut().for_each(|id| n.binders.one(id));
        t.trashed_binder_item
            .iter_mut()
            .for_each(|id| n.items.one(id));
    }
    for p in &mut b.paces {
        p.book_item.iter_mut().for_each(|id| n.items.one(id));
        for m in &mut p.milestones {
            m.target_item.iter_mut().for_each(|id| n.items.one(id));
        }
    }
    for s in &mut b.progress_snapshots {
        n.items.all(&mut s.book_item_ids);
        for part in &mut s.joined {
            n.items.all(&mut part.book_item_ids);
        }
    }
    for bb in &mut b.binders {
        n.binders.one(&mut bb.binder.file_id);
        n.items.all(&mut bb.binder.item_order);
        for it in &mut bb.items {
            let item = &mut it.item;
            n.items.one(&mut item.file_id);
            item.status_id.iter_mut().for_each(|id| n.statuses.one(id));
            item.cover_id.iter_mut().for_each(|id| n.assets.one(id));
            n.resources.all(&mut item.resource_ids);
            n.items.all(&mut item.reference_ids);
            n.items.all(&mut item.point_of_view_ids);
            n.items.all(&mut item.book_ids);
            n.tags.all(&mut item.tag_ids);
            for c in &mut item.inline_contents {
                n.contents.one(&mut c.file_id);
            }
            for c in &mut item.prose_refs {
                n.contents.one(&mut c.file_id);
            }
            n.contents.keys(&mut it.prose);
            n.contents.keys(&mut it.comments);
            n.contents.keys(&mut it.footnotes);
        }
    }
    b
}

/// Give every text of `binders` a number of its own.
///
/// A comment or a footnote is attached to its text by that number, across the whole
/// project, and the texts of two binders can bear the same one in a folder a build up to
/// 3.7.1 left half written: the remark would open on another scene. Which text each is
/// beside is known by the file it is in, so nothing is guessed.
pub(crate) fn part_shared_text_numbers(binders: &mut [BundledBinder]) {
    let mut n = BTreeSet::new();
    let items = || binders.iter().flat_map(|bb| &bb.items);
    let used: BTreeSet<u64> = items()
        .flat_map(|it| contents(&it.item))
        .map(|(number, _)| number)
        .collect();
    let mut new = Numbers {
        used,
        ..Numbers::default()
    };
    for it in binders.iter_mut().flat_map(|bb| &mut bb.items) {
        let numbers: Vec<u64> = contents(&it.item).map(|(number, _)| number).collect();
        let shared: BTreeMap<u64, u64> = numbers
            .iter()
            .filter(|number| n.contains(*number))
            .map(|number| (*number, new.fresh()))
            .collect();
        n.extend(numbers);
        if shared.is_empty() {
            continue;
        }
        let of = |number: u64| shared.get(&number).copied().unwrap_or(number);
        fn keys<V>(map: &mut BTreeMap<u64, V>, of: impl Fn(u64) -> u64) {
            *map = std::mem::take(map)
                .into_iter()
                .map(|(number, value)| (of(number), value))
                .collect();
        }
        for c in &mut it.item.inline_contents {
            c.file_id = of(c.file_id);
        }
        for c in &mut it.item.prose_refs {
            c.file_id = of(c.file_id);
        }
        keys(&mut it.prose, of);
        keys(&mut it.comments, of);
        keys(&mut it.footnotes, of);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::tests::{bundle_with_every_id, renumber};

    /// The numbers of `n`, all given out before, so that every row and every reference
    /// has to change.
    fn all_taken() -> AllNumbers {
        let mut n = AllNumbers::default();
        n.each(|kind| kind.named_on_disk(0..100_000));
        n
    }

    /// The fixture fills every field that holds a number, so a reference left out here
    /// would name nothing, or another row, and change what the fingerprint sees.
    #[test]
    fn every_reference_is_renumbered() {
        let b = bundle_with_every_id();
        let mut n = all_taken();
        n.give(&b);
        let written = renumbered(&b, &mut n);
        assert_eq!(
            crate::content_fingerprint(&written),
            crate::content_fingerprint(&b)
        );
        let mut low = Vec::new();
        let seen = std::cell::RefCell::new(&mut low);
        // Kinds nothing names keep their numbers: words, rules, comments and so on.
        let named = [2, 5, 6, 7, 8, 12, 13, 14];
        renumber(&mut written.clone(), |kind, number| {
            if named.contains(&kind) && number < 100_000 && number != 0 {
                seen.borrow_mut().push((kind, number));
            }
            number
        });
        assert!(low.is_empty(), "still under their old numbers: {low:?}");
    }

    #[test]
    fn a_number_that_names_nothing_does_not_come_to_name_something() {
        let mut n = Numbers::default();
        n.on_disk("a".into(), 7);
        n.give([(1, "a".into()), (2, "new".into())]);
        assert_eq!(n.of(1), 7, "a row on disk keeps its number");
        assert_eq!(n.of(2), 8, "a new one gets one nothing has");
        assert_eq!(n.of(9), 9, "a number of nothing stays one");
        let lost = n.of(7);
        assert!(![7, 8].contains(&lost), "7 named nothing here, not `a`");
        assert_eq!(n.of(7), lost);
        assert_eq!(n.of(0), 0);
    }

    #[test]
    fn numbers_at_the_top_leave_room() {
        let mut n = Numbers::default();
        n.on_disk("a".into(), u64::MAX);
        n.give([(1, "b".into()), (2, "c".into())]);
        assert_eq!((n.of(1), n.of(2)), (1, 2));
    }

    #[test]
    fn a_text_parted_at_the_top_is_not_given_zero() {
        let mut b = bundle_with_every_id();
        for bb in &mut b.binders {
            for c in bb.items.iter_mut().flat_map(|it| &mut it.item.prose_refs) {
                c.file_id = u64::MAX;
            }
        }
        part_shared_text_numbers(&mut b.binders);
        let mut seen = BTreeSet::new();
        for it in b.binders.iter().flat_map(|bb| &bb.items) {
            let own: BTreeSet<u64> = contents(&it.item).map(|(number, _)| number).collect();
            assert!(own.iter().all(|number| *number > 0 && seen.insert(*number)));
        }
    }

    #[test]
    fn two_texts_under_one_number_are_parted_with_what_is_attached_to_them() {
        let mut b = bundle_with_every_id();
        let mut second = b.binders[0].clone();
        second.binder.uid = Uuid::from_u128(77);
        b.binders.push(second);
        let before = b.binders.clone();
        part_shared_text_numbers(&mut b.binders);
        let numbers: Vec<u64> = b
            .binders
            .iter()
            .flat_map(|bb| &bb.items)
            .flat_map(|it| contents(&it.item))
            .map(|(number, _)| number)
            .collect();
        let distinct: BTreeSet<u64> = numbers.iter().copied().collect();
        assert_eq!(distinct.len(), numbers.len());
        assert_eq!(b.binders[0], before[0], "the first keeps its own");
        for (is, was) in b.binders[1].items.iter().zip(&before[1].items) {
            let texts = |it: &BundledItem| -> Vec<(String, String, Vec<CommentFile>)> {
                it.item
                    .prose_refs
                    .iter()
                    .map(|pr| {
                        (
                            pr.path.clone(),
                            it.prose[&pr.file_id].clone(),
                            it.comments.get(&pr.file_id).cloned().unwrap_or_default(),
                        )
                    })
                    .collect()
            };
            assert_eq!(texts(is), texts(was));
        }
    }
}
