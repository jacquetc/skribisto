// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! End-to-end: `record_progress_snapshot` upserts the daily row on the open WorkInfo.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use common::database::db_context::DbContext;
use common::event::EventHub;
use direct_access::ProgressSnapshotDto;
use direct_access::progress_snapshot::progress_snapshot_controller;
use direct_access::work::work_controller;
use progress_management::RecordProgressSnapshotDto;
use progress_management::counts_by_another_rule;
use progress_management::progress_management_controller::record_progress_snapshot;
use work_management::work_management_controller;
use work_management::{NewWorkDto, NewWorkTemplate};

fn day(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
}

fn snapshots(db: &DbContext) -> Vec<ProgressSnapshotDto> {
    progress_snapshot_controller::get_all(db).unwrap()
}

/// A row as `counts_by_another_rule` reads it: written at, rule, total, baseline, day.
type RuleRow = (DateTime<Utc>, i64, i64, Option<i64>, chrono::NaiveDate);

/// The history as `counts_by_another_rule` reads it.
fn rows(db: &DbContext) -> Vec<RuleRow> {
    snapshots(db)
        .iter()
        .map(|s| {
            (
                s.updated_at,
                s.counting_rule,
                s.total_word_count,
                s.baseline_word_count,
                s.day.date_naive(),
            )
        })
        .collect()
}

fn rec(work_id: u64, d: DateTime<Utc>, words: i64) -> RecordProgressSnapshotDto {
    RecordProgressSnapshotDto {
        work_id,
        day: d,
        total_word_count: words,
        total_char_count: words * 5,
        book_item_ids: vec![],
        book_word_counts: vec![],
    }
}

/// A fresh project, which creates the WorkInfo the snapshots hang off.
fn new_project(dir: &std::path::Path, db: &DbContext, hub: &Arc<EventHub>) -> u64 {
    work_management_controller::new_work(
        db,
        hub,
        &NewWorkDto {
            goal_unit: Default::default(),
            file_name: dir.join("Novel.skrib").to_str().unwrap().to_string(),
            title: String::new(),
            is_folder: false,
            template_kind: NewWorkTemplate::None,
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
    .expect("new_work");
    work_controller::get_all(db).unwrap().pop().unwrap().id
}

#[test]
fn record_progress_snapshot_upserts_by_day() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);

    record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2020-05-01T10:00:00+00:00"), 100),
    )
    .unwrap();
    assert_eq!(snapshots(&db).len(), 1, "first day recorded");

    // Same day, later time, different total → replaced in place (idempotent by day).
    record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2020-05-01T22:00:00+00:00"), 250),
    )
    .unwrap();
    let s = snapshots(&db);
    assert_eq!(s.len(), 1, "the same day must not pile up rows");
    assert_eq!(
        s[0].total_word_count, 250,
        "the row was updated to the new total"
    );
    assert_eq!(
        s[0].day,
        day("2020-05-01T00:00:00+00:00"),
        "keyed at midnight UTC"
    );

    // A new day → a second row.
    record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2020-05-02T09:00:00+00:00"), 400),
    )
    .unwrap();
    assert_eq!(snapshots(&db).len(), 2, "a new day adds a row");
}

/// A row filed under a day after today holds a total counted before today's.
///
/// Today is the writer's, so a row can sit under a later day without being from
/// the future: a Los Angeles evening was filed under the next day while
/// snapshots still followed UTC's calendar, and a writer who flies west goes
/// back to a day they already had. The row stays, with what it shows; today counts
/// the words since it, the count taken last, and the current count is today's, not
/// the newest day's.
#[test]
fn a_row_filed_under_a_later_day_stays_and_today_counts_from_it() {
    use progress_management::figures::{DayCount, taken_last};
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);

    record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2026-09-26T12:00:00+00:00"), 3000),
    )
    .unwrap();
    // 18:00 on the 27th in Los Angeles, filed under UTC's day: the 28th.
    record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2026-09-28T01:00:00+00:00"), 4000),
    )
    .unwrap();
    // 19:00 the same evening, filed under the writer's day: the 27th.
    record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2026-09-27T00:00:00+00:00"), 4500),
    )
    .unwrap();

    assert_eq!(
        days_and_totals(&db),
        vec![
            (day("2026-09-26T00:00:00+00:00"), 3000),
            (day("2026-09-27T00:00:00+00:00"), 4500),
            (day("2026-09-28T00:00:00+00:00"), 4000),
        ],
        "no row of another day is deleted"
    );
    assert_eq!(
        shown(&db),
        vec![
            (day("2026-09-27T00:00:00+00:00").date_naive(), 500),
            (day("2026-09-28T00:00:00+00:00").date_naive(), 1000),
        ],
        "the 28th keeps its 1000; the 27th shows the 500 since"
    );
    let current = taken_last(
        snapshots(&db).into_iter().map(|s| {
            let count = DayCount {
                date: s.day.date_naive(),
                words: s.total_word_count,
                baseline: s.baseline_word_count,
            };
            (count, s.updated_at, ())
        }),
        snapshots(&db)
            .iter()
            .map(|s| (s.day.date_naive(), s.updated_at)),
        Utc::now(),
    )
    .map(|(count, _, ())| count.words);
    assert_eq!(
        current,
        Some(4500),
        "the current count is the one taken last"
    );
}

/// Recording what the day's row already holds changes nothing, and says so.
///
/// A snapshot is saved with the project, so each row written is a change to save. A
/// caller that records after every save, and saves after every change, then saved for
/// ever: save, record, save. The use case wrote a new row at every call, the totals
/// unchanged or not.
#[test]
fn recording_the_same_totals_again_writes_nothing() {
    use common::event::{DirectAccessEntity, Origin};

    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    let morning = day("2020-05-01T10:00:00+00:00");
    let with_books = |words: i64| RecordProgressSnapshotDto {
        book_item_ids: vec![7, 9],
        book_word_counts: vec![words - 10, 10],
        ..rec(work_id, morning, words)
    };

    let first = record_progress_snapshot(&db, &hub, &with_books(100)).unwrap();
    assert!(first.written, "the first record of the day writes its row");
    let row = snapshots(&db).pop().expect("the row");

    // What is announced from here on: everything before is the first record's.
    let events = hub.subscribe_receiver();
    assert!(
        events.drain().count() > 0,
        "the first record was announced, so the channel is the one to watch"
    );
    let again = record_progress_snapshot(
        &db,
        &hub,
        &RecordProgressSnapshotDto {
            // Later the same day: the hour is not part of what is recorded.
            day: day("2020-05-01T22:00:00+00:00"),
            ..with_books(100)
        },
    )
    .unwrap();
    assert!(
        !again.written,
        "the same totals on the same day: nothing to write"
    );
    let after = snapshots(&db);
    assert_eq!(after.len(), 1);
    assert_eq!(
        (after[0].id, after[0].updated_at),
        (row.id, row.updated_at),
        "the row is the one that was there, untouched"
    );
    let raised: Vec<Origin> = events.try_iter().map(|e| e.origin).collect();
    assert!(
        !raised.iter().any(|o| matches!(
            o,
            Origin::DirectAccess(
                DirectAccessEntity::ProgressSnapshot(_) | DirectAccessEntity::WorkInfo(_)
            ) | Origin::ProgressManagement(_)
        )),
        "nothing changed, so nothing is announced: {raised:?}"
    );

    // Any difference is written: a total, or how it divides between the books.
    assert!(
        record_progress_snapshot(&db, &hub, &with_books(101))
            .unwrap()
            .written
    );
    let moved = RecordProgressSnapshotDto {
        book_word_counts: vec![80, 21],
        ..with_books(101)
    };
    assert!(record_progress_snapshot(&db, &hub, &moved).unwrap().written);
    assert!(!record_progress_snapshot(&db, &hub, &moved).unwrap().written);
    assert_eq!(snapshots(&db).len(), 1, "still one row for the day");

    // The same totals on another day are another row.
    let next = RecordProgressSnapshotDto {
        day: day("2020-05-02T09:00:00+00:00"),
        ..moved.clone()
    };
    assert!(record_progress_snapshot(&db, &hub, &next).unwrap().written);
    assert_eq!(snapshots(&db).len(), 2);
}

