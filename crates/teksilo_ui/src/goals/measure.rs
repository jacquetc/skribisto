// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! "How many manuscript words are under this item?" — asked once, answered here.
//!
//! Four surfaces need that number (the Inspector's readout, a per-item milestone's
//! progress, the Book's informational target total, and the weights a
//! [`distribute`](super::distribute) uses), and the app has a history of surfaces each
//! deriving their own and quietly disagreeing. The walk itself is
//! [`skribisto_model::goal_measure`], shared with `progress_management::measure_item`,
//! which [`measure`] calls: the admission gate (`counts_prose && activated &&
//! is_exportable`, per item, no cascade), the per-item language, the informational
//! descendant total are all there. [`children`] reads the store itself and calls the
//! same walk, adding the name each child is shown under, which is the interface's.
//!
//! **Counting method.** The caller passes the method its own surface displays with, so a
//! bar never contradicts the number printed beside it. That is deliberately *not* the
//! always-`Auto` discipline `ProgressSnapshot` uses: a persisted historical series must not
//! be re-based when a display preference changes, but a live readout must agree with its
//! own label.
//!
//! Read-only, one batched pass, no reactive state — call it from a view-model or an effect,
//! not from a paint. Two `mod imp` variants share one surface, like every other Layer A
//! reader; the mock's numbers line up with the mock binder fixture so the mocks build reads
//! naturally.

pub use skribisto_model::goal_measure::{Counts, Measured};

/// One immediate child a target can be distributed to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Child {
    pub id: u64,
    /// What it is called on screen: its title, or its generated name when it has none.
    pub title: String,
    /// Its current target in the project's unit (`0` = none).
    pub goal: i64,
    /// Manuscript length under it, the default distribution weight.
    pub subtree: Counts,
    /// Manuscript rows under it (including itself), the fallback weight when nothing is
    /// written yet.
    pub subtree_rows: usize,
}

#[cfg(not(feature = "mocks"))]
mod imp {
    use std::collections::HashMap;

    use frontend::AppContext;
    use frontend::commands::{
        binder_commands, binder_item_commands, content_commands, progress_management_commands,
        work_commands,
    };
    use frontend::common::direct_access::binder::BinderRelationshipField;
    use frontend::common::direct_access::work::WorkRelationshipField;
    use frontend::common::entities::{ContentRole, GoalUnit};
    use frontend::direct_access::BinderItemDto;
    use frontend::progress_management::{MeasureCountingMethod, MeasureItemDto};

    use skribisto_model::counting::CountingMethodSetting;
    use skribisto_model::goal_measure::{self, MeasureRow};

    use super::{Child, Counts, Measured};

    /// Every binder item of `work_id`, binder-major, in each binder's stored relationship
    /// order, paired with its owning binder. Trashed rows are kept: see
    /// [`goal_measure::descendants`].
    fn flat_items(ctx: &AppContext, work_id: u64) -> Vec<(u64, BinderItemDto)> {
        let mut out = Vec::new();
        let binder_ids =
            work_commands::get_work_relationship(ctx, &work_id, &WorkRelationshipField::Binders)
                .unwrap_or_default();
        for binder_id in binder_ids {
            let item_ids = binder_commands::get_binder_relationship(
                ctx,
                &binder_id,
                &BinderRelationshipField::BinderItems,
            )
            .unwrap_or_default();
            let by_id: HashMap<u64, BinderItemDto> =
                binder_item_commands::get_binder_item_multi(ctx, &item_ids)
                    .unwrap_or_default()
                    .into_iter()
                    .flatten()
                    .map(|it| (it.id, it))
                    .collect();
            for id in item_ids {
                if let Some(it) = by_id.get(&id) {
                    out.push((binder_id, it.clone()));
                }
            }
        }
        out
    }

    fn measure_row(binder: u64, it: &BinderItemDto) -> MeasureRow {
        MeasureRow {
            binder,
            id: it.id,
            role: it.role.clone(),
            sub_role: it.sub_role.clone(),
            indent: it.indent,
            activated: it.activated,
            is_exportable: it.is_exportable,
            dict_language: it.dict_language.clone(),
            word_count_goal: it.word_count_goal,
            char_count_goal: it.char_count_goal,
        }
    }

