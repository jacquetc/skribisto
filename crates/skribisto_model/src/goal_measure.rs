// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! "How many manuscript words are under this item?", asked once, answered here.
//!
//! Several surfaces need that number (the Inspector's readout, a per-item milestone's
//! progress, the Book's informational target total, the weights a target distribution
//! uses, and the `progress_management::measure_item` use case), and the app has a
//! history of surfaces each deriving their own and quietly disagreeing. This is the one
//! walk. It moved here from `teksilo_ui`'s `goals::measure`, which now reads the store
//! and calls in.
//!
//! **The admission gate is `counts_prose && activated && is_exportable`, per item, with no
//! cascade**, byte for byte what `progress_management::count_words` uses, and what
//! [`crate::compile::push_swept`] uses when resolving an export scope. A non-exportable
//! *chapter folder* does not exclude the scenes inside it; each row answers for itself.
//! Getting this wrong would make a goal bar disagree with the export it measures.
//!
//! **Counting method.** The caller passes the method its own surface displays with, so a
//! bar never contradicts the number printed beside it. Each item is counted by its own
//! language, or by the Work's when it names none ([`crate::counting::item_method`]), the
//! rule `progress_management::count_words` sums by too.
//!
//! **Which row.** An item is meant to hold one row of scene prose. Where a file gives it
//! several, its prose is the first of them in the item's own order, the row an editor
//! opens and the export writes, and the others count nowhere: see [`prose_row`], which
//! every count takes its row from.
//!
//! Pure: the caller fetches the binder rows and the prose, and this computes.

use std::collections::HashMap;

use common::entities::{BinderItemRole, BinderItemSubRole, GoalUnit};

use crate::counting::{self, CountingMethodSetting};

/// The row holding an item's scene prose, among `rows`, the rows the item holds in its
/// own order: the first of the scene-prose role. None when the item has no such row,
/// or when that row is switched off, which counts nothing.
///
/// `is_scene_prose` answers, for a row, whether it has that role and whether it is
/// activated. One rule for the per-item figure, the totals of a subtree and the
/// project total, which once took the first row, the last and the sum of all.
pub fn prose_row<T>(
    rows: impl IntoIterator<Item = T>,
    is_scene_prose: impl Fn(&T) -> (bool, bool),
) -> Option<T> {
    rows.into_iter()
        .map(|row| (is_scene_prose(&row), row))
        .find(|((of_role, _), _)| *of_role)
        .and_then(|((_, activated), row)| activated.then_some(row))
}
use crate::{compile, counts_prose};

/// A length, in both units at once.
///
/// Both are always computed (the counter produces them together), so a surface can show
/// the unit its project asked for without a second walk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub words: usize,
    /// Characters **including spaces**: every character convention that is an industry
    /// standard counts them (a German Normseite is 1500 *inkl. Leerzeichen*, a French
    /// feuillet 1500 *signes espaces compris*, a 原稿用紙 sheet 400 squares including the
    /// blank ones). Characters without spaces is never a target unit.
    pub chars: usize,
}

impl Counts {
    /// The number this project's unit asks for.
    pub fn by(&self, unit: &GoalUnit) -> usize {
        match unit {
            GoalUnit::Words => self.words,
            GoalUnit::Characters => self.chars,
        }
    }
}

/// What one item and its subtree measure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Measured {
    /// This row's *own* scene prose, or `None` when its `(role, sub_role)` carries none.
    ///
    /// `None` is "no prose slot here", `Some(0)` is "prose-bearing and empty". Unaffected
    /// by `is_exportable`: an excluded scene still has a length.
    pub own: Option<Counts>,
    /// This row plus its whole subtree, under the manuscript gate above. What a container's
    /// target is measured against.
    pub subtree: Counts,
    /// Sum of the **descendants'** targets (never the row's own), across manuscript rows
    /// only, in the unit the measurement was asked for. Purely informational: a
    /// container's target is never derived from its children.
    pub descendant_goal_total: i64,
    /// How many descendants contributed to `descendant_goal_total`.
    pub descendant_goal_items: usize,
}