/// The same totals as the day's row are written again when another day's row was
/// written since: the words since that count are the day's (here 500 typed back after
/// the 28th counted 4000), and the day's row becomes the one written last.
#[test]
fn the_same_totals_are_written_again_after_another_day_was_counted() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);

    let today = rec(work_id, day("2026-09-27T00:00:00+00:00"), 4500);
    assert!(record_progress_snapshot(&db, &hub, &today).unwrap().written);
    // A row under the next day, as another zone's calendar filed it.
    let ahead = rec(work_id, day("2026-09-28T01:00:00+00:00"), 4000);
    assert!(record_progress_snapshot(&db, &hub, &ahead).unwrap().written);
    assert!(
        record_progress_snapshot(&db, &hub, &today).unwrap().written,
        "another day's count was taken since"
    );
    assert!(
        !record_progress_snapshot(&db, &hub, &today).unwrap().written,
        "and now the day's row is the count taken last"
    );
    assert_eq!(snapshots(&db).len(), 2);
    assert_eq!(
        shown(&db),
        vec![
            (day("2026-09-27T00:00:00+00:00").date_naive(), 500),
            (day("2026-09-28T00:00:00+00:00").date_naive(), 0),
        ],
        "the 28th was 500 words short of the 27th's count"
    );
}

/// Marks every recorded row as one written before counting rules were numbered, the
/// way a project last saved by an earlier build loads.
fn as_recorded_before_rules_were_numbered(db: &DbContext, hub: &Arc<EventHub>) {
    for row in snapshots(db) {
        progress_snapshot_controller::update(
            db,
            hub,
            &direct_access::UpdateProgressSnapshotDto {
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
        .unwrap();
    }
}

fn row_of(db: &DbContext, d: &str) -> ProgressSnapshotDto {
    snapshots(db)
        .into_iter()
        .find(|s| s.day == day(d))
        .expect("the day's row")
}

/// What a reader of the history takes as the words written on a row's day, for one
/// Book: the rise since the row before, or since the row's own baseline when it has one.
fn written(row: &ProgressSnapshotDto, before: &ProgressSnapshotDto, book: usize) -> i64 {
    let from = row
        .baseline_book_word_counts
        .get(book)
        .copied()
        .unwrap_or(before.book_word_counts[book]);
    row.book_word_counts[book] - from
}

/// A total counted by one rule is not measured from a total counted by another.
///
/// A project in `ja-JP` was counted by words until the rule changed, and per character
/// since: its total goes from a few hundred to several thousand with not a word
/// written. The day's words are the rise of the total since the day before, so the
/// first count under the new rule read as thousands of words written that day. The
/// row now carries a baseline by its own rule, and the day is measured from it.
#[test]
fn the_first_total_by_a_new_rule_is_not_a_days_writing() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    let book = |d: &str, words: i64| RecordProgressSnapshotDto {
        book_item_ids: vec![7],
        book_word_counts: vec![words],
        ..rec(work_id, day(d), words)
    };

    record_progress_snapshot(&db, &hub, &book("2026-12-01T20:00:00+00:00", 300)).unwrap();
    as_recorded_before_rules_were_numbered(&db, &hub);

    // The next day, the same text by the new rule.
    record_progress_snapshot(&db, &hub, &book("2026-12-02T09:00:00+00:00", 4200)).unwrap();
    let before = row_of(&db, "2026-12-01T00:00:00+00:00");
    let first = row_of(&db, "2026-12-02T00:00:00+00:00");
    assert_eq!(first.counting_rule, skribisto_model::counting::RULE);
    assert_eq!(first.baseline_word_count, Some(4200));
    assert_eq!(
        written(&first, &before, 0),
        0,
        "the change of rule is not 3900 words written"
    );

    // Later that day, 150 more: measured from the day's baseline, which stands.
    record_progress_snapshot(&db, &hub, &book("2026-12-02T18:00:00+00:00", 4350)).unwrap();
    let evening = row_of(&db, "2026-12-02T00:00:00+00:00");
    assert_eq!(evening.baseline_book_word_counts, vec![4200]);
    assert_eq!(written(&evening, &before, 0), 150);

    // Recording the same totals again is still nothing to write.
    let again =
        record_progress_snapshot(&db, &hub, &book("2026-12-02T19:00:00+00:00", 4350)).unwrap();
    assert!(!again.written);

    // The day after is counted from the count taken last, the evening's.
    record_progress_snapshot(&db, &hub, &book("2026-12-03T09:00:00+00:00", 4900)).unwrap();
    let next = row_of(&db, "2026-12-03T00:00:00+00:00");
    assert_eq!(next.baseline_word_count, Some(4350));
    assert_eq!(next.baseline_book_word_counts, vec![4350]);
    assert_eq!(written(&next, &evening, 0), 550);
}

/// The rule changes in the middle of a day that already has a row: what the day had
/// gained by the old rule stays written.
#[test]
fn a_day_already_begun_keeps_what_it_had_gained_by_the_old_rule() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    let books = |d: &str, a: i64, b: i64| RecordProgressSnapshotDto {
        book_item_ids: vec![7, 9],
        book_word_counts: vec![a, b],
        ..rec(work_id, day(d), a + b)
    };

    record_progress_snapshot(&db, &hub, &books("2026-12-01T20:00:00+00:00", 300, 50)).unwrap();
    // The morning of the 2nd by the old rule: 40 words written in the first Book.
    record_progress_snapshot(&db, &hub, &books("2026-12-02T09:00:00+00:00", 340, 50)).unwrap();
    as_recorded_before_rules_were_numbered(&db, &hub);

    // The afternoon by the new rule, the same text.
    record_progress_snapshot(&db, &hub, &books("2026-12-02T15:00:00+00:00", 4700, 50)).unwrap();
    let before = row_of(&db, "2026-12-01T00:00:00+00:00");
    let row = row_of(&db, "2026-12-02T00:00:00+00:00");
    assert_eq!(snapshots(&db).len(), 2);
    assert_eq!(row.baseline_word_count, Some(4710));
    assert_eq!(written(&row, &before, 0), 40);
    assert_eq!(written(&row, &before, 1), 0);
}

