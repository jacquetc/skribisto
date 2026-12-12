// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Where a new binder item lands — the pure topological half of "create".
//!
//! [`skribisto_model::recommendations`] says *what* to create and *how* it relates
//! to the anchor ([`Relation`]); this module resolves that relation against the
//! binder's flat, ordered item list into a concrete `(insert_index, indent)`.
//!
//! It is shared, not duplicated: the outline's "＋ Create", the container tabs'
//! stream "Add / Insert" and `binder_item_management::create_item` all anchor on an
//! item and must place it identically. The stream is the reason this had to come out of
//! `OutlineViewModel` — its old chapter-only ancestor could get away with "right after
//! the anchor, at the anchor's own indent" because every row it showed was a same-indent
//! `Scene`. A Full Part / Full Book stream mixes part heads, chapter heads and scenes,
//! and the default recommendation for those anchors is [`Relation::Child`], so that
//! shortcut would put new chapters *outside* the part they were added to.
//!
//! It lived in `teksilo_ui::binder::placement`, which now re-exports it, until the
//! backend needed the same answers. It also holds the two live-data gates
//! of the binder's create and indent commands, [`gate_book_end`] and [`indent_target`],
//! for the same reason.
//!
//! Plain functions over plain data, so every caller can unit-test the placement
//! without a backend.

use std::collections::HashMap;

use common::entities::{BinderItemRole, BinderItemSubRole};
use skribisto_model::compile::{StreamLevel, is_boundary};
use skribisto_model::{CreateType, Recommendation, Relation, SubRoleExt};

/// `{item_id -> (role, indent, sub_role)}` for one binder's items — what the walks below
/// need, fetched once by the caller.
///
/// Carries `role` (not just `indent`/`sub_role`) so a Go-command traversal
/// (`crate::shared::binder_ops::go_targets`) can resolve each row's
/// `skribisto_model::GoKind` — Chapter identity spans two role encodings
/// (`Item/ChapterScene` and `Folder/ChapterScene`), so `sub_role` alone cannot answer it.
pub type ItemMeta = HashMap<u64, (BinderItemRole, i64, BinderItemSubRole)>;

/// First index after `order[pos]`'s whole subtree: the next row whose indent is
/// `<= base_indent`. A leaf (nothing deeper follows) returns `pos + 1`.
///
/// The same walk as [`crate::subtree_end`], over the [`ItemMeta`] this module's callers
/// already hold rather than a bare indent map.
pub fn subtree_end(order: &[u64], meta: &ItemMeta, pos: usize, base_indent: i64) -> usize {
    let mut j = pos + 1;
    while j < order.len()
        && meta
            .get(&order[j])
            .map(|(_role, ind, _sr)| *ind)
            .unwrap_or(base_indent)
            > base_indent
    {
        j += 1;
    }
    j
}

/// `(position, indent)` of the nearest ancestor of `order[pos]` that opens a chapter
/// or a book — the target of a [`Relation::ParentSibling`] insertion. `None` if the
/// anchor has no such enclosing opener.
pub fn enclosing_opener(order: &[u64], meta: &ItemMeta, pos: usize) -> Option<(usize, i64)> {
    let mut cur = pos;
    let mut cur_indent = meta.get(order.get(pos)?)?.1;
    while cur > 0 {
        cur -= 1;
        let (_role, ind, sr) = meta.get(&order[cur])?;
        if *ind < cur_indent {
            if sr.opens_chapter() || sr.opens_book() {
                return Some((cur, *ind));
            }
            cur_indent = *ind;
        }
    }
    None
}

/// `(insert_index, indent)` for a new item placed by `relation` relative to the item
/// at `order[pos]` (whose indent is `anchor_indent`).
///
/// - `Sibling` lands after the anchor's **entire subtree**, at the anchor's own
///   indent — so a sibling of a populated folder follows its children.
/// - `Child` appends **inside** a folder anchor (indent + 1), but before any direct
///   child that `closes_book()`, so a Book's trailing `BookEnd` stays last.
/// - `ParentSibling` walks up to the nearest ancestor that opens a chapter or book
///   and behaves as `Sibling` of it — "close what I'm inside and start the next one".
pub fn insertion_point_for_item(
    order: &[u64],
    meta: &ItemMeta,
    pos: usize,
    anchor_indent: i64,
    relation: Relation,
) -> (usize, i64) {
    match relation {
        Relation::Sibling => {
            let end = subtree_end(order, meta, pos, anchor_indent);
            (end, anchor_indent)
        }
        Relation::Child => {
            let end = subtree_end(order, meta, pos, anchor_indent);
            let child_indent = anchor_indent + 1;
            let before_close = ((pos + 1)..end).find(|&k| {
                meta.get(&order[k])
                    .is_some_and(|(_role, ind, sr)| *ind == child_indent && sr.closes_book())
            });
            (before_close.unwrap_or(end), child_indent)
        }
        Relation::ParentSibling => {
            let (apos, aind) = enclosing_opener(order, meta, pos).unwrap_or((pos, anchor_indent));
            let end = subtree_end(order, meta, apos, aind);
            (end, aind)
        }
    }
}

