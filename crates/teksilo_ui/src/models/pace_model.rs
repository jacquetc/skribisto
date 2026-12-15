// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Layer-A backend seam for a Book's writing **Pace** - its schedule (start/end
//! dates, the counted-weekday mask, the active flag), its Holidays and
//! Milestones, the Book's word-count goal, and the recorded ProgressSnapshot
//! history for the open Work.
//!
//! I/O only: [`load`](imp::PaceModel::load) reads a whole [`PaceState`] in one
//! shot; the mutators create the Pace lazily (on the first edit) and update it
//! and its children. The reactive `Signal`s and the pure stats live one layer
//! up in [`PaceViewModel`](crate::pace::PaceViewModel), which calls
//! [`load`](imp::PaceModel::load) after every mutation and on the matching
//! backend `Updated` events.
//!
//! Two `#[cfg]`-gated `mod imp` variants share one public surface - the real one
//! over `frontend` commands, the mock one over an in-memory `RefCell` - per the
//! model-layer convention (see [`crate::models`]). The plain data types below are
//! declared once, un-gated, so both variants and the view-model speak the same
//! vocabulary.

use chrono::NaiveDate;

/// One holiday span during which writing is paused. Inclusive of both ends; a
/// single-day holiday has `start == end`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HolidayRow {
    pub id: u64,
    pub label: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
}

pub use frontend::common::entities::MilestoneKind;

/// One milestone: a dated waypoint on the Book's Pace timeline, of one of two kinds.
///
/// * `BookCumulative` — by `target_date` the Book should stand at `target_words`, a figure
///   the writer typed. This is the only kind for which `target_words` is stored.
/// * `Item` — by `target_date`, `target_item` should have reached **its own** target. The
///   number is resolved live from that item every time this row is loaded, and is
///   deliberately not kept on the milestone: a copy went stale the moment the item's target
///   was edited by any other path, and presented a vanished chapter's number as if the
///   writer had typed it.
///
/// `target_words` is therefore `None` in two different situations for an `Item` row — the
/// target item carries no target of its own, or it no longer resolves at all — which
/// `target_gone` tells apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MilestoneRow {
    pub id: u64,
    pub label: String,
    pub target_date: NaiveDate,
    pub target_words: Option<i64>,
    pub kind: MilestoneKind,
    /// `true` for an `Item` milestone whose target item has been deleted. The one state
    /// the old implicit "`target_item.is_some()` decides the kind" rule could not express,
    /// and the reason the kind is stored.
    pub target_gone: bool,
}

/// One recorded day's **cumulative** Book word count, taken from a
/// `ProgressSnapshot`'s per-book entry, with the baseline the day is measured from
/// when it has one. The delta actually written on a day is derived from consecutive
/// entries by the rule the records keep the history to
/// (`progress_management::figures`), which owns this type.
pub use frontend::progress_management::figures::DayCount as DailyCount;

/// A full snapshot of a Book's pace state, loaded in one shot. `pace_id` is
/// `None` until the Pace entity is first created - creation is lazy, on the
/// first edit, so merely viewing a Book never writes one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaceState {
    pub pace_id: Option<u64>,
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
    /// Bit field, Mon = 1, Tue = 2, … Sun = 64 (see `is_scheduled_day`).
    pub weekday_mask: i64,
    pub active: bool,
    pub goal_words: i64,
    pub holidays: Vec<HolidayRow>,
    pub milestones: Vec<MilestoneRow>,
    /// Ascending by date, one entry per day.
    pub history: Vec<DailyCount>,
    /// The count taken last (`progress_management::figures::taken_last`, by the horizon
    /// of the whole history): the Book's current count, which is not the newest day's
    /// when a row is filed under a later day by a calendar ahead of the writer's.
    pub last: Option<DailyCount>,
}

/// Mon–Fri, the default counted-weekday mask for a freshly created Pace.
pub const MON_TO_FRI: i64 = 0b0001_1111;