/// Today's row was recorded by an older rule, with no baseline, and so was the row
/// before it. The day's figure is then what the day had gained as that rule counted
/// it, plus what is written from now on by today's rule, and never the step between
/// the two rules: whether that gain is smaller than today's total or larger than it.
/// Larger, the baseline is below zero, which is only where the day is measured from.
#[test]
fn a_day_begun_by_an_older_rule_adds_what_is_written_from_now_to_what_it_had() {
    // (the day before, today as last recorded, the same text by today's rule)
    for (yesterday, today_then, today_now) in [
        (1000, 1040, 4700), // 40 gained, a larger total by today's rule
        (1000, 5000, 1200), // 4000 gained, a smaller total by today's rule
        (1000, 5000, 4000), // the gain is the whole of today's total
        (5000, 5000, 1200), // nothing gained yet
        (5000, 4000, 1200), // the day had lost words: nothing gained
    ] {
        let dir = tempfile::tempdir().unwrap();
        let db = DbContext::new().unwrap();
        let hub = Arc::new(EventHub::new());
        let work_id = new_project(dir.path(), &db, &hub);
        let book = |d: &str, words: i64| RecordProgressSnapshotDto {
            book_item_ids: vec![7],
            book_word_counts: vec![words],
            ..rec(work_id, day(d), words)
        };
        let case = format!("{yesterday}, {today_then}, {today_now}");
        let gained = (today_then - yesterday).max(0);

        record_progress_snapshot(&db, &hub, &book("2026-12-01T20:00:00+00:00", yesterday)).unwrap();
        record_progress_snapshot(&db, &hub, &book("2026-12-02T09:00:00+00:00", today_then))
            .unwrap();
        as_recorded_before_rules_were_numbered(&db, &hub);
        assert!(counts_by_another_rule(rows(&db)));

        // The same text by today's rule: the day says what it had gained, no more.
        record_progress_snapshot(&db, &hub, &book("2026-12-02T12:00:00+00:00", today_now)).unwrap();
        let before = row_of(&db, "2026-12-01T00:00:00+00:00");
        let row = row_of(&db, "2026-12-02T00:00:00+00:00");
        assert_eq!(row.baseline_word_count, Some(today_now - gained), "{case}");
        assert_eq!(written(&row, &before, 0), gained, "{case}");
        assert_eq!(
            row.total_word_count - row.baseline_word_count.unwrap(),
            gained,
            "{case}"
        );

        // 250 words more, then 50 fewer: each counted from there by today's rule.
        for (at, more) in [("15:00", 250), ("18:00", 200)] {
            record_progress_snapshot(
                &db,
                &hub,
                &book(&format!("2026-12-02T{at}:00+00:00"), today_now + more),
            )
            .unwrap();
            let row = row_of(&db, "2026-12-02T00:00:00+00:00");
            assert_eq!(written(&row, &before, 0), gained + more, "{case}");
            assert_eq!(
                row.total_word_count - row.baseline_word_count.unwrap(),
                gained + more,
                "{case}"
            );
        }
        // The day after is measured from this one's count, both by today's rule.
        record_progress_snapshot(
            &db,
            &hub,
            &book("2026-12-03T09:00:00+00:00", today_now + 300),
        )
        .unwrap();
        let next = row_of(&db, "2026-12-03T00:00:00+00:00");
        assert_eq!(next.baseline_word_count, Some(today_now + 200), "{case}");
        assert_eq!(
            written(&next, &row_of(&db, "2026-12-02T00:00:00+00:00"), 0),
            100,
            "{case}"
        );
    }
}

/// A row with nothing before it has nothing to be measured from, by any rule: it
/// starts at its own count. Every row recorded carries its baseline, the next day's
/// the count taken last.
#[test]
fn every_row_recorded_carries_its_baseline() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);

    record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2026-12-01T20:00:00+00:00"), 300),
    )
    .unwrap();
    as_recorded_before_rules_were_numbered(&db, &hub);
    // The only row, recorded again by today's rule: restamped, from its own count.
    let restamped = record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2026-12-01T21:00:00+00:00"), 300),
    )
    .unwrap();
    assert!(restamped.written, "the row now says which rule counted it");
    record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2026-12-02T09:00:00+00:00"), 800),
    )
    .unwrap();
    let mut rows = snapshots(&db);
    rows.sort_by_key(|row| row.day);
    for row in &rows {
        assert_eq!(row.counting_rule, skribisto_model::counting::RULE);
    }
    assert_eq!(
        rows.iter()
            .map(|row| row.baseline_word_count)
            .collect::<Vec<_>>(),
        vec![Some(300), Some(300)]
    );
}

/// Marks the row filed under `d` as one counted by another numbered rule than today's,
/// its baseline kept: a day recorded by a build one rule behind.
fn as_counted_by_another_rule(db: &DbContext, hub: &Arc<EventHub>, d: &str) {
    let row = row_of(db, d);
    progress_snapshot_controller::update(
        db,
        hub,
        &direct_access::UpdateProgressSnapshotDto {
            id: row.id,
            created_at: row.created_at,
            updated_at: row.updated_at,
            day: row.day,
            total_word_count: row.total_word_count,
            total_char_count: row.total_char_count,
            book_item_ids: row.book_item_ids,
            book_word_counts: row.book_word_counts,
            counting_rule: skribisto_model::counting::RULE + 1,
            baseline_word_count: row.baseline_word_count,
            baseline_book_word_counts: row.baseline_book_word_counts,
            ..Default::default()
        },
    )
    .unwrap();
}

/// The first record after a change of rule, made on the text as the project was
/// opened, loses nothing of the day: what is written afterwards is all counted. Made
/// only at the first save, it took the words written before that save into the
/// baseline (50,000 the day before; 100 written and saved read as none, and 400 more
/// as 400).
#[test]
fn a_first_record_made_as_the_project_opens_loses_none_of_the_days_words() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    let book = |d: &str, words: i64| RecordProgressSnapshotDto {
        book_item_ids: vec![7],
        book_word_counts: vec![words],
        ..rec(work_id, day(d), words)
    };
    record_progress_snapshot(&db, &hub, &book("2026-12-01T20:00:00+00:00", 50_000)).unwrap();
    as_recorded_before_rules_were_numbered(&db, &hub);
    assert!(counts_by_another_rule(rows(&db)));

    // Opened: the same text, 61,000 by the new rule.
    record_progress_snapshot(&db, &hub, &book("2026-12-02T08:00:00+00:00", 61_000)).unwrap();
    assert!(!counts_by_another_rule(rows(&db)));
    let before = row_of(&db, "2026-12-01T00:00:00+00:00");
    // 100 written, saved; then 400 more.
    record_progress_snapshot(&db, &hub, &book("2026-12-02T09:00:00+00:00", 61_100)).unwrap();
    assert_eq!(
        written(&row_of(&db, "2026-12-02T00:00:00+00:00"), &before, 0),
        100
    );
    record_progress_snapshot(&db, &hub, &book("2026-12-02T10:00:00+00:00", 61_500)).unwrap();
    let row = row_of(&db, "2026-12-02T00:00:00+00:00");
    assert_eq!(written(&row, &before, 0), 500);
    assert_eq!(row.total_word_count - row.baseline_word_count.unwrap(), 500);
}

