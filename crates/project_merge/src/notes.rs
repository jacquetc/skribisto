// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The comments and footnotes of two files, put so that they can be compared text by
//! text.
//!
//! A comment or a footnote stands on a text, or on none (detached). The merge compares
//! those of a text with those of the same text, so two things are settled before it
//! starts, in both files and in every state they had in common:
//!
//! * **One label names one footnote** ([`Labels::settle`]). A mark in a text says a label
//!   and nothing else, and the application gives a new footnote the first number after
//!   the highest: a footnote made after another was deleted often has its label. A
//!   footnote one file no longer has is set apart under a label nothing else has, so
//!   that its marks are known in any text until the end of the merge, whatever the
//!   writer answers about it.
//! * **One comment is compared in one place** ([`align`]). When the two files hold it in
//!   two places (one moved it, or deleted its text, which detaches it), it is compared
//!   where the merged project will have it, and it is in that place alone.

use skrib_format::lineage;
use skrib_format::{BundledItem, CommentFile, FootnoteFile, WorkBundle};
use skribisto_model::footnote_numbering::references_in;
use std::collections::{BTreeMap, BTreeSet};

use crate::merge::{comment_id, footnote_id};
use common::entities::CommentOrphanReason;

/// Where a comment or a footnote stands. A text comes before no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Place {
    /// On the text with this number.
    Text(u64),
    Detached,
}

/// A row that stands on a text or on none.
pub(crate) trait Note: Clone {
    fn id(&self) -> String;
    /// Stand where `there` stands in its text.
    fn stand_as(&mut self, there: &Self);
    /// Stand on no text.
    fn detach(&mut self);
    fn on(it: &BundledItem) -> &BTreeMap<u64, Vec<Self>>;
    fn on_mut(it: &mut BundledItem) -> &mut BTreeMap<u64, Vec<Self>>;
    fn detached(b: &WorkBundle) -> &Vec<Self>;
    fn detached_mut(b: &mut WorkBundle) -> &mut Vec<Self>;
}

impl Note for CommentFile {
    fn id(&self) -> String {
        comment_id(self)
    }
    fn stand_as(&mut self, there: &Self) {
        self.kind = there.kind.clone();
        self.range_start = there.range_start;
        self.range_length = there.range_length;
        self.quote_prefix = there.quote_prefix.clone();
        self.quote_exact = there.quote_exact.clone();
        self.quote_exact_truncated = there.quote_exact_truncated;
        self.quote_suffix = there.quote_suffix.clone();
        self.block_ordinal_hint = there.block_ordinal_hint;
        self.orphaned = there.orphaned;
        self.orphan_reason = there.orphan_reason.clone();
    }
    fn detach(&mut self) {
        self.orphaned = true;
        self.orphan_reason = CommentOrphanReason::TargetDeleted;
    }
    fn on(it: &BundledItem) -> &BTreeMap<u64, Vec<Self>> {
        &it.comments
    }
    fn on_mut(it: &mut BundledItem) -> &mut BTreeMap<u64, Vec<Self>> {
        &mut it.comments
    }
    fn detached(b: &WorkBundle) -> &Vec<Self> {
        &b.orphan_comments
    }
    fn detached_mut(b: &mut WorkBundle) -> &mut Vec<Self> {
        &mut b.orphan_comments
    }
}

impl Note for FootnoteFile {
    fn id(&self) -> String {
        footnote_id(self)
    }
    // Its marks say where it is, not its row.
    fn stand_as(&mut self, _: &Self) {}
    fn detach(&mut self) {}
    fn on(it: &BundledItem) -> &BTreeMap<u64, Vec<Self>> {
        &it.footnotes
    }
    fn on_mut(it: &mut BundledItem) -> &mut BTreeMap<u64, Vec<Self>> {
        &mut it.footnotes
    }
    fn detached(b: &WorkBundle) -> &Vec<Self> {
        &b.orphan_footnotes
    }
    fn detached_mut(b: &mut WorkBundle) -> &mut Vec<Self> {
        &mut b.orphan_footnotes
    }
}

pub(crate) fn items_of(b: &WorkBundle) -> impl Iterator<Item = &BundledItem> {
    b.binders.iter().flat_map(|bb| &bb.items)
}

fn items_mut(b: &mut WorkBundle) -> impl Iterator<Item = &mut BundledItem> {
    b.binders.iter_mut().flat_map(|bb| &mut bb.items)
}

