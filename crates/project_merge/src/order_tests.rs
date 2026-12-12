// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Tests for the order merge: one per rule and per question of the design, then property
//! tests over generated trees edited at random.

use super::*;
use common::entities::BinderItemSubRole as SR;
use proptest::prelude::*;

const B1: u128 = 1_000;
const B2: u128 = 1_001;
const B3: u128 = 1_002;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// A binder from `(uid, indent)` rows, every item plain.
fn list(binder: u128, rows: &[(u128, i64)]) -> BinderList {
    BinderList {
        binder: id(binder),
        items: rows
            .iter()
            .map(|&(u, indent)| Placed {
                uid: id(u),
                indent,
                kind: ItemKind::Plain,
            })
            .collect(),
    }
}

/// A binder from `(uid, indent, kind)` rows.
fn klist(binder: u128, rows: &[(u128, i64, ItemKind)]) -> BinderList {
    BinderList {
        binder: id(binder),
        items: rows
            .iter()
            .map(|&(u, indent, kind)| Placed {
                uid: id(u),
                indent,
                kind,
            })
            .collect(),
    }
}

fn uids(lists: &[BinderList]) -> BTreeSet<Uuid> {
    lists
        .iter()
        .flat_map(|l| l.items.iter().map(|p| p.uid))
        .collect()
}

/// The binders of both sides, mine's first.
fn binders_of(mine: &[BinderList], other: &[BinderList]) -> Vec<Uuid> {
    let mut out: Vec<Uuid> = Vec::new();
    for l in mine.iter().chain(other) {
        if !out.contains(&l.binder) {
            out.push(l.binder);
        }
    }
    out
}

/// What a caller would keep: what both sides have, and what either side added.
fn natural_keep(
    base: Option<&[BinderList]>,
    mine: &[BinderList],
    other: &[BinderList],
) -> BTreeSet<Uuid> {
    let m = uids(mine);
    let o = uids(other);
    let b = base.map(uids).unwrap_or_default();
    m.union(&o)
        .copied()
        .filter(|u| (m.contains(u) && o.contains(u)) || !b.contains(u))
        .collect()
}

fn merge_with(
    base: Option<&[BinderList]>,
    mine: &[BinderList],
    other: &[BinderList],
    keep: &BTreeSet<Uuid>,
    choices: &BTreeMap<Uuid, Side>,
) -> OrderOutcome {
    let binders = binders_of(mine, other);
    let kinds = BTreeMap::new();
    let input = OrderInput {
        base,
        mine,
        other,
        binders: &binders,
        keep,
        choices,
        kinds: &kinds,
    };
    let out = merge_order(&input);
    assert_eq!(outcome_faults(&input, &out), Vec::<String>::new());
    out
}

fn merge(base: Option<&[BinderList]>, mine: &[BinderList], other: &[BinderList]) -> OrderOutcome {
    let keep = natural_keep(base, mine, other);
    merge_with(base, mine, other, &keep, &BTreeMap::new())
}

/// One binder of the outcome as `(uid number, indent)` rows.
fn rows(out: &OrderOutcome, binder: u128) -> Vec<(u128, i64)> {
    out.binders
        .iter()
        .find(|l| l.binder == id(binder))
        .map(|l| {
            l.items
                .iter()
                .map(|p| (p.uid.as_u128(), p.indent))
                .collect()
        })
        .unwrap_or_default()
}

/// Where every item of `lists` hangs, read from the indents.
fn parents(lists: &[BinderList]) -> BTreeMap<Uuid, Place> {
    let mut out = BTreeMap::new();
    for l in lists {
        let mut open: Vec<(i64, Uuid)> = Vec::new();
        for p in &l.items {
            while open.last().is_some_and(|&(i, _)| i >= p.indent) {
                open.pop();
            }
            let place = match open.last() {
                Some(&(_, parent)) => Place::Under { parent },
                None => Place::Top { binder: l.binder },
            };
            out.insert(p.uid, place);
            open.push((p.indent, p.uid));
        }
    }
    out
}

/// `lists` restricted to `keep`: what is not kept is left out, and what hung under it
/// re-attaches to its nearest kept ancestor.
fn restrict(lists: &[BinderList], keep: &BTreeSet<Uuid>) -> Vec<BinderList> {
    lists
        .iter()
        .map(|l| {
            let mut open: Vec<(i64, i64)> = Vec::new();
            let mut items = Vec::new();
            for p in &l.items {
                while open.last().is_some_and(|&(i, _)| i >= p.indent) {
                    open.pop();
                }
                if keep.contains(&p.uid) {
                    let depth = open.last().map_or(0, |&(_, d)| d + 1);
                    items.push(Placed {
                        indent: depth,
                        ..*p
                    });
                    open.push((p.indent, depth));
                }
            }
            BinderList {
                binder: l.binder,
                items,
            }
        })
        .collect()
}

// ── The writing model's kinds ──────────────────────────────────────────────────