/// One Book's history as the window reads it from `rows`, every row of the project's
/// history: each day's count, one entry per day in order, read from the row written
/// last (`progress_management::figures::one_per_day`; the store returns rows in no set
/// order, and two copies brought together or a hand-edited `snapshots.ron` can hold a
/// day twice), and the count taken last as of `now`. The count taken last is read by
/// the horizon of the whole history (`figures::taken_last`, anchored on the days of
/// every row, whatever it holds), as `get_progress_history` and every record read it.
#[cfg(not(feature = "mocks"))]
fn book_history(
    rows: &[frontend::direct_access::ProgressSnapshotDto],
    book_item_id: u64,
    now: chrono::DateTime<chrono::Utc>,
) -> (Vec<DailyCount>, Option<DailyCount>) {
    use frontend::progress_management::figures::{one_per_day, taken_last};
    let counts: Vec<(DailyCount, chrono::DateTime<chrono::Utc>)> = rows
        .iter()
        .filter_map(|s| {
            let pos = s.book_item_ids.iter().position(|&id| id == book_item_id)?;
            let count = DailyCount {
                date: s.day.date_naive(),
                words: *s.book_word_counts.get(pos)?,
                baseline: s.baseline_book_word_counts.get(pos).copied(),
            };
            Some((count, s.updated_at))
        })
        .collect();
    let last = taken_last(
        counts.iter().map(|(count, at)| (*count, *at, ())),
        rows.iter().map(|s| (s.day.date_naive(), s.updated_at)),
        now,
    )
    .map(|(count, _, ())| count);
    (one_per_day(counts), last)
}

#[cfg(not(feature = "mocks"))]
mod imp {
    use std::rc::Rc;

    use chrono::{DateTime, Duration, NaiveDate, Utc};

    use frontend::AppContext;
    use frontend::commands::{
        binder_item_commands, holiday_commands, milestone_commands, pace_commands,
        progress_snapshot_commands, work_commands, work_info_commands,
    };
    use frontend::common::direct_access::pace::PaceRelationshipField;
    use frontend::common::direct_access::work::WorkRelationshipField;
    use frontend::common::direct_access::work_info::WorkInfoRelationshipField;
    use frontend::common::types::EntityId;
    use frontend::direct_access::{
        CreateHolidayDto, CreateMilestoneDto, CreatePaceDto, PaceDto, PaceRelationshipDto,
        UpdateBinderItemDto, UpdatePaceDto,
    };

    use crate::app_ids::AppIds;

    use super::{HolidayRow, MON_TO_FRI, MilestoneKind, MilestoneRow, PaceState};

    /// UTC midnight for a calendar day - the on-disk convention (`record_progress_snapshot`
    /// truncates to UTC midnight, so dates round-trip through the same instant).
    fn to_utc(d: NaiveDate) -> DateTime<Utc> {
        d.and_hms_opt(0, 0, 0).expect("midnight is valid").and_utc()
    }

    pub struct PaceModel {
        app_ctx: Rc<AppContext>,
        ids: AppIds,
        book_item_id: u64,
    }

    impl PaceModel {
        pub fn new(app_ctx: Rc<AppContext>, ids: AppIds, book_item_id: u64) -> Self {
            Self {
                app_ctx,
                ids,
                book_item_id,
            }
        }

        pub fn load(&self) -> PaceState {
            let ctx = &self.app_ctx;

            // The Book's goal lives on the BinderItem, independent of whether a
            // Pace exists yet.
            let goal_words = binder_item_commands::get_binder_item(ctx, &self.book_item_id)
                .ok()
                .flatten()
                .map(|it| it.word_count_goal)
                .unwrap_or(0);

            // The recorded history is this project's: the rows of its own WorkInfo.
            // The store can hold several projects, and a history's horizon is
            // anchored on its own days only, as every record and
            // `get_progress_history` anchor it.
            let rows = self.history_rows();
            let (history, last) = super::book_history(&rows, self.book_item_id, Utc::now());

            let Some(pace) = self.find_pace() else {
                // No Pace yet: still surface the goal + history so the view can
                // show progress and offer to set a schedule.
                return PaceState {
                    goal_words,
                    history,
                    last,
                    ..Default::default()
                };
            };

            let holidays = holiday_commands::get_holiday_multi(ctx, &pace.holidays)
                .unwrap_or_default()
                .into_iter()
                .flatten()
                .map(|h| HolidayRow {
                    id: h.id,
                    label: h.label,
                    start: h.start_date.date_naive(),
                    end: h
                        .end_date
                        .map(|d| d.date_naive())
                        .unwrap_or_else(|| h.start_date.date_naive()),
                })
                .collect();

            let milestones = milestone_commands::get_milestone_multi(ctx, &pace.milestones)
                .unwrap_or_default()
                .into_iter()
                .flatten()
                .map(|m| {
                    // An item milestone's number is the item's own, read now — never the
                    // stored copy, which is what used to go stale.
                    let (target_words, target_gone) = match m.kind {
                        MilestoneKind::BookCumulative => (m.target_word_count, false),
                        MilestoneKind::Item => match m.target_item {
                            Some(id) => match binder_item_commands::get_binder_item(ctx, &id) {
                                Ok(Some(it)) => (
                                    (it.word_count_goal > 0).then_some(it.word_count_goal),
                                    false,
                                ),
                                _ => (None, true),
                            },
                            None => (None, true),
                        },
                    };
                    MilestoneRow {
                        id: m.id,
                        label: m.label,
                        target_date: m.target_date.date_naive(),
                        target_words,
                        kind: m.kind,
                        target_gone,
                    }
                })
                .collect();

            PaceState {
                pace_id: Some(pace.id),
                start: Some(pace.start_date.date_naive()),
                end: Some(pace.end_date.date_naive()),
                weekday_mask: pace.weekday_mask,
                active: pace.active,
                goal_words,
                holidays,
                milestones,
                history,
                last,
            }
        }

