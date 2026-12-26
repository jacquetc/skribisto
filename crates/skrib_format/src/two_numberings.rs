// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A project folder a build up to 3.7.1 left half written: its files are of two saves,
//! and name rows by two numberings.
//!
//! Such a save wrote its files one by one in a fixed order, the manifest last, each under
//! the numbers the store had given that day (see `row_numbers`). Stopped, it leaves the
//! first files with its own numbers, the *new* ones, and the others with the *old* ones
//! of the save before. An item in an old list names its tags by old numbers beside a
//! `tags.ron` that gives new ones, and nothing in either file says so.
//!
//! The seal does: it lists every file as it was before that save. So each file is known
//! to be old, new, or, when the save went past it and wrote it as it was, both. From
//! there [`translate`] puts every file under one numbering, the new one:
//!
//! * what is named in a file of one numbering is looked up among the rows of that same
//!   numbering, by which its `uid` is known, and is then named by the new number;
//! * a list whose old rows were written over can sometimes be had back: when they were the
//!   rows of today under other numbers, the seal's digest of the old file proves which
//!   ([`old_numbers`]);
//! * for the rest the number is read as it stands, or by the order in which a load gives
//!   numbers out, and what it is a number of is said to be doubtful ([`Links`]).
//!
//! The state the save was writing has a name in the lineage record, which it wrote before
//! any list. When the project as read is that very state, nothing in it was guessed
//! wrongly, and nothing is doubtful (`folder_io::read_folder_noting`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::binder_lists::{Found, Resolved, Unfinished, place_of};
use super::bundle::*;
use super::folder_state::{Entry, Listing, entry_of_bytes};

/// What a project half written by an earlier build may have attached wrongly, or lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Links {
    /// The tags of items, and where a tag puts what is made under it.
    Tags,
    Statuses,
    /// The covers of Books.
    Covers,
    /// The files and links attached to items.
    Resources,
    /// What an item refers to: references, points of view, the Books of a note.
    References,
    /// What is in the trash, and since when.
    Trash,
    /// The Book of a writing goal, the chapter of a milestone.
    Goals,
    /// The words of each Book in the progress history.
    Progress,
}

impl Links {
    /// Every kind, for whoever has to give each one a name.
    pub const ALL: [Links; 8] = [
        Links::Tags,
        Links::Statuses,
        Links::Covers,
        Links::Resources,
        Links::References,
        Links::Trash,
        Links::Goals,
        Links::Progress,
    ];
}

/// The lists of the project, but for the binders'.
#[derive(Clone, Default)]
pub(crate) struct Lists {
    pub(crate) tags: Vec<BinderTagFile>,
    pub(crate) templates: Vec<NoteTemplateFile>,
    pub(crate) statuses: Vec<BinderStatusFile>,
    pub(crate) assets: Vec<AssetFile>,
    pub(crate) resources: Vec<ResourceFile>,
    pub(crate) trash: Vec<TrashInfoFile>,
    pub(crate) paces: Vec<PaceFile>,
    pub(crate) snapshots: Vec<ProgressSnapshotFile>,
}

/// How the numbers of the files not yet brought to one numbering are to be read: in the
/// seal while a save sets such a folder right (`binder_lists::settle`), so that stopped
/// in the middle it leaves nothing to guess again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Translation {
    /// The files still to be translated, as they are until then.
    files: BTreeMap<String, Entry>,
    /// Those among them of which only the items on their way out are old: a new list, with
    /// the rows it still holds of another.
    partly: BTreeSet<String>,
    /// Whether the trash names items by old numbers.
    trash_is_old: bool,
    /// The number each old item is written under itself, by its uid.
    own: BTreeMap<uuid::Uuid, u64>,
    /// For each kind of row, the number an old one is written as; `None` for one that is
    /// not known.
    items: BTreeMap<u64, Option<u64>>,
    tags: BTreeMap<u64, Option<u64>>,
    templates: BTreeMap<u64, Option<u64>>,
    statuses: BTreeMap<u64, Option<u64>>,
    assets: BTreeMap<u64, Option<u64>>,
    resources: BTreeMap<u64, Option<u64>>,
    /// For the binders named in the trash, whatever numbering it is of.
    binders: BTreeMap<u64, Option<u64>>,
    /// What had to be guessed.
    pub(crate) doubtful: BTreeSet<Links>,
}

/// Which numbering a file is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Old,
    New,
    /// The save went past it and wrote it as it was: its numbers are good in both.
    Both,
}

impl Side {
    fn is_old(self) -> bool {
        self != Side::New
    }

    /// Whether its numbers can stay as they are.
    fn is_new(self) -> bool {
        self != Side::Old
    }
}