#[test]
fn a_kind_follows_the_sub_role_and_a_trashed_row_opens_nothing() {
    assert_eq!(ItemKind::of(&SR::Book, true), ItemKind::OpensBook);
    assert_eq!(ItemKind::of(&SR::BookBegin, true), ItemKind::OpensBook);
    assert_eq!(ItemKind::of(&SR::BookEnd, true), ItemKind::ClosesBook);
    assert_eq!(ItemKind::of(&SR::Part, true), ItemKind::OpensPart);
    assert_eq!(
        ItemKind::of(&SR::ChapterScene, true),
        ItemKind::OpensChapter
    );
    for sr in [SR::Scene, SR::Note, SR::Paratext, SR::None, SR::Text] {
        assert_eq!(ItemKind::of(&sr, true), ItemKind::Plain, "{sr:?}");
    }
    for sr in [SR::Book, SR::BookEnd, SR::Part, SR::ChapterScene] {
        assert_eq!(ItemKind::of(&sr, false), ItemKind::Plain, "trashed {sr:?}");
    }
}

// ── Rule 2: places as three-way scalars ────────────────────────────────────────

#[test]
fn nothing_changed_gives_the_same_lists() {
    let base = [list(B1, &[(1, 0), (2, 1), (3, 0)]), list(B2, &[(4, 0)])];
    let out = merge(Some(&base), &base, &base);
    assert_eq!(out.binders, base.to_vec());
    assert!(out.conflicts.is_empty() && out.notices.is_empty());
}

#[test]
fn a_move_by_one_side_is_followed() {
    // Base: F(0) [a] G(0). The other side moves a under G.
    let base = [list(B1, &[(1, 0), (2, 1), (3, 0)])];
    let other = [list(B1, &[(1, 0), (3, 0), (2, 1)])];
    let out = merge(Some(&base), &base, &other);
    assert_eq!(rows(&out, B1), vec![(1, 0), (3, 0), (2, 1)]);
    assert!(out.conflicts.is_empty());
}

#[test]
fn both_moving_one_item_to_different_parents_is_a_conflict_mine_by_default() {
    // Base: a(0) F(0) G(0). Mine puts a under F, the other under G.
    let base = [list(B1, &[(1, 0), (2, 0), (3, 0)])];
    let mine = [list(B1, &[(2, 0), (1, 1), (3, 0)])];
    let other = [list(B1, &[(2, 0), (3, 0), (1, 1)])];
    let out = merge(Some(&base), &mine, &other);
    assert_eq!(rows(&out, B1), vec![(2, 0), (1, 1), (3, 0)]);
    assert_eq!(
        out.conflicts,
        vec![MoveConflict {
            uid: id(1),
            base: Some(Place::Top { binder: id(B1) }),
            mine: Place::Under { parent: id(2) },
            other: Place::Under { parent: id(3) },
            chosen: Side::Mine,
        }]
    );

    // The writer chooses the other side's move.
    let keep = natural_keep(Some(&base), &mine, &other);
    let choices = BTreeMap::from([(id(1), Side::Other)]);
    let out = merge_with(Some(&base), &mine, &other, &keep, &choices);
    assert_eq!(rows(&out, B1), vec![(2, 0), (3, 0), (1, 1)]);
    assert_eq!(out.conflicts.len(), 1);
    assert_eq!(out.conflicts[0].chosen, Side::Other);
}

#[test]
fn the_same_move_on_both_sides_is_one_move() {
    let base = [list(B1, &[(1, 0), (2, 0)]), list(B2, &[(3, 0)])];
    let moved = [list(B1, &[(2, 0)]), list(B2, &[(3, 0), (1, 1)])];
    let out = merge(Some(&base), &moved, &moved);
    assert_eq!(out.binders, moved.to_vec());
    assert!(out.conflicts.is_empty() && out.notices.is_empty());
}

#[test]
fn a_parent_change_that_would_make_a_cycle_is_refused() {
    // Mine puts B under A; the other side puts A under B.
    let base = [list(B1, &[(1, 0), (2, 0)])];
    let mine = [list(B1, &[(1, 0), (2, 1)])];
    let other = [list(B1, &[(2, 0), (1, 1)])];
    let out = merge(Some(&base), &mine, &other);
    assert_eq!(rows(&out, B1), vec![(1, 0), (2, 1)]);
    assert_eq!(out.notices, vec![OrderNotice::CycleRefused { uid: id(1) }]);
    assert!(out.conflicts.is_empty());
}

// ── Rules 3 and 4: sibling order ───────────────────────────────────────────────

/// Mine reorders A B C to C A B, the other side to B A C. Mine moved C (its longest kept
/// run is A B); the other side moved B (its run is A C). C's position is mine's, B's is
/// the other side's, A stays: C first as mine says, B before A as the other side says.
#[test]
fn reorders_on_both_sides_keep_every_item_once_and_each_sides_move() {
    let base = [list(B1, &[(1, 0), (2, 0), (3, 0)])];
    let mine = [list(B1, &[(3, 0), (1, 0), (2, 0)])];
    let other = [list(B1, &[(2, 0), (1, 0), (3, 0)])];
    let out = merge(Some(&base), &mine, &other);
    assert_eq!(rows(&out, B1), vec![(3, 0), (2, 0), (1, 0)]);
    assert!(out.conflicts.is_empty());
    // Both sides moving the same item to different spots under one parent: mine wins.
    let other_moves_c = [list(B1, &[(1, 0), (3, 0), (2, 0)])];
    let out = merge(Some(&base), &mine, &other_moves_c);
    assert_eq!(rows(&out, B1), vec![(3, 0), (1, 0), (2, 0)]);
    assert!(out.conflicts.is_empty());
}