        /// Setting the deadline is the deliberate "plan my Book" action - the one
        /// mutator that may *create* the Pace (with the writer's own dates). Every
        /// other edit only refines an already-created schedule, so none of them
        /// fabricates a Pace from a stray click.
        pub fn set_dates(&self, start: NaiveDate, end: NaiveDate) {
            if let Some(id) = self.ensure_pace() {
                self.update_scalars(id, |dto| {
                    dto.start_date = to_utc(start);
                    dto.end_date = to_utc(end);
                });
            }
        }

        pub fn set_weekday_mask(&self, mask: i64) {
            if let Some(id) = self.existing_pace_id() {
                self.update_scalars(id, |dto| dto.weekday_mask = mask);
            }
        }

        pub fn set_active(&self, active: bool) {
            if let Some(id) = self.existing_pace_id() {
                self.update_scalars(id, |dto| dto.active = active);
            }
        }

        /// The goal is a field on the **BinderItem**, not the Pace - write it the
        /// same way the outline / stream do (scalar `UpdateBinderItemDto`).
        pub fn set_goal_words(&self, goal: i64) {
            let ctx = &self.app_ctx;
            let Some(mut it) = binder_item_commands::get_binder_item(ctx, &self.book_item_id)
                .ok()
                .flatten()
            else {
                return;
            };
            it.word_count_goal = goal;
            // `UpdateBinderItemDto::from` is a plain field copy, so it inherits
            // whatever `updated_at` the fetched row carried. This is the one
            // BinderItem writer that does not go through a read-modify-write
            // vehicle, so it stamps for itself — otherwise setting a book's word
            // goal would leave the row claiming it was never touched.
            it.updated_at = chrono::Utc::now();
            if let Err(e) = binder_item_commands::update_binder_item(
                ctx,
                self.stack(),
                &UpdateBinderItemDto::from(it),
            ) {
                eprintln!("pace: set goal words failed: {e}");
            }
        }

        pub fn add_holiday(&self, label: String, start: NaiveDate, end: Option<NaiveDate>) {
            // Take the existing list from the fetched Pace, not a second
            // relationship read - a swallowed read error there would feed an
            // empty list into the REPLACE-semantics `set_children` and wipe the
            // other holidays.
            let Some(pace) = self.find_pace() else { return };
            let now = Utc::now();
            let dto = CreateHolidayDto {
                created_at: now,
                updated_at: now,
                label: crate::shared::storable::typed(&label),
                start_date: to_utc(start),
                end_date: end.map(to_utc),
            };
            let Ok(h) = holiday_commands::create_orphan_holiday(&self.app_ctx, self.stack(), &dto)
            else {
                return;
            };
            let mut ids = pace.holidays;
            ids.push(h.id);
            self.set_children(pace.id, PaceRelationshipField::Holidays, ids);
        }

        pub fn remove_holiday(&self, holiday_id: u64) {
            let Some(pace) = self.find_pace() else { return };
            let ids: Vec<EntityId> = pace
                .holidays
                .into_iter()
                .filter(|&id| id != holiday_id)
                .collect();
            self.set_children(pace.id, PaceRelationshipField::Holidays, ids);
            // Detaching leaves the row orphaned (Holiday has no owner) - delete it.
            if let Err(e) =
                holiday_commands::remove_holiday(&self.app_ctx, self.stack(), &holiday_id)
            {
                eprintln!("pace: remove holiday failed: {e}");
            }
        }

