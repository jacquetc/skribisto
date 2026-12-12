// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The workflow ladders a project can start from, as categories: which bucket each rung
//! of each ladder sits in.
//!
//! A rung's *name* is project data the interface words, once, in its own locale
//! (`teksilo_ui`'s `statuses::presets`); its *category* is the app's, and it is a judgement per
//! ladder — "1st Edit" is drafting in a pass-counting ladder and would be revision in a
//! four-rung one, so it cannot be derived from position. This table is that judgement,
//! in the one place both those presets and `work_management::new_work` (which
//! seeds the ladder of a new project from the names a caller resolved) read it.

use common::entities::StatusCategory;

/// Which ladder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusLadder {
    /// Four rungs: to do, draft, revised, final. The default.
    Drafting,
    /// Five rungs, counting revision passes: outline, draft, first edit, second edit, done.
    Passes,
    /// Plume Creator's own eight rungs, in its order: a `.plume` stores an index into it.
    Plume,
}

impl StatusLadder {
    /// Every ladder, in menu order.
    pub const ALL: [StatusLadder; 3] = [
        StatusLadder::Drafting,
        StatusLadder::Passes,
        StatusLadder::Plume,
    ];

    /// What a project gets when nobody chose.
    pub const DEFAULT: StatusLadder = StatusLadder::Drafting;

    /// The category of each rung, in ladder order.
    pub fn categories(self) -> &'static [StatusCategory] {
        use StatusCategory as C;
        match self {
            StatusLadder::Drafting => &[C::Planned, C::Drafting, C::Revised, C::Final],
            StatusLadder::Passes => &[C::Planned, C::Drafting, C::Drafting, C::Revised, C::Final],
            StatusLadder::Plume => &[
                C::Planned,
                C::Drafting,
                C::Drafting,
                C::Drafting,
                C::Drafting,
                C::Revised,
                C::Revised,
                C::Final,
            ],
        }
    }

    /// `names` paired with this ladder's categories, rung by rung, or `None` when the
    /// count differs: a name list from another ladder would put every rung in the wrong
    /// bucket.
    pub fn rungs(self, names: &[String]) -> Option<Vec<(&str, StatusCategory)>> {
        let categories = self.categories();
        (names.len() == categories.len()).then(|| {
            names
                .iter()
                .map(String::as_str)
                .zip(categories.iter().cloned())
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ladder_opens_planned_and_closes_final() {
        for ladder in StatusLadder::ALL {
            let c = ladder.categories();
            assert!(c.len() >= 2, "{ladder:?}");
            assert_eq!(c.first(), Some(&StatusCategory::Planned), "{ladder:?}");
            assert_eq!(c.last(), Some(&StatusCategory::Final), "{ladder:?}");
        }
        assert_eq!(StatusLadder::Plume.categories().len(), 8);
    }

    #[test]
    fn names_pair_with_categories_only_when_they_count_the_same() {
        let names: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        let rungs = StatusLadder::Drafting.rungs(&names).expect("four rungs");
        assert_eq!(rungs[2], ("c", StatusCategory::Revised));
        assert!(StatusLadder::Passes.rungs(&names).is_none());
    }
}