/// Every note of `b`, with where it stands.
pub(crate) fn rows<N: Note + 'static>(b: &WorkBundle) -> impl Iterator<Item = (Place, &N)> {
    items_of(b)
        .flat_map(|it| N::on(it))
        .flat_map(|(text, list)| list.iter().map(|n| (Place::Text(*text), n)))
        .chain(N::detached(b).iter().map(|n| (Place::Detached, n)))
}

/// Each note of `b` by its identity, and the places it is in: more than one in a file an
/// earlier merge left it twice in.
pub(crate) type Places = BTreeMap<String, BTreeSet<Place>>;

pub(crate) fn places<N: Note + 'static>(b: &WorkBundle) -> Places {
    let mut out = Places::new();
    for (place, note) in rows::<N>(b) {
        out.entry(note.id()).or_default().insert(place);
    }
    out
}

/// The texts of `b`, each with its item.
fn texts_of(b: &WorkBundle) -> BTreeMap<u64, u64> {
    items_of(b)
        .flat_map(|it| {
            let refs = it.item.prose_refs.iter();
            refs.map(|r| (r.file_id, it.item.file_id))
        })
        .collect()
}

/// The texts both files have, in an item both have: the ones whose notes are compared.
pub(crate) fn shared_texts(m: &WorkBundle, o: &WorkBundle) -> BTreeSet<u64> {
    let theirs = texts_of(o);
    texts_of(m)
        .into_iter()
        .filter(|(text, item)| theirs.get(text) == Some(item))
        .map(|(text, _)| text)
        .collect()
}

/// Where a note the two files hold in two places is compared, and where it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Moved {
    pub(crate) compared: Place,
    /// Not where it is compared when that place is a text only one file has: the note
    /// goes there once the text is kept.
    pub(crate) home: Place,
}