/// One binder row, as the walk needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeasureRow {
    /// The binder listing the row: indents are scoped per binder.
    pub binder: u64,
    pub id: u64,
    pub role: BinderItemRole,
    pub sub_role: BinderItemSubRole,
    pub indent: i64,
    pub activated: bool,
    pub is_exportable: bool,
    pub dict_language: Vec<String>,
    pub word_count_goal: i64,
    pub char_count_goal: i64,
}

/// One immediate child a target can be distributed to, without its on-screen name (which
/// the caller words).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChildSpan {
    /// The child's position in the flat row list.
    pub index: usize,
    pub id: u64,
    /// Its current target in the project's unit (`0` = none).
    pub goal: i64,
    /// Manuscript length under it, the default distribution weight.
    pub subtree: Counts,
    /// Manuscript rows under it (including itself), at least one: the fallback weight when
    /// nothing is written yet.
    pub subtree_rows: usize,
}

/// The contiguous descendants of `item_id` in `flat` (every Work's binders, binder-major,
/// each in its stored order): every following row deeper than it, stopping at the first
/// row back at its level or shallower, **or at the first row of a different binder**,
/// because indents are scoped per binder and the flat stream has no separator.
///
/// **Trashed rows are kept**: filtering them first would let a subtree run past a trashed
/// container into rows that are not its descendants. They are dropped at counting time.
pub fn descendants(flat: &[MeasureRow], item_id: u64) -> Option<(&MeasureRow, &[MeasureRow])> {
    let pos = flat.iter().position(|row| row.id == item_id)?;
    let root = &flat[pos];
    let after = &flat[pos + 1..];
    let end = after
        .iter()
        .position(|row| row.indent <= root.indent || row.binder != root.binder)
        .unwrap_or(after.len());
    Some((root, &after[..end]))
}

/// Does this row's prose count toward a manuscript total? Per item, never inherited.
pub fn counted(row: &MeasureRow) -> bool {
    row.activated && row.is_exportable && counts_prose(&row.role, &row.sub_role)
}

/// This item's target in `unit`: one of the two fields, chosen by the project's setting
/// and never converted into the other.
pub fn goal_in(row: &MeasureRow, unit: &GoalUnit) -> i64 {
    match unit {
        GoalUnit::Words => row.word_count_goal,
        GoalUnit::Characters => row.char_count_goal,
    }
}