/// `(position, indent)` of the book enclosing `order[pos]`: the anchor itself if it opens
/// a book, else the nearest book ancestor (walking *past* any intermediate chapters).
/// `None` if the anchor is not inside a book.
pub fn enclosing_book(order: &[u64], meta: &ItemMeta, pos: usize) -> Option<(usize, i64)> {
    let (_role0, ind0, sr0) = meta.get(order.get(pos)?)?;
    let mut cur_indent = *ind0;
    if sr0.opens_book() {
        return Some((pos, cur_indent));
    }
    let mut cur = pos;
    while cur > 0 {
        cur -= 1;
        let (_role, ind, sr) = meta.get(&order[cur])?;
        if *ind < cur_indent {
            cur_indent = *ind;
            if sr.opens_book() {
                return Some((cur, *ind));
            }
        }
    }
    None
}

/// Drop any `closes_book()` recommendation (End of Book) when the book enclosing
/// `order[pos]` already contains one: a book has exactly one end. This is the
/// live-data gating the pure [`skribisto_model::recommendations`] table cannot do
/// itself.
///
/// `live` says whether a row is in the manuscript at all: an End of Book in the trash
/// ends nothing, and the book it was in can be given a new one.
pub fn gate_book_end(
    order: &[u64],
    meta: &ItemMeta,
    live: impl Fn(u64) -> bool,
    pos: usize,
    recs: &mut Vec<Recommendation>,
) {
    if !recs.iter().any(|r| r.create_type.closes_book()) {
        return;
    }
    let Some((book_pos, book_indent)) = enclosing_book(order, meta, pos) else {
        return;
    };
    let end = subtree_end(order, meta, book_pos, book_indent);
    let has_end = order[book_pos..end].iter().any(|id| {
        live(*id)
            && meta
                .get(id)
                .is_some_and(|(_role, _ind, sr)| sr.closes_book())
    });
    if has_end {
        recs.retain(|r| !r.create_type.closes_book());
    }
}

/// Whether a row that closes a book has a book to close at `index` of `order`.
///
/// The book's rows are read as the manuscript is compiled: in order, whatever their
/// indents, each opener (a Book folder or a Book Begin row) starting a book that the
/// next closer ends. A closer fits where the nearest boundary before it opens a book,
/// and the nearest one at or after it does not close one: in a book that has no end
/// yet. Anywhere else it would end nothing, or end a book twice.
///
/// `live` says whether a row is in the manuscript at all: a trashed row opens and
/// closes nothing.
///
/// [`gate_book_end`] answers the same for an anchor inside a Book folder. This one
/// also answers where there is no such folder around the place: the top level, and a
/// book opened by a Book Begin row, which is beside its chapters and not above them.
pub fn book_end_fits(
    order: &[u64],
    meta: &ItemMeta,
    live: impl Fn(u64) -> bool,
    index: usize,
) -> bool {
    let index = index.min(order.len());
    let boundary = |id: &u64| -> Option<bool> {
        if !live(*id) {
            return None;
        }
        let (_role, _indent, sub_role) = meta.get(id)?;
        if sub_role.opens_book() {
            Some(true)
        } else if sub_role.closes_book() {
            Some(false)
        } else {
            None
        }
    };
    let opened_before = order[..index].iter().rev().find_map(boundary) == Some(true);
    let closed_after = order[index..].iter().find_map(boundary) == Some(false);
    opened_before && !closed_after
}