/// Where in the order of a folder save of those builds the file `rel` is written. `None`
/// for one that says nothing: a carried file.
fn turn_of(rel: &str) -> Option<u32> {
    Some(match rel {
        "tags.ron" => 1,
        "dictionary.ron" => 2,
        "replacements.ron" => 3,
        "trash.ron" => 4,
        "paces.ron" => 5,
        "snapshots.ron" => 6,
        "orphan_comments.ron" => 7,
        "orphan_footnotes.ron" => 8,
        "templates.ron" => 10,
        "statuses.ron" => 11,
        "assets.ron" => 13,
        "resources.ron" => 14,
        "lineage.ron" => 15,
        _ if rel.starts_with("templates/") => 9,
        _ if rel.starts_with("assets/") => 12,
        _ if rel.starts_with("history/") || rel.starts_with("lineage/") => 15,
        _ if rel.starts_with("binders/") && rel.ends_with("/items.ron") => 17,
        _ if rel.starts_with("binders/") => 16,
        _ => return None,
    })
}

/// Which file is of which numbering.
struct Sides<'a> {
    cut: &'a Unfinished,
    /// The last turn the save is seen to have come to.
    reached: u32,
    now: Listing,
}

impl<'a> Sides<'a> {
    fn of(root: &Path, cut: &'a Unfinished) -> Option<Sides<'a>> {
        let now = Listing::scan(root).ok()?;
        let changed = |rel: &&String| now.files.get(*rel) != cut.before().get(*rel);
        let reached = now
            .files
            .keys()
            .chain(cut.before().keys())
            .filter(changed)
            .filter_map(|rel| turn_of(rel))
            .max()
            .unwrap_or(0);
        Some(Sides { cut, reached, now })
    }

    fn list(&self, rel: &str) -> Side {
        if self.now.files.get(rel) != self.cut.before().get(rel) {
            Side::New
        } else if turn_of(rel).is_some_and(|turn| turn < self.reached) {
            Side::Both
        } else {
            Side::Old
        }
    }

    /// For each binder list found, the numbering of its own items, and for a new one that
    /// still holds items on their way out, copied from the old list, which those are.
    fn binders(&self, found: &[Found]) -> Vec<ListSide> {
        let own: Vec<(Side, BTreeSet<uuid::Uuid>)> = found
            .iter()
            .map(|f| {
                if f.set_aside() || !self.cut.wrote_list(f) {
                    return (Side::Old, BTreeSet::new());
                }
                // The first writes of a move only mark, in the old lists, what will move:
                // the order of the items then still names them all.
                let numbers = f.list.items.iter().map(|item| item.file_id);
                let moving: BTreeSet<_> = f.list.moving_out.iter().copied().collect();
                if !moving.is_empty() && numbers.eq(f.list.binder.item_order.iter().copied()) {
                    return (Side::Old, BTreeSet::new());
                }
                (Side::New, moving)
            })
            .collect();
        let place = |f: &Found| f.folder.to_str().and_then(place_of);
        let new_at: BTreeSet<usize> = found
            .iter()
            .zip(&own)
            .filter(|(_, (side, _))| *side == Side::New)
            .filter_map(|(f, _)| place(f))
            .collect();
        found
            .iter()
            .zip(own)
            .map(|(f, (mut side, leaving))| {
                // The new lists are written in the order of the binders. One the save went
                // past without a change holds what the new one does, unless the new one
                // is in another folder of that place.
                if side == Side::Old
                    && !f.set_aside()
                    && !f.kept
                    && !self.cut.wrote_list(f)
                    && place(f).is_some_and(|at| {
                        !new_at.contains(&at) && new_at.last().is_some_and(|last| *last > at)
                    })
                {
                    side = Side::Both;
                }
                ListSide { side, leaving }
            })
            .collect()
    }
}

struct ListSide {
    side: Side,
    leaving: BTreeSet<uuid::Uuid>,
}

impl ListSide {
    fn of(&self, item: &BinderItemFile) -> Side {
        if self.leaving.contains(&item.uid) {
            Side::Old
        } else {
            self.side
        }
    }
}

/// The rows of one kind, each known by what lasts of it, under both numberings.
#[derive(Default)]
struct Rows {
    /// `None` for a number two rows bear, which is then no row's for certain.
    old: BTreeMap<u64, Option<String>>,
    new: BTreeMap<u64, Option<String>>,
    /// The number each is given in the end.
    given: HashMap<String, u64>,
}

fn put(side: &mut BTreeMap<u64, Option<String>>, number: u64, row: &str) {
    side.entry(number)
        .and_modify(|have| {
            if have.as_deref() != Some(row) {
                *have = None;
            }
        })
        .or_insert_with(|| Some(row.to_string()));
}

impl Rows {
    fn row(&mut self, side: Side, number: u64, row: String) {
        if side.is_old() {
            put(&mut self.old, number, &row);
        }
        if side.is_new() {
            put(&mut self.new, number, &row);
            self.given.insert(row, number);
        }
    }