    /// Scene prose of `ids`, in one batched read.
    fn scene_text(
        ctx: &AppContext,
        items: &HashMap<u64, &BinderItemDto>,
        ids: &[u64],
    ) -> HashMap<u64, String> {
        let mut owner: HashMap<u64, u64> = HashMap::new();
        let mut content_ids: Vec<u64> = Vec::new();
        for id in ids {
            if let Some(it) = items.get(id) {
                for cid in &it.contents {
                    owner.insert(*cid, it.id);
                    content_ids.push(*cid);
                }
            }
        }
        // The rows come back in the order asked, which is each item's own; the row
        // counted is the one `goal_measure::prose_row` names. The last row of the
        // role was once taken here, and the first by the backend's own measure.
        let mut rows_of: HashMap<u64, Vec<frontend::direct_access::ContentDto>> = HashMap::new();
        for c in content_commands::get_content_multi(ctx, &content_ids)
            .unwrap_or_default()
            .into_iter()
            .flatten()
        {
            if let Some(item) = owner.get(&c.id) {
                rows_of.entry(*item).or_default().push(c);
            }
        }
        rows_of
            .into_iter()
            .filter_map(|(item, rows)| {
                let row = goal_measure::prose_row(rows, |c| {
                    (c.role == ContentRole::SceneText, c.activated)
                })?;
                Some((item, row.data))
            })
            .collect()
    }

    fn method_dto(method: CountingMethodSetting) -> MeasureCountingMethod {
        match method {
            CountingMethodSetting::Auto => MeasureCountingMethod::Auto,
            CountingMethodSetting::Whitespace => MeasureCountingMethod::Whitespace,
            CountingMethodSetting::UnicodeWords => MeasureCountingMethod::UnicodeWords,
            CountingMethodSetting::CjkHybrid => MeasureCountingMethod::CjkHybrid,
        }
    }

    /// What `item_id` and its subtree measure, through `progress_management::measure_item`.
    ///
    /// `unit` is the unit the descendant total is asked in. The use case answers in the
    /// project's own unit, which is what every caller passes; when a caller asks in the
    /// other one, the walk is made here with the same function instead.
    pub fn measure(
        ctx: &AppContext,
        work_id: u64,
        item_id: u64,
        method: CountingMethodSetting,
        unit: &GoalUnit,
    ) -> Option<Measured> {
        let project_unit = work_commands::get_work(ctx, &work_id)
            .ok()
            .flatten()
            .map(|w| w.goal_unit);
        if project_unit.as_ref() != Some(unit) {
            return measure_here(ctx, work_id, item_id, method, unit);
        }
        let m = progress_management_commands::measure_item(
            ctx,
            &MeasureItemDto {
                work_id,
                item_id,
                counting_method: method_dto(method),
            },
        )
        .ok()?;
        Some(Measured {
            own: m.has_own_prose.then_some(Counts {
                words: m.own_words as usize,
                chars: m.own_chars as usize,
            }),
            subtree: Counts {
                words: m.subtree_words as usize,
                chars: m.subtree_chars as usize,
            },
            descendant_goal_total: m.descendant_goal_total,
            descendant_goal_items: m.descendant_goal_items as usize,
        })
    }

    /// [`measure`] in a unit other than the project's: the same walk, read from here.
    fn measure_here(
        ctx: &AppContext,
        work_id: u64,
        item_id: u64,
        method: CountingMethodSetting,
        unit: &GoalUnit,
    ) -> Option<Measured> {
        let flat = flat_items(ctx, work_id);
        let rows: Vec<MeasureRow> = flat.iter().map(|(b, it)| measure_row(*b, it)).collect();
        let items: HashMap<u64, &BinderItemDto> = flat.iter().map(|(_, it)| (it.id, it)).collect();
        let prose = scene_text(
            ctx,
            &items,
            &goal_measure::prose_rows_for_measure(&rows, item_id),
        );
        let work_language = crate::models::work_language_tags(ctx, work_id);
        goal_measure::measure(&rows, item_id, &prose, method, &work_language, unit)
    }

