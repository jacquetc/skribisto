// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The merge itself: two bundles in, one bundle and its plan out.
//!
//! The three bundles (the project, the copy, and the state both left when one
//! is known) are first restated in one numbering (`crate::ids`). Every list
//! is then merged by the rows' lasting identity, every row field by field,
//! every text block by block ([`crate::prose`]), and the place of every item
//! by [`crate::order`]. Whatever two sides did differently to one thing is a
//! conflict in the plan; nothing is decided between two changes without one.
//!
//! The same function makes the plan the writer reads and the bundle that is
//! written: [`merge`] with no answers gives the plan and the bundle the
//! defaults would give, and with the writer's answers the bundle they asked
//! for. A merge is therefore never written from a plan that was computed
//! another way than the one shown.

use crate::Side;
use crate::bare_rows::{self, Against, counted, kept_as_shown};
use crate::carried::{CarriedBase, CarriedOutcome, CarriedVersions, Mergers, clashes, settled};
use crate::fields::{
    Rows, Rule, Spec, agreed, differs, merge_rows, merge_struct, nothing_else, plain, scalar, usual,
};
use crate::ids::{Ids, Kind, TriggerFold, Which, name_key, rekey};
use crate::order::{BinderList, ItemKind, OrderInput, OrderNotice, Place, Placed, merge_order};
use crate::plan::{At, BaseKind, Choice, Conflict, ConflictKind, Cx, Notice, Plan, RowKind};
use crate::prose::{TextOutcome, merge_text};
#[cfg(test)]
use crate::seal;
use common::entities::{CommentAnchorKind, CommentOrphanReason, ContentRole, ResourceKind};
use serde_json::Value;
use skrib_format::lineage::{self, state_fingerprint};
use skrib_format::{
    BinderItemFile, BundledBinder, BundledItem, CarriedFile, CommentFile, CommentReplyFile,
    FootnoteFile, HolidayFile, InlineContent, JoinedPart, MilestoneFile, PaceFile,
    ProgressSnapshotFile, ProseRef, TrashInfoFile, WorkBundle,
};
use skribisto_model::comment_anchor::{self, Resolution, StoredAnchor};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

/// What a merge is made of.
#[derive(Debug, Clone, Copy)]
pub struct Inputs<'a> {
    /// The project the merge is made into, as read from its file.
    pub mine: &'a WorkBundle,
    /// The copy brought in, as read from its file.
    pub other: &'a WorkBundle,
    /// The writer's answers, by conflict key. An answer to a conflict that
    /// does not arise, or one the conflict does not allow, is ignored.
    pub choices: &'a BTreeMap<String, Choice>,
    /// Who merges the carried files.
    pub mergers: &'a Mergers,
}

/// The versions of one text, for the writer to read side by side.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextVersions {
    /// The version both files left, when one is known.
    pub base: Option<String>,
    /// The project's; `None` when it does not have the text.
    pub mine: Option<String>,
    /// The copy's; `None` when it does not have the text.
    pub other: Option<String>,
    /// What the merge holds with the answers in force.
    pub merged: String,
}

/// A version of a text that a merge leaves out of the project: the side the
/// writer did not keep. It goes to the text's history, so that it can still
/// be read and put back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    pub item_uid: Uuid,
    pub role: ContentRole,
    pub text: String,
}

/// What [`merge`] gives.
#[derive(Debug, Clone, PartialEq)]
pub struct Merged {
    /// The merged project, with new row numbers and paths, ready to write.
    /// It has no history and no lineage yet ([`crate::seal`]).
    pub bundle: WorkBundle,
    pub plan: Plan,
    /// The versions of each text the two files hold differently, by the key
    /// of its row.
    pub texts: BTreeMap<String, TextVersions>,
    pub left_out: Vec<LeftOut>,
    /// The comments that had to find their words again in a merged text, and
    /// those that could not.
    pub comments_moved: u64,
    pub comments_orphaned: u64,
    /// The names of the two states merged.
    pub mine_state: String,
    pub other_state: String,
    /// The days of the merged progress history whose row lacks words written on them,
    /// for the merged file's record ([`crate::seal`]).
    pub short_days: BTreeSet<lineage::ShortDay>,
}

fn rule_work(field: &str) -> Rule {
    match field {
        "unique_id" | "tag_ids" | "dict_word_ids" | "text_replacement_rule_ids" => Rule::Skip,
        "dict_language" => Rule::Set,
        _ => usual(field),
    }
}

fn rule_item(field: &str) -> Rule {
    match field {
        "indent" | "activated" | "inline_contents" | "prose_refs" => Rule::Skip,
        "tag_ids" | "reference_ids" | "point_of_view_ids" | "book_ids" | "resource_ids"
        | "aliases" | "dict_language" => Rule::Set,
        _ => usual(field),
    }
}

fn rule_comment(field: &str) -> Rule {
    match field {
        // Where a comment points is a fact about one text: it is taken with
        // the comment and found again in the merged text.
        "range_start"
        | "range_length"
        | "quote_prefix"
        | "quote_exact"
        | "quote_exact_truncated"
        | "quote_suffix"
        | "block_ordinal_hint"
        | "orphaned"
        | "orphan_reason"
        | "replies" => Rule::Skip,
        _ => usual(field),
    }
}

fn rule_resource(field: &str) -> Rule {
    match field {
        // The bytes and what describes them go together, from one side.
        "content_hash" | "byte_size" | "width" | "height" | "mime_type" | "file_name" | "path" => {
            Rule::Skip
        }
        _ => usual(field),
    }
}

fn rule_pace(field: &str) -> Rule {
    match field {
        "book_item" | "holidays" | "milestones" => Rule::Skip,
        _ => usual(field),
    }
}

fn rule_path(field: &str) -> Rule {
    match field {
        "path" | "item_order" => Rule::Skip,
        _ => usual(field),
    }
}

/// One thing of each common state.
fn each<'a, T: ?Sized>(
    bases: &[&'a WorkBundle],
    of: impl Fn(&'a WorkBundle) -> &'a T,
) -> Vec<&'a T> {
    bases.iter().map(|b| of(b)).collect()
}

fn sp<'s>(show: &'s dyn Fn(&str, &Value) -> String, rule: &'s dyn Fn(&str) -> Rule) -> Spec<'s> {
    Spec { rule, show }
}

/// An item, where it is and what it holds, in one bundle.
struct Flat<'a> {
    binder: u64,
    it: &'a BundledItem,
    /// The items under it in its binder's list.
    under: Vec<u64>,
    /// The item it stands under, when it is not at the top of its binder.
    parent: Option<u64>,
}

fn flatten(b: &WorkBundle) -> BTreeMap<u64, Flat<'_>> {
    let mut out: BTreeMap<u64, Flat<'_>> = BTreeMap::new();
    for bb in &b.binders {
        let mut open: Vec<(i64, u64)> = Vec::new();
        for it in &bb.items {
            let id = it.item.file_id;
            if id == 0 || out.contains_key(&id) {
                continue;
            }
            while open
                .last()
                .is_some_and(|(indent, _)| *indent >= it.item.indent)
            {
                open.pop();
            }
            for (_, above) in &open {
                if let Some(flat) = out.get_mut(above) {
                    flat.under.push(id);
                }
            }
            let parent = open.last().map(|(_, above)| *above);
            open.push((it.item.indent, id));
            out.insert(
                id,
                Flat {
                    binder: bb.binder.file_id,
                    it,
                    under: Vec::new(),
                    parent,
                },
            );
        }
    }
    out
}

fn lists(b: &WorkBundle, ids: &Ids) -> Vec<BinderList> {
    b.binders
        .iter()
        .map(|bb| BinderList {
            binder: ids.uid(Kind::Binder, bb.binder.file_id),
            items: bb
                .items
                .iter()
                .filter(|it| it.item.file_id != 0)
                .map(|it| Placed {
                    uid: ids.uid(Kind::Item, it.item.file_id),
                    indent: it.item.indent,
                    kind: ItemKind::of(&it.item.sub_role, it.item.activated),
                })
                .collect(),
        })
        .collect()
}

/// The pictures a text shows, by the hash their file is named after.
fn pictures_in(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("assets/").filter_map(move |(at, lead)| {
        let rest = &text[at + lead.len()..];
        let end = rest
            .find(|c: char| !c.is_ascii_hexdigit())
            .unwrap_or(rest.len());
        (end > 0).then(|| &rest[..end])
    })
}

/// What refers to a row: the tag, the plan, the milestone or the item whose
/// field names it, by that row's own identity in the merge's numbering.
type Referrer = String;

/// Every reference a bundle's items, tags and plans hold: the row referred
/// to, and what refers to it.
///
/// A picture a text shows is not in it. It is kept whatever is decided about
/// its row (a text cannot point at nothing), so nobody is asked about
/// removing it: an answer to remove it could not be followed.
fn references(b: &WorkBundle) -> BTreeSet<(Kind, u64, Referrer)> {
    let mut out = BTreeSet::new();
    for t in &b.tags {
        let by = format!("tag:{}", t.file_id);
        out.extend(t.creates_in.map(|id| (Kind::Item, id, by.clone())));
        out.extend(t.note_template.map(|id| (Kind::Template, id, by.clone())));
    }
    for p in &b.paces {
        let pace = p.book_item.unwrap_or(0);
        out.extend(
            p.book_item
                .map(|id| (Kind::Item, id, format!("pace:{pace}"))),
        );
        for ms in &p.milestones {
            let by = format!("milestone:{pace}|{}|{}", ms.label, ms.target_date);
            out.extend(ms.target_item.map(|id| (Kind::Item, id, by.clone())));
        }
    }
    for it in b.binders.iter().flat_map(|bb| &bb.items) {
        let item = &it.item;
        let by = format!("item:{}", item.file_id);
        out.extend(item.status_id.map(|id| (Kind::Status, id, by.clone())));
        out.extend(item.cover_id.map(|id| (Kind::Asset, id, by.clone())));
        out.extend(
            item.resource_ids
                .iter()
                .map(|id| (Kind::Resource, *id, by.clone())),
        );
        out.extend(item.tag_ids.iter().map(|id| (Kind::Tag, *id, by.clone())));
        for list in [&item.reference_ids, &item.point_of_view_ids, &item.book_ids] {
            out.extend(list.iter().map(|id| (Kind::Item, *id, by.clone())));
        }
    }
    out
}

fn comment_id(c: &CommentFile) -> String {
    if c.uid.is_nil() {
        format!(
            "b:{}",
            lineage::text_hash(&format!("{}\n{}", c.created_at, c.body))
        )
    } else {
        c.uid.hyphenated().to_string()
    }
}

fn reply_id(r: &CommentReplyFile) -> String {
    if r.uid.is_nil() {
        format!(
            "b:{}",
            lineage::text_hash(&format!("{}\n{}", r.created_at, r.body))
        )
    } else {
        r.uid.hyphenated().to_string()
    }
}

fn footnote_id(f: &FootnoteFile) -> String {
    if f.uid.is_nil() {
        format!("l:{}", f.label)
    } else {
        f.uid.hyphenated().to_string()
    }
}

/// Whether `text` cites the footnote `label`.
fn cites(text: &str, label: &str) -> bool {
    !skribisto_model::footnote_numbering::references_in(text, &[label.to_string()]).is_empty()
}

/// `text` with every reference to the footnote `from` made one to `to`.
fn relabel(text: &str, from: &str, to: &str) -> String {
    let found = skribisto_model::footnote_numbering::references_in(text, &[from.to_string()]);
    let needle = format!("[^{from}]");
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, _) in found {
        out.push_str(&text[at..start]);
        out.push_str(&format!("[^{to}]"));
        at = start + needle.len();
    }
    out.push_str(&text[at..]);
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
fn fresh_label(labels: &mut BTreeSet<String>, next: &mut u64) -> String {
    loop {
        *next = next.checked_add(1).unwrap_or(1);
        let label = format!("fn{next}");
        if labels.insert(label.clone()) {
            return label;
        }
    }
}

fn short(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let mut out: String = line.chars().take(80).collect();
    if line.chars().count() > 80 {
        out.push('…');
    }
    out
}

/// The rows of a history, one a day, by the day's one spelling ([`days_of`]).
pub(crate) type Days<'a> = BTreeMap<String, &'a ProgressSnapshotFile>;

/// The instant a row's stamp names, however it is spelled.
pub(crate) fn instant(at: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(at)
        .ok()
        .map(|at| at.with_timezone(&chrono::Utc))
}

/// One series of a progress row: the totals, or one Book's counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Series {
    Total,
    Book(u64),
}

/// Whether the Book lists of `row` line up: one count for each Book, a baseline for
/// each Book or none at all (a row recorded before every row carried baselines), and
/// no Book twice. A row read from a file may be cut short or edited by hand; one whose
/// lists do not line up holds no Book that can be read ([`held`]), and its day is never
/// joined.
pub(crate) fn lines_up(row: &ProgressSnapshotFile) -> bool {
    let books = row.book_item_ids.len();
    row.book_word_counts.len() == books
        && (row.baseline_book_word_counts.is_empty()
            || row.baseline_book_word_counts.len() == books)
        && row.book_item_ids.iter().collect::<BTreeSet<_>>().len() == books
}

/// The count `row` holds for `s`, and the baseline its day is measured from when it
/// carries one. No Book of a row whose lists do not line up ([`lines_up`]).
fn held(row: &ProgressSnapshotFile, s: Series) -> Option<(i64, Option<i64>)> {
    match s {
        Series::Total => Some((row.total_word_count, row.baseline_word_count)),
        Series::Book(id) => {
            if !lines_up(row) {
                return None;
            }
            let n = row.book_item_ids.iter().position(|b| *b == id)?;
            Some((
                *row.book_word_counts.get(n)?,
                row.baseline_book_word_counts.get(n).copied(),
            ))
        }
    }
}

/// The count of `s` on the latest day before `day` whose row holds it.
pub(crate) fn earlier(days: &Days<'_>, day: &str, s: Series) -> Option<i64> {
    days.range::<str, _>((std::ops::Bound::Unbounded, std::ops::Bound::Excluded(day)))
        .rev()
        .find_map(|(_, row)| held(row, s).map(|(c, _)| c))
}

/// What `day` shows as written for `s` in a history read one row a day (`days_of`),
/// by the rule every reader takes (`progress_management::figures`): [`raw`], never less
/// than nothing; nothing when the day's row does not hold `s`. The tests read the
/// merged history by it.
#[cfg(test)]
fn shown(days: &Days<'_>, day: &str, s: Series) -> i64 {
    raw(days, day, s).map_or(0, |r| i64::try_from(r.max(0)).unwrap_or(i64::MAX))
}

/// What `day`'s row holds for `s` as written, not yet clamped, and exactly (the counts
/// are a file's, any `i64`): its count less the count it is measured from (its
/// baseline, or the count of the latest earlier day holding `s` for a row with no
/// baseline; nothing when there is none, as [`shown`]). `None` when there is no row
/// that day, or the row does not hold `s`.
pub(crate) fn raw(days: &Days<'_>, day: &str, s: Series) -> Option<i128> {
    let (count, baseline) = days.get(day).and_then(|row| held(row, s))?;
    let from = baseline.or_else(|| earlier(days, day, s));
    Some(from.map_or(0, |from| i128::from(count) - i128::from(from)))
}

/// What the common state's row of a day showed: what a joined day takes off, since both
/// rows carry it. Read off that state's snapshot, or off a part of one of the two rows
/// ([`JoinedPart`]) when the snapshot is gone: the part says what the snapshot would.
#[derive(Clone, Copy)]
enum Common<'a> {
    /// The snapshot's rows, one a day ([`days_of`]).
    Snapshot(&'a Days<'a>),
    /// A part naming the state.
    Part(&'a JoinedPart),
}

impl Common<'_> {
    /// What the state's row of `day` showed for `s`, as [`raw`] reads a row: `None`
    /// when it held no row that day, or no such Book.
    fn figure(self, day: &str, s: Series) -> Option<i128> {
        match self {
            Common::Snapshot(days) => raw(days, day, s),
            Common::Part(part) => match s {
                Series::Total => Some(i128::from(part.words)),
                Series::Book(id) => part
                    .book_item_ids
                    .iter()
                    .position(|b| *b == id)
                    .and_then(|n| part.book_word_counts.get(n))
                    .map(|w| i128::from(*w)),
            },
        }
    }

    /// Whether what it says of `day` can be read: the snapshot's row lines up
    /// ([`lines_up`]), the part's Book lists likewise ([`part_lines_up`]).
    fn lines_up(self, day: &str) -> bool {
        match self {
            Common::Snapshot(days) => days.get(day).is_none_or(|row| lines_up(row)),
            Common::Part(part) => part_lines_up(part),
        }
    }
}