/// The rule changes a second time in a day that already has its baseline: what the
/// day had gained since that baseline stays written.
#[test]
fn a_second_change_of_rule_in_a_day_keeps_what_the_day_had_gained() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    let book = |d: &str, words: i64| RecordProgressSnapshotDto {
        book_item_ids: vec![7],
        book_word_counts: vec![words],
        ..rec(work_id, day(d), words)
    };
    record_progress_snapshot(&db, &hub, &book("2026-12-01T20:00:00+00:00", 300)).unwrap();
    as_recorded_before_rules_were_numbered(&db, &hub);
    record_progress_snapshot(&db, &hub, &book("2026-12-02T09:00:00+00:00", 4200)).unwrap();
    record_progress_snapshot(&db, &hub, &book("2026-12-02T12:00:00+00:00", 4350)).unwrap();
    as_counted_by_another_rule(&db, &hub, "2026-12-02T00:00:00+00:00");

    // The same text by today's rule, 20 words later.
    record_progress_snapshot(&db, &hub, &book("2026-12-02T15:00:00+00:00", 9020)).unwrap();
    let before = row_of(&db, "2026-12-01T00:00:00+00:00");
    let row = row_of(&db, "2026-12-02T00:00:00+00:00");
    assert_eq!(row.counting_rule, skribisto_model::counting::RULE);
    assert_eq!(row.baseline_word_count, Some(9020 - 150));
    assert_eq!(
        written(&row, &before, 0),
        150,
        "the 20 are not told from the rule"
    );
}

/// A row a zone change filed under the next day stays with its baseline and figure;
/// the writer's own day, recorded after it, counts from it.
#[test]
fn a_baseline_filed_under_a_later_day_stays_and_the_day_counts_from_it() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    let book = |d: &str, words: i64| RecordProgressSnapshotDto {
        book_item_ids: vec![7],
        book_word_counts: vec![words],
        ..rec(work_id, day(d), words)
    };
    record_progress_snapshot(&db, &hub, &book("2026-12-01T20:00:00+00:00", 300)).unwrap();
    as_recorded_before_rules_were_numbered(&db, &hub);
    // Filed under the 3rd, on a calendar ahead of the writer's.
    record_progress_snapshot(&db, &hub, &book("2026-12-03T01:00:00+00:00", 4200)).unwrap();
    record_progress_snapshot(&db, &hub, &book("2026-12-03T02:00:00+00:00", 4350)).unwrap();

    // The writer's own calendar says the 2nd.
    record_progress_snapshot(&db, &hub, &book("2026-12-02T20:00:00+00:00", 4400)).unwrap();
    assert_eq!(snapshots(&db).len(), 3);
    let later = row_of(&db, "2026-12-03T00:00:00+00:00");
    let row = row_of(&db, "2026-12-02T00:00:00+00:00");
    assert_eq!(
        later.baseline_word_count,
        Some(4200),
        "150 written on the 3rd"
    );
    assert_eq!(row.baseline_word_count, Some(4350));
    assert_eq!(row.total_word_count - 4350, 50, "the 50 since");
}

/// A Book that is not in the day's baseline starts from its own count, and the
/// baselines of the others stand.
///
/// Such a Book is either new, and then its first recorded day gives no figure
/// whatever it is measured from (there is no entry before it), or one that was
/// counted on earlier days by the other rule and had no prose to count when the
/// baseline was taken: brought back, it is not a day's writing. Measured from 0, a
/// Book restored from the trash would read as written whole that day.
#[test]
fn a_book_missing_from_the_days_baseline_starts_from_its_own_count() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    let books = |d: &str, counts: &[(u64, i64)]| RecordProgressSnapshotDto {
        book_item_ids: counts.iter().map(|c| c.0).collect(),
        book_word_counts: counts.iter().map(|c| c.1).collect(),
        ..rec(work_id, day(d), counts.iter().map(|c| c.1).sum())
    };
    // Two Books by the old rule; the second has nothing to count as the project opens.
    record_progress_snapshot(
        &db,
        &hub,
        &books("2026-12-01T20:00:00+00:00", &[(7, 300), (9, 40_000)]),
    )
    .unwrap();
    as_recorded_before_rules_were_numbered(&db, &hub);
    record_progress_snapshot(&db, &hub, &books("2026-12-02T08:00:00+00:00", &[(7, 1000)])).unwrap();

    // Later: 20 words in the first, the second back, and a third begun.
    record_progress_snapshot(
        &db,
        &hub,
        &books(
            "2026-12-02T18:00:00+00:00",
            &[(7, 1020), (9, 52_000), (11, 500)],
        ),
    )
    .unwrap();
    let before = row_of(&db, "2026-12-01T00:00:00+00:00");
    let row = row_of(&db, "2026-12-02T00:00:00+00:00");
    assert_eq!(row.baseline_word_count, Some(1000));
    assert_eq!(row.baseline_book_word_counts, vec![1000, 52_000, 500]);
    assert_eq!(written(&row, &before, 0), 20);
    assert_eq!(written(&row, &before, 1), 0, "not 52,000 written in a day");
}

/// Totals no text can have are recorded without overflow.
#[test]
fn absurd_totals_are_recorded_without_overflow() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    let book = |d: &str, words: i64| RecordProgressSnapshotDto {
        book_item_ids: vec![7],
        book_word_counts: vec![words],
        total_word_count: words,
        ..rec(work_id, day(d), 0)
    };
    record_progress_snapshot(&db, &hub, &book("2026-12-01T20:00:00+00:00", i64::MIN)).unwrap();
    record_progress_snapshot(&db, &hub, &book("2026-12-02T09:00:00+00:00", i64::MAX)).unwrap();
    as_recorded_before_rules_were_numbered(&db, &hub);
    record_progress_snapshot(&db, &hub, &book("2026-12-02T10:00:00+00:00", i64::MIN)).unwrap();
    as_counted_by_another_rule(&db, &hub, "2026-12-02T00:00:00+00:00");
    record_progress_snapshot(&db, &hub, &book("2026-12-02T11:00:00+00:00", i64::MAX)).unwrap();
    assert_eq!(snapshots(&db).len(), 2);
}

