// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The workflow ladders a project can start from, **generated in code rather than shipped
//! as data** — the same trick, for the same reason, as [`crate::tags::presets`].
//!
//! A rung's name is *project data*: it goes through `tr!` once, here, in the locale of the
//! interface that seeded the ladder, and is stored literally from then on. That is the
//! difference between this and the anti-pattern yWriter and Plume Creator both shipped,
//! where the names are UI strings over a stored integer — so the same project reads
//! "1st draft" to one writer and "1er brouillon" to another, and neither can rename a rung
//! without editing a locale file. Here the ladder is one fixed vocabulary the project owns,
//! and every rung of it is renameable (Settings ▸ Work ▸ Statuses).
//!
//! **The seeding locale is the interface's, not the manuscript's.** A rung is a picker row
//! and a filter chip: the compiler never reads a Work's ladder, and the export reader
//! refuses to load it at all (`export_work_uc`'s `status_multi` returns an empty vec), so
//! no rung name can reach a reader of the book. What the choice does decide is *who* fixes
//! the vocabulary — whoever created the project. See `crate::tags::presets` for the rule
//! both catalogs follow and the line it draws against generated headings.
//!
//! Unlike the tag palette, a ladder is seeded **unconditionally** when a project is
//! created. An empty tag palette is a project that simply has no tags yet; an empty ladder
//! is a project with no status feature at all.
//!
//! # Why the categories are assigned per ladder and not derived
//!
//! [`StatusCategory`] owns the glyph and the per-theme colour, and the app owns the
//! category. A preset therefore has to say which bucket each rung sits in, and it is a
//! judgement per ladder — "1st Edit" is drafting in an eight-rung pass-counting ladder and
//! would be revision in a four-rung one. Deriving it from position would get the short
//! ladders right and the long ones wrong. The judgement is
//! [`skribisto_model::status_ladders`], one table the backend reads too: a new project's
//! ladder is seeded by `work_management::new_work` from the names resolved here.

use common::entities::StatusCategory;
use teksilo::i18n::LocalizedString;
use teksilo::prelude::*;

/// One rung, as a preset describes it: a name to resolve and the bucket it belongs to.
pub struct StatusRow {
    pub name: LocalizedString,
    pub category: StatusCategory,
}

const fn rung(name: LocalizedString, category: StatusCategory) -> StatusRow {
    StatusRow { name, category }
}

/// Which ladder the writer picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// Four rungs. The default, and the shape a whole professional industry settled on:
    /// XLIFF 2.0 defines exactly four translation states (`initial` / `translated` /
    /// `reviewed` / `final`) for tooling with far more process discipline than novelists
    /// have, and extends by *refining* a rung rather than adding more.
    Drafting,
    /// Five rungs, counting revision passes. Near-identical across yWriter, oStorybook and
    /// novelibre, which makes it a genuine domain constant rather than one tool's taste.
    Passes,
    /// Plume Creator's own eight rungs, for a writer arriving from it — so an imported
    /// project's `status` indices land on rungs that mean what they meant before.
    Plume,
}

impl Preset {
    /// Every preset, in menu order.
    pub const ALL: [Preset; 3] = [Preset::Drafting, Preset::Passes, Preset::Plume];

    /// What a project gets when nobody chose.
    pub const DEFAULT: Preset = Preset::Drafting;

    pub fn label(self) -> LocalizedString {
        match self {
            Preset::Drafting => tr!(status_preset_drafting()),
            Preset::Passes => tr!(status_preset_passes()),
            Preset::Plume => tr!(status_preset_plume()),
        }
    }

    /// The ladder this preset is, in the backend's vocabulary: what decides each rung's
    /// category, and what `work_management::new_work` is told when it seeds one.
    pub fn ladder(self) -> skribisto_model::status_ladders::StatusLadder {
        use skribisto_model::status_ladders::StatusLadder as L;
        match self {
            Preset::Drafting => L::Drafting,
            Preset::Passes => L::Passes,
            Preset::Plume => L::Plume,
        }
    }