/// The rows of `item_id`'s measurement whose scene prose [`measure`] reads: the root when
/// it carries prose, and every counted descendant. For a caller fetching the prose in one
/// batch.
pub fn prose_rows_for_measure(flat: &[MeasureRow], item_id: u64) -> Vec<u64> {
    let Some((root, kids)) = descendants(flat, item_id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if counts_prose(&root.role, &root.sub_role) {
        out.push(root.id);
    }
    out.extend(kids.iter().filter(|row| counted(row)).map(|row| row.id));
    out
}

/// The rows of `item_id`'s children whose scene prose [`children`] reads.
pub fn prose_rows_for_children(flat: &[MeasureRow], item_id: u64) -> Vec<u64> {
    let Some((_, kids)) = descendants(flat, item_id) else {
        return Vec::new();
    };
    kids.iter()
        .filter(|row| counted(row))
        .map(|row| row.id)
        .collect()
}

/// One row's scene prose counted by its own language, or by `work_language` (the Work's)
/// when the row names none; nothing when there is no prose.
pub fn counts_of(
    prose: &HashMap<u64, String>,
    row: &MeasureRow,
    method: CountingMethodSetting,
    work_language: &[String],
) -> Counts {
    prose.get(&row.id).map_or(Counts::default(), |djot| {
        // Content-addressed cache, so a subtree walked twice in a row re-counts nothing.
        let c = counting::cached_count(
            djot,
            counting::item_method(method, &row.dict_language, work_language),
        );
        Counts {
            words: c.words,
            chars: c.chars_with_spaces,
        }
    })
}

/// What `item_id` and its subtree measure. `prose` holds the scene prose of (at least)
/// [`prose_rows_for_measure`], and `work_language` is the Work's language list, which a
/// row naming no language is counted by. `None` when the item is not in `flat`.
pub fn measure(
    flat: &[MeasureRow],
    item_id: u64,
    prose: &HashMap<u64, String>,
    method: CountingMethodSetting,
    work_language: &[String],
    unit: &GoalUnit,
) -> Option<Measured> {
    let (root, kids) = descendants(flat, item_id)?;
    let own = counts_prose(&root.role, &root.sub_role)
        .then(|| counts_of(prose, root, method, work_language));
    let mut subtree = if counted(root) {
        own.unwrap_or_default()
    } else {
        Counts::default()
    };
    let mut descendant_goal_total = 0i64;
    let mut descendant_goal_items = 0usize;
    for row in kids {
        if counted(row) {
            let c = counts_of(prose, row, method, work_language);
            subtree.words += c.words;
            subtree.chars += c.chars;
        }
        // Informational only, and restricted to manuscript rows: a note's target is real,
        // but summing it under a *book's* target would answer a question nobody asked.
        // `activated` still gates it: a trashed chapter's target is not part of the plan.
        let goal = goal_in(row, unit);
        if row.activated && goal > 0 && compile::is_row(&row.sub_role) {
            // Saturating: an imported or hand-edited project can carry targets past what
            // a goal field accepts, and the sum must stay a number.
            descendant_goal_total = descendant_goal_total.saturating_add(goal);
            descendant_goal_items += 1;
        }
    }
    Some(Measured {
        own,
        subtree,
        descendant_goal_total,
        descendant_goal_items,
    })
}

/// `item_id`'s immediate, live manuscript children, each with what is under it. `prose`
/// holds the scene prose of (at least) [`prose_rows_for_children`]; `work_language` is as
/// for [`measure`].
pub fn children(
    flat: &[MeasureRow],
    item_id: u64,
    prose: &HashMap<u64, String>,
    method: CountingMethodSetting,
    work_language: &[String],
    unit: &GoalUnit,
) -> Vec<ChildSpan> {
    let Some(pos) = flat.iter().position(|row| row.id == item_id) else {
        return Vec::new();
    };
    let Some((root, kids)) = descendants(flat, item_id) else {
        return Vec::new();
    };
    let depth = root.indent + 1;
    let mut out = Vec::new();
    for (i, row) in kids.iter().enumerate() {
        if row.indent != depth || !row.activated || !compile::is_row(&row.sub_role) {
            continue;
        }
        // This child's own contiguous run, found the same way as the parent's.
        let end = kids[i + 1..]
            .iter()
            .position(|x| x.indent <= row.indent)
            .map_or(kids.len(), |n| i + 1 + n);
        let mut subtree = Counts::default();
        let mut subtree_rows = 0usize;
        for under in &kids[i..end] {
            if counted(under) {
                let c = counts_of(prose, under, method, work_language);
                subtree.words += c.words;
                subtree.chars += c.chars;
            }
            if under.activated && compile::is_row(&under.sub_role) {
                subtree_rows += 1;
            }
        }
        out.push(ChildSpan {
            index: pos + 1 + i,
            id: row.id,
            goal: goal_in(row, unit),
            subtree,
            subtree_rows: subtree_rows.max(1),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use BinderItemRole::{Folder, Item};
    use BinderItemSubRole::{Book, ChapterScene, Note, Scene};

    fn row(id: u64, role: BinderItemRole, sub_role: BinderItemSubRole, indent: i64) -> MeasureRow {
        MeasureRow {
            binder: 1,
            id,
            role,
            sub_role,
            indent,
            activated: true,
            is_exportable: true,
            dict_language: Vec::new(),
            word_count_goal: 0,
            char_count_goal: 0,
        }
    }

    /// Book(1) [ Chapter(2) [ Scene(3) "one two three", Scene(4, excluded) "four",
    /// Note(5) ], Chapter(6) [ Scene(7, trashed) "five" ] ], then another binder's
    /// Scene(8) at indent 1, which no subtree of binder 1 may reach.
    fn fixture() -> (Vec<MeasureRow>, HashMap<u64, String>) {
        let mut flat = vec![
            row(1, Folder, Book, 0),
            row(2, Folder, ChapterScene, 1),
            row(3, Item, Scene, 2),
            row(4, Item, Scene, 2),
            row(5, Item, Note, 2),
            row(6, Folder, ChapterScene, 1),
            row(7, Item, Scene, 2),
            row(8, Item, Scene, 1),
        ];
        flat[3].is_exportable = false;
        flat[6].activated = false;
        flat[7].binder = 2;
        flat[1].word_count_goal = 1000;
        flat[5].word_count_goal = 500;
        flat[6].word_count_goal = 9;
        let prose = [
            (3, "One two three."),
            (4, "Four."),
            (5, "A note's words."),
            (7, "Five."),
            (8, "Elsewhere entirely."),
        ]
        .into_iter()
        .map(|(id, t)| (id, t.to_string()))
        .collect();
        (flat, prose)
    }

    #[test]
    fn a_subtree_counts_only_its_live_exported_prose_and_stops_at_its_binder() {
        let _exclusive = counting::exclusive_cache();
        let (flat, prose) = fixture();
        let m = measure(
            &flat,
            1,
            &prose,
            CountingMethodSetting::Whitespace,
            &[],
            &GoalUnit::Words,
        )
        .expect("measured");
        assert_eq!(m.subtree.words, 3);
        assert_eq!(m.own, None, "a Book folder carries no scene prose");
        assert_eq!(
            (m.descendant_goal_total, m.descendant_goal_items),
            (1500, 2)
        );
        let excluded = measure(
            &flat,
            4,
            &prose,
            CountingMethodSetting::Whitespace,
            &[],
            &GoalUnit::Words,
        )
        .expect("measured");
        assert_eq!(
            excluded.own.map(|c| c.words),
            Some(1),
            "excluded, but still has a length"
        );
        assert_eq!(excluded.subtree.words, 0);
        assert!(
            measure(
                &flat,
                99,
                &prose,
                CountingMethodSetting::Auto,
                &[],
                &GoalUnit::Words
            )
            .is_none()
        );
        assert_eq!(
            prose_rows_for_measure(&flat, 1),
            vec![2, 3, 6],
            "chapter folders carry prose"
        );
    }

    #[test]
    fn children_are_the_live_manuscript_rows_one_level_down() {
        let _exclusive = counting::exclusive_cache();
        let (flat, prose) = fixture();
        let kids = children(
            &flat,
            1,
            &prose,
            CountingMethodSetting::Whitespace,
            &[],
            &GoalUnit::Words,
        );
        let ids: Vec<u64> = kids.iter().map(|k| k.id).collect();
        assert_eq!(ids, vec![2, 6]);
        assert_eq!(kids[0].subtree.words, 3);
        assert_eq!(kids[0].subtree_rows, 3, "the chapter and its two scenes");
        assert_eq!((kids[1].goal, kids[1].subtree_rows), (500, 1));
        assert_eq!(kids[0].index, 1);
    }

    /// A row naming no language is counted by the Work's, and one naming its own by its
    /// own: the rule `count_words` sums by, so a goal and the project total agree.
    #[test]
    fn a_row_with_no_language_is_counted_by_the_works() {
        let _exclusive = counting::exclusive_cache();
        // Two words by the Unicode rule, eleven where each character is one.
        let katakana = "カタカナ コンピューター";
        let mut flat = vec![
            row(1, Folder, Book, 0),
            row(2, Item, Scene, 1),
            row(3, Item, Scene, 1),
        ];
        flat[2].dict_language = vec!["en".to_string()];
        let prose: HashMap<u64, String> = [(2, katakana), (3, katakana)]
            .into_iter()
            .map(|(id, text)| (id, text.to_string()))
            .collect();
        let japanese = vec!["ja".to_string()];
        let measure_in = |work_language: &[String]| {
            measure(
                &flat,
                1,
                &prose,
                CountingMethodSetting::Auto,
                work_language,
                &GoalUnit::Words,
            )
            .expect("the book")
            .subtree
            .words
        };
        assert_eq!(measure_in(&japanese), 11 + 2);
        assert_eq!(measure_in(&[]), 2 + 2);
        let kids = children(
            &flat,
            1,
            &prose,
            CountingMethodSetting::Auto,
            &japanese,
            &GoalUnit::Words,
        );
        assert_eq!(
            kids.iter().map(|k| k.subtree.words).collect::<Vec<_>>(),
            vec![11, 2]
        );
    }
}