// ── The record made as a project opens ────────────────────────────────────────────

use progress_management::progress_management_controller::record_opening_snapshot;
use progress_management::{OpeningSnapshotDto, RecordOpeningSnapshotDto};

/// A Book holding one scene whose prose is `prose`, in the Work's first binder: the
/// Book's id and the id of the scene's prose row.
fn book_with_a_scene(db: &DbContext, hub: &Arc<EventHub>, work_id: u64, prose: &str) -> (u64, u64) {
    use common::direct_access::work::WorkRelationshipField;
    use common::entities::{BinderItemRole, BinderItemSubRole, ContentRole};
    use direct_access::binder_item::binder_item_controller;
    use direct_access::binder_item::dtos::CreateBinderItemDto;
    use direct_access::content::content_controller;
    use direct_access::content::dtos::CreateContentDto;

    let mut undo = common::undo_redo::UndoRedoManager::new();
    let binder = work_controller::get_relationship(db, &work_id, &WorkRelationshipField::Binders)
        .expect("binders")[0];
    let mut row = |role, sub_role, indent| {
        binder_item_controller::create(
            db,
            hub,
            &mut undo,
            None,
            &CreateBinderItemDto {
                status: None,
                role,
                sub_role,
                indent,
                activated: true,
                is_exportable: true,
                ..Default::default()
            },
            binder,
            -1,
        )
        .expect("row")
        .id
    };
    let book = row(BinderItemRole::Folder, BinderItemSubRole::Book, 0);
    let scene = row(BinderItemRole::Item, BinderItemSubRole::Scene, 1);
    let text = content_controller::create(
        db,
        hub,
        &mut undo,
        None,
        &CreateContentDto {
            role: ContentRole::SceneText,
            activated: true,
            data: prose.into(),
            ..Default::default()
        },
        scene,
        -1,
    )
    .expect("prose")
    .id;
    (book, text)
}

fn opening(work_id: u64, d: &str) -> RecordOpeningSnapshotDto {
    RecordOpeningSnapshotDto {
        work_id,
        day: day(d),
    }
}

/// While the history is counted by today's rule, or there is none, no record is due
/// as a project opens: nothing is counted, written or announced.
#[test]
fn no_opening_record_is_due_while_the_history_is_by_todays_rule() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    book_with_a_scene(&db, &hub, work_id, "one two three four");
    let nothing = OpeningSnapshotDto {
        due: false,
        written: false,
    };

    let asked = opening(work_id, "2026-12-02T08:00:00+00:00");
    assert_eq!(record_opening_snapshot(&db, &hub, &asked).unwrap(), nothing);
    assert!(snapshots(&db).is_empty(), "no history, and none begun");

    record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2026-12-01T20:00:00+00:00"), 9000),
    )
    .unwrap();
    let before = snapshots(&db);
    assert_eq!(record_opening_snapshot(&db, &hub, &asked).unwrap(), nothing);
    assert_eq!(snapshots(&db), before, "the history is as it was");

    // A Work that is not open is an error, not a record that was not due.
    assert!(
        record_opening_snapshot(&db, &hub, &opening(9_999_999, "2026-12-02T08:00:00+00:00"))
            .is_err()
    );
}

/// The history ends on totals counted by another rule: the record is due, and it is
/// made from the text as it is at the call, counted as `count_words` counts and
/// recorded as `record_progress_snapshot` records. Asked again, none is due. What is
/// written afterwards is all counted as written.
#[test]
fn the_opening_record_takes_the_days_baseline_from_the_text_as_it_is() {
    use direct_access::content::content_controller;

    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    let (book, text) = book_with_a_scene(&db, &hub, work_id, "one two three four");
    let counted = |words: i64| RecordProgressSnapshotDto {
        book_item_ids: vec![book],
        book_word_counts: vec![words],
        ..rec(work_id, day("2026-12-01T20:00:00+00:00"), words)
    };
    record_progress_snapshot(&db, &hub, &counted(9000)).unwrap();
    as_recorded_before_rules_were_numbered(&db, &hub);

    let asked = opening(work_id, "2026-12-02T08:00:00+00:00");
    assert_eq!(
        record_opening_snapshot(&db, &hub, &asked).unwrap(),
        OpeningSnapshotDto {
            due: true,
            written: true
        }
    );
    let before = row_of(&db, "2026-12-01T00:00:00+00:00");
    let opened = row_of(&db, "2026-12-02T00:00:00+00:00");
    assert_eq!(opened.counting_rule, skribisto_model::counting::RULE);
    assert_eq!(
        (opened.total_word_count, opened.total_char_count),
        (4, Some(18))
    );
    assert_eq!(
        (
            opened.book_item_ids.clone(),
            opened.book_word_counts.clone()
        ),
        (vec![book], vec![4])
    );
    assert_eq!(opened.baseline_word_count, Some(4));
    assert_eq!(opened.baseline_book_word_counts, vec![4]);
    assert_eq!(written(&opened, &before, 0), 0, "not 8996 words lost");
    assert!(!counts_by_another_rule(rows(&db)));

    // Asked again the same day, and the day after: none is due, nothing changes.
    for d in ["2026-12-02T09:00:00+00:00", "2026-12-03T09:00:00+00:00"] {
        let history = snapshots(&db);
        assert_eq!(
            record_opening_snapshot(&db, &hub, &opening(work_id, d)).unwrap(),
            OpeningSnapshotDto {
                due: false,
                written: false
            }
        );
        assert_eq!(snapshots(&db), history);
    }

    // Three words more, recorded as a save records them: all three are the day's.
    let mut row = content_controller::get(&db, &text).unwrap().unwrap();
    row.data = "one two three four five six seven".into();
    content_controller::update(
        &db,
        &hub,
        &mut common::undo_redo::UndoRedoManager::new(),
        None,
        &row.into(),
    )
    .unwrap();
    record_progress_snapshot(
        &db,
        &hub,
        &RecordProgressSnapshotDto {
            day: day("2026-12-02T18:00:00+00:00"),
            ..counted(7)
        },
    )
    .unwrap();
    let evening = row_of(&db, "2026-12-02T00:00:00+00:00");
    assert_eq!(
        evening.baseline_word_count,
        Some(4),
        "the text as it was opened"
    );
    assert_eq!(written(&evening, &before, 0), 3);
}

/// Gives the row filed under `d` the instant `at` as the one it was last written at.
fn as_written_at(db: &DbContext, hub: &Arc<EventHub>, d: &str, at: DateTime<Utc>) {
    let mut update = direct_access::UpdateProgressSnapshotDto::from(row_of(db, d));
    update.updated_at = at;
    progress_snapshot_controller::update(db, hub, &update).unwrap();
}

/// The days of the history with their totals, in order.
fn days_and_totals(db: &DbContext) -> Vec<(DateTime<Utc>, i64)> {
    let mut rows: Vec<(DateTime<Utc>, i64)> = snapshots(db)
        .into_iter()
        .map(|s| (s.day, s.total_word_count))
        .collect();
    rows.sort();
    rows
}