/// What Indent does to the row at `order[pos]`: its new indent, and the trashed row it
/// must first move in front of, if any. `None` when Indent changes nothing.
///
/// `row` gives each id's `(indent, live)`. The cap comes from the nearest **live** row
/// above, the one the binder tree shows right above this row: trashed rows in between
/// are hidden, so the writer indents against that live row, never against one of them.
/// A row with no live row above it is the first of its level and cannot be indented.
///
/// Indented in place, the row would sit inside the subtree of any trashed row in
/// between that is shallower than its new indent. The earliest such row is returned:
/// moved in front of it, the row follows only trashed rows at least as deep as itself,
/// so it nests under the live row above, exactly as shown.
pub fn indent_target(
    order: &[u64],
    row: impl Fn(u64) -> Option<(i64, bool)>,
    pos: usize,
) -> Option<(i64, Option<u64>)> {
    let (own, _) = row(*order.get(pos)?)?;
    // Trashed rows between this row and the live row above, nearest first.
    let mut hidden: Vec<(u64, i64)> = Vec::new();
    let mut live_above = None;
    for &id in order[..pos].iter().rev() {
        match row(id) {
            Some((indent, true)) => {
                live_above = Some(indent);
                break;
            }
            Some((indent, false)) => hidden.push((id, indent)),
            None => {}
        }
    }
    let new = (own + 1).min(live_above? + 1);
    if new <= own {
        return None;
    }
    let in_front_of = hidden
        .iter()
        .rev()
        .find(|(_, indent)| *indent < new)
        .map(|(id, _)| *id);
    Some((new, in_front_of))
}

/// What Outdent does to a row at `indent`: one level up, never above the top.
pub fn outdent_target(indent: i64) -> i64 {
    (indent - 1).max(0)
}

/// `(insert_index, indent)` for an item of `create_type` added at the **end** of a
/// manuscript stream: the "Add new chapter" of a Full Part or Full Book, the "Add new
/// scene" of a Full Chapter.
///
/// `container_pos` is the stream's container in `order`, and `rows` the positions of its
/// rows, in order (see `skribisto_model::compile::row_indices`). `created_sub_role` is
/// the sub-role `create_type` resolves to.
///
/// Anchoring on the last row's own recommendation is not enough: in a Full Part that
/// row is usually a scene, which recommends another scene, so the stream's "Add new
/// chapter" used to make a scene. Anchoring on the container as its child is not
/// enough either: a stream follows the flat order, not the nesting, so in a binder
/// whose chapters sit beside their part rather than inside it, the child of the part
/// lands *before* every chapter.
///
/// So the item goes after every row's own subtree, and never past the boundary that
/// ends the stream; and it takes the indent of the last row it is a peer of (another
/// chapter) or a child of (a part, for a chapter), or one deeper than the container
/// when the stream holds neither. An empty stream gets the container's child.
pub fn stream_append_point(
    order: &[u64],
    meta: &ItemMeta,
    container_pos: usize,
    rows: &[usize],
    level: StreamLevel,
    create_type: CreateType,
    created_sub_role: &BinderItemSubRole,
) -> (usize, i64) {
    let indent_at = |pos: usize| {
        order
            .get(pos)
            .and_then(|id| meta.get(id))
            .map(|(_role, indent, _sr)| *indent)
    };
    let container_indent = indent_at(container_pos).unwrap_or(0);
    let Some(&last) = rows.last() else {
        return insertion_point_for_item(
            order,
            meta,
            container_pos,
            container_indent,
            Relation::Child,
        );
    };
    let limit = ((last + 1)..order.len())
        .find(|&k| {
            meta.get(&order[k])
                .is_some_and(|(_role, _ind, sr)| is_boundary(level, sr))
        })
        .unwrap_or(order.len());
    let index = rows
        .iter()
        .filter_map(|&pos| indent_at(pos).map(|ind| subtree_end(order, meta, pos, ind)))
        .max()
        .unwrap_or(last + 1)
        .min(limit);
    let indent = rows
        .iter()
        .rev()
        .find_map(|&pos| {
            let (role, ind, sr) = meta.get(order.get(pos)?)?;
            if sr == created_sub_role {
                return Some(*ind);
            }
            skribisto_model::recommendations(role, sr)
                .iter()
                .any(|r| r.create_type == create_type && r.relation == Relation::Child)
                .then_some(ind + 1)
        })
        .unwrap_or(container_indent + 1);
    (index, indent)
}

