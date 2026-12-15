// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `ProgressRecorder` - the app-level cadence that keeps the `ProgressSnapshot`
//! history current, feeding the Book's Pace charts.
//!
//! It is *not* a view-model (no view); like `save::save_queue` it is a small
//! orchestration service wired once in `App::build`. On each `save_work` it fires
//! the read-only `count_words` long operation (throttled, and never overlapping
//! itself), and when that operation completes it records one `ProgressSnapshot`
//! for today - upserted by day, so many saves in a day just refresh today's row,
//! and a save that changed no total leaves it as it is (`record_progress_snapshot`
//! writes nothing then).
//!
//! Triggering only on `SaveWork` (never directly on `LoadWork`/`NewWork`) means
//! the recount always runs *after* the project's ids are seeded, so the
//! session-guard id it captures is correct; a brand-new project's baseline is
//! covered by the `save_to_disk` that `NewWork` issues, and a loaded project that
//! is merely read (never saved) correctly gets no new point - its historical
//! snapshots are already in the store from `load_work`.
//!
//! One record is made as a project opens, before anything is typed: the first by
//! today's counting rule when the history's row written last was counted by another.
//! That record gives the day its baseline, and words typed before it could not be
//! told from the change of rule. Whether it is due, the count and the record are one
//! use case of the backend (`progress_management`'s `record_opening_snapshot`); the
//! project-loaded handler asks for it once the ids are seeded
//! ([`ProgressRecorder::record_as_loaded`]). The count every save fires runs on a
//! thread of its own and reads the text as it is by then, so words typed while it
//! ran went into the baseline and were never shown as written.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};

use frontend::AppContext;
use frontend::commands::progress_management_commands;
use frontend::common::event::Event;
use frontend::progress_management::{
    CountWordsDto, OpeningSnapshotDto, RecordOpeningSnapshotDto, RecordProgressSnapshotDto,
};

use crate::app_ids::AppIds;

use super::long_op::event_id;

/// Don't recount more than once per minute on the save path - autosave fires
/// every few seconds, and today's snapshot only needs to be roughly current.
const THROTTLE: Duration = Duration::from_secs(60);

struct Inner {
    app_ctx: Rc<AppContext>,
    ids: AppIds,
    /// The in-flight `count_words` operation id, if one is running.
    active: RefCell<Option<String>>,
    /// The `WorkInfo` id captured when the count was fired - the completion only
    /// records if the same project is still open (a close/switch mid-count must
    /// not land project A's total on project B).
    fired_for: Cell<Option<u64>>,
    /// When the last recount was fired, for the save-path throttle.
    last_fire: Cell<Option<Instant>>,
}

/// Cloneable handle; one instance is shared app-wide via `app_state`.
#[derive(Clone)]
pub struct ProgressRecorder {
    inner: Rc<Inner>,
}

impl ProgressRecorder {
    pub fn new(app_ctx: Rc<AppContext>, ids: AppIds) -> Self {
        Self {
            inner: Rc::new(Inner {
                app_ctx,
                ids,
                active: RefCell::new(None),
                fired_for: Cell::new(None),
                last_fire: Cell::new(None),
            }),
        }
    }

    /// Recount now, unconditionally - for an explicit "refresh" affordance
    /// (wired by the Pace pane in M4c).
    #[allow(dead_code)]
    pub fn recount(&self) {
        self.fire();
    }

    /// Recount on a save, unless one is already running or we recounted within
    /// the last [`THROTTLE`].
    pub fn recount_throttled(&self) {
        if self.inner.active.borrow().is_some() {
            return;
        }
        if let Some(last) = self.inner.last_fire.get()
            && last.elapsed() < THROTTLE
        {
            return;
        }
        self.fire();
    }

    /// Make the record a project is owed as it opens, if one is: the one that gives
    /// the day its baseline when the row of the history written last was counted by
    /// another rule (`record_opening_snapshot`, which decides, counts and records on
    /// this thread).
    ///
    /// Nothing can be typed while this runs, so the totals are those of the text as
    /// loaded. It counts once per project and change of counting rule, when the record
    /// is due, and files it then; otherwise it only reads the history. The answer says
    /// whether the record was due and whether a row was written; neither, when no
    /// project is open or the call failed.
    pub fn record_as_loaded(&self) -> OpeningSnapshotDto {
        let (Some(_), Some(work_id)) = (
            self.inner.ids.work_info_id.get(),
            self.inner.ids.work_id.get(),
        ) else {
            return OpeningSnapshotDto::default();
        };
        let recorded = progress_management_commands::record_opening_snapshot(
            &self.inner.app_ctx,
            &RecordOpeningSnapshotDto {
                work_id,
                day: snapshot_day(),
            },
        );
        match recorded {
            Ok(recorded) => recorded,
            Err(e) => {
                eprintln!("progress: the project could not be recorded as it opened: {e:#}");
                OpeningSnapshotDto::default()
            }
        }
    }