#[test]
fn two_sides_adding_after_the_same_scene_put_mine_first_each_in_its_own_order() {
    let base = [list(B1, &[(1, 0), (9, 0)])];
    let mine = [list(B1, &[(1, 0), (11, 0), (12, 0), (9, 0)])];
    let other = [list(B1, &[(1, 0), (21, 0), (22, 0), (9, 0)])];
    let out = merge(Some(&base), &mine, &other);
    assert_eq!(
        rows(&out, B1),
        vec![(1, 0), (11, 0), (12, 0), (21, 0), (22, 0), (9, 0)]
    );
    // Swapped, the other side's (now mine) come first: the only asymmetry.
    let out = merge(Some(&base), &other, &mine);
    assert_eq!(
        rows(&out, B1),
        vec![(1, 0), (21, 0), (22, 0), (11, 0), (12, 0), (9, 0)]
    );
}

#[test]
fn an_item_added_first_under_a_parent_goes_first_after_mines_own_first() {
    let base = [list(B1, &[(1, 0), (2, 1)])];
    let mine = [list(B1, &[(1, 0), (11, 1), (2, 1)])];
    let other = [list(B1, &[(1, 0), (21, 1), (2, 1)])];
    let out = merge(Some(&base), &mine, &other);
    assert_eq!(rows(&out, B1), vec![(1, 0), (11, 1), (21, 1), (2, 1)]);
}

#[test]
fn an_item_whose_predecessor_was_removed_goes_after_the_nearest_earlier_survivor() {
    // Base a b c; mine removes b; the other side adds n after b.
    let base = [list(B1, &[(1, 0), (2, 0), (3, 0)])];
    let mine = [list(B1, &[(1, 0), (3, 0)])];
    let other = [list(B1, &[(1, 0), (2, 0), (5, 0), (3, 0)])];
    let out = merge(Some(&base), &mine, &other);
    assert_eq!(rows(&out, B1), vec![(1, 0), (5, 0), (3, 0)]);
}

// ── Rule 5: children follow their parent ───────────────────────────────────────

#[test]
fn a_subtree_moved_to_another_binder_takes_the_other_sides_new_child_with_it() {
    let base = [list(B1, &[(1, 0), (2, 1), (3, 0)]), list(B2, &[(4, 0)])];
    let mine = [list(B1, &[(3, 0)]), list(B2, &[(4, 0), (1, 0), (2, 1)])];
    let other = [
        list(B1, &[(1, 0), (2, 1), (5, 1), (3, 0)]),
        list(B2, &[(4, 0)]),
    ];
    let out = merge(Some(&base), &mine, &other);
    assert_eq!(rows(&out, B1), vec![(3, 0)]);
    assert_eq!(rows(&out, B2), vec![(4, 0), (1, 0), (2, 1), (5, 1)]);
    assert!(out.conflicts.is_empty() && out.notices.is_empty());

    // The block arrived whole: the folder's subtree in the binder's own arithmetic.
    let b2 = &out.binders[1].items;
    let temp: HashMap<Uuid, u64> = b2.iter().zip(1u64..).map(|(p, n)| (p.uid, n)).collect();
    let order: Vec<u64> = b2.iter().map(|p| temp[&p.uid]).collect();
    let indent: HashMap<u64, i64> = b2.iter().map(|p| (temp[&p.uid], p.indent)).collect();
    let subtree = binder_ordering::subtree_of(&order, &indent, temp[&id(1)]);
    assert_eq!(subtree, vec![temp[&id(1)], temp[&id(2)], temp[&id(5)]]);
}

#[test]
fn a_child_moved_out_of_a_subtree_moved_elsewhere_stays_where_the_other_side_put_it() {
    // Base B1: F(0) [s1 s2] T(0). Mine moves F to B2; the other moves s2 under T.
    let base = [list(B1, &[(1, 0), (2, 1), (3, 1), (4, 0)]), list(B2, &[])];
    let mine = [list(B1, &[(4, 0)]), list(B2, &[(1, 0), (2, 1), (3, 1)])];
    let other = [list(B1, &[(1, 0), (2, 1), (4, 0), (3, 1)]), list(B2, &[])];
    let out = merge(Some(&base), &mine, &other);
    assert_eq!(rows(&out, B1), vec![(4, 0), (3, 1)]);
    assert_eq!(rows(&out, B2), vec![(1, 0), (2, 1)]);
    assert!(out.conflicts.is_empty());
}

// ── Rule 6: re-attaching under a removed parent ────────────────────────────────

#[test]
fn a_child_added_under_a_folder_the_other_side_removed_reattaches_to_the_nearest_kept_ancestor() {
    // Base: G(0) [F(1) [x(2)]]. Mine removed F with x. The other side added c under F.
    let base = [list(B1, &[(1, 0), (2, 1), (3, 2)])];
    let mine = [list(B1, &[(1, 0)])];
    let other = [list(B1, &[(1, 0), (2, 1), (3, 2), (4, 2)])];

    // The caller did not keep the folder: c goes under G, one level up.
    let keep = BTreeSet::from([id(1), id(4)]);
    let out = merge_with(Some(&base), &mine, &other, &keep, &BTreeMap::new());
    assert_eq!(rows(&out, B1), vec![(1, 0), (4, 1)]);

    // The caller kept the folder because it has a new child: both come back.
    let keep = BTreeSet::from([id(1), id(2), id(4)]);
    let out = merge_with(Some(&base), &mine, &other, &keep, &BTreeMap::new());
    assert_eq!(rows(&out, B1), vec![(1, 0), (2, 1), (4, 2)]);
}