    /// `number` is named in a file good in both numberings: it is one row in both.
    fn same_in_both(&mut self, number: u64) {
        let known = |side: &BTreeMap<u64, Option<String>>| side.get(&number).cloned().flatten();
        match (known(&self.old), known(&self.new)) {
            (Some(row), None) if !self.new.contains_key(&number) => {
                self.new.insert(number, Some(row.clone()));
                self.given.entry(row).or_insert(number);
            }
            (None, Some(row)) if !self.old.contains_key(&number) => {
                self.old.insert(number, Some(row));
            }
            _ => {}
        }
    }

    /// Give every row that has only an old number one of the new numbering: the one
    /// `guess` says it has there, else its own when no other row has it, else one nothing
    /// is known by.
    fn give_the_rest(&mut self, guess: &HashMap<String, u64>) {
        let mut taken: BTreeSet<u64> = self.new.keys().copied().collect();
        let rest: Vec<(u64, String)> = self
            .old
            .iter()
            .filter_map(|(number, row)| Some((*number, row.clone()?)))
            .filter(|(_, row)| !self.given.contains_key(row))
            .collect();
        let mut top = taken
            .iter()
            .chain(self.old.keys())
            .copied()
            .max()
            .unwrap_or(0);
        for (number, row) in rest {
            let mut number = guess.get(&row).copied().unwrap_or(number);
            while !taken.insert(number) {
                top = if top < i64::MAX as u64 { top + 1 } else { 1 };
                number = top;
            }
            self.given.insert(row, number);
        }
    }

    /// The number a row named by `number` in an old file is given, and whether that is
    /// certain. `None` when it is not known, and is not the row the number is of today.
    fn what_old_named(&self, number: u64) -> (Option<u64>, bool) {
        if let Some(Some(row)) = self.old.get(&number) {
            return (self.given.get(row).copied(), true);
        }
        let today = self
            .new
            .get(&number)
            .cloned()
            .flatten()
            .filter(|row| !self.old.values().any(|old| old.as_ref() == Some(row)));
        (today.and_then(|row| self.given.get(&row).copied()), false)
    }