    /// Record `res` as today's totals. Whether a row was written.
    fn record(&self, work_id: u64, res: frontend::progress_management::WordCountResultDto) -> bool {
        let dto = RecordProgressSnapshotDto {
            work_id,
            day: snapshot_day(),
            total_word_count: res.total_word_count,
            total_char_count: res.total_char_count,
            book_item_ids: res.book_item_ids,
            book_word_counts: res.book_word_counts,
        };
        progress_management_commands::record_progress_snapshot(&self.inner.app_ctx, &dto)
            .is_ok_and(|recorded| recorded.written)
    }

    fn fire(&self) {
        // No open project → nothing to count (also keeps the mock build, which
        // never seeds a real Work, inert).
        let Some(work_info_id) = self.inner.ids.work_info_id.get() else {
            return;
        };
        let Some(work_id) = self.inner.ids.work_id.get() else {
            return;
        };
        let dto = CountWordsDto { work_id };
        if let Ok(op_id) = progress_management_commands::count_words(&self.inner.app_ctx, &dto) {
            *self.inner.active.borrow_mut() = Some(op_id);
            self.inner.fired_for.set(Some(work_info_id));
            self.inner.last_fire.set(Some(Instant::now()));
        }
    }

    /// A long operation completed - if it is our in-flight `count_words`, record
    /// today's snapshot. Ignores every other long op (save / import / export /
    /// backup) by matching the operation id.
    pub fn on_completed(&self, event: &Event) {
        let Some(op_id) = self.take_if_ours(event) else {
            return;
        };
        // Session guard: only record while the same project is still open.
        let fired_for = self.inner.fired_for.get();
        if fired_for.is_none() || self.inner.ids.work_info_id.get() != fired_for {
            return;
        }
        // The guard above already proves the same project (by WorkInfo) is
        // still open, so its Work id is fetched fresh here rather than
        // threaded through `fired_for` — the two ids are seeded together.
        let Some(work_id) = self.inner.ids.work_id.get() else {
            return;
        };
        let Ok(Some(res)) =
            progress_management_commands::get_count_words_result(&self.inner.app_ctx, &op_id)
        else {
            return;
        };
        self.record(work_id, res);
    }

    /// A long operation failed or was cancelled - clear our in-flight marker if
    /// it was ours, so the next save can recount again.
    pub fn on_failed_or_cancelled(&self, event: &Event) {
        let _ = self.take_if_ours(event);
    }

    /// If `event` is our in-flight operation's completion, clear the marker and
    /// return its id; otherwise leave the marker and return `None`.
    fn take_if_ours(&self, event: &Event) -> Option<String> {
        let ours = {
            let active = self.inner.active.borrow();
            match active.as_deref() {
                Some(id) => event_id(event).as_deref() == Some(id),
                None => false,
            }
        };
        if ours {
            self.inner.active.borrow_mut().take()
        } else {
            None
        }
    }
}