#[test]
fn an_item_moved_by_mine_and_deleted_by_the_other_does_not_come_back() {
    // Mine moves c (with its child d) first; the other side deletes c and d.
    let base = [list(B1, &[(1, 0), (2, 0), (3, 0), (4, 1)])];
    let mine = [list(B1, &[(3, 0), (4, 1), (1, 0), (2, 0)])];
    let other = [list(B1, &[(1, 0), (2, 0)])];
    let out = merge(Some(&base), &mine, &other);
    assert_eq!(rows(&out, B1), vec![(1, 0), (2, 0)]);

    // A child the caller kept (say, edited on mine) re-attaches to the top.
    let keep = BTreeSet::from([id(1), id(2), id(4)]);
    let out = merge_with(Some(&base), &mine, &other, &keep, &BTreeMap::new());
    assert_eq!(rows(&out, B1), vec![(4, 0), (1, 0), (2, 0)]);
}

// ── Rule 7: no base ────────────────────────────────────────────────────────────

#[test]
fn without_a_base_mine_is_kept_and_the_other_sides_new_items_follow_their_predecessors() {
    let mine = [list(B1, &[(1, 0), (2, 0), (3, 0)])];
    let other = [list(B1, &[(3, 0), (1, 0), (5, 0), (6, 1), (2, 0)])];
    let out = merge(None, &mine, &other);
    assert_eq!(rows(&out, B1), vec![(1, 0), (5, 0), (6, 1), (2, 0), (3, 0)]);
    assert_eq!(
        out.notices,
        vec![OrderNotice::OrderKeptMine { binder: id(B1) }]
    );
    assert!(out.conflicts.is_empty());

    // Same order and parentage for the common items: nothing to say.
    let other = [list(B1, &[(1, 0), (5, 0), (2, 0), (3, 0)])];
    let out = merge(None, &mine, &other);
    assert_eq!(rows(&out, B1), vec![(1, 0), (5, 0), (2, 0), (3, 0)]);
    assert!(out.notices.is_empty());

    // A different parent is a different standing too.
    let other = [list(B1, &[(1, 0), (2, 1), (3, 0)])];
    let out = merge(None, &mine, &other);
    assert_eq!(rows(&out, B1), vec![(1, 0), (2, 0), (3, 0)]);
    assert_eq!(
        out.notices,
        vec![OrderNotice::OrderKeptMine { binder: id(B1) }]
    );
}

// ── Rule 8: the writing model ──────────────────────────────────────────────────

use ItemKind::{ClosesBook as End, OpensBook as Book, OpensChapter as Ch, Plain as Sc};

/// The other side moves scene s1 to the end of chapter C2. Mine adds chapter C3 after the
/// last scene. By rule 4, mine's C3 comes first, so s1 would read in C3, where no side had
/// it: the binder keeps mine's order and says so.
#[test]
fn a_scene_pushed_into_a_chapter_no_side_had_it_in_makes_the_binder_keep_mines_order() {
    let base = [klist(
        B1,
        &[
            (1, 0, Ch),
            (11, 0, Sc),
            (12, 0, Sc),
            (2, 0, Ch),
            (21, 0, Sc),
        ],
    )];
    let mine = [klist(
        B1,
        &[
            (1, 0, Ch),
            (11, 0, Sc),
            (12, 0, Sc),
            (2, 0, Ch),
            (21, 0, Sc),
            (3, 0, Ch),
        ],
    )];
    let other = [klist(
        B1,
        &[
            (1, 0, Ch),
            (12, 0, Sc),
            (2, 0, Ch),
            (21, 0, Sc),
            (11, 0, Sc),
        ],
    )];
    let out = merge(Some(&base), &mine, &other);
    assert_eq!(rows(&out, B1), rows_of(&mine[0]));
    assert_eq!(
        out.notices,
        vec![OrderNotice::ModelKeptMine {
            binder: id(B1),
            moved: vec![id(11)],
        }]
    );
}

fn rows_of(l: &BinderList) -> Vec<(u128, i64)> {
    l.items
        .iter()
        .map(|p| (p.uid.as_u128(), p.indent))
        .collect()
}

/// Mine ends the book after the last scene; the other side adds a chapter after that same
/// scene. Mine's marker comes first, so the chapter falls outside the book, and mine's own
/// order cannot avoid it either: the writer is told which item.
#[test]
fn a_chapter_pushed_past_the_book_end_is_reported() {
    let base = [klist(B1, &[(1, 0, Book), (2, 0, Ch), (3, 0, Sc)])];
    let mine = [klist(
        B1,
        &[(1, 0, Book), (2, 0, Ch), (3, 0, Sc), (4, 0, End)],
    )];
    let other = [klist(
        B1,
        &[(1, 0, Book), (2, 0, Ch), (3, 0, Sc), (5, 0, Ch)],
    )];
    let out = merge(Some(&base), &mine, &other);
    assert_eq!(rows(&out, B1), vec![(1, 0), (2, 0), (3, 0), (4, 0), (5, 0)]);
    assert_eq!(
        out.notices,
        vec![OrderNotice::ReadingChanged {
            binder: id(B1),
            items: vec![id(5)],
        }]
    );
}