/// The Next/Previous target (if any) for each [`skribisto_model::GoKind`], resolved
/// once from `pos`'s position in `order` — the Go menu's traversal math.
///
/// Deliberately answers all **six** independently of the row at `pos`'s own kind —
/// "Next Chapter" from inside a Scene still has its own answer, per the Go menu's
/// settled "six static rows" design (each row asks its own question, not "the next
/// thing of whatever kind I'm currently in"). Every field is `None` when nothing of
/// that kind lies in that direction — **no wraparound**, matching the conventional
/// Previous/Next behaviour, and this never looks outside `order` (the caller's own
/// binder), so it never jumps to another binder either.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GoTargets {
    pub next_scene: Option<u64>,
    pub prev_scene: Option<u64>,
    pub next_chapter: Option<u64>,
    pub prev_chapter: Option<u64>,
    pub next_note: Option<u64>,
    pub prev_note: Option<u64>,
}

impl GoTargets {
    /// The resolved target for one (kind, direction) pair — the single lookup both the
    /// Go-menu enablement mirrors and the actual jump share, so they can never disagree
    /// about whether a row that fires would have found anywhere to go.
    pub fn get(
        &self,
        kind: skribisto_model::GoKind,
        direction: skribisto_model::GoDirection,
    ) -> Option<u64> {
        use skribisto_model::{GoDirection::*, GoKind::*};
        match (kind, direction) {
            (Scene, Next) => self.next_scene,
            (Scene, Previous) => self.prev_scene,
            (Chapter, Next) => self.next_chapter,
            (Chapter, Previous) => self.prev_chapter,
            (Note, Next) => self.next_note,
            (Note, Previous) => self.prev_note,
        }
    }
}