/// The key today's snapshot is filed under: today **on the writer's calendar**,
/// as midnight UTC.
///
/// Midnight UTC is only the encoding every Pace date uses (see
/// `crate::date_convert`): the stored instant names a calendar day, and which
/// day that is has to be the writer's. Taken from UTC's calendar instead, a
/// writer in Los Angeles had the words of their evening credited to the next
/// day, a day the Pace planner had not reached yet.
///
/// The encoding is `progress_management::writer_day::key`, the one the merge of two
/// copies files its row of today under too.
fn snapshot_day() -> DateTime<Utc> {
    frontend::progress_management::writer_day::key(crate::shared::stamps::today())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::stamps::{Zone, override_writer_zone};
    #[cfg(not(feature = "mocks"))]
    use frontend::commands::progress_snapshot_commands;

    /// The record that gives the day its baseline is made before control returns, on
    /// the text as loaded: what is typed next, while a count fired at the same moment
    /// would still be running, is all counted as written.
    ///
    /// It was made when a count on another thread completed, which read the text as it
    /// was by then: on return there was no row yet, and words typed meanwhile were in
    /// the baseline.
    #[cfg(not(feature = "mocks"))]
    #[test]
    fn the_baseline_of_a_change_of_rule_is_the_text_as_loaded() {
        use frontend::commands::{binder_item_commands, content_commands};
        use frontend::common::direct_access::binder_item::BinderItemRelationshipField;
        use frontend::common::entities::ContentRole;
        use frontend::direct_access::{CreateContentDto, UpdateProgressSnapshotDto};

        let project = crate::test_support::RealProject::empty_novel();
        let ctx = project.app_ctx.clone();
        let (scene, _) = project.scenes()[0];
        let write = |text: &str| {
            let rows = binder_item_commands::get_binder_item_relationship(
                &ctx,
                &scene,
                &BinderItemRelationshipField::Contents,
            )
            .expect("the scene's rows");
            let prose = content_commands::get_content_multi(&ctx, &rows)
                .expect("rows")
                .into_iter()
                .flatten()
                .find(|row| row.role == ContentRole::SceneText);
            match prose {
                Some(mut row) => {
                    row.data = text.to_string();
                    content_commands::update_content(&ctx, None, &row.into()).expect("write");
                }
                None => {
                    content_commands::create_content(
                        &ctx,
                        None,
                        &CreateContentDto {
                            created_at: Utc::now(),
                            updated_at: Utc::now(),
                            uid: uuid::Uuid::new_v4(),
                            activated: true,
                            role: ContentRole::SceneText,
                            data: text.to_string(),
                        },
                        scene,
                        -1,
                    )
                    .expect("write");
                }
            }
        };
        let today = || {
            progress_snapshot_commands::get_all_progress_snapshot(&ctx)
                .expect("history")
                .into_iter()
                .find(|row| row.day == snapshot_day())
        };

        // Yesterday's totals, counted by another rule: 9000 for the text as loaded.
        write("one two three four");
        let yesterday = snapshot_day() - chrono::TimeDelta::days(1);
        progress_management_commands::record_progress_snapshot(
            &ctx,
            &RecordProgressSnapshotDto {
                work_id: project.work_id,
                day: yesterday,
                total_word_count: 9000,
                total_char_count: 0,
                book_item_ids: vec![],
                book_word_counts: vec![],
            },
        )
        .expect("yesterday's row");
        for row in progress_snapshot_commands::get_all_progress_snapshot(&ctx).expect("history") {
            progress_snapshot_commands::update_progress_snapshot(
                &ctx,
                &UpdateProgressSnapshotDto {
                    id: row.id,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                    day: row.day,
                    total_word_count: row.total_word_count,
                    total_char_count: row.total_char_count,
                    book_item_ids: row.book_item_ids,
                    book_word_counts: row.book_word_counts,
                    counting_rule: 0,
                    baseline_word_count: None,
                    baseline_book_word_counts: vec![],
                    ..Default::default()
                },
            )
            .expect("an older rule");
        }
        let recorder = ProgressRecorder::new(ctx.clone(), project.ids.clone());
        let due_and_written = |due, written| OpeningSnapshotDto { due, written };

        // As the project opens: recorded on return, from the four words loaded.
        assert_eq!(recorder.record_as_loaded(), due_and_written(true, true));
        let opened = today().expect("the day's row is there on return");
        assert_eq!(opened.total_word_count, 4);
        assert_eq!(opened.baseline_word_count, Some(4));
        // Asked again, there is none to make.
        assert_eq!(recorder.record_as_loaded(), due_and_written(false, false));

        // Three words typed at once, and the next record, as a save makes it: all
        // three are written.
        write("one two three four five six seven");
        assert!(recorder.record(
            project.work_id,
            frontend::progress_management::WordCountResultDto {
                total_word_count: 7,
                ..Default::default()
            },
        ));
        let row = today().expect("the day's row");
        assert_eq!(row.baseline_word_count, Some(4), "the text as loaded");
        assert_eq!(row.total_word_count - row.baseline_word_count.unwrap(), 3);
    }

    /// **The defect.** The snapshot was filed under UTC's today. In a zone
    /// more than a day ahead, the writer's today is never UTC's, so this fails
    /// whatever the hour it runs at.
    #[test]
    fn todays_snapshot_is_filed_under_the_writers_day() {
        let _ahead = override_writer_zone(Zone::a_day_ahead());
        let day = snapshot_day();
        assert_eq!(
            day.time(),
            chrono::NaiveTime::MIN,
            "a day key is a midnight"
        );
        assert!(
            day.date_naive() > Utc::now().date_naive(),
            "the writer's today, {}, is already past UTC's",
            day.date_naive(),
        );
    }
}