/// Folders and indents do not feed the reading: moving a chapter folder with its scenes
/// keeps every scene in its chapter, so nothing is said.
#[test]
fn a_chapter_folder_moved_with_its_scenes_reads_the_same() {
    let base = [klist(
        B1,
        &[
            (1, 0, Book),
            (2, 1, Ch),
            (21, 2, Sc),
            (3, 1, Ch),
            (31, 2, Sc),
            (9, 1, End),
        ],
    )];
    let other = [klist(
        B1,
        &[
            (1, 0, Book),
            (3, 1, Ch),
            (31, 2, Sc),
            (2, 1, Ch),
            (21, 2, Sc),
            (9, 1, End),
        ],
    )];
    let out = merge(Some(&base), &base, &other);
    assert_eq!(out.binders, other.to_vec());
    assert!(out.notices.is_empty());
}

/// The kinds the caller gives win over each side's: a scene promoted to a chapter on the
/// other side reads as a chapter in the merged binder.
#[test]
fn the_merged_kind_is_the_callers() {
    let base = [klist(B1, &[(1, 0, Sc), (2, 0, Sc)])];
    let other = [klist(B1, &[(1, 0, Ch), (2, 0, Sc)])];
    let binders = [id(B1)];
    let keep = uids(&base);
    let kinds = BTreeMap::from([(id(1), Ch)]);
    let out = merge_order(&OrderInput {
        base: Some(&base),
        mine: &base,
        other: &other,
        binders: &binders,
        keep: &keep,
        choices: &BTreeMap::new(),
        kinds: &kinds,
    });
    assert_eq!(out.binders[0].items[0].kind, Ch);
    assert!(out.notices.is_empty());
}

// ── Homes, duplicates, indents ─────────────────────────────────────────────────

#[test]
fn an_item_whose_binder_is_gone_on_every_side_goes_last_in_the_first_binder() {
    let mine = [list(B1, &[(1, 0)]), list(B3, &[(7, 0), (8, 1)])];
    let binders = [id(B1)];
    let keep = BTreeSet::from([id(1), id(7), id(8)]);
    let out = merge_order(&OrderInput {
        base: Some(&mine),
        mine: &mine,
        other: &mine,
        binders: &binders,
        keep: &keep,
        choices: &BTreeMap::new(),
        kinds: &BTreeMap::new(),
    });
    assert_eq!(rows(&out, B1), vec![(1, 0), (7, 0), (8, 1)]);
    assert_eq!(out.notices, vec![OrderNotice::NoBinder { uid: id(7) }]);
}

#[test]
fn an_item_another_side_moved_into_a_binder_mine_removed_follows_the_other_side() {
    let base = [list(B1, &[(1, 0)]), list(B2, &[(2, 0)])];
    let mine = [list(B1, &[(1, 0)]), list(B2, &[(2, 0)])];
    let other = [list(B1, &[]), list(B2, &[(2, 0), (1, 1)])];
    let out = merge(Some(&base), &mine, &other);
    assert_eq!(rows(&out, B1), vec![]);
    assert_eq!(rows(&out, B2), vec![(2, 0), (1, 1)]);
}

#[test]
fn indents_are_written_as_depths_without_changing_the_tree() {
    // A jump of two levels and a first row below the top: same parents, depths 0 and 1.
    let odd = [list(B1, &[(1, 2), (2, 4), (3, 3), (4, 0)])];
    let out = merge(None, &odd, &odd);
    assert_eq!(rows(&out, B1), vec![(1, 0), (2, 1), (3, 1), (4, 0)]);
    assert_eq!(parents(&out.binders), parents(&odd));
}

#[test]
fn a_binder_listed_twice_gets_its_items_once() {
    let mine = [list(B1, &[(1, 0)])];
    let binders = [id(B1), id(B1)];
    let keep = uids(&mine);
    let out = merge_order(&OrderInput {
        base: None,
        mine: &mine,
        other: &mine,
        binders: &binders,
        keep: &keep,
        choices: &BTreeMap::new(),
        kinds: &BTreeMap::new(),
    });
    assert_eq!(out.binders[0].items.len(), 1);
    assert!(out.binders[1].items.is_empty());
}

#[test]
fn without_any_binder_every_kept_item_is_reported() {
    let mine = [list(B1, &[(1, 0)])];
    let keep = uids(&mine);
    let out = merge_order(&OrderInput {
        base: None,
        mine: &mine,
        other: &mine,
        binders: &[],
        keep: &keep,
        choices: &BTreeMap::new(),
        kinds: &BTreeMap::new(),
    });
    assert!(out.binders.is_empty());
    assert_eq!(out.notices, vec![OrderNotice::NoBinder { uid: id(1) }]);
}

// ── Symmetry ───────────────────────────────────────────────────────────────────

/// With no conflict and no shared spot, swapping the sides changes nothing at all.
#[test]
fn moves_on_different_items_merge_the_same_either_way() {
    let base = [list(B1, &[(1, 0), (2, 0), (3, 0), (4, 0)])];
    // Mine puts 4 under 1; the other side puts 2 after 3.
    let mine = [list(B1, &[(1, 0), (4, 1), (2, 0), (3, 0)])];
    let other = [list(B1, &[(1, 0), (3, 0), (2, 0), (4, 0)])];
    let a = merge(Some(&base), &mine, &other);
    let b = merge(Some(&base), &other, &mine);
    assert_eq!(a.binders, b.binders);
    assert_eq!(rows(&a, B1), vec![(1, 0), (4, 1), (3, 0), (2, 0)]);
}