/// Put each note the two files hold in two places in one, in both files and in the
/// `states` they had in common (the newest first).
///
/// It ends where the file that moved it put it, by what those states say. When nothing
/// says who did, on a text rather than on none. A comment detached because its text was
/// deleted there goes back to that text where the merge keeps it.
///
/// A text only one file has is left as it is: whether its item changed is judged on it.
/// The merge gives each note one place in the end, by what is returned here.
pub(crate) fn align<N: Note + 'static>(
    m: &mut WorkBundle,
    o: &mut WorkBundle,
    states: &mut [&mut WorkBundle],
    text_name: &dyn Fn(u64) -> String,
) -> BTreeMap<String, Moved> {
    let held = |b: &WorkBundle| {
        let mut out: BTreeMap<String, Vec<Place>> = BTreeMap::new();
        for (place, note) in rows::<N>(b) {
            out.entry(note.id()).or_default().push(place);
        }
        out
    };
    let (here, there) = (held(m), held(o));
    let apart: Vec<(String, Place, Place)> = here
        .into_iter()
        .filter_map(|(id, mine)| match (&mine[..], &there.get(&id)?[..]) {
            // Without a uid a footnote is known by its label alone: in two texts they are
            // two.
            ([mine], [other]) if mine != other && !id.starts_with("l:") => {
                Some((id, *mine, *other))
            }
            // Held twice in one file, each row may say something of its own: they are
            // compared where they are, and brought to one place in the end.
            _ => None,
        })
        .collect();
    if apart.is_empty() {
        return BTreeMap::new();
    }
    let shared = shared_texts(m, o);
    let owner = texts_of(m);
    let of_shared_items: BTreeSet<u64> = {
        let (mine, theirs) = (texts_of(m), texts_of(o));
        let items: BTreeSet<u64> = items_of(m).map(|it| it.item.file_id).collect();
        let others: BTreeSet<u64> = items_of(o).map(|it| it.item.file_id).collect();
        mine.iter()
            .chain(&theirs)
            .filter(|(_, item)| items.contains(item) && others.contains(item))
            .map(|(text, _)| *text)
            .collect()
    };
    let was: Vec<Places> = states.iter().map(|b| places::<N>(b)).collect();
    let mut out = BTreeMap::new();
    // What each note is moved to, and the row that says how it stands there.
    let mut to: BTreeMap<String, (Place, Option<N>)> = BTreeMap::new();
    for (id, mine, other) in apart {
        let moved_to = was.iter().find_map(|was| {
            let was = was.get(&id)?;
            match (was.contains(&mine), was.contains(&other)) {
                (true, false) => Some(other),
                (false, true) => Some(mine),
                _ => None,
            }
        });
        let name = |place: Place| match place {
            Place::Text(text) => (0, text_name(text)),
            Place::Detached => (1, String::new()),
        };
        let home = moved_to.unwrap_or_else(|| {
            if name(mine) <= name(other) {
                mine
            } else {
                other
            }
        });
        let is_shared = |place: Place| match place {
            Place::Text(text) => shared.contains(&text),
            Place::Detached => true,
        };
        let left = if home == mine { other } else { mine };
        let home = if home == Place::Detached && !is_shared(left) {
            left
        } else {
            home
        };
        let compared = if is_shared(home) {
            home
        } else {
            Place::Detached
        };
        to.insert(id.clone(), (compared, None));
        out.insert(id, Moved { compared, home });
    }
    for b in [&*m, &*o] {
        for (place, note) in rows::<N>(b) {
            if let Some((compared, stands)) = to.get_mut(&note.id())
                && *compared == place
            {
                stands.get_or_insert_with(|| note.clone());
            }
        }
    }
    let place_in = |b: &mut WorkBundle, is_state: bool| {
        let mut found: BTreeMap<String, N> = BTreeMap::new();
        let mut there_already: BTreeSet<String> = BTreeSet::new();
        for (place, note) in rows::<N>(b) {
            let id = note.id();
            let Some((compared, _)) = to.get(&id) else {
                continue;
            };
            if place == *compared {
                there_already.insert(id);
            } else {
                found.entry(id).or_insert_with(|| note.clone());
            }
        }
        // Out of where it was, when that is a place the two files compare.
        let elsewhere =
            |id: &str, place: Place| to.get(id).is_some_and(|(compared, _)| *compared != place);
        for it in items_mut(b) {
            for (text, list) in N::on_mut(it) {
                if of_shared_items.contains(text) {
                    list.retain(|n| !elsewhere(&n.id(), Place::Text(*text)));
                }
            }
            N::on_mut(it).retain(|_, list| !list.is_empty());
        }
        N::detached_mut(b).retain(|n| !elsewhere(&n.id(), Place::Detached));
        for (id, mut note) in found {
            if there_already.contains(&id) {
                continue;
            }
            let (compared, stands) = &to[&id];
            match (stands, compared) {
                // In a state they had in common it stood in the text of then.
                _ if is_state => {}
                (Some(stands), _) => note.stand_as(stands),
                (None, _) => note.detach(),
            }
            match compared {
                Place::Detached => N::detached_mut(b).push(note),
                Place::Text(text) => {
                    // By the item: a state may be older than the text itself.
                    let home = items_mut(b).find(|it| owner.get(text) == Some(&it.item.file_id));
                    if let Some(it) = home {
                        N::on_mut(it).entry(*text).or_default().push(note);
                    }
                }
            }
        }
    };
    place_in(m, false);
    place_in(o, false);
    for b in states.iter_mut() {
        place_in(b, true);
    }
    out
}

/// `text` with each mark of a footnote `new` gives a label for under that label.
pub(crate) fn relabelled(text: &str, new: &dyn Fn(&str) -> Option<String>) -> String {
    let names: BTreeMap<String, String> = labels_written(text)
        .into_iter()
        .filter_map(|label| Some((label.to_string(), new(label)?)))
        .filter(|(label, name)| label != name)
        .collect();
    if names.is_empty() {
        return text.to_string();
    }
    let labels: Vec<String> = names.keys().cloned().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, label) in references_in(text, &labels) {
        out.push_str(&text[at..start]);
        out.push_str(&format!("[^{}]", names[&label]));
        at = start + label.len() + 3;
    }
    out.push_str(&text[at..]);
    out
}

/// What stands between `[^` and `]` in `text`, marks or not.
fn labels_written(text: &str) -> BTreeSet<&str> {
    text.match_indices("[^")
        .filter_map(|(at, open)| {
            let rest = &text[at + open.len()..];
            rest.find(']').map(|end| &rest[..end])
        })
        .collect()
}

/// The footnotes `text` cites, by their labels.
pub(crate) fn cited(text: &str) -> BTreeSet<String> {
    let written: Vec<String> = labels_written(text).into_iter().map(Into::into).collect();
    if written.is_empty() {
        return BTreeSet::new();
    }
    let found = references_in(text, &written);
    found.into_iter().map(|(_, label)| label).collect()
}