        pub fn add_milestone(
            &self,
            label: String,
            target_date: NaiveDate,
            target_words: Option<i64>,
        ) {
            let Some(pace) = self.find_pace() else { return };
            let now = Utc::now();
            let dto = CreateMilestoneDto {
                created_at: now,
                updated_at: now,
                label: crate::shared::storable::typed(&label),
                target_item: None,
                target_date: to_utc(target_date),
                target_word_count: target_words,
                // A waypoint on the Book's own curve: no target item, and the number is
                // the writer's own, so it is the one kind where `target_word_count` is
                // authoritative rather than a copy of something else.
                kind: MilestoneKind::BookCumulative,
            };
            let Ok(m) =
                milestone_commands::create_orphan_milestone(&self.app_ctx, self.stack(), &dto)
            else {
                return;
            };
            let mut ids = pace.milestones;
            ids.push(m.id);
            self.set_children(pace.id, PaceRelationshipField::Milestones, ids);
        }

        pub fn remove_milestone(&self, milestone_id: u64) {
            let Some(pace) = self.find_pace() else { return };
            let ids: Vec<EntityId> = pace
                .milestones
                .into_iter()
                .filter(|&id| id != milestone_id)
                .collect();
            self.set_children(pace.id, PaceRelationshipField::Milestones, ids);
            if let Err(e) =
                milestone_commands::remove_milestone(&self.app_ctx, self.stack(), &milestone_id)
            {
                eprintln!("pace: remove milestone failed: {e}");
            }
        }

        // ── internals ──

        fn stack(&self) -> Option<u64> {
            self.ids.stack_id.get()
        }

        /// The one Pace whose `book_item` is this Book, or `None`. The backend
        /// does not enforce uniqueness, so pick the first defensively.
        /// The progress rows of this window's project: those of the WorkInfo of its
        /// Work. None when no project is open.
        fn history_rows(&self) -> Vec<frontend::direct_access::ProgressSnapshotDto> {
            let ctx = &self.app_ctx;
            let Some(work_id) = self.ids.work_id.get() else {
                return Vec::new();
            };
            let Some(info) = work_info_commands::get_all_work_info(ctx)
                .unwrap_or_default()
                .into_iter()
                .find(|wi| wi.work == Some(work_id))
            else {
                return Vec::new();
            };
            let ids = work_info_commands::get_work_info_relationship(
                ctx,
                &info.id,
                &WorkInfoRelationshipField::ProgressSnapshots,
            )
            .unwrap_or_default();
            progress_snapshot_commands::get_progress_snapshot_multi(ctx, &ids)
                .unwrap_or_default()
                .into_iter()
                .flatten()
                .collect()
        }

        fn find_pace(&self) -> Option<PaceDto> {
            let ctx = &self.app_ctx;
            let work_id = self.ids.work_id.get()?;
            let pace_ids =
                work_commands::get_work_relationship(ctx, &work_id, &WorkRelationshipField::Paces)
                    .ok()?;
            pace_commands::get_pace_multi(ctx, &pace_ids)
                .ok()?
                .into_iter()
                .flatten()
                .find(|p| p.book_item == Some(self.book_item_id))
        }

        /// The id of this Book's Pace *if one already exists* - never creates.
        fn existing_pace_id(&self) -> Option<u64> {
            self.find_pace().map(|p| p.id)
        }

        /// The Pace for this Book, creating one with sensible defaults if none
        /// exists yet. Returns its id. Only [`set_dates`](Self::set_dates) calls
        /// this - see its doc.
        fn ensure_pace(&self) -> Option<u64> {
            if let Some(p) = self.find_pace() {
                return Some(p.id);
            }
            let ctx = &self.app_ctx;
            let work_id = self.ids.work_id.get()?;
            let now = Utc::now();
            let today = crate::shared::stamps::today();
            let end = today + Duration::days(90);
            let dto = CreatePaceDto {
                created_at: now,
                updated_at: now,
                book_item: Some(self.book_item_id),
                start_date: to_utc(today),
                end_date: to_utc(end),
                weekday_mask: MON_TO_FRI,
                active: true,
                holidays: Vec::new(),
                milestones: Vec::new(),
            };
            pace_commands::create_pace(ctx, self.stack(), &dto, work_id, -1)
                .ok()
                .map(|p| p.id)
        }