    pub fn children(
        ctx: &AppContext,
        work_id: u64,
        item_id: u64,
        method: CountingMethodSetting,
        unit: &GoalUnit,
    ) -> Vec<Child> {
        let flat = flat_items(ctx, work_id);
        let rows: Vec<MeasureRow> = flat.iter().map(|(b, it)| measure_row(*b, it)).collect();
        let items: HashMap<u64, &BinderItemDto> = flat.iter().map(|(_, it)| (it.id, it)).collect();
        let prose = scene_text(
            ctx,
            &items,
            &goal_measure::prose_rows_for_children(&rows, item_id),
        );
        let work_langs = crate::models::work_language_tags(ctx, work_id);
        let spans = goal_measure::children(&rows, item_id, &prose, method, &work_langs, unit);
        if spans.is_empty() {
            return Vec::new();
        }
        // What each child is called on screen: an untitled chapter or scene reads its
        // generated name ("Scene 2"), numbered against the whole Work.
        let numbers = crate::models::numbers_for_items(ctx, work_id, &flat);
        spans
            .into_iter()
            .filter_map(|span| {
                let (_, it) = flat.get(span.index)?;
                let fallback = crate::models::fallback_label_for(it, &numbers, &work_langs);
                Some(Child {
                    id: span.id,
                    title: crate::models::label_and_badge(&it.title, fallback.as_deref(), None).0,
                    goal: span.goal,
                    subtree: span.subtree,
                    subtree_rows: span.subtree_rows,
                })
            })
            .collect()
    }
}

#[cfg(feature = "mocks")]
mod imp {
    use frontend::AppContext;
    use frontend::common::entities::GoalUnit;
    use skribisto_model::counting::CountingMethodSetting;

    use super::{Child, Counts, Measured};

    /// Roughly five characters per word plus a space, which is what English prose runs at.
    /// Good enough for a fabricated fixture, and it keeps the mocks build's two units in a
    /// believable relationship instead of showing the same number twice.
    fn counts(words: usize) -> Counts {
        Counts {
            words,
            chars: words * 6,
        }
    }

    /// Fabricated to agree with the mock binder fixture in
    /// `models::overview_rows_model` — Book One (101) holds Part One (301) and the loose
    /// chapters, Part One holds chapter folder 104 and flat chapter 302, and 104 holds
    /// scenes 201/202 plus note 203. Keeping the two tables in step is what lets the mocks
    /// build show a coherent set of numbers across the Overview, the Inspector and the
    /// status bar at once.
    pub fn measure(
        _ctx: &AppContext,
        _work_id: u64,
        item_id: u64,
        _method: CountingMethodSetting,
        unit: &GoalUnit,
    ) -> Option<Measured> {
        let (own, subtree, goal_total, goal_items) = match item_id {
            101 => (None, 4879, 22_000, 3),    // Book One
            301 => (None, 2665, 12_000, 2),    // Part One
            104 => (Some(90), 1910, 4_000, 2), // Chapter Two (a folder with its own prose)
            201 => (Some(1180), 1180, 0, 0),
            202 => (Some(640), 640, 0, 0),
            203 => (None, 0, 0, 0), // a note carries no manuscript prose
            302 => (Some(755), 755, 0, 0),
            303 => (Some(300), 300, 0, 0),
            105 => (Some(1502), 1502, 0, 0),
            103 => (Some(412), 412, 0, 0),
            _ => (None, 0, 0, 0),
        };
        // The fixture's targets are word figures; a character-unit project's fabricated
        // targets scale with the fabricated prose so the bars still read sensibly.
        let scale = match unit {
            GoalUnit::Words => 1,
            GoalUnit::Characters => 6,
        };
        Some(Measured {
            own: own.map(counts),
            subtree: counts(subtree),
            descendant_goal_total: goal_total * scale,
            descendant_goal_items: goal_items,
        })
    }

    pub fn children(
        _ctx: &AppContext,
        _work_id: u64,
        item_id: u64,
        _method: CountingMethodSetting,
        unit: &GoalUnit,
    ) -> Vec<Child> {
        let rows: &[(u64, &str, i64, usize, usize)] = match item_id {
            101 => &[
                (103, "Scene at dawn", 0, 412, 1),
                (301, "Part One — Arrival", 12_000, 2665, 5),
                (303, "The light returns", 0, 300, 1),
                (105, "Confrontation", 10_000, 1502, 1),
            ],
            301 => &[
                (104, "Chapter Two", 4_000, 1910, 3),
                (302, "Into the Dark", 0, 755, 1),
            ],
            104 => &[
                (201, "Scene 1", 2_000, 1180, 1),
                (202, "Scene 2", 2_000, 640, 1),
            ],
            _ => &[],
        };
        let scale = match unit {
            GoalUnit::Words => 1,
            GoalUnit::Characters => 6,
        };
        rows.iter()
            .map(|(id, title, goal, words, count)| Child {
                id: *id,
                title: (*title).to_string(),
                goal: *goal * scale,
                subtree: counts(*words),
                subtree_rows: *count,
            })
            .collect()
    }
}