    /// Whether what a new file names by `number` is known for certain. The number itself
    /// is what [`Self::give_the_rest`] left it.
    fn sure_of_new(&self, number: u64) -> bool {
        matches!(self.new.get(&number), Some(Some(_)))
    }
}

/// The numbers the rows of a list written over had in the old file, when that file held
/// the same rows in the same order: the one of `candidates` that gives the bytes the seal
/// says it had. Nothing else could have them.
fn old_numbers<T: Clone + Serialize>(
    before: Option<&Entry>,
    rel: &str,
    rows: &[T],
    renumber: impl Fn(&mut T, u64),
    candidates: impl Iterator<Item = Vec<u64>>,
) -> Option<Vec<u64>> {
    let before = before?;
    candidates.into_iter().find(|numbers| {
        if numbers.len() != rows.len() {
            return false;
        }
        let mut old = rows.to_vec();
        for (row, number) in old.iter_mut().zip(numbers) {
            renumber(row, *number);
        }
        super::folder_io::to_ron(&old)
            .is_ok_and(|text| entry_of_bytes(rel, text.as_bytes()) == *before)
    })
}

/// How many ways of numbering a list are tried ([`rising`]). A list of a few rows, a few
/// of which were gone, has far fewer.
const TRIED: usize = 20_000;

/// Every rising series of `len` numbers that holds all of `named`, close around them:
/// what a load gives the rows of a list, less those deleted since.
fn rising(named: &BTreeSet<u64>, len: usize) -> Vec<Vec<u64>> {
    let (Some(first), Some(last)) = (named.first(), named.last()) else {
        return Vec::new();
    };
    let Some(more) = len.checked_sub(named.len()) else {
        return Vec::new();
    };
    let room = more as u64 + 2;
    let free: Vec<u64> = (first.saturating_sub(room).max(1)..=last.saturating_add(room))
        .take(64)
        .filter(|number| !named.contains(number))
        .collect();
    let mut out = Vec::new();
    let mut picked = Vec::new();
    fn pick(
        free: &[u64],
        more: usize,
        picked: &mut Vec<u64>,
        out: &mut Vec<Vec<u64>>,
        named: &BTreeSet<u64>,
    ) {
        if out.len() >= TRIED {
            return;
        }
        if more == 0 {
            let all: BTreeSet<u64> = named.iter().chain(picked.iter()).copied().collect();
            out.push(all.into_iter().collect());
            return;
        }
        for (at, number) in free.iter().enumerate() {
            if free.len() - at < more {
                break;
            }
            picked.push(*number);
            pick(&free[at + 1..], more - 1, picked, out, named);
            picked.pop();
        }
    }
    pick(&free, more, &mut picked, &mut out, named);
    out
}

/// The numbers a load gave the items of the old lists, by the order it reads them in, if
/// what is known of the new ones agrees: from a first one on, one after the other.
fn by_load_order(
    found: &[Found],
    resolved: &Resolved,
    sides: &[ListSide],
    items: &Rows,
) -> HashMap<String, u64> {
    let mut order: Vec<String> = Vec::new();
    for (_, chosen) in &resolved.binders {
        // The old list of the binder where there is one, and else the new.
        let uid = found[*chosen].list.binder.uid;
        let old = (0..found.len()).find(|at| {
            found[*at].list.binder.uid == uid && !found[*at].kept && sides[*at].side.is_old()
        });
        let at = old.unwrap_or(*chosen);
        order.extend(found[at].list.items.iter().map(|item| item.uid.to_string()));
    }
    let mut before_first = None;
    for (number, row) in &items.new {
        let Some(at) = row
            .as_ref()
            .and_then(|row| order.iter().position(|o| o == row))
        else {
            continue;
        };
        let base = number.checked_sub(at as u64 + 1);
        if base.is_none() || before_first.is_some_and(|known| Some(known) != base) {
            return HashMap::new();
        }
        before_first = base;
    }
    let base = before_first.unwrap_or(0);
    order.into_iter().zip(base + 1..).collect()
}

/// The lists and binder lists of the project folder `root`, over which a save of a build
/// up to 3.7.1 was cut short before its manifest, put under one numbering in place.
///
/// `resolved` says which binder lists are the project's. The numbers of binders are left
/// to `binder_lists`, but for the trash, which names them by the manifest's afterwards.
pub(crate) fn translate(
    root: &Path,
    manifest: &ProjectManifest,
    cut: &Unfinished,
    lists: &mut Lists,
    found: &mut [Found],
    resolved: &Resolved,
) -> Translation {
    if let Some(translation) = cut.translation() {
        let now = Listing::scan(root).unwrap_or_default();
        translation.apply(&now, lists, found);
        return translation.clone();
    }
    let Some(sides) = Sides::of(root, cut) else {
        return Translation::default();
    };
    let of = sides.binders(found);
    let translation = Known::gather(manifest, &sides, &of, lists, found, resolved);
    translation.apply(&sides.now, lists, found);
    translation
}

/// What may be attached wrongly in a folder without a seal, where nothing tells what of it
/// was written when.
///
/// Everything its files name by number, when its binders had to be found by the names of
/// their folders or two of its items bear one number, which no save finished leaves. Else
/// what is named and is in no list, as soon as an item names such a thing. A folder half
/// written by an old build in which every number happens to name something is not told
/// from a whole one.
pub(crate) fn unsealed(lists: &Lists, found: &[Found], resolved: &Resolved) -> BTreeSet<Links> {
    let items = || {
        let binders = resolved.binders.iter();
        binders.flat_map(|(_, at)| &found[*at].list.items)
    };
    let mut rows = BTreeMap::new();
    let mut twice = false;
    for i in items() {
        twice |= rows
            .insert(i.file_id, i.uid)
            .is_some_and(|uid| uid != i.uid);
    }
    let mixed = resolved.by_place || twice;
    let there: [BTreeSet<u64>; 4] = [
        lists.tags.iter().map(|r| r.file_id).collect(),
        lists.statuses.iter().map(|r| r.file_id).collect(),
        lists.assets.iter().map(|r| r.file_id).collect(),
        lists.resources.iter().map(|r| r.file_id).collect(),
    ];
    let mut out = BTreeSet::new();
    for item in items() {
        for ((named, there), what) in rows_of_item(item).iter().zip(&there).zip(KINDS) {
            if named.iter().any(|n| mixed || !there.contains(n)) {
                out.insert(what);
            }
        }
    }
    // The other lists may name an item that is gone, in a whole project too. Beside a tag
    // or a status that is in no list, such a number is one more sign of the mix.
    if mixed || !out.is_empty() {
        let doubt = |numbers: &[u64]| {
            let gone = |n: &u64| *n != 0 && !rows.contains_key(n);
            numbers.iter().any(|n| mixed || gone(n))
        };
        let named = items_named(lists).into_iter();
        out.extend(named.filter(|(_, _, n)| doubt(n)).map(|(_, what, _)| what));
        if items().any(|item| doubt(&items_of_item(item).collect::<Vec<_>>())) {
            out.insert(Links::References);
        }
    }
    out
}

/// Every number that names an item in the lists other than the binders'.
fn items_named(lists: &Lists) -> [(&'static str, Links, Vec<u64>); 4] {
    let books = |s: &ProgressSnapshotFile| -> Vec<u64> {
        let parts = s.joined.iter().flat_map(|part| part.book_item_ids.clone());
        s.book_item_ids.iter().copied().chain(parts).collect()
    };
    [
        (
            "tags.ron",
            Links::Tags,
            lists.tags.iter().filter_map(|t| t.creates_in).collect(),
        ),
        (
            "trash.ron",
            Links::Trash,
            lists
                .trash
                .iter()
                .filter_map(|t| t.trashed_binder_item)
                .collect(),
        ),
        (
            "paces.ron",
            Links::Goals,
            lists
                .paces
                .iter()
                .flat_map(|p| {
                    let targets = p.milestones.iter().filter_map(|m| m.target_item);
                    p.book_item.into_iter().chain(targets)
                })
                .collect(),
        ),
        (
            "snapshots.ron",
            Links::Progress,
            lists.snapshots.iter().flat_map(books).collect(),
        ),
    ]
}

fn items_of_item(item: &BinderItemFile) -> impl Iterator<Item = u64> + '_ {
    item.reference_ids
        .iter()
        .chain(&item.point_of_view_ids)
        .chain(&item.book_ids)
        .copied()
}

/// What an item names in each of the lists before the binders'.
fn rows_of_item(item: &BinderItemFile) -> [Vec<u64>; 4] {
    [
        item.tag_ids.clone(),
        item.status_id.into_iter().collect(),
        item.cover_id.into_iter().collect(),
        item.resource_ids.clone(),
    ]
}

const KINDS: [Links; 4] = [
    Links::Tags,
    Links::Statuses,
    Links::Covers,
    Links::Resources,
];

/// Every row known on either side, of each kind.
#[derive(Default)]
struct Known {
    items: Rows,
    /// Tags, statuses, pictures, stored files: as [`rows_of_item`] and [`KINDS`].
    lists: [Rows; 4],
    templates: Rows,
    binders: Rows,
}

impl Known {
    fn gather(
        manifest: &ProjectManifest,
        sides: &Sides<'_>,
        of: &[ListSide],
        lists: &Lists,
        found: &[Found],
        resolved: &Resolved,
    ) -> Translation {
        let mut known = Known::default();
        for (rows, name, numbers) in known.lists_and_templates(lists) {
            let side = sides.list(name);
            for (number, row) in numbers {
                rows.row(side, number, row);
            }
        }
        for (f, side) in found.iter().zip(of).filter(|(f, _)| !f.kept) {
            for item in &f.list.items {
                known
                    .items
                    .row(side.of(item), item.file_id, item.uid.to_string());
            }
            // A new list names its binder by its new number, one only marked, set aside or
            // not written by the old.
            let binder = &f.list.binder;
            known
                .binders
                .row(side.side, binder.file_id, binder.uid.to_string());
        }
        known.same_in_both(sides, of, lists, found);
        // Only a new file can name an item whose new number is not on disk yet.
        let named = |name: &str| sides.list(name) == Side::New;
        let guess = if known.items.new.is_empty() && !items_named(lists).iter().any(|l| named(l.0))
        {
            HashMap::new()
        } else {
            by_load_order(found, resolved, of, &known.items)
        };
        known.items.give_the_rest(&guess);
        known.old_lists(manifest, sides, of, lists, found);
        for rows in known.lists.iter_mut().chain([&mut known.templates]) {
            rows.give_the_rest(&HashMap::new());
        }
        // The trash is to name the binders as the manifest does.
        for (number, at) in &resolved.binders {
            let uid = found[*at].list.binder.uid.to_string();
            known.binders.given.insert(uid, *number);
        }
        known.translation(sides, of, lists, found)
    }

