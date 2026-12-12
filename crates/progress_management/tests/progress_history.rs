// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! End-to-end: `get_progress_history` answers, for the totals or one Book and a range of
//! days, what the window shows of each day recorded, and the count taken last, on a real
//! store.

use std::sync::Arc;

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use common::database::db_context::DbContext;
use common::event::EventHub;
use direct_access::progress_snapshot::dtos::CreateProgressSnapshotDto;
use direct_access::progress_snapshot::progress_snapshot_controller;
use direct_access::work::work_controller;
use progress_management::progress_management_controller::{
    get_progress_history, record_progress_snapshot,
};
use progress_management::{
    GetProgressHistoryDto, ProgressHistoryDto, ProgressSeries, RecordProgressSnapshotDto,
};
use skribisto_model::counting::RULE;
use work_management::work_management_controller;
use work_management::{NewWorkDto, NewWorkTemplate};

const BOOK: u64 = 7_001;
const OTHER_BOOK: u64 = 7_002;

struct Project {
    db: DbContext,
    hub: Arc<EventHub>,
    work_id: u64,
    _dir: tempfile::TempDir,
}

/// A fresh project, which creates the WorkInfo the snapshots hang off.
fn new_project() -> Project {
    let dir = tempfile::tempdir().unwrap();
    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    work_management_controller::new_work(
        &db,
        &hub,
        &NewWorkDto {
            goal_unit: Default::default(),
            file_name: dir.path().join("Novel.skrib").to_str().unwrap().to_string(),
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
    let work_id = work_controller::get_all(&db).unwrap().pop().unwrap().id;
    Project {
        db,
        hub,
        work_id,
        _dir: dir,
    }
}

/// Day `n` of November 2026, at midnight UTC.
fn day(n: u32) -> DateTime<Utc> {
    date(n).and_hms_opt(0, 0, 0).unwrap().and_utc()
}

fn date(n: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, n).unwrap()
}

/// An instant `minutes` after a fixed one, well before now.
fn at(minutes: i64) -> DateTime<Utc> {
    day(1) + TimeDelta::minutes(minutes)
}

/// A row as stored, planted with the instant it was written at, its rule, and the
/// baselines it carries (`None`: a row recorded before every row carried one).
struct Row {
    day: u32,
    at: DateTime<Utc>,
    rule: i64,
    total: i64,
    baseline: Option<i64>,
    books: Vec<(u64, i64)>,
    book_baselines: Vec<i64>,
}

impl Row {
    fn total(day: u32, at: DateTime<Utc>, total: i64, baseline: Option<i64>) -> Row {
        Row {
            day,
            at,
            rule: RULE,
            total,
            baseline,
            books: Vec::new(),
            book_baselines: Vec::new(),
        }
    }
}

fn plant(p: &Project, row: Row) {
    let work_info = direct_access::work_info::work_info_controller::get_all(&p.db)
        .unwrap()
        .pop()
        .unwrap()
        .id;
    progress_snapshot_controller::create(
        &p.db,
        &p.hub,
        &CreateProgressSnapshotDto {
            created_at: row.at,
            updated_at: row.at,
            day: day(row.day),
            total_word_count: row.total,
            total_char_count: Some(row.total * 5),
            book_item_ids: row.books.iter().map(|(id, _)| *id).collect(),
            book_word_counts: row.books.iter().map(|(_, c)| *c).collect(),
            counting_rule: row.rule,
            baseline_word_count: row.baseline,
            baseline_book_word_counts: row.book_baselines,
        },
        work_info,
        -1,
    )
    .unwrap();
}

fn read(
    p: &Project,
    series: ProgressSeries,
    book: u64,
    first: DateTime<Utc>,
    last: DateTime<Utc>,
) -> ProgressHistoryDto {
    get_progress_history(
        &p.db,
        &p.hub,
        &GetProgressHistoryDto {
            work_id: p.work_id,
            series,
            book_item_id: book,
            first_day: first,
            last_day: last,
        },
    )
    .expect("get_progress_history")
}

fn totals(p: &Project, first: u32, last: u32) -> ProgressHistoryDto {
    read(p, ProgressSeries::Total, 0, day(first), day(last))
}

/// Each day answered, with what it shows: (day of the month, words).
fn figures(h: &ProgressHistoryDto) -> Vec<(u32, i64)> {
    use chrono::Datelike;
    h.days
        .iter()
        .zip(&h.day_words)
        .map(|(d, w)| (d.day(), *w))
        .collect()
}

/// Every list of an answer runs the length of its days.
fn assert_parallel(h: &ProgressHistoryDto) {
    let n = h.days.len();
    assert_eq!(h.day_words.len(), n);
    assert_eq!(h.day_counts.len(), n);
    assert_eq!(h.day_counting_rules.len(), n);
}

/// One row a day, each with its baseline: each day shows its count less its baseline,
/// and the count taken last is the last day's.
#[test]
fn one_row_a_day_shows_its_count_less_its_baseline() {
    let p = new_project();
    plant(&p, Row::total(1, at(1), 1_000, Some(900)));
    plant(&p, Row::total(2, at(2), 1_250, Some(1_000)));
    plant(&p, Row::total(3, at(3), 1_300, Some(1_250)));

    let h = totals(&p, 1, 30);
    assert_parallel(&h);
    assert_eq!(figures(&h), vec![(1, 100), (2, 250), (3, 50)]);
    assert_eq!(h.day_counts, vec![1_000, 1_250, 1_300]);
    assert_eq!(h.day_counting_rules, vec![RULE; 3]);
    assert_eq!(h.days, vec![day(1), day(2), day(3)]);
    assert_eq!(h.count_taken_last, Some(1_300));
    assert_eq!(h.day_taken_last, Some(day(3)));
}

/// A day held by several rows is read from the one written last, whatever its count
/// and whatever order the rows were stored in: never the difference between them.
#[test]
fn a_day_of_several_rows_is_read_from_the_one_written_last() {
    for later_first in [false, true] {
        let p = new_project();
        plant(&p, Row::total(1, at(1), 1_000, Some(1_000)));
        let early = Row::total(2, at(5), 1_400, Some(1_000));
        let late = Row::total(2, at(9), 1_100, Some(1_000));
        if later_first {
            plant(&p, late);
            plant(&p, early);
        } else {
            plant(&p, early);
            plant(&p, late);
        }
        let h = totals(&p, 1, 30);
        assert_parallel(&h);
        assert_eq!(figures(&h), vec![(1, 0), (2, 100)]);
        assert_eq!(h.day_counts, vec![1_000, 1_100]);
        assert_eq!(h.count_taken_last, Some(1_100));
    }
}

/// A row with no baseline is measured from the count of the day recorded before it,
/// even when that day is outside the range asked; a first such row has nothing to be
/// measured from: it shows 0.
#[test]
fn a_row_with_no_baseline_is_measured_from_the_day_before_it() {
    let p = new_project();
    plant(&p, Row::total(1, at(1), 800, None));
    plant(&p, Row::total(3, at(2), 1_000, None));
    plant(&p, Row::total(4, at(3), 1_150, None));

    let h = totals(&p, 1, 30);
    assert_parallel(&h);
    assert_eq!(figures(&h), vec![(1, 0), (3, 200), (4, 150)]);

    let tail = totals(&p, 3, 4);
    assert_eq!(
        figures(&tail),
        vec![(3, 200), (4, 150)],
        "the day before the range still measures the range's first day"
    );
}

/// A change of counting rule: the day counted first by the new rule shows what it
/// gained from its baseline, not the step between the two rules, and each day says the
/// rule its row was counted by, so that a caller can say where the counting changed.
#[test]
fn a_change_of_rule_shows_no_step_and_each_day_says_its_rule() {
    let p = new_project();
    plant(
        &p,
        Row {
            rule: 0,
            ..Row::total(1, at(1), 900, None)
        },
    );
    plant(
        &p,
        Row {
            rule: 0,
            ..Row::total(2, at(2), 1_000, None)
        },
    );
    // Counted again by today's rule: 1_290 at the opening, 1_300 by the evening.
    plant(&p, Row::total(3, at(3), 1_300, Some(1_290)));
    plant(&p, Row::total(4, at(4), 1_340, Some(1_300)));

    let h = totals(&p, 1, 30);
    assert_parallel(&h);
    assert_eq!(figures(&h), vec![(1, 0), (2, 100), (3, 10), (4, 40)]);
    assert_eq!(h.day_counting_rules, vec![0, 0, RULE, RULE]);
}

/// A day whose count fell below its baseline (a cut) shows 0.
#[test]
fn a_count_below_its_baseline_shows_nothing_written() {
    let p = new_project();
    plant(&p, Row::total(1, at(1), 1_000, Some(900)));
    plant(&p, Row::total(2, at(2), 700, Some(1_000)));

    let h = totals(&p, 1, 30);
    assert_eq!(figures(&h), vec![(1, 100), (2, 0)]);
    assert_eq!(h.day_counts, vec![1_000, 700]);
    assert_eq!(h.count_taken_last, Some(700));
}

/// A clock set back: a day recorded after a later day is the count taken last, and
/// every day keeps what the recorder filed it with. The later day is still answered,
/// with the older count its row holds; the line of counts, as the window draws it, is
/// the days up to the day of the count taken last.
#[test]
fn after_a_clock_set_back_the_count_taken_last_is_the_row_written_last() {
    let p = new_project();
    let record = |d: u32, words: i64| {
        record_progress_snapshot(
            &p.db,
            &p.hub,
            &RecordProgressSnapshotDto {
                work_id: p.work_id,
                day: day(d) + TimeDelta::hours(20),
                total_word_count: words,
                total_char_count: words * 5,
                book_item_ids: vec![],
                book_word_counts: vec![],
            },
        )
        .unwrap();
    };
    record(4, 1_000);
    record(5, 1_200);
    // The calendar went back a day, and the writer goes on writing.
    record(4, 1_500);

    let h = totals(&p, 1, 30);
    assert_parallel(&h);
    assert_eq!(h.count_taken_last, Some(1_500));
    assert_eq!(h.day_taken_last, Some(day(4)));
    assert_eq!(h.day_counts, vec![1_500, 1_200]);
    let line: Vec<i64> = h
        .days
        .iter()
        .zip(&h.day_counts)
        .filter(|(d, _)| h.day_taken_last.is_none_or(|last| **d <= last))
        .map(|(_, c)| *c)
        .collect();
    assert_eq!(line, vec![1_500], "the line ends on the current count");
    // Day 5 keeps its 200; day 4 adds the 300 typed since the count taken last.
    assert_eq!(figures(&h), vec![(4, 300), (5, 200)]);
    assert_eq!(
        h.day_words.iter().sum::<i64>(),
        500,
        "every word typed since the first record shows once"
    );
}

/// A Book is read from its own counts and baselines, the totals from theirs; a Book no
/// row holds has no day and no count taken last.
#[test]
fn a_book_is_read_apart_from_the_totals() {
    let p = new_project();
    plant(
        &p,
        Row {
            books: vec![(BOOK, 600), (OTHER_BOOK, 400)],
            book_baselines: vec![500, 400],
            ..Row::total(1, at(1), 1_000, Some(900))
        },
    );
    plant(
        &p,
        Row {
            books: vec![(BOOK, 600), (OTHER_BOOK, 700)],
            book_baselines: vec![600, 400],
            ..Row::total(2, at(2), 1_300, Some(1_000))
        },
    );
    // A row recorded before rows carried baselines, holding the Book with none.
    plant(
        &p,
        Row {
            books: vec![(BOOK, 650)],
            ..Row::total(3, at(3), 650, None)
        },
    );

    let book = read(&p, ProgressSeries::Book, BOOK, day(1), day(30));
    assert_parallel(&book);
    assert_eq!(figures(&book), vec![(1, 100), (2, 0), (3, 50)]);
    assert_eq!(book.day_counts, vec![600, 600, 650]);
    assert_eq!(book.count_taken_last, Some(650));

    let other = read(&p, ProgressSeries::Book, OTHER_BOOK, day(1), day(30));
    assert_eq!(figures(&other), vec![(1, 0), (2, 300)]);
    assert_eq!(other.count_taken_last, Some(700));
    assert_eq!(other.day_taken_last, Some(day(2)));

    let all = totals(&p, 1, 30);
    assert_eq!(figures(&all), vec![(1, 100), (2, 300), (3, 0)]);

    let none = read(&p, ProgressSeries::Book, 9_999, day(1), day(30));
    assert_eq!(none, ProgressHistoryDto::default());
}

/// The range includes both its days; a day outside it is not answered, and the count
/// taken last is the whole history's. An instant that is not a midnight is taken for its
/// UTC date.
#[test]
fn both_days_of_the_range_are_included() {
    let p = new_project();
    for d in 1..=5 {
        plant(&p, Row::total(d, at(d.into()), 100 * i64::from(d), Some(0)));
    }
    let h = read(
        &p,
        ProgressSeries::Total,
        0,
        day(2) + TimeDelta::hours(23) + TimeDelta::minutes(59),
        day(4),
    );
    assert_parallel(&h);
    assert_eq!(figures(&h), vec![(2, 200), (3, 300), (4, 400)]);
    assert_eq!(h.count_taken_last, Some(500));
    assert_eq!(h.day_taken_last, Some(day(5)));

    let one = totals(&p, 3, 3);
    assert_eq!(figures(&one), vec![(3, 300)]);
}

/// A range with no day recorded in it, or whose first day comes after its last, answers
/// no day, and still the count taken last; a range of any length answers only the days
/// recorded. An empty history answers nothing at all.
#[test]
fn an_empty_or_reversed_range_answers_no_day() {
    let p = new_project();
    assert_eq!(totals(&p, 1, 30), ProgressHistoryDto::default());

    plant(&p, Row::total(3, at(1), 1_000, Some(900)));
    plant(&p, Row::total(5, at(2), 1_100, Some(1_000)));

    for h in [totals(&p, 10, 20), totals(&p, 4, 4), totals(&p, 5, 3)] {
        assert!(h.days.is_empty());
        assert_parallel(&h);
        assert_eq!(h.count_taken_last, Some(1_100));
    }

    let everything = read(
        &p,
        ProgressSeries::Total,
        0,
        DateTime::<Utc>::MIN_UTC,
        DateTime::<Utc>::MAX_UTC,
    );
    assert_eq!(figures(&everything), vec![(3, 100), (5, 100)]);
}

/// Two rows of one day equal in the order rows are taken as written, by different
/// rules: the day reads the row of the larger rule, and so does the count taken last,
/// whatever order they were stored in.
#[test]
fn a_full_tie_between_two_rules_never_rests_on_the_storage_order() {
    for newer_first in [false, true] {
        let p = new_project();
        let older = Row {
            rule: 0,
            ..Row::total(2, at(5), 1_000, Some(900))
        };
        let newer = Row::total(2, at(5), 1_000, Some(900));
        if newer_first {
            plant(&p, newer);
            plant(&p, older);
        } else {
            plant(&p, older);
            plant(&p, newer);
        }
        let h = totals(&p, 1, 30);
        assert_eq!(h.day_counting_rules, vec![RULE]);
    }
}

/// A Work that is not open is an error, not an empty history.
#[test]
fn a_work_that_is_not_open_is_refused() {
    let p = new_project();
    let error = get_progress_history(
        &p.db,
        &p.hub,
        &GetProgressHistoryDto {
            work_id: p.work_id + 1_000,
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(error.to_string().contains("is not open"), "{error}");
}

/// A day is a calendar day carried as midnight UTC, and an instant given for one is
/// taken for its UTC date. The trap: a caller at UTC+9 that asks for its 3 November as
/// the local instants it spans (2026-11-02T15:00Z to 2026-11-03T14:59:59Z) gets 2 and 3
/// November; asked as the date it means, at midnight UTC, it gets 3 November alone. Each
/// day comes back at midnight UTC, the date to show as it is.
#[test]
fn a_day_is_a_calendar_day_at_midnight_utc_and_a_local_instant_is_another_day() {
    let p = new_project();
    plant(&p, Row::total(2, at(1), 1_000, Some(900)));
    plant(&p, Row::total(3, at(2), 1_100, Some(1_000)));

    let local = read(
        &p,
        ProgressSeries::Total,
        0,
        day(2) + TimeDelta::hours(15),
        day(3) + TimeDelta::hours(14) + TimeDelta::minutes(59),
    );
    assert_eq!(figures(&local), vec![(2, 100), (3, 100)], "two days");

    let meant = totals(&p, 3, 3);
    assert_eq!(meant.days, vec![day(3)]);
    assert_eq!(figures(&meant), vec![(3, 100)]);
}

/// A Book left out of a day's row has no entry that day, neither 0 nor carried; a row
/// with no baseline after the gap is measured from the last day that held the Book.
#[test]
fn a_book_absent_from_a_day_has_no_entry_and_the_next_is_measured_across_the_gap() {
    let p = new_project();
    plant(
        &p,
        Row {
            books: vec![(BOOK, 500)],
            book_baselines: vec![400],
            ..Row::total(1, at(1), 500, Some(400))
        },
    );
    plant(
        &p,
        Row {
            books: vec![(OTHER_BOOK, 300)],
            book_baselines: vec![300],
            ..Row::total(2, at(2), 300, Some(300))
        },
    );
    plant(
        &p,
        Row {
            books: vec![(BOOK, 650)],
            ..Row::total(3, at(3), 650, None)
        },
    );

    let book = read(&p, ProgressSeries::Book, BOOK, day(1), day(30));
    assert_parallel(&book);
    assert_eq!(figures(&book), vec![(1, 100), (3, 150)]);
    assert_eq!(book.day_counts, vec![500, 650]);
    assert_eq!(book.day_taken_last, Some(day(3)));
}

/// A first day whose baseline equals its count shows 0, and is answered: the day was
/// recorded.
#[test]
fn a_first_day_with_nothing_written_is_answered_with_nothing() {
    let p = new_project();
    plant(&p, Row::total(1, at(1), 1_000, Some(1_000)));
    plant(&p, Row::total(2, at(2), 1_040, Some(1_000)));

    let h = totals(&p, 1, 30);
    assert_eq!(figures(&h), vec![(1, 0), (2, 40)]);
    assert_eq!(h.day_counts, vec![1_000, 1_040]);
}

/// A row stamped beyond any clock (`figures::BEYOND_ANY_CLOCK` past the latest day) is
/// still read for its own day, and is never the count taken last: the row written last
/// before it is.
#[test]
fn a_row_beyond_any_clock_shows_its_day_and_is_never_the_count_taken_last() {
    let p = new_project();
    plant(&p, Row::total(1, at(1), 1_000, Some(900)));
    plant(
        &p,
        Row::total(
            2,
            Utc::now() + progress_management::figures::BEYOND_ANY_CLOCK * 2,
            1_500,
            Some(1_000),
        ),
    );
    plant(&p, Row::total(3, at(3), 1_200, Some(1_000)));

    let h = totals(&p, 1, 30);
    assert_eq!(figures(&h), vec![(1, 100), (2, 500), (3, 200)]);
    assert_eq!(h.count_taken_last, Some(1_200));
    assert_eq!(h.day_taken_last, Some(day(3)));
}