        /// Read a Pace, apply a scalar edit, write it back. Relationship fields
        /// (holidays/milestones/book_item) are untouched - `UpdatePaceDto` has
        /// only the scalars.
        fn update_scalars(&self, pace_id: u64, edit: impl FnOnce(&mut UpdatePaceDto)) {
            let ctx = &self.app_ctx;
            let Some(pace) = pace_commands::get_pace(ctx, &pace_id).ok().flatten() else {
                return;
            };
            let mut dto = UpdatePaceDto::from(pace);
            dto.updated_at = Utc::now();
            edit(&mut dto);
            if let Err(e) = pace_commands::update_pace(ctx, self.stack(), &dto) {
                eprintln!("pace: update scalars failed: {e}");
            }
        }

        /// `set_relationship` replaces the whole ordered list (verified in
        /// `pace_controller::set_relationship`).
        fn set_children(
            &self,
            pace_id: u64,
            field: PaceRelationshipField,
            right_ids: Vec<EntityId>,
        ) {
            let dto = PaceRelationshipDto {
                id: pace_id,
                field,
                right_ids,
            };
            if let Err(e) = pace_commands::set_pace_relationship(&self.app_ctx, self.stack(), &dto)
            {
                eprintln!("pace: set relationship failed: {e}");
            }
        }
    }
}

#[cfg(feature = "mocks")]
mod imp {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chrono::{Datelike, Duration, NaiveDate};

    use frontend::AppContext;

    use crate::app_ids::AppIds;

    use super::{DailyCount, HolidayRow, MON_TO_FRI, MilestoneKind, MilestoneRow, PaceState};

    /// Fabricated Book pace state for the `mocks` build: a Mon–Fri schedule
    /// running from a month ago to two months out, an 80k goal, ~a month of
    /// counted-up daily history with a couple of deliberate gaps and one flat
    /// (zero-word) day to exercise the streak logic, one holiday, two milestones.
    pub struct PaceModel {
        state: RefCell<PaceState>,
        next_id: RefCell<u64>,
    }

    impl PaceModel {
        pub fn new(_app_ctx: Rc<AppContext>, _ids: AppIds, _book_item_id: u64) -> Self {
            let today = crate::shared::stamps::today();
            let start = today - Duration::days(30);
            let end = today + Duration::days(60);

            let mut history = Vec::new();
            let mut words = 12_000_i64;
            for i in 0..30 {
                let date = start + Duration::days(i);
                // Weekdays only, minus two mid-run gaps.
                if date.weekday().num_days_from_monday() >= 5 {
                    continue;
                }
                if i == 11 || i == 12 {
                    continue;
                }
                let delta = if i == 7 { 0 } else { 700 + (i % 5) * 130 };
                words += delta;
                history.push(DailyCount {
                    date,
                    words,
                    baseline: None,
                });
            }

            let state = PaceState {
                pace_id: Some(1),
                start: Some(start),
                end: Some(end),
                weekday_mask: MON_TO_FRI,
                active: true,
                goal_words: 80_000,
                holidays: vec![HolidayRow {
                    id: 101,
                    label: "Winter break".to_string(),
                    start: today + Duration::days(20),
                    end: today + Duration::days(27),
                }],
                milestones: vec![
                    // One of each kind, so the mocks build exercises both rows.
                    MilestoneRow {
                        id: 201,
                        label: "Part I complete".to_string(),
                        target_date: today + Duration::days(15),
                        target_words: Some(40_000),
                        kind: MilestoneKind::Item,
                        target_gone: false,
                    },
                    MilestoneRow {
                        id: 202,
                        label: "First draft".to_string(),
                        target_date: today + Duration::days(55),
                        target_words: Some(80_000),
                        kind: MilestoneKind::BookCumulative,
                        target_gone: false,
                    },
                ],
                last: history.last().copied(),
                history,
            };
            Self {
                state: RefCell::new(state),
                next_id: RefCell::new(300),
            }
        }

        pub fn load(&self) -> PaceState {
            self.state.borrow().clone()
        }

        // `set_dates` creates the Pace (assigns `pace_id`); the others only
        // refine an existing one - the same contract as the real seam.
        pub fn set_dates(&self, start: NaiveDate, end: NaiveDate) {
            let mut s = self.state.borrow_mut();
            s.pace_id.get_or_insert(1);
            s.start = Some(start);
            s.end = Some(end);
        }