// ── Property tests ─────────────────────────────────────────────────────────────

/// A binder tree to edit: each place's children, in order.
#[derive(Clone, Debug)]
struct Tree {
    binders: Vec<Uuid>,
    kids: BTreeMap<Place, Vec<Uuid>>,
}

/// One edit: `(what, a, b, c)`, where `what` is 0 add, 1 move, 2 remove, and `a`, `b`, `c`
/// pick the item, the target and the position modulo what exists.
type Op = (u8, u16, u16, u16);

impl Tree {
    fn new() -> Self {
        Tree {
            binders: vec![id(B1), id(B2)],
            kids: BTreeMap::new(),
        }
    }

    fn lists(&self) -> Vec<BinderList> {
        self.binders
            .iter()
            .map(|&binder| {
                let mut items = Vec::new();
                let mut stack: Vec<(Uuid, i64)> = Vec::new();
                if let Some(top) = self.kids.get(&Place::Top { binder }) {
                    stack.extend(top.iter().rev().map(|u| (*u, 0)));
                }
                while let Some((uid, depth)) = stack.pop() {
                    items.push(Placed {
                        uid,
                        indent: depth,
                        kind: ItemKind::Plain,
                    });
                    if let Some(k) = self.kids.get(&Place::Under { parent: uid }) {
                        stack.extend(k.iter().rev().map(|u| (*u, depth + 1)));
                    }
                }
                BinderList { binder, items }
            })
            .collect()
    }

    fn items(&self) -> Vec<Uuid> {
        self.lists()
            .iter()
            .flat_map(|l| l.items.iter().map(|p| p.uid))
            .collect()
    }

    fn subtree(&self, root: Uuid) -> HashSet<Uuid> {
        let mut out = HashSet::from([root]);
        let mut pending = vec![root];
        while let Some(u) = pending.pop() {
            for &c in self
                .kids
                .get(&Place::Under { parent: u })
                .into_iter()
                .flatten()
            {
                out.insert(c);
                pending.push(c);
            }
        }
        out
    }

    fn targets(&self, exclude: &HashSet<Uuid>) -> Vec<Place> {
        let mut out: Vec<Place> = self
            .binders
            .iter()
            .map(|&binder| Place::Top { binder })
            .collect();
        out.extend(
            self.items()
                .into_iter()
                .filter(|u| !exclude.contains(u))
                .map(|parent| Place::Under { parent }),
        );
        out
    }

    fn detach(&mut self, uid: Uuid) {
        for list in self.kids.values_mut() {
            list.retain(|u| *u != uid);
        }
    }

    fn insert(&mut self, place: Place, at: u16, uid: Uuid) {
        let list = self.kids.entry(place).or_default();
        let at = usize::from(at) % (list.len() + 1);
        list.insert(at, uid);
    }

    fn apply(&mut self, op: Op, next: &mut u128) {
        let (what, a, b, c) = op;
        let items = self.items();
        match what % 3 {
            0 => {
                let targets = self.targets(&HashSet::new());
                let place = targets[usize::from(a) % targets.len()];
                self.insert(place, b, id(*next));
                *next += 1;
            }
            1 if !items.is_empty() => {
                let x = items[usize::from(a) % items.len()];
                let targets = self.targets(&self.subtree(x));
                let place = targets[usize::from(b) % targets.len()];
                self.detach(x);
                self.insert(place, c, x);
            }
            2 if !items.is_empty() => {
                let x = items[usize::from(a) % items.len()];
                for u in self.subtree(x) {
                    self.kids.remove(&Place::Under { parent: u });
                }
                self.detach(x);
            }
            _ => {}
        }
    }

    fn edited(&self, ops: &[Op], first_new: u128) -> Tree {
        let mut t = self.clone();
        let mut next = first_new;
        for &op in ops {
            t.apply(op, &mut next);
        }
        t
    }
}

fn base_tree() -> impl Strategy<Value = Tree> {
    prop::collection::vec((any::<u16>(), any::<u16>()), 1..10).prop_map(|adds| {
        let mut t = Tree::new();
        let mut next = 1;
        for (a, b) in adds {
            t.apply((0, a, b, 0), &mut next);
        }
        t
    })
}

fn edits() -> impl Strategy<Value = Vec<Op>> {
    prop::collection::vec((0u8..3, any::<u16>(), any::<u16>(), any::<u16>()), 0..6)
}