    #[allow(clippy::type_complexity)]
    fn lists_and_templates<'a>(
        &'a mut self,
        lists: &Lists,
    ) -> [(&'a mut Rows, &'static str, Vec<(u64, String)>); 5] {
        let [tags, statuses, assets, resources] = &mut self.lists;
        let uids = |rows: Vec<(u64, uuid::Uuid)>| {
            let rows = rows.into_iter();
            rows.map(|(number, uid)| (number, uid.to_string()))
                .collect()
        };
        [
            (
                tags,
                "tags.ron",
                uids(lists.tags.iter().map(|r| (r.file_id, r.uid)).collect()),
            ),
            (
                statuses,
                "statuses.ron",
                uids(lists.statuses.iter().map(|r| (r.file_id, r.uid)).collect()),
            ),
            (
                assets,
                "assets.ron",
                lists
                    .assets
                    .iter()
                    .map(|r| (r.file_id, r.content_hash.clone()))
                    .collect(),
            ),
            (
                resources,
                "resources.ron",
                uids(lists.resources.iter().map(|r| (r.file_id, r.uid)).collect()),
            ),
            (
                &mut self.templates,
                "templates.ron",
                uids(lists.templates.iter().map(|r| (r.file_id, r.uid)).collect()),
            ),
        ]
    }