pub use imp::{children, measure};

#[cfg(all(test, not(feature = "mocks")))]
mod tests {
    use frontend::AppContext;
    use frontend::commands::{
        binder_commands, binder_item_commands, content_commands, work_commands,
    };
    use frontend::common::entities::{BinderItemRole, BinderItemSubRole, ContentRole, GoalUnit};
    use frontend::direct_access::{
        CreateBinderDto, CreateBinderItemDto, CreateContentDto, CreateWorkDto,
    };
    use skribisto_model::counting::CountingMethodSetting;

    /// A chapter folder holding one scene, each with its own prose, and the ids.
    fn chapter_with_a_scene(ctx: &AppContext) -> (u64, u64, u64) {
        let work = work_commands::create_orphan_work(ctx, None, &CreateWorkDto::default())
            .unwrap()
            .id;
        let binder = binder_commands::create_binder(
            ctx,
            None,
            &CreateBinderDto {
                name: "B".into(),
                activated: true,
                ..Default::default()
            },
            work,
            0,
        )
        .unwrap()
        .id;
        let item = |role, sub_role, indent| CreateBinderItemDto {
            status: None,
            role,
            sub_role,
            indent,
            activated: true,
            is_exportable: true,
            ..Default::default()
        };
        let chapter = binder_item_commands::create_binder_item(
            ctx,
            None,
            &item(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 0),
            binder,
            -1,
        )
        .unwrap()
        .id;
        let scene = binder_item_commands::create_binder_item(
            ctx,
            None,
            &item(BinderItemRole::Item, BinderItemSubRole::Scene, 1),
            binder,
            -1,
        )
        .unwrap()
        .id;
        for (owner, text) in [(chapter, "One two three."), (scene, "Four five.")] {
            add(ctx, owner, ContentRole::SceneText, text);
        }
        (work, chapter, scene)
    }

    fn add(ctx: &AppContext, item: u64, role: ContentRole, data: &str) {
        content_commands::create_content(
            ctx,
            None,
            &CreateContentDto {
                role,
                activated: true,
                data: data.to_string(),
                ..Default::default()
            },
            item,
            -1,
        )
        .unwrap();
    }

    /// An item holding two rows of scene prose is measured by the first, the one an
    /// editor opens, as the backend's own measure and the project total do. The last
    /// was taken here.
    #[test]
    fn an_item_with_two_rows_of_prose_is_measured_by_the_first() {
        let ctx = AppContext::new();
        let (work, chapter, scene) = chapter_with_a_scene(&ctx);
        add(
            &ctx,
            scene,
            ContentRole::SceneText,
            "A second row, of eight words in all.",
        );
        let method = CountingMethodSetting::Whitespace;
        let own = super::measure(&ctx, work, scene, method, &GoalUnit::Words).unwrap();
        assert_eq!(own.subtree.words, 2);
        let all = super::measure(&ctx, work, chapter, method, &GoalUnit::Words).unwrap();
        assert_eq!(all.subtree.words, 5);
    }

    /// The scratchpads of a chapter and of its scene add nothing to what a goal measures:
    /// not the row's own count, not the subtree's, not a child's.
    #[test]
    fn a_scratchpad_changes_nothing_a_goal_measures() {
        let ctx = AppContext::new();
        let (work, chapter, scene) = chapter_with_a_scene(&ctx);
        let method = CountingMethodSetting::Whitespace;
        let before = super::measure(&ctx, work, chapter, method, &GoalUnit::Words).unwrap();
        let kids_before = super::children(&ctx, work, chapter, method, &GoalUnit::Words);
        assert_eq!(before.subtree.words, 5);

        add(
            &ctx,
            chapter,
            ContentRole::ScratchpadText,
            "Too long? Cut the second half and move the storm earlier.",
        );
        add(
            &ctx,
            scene,
            ContentRole::ScratchpadText,
            "Ask about the lamp oil.",
        );
        let after = super::measure(&ctx, work, chapter, method, &GoalUnit::Words).unwrap();
        assert_eq!(after, before);
        assert_eq!(
            super::children(&ctx, work, chapter, method, &GoalUnit::Words),
            kids_before
        );
        assert_eq!(
            super::measure(&ctx, work, chapter, method, &GoalUnit::Characters)
                .unwrap()
                .subtree
                .chars,
            before.subtree.chars
        );
    }
}