        pub fn set_weekday_mask(&self, mask: i64) {
            let mut s = self.state.borrow_mut();
            if s.pace_id.is_some() {
                s.weekday_mask = mask;
            }
        }

        pub fn set_active(&self, active: bool) {
            let mut s = self.state.borrow_mut();
            if s.pace_id.is_some() {
                s.active = active;
            }
        }

        pub fn set_goal_words(&self, goal: i64) {
            self.state.borrow_mut().goal_words = goal;
        }

        pub fn add_holiday(&self, label: String, start: NaiveDate, end: Option<NaiveDate>) {
            if self.state.borrow().pace_id.is_none() {
                return;
            }
            let id = self.bump();
            self.state.borrow_mut().holidays.push(HolidayRow {
                id,
                label,
                start,
                end: end.unwrap_or(start),
            });
        }

        pub fn remove_holiday(&self, holiday_id: u64) {
            self.state
                .borrow_mut()
                .holidays
                .retain(|h| h.id != holiday_id);
        }

        pub fn add_milestone(
            &self,
            label: String,
            target_date: NaiveDate,
            target_words: Option<i64>,
        ) {
            if self.state.borrow().pace_id.is_none() {
                return;
            }
            let id = self.bump();
            self.state.borrow_mut().milestones.push(MilestoneRow {
                id,
                label,
                target_date,
                target_words,
                // `add_milestone` only ever creates the Book-cumulative kind: an item
                // milestone is born from the Inspector, keyed to the item it targets.
                kind: MilestoneKind::BookCumulative,
                target_gone: false,
            });
        }

        pub fn remove_milestone(&self, milestone_id: u64) {
            self.state
                .borrow_mut()
                .milestones
                .retain(|m| m.id != milestone_id);
        }

        fn bump(&self) -> u64 {
            let mut n = self.next_id.borrow_mut();
            *n += 1;
            *n
        }
    }
}

pub use imp::PaceModel;

#[cfg(all(test, not(feature = "mocks")))]
mod tests {
    use super::*;
    use chrono::{DateTime, TimeDelta, Utc};
    use frontend::direct_access::ProgressSnapshotDto;

    const BOOK: u64 = 7;

    fn row(
        day: NaiveDate,
        at: DateTime<Utc>,
        total: i64,
        book: Option<(i64, i64)>,
    ) -> ProgressSnapshotDto {
        ProgressSnapshotDto {
            day: day.and_hms_opt(0, 0, 0).unwrap().and_utc(),
            created_at: at,
            updated_at: at,
            total_word_count: total,
            baseline_word_count: Some(total),
            book_item_ids: book.map(|_| BOOK).into_iter().collect(),
            book_word_counts: book.map(|(c, _)| c).into_iter().collect(),
            baseline_book_word_counts: book.map(|(_, b)| b).into_iter().collect(),
            counting_rule: 1,
            ..Default::default()
        }
    }