/// What each day shows as written, as the window reads the totals.
fn shown(db: &DbContext) -> Vec<(chrono::NaiveDate, i64)> {
    use progress_management::figures::{DayCount, days_written, one_per_day};
    days_written(&one_per_day(
        snapshots(db)
            .into_iter()
            .map(|s| {
                let count = DayCount {
                    date: s.day.date_naive(),
                    words: s.total_word_count,
                    baseline: s.baseline_word_count,
                };
                (count, s.updated_at)
            })
            .collect(),
    ))
}

/// A copy brought in from a computer whose clock is ahead: its row for its own
/// today was written a minute ago by its clock, and filed under its calendar's day.
/// A row of the same day gives way as the day's own does. A later day written after
/// this clock's now is never deleted nor in the way: today's row is filed, the later
/// day keeps what it shows (100, by a baseline at yesterday's 900), and today shows
/// the words since the count taken last, that day's 1000: 100 of the 200 since
/// yesterday, none twice.
#[test]
fn a_copy_from_a_computer_whose_clock_is_ahead_is_never_deleted_nor_in_the_way() {
    let today = "2026-11-02T00:00:00+00:00";
    let yesterday = "2026-11-01T00:00:00+00:00";
    let minute = chrono::TimeDelta::minutes(1);
    for (ahead, later) in [
        (chrono::TimeDelta::minutes(5), 0),
        (chrono::TimeDelta::days(1), 1),
        (chrono::TimeDelta::days(2), 2),
        (chrono::TimeDelta::days(3), 3),
        (chrono::TimeDelta::days(400), 400),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let db = DbContext::new().unwrap();
        let hub = Arc::new(EventHub::new());
        let work_id = new_project(dir.path(), &db, &hub);
        record_progress_snapshot(&db, &hub, &rec(work_id, day(yesterday), 900)).unwrap();
        let theirs = day(today) + chrono::TimeDelta::days(later);
        record_progress_snapshot(&db, &hub, &rec(work_id, theirs, 1000)).unwrap();
        as_written_at(&db, &hub, &theirs.to_rfc3339(), Utc::now() + ahead - minute);

        let recorded =
            record_progress_snapshot(&db, &hub, &rec(work_id, day(today), 1100)).unwrap();
        assert!(recorded.written, "{ahead}");
        let (expected_rows, expected_shown) = if later == 0 {
            (
                vec![(day(yesterday), 900), (day(today), 1100)],
                vec![(day(today).date_naive(), 200)],
            )
        } else {
            (
                vec![(day(yesterday), 900), (day(today), 1100), (theirs, 1000)],
                vec![(day(today).date_naive(), 100), (theirs.date_naive(), 100)],
            )
        };
        assert_eq!(days_and_totals(&db), expected_rows, "{ahead}");
        assert_eq!(shown(&db), expected_shown, "{ahead}");
    }
}

/// The same table, when the row brought in was counted by the older rule: no row is
/// deleted, today's row is filed in front of it, and the row keeps its figure by a
/// baseline, the total of the row that was before it (yesterday's 900): it read as
/// 100 words written, and still does.
#[test]
fn a_row_of_an_older_rule_ahead_is_kept_with_its_figure_and_today_is_filed() {
    let today = "2026-11-02T00:00:00+00:00";
    let yesterday = "2026-11-01T00:00:00+00:00";
    let minute = chrono::TimeDelta::minutes(1);
    for (ahead, later) in [
        (chrono::TimeDelta::days(1), 1),
        (chrono::TimeDelta::days(2), 2),
        (chrono::TimeDelta::days(3), 3),
        (chrono::TimeDelta::days(400), 400),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let db = DbContext::new().unwrap();
        let hub = Arc::new(EventHub::new());
        let work_id = new_project(dir.path(), &db, &hub);
        record_progress_snapshot(&db, &hub, &rec(work_id, day(yesterday), 900)).unwrap();
        let theirs = day(today) + chrono::TimeDelta::days(later);
        record_progress_snapshot(&db, &hub, &rec(work_id, theirs, 1000)).unwrap();
        as_recorded_before_rules_were_numbered(&db, &hub);
        as_written_at(&db, &hub, &theirs.to_rfc3339(), Utc::now() + ahead - minute);

        let recorded =
            record_progress_snapshot(&db, &hub, &rec(work_id, day(today), 1100)).unwrap();
        assert!(recorded.written, "{ahead}");
        assert_eq!(
            days_and_totals(&db),
            vec![(day(yesterday), 900), (day(today), 1100), (theirs, 1000)],
            "{ahead}"
        );
        let kept = row_of(&db, &theirs.to_rfc3339());
        assert_eq!(kept.counting_rule, 0, "{ahead}");
        assert_eq!(kept.baseline_word_count, Some(900), "{ahead}");
    }
}

/// This clock eight hours slow, across midnight: the history holds the next day,
/// written at 05:00, and this clock says 22:00 the evening before. A record of that
/// evening's day deletes nothing of the next day, which keeps what it shows; the
/// evening keeps what it showed and adds the words since the count taken last, the
/// next day's.
#[test]
fn a_clock_hours_slow_across_midnight_deletes_no_later_day() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    let before = "2026-11-01T00:00:00+00:00";
    let evening = "2026-11-02T00:00:00+00:00";
    let next = "2026-11-03T00:00:00+00:00";
    record_progress_snapshot(&db, &hub, &rec(work_id, day(before), 800)).unwrap();
    record_progress_snapshot(&db, &hub, &rec(work_id, day(evening), 900)).unwrap();
    record_progress_snapshot(&db, &hub, &rec(work_id, day(next), 1000)).unwrap();
    as_written_at(&db, &hub, next, Utc::now() + chrono::TimeDelta::hours(7));
    assert_eq!(
        shown(&db),
        vec![
            (day(evening).date_naive(), 100),
            (day(next).date_naive(), 100)
        ]
    );
    let recorded = record_progress_snapshot(&db, &hub, &rec(work_id, day(evening), 1100)).unwrap();
    assert!(recorded.written);
    assert_eq!(
        days_and_totals(&db),
        vec![(day(before), 800), (day(evening), 1100), (day(next), 1000)]
    );
    // 300 words since the day before: the next day shows 100 of them, the evening 200.
    assert_eq!(
        shown(&db),
        vec![
            (day(evening).date_naive(), 200),
            (day(next).date_naive(), 100)
        ]
    );
}

/// A row of the same day written long after now is the day's own row: replaced.
#[test]
fn a_row_of_the_same_day_written_later_than_now_stops_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    let today = "2026-11-02T00:00:00+00:00";
    record_progress_snapshot(&db, &hub, &rec(work_id, day(today), 1000)).unwrap();
    as_written_at(&db, &hub, today, Utc::now() + chrono::TimeDelta::days(30));
    let recorded = record_progress_snapshot(&db, &hub, &rec(work_id, day(today), 1100)).unwrap();
    assert!(recorded.written);
    assert_eq!(days_and_totals(&db), vec![(day(today), 1100)]);
}