/// `text` without the marks of the footnotes labelled in `gone`. Where a mark opened its
/// line, what follows it is kept from being read as the start of a list, a heading or
/// another block.
pub(crate) fn without_marks(text: &str, gone: &BTreeSet<String>) -> String {
    let labels: Vec<String> = labels_written(text)
        .into_iter()
        .filter(|label| gone.contains(*label))
        .map(Into::into)
        .collect();
    let marks = references_in(text, &labels);
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    // Where the line now being written holds words, when a mark that opened it went.
    let mut opened: Option<usize> = None;
    let close = |out: &mut String, opened: &mut Option<usize>| {
        if let Some(from) = opened.take() {
            let line = skrib_format::convert::guard_djot_line_start(&out[from..]);
            out.truncate(from);
            out.push_str(&line);
        }
    };
    let write = |out: &mut String, piece: &str, opened: &mut Option<usize>| {
        if opened.is_some()
            && let Some(end) = piece.find('\n')
        {
            out.push_str(&piece[..end]);
            close(out, opened);
            out.push_str(&piece[end..]);
        } else {
            out.push_str(piece);
        }
    };
    for (start, label) in marks {
        write(&mut out, &text[at..start], &mut opened);
        at = start + label.len() + 3;
        if opened.is_none() {
            let line = out.rfind('\n').map_or(0, |end| end + 1);
            let before = &out[line..];
            if before
                .chars()
                .all(|c| c.is_whitespace() || ">-*+".contains(c))
            {
                opened = Some(out.len());
            }
        }
    }
    write(&mut out, &text[at..], &mut opened);
    close(&mut out, &mut opened);
    out
}

/// The number a label ends with, as the application gives them (`fn12`).
fn label_number(label: &str) -> u64 {
    let digits = label.trim_start_matches(|c: char| !c.is_ascii_digit());
    digits.parse().unwrap_or(0)
}

/// A footnote label neither file has, as the application makes them
/// (`fn12`): the one after `next`, or the first free one when the numbers run
/// out. `labels` holds every label taken, this one included once given.
pub(crate) fn fresh_label(labels: &mut BTreeSet<String>, next: &mut u64) -> String {
    loop {
        *next = next.checked_add(1).unwrap_or(1);
        let label = format!("fn{next}");
        if labels.insert(label.clone()) {
            return label;
        }
    }
}

/// The labels of the footnotes of a merge.
#[derive(Debug, Default)]
pub(crate) struct Labels {
    /// Each label a footnote was set apart under, and the one it had.
    apart: BTreeMap<String, String>,
    /// Those set apart that one file still has: what the writer may be asked about.
    pub(crate) one_sided: BTreeSet<String>,
    /// Those of the footnotes this project has.
    ours: BTreeSet<String>,
    taken: BTreeSet<String>,
    highest: u64,
    /// The footnotes of the copy given a label of their own, by identity: this project
    /// had another under theirs.
    pub(crate) renamed: BTreeSet<String>,
}

/// Which footnote each label of a file names: the one that stands on the text, else the
/// first of the file.
#[derive(Default)]
struct Owners {
    on: BTreeMap<(u64, String), String>,
    first: BTreeMap<String, String>,
}

impl Owners {
    fn of(b: &WorkBundle) -> Self {
        let mut out = Owners::default();
        for (place, note) in rows::<FootnoteFile>(b) {
            let id = footnote_id(note);
            if let Place::Text(text) = place {
                out.on
                    .entry((text, note.label.clone()))
                    .or_insert_with(|| id.clone());
            }
            out.first.entry(note.label.clone()).or_insert(id);
        }
        out
    }

    fn get(&self, text: u64, label: &str) -> Option<&String> {
        self.on
            .get(&(text, label.to_string()))
            .or_else(|| self.first.get(label))
    }
}