    fn same_in_both(&mut self, sides: &Sides<'_>, of: &[ListSide], lists: &Lists, found: &[Found]) {
        for (name, _, numbers) in items_named(lists) {
            if sides.list(name) == Side::Both {
                numbers.into_iter().for_each(|n| self.items.same_in_both(n));
            }
        }
        if sides.list("tags.ron") == Side::Both {
            let templates = lists.tags.iter().filter_map(|t| t.note_template);
            templates.for_each(|n| self.templates.same_in_both(n));
        }
        for (f, side) in found.iter().zip(of) {
            if side.side != Side::Both {
                continue;
            }
            for item in &f.list.items {
                items_of_item(item).for_each(|n| self.items.same_in_both(n));
                for (rows, numbers) in self.lists.iter_mut().zip(rows_of_item(item)) {
                    numbers.into_iter().for_each(|n| rows.same_in_both(n));
                }
            }
        }
    }

    /// The old numbers of the lists written over, where [`old_numbers`] proves them.
    fn old_lists(
        &mut self,
        manifest: &ProjectManifest,
        sides: &Sides<'_>,
        of: &[ListSide],
        lists: &Lists,
        found: &[Found],
    ) {
        // What the old lists name of each kind: a series of old numbers holds them all.
        let mut named: [BTreeSet<u64>; 4] = Default::default();
        for (f, side) in found.iter().zip(of).filter(|(f, _)| !f.kept) {
            for item in f.list.items.iter().filter(|item| side.of(item).is_old()) {
                for (all, numbers) in named.iter_mut().zip(rows_of_item(item)) {
                    all.extend(numbers);
                }
            }
        }
        let before = |rel: &str| {
            sides
                .cut
                .before()
                .get(rel)
                .filter(|_| sides.list(rel) == Side::New)
        };
        let learn = |rows: &mut Rows, keys: Vec<String>, numbers: Option<Vec<u64>>| {
            for (number, row) in numbers.into_iter().flatten().zip(keys) {
                rows.old.insert(number, Some(row));
            }
        };

        let [tags, statuses, assets, resources] = &mut self.lists;
        let rel = "statuses.ron";
        let numbers = old_numbers(
            before(rel),
            rel,
            &lists.statuses,
            |row, number| row.file_id = number,
            rising(&named[1], lists.statuses.len()).into_iter(),
        );
        let keys = lists.statuses.iter().map(|r| r.uid.to_string()).collect();
        learn(statuses, keys, numbers);
        let rel = "assets.ron";
        let numbers = old_numbers(
            before(rel),
            rel,
            &lists.assets,
            |row, number| row.file_id = number,
            rising(&named[2], lists.assets.len()).into_iter(),
        );
        let keys = lists
            .assets
            .iter()
            .map(|r| r.content_hash.clone())
            .collect();
        learn(assets, keys, numbers);
        let rel = "resources.ron";
        let numbers = old_numbers(
            before(rel),
            rel,
            &lists.resources,
            |row, number| row.file_id = number,
            rising(&named[3], lists.resources.len()).into_iter(),
        );
        let keys = lists.resources.iter().map(|r| r.uid.to_string()).collect();
        learn(resources, keys, numbers);

        // The manifest, still the old one, lists the tags. A tag also names a folder and a
        // template, by numbers that may be others too: as they are, and as they are known.
        let rel = "tags.ron";
        let old_of = |rows: &Rows, number: u64| {
            let row = rows.new.get(&number).cloned().flatten()?;
            let old = rows.old.iter().find(|(_, old)| old.as_ref() == Some(&row));
            old.map(|(number, _)| *number)
        };
        let mut others = lists.tags.clone();
        for t in &mut others {
            t.creates_in = t.creates_in.map(|n| old_of(&self.items, n).unwrap_or(n));
            t.note_template = t
                .note_template
                .map(|n| old_of(&self.templates, n).unwrap_or(n));
        }
        let numbers = [&lists.tags, &others].into_iter().find_map(|rows| {
            old_numbers(
                before(rel),
                rel,
                rows,
                |row, number| row.file_id = number,
                std::iter::once(manifest.work.tag_ids.clone()),
            )
        });
        let keys = lists.tags.iter().map(|r| r.uid.to_string()).collect();
        learn(tags, keys, numbers);
    }