/// Run a merge over trees, with the binders the trees share.
fn merge_trees(
    base: Option<&Tree>,
    mine: &Tree,
    other: &Tree,
    keep: &BTreeSet<Uuid>,
    marked: bool,
) -> (OrderOutcome, Vec<String>) {
    // With `marked`, items carry book, part and chapter markers, so the writing model's
    // check and its fallback run too.
    let mark = |mut lists: Vec<BinderList>| {
        if marked {
            for p in lists.iter_mut().flat_map(|l| l.items.iter_mut()) {
                p.kind = match p.uid.as_u128() % 7 {
                    0 => ItemKind::OpensBook,
                    1 => ItemKind::ClosesBook,
                    2 => ItemKind::OpensPart,
                    3 | 4 => ItemKind::OpensChapter,
                    _ => ItemKind::Plain,
                };
            }
        }
        lists
    };
    let b = base.map(|t| mark(t.lists()));
    let m = mark(mine.lists());
    let o = mark(other.lists());
    let binders = mine.binders.clone();
    let kinds = BTreeMap::new();
    let choices = BTreeMap::new();
    let input = OrderInput {
        base: b.as_deref(),
        mine: &m,
        other: &o,
        binders: &binders,
        keep,
        choices: &choices,
        kinds: &kinds,
    };
    let out = merge_order(&input);
    let faults = outcome_faults(&input, &out);
    (out, faults)
}

/// Where `uid` hangs in `lists`, its parent replaced by its nearest kept ancestor.
fn kept_place(lists: &[BinderList], uid: Uuid, keep: &BTreeSet<Uuid>) -> Option<Place> {
    let p = parents(lists);
    let mut place = *p.get(&uid)?;
    while let Place::Under { parent } = place {
        if keep.contains(&parent) {
            break;
        }
        place = *p.get(&parent)?;
    }
    Some(place)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Rule 9, whatever the input: every kept uid once, nothing else, the first item of a
    /// binder at 0, no jump of more than one level. And rule 2: every item hangs where one
    /// of the two sides has it, unless a notice says why not.
    #[test]
    fn the_outcome_keeps_its_invariants(
        base in base_tree(),
        mine_ops in edits(),
        other_ops in edits(),
        drop in prop::collection::vec(any::<bool>(), 32),
        with_base in any::<bool>(),
        marked in any::<bool>(),
    ) {
        let mine = base.edited(&mine_ops, 100);
        let other = base.edited(&other_ops, 200);
        let all: BTreeSet<Uuid> = mine.items().into_iter().chain(other.items()).collect();
        let keep: BTreeSet<Uuid> = all
            .iter()
            .enumerate()
            .filter(|(i, _)| !drop[i % drop.len()] || i % 3 == 0)
            .map(|(_, u)| *u)
            .collect();
        let (out, faults) = merge_trees(with_base.then_some(&base), &mine, &other, &keep, marked);
        prop_assert_eq!(faults, Vec::<String>::new());

        let refused: HashSet<Uuid> = out
            .notices
            .iter()
            .filter_map(|n| match n {
                OrderNotice::CycleRefused { uid } | OrderNotice::NoBinder { uid } => Some(*uid),
                _ => None,
            })
            .collect();
        let got = parents(&out.binders);
        let (m, o) = (mine.lists(), other.lists());
        for uid in &keep {
            if refused.contains(uid) {
                continue;
            }
            let place = got.get(uid).copied();
            prop_assert!(
                place == kept_place(&m, *uid, &keep) || place == kept_place(&o, *uid, &keep),
                "{} hangs at {:?}, where no side has it", uid, place
            );
        }
    }

    /// merge(base, x, base) is x, restricted to what is kept; nothing to report.
    #[test]
    fn a_merge_with_an_unchanged_other_side_is_mine(
        base in base_tree(),
        ops in edits(),
        drop in prop::collection::vec(any::<bool>(), 16),
    ) {
        let x = base.edited(&ops, 100);
        let keep: BTreeSet<Uuid> = x.items().into_iter().collect();
        let (out, faults) = merge_trees(Some(&base), &x, &base, &keep, false);
        prop_assert_eq!(faults, Vec::<String>::new());
        prop_assert_eq!(&out.binders, &x.lists());
        prop_assert!(out.conflicts.is_empty() && out.notices.is_empty());

        let some: BTreeSet<Uuid> = keep
            .iter()
            .enumerate()
            .filter(|(i, _)| !drop[i % drop.len()])
            .map(|(_, u)| *u)
            .collect();
        let (out, _) = merge_trees(Some(&base), &x, &base, &some, false);
        prop_assert_eq!(&out.binders, &restrict(&x.lists(), &some));
        prop_assert!(out.conflicts.is_empty());
    }

    /// merge(base, base, x) is x; nothing to report.
    #[test]
    fn a_merge_with_an_unchanged_mine_is_the_other_side(base in base_tree(), ops in edits()) {
        let x = base.edited(&ops, 200);
        let keep: BTreeSet<Uuid> = x.items().into_iter().collect();
        let (out, faults) = merge_trees(Some(&base), &base, &x, &keep, false);
        prop_assert_eq!(faults, Vec::<String>::new());
        prop_assert_eq!(&out.binders, &x.lists());
        prop_assert!(out.conflicts.is_empty() && out.notices.is_empty());
    }

    /// merge(base, x, x) is x, and so is merge(none, x, x).
    #[test]
    fn the_same_change_on_both_sides_is_that_change(base in base_tree(), ops in edits()) {
        let x = base.edited(&ops, 100);
        let keep: BTreeSet<Uuid> = x.items().into_iter().collect();
        let (out, _) = merge_trees(Some(&base), &x, &x, &keep, false);
        prop_assert_eq!(&out.binders, &x.lists());
        prop_assert!(out.conflicts.is_empty() && out.notices.is_empty());
        let (out, _) = merge_trees(None, &x, &x, &keep, false);
        prop_assert_eq!(&out.binders, &x.lists());
        prop_assert!(out.conflicts.is_empty() && out.notices.is_empty());
    }

    /// Without a base, mine's items keep mine's parents and mine's order.
    #[test]
    fn without_a_base_mine_stands(base in base_tree(), mine_ops in edits(), other_ops in edits()) {
        let mine = base.edited(&mine_ops, 100);
        let other = base.edited(&other_ops, 200);
        let keep: BTreeSet<Uuid> = mine.items().into_iter().chain(other.items()).collect();
        let (out, faults) = merge_trees(None, &mine, &other, &keep, false);
        prop_assert_eq!(faults, Vec::<String>::new());
        prop_assert!(out.conflicts.is_empty());
        let got = parents(&out.binders);
        let want = parents(&mine.lists());
        for (uid, place) in &want {
            prop_assert_eq!(got.get(uid), Some(place));
        }
        let order: Vec<Uuid> = out
            .binders
            .iter()
            .flat_map(|l| l.items.iter().map(|p| p.uid))
            .filter(|u| want.contains_key(u))
            .collect();
        prop_assert_eq!(order, mine.items());
    }

    /// Symmetry: with no conflict and no refused cycle either way, swapping the sides gives
    /// every item the same parent. (Sibling order may differ where both sides put
    /// something at the same spot: mine's come first.)
    #[test]
    fn swapping_the_sides_gives_the_same_tree(
        base in base_tree(),
        mine_ops in edits(),
        other_ops in edits(),
    ) {
        let mine = base.edited(&mine_ops, 100);
        let other = base.edited(&other_ops, 200);
        let b = base.lists();
        let keep = natural_keep(Some(&b), &mine.lists(), &other.lists());
        let (one, _) = merge_trees(Some(&base), &mine, &other, &keep, false);
        let (two, _) = merge_trees(Some(&base), &other, &mine, &keep, false);
        let clean = |o: &OrderOutcome| {
            o.conflicts.is_empty()
                && !o.notices.iter().any(|n| matches!(n, OrderNotice::CycleRefused { .. }))
        };
        prop_assume!(clean(&one) && clean(&two));
        prop_assert_eq!(parents(&one.binders), parents(&two.binders));
    }

    /// The writing model never objects to a merge that is one side's lists: whatever
    /// markers the items carry, taking x whole reads exactly as x did.
    #[test]
    fn one_sides_lists_never_misread(base in base_tree(), ops in edits()) {
        let x = base.edited(&ops, 100);
        let keep: BTreeSet<Uuid> = x.items().into_iter().collect();
        for (mine, other) in [(&x, &base), (&base, &x), (&x, &x)] {
            let (out, faults) = merge_trees(Some(&base), mine, other, &keep, true);
            prop_assert_eq!(faults, Vec::<String>::new());
            prop_assert!(out.notices.is_empty(), "{:?}", out.notices);
            prop_assert_eq!(parents(&out.binders), parents(&x.lists()));
        }
    }

    /// No conflict is reported when only one side moved anything, whichever side.
    #[test]
    fn one_side_moving_alone_never_conflicts(base in base_tree(), ops in edits()) {
        let x = base.edited(&ops, 100);
        let b = base.lists();
        let keep = natural_keep(Some(&b), &x.lists(), &b);
        let (one, _) = merge_trees(Some(&base), &x, &base, &keep, false);
        let (two, _) = merge_trees(Some(&base), &base, &x, &keep, false);
        prop_assert!(one.conflicts.is_empty() && two.conflicts.is_empty());
        prop_assert_eq!(&one.binders, &two.binders);
    }
}