/// Whether a part can be read: one figure for each Book, no Book twice, and no Book
/// that is gone (its id stands as zero, `Ids::rekey`). A part that lost a Book no longer
/// says what its state's row showed: its totals hold words none of its Books does.
fn part_lines_up(part: &JoinedPart) -> bool {
    let books = part.book_item_ids.len();
    part.book_word_counts.len() == books
        && !part.book_item_ids.contains(&0)
        && part.book_item_ids.iter().collect::<BTreeSet<_>>().len() == books
}

/// The parts of `row` a merge reads: none of a row holding more than a join writes
/// ([`JoinedPart::CAP`]), which no merge made.
fn parts_of(row: &ProgressSnapshotFile) -> &[JoinedPart] {
    if row.joined.len() > JoinedPart::CAP {
        return &[];
    }
    &row.joined
}

/// Whether the Books of `day`'s row show together what its totals do; `None` when it
/// holds none.
fn books_add_up(days: &Days<'_>, day: &str) -> Option<bool> {
    let row = days.get(day).filter(|row| !row.book_item_ids.is_empty())?;
    let books: Option<i128> = row
        .book_item_ids
        .iter()
        .map(|b| raw(days, day, Series::Book(*b)))
        .sum();
    Some(books? == raw(days, day, Series::Total)?)
}

/// Whether the two rows of `day` contradict `part`, a part naming a state both files
/// went through: the Books of both rows add up to their totals, and the part's do not.
/// Every change moves a Book and the totals alike, so a row both went on from added up
/// too. (Where changes made up for one another it need not have; the day is then kept
/// and said, never counted wrong.)
///
/// Nothing else of a part can be checked against the rows: words written and taken out
/// since leave no trace, so any figure is one the state could have shown. A part edited
/// by hand on the one row naming its state, its Books made to agree with its totals, is
/// read as it stands. (Named by both rows, both must say the same.)
fn contradicted(part: &JoinedPart, day: &str, mine: &Days<'_>, theirs: &Days<'_>) -> bool {
    let books: i128 = part.book_word_counts.iter().map(|w| i128::from(*w)).sum();
    books_add_up(mine, day) == Some(true)
        && books_add_up(theirs, day) == Some(true)
        && books != i128::from(part.words)
}

/// The part saying what the row of `day` in the state `state` showed, read off that
/// state's rows `days` ([`raw`]): the totals, and every Book the row holds. A state
/// with no row that day showed nothing, which a part with no Books says. `None` when the
/// row's Book lists do not line up, or a figure does not fit in a count: no part is
/// better than one that says another figure.
fn part_of(state: &str, days: &Days<'_>, day: &str) -> Option<JoinedPart> {
    let fits = |n: i128| i64::try_from(n).ok();
    let Some(row) = days.get(day) else {
        return Some(JoinedPart {
            state: state.to_string(),
            words: 0,
            book_item_ids: Vec::new(),
            book_word_counts: Vec::new(),
        });
    };
    if !lines_up(row) {
        return None;
    }
    let mut part = JoinedPart {
        state: state.to_string(),
        words: fits(raw(days, day, Series::Total)?)?,
        book_item_ids: Vec::new(),
        book_word_counts: Vec::new(),
    };
    for book in &row.book_item_ids {
        part.book_item_ids.push(*book);
        part.book_word_counts
            .push(fits(raw(days, day, Series::Book(*book))?)?);
    }
    Some(part)
}