/// This clock set back a month. No day written later is deleted, and every one keeps
/// what it shows; today's total is filed under the day asked for, which keeps what it
/// showed and adds the words since the count taken last, the latest day's. Further back
/// than every row, it is filed there too, from the count it just took.
#[test]
fn a_clock_set_back_deletes_no_day_and_changes_none_it_shows() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    let days = [
        ("2026-11-01T00:00:00+00:00", 900),
        ("2026-11-02T00:00:00+00:00", 1000),
        ("2026-11-03T00:00:00+00:00", 1200),
        ("2026-11-10T00:00:00+00:00", 1500),
    ];
    for (d, words) in days {
        record_progress_snapshot(&db, &hub, &rec(work_id, day(d), words)).unwrap();
        as_written_at(&db, &hub, d, Utc::now() + chrono::TimeDelta::days(30));
    }
    let shows = |d: &str| {
        shown(&db)
            .into_iter()
            .find(|(date, _)| *date == day(d).date_naive())
            .map(|(_, w)| w)
    };
    assert!(
        record_progress_snapshot(
            &db,
            &hub,
            &rec(work_id, day("2026-11-02T09:00:00+00:00"), 2000)
        )
        .unwrap()
        .written
    );
    assert_eq!(days_and_totals(&db).len(), 4);
    assert_eq!(shows("2026-11-03T00:00:00+00:00"), Some(200));
    assert_eq!(shows("2026-11-10T00:00:00+00:00"), Some(300));
    // It showed 100; 500 since the count taken last, the 10th's 1500.
    assert_eq!(shows("2026-11-02T00:00:00+00:00"), Some(600));

    let long_past = rec(work_id, day("2026-10-20T09:00:00+00:00"), 2000);
    assert!(
        record_progress_snapshot(&db, &hub, &long_past)
            .unwrap()
            .written
    );
    assert_eq!(days_and_totals(&db).len(), 5, "every later day is kept");
    assert_eq!(shows("2026-11-03T00:00:00+00:00"), Some(200));
    assert_eq!(shows("2026-11-10T00:00:00+00:00"), Some(300));
}

/// The record made as a project opens, when the history counted by another rule
/// holds today's row and the next day's, both written later than this clock's now:
/// 11-01 at 800, 11-02 at 1000 and 11-03 at 1200, the manuscript four words. The
/// next day is not deleted; today's row is filed in front of it with the opening's
/// baseline, and the next day keeps its figure by a baseline of its own. Three words
/// typed afterwards are today's, and no day counts another day's words.
#[test]
fn an_opening_record_by_a_clock_behind_keeps_its_baseline_and_every_days_figure() {
    use direct_access::content::content_controller;

    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    let (book, text) = book_with_a_scene(&db, &hub, work_id, "one two three four");
    let counted = |d: &str, words: i64| RecordProgressSnapshotDto {
        book_item_ids: vec![book],
        book_word_counts: vec![words],
        ..rec(work_id, day(d), words)
    };
    for (d, words) in [
        ("2026-11-01T00:00:00+00:00", 800),
        ("2026-11-02T00:00:00+00:00", 1000),
        ("2026-11-03T00:00:00+00:00", 1200),
    ] {
        record_progress_snapshot(&db, &hub, &counted(d, words)).unwrap();
    }
    as_recorded_before_rules_were_numbered(&db, &hub);
    for d in ["2026-11-02T00:00:00+00:00", "2026-11-03T00:00:00+00:00"] {
        as_written_at(&db, &hub, d, Utc::now() + chrono::TimeDelta::days(30));
    }

    assert_eq!(
        record_opening_snapshot(&db, &hub, &opening(work_id, "2026-11-02T08:00:00+00:00")).unwrap(),
        OpeningSnapshotDto {
            due: true,
            written: true
        }
    );
    let first = row_of(&db, "2026-11-01T00:00:00+00:00");
    let today = row_of(&db, "2026-11-02T00:00:00+00:00");
    let next = row_of(&db, "2026-11-03T00:00:00+00:00");
    assert_eq!(
        (today.total_word_count, today.counting_rule),
        (4, skribisto_model::counting::RULE)
    );
    assert_eq!(today.baseline_word_count, Some(4 - 200));
    assert_eq!(written(&today, &first, 0), 200, "what the day had gained");
    assert_eq!(
        (next.total_word_count, next.counting_rule),
        (1200, 0),
        "the next day stays as it was written"
    );
    assert_eq!(next.baseline_word_count, Some(1000));
    assert_eq!(written(&next, &today, 0), 200, "and reads as it did");
    // Opened again, none is due and nothing is counted again.
    assert_eq!(
        record_opening_snapshot(&db, &hub, &opening(work_id, "2026-11-02T09:00:00+00:00")).unwrap(),
        OpeningSnapshotDto {
            due: false,
            written: false
        }
    );

    // Three words typed, recorded as a save records them: all three are today's.
    let mut row = content_controller::get(&db, &text).unwrap().unwrap();
    row.data = "one two three four five six seven".into();
    content_controller::update(
        &db,
        &hub,
        &mut common::undo_redo::UndoRedoManager::new(),
        None,
        &row.into(),
    )
    .unwrap();
    assert!(
        record_progress_snapshot(&db, &hub, &counted("2026-11-02T18:00:00+00:00", 7))
            .unwrap()
            .written
    );
    let today = row_of(&db, "2026-11-02T00:00:00+00:00");
    let next = row_of(&db, "2026-11-03T00:00:00+00:00");
    assert_eq!(today.baseline_word_count, Some(4 - 200));
    assert_eq!(written(&today, &first, 0), 203);
    assert_eq!(written(&next, &today, 0), 200);
    assert_eq!(snapshots(&db).len(), 3);
}

/// Two rows written at one instant, of different rules: whether a record is due
/// as the project opens is read by the one order every reader keeps (the larger
/// baseline, then the rule's number), never by the order the rows are stored in.
#[test]
fn whether_a_record_is_due_never_rests_on_the_order_rows_are_stored_in() {
    let at = day("2026-11-02T10:00:00+00:00");
    let d = at.date_naive();
    let rule_now: i64 = skribisto_model::counting::RULE;
    let older = (at, rule_now - 1, 1000, Some(950), d);
    let today = (at, rule_now, 1000, Some(900), d);
    for rows in [vec![older, today], vec![today, older]] {
        assert!(
            counts_by_another_rule(rows),
            "the larger baseline, the older rule's"
        );
    }
    let today_alike = (at, rule_now, 1000, Some(950), d);
    for rows in [vec![older, today_alike], vec![today_alike, older]] {
        assert!(
            !counts_by_another_rule(rows),
            "a full tie goes to the larger rule's number"
        );
    }
}