/// The writing model's check refuses the merged order of a binder, which then
/// keeps the project's. An item the project has under a parent that the copy
/// moved to another binder keeps the place the merge gave it (one the copy
/// has), not a place under a further ancestor where neither file has it.
#[test]
fn an_item_whose_parent_went_to_another_binder_keeps_a_place_one_side_has() {
    let mut kids = BTreeMap::new();
    kids.insert(Place::Top { binder: id(0x3e8) }, vec![id(5), id(2)]);
    kids.insert(Place::Top { binder: id(0x3e9) }, vec![id(1)]);
    kids.insert(Place::Under { parent: id(2) }, vec![id(4), id(3)]);
    kids.insert(Place::Under { parent: id(3) }, vec![id(7), id(6)]);
    let base = Tree {
        binders: vec![id(0x3e8), id(0x3e9)],
        kids,
    };
    // Mine adds two items and removes 5; the copy moves 3 to the other
    // binder and 7 under 5.
    let mine = base.edited(
        &[(0, 22977, 2635, 0), (0, 0, 7449, 0), (2, 53307, 0, 0)],
        100,
    );
    let other = base.edited(&[(1, 11582, 1170, 0), (1, 20514, 41539, 0)], 200);
    let keep: BTreeSet<Uuid> = mine.items().into_iter().chain(other.items()).collect();
    let (out, faults) = merge_trees(Some(&base), &mine, &other, &keep, true);
    assert_eq!(faults, Vec::<String>::new());
    let got = parents(&out.binders);
    let (m, o) = (mine.lists(), other.lists());
    let place = got.get(&id(7)).copied();
    assert!(
        place == kept_place(&m, id(7), &keep) || place == kept_place(&o, id(7), &keep),
        "7 hangs at {place:?}, where no side has it"
    );
}