    /// Look up every number an old file holds, and note what is not certain, there and in
    /// the new files.
    fn translation(
        self,
        sides: &Sides<'_>,
        of: &[ListSide],
        lists: &Lists,
        found: &[Found],
    ) -> Translation {
        let mut out = Translation::default();
        let mut doubtful = BTreeSet::new();
        let mut old =
            |rows: &Rows, out: &mut BTreeMap<u64, Option<u64>>, numbers: Vec<u64>, what: Links| {
                for number in numbers.into_iter().filter(|number| *number != 0) {
                    let (given, sure) = rows.what_old_named(number);
                    out.insert(number, given);
                    if !sure {
                        doubtful.insert(what);
                    }
                }
            };
        let mut unsure = BTreeSet::new();
        for (name, what, numbers) in items_named(lists) {
            if sides.list(name).is_new() {
                if !numbers
                    .iter()
                    .all(|n| *n == 0 || self.items.sure_of_new(*n))
                {
                    unsure.insert(what);
                }
            } else {
                old(&self.items, &mut out.items, numbers, what);
                out.files
                    .extend(sides.now.files.get_key_value(name).map(entry_of));
            }
        }
        let templates = lists.tags.iter().filter_map(|t| t.note_template);
        let templates: Vec<u64> = templates.collect();
        if !sides.list("tags.ron").is_new() {
            old(&self.templates, &mut out.templates, templates, Links::Tags);
        } else if !templates.iter().all(|n| self.templates.sure_of_new(*n)) {
            unsure.insert(Links::Tags);
        }
        for (f, side) in found.iter().zip(of).filter(|(f, _)| !f.kept) {
            let mut holds_old = false;
            for item in &f.list.items {
                if side.of(item).is_new() {
                    if !items_of_item(item).all(|n| self.items.sure_of_new(n)) {
                        unsure.insert(Links::References);
                    }
                    continue;
                }
                holds_old = true;
                if let Some(number) = self.items.given.get(&item.uid.to_string()) {
                    out.own.insert(item.uid, *number);
                }
                let numbers = items_of_item(item).collect();
                old(&self.items, &mut out.items, numbers, Links::References);
                let [tags, statuses, assets, resources] = &self.lists;
                let maps = [
                    (tags, &mut out.tags),
                    (statuses, &mut out.statuses),
                    (assets, &mut out.assets),
                    (resources, &mut out.resources),
                ];
                for (((rows, map), numbers), what) in
                    maps.into_iter().zip(rows_of_item(item)).zip(KINDS)
                {
                    old(rows, map, numbers, what);
                }
            }
            if holds_old && let Some(rel) = f.rel() {
                if side.side.is_new() {
                    out.partly.insert(rel.clone());
                }
                let entry = entry_of_bytes(&rel, &f.bytes);
                out.files.insert(rel, entry);
            }
        }
        // The trash names binders too, by the numbers of its own side.
        let trash = sides.list("trash.ron");
        for number in lists.trash.iter().flat_map(binders_of_record) {
            let on = |side: bool, rows: &BTreeMap<u64, Option<String>>| {
                rows.get(&number).filter(|_| side).cloned().flatten()
            };
            let row = on(trash.is_new(), &self.binders.new)
                .or_else(|| on(trash.is_old(), &self.binders.old));
            let given = row.and_then(|row| self.binders.given.get(&row).copied());
            out.binders.insert(number, given);
        }
        let known = |t: &TrashInfoFile| t.trashed_binder.is_none_or(|n| out.binders[&n].is_some());
        if !lists.trash.iter().all(known) {
            unsure.insert(Links::Trash);
        }
        out.files
            .extend(sides.now.files.get_key_value("trash.ron").map(entry_of));
        out.trash_is_old = !trash.is_new();
        out.doubtful = &doubtful | &unsure;
        out
    }
}

impl Translation {
    /// Bring what is still as it was when this was made to the new numbering.
    fn apply(&self, now: &Listing, lists: &mut Lists, found: &mut [Found]) {
        let still = |rel: &str| {
            let entry = self.files.get(rel);
            entry.is_some() && entry == now.files.get(rel)
        };
        fn one(number: &mut Option<u64>, map: &BTreeMap<u64, Option<u64>>) {
            *number = number.and_then(|n| map.get(&n).copied().unwrap_or(Some(n)));
        }
        fn all(numbers: &mut Vec<u64>, map: &BTreeMap<u64, Option<u64>>) {
            let given = |n: u64| map.get(&n).copied().unwrap_or(Some(n));
            *numbers = numbers.iter().filter_map(|n| given(*n)).collect();
        }
        // Beside each of these numbers is the count of its Book: one not known names
        // nothing, and stays there.
        let books = |numbers: &mut Vec<u64>| {
            for n in numbers {
                *n = self.items.get(n).copied().flatten().unwrap_or(0);
            }
        };
        if still("tags.ron") {
            for t in &mut lists.tags {
                one(&mut t.creates_in, &self.items);
                one(&mut t.note_template, &self.templates);
            }
        }
        if still("paces.ron") {
            for p in &mut lists.paces {
                one(&mut p.book_item, &self.items);
                for m in &mut p.milestones {
                    one(&mut m.target_item, &self.items);
                }
            }
        }
        if still("snapshots.ron") {
            for s in &mut lists.snapshots {
                books(&mut s.book_item_ids);
                for part in &mut s.joined {
                    books(&mut part.book_item_ids);
                }
            }
        }
        if still("trash.ron") {
            for t in &mut lists.trash {
                one(&mut t.trashed_binder, &self.binders);
                if self.trash_is_old {
                    one(&mut t.trashed_binder_item, &self.items);
                }
                if let Ok(origin) = u64::try_from(t.origin_binder_id)
                    && origin != 0
                {
                    let given = self.binders.get(&origin).copied().flatten();
                    t.origin_binder_id = given.and_then(|n| i64::try_from(n).ok()).unwrap_or(0);
                }
            }
        }
        for f in found {
            let Some(rel) = f.rel() else {
                continue;
            };
            if self.files.get(&rel) != Some(&entry_of_bytes(&rel, &f.bytes)) {
                continue;
            }
            let leaving: BTreeSet<_> = f.list.moving_out.iter().copied().collect();
            let partly = self.partly.contains(&rel);
            for item in &mut f.list.items {
                if partly && !leaving.contains(&item.uid) {
                    continue;
                }
                if let Some(number) = self.own.get(&item.uid) {
                    item.file_id = *number;
                }
                all(&mut item.reference_ids, &self.items);
                all(&mut item.point_of_view_ids, &self.items);
                all(&mut item.book_ids, &self.items);
                all(&mut item.tag_ids, &self.tags);
                one(&mut item.status_id, &self.statuses);
                one(&mut item.cover_id, &self.assets);
                all(&mut item.resource_ids, &self.resources);
            }
            if !partly {
                let numbers = f.list.items.iter().map(|item| item.file_id);
                f.list.binder.item_order = numbers.collect();
            }
        }
    }
}