    /// A Book row stamped past the horizon of the Book's own days and inside the one
    /// of every row's days (another row is filed thirty days ahead), then a row of
    /// today stamped after it, as a record stamps it: the window takes today's row as
    /// the Book's count taken last, as the backend does. Anchored on the Book's days
    /// alone it took none.
    #[test]
    fn the_book_is_read_by_the_horizon_of_the_whole_history() {
        let now = DateTime::parse_from_rfc3339("2026-11-10T12:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let today = now.date_naive();
        let far =
            now + frontend::progress_management::figures::BEYOND_ANY_CLOCK + TimeDelta::days(10);
        let rows = vec![
            row(today - TimeDelta::days(1), far, 100, Some((100, 100))),
            row(
                today + TimeDelta::days(30),
                now - TimeDelta::hours(1),
                100,
                None,
            ),
            row(
                today,
                far + TimeDelta::milliseconds(1),
                180,
                Some((180, 100)),
            ),
        ];
        let (history, last) = book_history(&rows, BOOK, now);
        assert_eq!(
            history
                .iter()
                .map(|d| (d.date, d.words))
                .collect::<Vec<_>>(),
            vec![(today - TimeDelta::days(1), 100), (today, 180)]
        );
        assert_eq!(last.map(|d| (d.date, d.words)), Some((today, 180)));

        // An ordinary history, every row stamped by a clock: the newest row holding
        // the Book, whatever other rows hold.
        let ordinary = vec![
            row(
                today - TimeDelta::days(2),
                now - TimeDelta::days(2),
                50,
                Some((50, 40)),
            ),
            row(
                today - TimeDelta::days(1),
                now - TimeDelta::days(1),
                90,
                Some((90, 50)),
            ),
            row(today, now, 120, None),
        ];
        let (history, last) = book_history(&ordinary, BOOK, now);
        assert_eq!(history.len(), 2);
        assert_eq!(last.map(|d| d.words), Some(90));
    }

    /// Two projects open in one store: the window reads the history of its own
    /// project only, as `get_progress_history` does. The other project's row filed
    /// thirty days ahead does not move this one's horizon: this project's Book row,
    /// stamped past a century from its own days, is no count taken last here, as it
    /// is none for the backend. Read from every row of the store, the window took it.
    #[test]
    fn the_window_reads_the_history_of_its_own_project_only() {
        use frontend::commands::{
            progress_management_commands, progress_snapshot_commands, work_info_commands,
        };
        use frontend::direct_access::CreateProgressSnapshotDto;
        use frontend::progress_management::{GetProgressHistoryDto, ProgressSeries};
        use std::rc::Rc;

        let here = crate::test_support::RealProject::empty_novel();
        // A second project in the same store, as a second window opens one.
        let dir = tempfile::tempdir().unwrap();
        frontend::commands::work_management_commands::new_work(
            &here.app_ctx,
            &frontend::work_management::NewWorkDto {
                goal_unit: Default::default(),
                file_name: dir
                    .path()
                    .join("Other.skrib")
                    .to_string_lossy()
                    .into_owned(),
                title: String::new(),
                is_folder: false,
                template_kind: frontend::work_management::NewWorkTemplate::EmptyNovel,
                labels: vec![],
                language: vec!["en-US".to_string()],
                author_name: String::new(),
                chapter_scene_mode: false,
                paratext_front: Vec::new(),
                paratext_back: Vec::new(),
                status_names: Vec::new(),
                status_ladder: Default::default(),
            },
        )
        .expect("a second project");
        let other = frontend::commands::work_commands::get_all_work(&here.app_ctx)
            .unwrap()
            .into_iter()
            .map(|w| w.id)
            .find(|id| *id != here.work_id)
            .expect("two projects in the store");
        let today = Utc::now()
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .unwrap()
            .and_utc();
        let info_of = |work: u64| {
            work_info_commands::get_all_work_info(&here.app_ctx)
                .unwrap()
                .into_iter()
                .find(|wi| wi.work == Some(work))
                .unwrap()
                .id
        };
        let plant = |work: u64, day: DateTime<Utc>, at: DateTime<Utc>, book: bool| {
            progress_snapshot_commands::create_progress_snapshot(
                &here.app_ctx,
                &CreateProgressSnapshotDto {
                    created_at: at,
                    updated_at: at,
                    day,
                    total_word_count: 100,
                    total_char_count: Some(0),
                    book_item_ids: if book { vec![BOOK] } else { vec![] },
                    book_word_counts: if book { vec![100] } else { vec![] },
                    counting_rule: 1,
                    baseline_word_count: Some(100),
                    baseline_book_word_counts: if book { vec![100] } else { vec![] },
                    ..Default::default()
                },
                info_of(work),
                -1,
            )
            .unwrap();
        };
        let now = Utc::now();
        plant(
            here.work_id,
            today - TimeDelta::days(1),
            now + frontend::progress_management::figures::BEYOND_ANY_CLOCK + TimeDelta::days(10),
            true,
        );
        plant(
            other,
            today + TimeDelta::days(30),
            now - TimeDelta::hours(1),
            false,
        );

        let model = PaceModel::new(Rc::clone(&here.app_ctx), here.ids.clone(), BOOK);
        let state = model.load();
        let backend = progress_management_commands::get_progress_history(
            &here.app_ctx,
            &GetProgressHistoryDto {
                work_id: here.work_id,
                series: ProgressSeries::Book,
                book_item_id: BOOK,
                first_day: today - TimeDelta::days(5),
                last_day: today + TimeDelta::days(40),
            },
        )
        .unwrap();
        assert_eq!(backend.count_taken_last, None);
        assert_eq!(state.last.map(|d| d.words), backend.count_taken_last);
        assert_eq!(state.history.len(), 1, "only this project's row");
    }
}