/// Walk `order` from `pos`, forward for the `next_*` fields and backward for the
/// `prev_*` fields, filling in [`GoTargets`] as each kind's first match is found.
pub fn go_targets_in(order: &[u64], meta: &ItemMeta, pos: usize) -> GoTargets {
    use skribisto_model::GoKind;

    let kind_at = |id: u64| {
        meta.get(&id)
            .and_then(|(role, _indent, sub_role)| skribisto_model::go_kind_of(role, sub_role))
    };

    let mut out = GoTargets::default();
    for &id in &order[pos + 1..] {
        match kind_at(id) {
            Some(GoKind::Scene) if out.next_scene.is_none() => out.next_scene = Some(id),
            Some(GoKind::Chapter) if out.next_chapter.is_none() => out.next_chapter = Some(id),
            Some(GoKind::Note) if out.next_note.is_none() => out.next_note = Some(id),
            _ => {}
        }
        if out.next_scene.is_some() && out.next_chapter.is_some() && out.next_note.is_some() {
            break;
        }
    }
    for &id in order[..pos].iter().rev() {
        match kind_at(id) {
            Some(GoKind::Scene) if out.prev_scene.is_none() => out.prev_scene = Some(id),
            Some(GoKind::Chapter) if out.prev_chapter.is_none() => out.prev_chapter = Some(id),
            Some(GoKind::Note) if out.prev_note.is_none() => out.prev_note = Some(id),
            _ => {}
        }
        if out.prev_scene.is_some() && out.prev_chapter.is_some() && out.prev_note.is_some() {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {

    // A trashed row keeps its place in the binder, hidden. Indenting a row against it, or
    // leaving it inside its subtree, stored a structure the writer never saw: the row
    // showed under the live row above, and emptying the trash deleted it with the hidden
    // one. (Moved here from the outline's tests with `indent_target`.)
    #[test]
    fn indent_caps_on_the_live_row_above_and_steps_in_front_of_a_shallower_trashed_row() {
        // (indent, live) per id.
        let rows: HashMap<u64, (i64, bool)> = [
            (1, (0, true)),  // B
            (2, (0, false)), // C, trashed
            (3, (0, true)),  // D
            (4, (1, false)), // a trashed scene of B
            (5, (2, true)),  // a row two levels down
        ]
        .into_iter()
        .collect();
        let row = |id: u64| rows.get(&id).copied();

        // B, C(trashed), D: D nests under B, in front of C.
        assert_eq!(indent_target(&[1, 2, 3], row, 2), Some((1, Some(2))));
        // B, its trashed scene, D: D nests under B after the scene, nothing to step over.
        assert_eq!(indent_target(&[1, 4, 3], row, 2), Some((1, Option::None)));
        // Only trashed rows above: D is the first row the writer sees, so it stays put.
        assert_eq!(indent_target(&[2, 3], row, 1), Option::None);
        assert_eq!(indent_target(&[3], row, 0), Option::None);
        // Indent never takes a row shallower than it is.
        assert_eq!(indent_target(&[1, 5], row, 1), Option::None);
    }

    /// An End of Book fits in a book that has none, and nowhere else.
    #[test]
    fn a_book_end_fits_only_in_a_book_without_one() {
        let (order, meta) = fixture(); // Book(0) [ Chapter(1) [ Scene, Scene ], BookEnd(1) ]
        let all = |_: u64| true;
        for index in 0..=order.len() {
            assert!(
                !book_end_fits(&order, &meta, all, index),
                "at {index}: before the book, in a book that ends, or after its end"
            );
        }
        // The same book without its end: anywhere after the row that opens it.
        let open: Vec<u64> = order[..4].to_vec();
        assert!(!book_end_fits(&open, &meta, all, 0), "before the book");
        for index in 1..=open.len() {
            assert!(book_end_fits(&open, &meta, all, index), "at {index}");
        }
        // A trashed book opens nothing, and a trashed end closes nothing.
        let book = order[0];
        assert!(!book_end_fits(&open, &meta, |id| id != book, open.len()));
        let end = order[4];
        assert!(book_end_fits(&order, &meta, |id| id != end, 4));
        // No book at all.
        assert!(!book_end_fits(&[], &meta, all, 0));
    }

    /// Books do not nest: the row that opens the next book ends the one before it, as
    /// the word count and the export read them. So a book whose end is in the trash is
    /// open up to the next book's first row and no further, and an End of Book placed
    /// after a later book's own end would end nothing.
    #[test]
    fn a_book_end_ends_the_book_it_is_in_and_never_one_before_it() {
        // A(1) [ch 2], its end (3) trashed; B(4) [ch 5] end 6; C(7) [ch 8], no end.
        let rows: Vec<(u64, i64, BinderItemSubRole)> = vec![
            (1, 0, Book),
            (2, 1, ChapterScene),
            (3, 1, BookEnd),
            (4, 0, Book),
            (5, 1, ChapterScene),
            (6, 1, BookEnd),
            (7, 0, Book),
            (8, 1, ChapterScene),
        ];
        let order: Vec<u64> = rows.iter().map(|r| r.0).collect();
        let meta: ItemMeta = rows
            .into_iter()
            .map(|(id, ind, sr)| (id, (Item, ind, sr)))
            .collect();
        let live = |id: u64| id != 3;
        let fits = |order: &[u64], index: usize| book_end_fits(order, &meta, live, index);

        // Two books: A is open from its first row to B's, and nowhere after.
        let two = &order[..6];
        assert_eq!(
            (0..=two.len())
                .filter(|i| fits(two, *i))
                .collect::<Vec<_>>(),
            vec![1, 2, 3],
            "inside A only: B ends already, and nothing is open after its end"
        );
        // Three books: A as before, and C, which has no end, up to the binder's end.
        assert_eq!(
            (0..=order.len())
                .filter(|i| fits(&order, *i))
                .collect::<Vec<_>>(),
            vec![1, 2, 3, 7, 8]
        );
        // With A's end back, only C can be given one.
        assert_eq!(
            (0..=order.len())
                .filter(|i| book_end_fits(&order, &meta, |_| true, *i))
                .collect::<Vec<_>>(),
            vec![7, 8]
        );
    }

    #[test]
    fn outdent_stops_at_the_top_level() {
        assert_eq!(outdent_target(3), 2);
        assert_eq!(outdent_target(0), 0);
    }

    /// A book offers its End of Book until it holds one, wherever in it the anchor is.
    #[test]
    fn a_book_offers_one_end_and_no_second() {
        let (order, meta) = fixture(); // Book(0) [ Chapter(1) [ Scene, Scene ], BookEnd(1) ]
        for pos in 0..order.len() {
            let mut recs =
                skribisto_model::recommendations(&common::entities::BinderItemRole::Folder, &Book);
            assert!(recs.iter().any(|r| r.create_type.closes_book()));
            gate_book_end(&order, &meta, |_| true, pos, &mut recs);
            assert!(
                !recs.iter().any(|r| r.create_type.closes_book()),
                "from row {pos}: the book already ends"
            );
        }
        // Without its end, the book offers one again.
        let open: Vec<u64> = order[..4].to_vec();
        let mut recs =
            skribisto_model::recommendations(&common::entities::BinderItemRole::Folder, &Book);
        gate_book_end(&open, &meta, |_| true, 0, &mut recs);
        assert!(recs.iter().any(|r| r.create_type.closes_book()));
        // Outside any book there is nothing to gate against.
        assert_eq!(enclosing_book(&[9], &meta, 0), Option::None);
    }
    use super::*;
    use common::entities::BinderItemRole::Item;
    use common::entities::BinderItemSubRole::*;

    /// `Book(0) [ ChapterScene(1) [ Scene(2), Scene(2) ], BookEnd(1) ]`
    ///
    /// Every row is `role = Item` — this fixture exercises the pure indent/sub_role
    /// walk, which does not care which role a row carries. `go_targets_in`'s own tests
    /// below use a separate, mixed-role fixture, since Chapter identity is exactly the
    /// one place role matters.
    fn fixture() -> (Vec<u64>, ItemMeta) {
        let rows: Vec<(u64, i64, BinderItemSubRole)> = vec![
            (1, 0, Book),
            (2, 1, ChapterScene),
            (3, 2, Scene),
            (4, 2, Scene),
            (5, 1, BookEnd),
        ];
        let order = rows.iter().map(|r| r.0).collect();
        let meta = rows
            .into_iter()
            .map(|(id, ind, sr)| (id, (Item, ind, sr)))
            .collect();
        (order, meta)
    }

    #[test]
    fn sibling_lands_after_the_whole_subtree() {
        let (order, meta) = fixture();
        // Sibling of the chapter (pos 1, indent 1) → after both its scenes (index 4).
        assert_eq!(
            insertion_point_for_item(&order, &meta, 1, 1, Relation::Sibling),
            (4, 1)
        );
    }

    #[test]
    fn child_nests_inside_and_keeps_book_end_last() {
        let (order, meta) = fixture();
        // Child of the chapter → indent 2, after its last scene.
        assert_eq!(
            insertion_point_for_item(&order, &meta, 1, 1, Relation::Child),
            (4, 2)
        );
        // Child of the book → indent 1, but *before* the trailing BookEnd.
        assert_eq!(
            insertion_point_for_item(&order, &meta, 0, 0, Relation::Child),
            (4, 1),
            "a book's BookEnd must stay last"
        );
    }

    #[test]
    fn parent_sibling_closes_the_enclosing_chapter() {
        let (order, meta) = fixture();
        // ParentSibling of a scene (pos 2, indent 2) → sibling of its chapter, i.e.
        // after the chapter's whole subtree, at the chapter's indent.
        assert_eq!(
            insertion_point_for_item(&order, &meta, 2, 2, Relation::ParentSibling),
            (4, 1)
        );
    }

    /// A leaf anchor with nothing nested under it: its subtree is just itself.
    #[test]
    fn leaf_sibling_lands_immediately_after() {
        let (order, meta) = fixture();
        assert_eq!(
            insertion_point_for_item(&order, &meta, 2, 2, Relation::Sibling),
            (3, 2)
        );
    }

    // ── `go_targets_in` (the Go menu's traversal) ───────────────────────────

    use common::entities::BinderItemRole::Folder;

    /// A mixed-role stream, deliberately crossing chapter/part/book boundaries and
    /// covering both chapter encodings:
    ///
    /// `id1 Folder/Book(0), id2 Item/ChapterScene(1) [flat chapter],
    /// id3 Item/Scene(2), id4 Item/Scene(2),
    /// id5 Folder/ChapterScene(1) [chapter folder], id6 Item/Scene(2) [its child],
    /// id7 Item/Note(1), id8 Item/BookEnd(0)`
    fn go_fixture() -> (Vec<u64>, ItemMeta) {
        let rows: Vec<(u64, BinderItemRole, i64, BinderItemSubRole)> = vec![
            (1, Folder, 0, Book),
            (2, Item, 1, ChapterScene),
            (3, Item, 2, Scene),
            (4, Item, 2, Scene),
            (5, Folder, 1, ChapterScene),
            (6, Item, 2, Scene),
            (7, Item, 1, Note),
            (8, Item, 0, BookEnd),
        ];
        let order = rows.iter().map(|r| r.0).collect();
        let meta = rows
            .into_iter()
            .map(|(id, role, ind, sr)| (id, (role, ind, sr)))
            .collect();
        (order, meta)
    }

    /// From the very first row (the Book), every Next answer is the first row of its
    /// kind found forward — crossing the chapter boundary at id2 to find id3's scene,
    /// and reaching all the way to id7 for the note. No Previous answer exists yet.
    #[test]
    fn from_the_first_row_every_next_target_is_the_first_of_its_kind() {
        let (order, meta) = go_fixture();
        let targets = go_targets_in(&order, &meta, 0);
        assert_eq!(targets.next_scene, Some(3));
        assert_eq!(targets.next_chapter, Some(2));
        assert_eq!(targets.next_note, Some(7));
        // `Option::None`, not bare `None`: this module's `use ...BinderItemSubRole::*`
        // glob-imports the `SubRole::None` variant, which shadows `Option::None`.
        assert_eq!(targets.prev_scene, Option::None);
        assert_eq!(targets.prev_chapter, Option::None);
        assert_eq!(targets.prev_note, Option::None);
    }

    /// From the middle (id4, the flat chapter's second scene): Previous answers look
    /// backward (id3 the sibling scene, id2 the flat chapter, no note yet), and Next
    /// answers cross into the *folder*-encoded chapter (id5) and its child (id6),
    /// proving both chapter encodings are found as `GoKind::Chapter` alike.
    #[test]
    fn from_the_middle_both_directions_resolve_independently() {
        let (order, meta) = go_fixture();
        let pos = order.iter().position(|&id| id == 4).unwrap();
        let targets = go_targets_in(&order, &meta, pos);
        assert_eq!(targets.prev_scene, Some(3));
        assert_eq!(targets.prev_chapter, Some(2));
        assert_eq!(
            targets.prev_note,
            Option::None,
            "no note lies before this position"
        );
        assert_eq!(
            targets.next_chapter,
            Some(5),
            "the folder-encoded chapter must be found exactly like the flat one"
        );
        assert_eq!(targets.next_scene, Some(6));
        assert_eq!(targets.next_note, Some(7));
    }

    /// From the last row (BookEnd): every Previous answer resolves, and — with
    /// **no wraparound** — every Next answer is `None`, matching the conventional
    /// Previous/Next behaviour rather than cycling back to the top.
    #[test]
    fn from_the_last_row_next_never_wraps_around() {
        let (order, meta) = go_fixture();
        let pos = order.len() - 1;
        let targets = go_targets_in(&order, &meta, pos);
        assert_eq!(targets.next_scene, Option::None);
        assert_eq!(targets.next_chapter, Option::None);
        assert_eq!(targets.next_note, Option::None);
        assert_eq!(targets.prev_scene, Some(6));
        assert_eq!(targets.prev_chapter, Some(5));
        assert_eq!(targets.prev_note, Some(7));
    }

    /// `GoTargets::get` is the one lookup both the menu mirrors and the actual jump
    /// share — pinned so the (kind, direction) → field mapping cannot silently drift.
    #[test]
    fn go_targets_get_maps_every_kind_and_direction() {
        let (order, meta) = go_fixture();
        let targets = go_targets_in(&order, &meta, 0);
        use skribisto_model::{GoDirection::*, GoKind::*};
        assert_eq!(targets.get(Scene, Next), targets.next_scene);
        assert_eq!(targets.get(Scene, Previous), targets.prev_scene);
        assert_eq!(targets.get(Chapter, Next), targets.next_chapter);
        assert_eq!(targets.get(Chapter, Previous), targets.prev_chapter);
        assert_eq!(targets.get(Note, Next), targets.next_note);
        assert_eq!(targets.get(Note, Previous), targets.prev_note);
    }

    // ── stream_append_point ──

    /// `(id, role, indent, sub_role)` rows into `(order, meta)`.
    fn binder(rows: &[(u64, BinderItemRole, i64, BinderItemSubRole)]) -> (Vec<u64>, ItemMeta) {
        let order = rows.iter().map(|r| r.0).collect();
        let meta = rows
            .iter()
            .map(|(id, role, ind, sr)| (*id, (role.clone(), *ind, sr.clone())))
            .collect();
        (order, meta)
    }

    /// The positions of `ids` in `order`: a stream's rows.
    fn positions(order: &[u64], ids: &[u64]) -> Vec<usize> {
        ids.iter()
            .filter_map(|id| order.iter().position(|x| x == id))
            .collect()
    }

    /// The case a tester hit: a Full Part whose last row is a scene. The new chapter
    /// closes the last chapter, inside the part, before the next part.
    #[test]
    fn a_chapter_added_to_a_part_follows_its_last_chapter() {
        let (order, meta) = binder(&[
            (1, Folder, 0, Book),
            (2, Folder, 1, Part),
            (3, Folder, 2, ChapterScene),
            (4, Item, 3, Scene),
            (5, Folder, 2, ChapterScene),
            (6, Item, 3, Scene),
            (7, Item, 3, Note),
            (8, Folder, 1, Part),
            (9, Item, 1, BookEnd),
        ]);
        let rows = positions(&order, &[3, 4, 5, 6]);
        assert_eq!(
            stream_append_point(
                &order,
                &meta,
                1,
                &rows,
                StreamLevel::Part,
                CreateType::Chapter,
                &ChapterScene
            ),
            (7, 2),
            "after the last chapter's scenes and notes, at chapter depth"
        );
    }

    /// Chapters beside their part, not under it: the child of the part would land
    /// before the first chapter. Flat chapters with their scenes at the same depth.
    #[test]
    fn a_chapter_added_to_a_flat_part_goes_after_its_last_scene() {
        let (order, meta) = binder(&[
            (1, Folder, 0, Part),
            (2, Item, 0, ChapterScene),
            (3, Item, 0, Scene),
            (4, Item, 0, ChapterScene),
            (5, Item, 0, Scene),
            (6, Folder, 0, Part),
        ]);
        let rows = positions(&order, &[2, 3, 4, 5]);
        assert_eq!(
            stream_append_point(
                &order,
                &meta,
                0,
                &rows,
                StreamLevel::Part,
                CreateType::Chapter,
                &ChapterScene
            ),
            (5, 0)
        );
    }

    /// A Full Book whose last part has no chapter yet: the chapter goes into that part.
    #[test]
    fn a_chapter_added_to_a_book_goes_into_its_empty_last_part() {
        let (order, meta) = binder(&[
            (1, Folder, 0, Book),
            (2, Folder, 1, Part),
            (3, Folder, 2, ChapterScene),
            (4, Item, 3, Scene),
            (5, Folder, 1, Part),
            (6, Item, 1, BookEnd),
        ]);
        let rows = positions(&order, &[2, 3, 4, 5]);
        assert_eq!(
            stream_append_point(
                &order,
                &meta,
                0,
                &rows,
                StreamLevel::Book,
                CreateType::Chapter,
                &ChapterScene
            ),
            (5, 2)
        );
    }

    /// A Full Chapter: the new scene follows the last one, at its depth.
    #[test]
    fn a_scene_added_to_a_chapter_follows_its_last_scene() {
        let (order, meta) = binder(&[
            (1, Folder, 1, ChapterScene),
            (2, Item, 2, Scene),
            (3, Item, 2, Scene),
            (4, Folder, 1, ChapterScene),
        ]);
        let rows = positions(&order, &[2, 3]);
        assert_eq!(
            stream_append_point(
                &order,
                &meta,
                0,
                &rows,
                StreamLevel::Chapter,
                CreateType::Scene,
                &Scene
            ),
            (3, 2)
        );
    }

    /// An empty stream: the container's child, which keeps a book's end marker last.
    #[test]
    fn an_empty_book_gets_its_first_chapter_before_its_end_marker() {
        let (order, meta) = binder(&[(1, Folder, 0, Book), (2, Item, 1, BookEnd)]);
        assert_eq!(
            stream_append_point(
                &order,
                &meta,
                0,
                &[],
                StreamLevel::Book,
                CreateType::Chapter,
                &ChapterScene
            ),
            (1, 1)
        );
    }

    /// Nesting that runs past the stream's end (the next part filed under the last
    /// chapter) cannot carry the new chapter into the next part.
    #[test]
    fn the_new_item_never_lands_past_the_stream_boundary() {
        let (order, meta) = binder(&[
            (1, Folder, 0, Part),
            (2, Folder, 1, ChapterScene),
            (3, Item, 2, Scene),
            (4, Folder, 2, Part),
            (5, Item, 3, Scene),
        ]);
        let rows = positions(&order, &[2, 3]);
        assert_eq!(
            stream_append_point(
                &order,
                &meta,
                0,
                &rows,
                StreamLevel::Part,
                CreateType::Chapter,
                &ChapterScene
            ),
            (3, 1)
        );
    }
}