    /// The rung names, in ladder order, unresolved.
    fn names(self) -> Vec<LocalizedString> {
        match self {
            Preset::Drafting => vec![
                tr!(status_todo()),
                tr!(status_draft()),
                tr!(status_revised()),
                tr!(status_final()),
            ],
            Preset::Passes => vec![
                tr!(status_outline()),
                tr!(status_draft()),
                tr!(status_first_edit()),
                tr!(status_second_edit()),
                tr!(status_done()),
            ],
            // Plume's ladder verbatim, in its own order, because a Plume project stores an
            // *index* into exactly this list. Reordering or collapsing it would silently
            // re-point every imported scene.
            Preset::Plume => vec![
                tr!(status_plume_draft_1()),
                tr!(status_plume_draft_2()),
                tr!(status_plume_draft_3()),
                tr!(status_plume_edit_1()),
                tr!(status_plume_edit_2()),
                tr!(status_plume_edit_3()),
                tr!(status_plume_proofread()),
                tr!(status_plume_finished()),
            ],
        }
    }

    /// The rungs, in ladder order, resolved in the active locale. The category of each is
    /// [`skribisto_model::status_ladders`]' judgement, shared with the backend.
    pub fn rows(self) -> Vec<StatusRow> {
        self.names()
            .into_iter()
            .zip(self.ladder().categories().iter().cloned())
            .map(|(name, category)| rung(name, category))
            .collect()
    }

    /// The rung names alone, resolved — what the Plume importer needs, since a `.plume`
    /// stores indices into this list and carries no names of its own.
    pub fn resolved_names(self) -> Vec<String> {
        self.rows()
            .into_iter()
            .map(|r| r.name.resolve_now())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_a_ladder_that_starts_before_it_ends() {
        for p in Preset::ALL {
            let rows = p.rows();
            assert!(rows.len() >= 2, "{p:?} is not a ladder");
            assert_eq!(
                rows.first().map(|r| &r.category),
                Some(&StatusCategory::Planned),
                "{p:?} should open on a not-started rung"
            );
            assert_eq!(
                rows.last().map(|r| &r.category),
                Some(&StatusCategory::Final),
                "{p:?} should close on a finished rung"
            );
        }
    }

    /// Every rung of the shared ladder has a name here, and no name is left without a
    /// rung: `rows` pairs the two, and the backend refuses a count that differs.
    #[test]
    fn every_preset_names_every_rung_of_its_ladder() {
        for p in Preset::ALL {
            assert_eq!(p.names().len(), p.ladder().categories().len(), "{p:?}");
        }
    }

    #[test]
    fn no_preset_repeats_a_name() {
        for p in Preset::ALL {
            let mut names: Vec<String> =
                p.rows().into_iter().map(|r| r.name.resolve_now()).collect();
            let total = names.len();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), total, "{p:?} repeats a rung name: {names:?}");
        }
    }

    #[test]
    fn every_rung_has_a_name() {
        for p in Preset::ALL {
            for r in p.rows() {
                assert!(
                    !r.name.resolve_now().trim().is_empty(),
                    "{p:?} has a blank rung"
                );
            }
        }
    }

    /// The Plume ladder is an index space, not a menu: its length and order are a
    /// compatibility promise to `plume_import`, which maps `status="N"` straight onto it.
    #[test]
    fn the_plume_ladder_has_exactly_plumes_eight_rungs() {
        assert_eq!(Preset::Plume.rows().len(), 8);
        assert_eq!(Preset::Plume.resolved_names().len(), 8);
    }

    /// A category may repeat — an eight-rung ladder collapses onto five shapes and stays
    /// readable because the *name* is what tells two `Drafting` rungs apart.
    #[test]
    fn a_long_ladder_may_reuse_a_category() {
        let cats: Vec<_> = Preset::Plume
            .rows()
            .into_iter()
            .map(|r| r.category)
            .collect();
        assert!(
            cats.iter()
                .filter(|c| **c == StatusCategory::Drafting)
                .count()
                > 1,
            "the Plume ladder is expected to share the Drafting bucket"
        );
    }
}