/// Put the records of the trash right by the lists, after a save cut short: a record is of
/// something trashed, once, and everything trashed has one, or lies under what has one.
///
/// The trash shows its records and nothing else, so an item left out of the text without
/// one could be neither seen nor brought back. It is given a record as of its last change.
/// And one of an item that is not trashed is a record of nothing: emptying the trash
/// would delete the item.
pub(crate) fn records_of_the_trashed(binders: &[BundledBinder], trash: &mut Vec<TrashInfoFile>) {
    let gone_binders: BTreeSet<u64> = binders
        .iter()
        .filter(|bb| !bb.binder.activated)
        .map(|bb| bb.binder.file_id)
        .collect();
    // Which binder each trashed item is in, where it is brought back to.
    let gone_items: BTreeMap<u64, u64> = binders
        .iter()
        .flat_map(|bb| bb.items.iter().map(|it| (&it.item, bb.binder.file_id)))
        .filter(|(item, _)| !item.activated)
        .map(|(item, binder)| (item.file_id, binder))
        .collect();
    let mut recorded = BTreeSet::new();
    trash.retain(|t| {
        let binder = t.trashed_binder.filter(|n| gone_binders.contains(n));
        let item = t.trashed_binder_item.filter(|n| gone_items.contains_key(n));
        (binder.is_some() || item.is_some()) && recorded.insert((binder, item))
    });
    for t in trash.iter_mut() {
        if let Some(binder) = t.trashed_binder_item.and_then(|n| gone_items.get(&n)) {
            t.origin_binder_id = i64::try_from(*binder).unwrap_or(0);
        }
    }
    let mut number = trash.iter().map(|t| t.file_id).max().unwrap_or(0);
    let mut record = |at: &str, origin: u64, binder: Option<u64>, item: Option<u64>| {
        number = if number < i64::MAX as u64 {
            number + 1
        } else {
            1
        };
        trash.push(TrashInfoFile {
            file_id: number,
            created_at: at.to_string(),
            updated_at: at.to_string(),
            trashed_at: at.to_string(),
            origin_binder_id: i64::try_from(origin).unwrap_or(0),
            trashed_binder: binder,
            trashed_binder_item: item,
        });
    };
    for BundledBinder { binder, items } in binders {
        if !binder.activated {
            if !recorded.contains(&(Some(binder.file_id), None)) {
                record(&binder.updated_at, 0, Some(binder.file_id), None);
            }
            continue;
        }
        // Everything indented under a trashed item went with it, without a record.
        let mut under: Option<i64> = None;
        for BundledItem { item, .. } in items {
            if under.is_some_and(|indent| item.indent > indent) {
                continue;
            }
            under = (!item.activated).then_some(item.indent);
            if !item.activated && !recorded.contains(&(None, Some(item.file_id))) {
                record(&item.updated_at, binder.file_id, None, Some(item.file_id));
            }
        }
    }
}

fn entry_of((rel, entry): (&String, &Entry)) -> (String, Entry) {
    (rel.clone(), entry.clone())
}

fn binders_of_record(t: &TrashInfoFile) -> impl Iterator<Item = u64> {
    let origin = u64::try_from(t.origin_binder_id).ok().filter(|n| *n != 0);
    origin.into_iter().chain(t.trashed_binder)
}