impl Labels {
    /// Give every footnote of the two files one label, the same in both, that names no
    /// other, on its row and in every text, and in the `states` they had in common (the
    /// newest first) and the common versions of texts, `versions`, each with the number
    /// of its text.
    ///
    /// A footnote one file no longer has, and one neither has, is set apart: see the
    /// module's own words. Of two footnotes made since, one in each file under one
    /// label, the copy's takes a label neither file has.
    pub(crate) fn settle<'t>(
        m: &mut WorkBundle,
        o: &mut WorkBundle,
        states: &mut [&mut WorkBundle],
        versions: impl Iterator<Item = (Option<u64>, &'t mut String)>,
    ) -> Self {
        let labels_in = |b: &WorkBundle| -> BTreeMap<String, String> {
            let mut out = BTreeMap::new();
            for (_, note) in rows::<FootnoteFile>(b) {
                out.entry(footnote_id(note))
                    .or_insert_with(|| note.label.clone());
            }
            out
        };
        let (here, there) = (labels_in(m), labels_in(o));
        let before: Vec<BTreeMap<String, String>> = states.iter().map(|b| labels_in(b)).collect();
        let known = |id: &String| before.iter().any(|was| was.contains_key(id));
        let mut labels = Labels {
            // A mark with no footnote takes its label too: a new footnote is not cited
            // by it.
            taken: [&*m, &*o]
                .into_iter()
                .flat_map(items_of)
                .flat_map(|it| it.prose.values())
                .flat_map(|text| labels_written(text))
                .map(Into::into)
                .chain(here.values().chain(there.values()).cloned())
                .collect(),
            ..Default::default()
        };
        labels.highest = labels
            .taken
            .iter()
            .map(|l| label_number(l))
            .max()
            .unwrap_or(0);
        let mut new: BTreeMap<String, String> = BTreeMap::new();
        for (id, label) in before.iter().flatten().chain(&here).chain(&there) {
            if known(id) && !(here.contains_key(id) && there.contains_key(id)) {
                let apart = format!("gone-{}", lineage::text_hash(id));
                labels.apart.insert(apart.clone(), label.clone());
                if here.contains_key(id) || there.contains_key(id) {
                    labels.one_sided.insert(apart.clone());
                }
                new.insert(id.clone(), apart);
            }
        }
        // A footnote both files have takes no label of one that a single file has.
        let of_one: BTreeSet<&String> = here
            .iter()
            .filter(|(id, _)| !there.contains_key(*id))
            .chain(there.iter().filter(|(id, _)| !here.contains_key(*id)))
            .map(|(_, label)| label)
            .collect();
        let mut used: BTreeSet<String> = BTreeSet::new();
        let both = || {
            here.iter()
                .filter_map(|(id, mine)| Some((id, mine, there.get(id)?)))
        };
        for (id, mine, other) in both() {
            if mine == other && used.insert(mine.clone()) {
                new.insert(id.clone(), mine.clone());
            }
        }
        for (id, mine, other) in both() {
            if new.contains_key(id) {
                continue;
            }
            // The same of the two whichever file is the project, so that the next merges
            // find nothing to change. The project's own text may then change by a label
            // alone, which is not said: its printed numbers stay as they were.
            let mut either = [mine, other];
            either.sort_by_key(|label| (label_number(label), *label));
            let free = either
                .into_iter()
                .find(|l| mine != other && !used.contains(*l) && !of_one.contains(l));
            let label = free.cloned().unwrap_or_else(|| labels.fresh());
            used.insert(label.clone());
            new.insert(id.clone(), label);
        }
        for (side, is_copy) in [(&here, false), (&there, true)] {
            for (id, label) in side {
                if new.contains_key(id) {
                    continue;
                }
                let label = if used.contains(label) {
                    if is_copy {
                        labels.renamed.insert(id.clone());
                    }
                    labels.fresh()
                } else {
                    label.clone()
                };
                used.insert(label.clone());
                new.insert(id.clone(), label);
            }
        }

        // The common versions first: whose label is whose is read off the bundles.
        let owners: Vec<Owners> = states
            .iter()
            .map(|b| Owners::of(b))
            .chain([Owners::of(m), Owners::of(o)])
            .collect();
        for (text, version) in versions {
            let named = relabelled(version, &|label| {
                let owner = owners.iter().find_map(|o| match text {
                    Some(text) => o.get(text, label),
                    None => o.first.get(label),
                })?;
                new.get(owner).cloned()
            });
            *version = named;
        }
        for b in [m, o]
            .into_iter()
            .chain(states.iter_mut().map(|b| &mut **b))
        {
            let owners = Owners::of(b);
            for it in items_mut(b) {
                for (text, prose) in &mut it.prose {
                    let named =
                        relabelled(prose, &|label| new.get(owners.get(*text, label)?).cloned());
                    *prose = named;
                }
                it.footnotes
                    .values_mut()
                    .flatten()
                    .for_each(|f| give(f, &new));
            }
            b.orphan_footnotes.iter_mut().for_each(|f| give(f, &new));
        }
        let ours = here.keys().filter_map(|id| new.get(id).cloned());
        labels.ours = ours.collect();
        labels.renamed = labels
            .renamed
            .iter()
            .filter_map(|id| {
                // A footnote without a uid is known by its label.
                match id.strip_prefix("l:") {
                    Some(_) => new.get(id).map(|label| format!("l:{label}")),
                    None => Some(id.clone()),
                }
            })
            .collect();
        labels
    }