/// Two rows of yesterday written at one instant with the same count and baseline, one
/// by an older rule and one by today's: a record of today counts the words since
/// yesterday's count, by today's rule, in whichever order the two rows are stored.
/// Before, the record took the row stored last as the count taken last, and when that
/// was the older rule's it counted nothing for the day: today showed 250 or 0.
#[test]
fn the_count_a_record_goes_on_from_never_rests_on_the_order_rows_are_stored_in() {
    use direct_access::progress_snapshot::dtos::CreateProgressSnapshotDto;
    use progress_management::figures::{DayCount, days_written, one_per_day};
    let rule_now: i64 = skribisto_model::counting::RULE;
    let at = day("2026-11-01T10:00:00+00:00");
    for older_first in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let db = DbContext::new().unwrap();
        let hub = Arc::new(EventHub::new());
        let work_id = new_project(dir.path(), &db, &hub);
        let work_info = direct_access::work_info::work_info_controller::get_all(&db)
            .unwrap()
            .pop()
            .unwrap()
            .id;
        let rules = if older_first {
            [rule_now - 1, rule_now]
        } else {
            [rule_now, rule_now - 1]
        };
        for rule in rules {
            progress_snapshot_controller::create(
                &db,
                &hub,
                &CreateProgressSnapshotDto {
                    created_at: at,
                    updated_at: at,
                    day: day("2026-11-01T00:00:00+00:00"),
                    total_word_count: 1000,
                    total_char_count: Some(5000),
                    book_item_ids: vec![],
                    book_word_counts: vec![],
                    counting_rule: rule,
                    baseline_word_count: Some(900),
                    baseline_book_word_counts: vec![],
                    ..Default::default()
                },
                work_info,
                -1,
            )
            .unwrap();
        }
        assert!(
            !counts_by_another_rule(rows(&db)),
            "no opening record is due"
        );

        record_progress_snapshot(
            &db,
            &hub,
            &rec(work_id, day("2026-11-02T18:00:00+00:00"), 1250),
        )
        .unwrap();
        let shown = days_written(&one_per_day(
            snapshots(&db)
                .into_iter()
                .map(|s| {
                    let count = DayCount {
                        date: s.day.date_naive(),
                        words: s.total_word_count,
                        baseline: s.baseline_word_count,
                    };
                    (count, s.updated_at)
                })
                .collect(),
        ));
        assert_eq!(
            shown.last().map(|(_, w)| *w),
            Some(250),
            "older rule stored first: {older_first}"
        );
    }
}

/// The row a record writes after one stamped ahead of this clock (a millisecond
/// after it) stays the row written last once both instants have been through the
/// form rows are kept in, to the millisecond (`common::entities::ProgressSnapshot`):
/// the step a record takes is one that form keeps. A step finer than a millisecond
/// would come back as the same instant, and the earlier row, holding more words,
/// would be read as the count taken last.
#[test]
fn the_row_written_last_stays_last_through_the_millisecond_form_rows_are_kept_in() {
    use chrono::{DurationRound, TimeDelta};
    use progress_management::figures::{DayCount, taken_last};
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);

    let yesterday = "2026-11-01T00:00:00+00:00";
    record_progress_snapshot(&db, &hub, &rec(work_id, day(yesterday), 1000)).unwrap();
    let ahead = (Utc::now() + TimeDelta::hours(1))
        .duration_trunc(TimeDelta::milliseconds(1))
        .unwrap();
    as_written_at(&db, &hub, yesterday, ahead);
    // Words cut since: today holds fewer than yesterday's row.
    record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2026-11-02T00:00:00+00:00"), 900),
    )
    .unwrap();

    let kept = |at: DateTime<Utc>| -> DateTime<Utc> {
        let row = common::entities::ProgressSnapshot {
            updated_at: at,
            ..Default::default()
        };
        let text = serde_json::to_string(&row).unwrap();
        serde_json::from_str::<common::entities::ProgressSnapshot>(&text)
            .unwrap()
            .updated_at
    };
    let rows: Vec<_> = snapshots(&db)
        .into_iter()
        .map(|s| {
            let count = DayCount {
                date: s.day.date_naive(),
                words: s.total_word_count,
                baseline: s.baseline_word_count,
            };
            (count, kept(s.updated_at), ())
        })
        .collect();
    let stamps: Vec<DateTime<Utc>> = rows.iter().map(|(_, at, ())| *at).collect();
    assert!(stamps.iter().all(|at| *at >= ahead), "{stamps:?}");
    assert_eq!(
        taken_last(
            rows.clone(),
            rows.iter()
                .map(|(count, at, ())| (count.date, *at))
                .collect::<Vec<_>>(),
            Utc::now()
        )
        .map(|(count, _, ())| count.words),
        Some(900),
        "the row written last, as kept"
    );
}

/// What a merge joined a day from stays with the day: a record of the day writes its
/// new row with the parts of the row it replaces, whatever it adds, and a record of
/// another day gives its row none.
#[test]
fn a_record_of_a_joined_day_keeps_what_it_was_joined_from() {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    let work_id = new_project(dir.path(), &db, &hub);
    record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2026-12-01T09:00:00+00:00"), 100),
    )
    .unwrap();
    let mut update =
        direct_access::UpdateProgressSnapshotDto::from(row_of(&db, "2026-12-01T00:00:00+00:00"));
    update.joined_states = vec![
        "0123456789abcdef0123456789abcdef".into(),
        "fedcba9876543210fedcba9876543210".into(),
    ];
    update.joined_word_counts = vec![40, 25];
    update.joined_book_parts = vec![1];
    update.joined_book_item_ids = vec![7];
    update.joined_book_word_counts = vec![25];
    progress_snapshot_controller::update(&db, &hub, &update).unwrap();

    record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2026-12-01T10:00:00+00:00"), 130),
    )
    .unwrap();
    let joined = row_of(&db, "2026-12-01T00:00:00+00:00");
    assert_eq!(joined.total_word_count, 130, "the record was written");
    assert_eq!(
        (
            joined.joined_states.clone(),
            joined.joined_word_counts.clone(),
            joined.joined_book_parts.clone(),
            joined.joined_book_item_ids.clone(),
            joined.joined_book_word_counts.clone(),
        ),
        (
            update.joined_states.clone(),
            update.joined_word_counts.clone(),
            update.joined_book_parts.clone(),
            update.joined_book_item_ids.clone(),
            update.joined_book_word_counts.clone(),
        ),
        "the day's parts carried over"
    );

    record_progress_snapshot(
        &db,
        &hub,
        &rec(work_id, day("2026-12-02T09:00:00+00:00"), 150),
    )
    .unwrap();
    let next = row_of(&db, "2026-12-02T00:00:00+00:00");
    assert!(next.joined_states.is_empty(), "another day's row has none");
    assert_eq!(
        row_of(&db, "2026-12-01T00:00:00+00:00").joined_states,
        update.joined_states,
        "the joined day keeps them"
    );
}