/// The parts of a row joined from `mine` (this project's row of the day, in the state
/// `mine_state`), `theirs` (the copy's, in `other_state`) and `common`: a part for each
/// of the three states, and every part the three rows carried.
///
/// Each says what its state's row showed. The three parts of this join are read off the
/// rows themselves. Two parts carried under one name that differ (a file edited by hand)
/// say nothing that can be trusted: the name is left out, unless it is one of the three,
/// whose own part is read off its row.
///
/// Past [`JoinedPart::CAP`], the parts the rows brought along go first, those of the
/// states a file still to come is least likely to have parted from before the others
/// (`likely`, by state: `lineage::Record::likely_partings` of the two files). A part
/// fewer is a day a later merge may not be able to join, never a wrong figure.
///
/// The rows are the files' own, as they stand, bare ones included (`crate::bare_rows`):
/// a part says what its state shows, which is what the rows written after it went on
/// from. `carried` are the rows the parts brought along are read off.
fn parts_of_join(
    day: &str,
    (mine_state, mine_days): (&str, &Days<'_>),
    (other_state, theirs_days): (&str, &Days<'_>),
    common: Option<(&str, &Days<'_>)>,
    carried: [&ProgressSnapshotFile; 2],
    likely: &BTreeMap<&str, (u8, u64)>,
) -> Vec<JoinedPart> {
    let own: Vec<JoinedPart> = [
        Some((mine_state, mine_days)),
        Some((other_state, theirs_days)),
        common,
    ]
    .into_iter()
    .flatten()
    .filter_map(|(state, days)| part_of(state, days, day))
    .collect();
    let own_names: BTreeSet<&str> = own.iter().map(|p| p.state.as_str()).collect();
    let rows = carried
        .into_iter()
        .chain(common.and_then(|(_, days)| days.get(day).copied()));
    let mut carried: BTreeMap<&str, Option<&JoinedPart>> = BTreeMap::new();
    for part in rows
        .flat_map(parts_of)
        .filter(|p| part_lines_up(p) && !own_names.contains(p.state.as_str()))
    {
        let slot = carried.entry(part.state.as_str()).or_insert(Some(part));
        if slot.is_some_and(|held| held != part) {
            *slot = None;
        }
    }
    let mut parts: Vec<JoinedPart> = Vec::new();
    for part in own {
        if !parts.iter().any(|p| p.state == part.state) {
            parts.push(part);
        }
    }
    let mut carried: Vec<&JoinedPart> = carried.into_values().flatten().collect();
    carried.sort_by_key(|p| std::cmp::Reverse(likely.get(p.state.as_str()).copied()));
    let room = JoinedPart::CAP.saturating_sub(parts.len());
    parts.extend(carried.into_iter().take(room).cloned());
    parts.sort();
    parts
}

/// `kept`, this project's row of a day both files counted since their common state,
/// made to show what was written that day on both sides, for the totals and for each
/// Book (exact when the two changed different words, below): what this project's row
/// shows, plus what the copy's row shows, less what the common state's row of that day
/// showed, which both carry ([`Common`]: its snapshot, or a part). A row that does not
/// hold a Book shows nothing in it: the common state's figure for a Book one side no
/// longer holds is taken off it all the same, and a Book the common state did not hold
/// shows what the rows holding it show. The figure is the same whichever file is this
/// project.
///
/// So the figures are linear in the three rows. When on each of the three the Books it
/// holds sum to its totals, and every Book the common state's row holds is held by one
/// of the two, the joined row's Books sum to its totals. (A row whose Book was taken out
/// with words of earlier days is not such a row: its totals lose those words, and no
/// Book it holds does.)
///
/// That is exact when the words the two changed that day are different words: the
/// same words written on both sides are counted twice, the same words removed on both
/// sides taken out twice. A count cannot tell.
///
/// Its counts are left as they are, so every later day is measured as before; the
/// figure is stored as a baseline (its count less the figure). A day both sides
/// reduced below the common state stores that net figure as it falls, a baseline
/// above its count, and shows nothing, as any day whose count fell below its start.
/// A Book only the copy's row holds is put on `kept` with the copy's count, whatever
/// its figure, nothing included: a later row with no baseline of it is measured from
/// that count. Its parts are the caller's ([`parts_of_join`]).
///
/// `None`, and nothing joined, when one of the three rows' Book lists do not line up
/// ([`lines_up`], [`part_lines_up`]), or a figure or a baseline does not fit in a count:
/// the counts are read from files, and can be any number.
fn with_words_of(
    kept: &ProgressSnapshotFile,
    mine: &Days<'_>,
    theirs: &Days<'_>,
    base: Common<'_>,
) -> Option<ProgressSnapshotFile> {
    let day = lineage::day_key(&kept.day);
    let other = theirs.get(&day)?;
    if !(lines_up(kept) && lines_up(other) && base.lines_up(&day)) {
        return None;
    }
    let figure = |s: Series| -> Option<i128> {
        let (m, t) = (raw(mine, &day, s), raw(theirs, &day, s));
        if m.is_none() && t.is_none() {
            return None;
        }
        // A row that does not hold a Book shows nothing in it.
        Some(m.unwrap_or(0) + t.unwrap_or(0) - base.figure(&day, s).unwrap_or(0))
    };
    let fits = |n: i128| i64::try_from(n).ok();
    let mut joined = kept.clone();
    let total = figure(Series::Total)?;
    joined.baseline_word_count = Some(fits(i128::from(kept.total_word_count) - total)?);
    let mut baselines = Vec::with_capacity(kept.book_item_ids.len());
    for (book, count) in kept.book_item_ids.iter().zip(&kept.book_word_counts) {
        let figure = figure(Series::Book(*book))?;
        baselines.push(fits(i128::from(*count) - figure)?);
    }
    joined.baseline_book_word_counts = baselines;
    for (book, count) in other.book_item_ids.iter().zip(&other.book_word_counts) {
        if kept.book_item_ids.contains(book) {
            continue;
        }
        // Kept whatever its figure, nothing included: its count is what a later row
        // with no baseline of it is measured from.
        let figure = figure(Series::Book(*book))?;
        joined.book_item_ids.push(*book);
        joined.book_word_counts.push(*count);
        joined
            .baseline_book_word_counts
            .push(fits(i128::from(*count) - figure)?);
    }
    Some(joined)
}

#[cfg(test)]
thread_local! {
    /// Tests: days are joined from snapshots only, as before rows carried parts.
    pub(crate) static PARTS_IGNORED: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
    /// Tests: how many days a merge on this thread joined from a part.
    pub(crate) static JOINED_FROM_PARTS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

/// `rows` one per day, keyed by day (`lineage::day_key`): of a day held twice, the row written last, in the
/// order every reader of the history takes (`skribisto_model::counting::written_order`,
/// on the totals), the rest of the row deciding between two equal on it, so the order
/// the file lists them in never does. A row whose instant cannot be read comes before
/// every row whose instant can: it is kept only when the day has no other. (Such a row
/// does not open: a project holding one is refused as it loads.)
fn days_of(rows: &[ProgressSnapshotFile]) -> Days<'_> {
    let key = |row: &ProgressSnapshotFile| {
        let at = instant(&row.updated_at);
        (
            skribisto_model::counting::written_order(
                at,
                row.total_word_count,
                row.baseline_word_count,
            ),
            (
                row.total_char_count,
                row.book_item_ids.clone(),
                row.book_word_counts.clone(),
                row.counting_rule,
                row.baseline_book_word_counts.clone(),
                row.created_at.clone(),
                row.updated_at.clone(),
                row.joined.clone(),
            ),
        )
    };
    let mut days = Days::new();
    for row in rows {
        let day = lineage::day_key(&row.day);
        match days.get(&day) {
            Some(held) if key(held) >= key(row) => {}
            _ => {
                days.insert(day, row);
            }
        }
    }
    days
}

/// Bring `mine` and `other` together.
///
/// Total: any two bundles give a bundle and a plan. Two files of different
/// projects, or with nothing on record in common, are merged with no base:
/// everything either has is kept and every difference is a conflict.
/// How a plan names an item or a binder that has no title of its own where it is
/// named: a token, resolved once the merged project is made ([`Naming`]), so that
/// every row, question and notice of the plan names it alike.
///
/// A token carries this process's own random mark: a writer's text that spells
/// a token cannot spell that, and is never read as one.
fn token_mark() -> &'static str {
    static MARK: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    MARK.get_or_init(|| Uuid::new_v4().simple().to_string())
}

fn item_token(uid: Uuid) -> String {
    format!("\u{0}{}i{}\u{0}", token_mark(), uid.hyphenated())
}

fn binder_token(uid: Uuid) -> String {
    format!("\u{0}{}b{}\u{0}", token_mark(), uid.hyphenated())
}

/// `text`, a writer's, with the characters tokens and marks are made of
/// replaced: nothing a writer typed is read as a token, nor by the window as a
/// mark.
fn as_typed(text: &str) -> String {
    text.replace(['\u{0}', UNNAMED_BINDER_MARK], "\u{FFFD}")
}

/// `title`, or the token that names the item `uid` when it is empty.
fn item_named(title: &str, uid: Uuid) -> String {
    if title.trim().is_empty() {
        item_token(uid)
    } else {
        title.to_string()
    }
}

/// `name`, or the token that names the binder `uid` when it is empty.
fn binder_named(name: &str, uid: Uuid) -> String {
    if name.trim().is_empty() {
        binder_token(uid)
    } else {
        name.to_string()
    }
}

/// What a binder with no name in any of the files is said as: its place among the
/// binders, between two `\u{1}`. The window words it in the writer's language
/// ("Binder 2"); the plan says nothing in a language of its own. Two marks with
/// nothing between them say an item or binder no file holds, which the window
/// words as untitled. A writer's text never holds the mark ([`as_typed`]).
pub const UNNAMED_BINDER_MARK: char = '\u{1}';

/// The names a plan resolves its tokens to, from the merged project and the two
/// files: one name for each item and each binder, whatever row, question or
/// notice names it.
///
/// An item is named by its title in any of the three, the merged project's first;
/// with none, by the binder it stands in and its place there, counted from one
/// among the rows the writer sees (in use, not in the trash): "Manuscript 4". That
/// place is the one it has in the merged project, or in the first file where it is
/// in use when it is not in use there. A binder is named by its name in any of the
/// three; with none, by its place among the binders ([`UNNAMED_BINDER_MARK`]).
struct Naming {
    items: BTreeMap<Uuid, String>,
    binders: BTreeMap<Uuid, String>,
}

impl Naming {
    fn of(bundles: [&WorkBundle; 3]) -> Self {
        let mut binders: BTreeMap<Uuid, String> = BTreeMap::new();
        let mut places: BTreeMap<Uuid, usize> = BTreeMap::new();
        for b in bundles {
            for (at, bb) in b.binders.iter().enumerate() {
                places.entry(bb.binder.uid).or_insert(at + 1);
                if !bb.binder.name.trim().is_empty() {
                    binders
                        .entry(bb.binder.uid)
                        .or_insert_with(|| as_typed(&bb.binder.name));
                }
            }
        }
        for (uid, place) in &places {
            binders
                .entry(*uid)
                .or_insert_with(|| format!("{UNNAMED_BINDER_MARK}{place}{UNNAMED_BINDER_MARK}"));
        }
        let mut items: BTreeMap<Uuid, String> = BTreeMap::new();
        for b in bundles {
            for bb in &b.binders {
                for it in &bb.items {
                    if !it.item.title.trim().is_empty() {
                        items
                            .entry(it.item.uid)
                            .or_insert_with(|| as_typed(&it.item.title));
                    }
                }
            }
        }
        // In use first, then anywhere: the place the writer sees it at.
        for in_use_only in [true, false] {
            for b in bundles {
                for bb in &b.binders {
                    let binder = binders.get(&bb.binder.uid).cloned().unwrap_or_default();
                    let mut place = 0;
                    for it in &bb.items {
                        if in_use_only && !it.item.activated {
                            continue;
                        }
                        place += 1;
                        items
                            .entry(it.item.uid)
                            .or_insert_with(|| format!("{binder} {place}"));
                    }
                }
            }
        }
        Naming { items, binders }
    }

    /// `text` with every token in it named, and every other part of it said as
    /// plain text ([`as_typed`]). A token naming what no file holds is said as the
    /// untitled mark.
    fn said(&self, text: &str) -> String {
        let untitled = format!("{UNNAMED_BINDER_MARK}{UNNAMED_BINDER_MARK}");
        let mark = token_mark();
        let mut out = String::new();
        let mut rest = text;
        while let Some(start) = rest.find('\u{0}') {
            let after = &rest[start + 1..];
            let token = after
                .strip_prefix(mark)
                .and_then(|t| Some((t, t.find('\u{0}')?)))
                .and_then(|(t, end)| {
                    let (kind, uid) = t[..end].split_at_checked(1)?;
                    Some((kind, Uuid::parse_str(uid).ok()?, mark.len() + end))
                });
            match token {
                Some((kind, uid, len)) => {
                    out.push_str(&as_typed(&rest[..start]));
                    let name = match kind {
                        "i" => self.items.get(&uid),
                        "b" => self.binders.get(&uid),
                        _ => None,
                    };
                    out.push_str(name.map_or(untitled.as_str(), String::as_str));
                    rest = &after[len + 1..];
                }
                None => {
                    out.push_str(&as_typed(&rest[..start + 1]));
                    rest = after;
                }
            }
        }
        out.push_str(&as_typed(rest));
        out
    }
}

pub fn merge(inputs: &Inputs<'_>) -> Merged {
    let mine_state = state_fingerprint(inputs.mine);
    let other_state = state_fingerprint(inputs.other);
    let found = lineage::base(inputs.mine, &mine_state, inputs.other, &other_state);
    let mut cx = Cx::new(inputs.choices);

    let mut ids = Ids::default();
    // The languages of the two files decide how their triggers are told apart.
    ids.triggers = TriggerFold::of(&[inputs.mine, inputs.other]);
    let triggers = ids.triggers;
    let no_names = BTreeMap::new();
    // The common states: one for two copies of one line, several for two
    // files that each merged the same two, none when nothing is known.
    let mut base_bundles: Vec<WorkBundle> = found
        .snapshot
        .iter()
        .chain(&found.also)
        .map(|s| s.snapshot.to_bundle(&s.texts).bundle)
        .collect();
    for b in &mut base_bundles {
        rekey(b, &mut ids, Which::First, &no_names);
    }
    // With no such state at hand, the earlier ones both files were in: they tell a row
    // one side removed from a row the other added, and nothing else (`Base::before`).
    let mut before_bundles: Vec<WorkBundle> = found
        .before
        .iter()
        .map(|s| s.snapshot.to_bundle(&s.texts).bundle)
        .collect();
    for b in &mut before_bundles {
        rekey(b, &mut ids, Which::First, &no_names);
    }
    let base_kind = if !base_bundles.is_empty() {
        BaseKind::Snapshot
    } else if !found.texts.is_empty() || !before_bundles.is_empty() {
        BaseKind::TextHistory
    } else {
        BaseKind::None
    };
    match base_kind {
        BaseKind::Snapshot => {}
        BaseKind::TextHistory => cx.notice(Notice::TextsOnly),
        BaseKind::None => cx.notice(Notice::NoCommonState),
    }
    // The tags and statuses the project made since: a row the copy made
    // under the same name is the same row.
    let mut m = inputs.mine.clone();
    let made_here: Vec<(Kind, String, String)> = m
        .tags
        .iter()
        .map(|t| (Kind::Tag, t.uid, t.name.clone()))
        .chain(
            m.statuses
                .iter()
                .map(|s| (Kind::Status, s.uid, s.name.clone())),
        )
        .filter(|(_, uid, _)| !uid.is_nil())
        .map(|(kind, uid, name)| (kind, format!("u:{}", uid.hyphenated()), name))
        .filter(|(kind, key, _)| ids.known(*kind, key).is_none())
        .collect();
    rekey(&mut m, &mut ids, Which::First, &no_names);
    let unify: BTreeMap<(Kind, String), u64> = made_here
        .into_iter()
        .filter_map(|(kind, key, name)| Some(((kind, name_key(&name)), ids.known(kind, &key)?)))
        .collect();
    let mut o = inputs.other.clone();
    // Two files that name nothing alike and have no state on record in
    // common: their rows are paired by binder and title (`crate::adopt`).
    if base_kind == BaseKind::None && crate::adopt::nothing_alike(inputs.mine, &o) {
        let items = crate::adopt::pair(inputs.mine, &mut o);
        if !items.is_empty() {
            cx.notice(Notice::PairedByTitle { items });
        }
    }
    rekey(&mut o, &mut ids, Which::Other, &unify);
    let bases: Vec<&WorkBundle> = base_bundles.iter().collect();
    // One word whichever way its letters were typed, its case kept: the
    // dictionary matches case (and `ids` keys it the same way).
    let word_id =
        |d: &skrib_format::DictWordFile| skribisto_model::text_form::composed(&d.word).into_owned();
    let pace_id = |p: &PaceFile| match p.book_item {
        Some(id) => ids.key(Kind::Item, id),
        None => String::new(),
    };
    // The rows of those earlier states, by the key `merge_rows` gives them. Not the
    // pictures: one that stays where it was removed changes no text, and one a text
    // shows stays whatever is answered.
    for b in &before_bundles {
        let mut known = |prefix: &str, id: String| cx.known_before.insert(format!("{prefix}/{id}"));
        for t in &b.tags {
            known("tag", ids.key(Kind::Tag, t.file_id));
        }
        for s in &b.statuses {
            known("status", ids.key(Kind::Status, s.file_id));
        }
        for d in &b.dict_words {
            known("word", word_id(d));
        }
        for r in &b.text_replacement_rules {
            known("rule", triggers.key(&r.trigger));
        }
        for t in &b.note_templates {
            known("template", ids.key(Kind::Template, t.file_id));
        }
        for r in &b.resources {
            known("resource", ids.key(Kind::Resource, r.file_id));
        }
        for bb in &b.binders {
            known("binder", ids.key(Kind::Binder, bb.binder.file_id));
        }
        for p in &b.paces {
            known("pace", pace_id(p));
        }
    }

    // What each file refers to. A row one side removed while the other came
    // to refer to it was changed by that other side: its removal is asked.
    // "Came to refer" is a matter of each referrer: a status one scene wore
    // in the common state and a second scene put on since is newly used,
    // and removing it would take it off that second scene unasked.
    let (refs_m, refs_o) = (references(&m), references(&o));
    let refs_b: Vec<BTreeSet<(Kind, u64, Referrer)>> = base_bundles
        .iter()
        .chain(&before_bundles)
        .map(references)
        .collect();
    let newly_used = |kind: Kind, id: u64, side: Side| -> bool {
        let now = match side {
            Side::Mine => &refs_m,
            Side::Other => &refs_o,
        };
        now.range((kind, id, String::new())..)
            .take_while(|(k, i, _)| (*k, *i) == (kind, id))
            .any(|reference| refs_b.iter().any(|was| !was.contains(reference)))
    };
    let newly_used_key = |kind: Kind, key: &str, side: Side| -> bool {
        ids.known(kind, key)
            .is_some_and(|id| newly_used(kind, id, side))
    };

    // What a reference reads as, for a conflict's two sides.
    let mut names: BTreeMap<(Kind, u64), String> = BTreeMap::new();
    for bundle in std::iter::once(&o).chain(bases.iter().copied()).chain([&m]) {
        for s in &bundle.statuses {
            names.insert((Kind::Status, s.file_id), s.name.clone());
        }
        for t in &bundle.note_templates {
            names.insert((Kind::Template, t.file_id), t.name.clone());
        }
        for a in &bundle.assets {
            names.insert((Kind::Asset, a.file_id), a.file_name.clone());
        }
        for it in bundle.binders.iter().flat_map(|bb| &bb.items) {
            names.insert((Kind::Item, it.item.file_id), it.item.title.clone());
        }
    }
    let show = |field: &str, value: &Value| -> String {
        let kind = match field.rsplit('.').next().unwrap_or(field) {
            "status_id" => Kind::Status,
            "cover_id" => Kind::Asset,
            "note_template" => Kind::Template,
            "creates_in" | "target_item" | "book_item" => Kind::Item,
            _ => return plain(value),
        };
        value
            .as_u64()
            .and_then(|id| names.get(&(kind, id)).cloned())
            .unwrap_or_default()
    };

    // ── The project's own settings ──────────────────────────────────────────
    let settings = At {
        key: "settings",
        kind: RowKind::Settings,
        title: "",
    };
    let mut out = m.clone();
    out.manifest.work = merge_struct(
        &mut cx,
        &settings,
        "settings",
        &sp(&show, &rule_work),
        &each(&bases, |b| &b.manifest.work),
        &m.manifest.work,
        &o.manifest.work,
    );
    // What is written is written by this build, in its own format: a file
    // never claims a version whose content it does not have.
    out.manifest.format_version = skrib_format::FORMAT_VERSION;
    out.manifest.format_min_read_version = None;
    out.manifest
        .legacy_resource_dirs
        .extend(o.manifest.legacy_resource_dirs.iter().copied());
    out.manifest.kind = Default::default();
    out.manifest.backup_of = None;
    out.manifest.backup_created_at = None;

    // ── The lists nothing hangs under ───────────────────────────────────────
    out.tags = merge_rows(
        &mut cx,
        &Rows {
            kind: RowKind::Tag,
            prefix: "tag",
            id: &|t| ids.key(Kind::Tag, t.file_id),
            title: &|t| t.name.clone(),
            spec: sp(&show, &usual),
            on: None,
            also_changed: &|id, side| newly_used_key(Kind::Tag, id, side),
            ordered: true,
        },
        &each(&bases, |b| b.tags.as_slice()),
        &m.tags,
        &o.tags,
    );
    out.statuses = merge_rows(
        &mut cx,
        &Rows {
            kind: RowKind::Status,
            prefix: "status",
            id: &|s| ids.key(Kind::Status, s.file_id),
            title: &|s| s.name.clone(),
            spec: sp(&show, &usual),
            on: None,
            also_changed: &|id, side| newly_used_key(Kind::Status, id, side),
            ordered: true,
        },
        &each(&bases, |b| b.statuses.as_slice()),
        &m.statuses,
        &o.statuses,
    );
    out.dict_words = merge_rows(
        &mut cx,
        &Rows {
            kind: RowKind::Word,
            prefix: "word",
            id: &word_id,
            title: &|d| d.word.clone(),
            spec: sp(&show, &usual),
            on: None,
            also_changed: &nothing_else,
            ordered: false,
        },
        &each(&bases, |b| b.dict_words.as_slice()),
        &m.dict_words,
        &o.dict_words,
    );
    out.text_replacement_rules = merge_rows(
        &mut cx,
        &Rows {
            kind: RowKind::Rule,
            prefix: "rule",
            // One trigger as the replacement engine tells rules apart for the
            // project's languages (`ids::TriggerFold`, which `ids` keys by too).
            id: &|r| triggers.key(&r.trigger),
            title: &|r| r.trigger.clone(),
            spec: sp(&show, &usual),
            on: None,
            also_changed: &nothing_else,
            ordered: false,
        },
        &each(&bases, |b| b.text_replacement_rules.as_slice()),
        &m.text_replacement_rules,
        &o.text_replacement_rules,
    );
    let body_changed = |id: &str, side: Side| -> bool {
        let Some(n) = ids.known(Kind::Template, id) else {
            return false;
        };
        let bundle = match side {
            Side::Mine => &m,
            Side::Other => &o,
        };
        newly_used(Kind::Template, n, side)
            || bases
                .iter()
                .any(|b| b.note_template_bodies.get(&n) != bundle.note_template_bodies.get(&n))
    };
    out.note_templates = merge_rows(
        &mut cx,
        &Rows {
            kind: RowKind::Template,
            prefix: "template",
            id: &|t| ids.key(Kind::Template, t.file_id),
            title: &|t| t.name.clone(),
            spec: sp(&show, &rule_path),
            on: None,
            also_changed: &body_changed,
            ordered: true,
        },
        &each(&bases, |b| b.note_templates.as_slice()),
        &m.note_templates,
        &o.note_templates,
    );
    out.note_template_bodies.clear();
    for t in &mut out.note_templates {
        let id = t.file_id;
        let key = format!("template/{}", ids.key(Kind::Template, id));
        let at = At {
            key: &key,
            kind: RowKind::Template,
            title: &t.name,
        };
        let body = match (
            m.note_template_bodies.get(&id),
            o.note_template_bodies.get(&id),
        ) {
            (Some(mine), Some(other)) => scalar(
                &mut cx,
                &at,
                &format!("{key}/body"),
                "body",
                ConflictKind::Scalar,
                agreed(bases.iter().map(|b| b.note_template_bodies.get(&id))).flatten(),
                mine,
                other,
                &|text| short(text),
            ),
            (Some(one), None) | (None, Some(one)) => one.clone(),
            (None, None) => String::new(),
        };
        out.note_template_bodies.insert(id, body);
        t.path = skrib_format::slug::note_template_relpath(t.uid, &t.name);
    }
    out.assets = merge_rows(
        &mut cx,
        &Rows {
            kind: RowKind::Asset,
            prefix: "asset",
            id: &|a| a.content_hash.clone(),
            title: &|a| a.file_name.clone(),
            spec: sp(&show, &rule_path),
            on: None,
            also_changed: &|id, side| newly_used_key(Kind::Asset, id, side),
            ordered: false,
        },
        &each(&bases, |b| b.assets.as_slice()),
        &m.assets,
        &o.assets,
    );
    for (hash, blob) in &o.asset_blobs {
        out.asset_blobs
            .entry(hash.clone())
            .or_insert_with(|| blob.clone());
    }
    out.resources = merge_rows(
        &mut cx,
        &Rows {
            kind: RowKind::Resource,
            prefix: "resource",
            id: &|r| ids.key(Kind::Resource, r.file_id),
            title: &|r| {
                if r.title.is_empty() {
                    r.file_name.clone()
                } else {
                    r.title.clone()
                }
            },
            spec: sp(&show, &rule_resource),
            on: None,
            also_changed: &|id, side| {
                let Some(n) = ids.known(Kind::Resource, id) else {
                    return false;
                };
                let hash = |bundle: &WorkBundle| {
                    bundle
                        .resources
                        .iter()
                        .find(|r| r.file_id == n)
                        .map(|r| r.content_hash.clone())
                };
                let bundle = match side {
                    Side::Mine => &m,
                    Side::Other => &o,
                };
                newly_used(Kind::Resource, n, side) || bases.iter().any(|b| hash(b) != hash(bundle))
            },
            ordered: false,
        },
        &each(&bases, |b| b.resources.as_slice()),
        &m.resources,
        &o.resources,
    );
    out.resource_blobs.clear();
    for r in &mut out.resources {
        let id = r.file_id;
        let find = |bundle: &WorkBundle| bundle.resources.iter().find(|x| x.file_id == id).cloned();
        let (mine, other) = (find(&m), find(&o));
        let base = agreed(bases.iter().map(|b| find(b))).flatten();
        let from = match (&mine, &other) {
            (Some(mine), Some(other)) => {
                let key = format!("resource/{}", ids.key(Kind::Resource, id));
                let title = if r.title.is_empty() {
                    r.file_name.clone()
                } else {
                    r.title.clone()
                };
                let at = At {
                    key: &key,
                    kind: RowKind::Resource,
                    title: &title,
                };
                let bytes = |x: &skrib_format::ResourceFile| {
                    (
                        x.content_hash.clone(),
                        x.location.clone(),
                        x.file_name.clone(),
                    )
                };
                let taken = scalar(
                    &mut cx,
                    &at,
                    &format!("{key}/bytes"),
                    &r.file_name,
                    ConflictKind::Bytes,
                    base.as_ref().map(bytes).as_ref(),
                    &bytes(mine),
                    &bytes(other),
                    &|v| v.2.clone(),
                );
                if taken == bytes(mine) {
                    Side::Mine
                } else {
                    Side::Other
                }
            }
            (None, Some(_)) => Side::Other,
            _ => Side::Mine,
        };
        let (source, bundle) = match from {
            Side::Mine => (mine, &m),
            Side::Other => (other, &o),
        };
        if let Some(source) = source {
            r.content_hash = source.content_hash;
            r.byte_size = source.byte_size;
            r.width = source.width;
            r.height = source.height;
            r.mime_type = source.mime_type;
            r.file_name = source.file_name;
            if let Some(blob) = bundle
                .resource_blobs
                .get(&source.uid.hyphenated().to_string())
            {
                out.resource_blobs
                    .insert(r.uid.hyphenated().to_string(), blob.clone());
            }
        }
        r.path = match r.kind {
            ResourceKind::StoredFile => skrib_format::slug::resource_relpath(r.uid, &r.file_name),
            ResourceKind::LinkedFile | ResourceKind::WebLink => String::new(),
        };
    }

    // One count a day, and the days whose row lacks words (`lineage::ShortDay`).
    //
    // A day named short in neither file holds, in each, every word written on it in
    // every state behind that file: a save adds to it, and a merge either keeps that
    // true or names the day. So a day neither names is counted exactly:
    // - from the common state's figure, when the records prove one latest common state
    //   (`Base::only_common`): this project's figure plus the copy's less the common
    //   state's, read off its snapshot or off a part (`with_words_of`: exact when the
    //   two changed different words);
    // - with no figure at all, when one of the two rows is still the very record a
    //   common state holds, or both are one record: only the other changed the day, or
    //   neither did.
    // Any other day keeps this project's row, is said (`Notice::DayKeptMine`) and is
    // named short. A figure is exact, or this project's row and said.
    //
    // All of that is read off rows showing what was written on their day. A build that
    // keeps no baselines saves them without what tells it: they are given it back first
    // (`crate::bare_rows`), and a day it cannot be given back to is one that cannot be
    // counted.
    //
    // A side that holds a day twice says what its row written last says, the row the
    // window reads that day from.
    let mut short_days: BTreeSet<lineage::ShortDay> = BTreeSet::new();
    out.progress_snapshots =
        {
            // What a day's row says: its totals, and the counting rule and
            // baseline they are measured by. Two rows with the same totals counted
            // by two rules are not the same day's writing.
            type Said = (
                i64,
                Option<i64>,
                Vec<u64>,
                Vec<i64>,
                i64,
                Option<i64>,
                Vec<i64>,
            );
            let said = |x: &ProgressSnapshotFile| -> Said {
                (
                    x.total_word_count,
                    x.total_char_count,
                    x.book_item_ids.clone(),
                    x.book_word_counts.clone(),
                    x.counting_rule,
                    x.baseline_word_count,
                    x.baseline_book_word_counts.clone(),
                )
            };
            // Whether two rows of a day are one record, untouched since: they say the same,
            // were written at the same instant and joined from the same states. Two files
            // can each count the same figures; they do not record them at one instant.
            let one_record = |a: &ProgressSnapshotFile, b: &ProgressSnapshotFile| {
                said(a) == said(b)
                    && a.joined == b.joined
                    && instant(&a.updated_at).is_some()
                    && instant(&a.updated_at) == instant(&b.updated_at)
                    && instant(&a.created_at) == instant(&b.created_at)
            };
            // The rows as the files hold them.
            let (mine_found, theirs_found) = (
                days_of(&m.progress_snapshots),
                days_of(&o.progress_snapshots),
            );
            let bases_days: Vec<Days<'_>> = base_bundles
                .iter()
                .chain(&before_bundles)
                .map(|b| days_of(&b.progress_snapshots))
                .collect();
            // The rows of the state a common moment names: a snapshot's, or those of the
            // file that is still in it.
            let rows_of = |state: &lineage::Ancestor| {
                let base = found
                    .snapshot
                    .iter()
                    .chain(&found.also)
                    .chain(&found.before)
                    .position(|b| b.state.fp == state.fp);
                match base {
                    Some(n) => bases_days.get(n),
                    None if state.fp == mine_state => Some(&mine_found),
                    None if state.fp == other_state => Some(&theirs_found),
                    None => None,
                }
            };
            let rules_agree = bare_rows::rules_agree(&m) && bare_rows::rules_agree(&o);
            let read = |side: usize| {
                let since = &found.since[side];
                let (own, other) = match side {
                    0 => (&mine_found, &theirs_found),
                    _ => (&theirs_found, &mine_found),
                };
                counted(
                    own,
                    &Against {
                        other,
                        since,
                        common: since.common.as_ref().and_then(rows_of),
                        rules_agree,
                        taken: side == 1,
                    },
                )
            };
            let (mut mine_read, mut theirs_read) = (read(0), read(1));
            bare_rows::agree(
                [&mine_found, &theirs_found],
                [&mut mine_read, &mut theirs_read],
                &found.since,
            );
            let (mine_days, theirs_days) = (mine_read.days(), theirs_read.days());
            let unknown =
                |day: &str| mine_read.unknown.contains(day) || theirs_read.unknown.contains(day);
            // The rows of the one latest common state, when they are at hand: its snapshot,
            // or this project's own when it is still in that state.
            let only_common = found.only_common();
            let common_days = only_common.and_then(|only| {
                let is_base = found.snapshot.as_ref().is_some_and(|b| {
                    b.state.fp == only.fp && b.state.generation == only.generation
                });
                if is_base {
                    bases_days.first()
                } else {
                    (only.fp == mine_state).then_some(&mine_found)
                }
            });
            // Otherwise what a part of either row says of it. Two parts naming the state
            // that differ say nothing that can be trusted.
            let common_part = |mine: &ProgressSnapshotFile, theirs: &ProgressSnapshotFile| {
                #[cfg(test)]
                if PARTS_IGNORED.get() {
                    return None;
                }
                let only = only_common?;
                let mut parts = parts_of(mine)
                    .iter()
                    .chain(parts_of(theirs))
                    .filter(|p| p.state == only.fp);
                let first = parts.next()?;
                let day = lineage::day_key(&mine.day);
                (parts.all(|p| p == first) && !contradicted(first, &day, &mine_days, &theirs_days))
                    .then(|| first.clone())
            };
            // The copy holds nothing of a writer's this project has not been through: its
            // present state is one this project absorbed (its own line, or the head a
            // merge on it took in), or was made by bringing together two such states
            // (`lineage::only_merged_since`).
            let copy_adds_nothing =
                lineage::only_merged_since(inputs.mine, &mine_state, inputs.other, &other_state);
            let records = [inputs.mine, inputs.other].map(|b| b.lineage.record.as_ref());
            let mut likely: BTreeMap<&str, (u8, u64)> = BTreeMap::new();
            for record in records.into_iter().flatten() {
                for (state, l) in record.likely_partings() {
                    let slot = likely.entry(state).or_insert(l);
                    *slot = (*slot).max(l);
                }
            }
            // The states whose words of a day each file's row lacks.
            let lacks = |file: usize, day: &str| {
                records[file].map_or_else(BTreeSet::new, |record| record.short_of(day))
            };
            short_days.extend(records[0].iter().flat_map(|record| &record.short_days).map(
                |short| lineage::ShortDay {
                    day: lineage::day_key(&short.day),
                    ..short.clone()
                },
            ));
            let name_short = |days: &mut BTreeSet<lineage::ShortDay>, day: &str, states| {
                let states: BTreeSet<&str> = states;
                days.extend(states.into_iter().map(|state| lineage::ShortDay {
                    day: day.to_string(),
                    state: state.to_string(),
                }));
            };

            // Each day's row, and whether it is the copy's.
            let mut days: BTreeMap<String, (ProgressSnapshotFile, Side)> = theirs_days
                .iter()
                .map(|(day, row)| (day.clone(), ((*row).clone(), Side::Other)))
                .collect();
            for (day, theirs) in &theirs_days {
                if mine_days.contains_key(day) || copy_adds_nothing {
                    continue;
                }
                // A day only the copy counted is the copy's, words it lacks and all, and
                // those a build that keeps no baselines may have left out of it.
                let mut theirs_lacks = lacks(1, day);
                if unknown(day) {
                    theirs_lacks.insert(&other_state);
                }
                if !theirs_lacks.is_subset(&lacks(0, day)) {
                    name_short(&mut short_days, day, theirs_lacks);
                    cx.notice(Notice::DayShortInCopy {
                        day: theirs.day.clone(),
                    });
                }
            }
            for (day, s) in mine_days.iter().map(|(day, s)| (day, *s)) {
                let mine_lacks = lacks(0, day);
                let mut theirs_lacks = lacks(1, day);
                if copy_adds_nothing {
                    // What it lacks, this project was through. But a file holding the very
                    // same content can come from states this project never named: taken in
                    // with it, they are not in this row either.
                    theirs_lacks.retain(|state| {
                        mine_state == other_state
                            && records[0].is_none_or(|record| record.generation_of(state).is_none())
                    });
                }
                // Words of the day the copy's row lacks, that this project was not told of.
                let copy_is_short = !theirs_lacks.is_subset(&mine_lacks);
                let theirs = theirs_days.get(day).copied();
                let in_common = |row: &ProgressSnapshotFile| {
                    bases_days
                        .iter()
                        .chain(common_days)
                        .any(|b| b.get(day).is_some_and(|r| one_record(r, row)))
                };
                let whole = mine_lacks.is_empty() && !copy_is_short && !unknown(day);
                // The row this project keeps when nothing is left out by keeping it.
                let nothing_to_add = !copy_is_short
                    && theirs.is_none_or(|theirs| {
                        copy_adds_nothing
                            || (one_record(s, theirs) && !theirs_read.unknown.contains(day))
                            || (in_common(theirs) && !unknown(day))
                    });
                let merged = match theirs {
                    // As it was found, not given back anything: the record of a merge that
                    // takes nothing in names none, and a row changed by it would be one no
                    // later merge could know of.
                    _ if copy_adds_nothing && nothing_to_add => {
                        Some((mine_found[day].clone(), Side::Mine))
                    }
                    _ if nothing_to_add => Some((s.clone(), Side::Mine)),
                    Some(theirs) if whole && in_common(s) => Some((theirs.clone(), Side::Other)),
                    Some(theirs) if whole => {
                        let joined = match common_days {
                            Some(common) => {
                                with_words_of(s, &mine_days, &theirs_days, Common::Snapshot(common))
                            }
                            None => {
                                let joined = common_part(s, theirs).and_then(|part| {
                                    with_words_of(s, &mine_days, &theirs_days, Common::Part(&part))
                                });
                                #[cfg(test)]
                                if joined.is_some() {
                                    JOINED_FROM_PARTS.set(JOINED_FROM_PARTS.get() + 1);
                                }
                                joined
                            }
                        };
                        let joined = joined.map(|mut row| {
                            // The day keeps this project's count, and what it was joined from.
                            row.joined = parts_of_join(
                                day,
                                (&mine_state, &mine_found),
                                (&other_state, &theirs_found),
                                only_common
                                    .zip(common_days)
                                    .map(|(only, days)| (only.fp.as_str(), days)),
                                [s, theirs],
                                &likely,
                            );
                            (row, Side::Mine)
                        });
                        // Rows whose lists do not line up cannot be joined, and one that
                        // says what the common state's did was not counted again.
                        joined.or_else(|| {
                            let was = said(common_days?.get(day)?);
                            if said(theirs) == was {
                                Some((s.clone(), Side::Mine))
                            } else if said(s) == was {
                                Some((theirs.clone(), Side::Other))
                            } else {
                                None
                            }
                        })
                    }
                    _ => None,
                };
                let row = merged.unwrap_or_else(|| {
                    // Equal rows say it too: two writers can each have counted the same
                    // number of different words.
                    cx.notice(Notice::DayKeptMine { day: s.day.clone() });
                    name_short(&mut short_days, day, theirs_lacks);
                    name_short(&mut short_days, day, BTreeSet::from([other_state.as_str()]));
                    (s.clone(), Side::Mine)
                });
                days.insert(day.clone(), row);
            }
            // Each shows in this history what it showed in its own.
            let merged: Days<'_> = days.iter().map(|(d, (row, _))| (d.clone(), row)).collect();
            days.iter()
                .map(|(day, (row, side))| {
                    let from = match side {
                        Side::Mine => &mine_days,
                        Side::Other => &theirs_days,
                    };
                    kept_as_shown(day, row, from, &merged).unwrap_or_else(|| row.clone())
                })
                .collect()
        };

    // ── Binders and items: which exist ──────────────────────────────────────
    let (fm, fo) = (flatten(&m), flatten(&o));
    let fbs: Vec<BTreeMap<u64, Flat<'_>>> = bases.iter().map(|b| flatten(b)).collect();
    let item_uid = |id: u64| ids.uid(Kind::Item, id);
    let prose_of = |flat: &Flat<'_>| -> BTreeMap<u64, String> {
        flat.it
            .item
            .prose_refs
            .iter()
            .map(|pr| {
                (
                    pr.file_id,
                    flat.it.prose.get(&pr.file_id).cloned().unwrap_or_default(),
                )
            })
            .collect()
    };
    let item_spec = sp(&show, &rule_item);
    // Whether `side` changed the item `id` since the common state: a field,
    // a title, a text, a comment, or something new put under it.
    let changed_since = |fbs: &[BTreeMap<u64, Flat<'_>>], id: u64, side: Side| -> bool {
        if fbs.is_empty() {
            return true;
        }
        let now = match side {
            Side::Mine => &fm,
            Side::Other => &fo,
        };
        let Some(is) = now.get(&id) else {
            return true;
        };
        if newly_used(Kind::Item, id, side) {
            return true;
        }
        fbs.iter().any(|fb| {
            let Some(was) = fb.get(&id) else {
                return true;
            };
            differs(&item_spec, &was.it.item, &is.it.item)
                // Taken out of the trash, or put somewhere else. Put in the
                // trash is no change that keeps a row the other side removed:
                // both wanted it gone.
                || (is.it.item.activated && !was.it.item.activated)
                || (was.binder, was.parent) != (is.binder, is.parent)
                || was.it.item.inline_contents.len() != is.it.item.inline_contents.len()
                || was
                    .it
                    .item
                    .inline_contents
                    .iter()
                    .zip(&is.it.item.inline_contents)
                    .any(|(a, b)| (a.file_id, &a.text) != (b.file_id, &b.text))
                || prose_of(was) != prose_of(is)
                || was.it.comments != is.it.comments
                || was.it.footnotes != is.it.footnotes
                || is.under.iter().any(|child| !fb.contains_key(child))
        })
    };
    let item_changed = |id: u64, side: Side| changed_since(&fbs, id, side);
    // The earlier states both files were in, when what they last had in common is
    // known by name only. What was done between the two is unknown: a row one side
    // removed goes by itself only from the other's trash, as one of these states held
    // it. One still in the book may have been put back there since: it is asked about.
    let earlier: Vec<BTreeMap<u64, Flat<'_>>> = before_bundles.iter().map(flatten).collect();
    let mut keep: BTreeSet<u64> = BTreeSet::new();
    // The items some answer keeps. What is asked about other rows is asked
    // over these, so that the questions do not depend on the answers.
    let mut may_stay: BTreeSet<u64> = BTreeSet::new();
    let all_items: Vec<u64> = fm
        .keys()
        .chain(fo.keys().filter(|id| !fm.contains_key(id)))
        .copied()
        .collect();
    for id in &all_items {
        let (mine, other) = (fm.get(id), fo.get(id));
        let side = match (mine, other) {
            (Some(_), Some(_)) => {
                keep.insert(*id);
                may_stay.insert(*id);
                continue;
            }
            (Some(_), None) => Side::Mine,
            _ => Side::Other,
        };
        let Some(flat) = mine.or(other) else {
            continue;
        };
        let key = format!("item/{}", item_uid(*id).hyphenated());
        let at = At {
            key: &key,
            kind: RowKind::Item,
            title: &flat.it.item.title,
        };
        // Nowhere in what the two had in common: added. In all of it and
        // unchanged: removed by the other side. Else the writer is asked.
        let known = fbs.iter().filter(|fb| fb.contains_key(id)).count();
        let known_before = earlier.iter().any(|fb| fb.contains_key(id));
        // A row in the trash whose text one file rewrote since does not go by itself.
        // Nor does one with a text nothing says the state of: reading as an earlier state
        // had it proves nothing, both may have rewritten it and one put it back.
        let rewritten = flat.it.item.prose_refs.iter().any(|pr| {
            let Some(kind) = skrib_format::prose_kind(&pr.role) else {
                return false;
            };
            let text = flat.it.prose.get(&pr.file_id).map_or("", String::as_str);
            match found.texts.get(&(item_uid(*id), kind.to_string())) {
                Some(was) => text != was.text,
                None => !text.trim().is_empty(),
            }
        });
        let left_in_the_trash = known_before
            && !flat.it.item.activated
            && !rewritten
            && earlier
                .chunks(1)
                .any(|fb| fb[0].contains_key(id) && !changed_since(fb, *id, side));
        if known == 0 && !known_before {
            cx.changed(&at, side);
            keep.insert(*id);
            may_stay.insert(*id);
        } else if left_in_the_trash || (known > 0 && known == fbs.len() && !item_changed(*id, side))
        {
            cx.changed(&at, side.opposite());
        } else {
            may_stay.insert(*id);
            let stay = match side {
                Side::Mine => Choice::Mine,
                Side::Other => Choice::Other,
            };
            let title = item_named(&flat.it.item.title, flat.it.item.uid);
            let chosen = cx.conflict(
                &at,
                Conflict {
                    key: format!("{key}/removed"),
                    kind: ConflictKind::RemovedVsChanged,
                    what: title.clone(),
                    mine: if side == Side::Mine {
                        title.clone()
                    } else {
                        String::new()
                    },
                    other: if side == Side::Other {
                        title.clone()
                    } else {
                        String::new()
                    },
                    base: title,
                    default: Some(stay),
                    allowed: vec![Choice::Mine, Choice::Other],
                    chosen: None,
                },
            );
            if chosen == Some(stay) {
                keep.insert(*id);
            }
        }
    }

    // A binder one side removed goes, unless the other changed it or an item
    // that stays will stand in it: one the removing side does not have, or
    // one the other side put in it since. An item the removing side moved
    // out of the binder before removing it goes where that side put it.
    let holds_kept = |binder: u64, side: Side| -> bool {
        let (flat, across) = match side {
            Side::Mine => (&fm, &fo),
            Side::Other => (&fo, &fm),
        };
        flat.iter().any(|(id, f)| {
            f.binder == binder
                && may_stay.contains(id)
                && (!across.contains_key(id)
                    || fbs
                        .iter()
                        .any(|fb| fb.get(id).map(|was| was.binder) != Some(binder)))
        })
    };
    // Whether no earlier state both files were in has the binder as `side` has it now,
    // when what they last had in common is known by name only: its own fields, and the
    // order of the items still in it. Being put in the trash is no change that keeps it,
    // and an item that came or went is asked about by itself.
    let but_in_the_trash = |field: &str| match field {
        "activated" => Rule::Skip,
        _ => rule_path(field),
    };
    let binder_spec = sp(&show, &but_in_the_trash);
    let changed_since_before = |id: u64, side: Side| -> bool {
        let find = |b: &WorkBundle| {
            b.binders
                .iter()
                .find(|bb| bb.binder.file_id == id)
                .map(|bb| {
                    let items: Vec<u64> = bb.items.iter().map(|it| it.item.file_id).collect();
                    (bb.binder.clone(), items)
                })
        };
        let now = find(match side {
            Side::Mine => &m,
            Side::Other => &o,
        });
        let as_now = |was: &WorkBundle| match (find(was), &now) {
            (Some((was, had)), Some((now, has))) => {
                let still = had.iter().filter(|item| has.contains(item));
                let since_then = has.iter().filter(|item| had.contains(item));
                still.eq(since_then) && !differs(&binder_spec, &was, now)
            }
            _ => false,
        };
        !before_bundles.is_empty() && !before_bundles.iter().any(as_now)
    };
    let binder_files = |bundle: &WorkBundle| -> Vec<skrib_format::BinderFile> {
        bundle.binders.iter().map(|bb| bb.binder.clone()).collect()
    };
    let mut merged_binders = merge_rows(
        &mut cx,
        &Rows {
            kind: RowKind::Binder,
            prefix: "binder",
            id: &|bf: &skrib_format::BinderFile| ids.key(Kind::Binder, bf.file_id),
            title: &|bf: &skrib_format::BinderFile| bf.name.clone(),
            spec: sp(&show, &rule_path),
            on: None,
            also_changed: &|id, side| {
                ids.known(Kind::Binder, id).is_some_and(|binder| {
                    holds_kept(binder, side) || changed_since_before(binder, side)
                })
            },
            ordered: true,
        },
        &bases
            .iter()
            .map(|b| binder_files(b))
            .collect::<Vec<_>>()
            .iter()
            .map(Vec::as_slice)
            .collect::<Vec<_>>(),
        &binder_files(&m),
        &binder_files(&o),
    );
    // Every binder answered away while the answers keep items: an item with
    // no binder at all to stand in would have no place in the project and
    // be lost. The binder the first of them stands in stays, with them. (With
    // any binder left, an item whose binder went stands at its top, and the
    // writer is told: `OrderNotice::NoBinder`.)
    let no_binder_left = merged_binders.is_empty();
    for id in keep.iter().filter(|_| no_binder_left) {
        let homes: Vec<u64> = [fm.get(id), fo.get(id)]
            .into_iter()
            .flatten()
            .map(|f| f.binder)
            .collect();
        if homes
            .iter()
            .any(|b| merged_binders.iter().any(|bf| bf.file_id == *b))
        {
            continue;
        }
        let Some(home) = homes.first() else {
            continue;
        };
        if let Some(bf) = m
            .binders
            .iter()
            .chain(&o.binders)
            .find(|bb| bb.binder.file_id == *home)
            .map(|bb| bb.binder.clone())
        {
            merged_binders.push(bf);
        }
    }

    // ── Each item that stays ────────────────────────────────────────────────
    let mut items: BTreeMap<u64, BundledItem> = BTreeMap::new();
    // The footnotes whose reference the merged text does not hold: kept,
    // with those no text cites.
    let mut detached_footnotes: Vec<FootnoteFile> = Vec::new();
    // The highest number a footnote label has in either file: a label made
    // here is one neither has.
    let mut labels: BTreeSet<String> = [&m, &o]
        .into_iter()
        .flat_map(|b| {
            b.binders
                .iter()
                .flat_map(|bb| &bb.items)
                .flat_map(|it| it.footnotes.values().flatten())
                .chain(&b.orphan_footnotes)
        })
        .map(|f| f.label.clone())
        .collect();
    let mut highest_label: u64 = labels.iter().map(|l| label_number(l)).max().unwrap_or(0);
    // The moments of the saves each file's own line made after the common
    // states (`lineage::Record::moments_after`): what tells a version a file
    // held since the two parted from one it held before. `None` when a file
    // has no record that holds them all. One pair for the common states the
    // snapshot base is made of, one for the newest common state, which a
    // text's base from the histories is the version at.
    let moments_after = |b: &WorkBundle, state: &str, commons: &[&lineage::Ancestor]| {
        if commons.is_empty() {
            return None;
        }
        let record = b.lineage.record.as_ref()?.effective(state);
        let mut sets = commons.iter().map(|c| {
            record
                .moments_after(c)
                .into_iter()
                .map(str::to_string)
                .collect::<BTreeSet<String>>()
        });
        let first = sets.next()?;
        Some(sets.fold(first, |all, set| all.intersection(&set).cloned().collect()))
    };
    let snapshot_states: Vec<&lineage::Ancestor> = found
        .snapshot
        .iter()
        .chain(&found.also)
        .map(|s| &s.state)
        .collect();
    let fork_states: Vec<&lineage::Ancestor> = found.newest_common.iter().collect();
    let after_common_state = (
        moments_after(inputs.mine, &mine_state, &snapshot_states),
        moments_after(inputs.other, &other_state, &snapshot_states),
    );
    let after_fork = (
        moments_after(inputs.mine, &mine_state, &fork_states),
        moments_after(inputs.other, &other_state, &fork_states),
    );
    let mut texts: BTreeMap<String, TextVersions> = BTreeMap::new();
    let mut left_out: Vec<LeftOut> = Vec::new();
    let (mut comments_moved, mut comments_orphaned) = (0u64, 0u64);
    for id in all_items.iter().filter(|id| keep.contains(id)) {
        let (mine, other) = (fm.get(id), fo.get(id));
        let was: Vec<&Flat<'_>> = fbs.iter().filter_map(|fb| fb.get(id)).collect();
        let uid = item_uid(*id);
        let key = format!("item/{}", uid.hyphenated());
        let (Some(mine), Some(other)) = (mine, other) else {
            if let Some(one) = mine.or(other) {
                items.insert(*id, one.it.clone());
            }
            continue;
        };
        let title = item_named(&mine.it.item.title, uid);
        let subject = title.clone();
        let at = At {
            key: &key,
            kind: RowKind::Item,
            title: &title,
        };
        let mut item: BinderItemFile = merge_struct(
            &mut cx,
            &at,
            &key,
            &item_spec,
            &was.iter().map(|f| &f.it.item).collect::<Vec<_>>(),
            &mine.it.item,
            &other.it.item,
        );
        let content_key = |c: u64| ids.key(Kind::Content, c);
        item.inline_contents = merge_rows(
            &mut cx,
            &Rows::<InlineContent> {
                kind: RowKind::Item,
                prefix: &format!("{key}/title"),
                id: &|c| content_key(c.file_id),
                title: &|c| c.text.clone(),
                spec: Spec {
                    rule: &|field| {
                        if field == "role" {
                            Rule::Skip
                        } else {
                            usual(field)
                        }
                    },
                    show: &show,
                },
                on: Some(at),
                also_changed: &nothing_else,
                ordered: false,
            },
            &was.iter()
                .map(|f| f.it.item.inline_contents.as_slice())
                .collect::<Vec<_>>(),
            &mine.it.item.inline_contents,
            &other.it.item.inline_contents,
        );
        let (mine_prose, other_prose) = (prose_of(mine), prose_of(other));
        let base_prose: Vec<BTreeMap<u64, String>> = was.iter().map(|f| prose_of(f)).collect();
        item.prose_refs = merge_rows(
            &mut cx,
            &Rows::<ProseRef> {
                kind: RowKind::Item,
                prefix: &format!("{key}/text"),
                id: &|c| content_key(c.file_id),
                title: &|_| title.clone(),
                spec: Spec {
                    rule: &|field| match field {
                        "role" | "path" => Rule::Skip,
                        _ => usual(field),
                    },
                    show: &show,
                },
                on: Some(at),
                also_changed: &|content, side| {
                    let Some(c) = ids.known(Kind::Content, content) else {
                        return false;
                    };
                    let now = match side {
                        Side::Mine => &mine_prose,
                        Side::Other => &other_prose,
                    };
                    base_prose.iter().any(|was| was.get(&c) != now.get(&c))
                },
                ordered: false,
            },
            &was.iter()
                .map(|f| f.it.item.prose_refs.as_slice())
                .collect::<Vec<_>>(),
            &mine.it.item.prose_refs,
            &other.it.item.prose_refs,
        );

        let mut merged = BundledItem {
            item,
            prose: BTreeMap::new(),
            comments: BTreeMap::new(),
            footnotes: BTreeMap::new(),
        };
        for pr in merged.item.prose_refs.clone() {
            let c = pr.file_id;
            let kind = skrib_format::prose_kind(&pr.role).unwrap_or("text");
            let text_key = format!(
                "text/{}/{}",
                uid.hyphenated(),
                content_key(c).rsplit(':').next().unwrap_or(kind)
            );
            let text_at = At {
                key: &text_key,
                kind: RowKind::Text,
                title: &title,
            };
            let footnotes_in = |f: &Flat<'_>| f.it.footnotes.get(&c).cloned().unwrap_or_default();
            let (mut mine_notes, mut other_notes) = (footnotes_in(mine), footnotes_in(other));
            let base_notes: Vec<Vec<FootnoteFile>> = was.iter().map(|f| footnotes_in(f)).collect();
            let (mut mt, mut ot) = (mine_prose.get(&c).cloned(), other_prose.get(&c).cloned());
            // Two footnotes under one label, one in each file: a text can
            // name only one of them. The one made later takes a label
            // neither file has, in its text and on its row, before anything
            // is compared.
            for index in 0..other_notes.len() {
                let label = other_notes[index].label.clone();
                let theirs = footnote_id(&other_notes[index]);
                // The same footnote under another label on one side was
                // given that label there: a change like any other.
                if mine_notes.iter().any(|f| footnote_id(f) == theirs) {
                    continue;
                }
                let Some(ours) = mine_notes.iter().position(|f| {
                    f.label == label
                        && !other_notes
                            .iter()
                            .any(|theirs| footnote_id(theirs) == footnote_id(f))
                }) else {
                    continue;
                };
                // One of the two was removed by the other file, which left
                // this text as it was: that file's text is the merged one,
                // and it names its own footnote alone.
                let left_alone = |text: &Option<String>, notes: &[FootnoteFile], id: &str| {
                    let of = |notes: &[FootnoteFile]| {
                        notes.iter().find(|f| footnote_id(f) == id).cloned()
                    };
                    !was.is_empty()
                        && was.iter().all(|f| {
                            f.it.prose.get(&c) == text.as_ref() && of(&footnotes_in(f)) == of(notes)
                        })
                };
                if left_alone(&ot, &other_notes, &theirs)
                    || left_alone(&mt, &mine_notes, &footnote_id(&mine_notes[ours]))
                {
                    continue;
                }
                let in_common = |id: &str| {
                    !base_notes.is_empty()
                        && base_notes
                            .iter()
                            .all(|notes| notes.iter().any(|f| footnote_id(f) == id))
                };
                let rename_mine = in_common(&theirs) && !in_common(&footnote_id(&mine_notes[ours]));
                let fresh = fresh_label(&mut labels, &mut highest_label);
                let (side, notes, text, at) = if rename_mine {
                    (Side::Mine, &mut mine_notes, &mut mt, ours)
                } else {
                    (Side::Other, &mut other_notes, &mut ot, index)
                };
                notes[at].label = fresh.clone();
                if let Some(text) = text {
                    *text = relabel(text, &label, &fresh);
                }
                let notes_key = format!(
                    "notes/{}/{}",
                    uid.hyphenated(),
                    content_key(c).rsplit(':').next().unwrap_or(kind)
                );
                cx.changed(
                    &At {
                        key: &notes_key,
                        kind: RowKind::Note,
                        title: &title,
                    },
                    side,
                );
                cx.notice(Notice::FootnoteRelabelled {
                    item: subject.clone(),
                });
            }
            let (mt, ot) = (mt.as_ref(), ot.as_ref());
            // The common version: the common state's, an empty text when
            // that state had the item without this text, else the version
            // the two histories show.
            let in_common: Option<Option<String>> = agreed(was.iter().map(|f| {
                if f.it.item.prose_refs.iter().any(|r| r.file_id == c) {
                    f.it.prose.get(&c).cloned()
                } else {
                    Some(String::new())
                }
            }));
            let from_common_state = matches!(in_common, Some(Some(_)));
            let known_base: Option<String> = in_common.flatten().or_else(|| {
                found
                    .texts
                    .get(&(uid, kind.to_string()))
                    .map(|t| t.text.clone())
            });
            // A version one file held after the common one and then left
            // is no news to it: that file wrote it, or took it, and went on.
            // The common version is then that one, and what the file did
            // since, putting the earlier text back included, is its change.
            //
            // "After" is a matter of the file's record, never of where a
            // version of the same words stands in the log: a text can read
            // as the common version at several moments, and one the file
            // held before the two parted is a version both held. Only a
            // version a save of this file's own line recorded after the
            // common state counts, and never one recorded on another line
            // (`HistoryEntry::another_line`).
            let after = if from_common_state {
                &after_common_state
            } else {
                &after_fork
            };
            let known_base = match (&known_base, mt, ot) {
                (Some(base), Some(mt), Some(ot)) if mt != ot => {
                    let left = |log: &skrib_format::history::HistoryLog,
                                after: &Option<BTreeSet<String>>,
                                version: &str| {
                        let Some(after) = after else {
                            return false;
                        };
                        let version = skrib_format::lineage::text_hash(version);
                        log.entries.iter().any(|e| {
                            !e.another_line
                                && e.item_uid == uid
                                && skrib_format::prose_kind(&e.role) == Some(kind)
                                && e.hash == version
                                && after.contains(&e.at)
                        })
                    };
                    if mt == base && left(&inputs.mine.history, &after.0, ot) {
                        Some(ot.clone())
                    } else if ot == base && left(&inputs.other.history, &after.1, mt) {
                        Some(mt.clone())
                    } else {
                        known_base
                    }
                }
                _ => known_base,
            };
            let text = match (mt, ot) {
                (Some(mt), Some(ot)) => {
                    let outcome = merge_text(known_base.as_deref(), mt, ot);
                    let text = match outcome {
                        TextOutcome::Same => mt.clone(),
                        TextOutcome::Take(Side::Mine) => {
                            cx.changed(&text_at, Side::Mine);
                            mt.clone()
                        }
                        TextOutcome::Take(Side::Other) => {
                            cx.changed(&text_at, Side::Other);
                            ot.clone()
                        }
                        TextOutcome::Merged { text } => {
                            cx.changed(&text_at, Side::Mine);
                            cx.changed(&text_at, Side::Other);
                            text
                        }
                        TextOutcome::Conflict { both, .. } => {
                            let chosen = cx.conflict(
                                &text_at,
                                Conflict {
                                    key: text_key.clone(),
                                    kind: ConflictKind::Text,
                                    what: String::new(),
                                    mine: String::new(),
                                    other: String::new(),
                                    base: String::new(),
                                    default: None,
                                    allowed: vec![Choice::Mine, Choice::Other, Choice::Both],
                                    chosen: None,
                                },
                            );
                            let mut leave = |text: &String| {
                                left_out.push(LeftOut {
                                    item_uid: uid,
                                    role: pr.role.clone(),
                                    text: text.clone(),
                                })
                            };
                            match chosen {
                                Some(Choice::Other) => {
                                    leave(mt);
                                    ot.clone()
                                }
                                Some(Choice::Both) => {
                                    cx.notice(Notice::KeptBoth {
                                        item: subject.clone(),
                                    });
                                    both
                                }
                                Some(Choice::Mine) => {
                                    leave(ot);
                                    mt.clone()
                                }
                                // Unanswered: the project's text stands in
                                // the preview, and nothing is written.
                                None => mt.clone(),
                            }
                        }
                    };
                    if mt != ot {
                        texts.insert(
                            text_key.clone(),
                            TextVersions {
                                base: known_base.clone(),
                                mine: Some(mt.clone()),
                                other: Some(ot.clone()),
                                merged: text.clone(),
                            },
                        );
                    }
                    text
                }
                (Some(one), None) | (None, Some(one)) => one.clone(),
                (None, None) => String::new(),
            };

            // Comments and footnotes of this text.
            let notes_key = format!(
                "notes/{}/{}",
                uid.hyphenated(),
                content_key(c).rsplit(':').next().unwrap_or(kind)
            );
            let notes_at = At {
                key: &notes_key,
                kind: RowKind::Note,
                title: &title,
            };
            let none: Vec<CommentFile> = Vec::new();
            let comments_in = |f: &Flat<'_>| f.it.comments.get(&c).cloned().unwrap_or_default();
            let (mc, oc) = (comments_in(mine), comments_in(other));
            let bcs: Vec<Vec<CommentFile>> = was.iter().map(|f| comments_in(f)).collect();
            let mut comments = merge_rows(
                &mut cx,
                &Rows::<CommentFile> {
                    kind: RowKind::Note,
                    prefix: &notes_key,
                    id: &comment_id,
                    title: &|c| short(&c.body),
                    spec: sp(&show, &rule_comment),
                    on: Some(notes_at),
                    also_changed: &|id, side| {
                        let replies = |list: &[CommentFile]| {
                            list.iter()
                                .find(|c| comment_id(c) == id)
                                .map(|c| c.replies.len())
                        };
                        let now = match side {
                            Side::Mine => &mc,
                            Side::Other => &oc,
                        };
                        bcs.is_empty() && replies(&none) != replies(now)
                            || bcs.iter().any(|bc| replies(bc) != replies(now))
                    },
                    ordered: false,
                },
                &bcs.iter().map(Vec::as_slice).collect::<Vec<_>>(),
                &mc,
                &oc,
            );
            let mut plain_text: Option<Option<(String, Vec<usize>)>> = None;
            for comment in &mut comments {
                let id = comment_id(comment);
                let of = |list: &[CommentFile]| list.iter().find(|c| comment_id(c) == id).cloned();
                let (in_mine, in_other, in_base) = (
                    of(&mc),
                    of(&oc),
                    bcs.iter().filter_map(|bc| of(bc)).collect::<Vec<_>>(),
                );
                if let (Some(a), Some(b)) = (&in_mine, &in_other) {
                    comment.replies = merge_rows(
                        &mut cx,
                        &Rows::<CommentReplyFile> {
                            kind: RowKind::Note,
                            prefix: &format!("{notes_key}/{id}/reply"),
                            id: &reply_id,
                            title: &|r| short(&r.body),
                            spec: sp(&show, &usual),
                            on: Some(notes_at),
                            also_changed: &nothing_else,
                            ordered: false,
                        },
                        &in_base
                            .iter()
                            .map(|c| c.replies.as_slice())
                            .collect::<Vec<_>>(),
                        &a.replies,
                        &b.replies,
                    );
                }
                // The merged text is one side's own: the comment is where
                // that side put it, by its stored words and offsets, not
                // where the other side's offsets would put it in a text they
                // were never about.
                let anchor_of = |from: &CommentFile, to: &mut CommentFile| {
                    to.kind = from.kind.clone();
                    to.range_start = from.range_start;
                    to.range_length = from.range_length;
                    to.quote_prefix = from.quote_prefix.clone();
                    to.quote_exact = from.quote_exact.clone();
                    to.quote_exact_truncated = from.quote_exact_truncated;
                    to.quote_suffix = from.quote_suffix.clone();
                    to.block_ordinal_hint = from.block_ordinal_hint;
                    to.orphaned = from.orphaned;
                    to.orphan_reason = from.orphan_reason.clone();
                };
                let was_detached = comment.orphaned;
                if ot == Some(&text)
                    && mt != Some(&text)
                    && let Some(theirs) = &in_other
                {
                    anchor_of(theirs, comment);
                } else if mt == Some(&text)
                    && let Some(ours) = &in_mine
                {
                    anchor_of(ours, comment);
                }
                if comment.orphaned
                    && !was_detached
                    && in_mine.as_ref().is_some_and(|c| !c.orphaned)
                {
                    comments_orphaned += 1;
                    cx.notice(Notice::CommentDetached {
                        item: subject.clone(),
                    });
                }
                // The comment points into the text of the side it was taken
                // from. In any other text (a text merged three ways) it is
                // followed through the edits from that side's text to the
                // merged one (`comment_anchor::Rewrite`), or finds its words
                // again, or is kept detached.
                let points_into = |held: &Option<CommentFile>, source: Option<&String>| {
                    source == Some(&text)
                        && held.as_ref().is_some_and(|h| {
                            (h.range_start, h.range_length, &h.quote_exact)
                                == (
                                    comment.range_start,
                                    comment.range_length,
                                    &comment.quote_exact,
                                )
                        })
                };
                if points_into(&in_mine, mt) || points_into(&in_other, ot) {
                    continue;
                }
                let read = plain_text
                    .get_or_insert_with(|| skrib_format::convert::djot_plain_text(&text).ok());
                let Some((plain, starts)) = read else {
                    continue;
                };
                let stored = StoredAnchor {
                    is_paragraph: comment.kind == CommentAnchorKind::Paragraph,
                    range_start: comment.range_start,
                    range_length: comment.range_length,
                    quote_prefix: &comment.quote_prefix,
                    quote_exact: &comment.quote_exact,
                    quote_exact_truncated: comment.quote_exact_truncated,
                    quote_suffix: &comment.quote_suffix,
                    block_ordinal_hint: comment.block_ordinal_hint,
                    orphaned: comment.orphaned,
                    orphan_reason: &comment.orphan_reason,
                };
                // The side whose text the comment's stored place is in: a side
                // holding this very row, whose text has the comment's words at
                // that place. A row both sides hold is in step with one text at
                // most when one side's text moved under it; neither, and the
                // comment is found by its words.
                let same_place = |held: &Option<CommentFile>| {
                    held.as_ref().is_some_and(|h| {
                        (h.range_start, h.range_length, &h.quote_exact)
                            == (
                                comment.range_start,
                                comment.range_length,
                                &comment.quote_exact,
                            )
                    })
                };
                // A side's row is stale, provably, when it is the common
                // version's row and its text changed before the comment's end:
                // the place it names was counted in the common text, not in
                // this one.
                let base_plain = known_base
                    .as_deref()
                    .and_then(|b| skrib_format::convert::djot_plain_text(b).ok())
                    .map(|(b, _)| b);
                let end = comment.range_start.saturating_add(comment.range_length);
                let head = |text: &str| -> String {
                    text.chars()
                        .take(usize::try_from(end).unwrap_or(usize::MAX))
                        .collect()
                };
                let stale = |held: &CommentFile, side_plain: &str| {
                    let as_in_base = in_base.iter().any(|b| {
                        (b.range_start, b.range_length, &b.quote_exact)
                            == (held.range_start, held.range_length, &held.quote_exact)
                    });
                    as_in_base
                        && base_plain
                            .as_deref()
                            .is_some_and(|b| head(b) != head(side_plain))
                };
                // A side whose text the comment's stored place is in: it holds
                // this very row, the row is not stale, and its text has the
                // comment's words at that place. With the text's own count of
                // how much of the stored context agrees there.
                let holds_it = |held: &Option<CommentFile>, source: Option<&String>| {
                    let held = held.as_ref().filter(|_| same_place(held))?;
                    let (old, starts) = skrib_format::convert::djot_plain_text(source?).ok()?;
                    if stale(held, &old)
                        || !comment_anchor::sits_on_its_quote(&stored, &old, &starts)
                    {
                        return None;
                    }
                    let agreement = comment_anchor::context_agreement(&stored, &old);
                    Some((old, agreement))
                };
                let follow =
                    |old: &str| comment_anchor::Rewrite::new(old, plain, starts).reanchor(&stored);
                let mut verdict = match (holds_it(&in_mine, mt), holds_it(&in_other, ot)) {
                    (Some((a, a_agrees)), Some((b, b_agrees))) => {
                        let (from_a, from_b) = (follow(&a), follow(&b));
                        if from_a.resolution == from_b.resolution || a_agrees > b_agrees {
                            from_a
                        } else if b_agrees > a_agrees {
                            from_b
                        } else {
                            // Two texts that hold it alike lead to two places:
                            // no guess. Kept detached, and the writer is told.
                            let resolution = Resolution::Orphan(CommentOrphanReason::Ambiguous);
                            comment_anchor::Reanchored {
                                changed: comment_anchor::verdict_changes(&resolution, &stored),
                                resolution,
                                quote: None,
                            }
                        }
                    }
                    (Some((old, _)), None) | (None, Some((old, _))) => follow(&old),
                    (None, None) => comment_anchor::reanchor(&stored, plain, starts),
                };
                // A comment on a paragraph is found by its words too: where
                // they are not in the text exactly once, the paragraph it
                // was about is not known, and its stored place would put it
                // on another one. It is kept detached.
                if stored.is_paragraph && !comment.quote_exact.is_empty() {
                    let words = comment_anchor::Anchor {
                        start: comment.range_start as usize,
                        length: comment.range_length as usize,
                        prefix: comment.quote_prefix.clone(),
                        exact: comment.quote_exact.clone(),
                        exact_truncated: comment.quote_exact_truncated,
                        suffix: comment.quote_suffix.clone(),
                        block_ordinal: comment.block_ordinal_hint as usize,
                        block_span: 1,
                    };
                    if let Resolution::Orphan(reason) =
                        comment_anchor::resolve(plain, &words, false, starts)
                    {
                        let resolution = Resolution::Orphan(reason);
                        verdict = comment_anchor::Reanchored {
                            changed: comment_anchor::verdict_changes(&resolution, &stored),
                            resolution,
                            quote: None,
                        };
                    }
                }
                // A quote that no longer says what is at the place is stored
                // anew, even where the place itself did not move.
                if let Some(quote) = verdict.quote.take() {
                    comment.quote_prefix = quote.prefix;
                    comment.quote_exact = quote.exact;
                    comment.quote_exact_truncated = quote.exact_truncated;
                    comment.quote_suffix = quote.suffix;
                    comment.block_ordinal_hint = quote.block_ordinal as u64;
                }
                if !verdict.changed {
                    continue;
                }
                match verdict.resolution {
                    Resolution::Anchored { start, length } => {
                        comment.range_start = start as u64;
                        comment.range_length = length as u64;
                        comment.orphaned = false;
                        comment.orphan_reason = CommentOrphanReason::NotOrphaned;
                        comments_moved += 1;
                    }
                    Resolution::Orphan(reason) => {
                        comment.orphaned = true;
                        comment.orphan_reason = reason;
                        comments_orphaned += 1;
                        cx.notice(Notice::CommentDetached {
                            item: subject.clone(),
                        });
                    }
                }
            }
            let mut footnotes = merge_rows(
                &mut cx,
                &Rows::<FootnoteFile> {
                    kind: RowKind::Note,
                    prefix: &format!("{notes_key}/footnote"),
                    id: &footnote_id,
                    title: &|f| f.label.clone(),
                    spec: sp(&show, &usual),
                    on: Some(notes_at),
                    also_changed: &nothing_else,
                    ordered: false,
                },
                &base_notes.iter().map(Vec::as_slice).collect::<Vec<_>>(),
                &mine_notes,
                &other_notes,
            );
            // The notes go by the text that was kept. A note it cites is
            // there, from whichever file has it, whatever happened to its
            // row. A note it does not cite, when a text of one of the files
            // did, is kept detached and never dropped.
            for (notes, source, side) in [
                (&mine_notes, mt, Side::Mine),
                (&other_notes, ot, Side::Other),
            ] {
                for note in notes {
                    let cited_there = source.is_some_and(|source| cites(source, &note.label));
                    if cited_there
                        && cites(&text, &note.label)
                        && !footnotes.iter().any(|f| f.label == note.label)
                    {
                        cx.changed(&notes_at, side);
                        footnotes.push(note.clone());
                    }
                }
            }
            let cited_by_its_file = |note: &FootnoteFile| {
                let id = footnote_id(note);
                [(&mine_notes, mt), (&other_notes, ot)]
                    .into_iter()
                    .any(|(notes, source)| {
                        notes.iter().any(|f| footnote_id(f) == id)
                            && source.is_some_and(|source| cites(source, &note.label))
                    })
            };
            let (stay, leave): (Vec<FootnoteFile>, Vec<FootnoteFile>) = footnotes
                .into_iter()
                .partition(|note| cites(&text, &note.label) || !cited_by_its_file(note));
            let footnotes = stay;
            if !leave.is_empty() {
                cx.changed(&notes_at, Side::Mine);
                cx.changed(&notes_at, Side::Other);
                cx.notice(Notice::FootnoteDetached {
                    item: subject.clone(),
                });
                detached_footnotes.extend(leave);
            }
            merged.prose.insert(c, text);
            if !comments.is_empty() {
                merged.comments.insert(c, comments);
            }
            if !footnotes.is_empty() {
                merged.footnotes.insert(c, footnotes);
            }
        }
        items.insert(*id, merged);
    }

    // A picture a text of the merged project shows, or an item wears as its
    // cover, stays, whatever was decided about its row: a text cannot be
    // left pointing at nothing. A cover is the one exception: when the
    // writer answered to remove the picture an item newly wears as its
    // cover, and no text shows it, the item no longer wears it, and the
    // plan says so.
    {
        let have: BTreeSet<u64> = out.assets.iter().map(|a| a.file_id).collect();
        let in_texts: BTreeSet<u64> = items
            .values()
            .flat_map(|it| it.prose.values())
            .flat_map(|text| pictures_in(text).filter_map(|hash| ids.known(Kind::Asset, hash)))
            .collect();
        let removed_by_answer = |id: u64| -> bool {
            let of = |b: &WorkBundle| b.assets.iter().find(|a| a.file_id == id).cloned();
            let (in_mine, in_other) = (of(&m), of(&o));
            let Some(row) = in_mine.as_ref().or(in_other.as_ref()) else {
                return false;
            };
            let keep = if in_mine.is_some() {
                Choice::Mine
            } else {
                Choice::Other
            };
            !have.contains(&id)
                && !in_texts.contains(&id)
                && in_mine.is_some() != in_other.is_some()
                && cx
                    .answer(&format!("asset/{}/removed", row.content_hash))
                    .is_some_and(|chosen| chosen != Some(keep))
        };
        let mut uncovered: Vec<String> = Vec::new();
        for it in items.values_mut() {
            if it.item.cover_id.is_some_and(removed_by_answer) {
                it.item.cover_id = None;
                uncovered.push(item_named(&it.item.title, it.item.uid));
            }
        }
        for item in uncovered {
            cx.notice(Notice::ReferenceDropped { item });
        }
        let mut shown: BTreeSet<u64> = BTreeSet::new();
        for it in items.values() {
            shown.extend(it.item.cover_id);
            for text in it.prose.values() {
                shown.extend(pictures_in(text).filter_map(|hash| ids.known(Kind::Asset, hash)));
            }
        }
        for id in shown.difference(&have) {
            let of = |b: &WorkBundle| b.assets.iter().find(|a| a.file_id == *id).cloned();
            let (found, side) = match (of(&m), of(&o)) {
                (Some(row), _) => (row, Side::Mine),
                (None, Some(row)) => (row, Side::Other),
                (None, None) => continue,
            };
            let key = format!("asset/{}", found.content_hash);
            cx.changed(
                &At {
                    key: &key,
                    kind: RowKind::Asset,
                    title: &found.file_name,
                },
                side,
            );
            out.assets.push(found);
        }
        let kept: BTreeSet<&str> = out.assets.iter().map(|a| a.content_hash.as_str()).collect();
        out.asset_blobs
            .retain(|hash, _| kept.contains(hash.as_str()));
        for bundle in [&m, &o] {
            for (hash, blob) in &bundle.asset_blobs {
                if kept.contains(hash.as_str()) {
                    out.asset_blobs
                        .entry(hash.clone())
                        .or_insert_with(|| blob.clone());
                }
            }
        }
    }

    out.orphan_comments = merge_rows(
        &mut cx,
        &Rows::<CommentFile> {
            kind: RowKind::Note,
            prefix: "notes/detached",
            id: &comment_id,
            title: &|c| short(&c.body),
            spec: sp(&show, &|field| {
                if field == "replies" {
                    Rule::Skip
                } else {
                    usual(field)
                }
            }),
            on: None,
            also_changed: &nothing_else,
            ordered: false,
        },
        &each(&bases, |b| b.orphan_comments.as_slice()),
        &m.orphan_comments,
        &o.orphan_comments,
    );
    out.orphan_footnotes = merge_rows(
        &mut cx,
        &Rows::<FootnoteFile> {
            kind: RowKind::Note,
            prefix: "notes/detached/footnote",
            id: &footnote_id,
            title: &|f| f.label.clone(),
            spec: sp(&show, &usual),
            on: None,
            also_changed: &nothing_else,
            ordered: false,
        },
        &each(&bases, |b| b.orphan_footnotes.as_slice()),
        &m.orphan_footnotes,
        &o.orphan_footnotes,
    );
    for note in detached_footnotes {
        let id = footnote_id(&note);
        if !out.orphan_footnotes.iter().any(|f| footnote_id(f) == id) {
            out.orphan_footnotes.push(note);
        }
    }

    // ── The trash ───────────────────────────────────────────────────────────
    // A row in the trash keeps its place and is marked; an entry names the
    // row a whole subtree went in under.
    let active =
        |flat: &BTreeMap<u64, Flat<'_>>, id: u64| flat.get(&id).map(|f| f.it.item.activated);
    let mut live: BTreeMap<u64, bool> = BTreeMap::new();
    for id in &keep {
        let (ma, oa) = (active(&fm, *id), active(&fo, *id));
        let ba = agreed(fbs.iter().map(|fb| active(fb, *id))).flatten();
        let value = match (ma, oa) {
            (Some(a), Some(b)) if a == b => a,
            (Some(a), Some(b)) => match ba {
                Some(was) if was == a => b,
                Some(was) if was == b => a,
                // Nothing says who changed it: out of the trash.
                _ => true,
            },
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => true,
        };
        live.insert(*id, value);
    }
    // The rows an entry covers on its side: the row and what is in the trash
    // under it.
    let covered = |flat: &BTreeMap<u64, Flat<'_>>, root: u64| -> Vec<u64> {
        let mut rows = vec![root];
        if let Some(f) = flat.get(&root) {
            rows.extend(
                f.under
                    .iter()
                    .filter(|id| active(flat, **id) == Some(false)),
            );
        }
        rows
    };
    let info_key = |ti: &TrashInfoFile| match (ti.trashed_binder_item, ti.trashed_binder) {
        (Some(item), _) => format!("i{item}"),
        (None, Some(binder)) => format!("b{binder}"),
        (None, None) => String::new(),
    };
    for (side, bundle, flat, across) in [(Side::Mine, &m, &fm, &fo), (Side::Other, &o, &fo, &fm)] {
        for ti in &bundle.trash_infos {
            let Some(root) = ti.trashed_binder_item.filter(|id| may_stay.contains(id)) else {
                continue;
            };
            let rows = covered(flat, root);
            // Put in the trash by this side since the common state, while
            // the other side still has it out of the trash.
            let was_out = |id: &u64| fbs.iter().all(|fb| active(fb, *id) != Some(false));
            let newly: Vec<u64> = rows
                .iter()
                .filter(|id| was_out(id) && active(across, **id) == Some(true))
                .copied()
                .collect();
            if newly.is_empty() {
                continue;
            }
            // What the other side did to a row that goes with it, or to one
            // it still has, live, under it: the trash would take that too.
            let stands_under = across
                .get(&root)
                .into_iter()
                .flat_map(|f| &f.under)
                .filter(|id| {
                    !rows.contains(id)
                        && may_stay.contains(id)
                        && active(across, **id) == Some(true)
                });
            let edited = fbs.is_empty()
                || newly.iter().any(|id| item_changed(*id, side.opposite()))
                || stands_under
                    .into_iter()
                    .any(|id| item_changed(*id, side.opposite()));
            let trashed = if edited {
                let uid = item_uid(root);
                let key = format!("item/{}", uid.hyphenated());
                let title = flat
                    .get(&root)
                    .map(|f| item_named(&f.it.item.title, uid))
                    .unwrap_or_else(|| item_token(uid));
                let at = At {
                    key: &key,
                    kind: RowKind::Item,
                    title: &title,
                };
                let (to_trash, keep_out) = match side {
                    Side::Mine => (Choice::Mine, Choice::Other),
                    Side::Other => (Choice::Other, Choice::Mine),
                };
                let chosen = cx.conflict(
                    &at,
                    Conflict {
                        key: format!("{key}/trashed"),
                        kind: ConflictKind::TrashedVsEdited,
                        what: title.clone(),
                        mine: String::new(),
                        other: String::new(),
                        base: String::new(),
                        default: Some(keep_out),
                        allowed: vec![Choice::Mine, Choice::Other],
                        chosen: None,
                    },
                );
                chosen == Some(to_trash)
            } else {
                true
            };
            for id in rows.iter().filter(|id| keep.contains(id)) {
                if trashed {
                    live.insert(*id, false);
                } else if active(across, *id) == Some(true) {
                    live.insert(*id, true);
                }
            }
        }
    }
    // A whole binder put in the trash by one side, while the other side
    // edited, added or took out of the trash a row it would take: asked, as
    // for a folder. Kept out of the trash by default, with every row the
    // other side has in the book; put in the trash, everything in it goes.
    // Rows both sides left alone go with it unasked.
    let binder_active = |bundle: &WorkBundle, binder: u64| {
        bundle
            .binders
            .iter()
            .find(|bb| bb.binder.file_id == binder)
            .map(|bb| bb.binder.activated)
    };
    let mut binders_kept_out: BTreeSet<u64> = BTreeSet::new();
    for (side, bundle, flat, across, across_bundle) in [
        (Side::Mine, &m, &fm, &fo, &o),
        (Side::Other, &o, &fo, &fm, &m),
    ] {
        for ti in &bundle.trash_infos {
            let (None, Some(binder)) = (ti.trashed_binder_item, ti.trashed_binder) else {
                continue;
            };
            // Put in the trash by this side since the common state, while
            // the other side still has it out of the trash.
            let was_out = bases
                .iter()
                .all(|b| binder_active(b, binder) != Some(false));
            if binder_active(bundle, binder) != Some(false)
                || binder_active(across_bundle, binder) != Some(true)
                || !was_out
            {
                continue;
            }
            let rows: BTreeSet<u64> = flat
                .iter()
                .chain(across.iter())
                .filter(|(id, f)| f.binder == binder && may_stay.contains(*id))
                .map(|(id, _)| *id)
                .collect();
            // A row the other side moved out of the binder is not taken
            // with it (it goes where that side put it): only what the other
            // side has, in the book, in this binder.
            let touched = rows.iter().any(|id| {
                across.get(id).is_some_and(|f| f.binder == binder)
                    && active(across, *id) == Some(true)
                    && (fbs.is_empty() || item_changed(*id, side.opposite()))
            });
            if !touched {
                continue;
            }
            let uid = ids.uid(Kind::Binder, binder);
            let key = format!("binder/{}", uid.hyphenated());
            let title = bundle
                .binders
                .iter()
                .find(|bb| bb.binder.file_id == binder)
                .map(|bb| binder_named(&bb.binder.name, uid))
                .unwrap_or_else(|| binder_token(uid));
            let at = At {
                key: &key,
                kind: RowKind::Binder,
                title: &title,
            };
            let (to_trash, keep_out) = match side {
                Side::Mine => (Choice::Mine, Choice::Other),
                Side::Other => (Choice::Other, Choice::Mine),
            };
            let chosen = cx.conflict(
                &at,
                Conflict {
                    key: format!("{key}/trashed"),
                    kind: ConflictKind::TrashedVsEdited,
                    what: title.clone(),
                    mine: String::new(),
                    other: String::new(),
                    base: String::new(),
                    default: Some(keep_out),
                    allowed: vec![Choice::Mine, Choice::Other],
                    chosen: None,
                },
            );
            if chosen == Some(to_trash) {
                continue;
            }
            binders_kept_out.insert(binder);
            for id in rows.iter().filter(|id| keep.contains(id)) {
                if active(across, *id) == Some(true) {
                    live.insert(*id, true);
                }
            }
        }
    }
    for bf in &mut merged_binders {
        if binders_kept_out.contains(&bf.file_id) {
            bf.activated = true;
        }
    }
    for (id, item) in &mut items {
        item.item.activated = live.get(id).copied().unwrap_or(true);
    }
    let binder_live: BTreeMap<u64, bool> = merged_binders
        .iter()
        .map(|bf| (bf.file_id, bf.activated))
        .collect();
    out.trash_infos = merge_rows(
        &mut cx,
        &Rows::<TrashInfoFile> {
            kind: RowKind::Item,
            prefix: "trash",
            id: &info_key,
            title: &|ti| {
                ti.trashed_binder_item
                    .and_then(|id| names.get(&(Kind::Item, id)).cloned())
                    .unwrap_or_default()
            },
            spec: Spec {
                rule: &|field| match field {
                    "trashed_at" => Rule::Volatile,
                    "origin_binder_id" | "trashed_binder" | "trashed_binder_item" => Rule::Skip,
                    _ => usual(field),
                },
                show: &show,
            },
            on: Some(At {
                key: "trash",
                kind: RowKind::Item,
                title: "",
            }),
            also_changed: &nothing_else,
            ordered: false,
        },
        &each(&bases, |b| b.trash_infos.as_slice()),
        &m.trash_infos,
        &o.trash_infos,
    );
    out.trash_infos
        .retain(|ti| match (ti.trashed_binder_item, ti.trashed_binder) {
            (Some(item), _) => live.get(&item) == Some(&false),
            (None, Some(binder)) => binder_live.get(&binder) == Some(&false),
            (None, None) => false,
        });

    // ── Where each item stands ──────────────────────────────────────────────
    let binder_uids: Vec<Uuid> = merged_binders
        .iter()
        .map(|bf| ids.uid(Kind::Binder, bf.file_id))
        .collect();
    let keep_uids: BTreeSet<Uuid> = keep.iter().map(|id| item_uid(*id)).collect();
    let kinds: BTreeMap<Uuid, ItemKind> = items
        .iter()
        .map(|(id, it)| {
            (
                item_uid(*id),
                ItemKind::of(&it.item.sub_role, it.item.activated),
            )
        })
        .collect();
    let move_key = |uid: Uuid| format!("item/{}/moved", uid.hyphenated());
    let move_choices: BTreeMap<Uuid, Side> = keep_uids
        .iter()
        .filter_map(|uid| Some((*uid, inputs.choices.get(&move_key(*uid))?.side()?)))
        .collect();
    let (lm, lo) = (lists(&m, &ids), lists(&o, &ids));
    // Several common states give an order to merge over only when they
    // agree on it.
    let lb = agreed(bases.iter().map(|b| lists(b, &ids)));
    let placed = merge_order(&OrderInput {
        base: lb.as_deref(),
        mine: &lm,
        other: &lo,
        binders: &binder_uids,
        keep: &keep_uids,
        choices: &move_choices,
        kinds: &kinds,
    });
    // Which items were moved to two places is asked over every item some
    // answer keeps, as the other questions are: where an item lands hangs on
    // the rows that stay around it, and an answer that removes the folder
    // one side moved it under must not take its question away, nor one that
    // keeps it raise a question the writer was not shown.
    let may_stay_uids: BTreeSet<Uuid> = may_stay.iter().map(|id| item_uid(*id)).collect();
    // Over every binder either file has, too: an answer that removes a
    // binder must not leave an item some answer keeps with nowhere to stand
    // while its questions are worked out.
    let mut may_stay_binders = binder_uids.clone();
    for bb in m.binders.iter().chain(&o.binders) {
        let uid = ids.uid(Kind::Binder, bb.binder.file_id);
        if !may_stay_binders.contains(&uid) {
            may_stay_binders.push(uid);
        }
    }
    let mut move_questions = if may_stay_uids == keep_uids && may_stay_binders == binder_uids {
        placed.conflicts.clone()
    } else {
        merge_order(&OrderInput {
            base: lb.as_deref(),
            mine: &lm,
            other: &lo,
            binders: &may_stay_binders,
            keep: &may_stay_uids,
            choices: &move_choices,
            kinds: &kinds,
        })
        .conflicts
    };
    for conflict in &placed.conflicts {
        if !move_questions.iter().any(|q| q.uid == conflict.uid) {
            move_questions.push(conflict.clone());
        }
    }
    let by_uid: BTreeMap<Uuid, u64> = keep.iter().map(|id| (item_uid(*id), *id)).collect();
    let title_of = |uid: Uuid| -> String {
        by_uid
            .get(&uid)
            .copied()
            .or_else(|| ids.of_uid(Kind::Item, uid))
            .and_then(|id| names.get(&(Kind::Item, id)).cloned())
            .map(|title| item_named(&title, uid))
            .unwrap_or_else(|| item_token(uid))
    };
    let binder_name = |uid: Uuid| -> String {
        merged_binders
            .iter()
            .find(|bf| ids.uid(Kind::Binder, bf.file_id) == uid)
            .map(|bf| binder_named(&bf.name, uid))
            .unwrap_or_else(|| binder_token(uid))
    };
    let place = |p: &Place| match p {
        Place::Top { binder } => binder_name(*binder),
        Place::Under { parent } => title_of(*parent),
    };
    for conflict in &move_questions {
        let key = format!("item/{}", conflict.uid.hyphenated());
        let title = title_of(conflict.uid);
        cx.conflict(
            &At {
                key: &key,
                kind: RowKind::Item,
                title: &title,
            },
            Conflict {
                key: move_key(conflict.uid),
                kind: ConflictKind::Moved,
                what: title.clone(),
                mine: place(&conflict.mine),
                other: place(&conflict.other),
                base: conflict.base.as_ref().map(&place).unwrap_or_default(),
                default: Some(Choice::Mine),
                allowed: vec![Choice::Mine, Choice::Other],
                chosen: None,
            },
        );
    }
    for notice in &placed.notices {
        match notice {
            OrderNotice::OrderKeptMine { binder } | OrderNotice::ModelKeptMine { binder, .. } => cx
                .notice(Notice::OrderKeptMine {
                    binder: binder_name(*binder),
                }),
            OrderNotice::ReadingChanged { binder, .. } => cx.notice(Notice::ReadingChanged {
                binder: binder_name(*binder),
            }),
            OrderNotice::CycleRefused { uid } | OrderNotice::NoBinder { uid } => {
                cx.notice(Notice::MoveRefused {
                    item: title_of(*uid),
                })
            }
        }
    }
    // An item whose place differs between the two files is a difference the
    // plan shows, whoever moved it.
    {
        let places = |lists: &[BinderList]| -> BTreeMap<Uuid, (Uuid, usize, i64)> {
            lists
                .iter()
                .flat_map(|l| {
                    l.items
                        .iter()
                        .enumerate()
                        .map(move |(i, p)| (p.uid, (l.binder, i, p.indent)))
                })
                .collect()
        };
        let (pm, po, pb) = (places(&lm), places(&lo), lb.as_deref().map(places));
        let binder_of = |p: &BTreeMap<Uuid, (Uuid, usize, i64)>, uid: &Uuid| {
            p.get(uid).map(|(binder, _, indent)| (*binder, *indent))
        };
        for uid in &keep_uids {
            let (a, o2) = (binder_of(&pm, uid), binder_of(&po, uid));
            if a.is_none() || o2.is_none() || a == o2 {
                continue;
            }
            let key = format!("item/{}", uid.hyphenated());
            let title = title_of(*uid);
            let at = At {
                key: &key,
                kind: RowKind::Item,
                title: &title,
            };
            let was = pb.as_ref().and_then(|pb| binder_of(pb, uid));
            if was != a {
                cx.changed(&at, Side::Mine);
            }
            if was != o2 {
                cx.changed(&at, Side::Other);
            }
        }
    }

    out.binders = placed
        .binders
        .iter()
        .filter_map(|list| {
            let binder = merged_binders
                .iter()
                .find(|bf| ids.uid(Kind::Binder, bf.file_id) == list.binder)?
                .clone();
            let rows: Vec<BundledItem> = list
                .items
                .iter()
                .filter_map(|p| {
                    let id = *by_uid.get(&p.uid)?;
                    let mut it = items.remove(&id)?;
                    it.item.indent = p.indent;
                    Some(it)
                })
                .collect();
            Some(BundledBinder {
                binder,
                items: rows,
            })
        })
        .collect();

    // A row in the trash that no entry covers any more would be out of
    // sight for good: it comes out, unless the project already had it so.
    {
        let roots: BTreeSet<u64> = out
            .trash_infos
            .iter()
            .filter_map(|ti| ti.trashed_binder_item)
            .collect();
        let trashed_binders: BTreeSet<u64> = out
            .trash_infos
            .iter()
            .filter_map(|ti| {
                ti.trashed_binder
                    .filter(|_| ti.trashed_binder_item.is_none())
            })
            .collect();
        for bb in &mut out.binders {
            // Nothing stays out of the trash inside what is in it: a row one
            // side put or left under a folder or in a binder that goes to
            // the trash goes with it, and the writer is told.
            let whole = trashed_binders.contains(&bb.binder.file_id);
            let mut under: Option<i64> = None;
            for it in &mut bb.items {
                if under.is_some_and(|indent| it.item.indent <= indent) {
                    under = None;
                }
                if roots.contains(&it.item.file_id) {
                    under = Some(under.unwrap_or(it.item.indent).min(it.item.indent));
                    continue;
                }
                if it.item.activated && (whole || under.is_some()) {
                    it.item.activated = false;
                    cx.notice(Notice::TrashedWith {
                        item: item_named(&it.item.title, it.item.uid),
                    });
                    continue;
                }
                if whole || it.item.activated || under.is_some() {
                    continue;
                }
                // Covered in the project by an entry: its own or one of a
                // row above it, or that of the binder it stood in there, put
                // in the trash whole. Moved out of that binder by the copy,
                // it is under no entry now and comes out.
                let already = fm.get(&it.item.file_id).is_some_and(|f| {
                    !f.it.item.activated
                        && !m.trash_infos.iter().any(|ti| {
                            match (ti.trashed_binder_item, ti.trashed_binder) {
                                (Some(root), _) => covered(&fm, root).contains(&it.item.file_id),
                                (None, Some(binder)) => binder == f.binder,
                                (None, None) => false,
                            }
                        })
                });
                if !already {
                    it.item.activated = true;
                    cx.notice(Notice::OutOfTrash {
                        item: item_named(&it.item.title, it.item.uid),
                    });
                }
            }
        }
    }

    // ── Plans ───────────────────────────────────────────────────────────────
    let pace_title = |p: &PaceFile| {
        p.book_item
            .and_then(|id| names.get(&(Kind::Item, id)).cloned())
            .unwrap_or_default()
    };
    out.paces = merge_rows(
        &mut cx,
        &Rows::<PaceFile> {
            kind: RowKind::Pace,
            prefix: "pace",
            id: &pace_id,
            title: &pace_title,
            spec: sp(&show, &rule_pace),
            on: None,
            also_changed: &|id, side| {
                let of = |bundle: &WorkBundle| {
                    bundle
                        .paces
                        .iter()
                        .find(|p| pace_id(p) == id)
                        .map(|p| (p.holidays.len(), p.milestones.len()))
                };
                let now = match side {
                    Side::Mine => &m,
                    Side::Other => &o,
                };
                bases.iter().any(|b| of(b) != of(now))
            },
            ordered: false,
        },
        &each(&bases, |b| b.paces.as_slice()),
        &m.paces,
        &o.paces,
    );
    for pace in &mut out.paces {
        let id = pace_id(pace);
        let of = |bundle: &WorkBundle| bundle.paces.iter().find(|p| pace_id(p) == id).cloned();
        let (Some(mine), Some(other)) = (of(&m), of(&o)) else {
            continue;
        };
        let was: Vec<PaceFile> = bases.iter().filter_map(|b| of(b)).collect();
        let key = format!("pace/{id}");
        let title = pace_title(pace);
        let at = At {
            key: &key,
            kind: RowKind::Pace,
            title: &title,
        };
        pace.holidays = merge_rows(
            &mut cx,
            &Rows::<HolidayFile> {
                kind: RowKind::Pace,
                prefix: &format!("{key}/holiday"),
                id: &|h| format!("{}|{}", h.label, h.start_date),
                title: &|h| h.label.clone(),
                spec: sp(&show, &usual),
                on: Some(at),
                also_changed: &nothing_else,
                ordered: false,
            },
            &was.iter()
                .map(|p| p.holidays.as_slice())
                .collect::<Vec<_>>(),
            &mine.holidays,
            &other.holidays,
        );
        pace.milestones = merge_rows(
            &mut cx,
            &Rows::<MilestoneFile> {
                kind: RowKind::Pace,
                prefix: &format!("{key}/milestone"),
                id: &|ms| {
                    format!(
                        "{}|{}|{}",
                        ms.label,
                        ms.target_date,
                        ms.target_item
                            .map(|id| ids.key(Kind::Item, id))
                            .unwrap_or_default()
                    )
                },
                title: &|ms| ms.label.clone(),
                spec: sp(&show, &|field| {
                    if field == "target_item" {
                        Rule::Skip
                    } else {
                        usual(field)
                    }
                }),
                on: Some(at),
                also_changed: &nothing_else,
                ordered: false,
            },
            &was.iter()
                .map(|p| p.milestones.as_slice())
                .collect::<Vec<_>>(),
            &mine.milestones,
            &other.milestones,
        );
    }

    // ── The files carried for others ────────────────────────────────────────
    out.carried.clear();
    fn digest(f: Option<&CarriedFile>) -> Option<&str> {
        f.map(|f| f.digest.as_str())
    }
    fn bytes(f: Option<&CarriedFile>) -> Option<&[u8]> {
        f.map(|f| f.bytes.as_slice())
    }
    // What the common state had at a path; `None` when nothing says.
    let was = |path: &str| -> Option<Option<&str>> {
        agreed(bases.iter().map(|b| digest(b.carried.get(path))))
    };
    // The files one side has and the other has not, and that may be kept: not
    // those the other removed and this one left as they were.
    let alone = |here: &'_ WorkBundle, there: &'_ WorkBundle| -> Vec<String> {
        here.carried
            .iter()
            .filter(|(path, _)| !there.carried.contains_key(*path))
            .filter(|(path, f)| was(path) != Some(digest(Some(f))))
            .map(|(path, _)| path.clone())
            .collect()
    };
    let (mine_alone, other_alone) = (alone(&m, &o), alone(&o, &m));
    let clashes = clashes(
        &mine_alone.iter().map(String::as_str).collect::<Vec<_>>(),
        &other_alone.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    for clash in &clashes {
        let listed = |paths: &BTreeSet<&str>| paths.iter().copied().collect::<Vec<_>>().join(", ");
        let key = format!("file/{}", clash.name());
        let chosen = cx.conflict(
            &At {
                key: &key,
                kind: RowKind::File,
                title: clash.name(),
            },
            Conflict {
                key: key.clone(),
                kind: ConflictKind::Clash,
                what: clash.name().to_string(),
                mine: listed(&clash.mine),
                other: listed(&clash.other),
                base: String::new(),
                default: None,
                allowed: vec![Choice::Mine, Choice::Other],
                chosen: None,
            },
        );
        let (from, kept) = if chosen == Some(Choice::Other) {
            (&o, &clash.other)
        } else {
            (&m, &clash.mine)
        };
        for path in kept {
            out.carried
                .insert(path.to_string(), from.carried[*path].clone());
        }
    }
    let asked: BTreeSet<&str> = clashes
        .iter()
        .flat_map(|c| c.mine.iter().chain(&c.other))
        .copied()
        .collect();
    let paths: BTreeSet<&String> = m.carried.keys().chain(o.carried.keys()).collect();
    for path in paths {
        if asked.contains(path.as_str()) {
            continue;
        }
        let (mine, other) = (m.carried.get(path), o.carried.get(path));
        if digest(mine) == digest(other) {
            if let Some(file) = mine {
                out.carried.insert(path.clone(), file.clone());
            }
            continue;
        }
        let was = was(path);
        let key = format!("file/{path}");
        let at = At {
            key: &key,
            kind: RowKind::File,
            title: path,
        };
        let base = match was {
            None => CarriedBase::Unknown,
            Some(None) => CarriedBase::Absent,
            Some(Some(d)) => CarriedBase::Digest(d),
        };
        let binder = mine.or(other).and_then(|f| f.binder);
        let taken: Option<CarriedFile> = if was == Some(digest(mine)) {
            cx.changed(&at, Side::Other);
            other.cloned()
        } else if was == Some(digest(other)) {
            cx.changed(&at, Side::Mine);
            mine.cloned()
        } else if let Some(side) = settled(base, bytes(mine), bytes(other)) {
            cx.changed(&at, side);
            match side {
                Side::Mine => mine,
                Side::Other => other,
            }
            .cloned()
        } else {
            let asked = inputs.mergers.for_path(path).map(|merger| {
                merger.merge(&CarriedVersions {
                    path,
                    base,
                    mine: bytes(mine),
                    other: bytes(other),
                })
            });
            match asked {
                Some(CarriedOutcome::Merged(merged)) => {
                    cx.changed(&at, Side::Mine);
                    cx.changed(&at, Side::Other);
                    merged.map(|bytes| CarriedFile::new(bytes).in_binder(binder))
                }
                Some(CarriedOutcome::Conflict) | None => {
                    let chosen = cx.conflict(
                        &at,
                        Conflict {
                            key: key.clone(),
                            kind: ConflictKind::Bytes,
                            what: path.clone(),
                            mine: if mine.is_some() {
                                path.clone()
                            } else {
                                String::new()
                            },
                            other: if other.is_some() {
                                path.clone()
                            } else {
                                String::new()
                            },
                            base: String::new(),
                            // A file one of the two no longer has is kept
                            // until the writer says otherwise: nobody here
                            // can tell what it holds.
                            default: Some(if mine.is_none() {
                                Choice::Other
                            } else {
                                Choice::Mine
                            }),
                            allowed: vec![Choice::Mine, Choice::Other],
                            chosen: None,
                        },
                    );
                    if chosen == Some(Choice::Other) {
                        other.cloned()
                    } else {
                        mine.cloned()
                    }
                }
            }
        };
        if let Some(file) = taken {
            out.carried.insert(path.clone(), file);
        }
    }

    for item in finish(&mut out, &merged_binders, &ids) {
        cx.notice(Notice::ReferenceDropped { item });
    }

    let (mut rows, mut notices) = cx.finish();
    // Every untitled item and unnamed binder the plan names, named alike.
    let naming = Naming::of([&out, inputs.mine, inputs.other]);
    for row in &mut rows {
        row.title = naming.said(&row.title);
        for c in &mut row.conflicts {
            for text in [&mut c.what, &mut c.mine, &mut c.other, &mut c.base] {
                *text = naming.said(text);
            }
        }
    }
    for n in &mut notices {
        n.name_with(|text| naming.said(text));
    }
    let mut hasher = blake3::Hasher::new();
    for part in [mine_state.as_str(), other_state.as_str(), base_kind.name()]
        .into_iter()
        .chain(
            found
                .snapshot
                .iter()
                .chain(&found.also)
                .chain(&found.before)
                .map(|s| s.state.fp.as_str()),
        )
    {
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    let mut fingerprint = hasher.finalize().to_hex().to_string();
    fingerprint.truncate(32);
    Merged {
        bundle: out,
        plan: Plan {
            fingerprint,
            base: base_kind,
            rows,
            notices,
        },
        texts,
        left_out,
        comments_moved,
        comments_orphaned,
        mine_state,
        other_state,
        short_days,
    }
}

/// Make the merged bundle one a write takes: no reference to a row that is
/// gone, the lists the manifest keeps, a number for every row and a path for
/// every text.
///
/// Returns what lost a reference here, by title or name: a row that was
/// removed for good while something still pointed at it. Never silent.
fn finish(out: &mut WorkBundle, binders: &[skrib_format::BinderFile], ids: &Ids) -> Vec<String> {
    let dropped: std::cell::RefCell<Vec<String>> = Default::default();
    let losing: std::cell::RefCell<String> = Default::default();
    let tags: BTreeSet<u64> = out.tags.iter().map(|t| t.file_id).collect();
    let statuses: BTreeSet<u64> = out.statuses.iter().map(|s| s.file_id).collect();
    let templates: BTreeSet<u64> = out.note_templates.iter().map(|t| t.file_id).collect();
    let assets: BTreeSet<u64> = out.assets.iter().map(|a| a.file_id).collect();
    let resources: BTreeSet<u64> = out.resources.iter().map(|r| r.file_id).collect();
    let items: BTreeSet<u64> = out
        .binders
        .iter()
        .flat_map(|bb| bb.items.iter().map(|it| it.item.file_id))
        .collect();
    let live_binders: BTreeSet<u64> = out.binders.iter().map(|bb| bb.binder.file_id).collect();
    let lost = || {
        let name = losing.borrow().clone();
        let mut dropped = dropped.borrow_mut();
        if !dropped.contains(&name) {
            dropped.push(name);
        }
    };
    let only = |list: &mut Vec<u64>, kept: &BTreeSet<u64>| {
        let mut seen = BTreeSet::new();
        list.retain(|id| {
            if !kept.contains(id) {
                lost();
            }
            kept.contains(id) && seen.insert(*id)
        });
    };
    let one = |id: &mut Option<u64>, kept: &BTreeSet<u64>| {
        if id.is_some_and(|id| !kept.contains(&id)) {
            *id = None;
            lost();
        }
    };

    let work = &mut out.manifest.work;
    work.file_id = 1;
    work.tag_ids = out.tags.iter().map(|t| t.file_id).collect();
    work.dict_word_ids = out.dict_words.iter().map(|d| d.file_id).collect();
    work.text_replacement_rule_ids = out
        .text_replacement_rules
        .iter()
        .map(|r| r.file_id)
        .collect();
    out.manifest.binder_order = out.binders.iter().map(|bb| bb.binder.file_id).collect();
    debug_assert!(binders.len() >= out.binders.len());

    for t in &mut out.tags {
        *losing.borrow_mut() = t.name.clone();
        one(&mut t.creates_in, &items);
        one(&mut t.note_template, &templates);
    }
    let mut next = 0u64;
    let mut fresh = || {
        next += 1;
        next
    };
    for ti in &mut out.trash_infos {
        ti.file_id = fresh();
        if u64::try_from(ti.origin_binder_id).is_ok_and(|id| !live_binders.contains(&id)) {
            ti.origin_binder_id = 0;
        }
    }
    for p in &mut out.paces {
        p.file_id = fresh();
        losing.borrow_mut().clear();
        one(&mut p.book_item, &items);
        for h in &mut p.holidays {
            h.file_id = fresh();
        }
        for ms in &mut p.milestones {
            ms.file_id = fresh();
            one(&mut ms.target_item, &items);
        }
    }
    for s in &mut out.progress_snapshots {
        s.file_id = fresh();
        for id in &mut s.book_item_ids {
            if !items.contains(id) {
                *id = 0;
            }
        }
        // A part of a Book that is gone can no longer say what its state's row showed
        // (`part_lines_up`): it is dropped whole, as a load drops it.
        s.joined
            .retain(|p| p.book_item_ids.iter().all(|id| items.contains(id)));
    }
    let number_comment = |c: &mut CommentFile, fresh: &mut dyn FnMut() -> u64| {
        c.file_id = fresh();
        for r in &mut c.replies {
            r.file_id = fresh();
        }
    };
    for c in &mut out.orphan_comments {
        number_comment(c, &mut fresh);
    }
    for f in &mut out.orphan_footnotes {
        f.file_id = fresh();
    }
    for (index, bb) in out.binders.iter_mut().enumerate() {
        bb.binder.item_order = bb.items.iter().map(|it| it.item.file_id).collect();
        let dir = skrib_format::binder_dir_name(index, &bb.binder.name);
        let outline: Vec<(i64, String)> = bb
            .items
            .iter()
            .map(|it| (it.item.indent, it.item.title.clone()))
            .collect();
        let outline: Vec<(i64, &str)> = outline.iter().map(|(i, t)| (*i, t.as_str())).collect();
        let ancestors = skrib_format::nearest_titled_ancestors(&outline);
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for (at, it) in bb.items.iter_mut().enumerate() {
            let item = &mut it.item;
            *losing.borrow_mut() = item_named(&item.title, item.uid);
            one(&mut item.status_id, &statuses);
            one(&mut item.cover_id, &assets);
            only(&mut item.resource_ids, &resources);
            only(&mut item.reference_ids, &items);
            only(&mut item.point_of_view_ids, &items);
            only(&mut item.book_ids, &items);
            only(&mut item.tag_ids, &tags);
            let slug_source = if item.title.trim().is_empty() {
                ancestors[at].unwrap_or("")
            } else {
                item.title.as_str()
            };
            let uid = ids.uid(Kind::Item, item.file_id);
            for pr in &mut item.prose_refs {
                if let Some(name) = skrib_format::prose_file_name(uid, slug_source, &pr.role) {
                    let mut path = skrib_format::prose_relpath(&dir, &name);
                    let mut again = 1u32;
                    while !taken.insert(path.clone()) {
                        again += 1;
                        path = skrib_format::prose_relpath(&dir, &format!("{again}-{name}"));
                    }
                    pr.path = path;
                }
            }
            for list in it.comments.values_mut() {
                for c in list {
                    number_comment(c, &mut fresh);
                }
            }
            for list in it.footnotes.values_mut() {
                for f in list {
                    f.file_id = fresh();
                }
            }
        }
    }
    dropped.into_inner()
}

#[cfg(test)]
#[path = "merge_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "merge_review_tests.rs"]
mod review_tests;

#[cfg(test)]
#[path = "merge_history_tests.rs"]
mod history_tests;

#[cfg(test)]
#[path = "merge_props.rs"]
mod props;

#[cfg(test)]
#[path = "merge_days_tests.rs"]
mod days_tests;

#[cfg(test)]
#[path = "merge_carried_tests.rs"]
mod carried_tests;