    fn fresh(&mut self) -> String {
        fresh_label(&mut self.taken, &mut self.highest)
    }

    /// The label the footnote set apart under `label` had; any other label as it is.
    pub(crate) fn had<'l>(&'l self, label: &'l str) -> &'l str {
        self.apart.get(label).map_or(label, String::as_str)
    }

    /// The label each footnote set apart has in the merged project, whose footnotes have
    /// the labels `in_use`: the one it had. When another took that one, the footnote
    /// this project does not have is the one that gets a new label.
    pub(crate) fn given_back(&mut self, in_use: &BTreeSet<String>) -> BTreeMap<String, String> {
        let mut used = in_use.clone();
        let mut out = BTreeMap::new();
        for (apart, had) in self.apart.clone() {
            let label = if !in_use.contains(&apart) || used.insert(had.clone()) {
                had
            } else if in_use.contains(&had)
                && !out.contains_key(&had)
                && self.ours.contains(&apart)
                && !self.ours.contains(&had)
            {
                out.insert(had.clone(), self.fresh());
                had
            } else {
                self.fresh()
            };
            out.insert(apart, label);
        }
        out
    }
}

fn give(note: &mut FootnoteFile, new: &BTreeMap<String, String>) {
    if let Some(label) = new.get(&footnote_id(note)) {
        note.label.clone_from(label);
    }
}

/// The row of a note the two files held in two places, and the place it ends in: how it
/// was merged where it was compared, standing as it does there. `None` for a note that
/// did not move, or is not where it was compared.
pub(crate) fn moved_home<N: Note>(
    rows: &[(Place, N)],
    moved: Option<&Moved>,
) -> Option<(Place, N)> {
    let moved = moved?;
    let at = |place: Place| rows.iter().find(|(p, _)| *p == place);
    let (_, merged) = at(moved.compared)?;
    // The rows are in the order of their places, a text before none.
    let (place, there) = at(moved.home).or_else(|| rows.first())?;
    let mut merged = merged.clone();
    if *place != moved.compared {
        merged.stand_as(there);
    }
    Some((*place, merged))
}

/// Give each note that is in several places of the merged project those `settle` leaves
/// it, with the row it returns for each. It is given the rows a text before none.
pub(crate) fn one_place<N: Note>(
    items: &mut BTreeMap<u64, BundledItem>,
    detached: &mut Vec<N>,
    mut settle: impl FnMut(&str, Vec<(Place, N)>) -> Vec<(Place, N)>,
) {
    let mut found: BTreeMap<String, Vec<(Place, N)>> = BTreeMap::new();
    for it in items.values() {
        for (text, list) in N::on(it) {
            for note in list {
                let row = (Place::Text(*text), note.clone());
                found.entry(note.id()).or_default().push(row);
            }
        }
    }
    for note in &*detached {
        let row = (Place::Detached, note.clone());
        found.entry(note.id()).or_default().push(row);
    }
    let mut settled: BTreeMap<String, BTreeMap<Place, N>> = BTreeMap::new();
    for (id, mut rows) in found {
        rows.sort_by_key(|(place, _)| *place);
        // Two rows of one text that nothing tells apart are each a row of their own.
        if rows.len() < 2 || rows.windows(2).any(|two| two[0].0 == two[1].0) {
            continue;
        }
        let left = settle(&id, rows).into_iter().collect();
        settled.insert(id, left);
    }
    if settled.is_empty() {
        return;
    }
    let mut keep = |list: &mut Vec<N>, place: Place| {
        list.retain_mut(|note| match settled.get_mut(&note.id()) {
            None => true,
            Some(left) => match left.remove(&place) {
                Some(row) => {
                    *note = row;
                    true
                }
                None => false,
            },
        });
    };
    for it in items.values_mut() {
        for (text, list) in N::on_mut(it) {
            keep(list, Place::Text(*text));
        }
        N::on_mut(it).retain(|_, list| !list.is_empty());
    }
    keep(detached, Place::Detached);
}
