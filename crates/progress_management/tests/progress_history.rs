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
    let on = day(row.day);
    plant_on(p, on, row);
}

/// [`plant`], the row filed under `on` rather than under a day of November.
fn plant_on(p: &Project, on: DateTime<Utc>, row: Row) {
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
            day: on,
            total_word_count: row.total,
            total_char_count: Some(row.total * 5),
            book_item_ids: row.books.iter().map(|(id, _)| *id).collect(),
            book_word_counts: row.books.iter().map(|(_, c)| *c).collect(),
            counting_rule: row.rule,
            baseline_word_count: row.baseline,
            baseline_book_word_counts: row.book_baselines,
            ..Default::default()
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

// ── One horizon for the whole history ───────────────────────────────────────────────

/// Today at midnight UTC, read once by each test: a test that ran across midnight
/// would otherwise file and read its rows on two different days.
fn midnight_today() -> DateTime<Utc> {
    Utc::now()
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc()
}

/// The day `n` days from `today`.
fn plus(today: DateTime<Utc>, n: i64) -> DateTime<Utc> {
    today + TimeDelta::days(n)
}

/// A row holding the totals and the Books given, each with its count and baseline.
fn row_of(total: i64, baseline: Option<i64>, books: &[(u64, i64, i64)], at: DateTime<Utc>) -> Row {
    Row {
        day: 0,
        at,
        rule: RULE,
        total,
        baseline,
        books: books.iter().map(|(id, c, _)| (*id, *c)).collect(),
        book_baselines: books.iter().map(|(_, _, b)| *b).collect(),
    }
}

fn record(p: &Project, on: DateTime<Utc>, total: i64, books: &[(u64, i64)]) {
    record_progress_snapshot(
        &p.db,
        &p.hub,
        &RecordProgressSnapshotDto {
            work_id: p.work_id,
            day: on,
            total_word_count: total,
            total_char_count: total * 5,
            book_item_ids: books.iter().map(|(id, _)| *id).collect(),
            book_word_counts: books.iter().map(|(_, c)| *c).collect(),
        },
    )
    .expect("record");
}

/// Days from today with what each shows, and the count taken last with its day from
/// today.
type Around = (Vec<(i64, i64)>, Option<(i64, i64)>);

/// What `s` shows from `first` to `last` days from today: (days from today, words),
/// and its count taken last with its day from today.
fn read_around(
    p: &Project,
    today: DateTime<Utc>,
    s: ProgressSeries,
    book: u64,
    first: i64,
    last: i64,
) -> Around {
    let h = read(p, s, book, plus(today, first), plus(today, last));
    let from_today = |d: &DateTime<Utc>| (*d - today).num_days();
    (
        h.days
            .iter()
            .map(from_today)
            .zip(h.day_words.iter().copied())
            .collect(),
        h.count_taken_last
            .zip(h.day_taken_last.as_ref().map(from_today)),
    )
}

/// A Book row filed yesterday and stamped ten days past a century from now, and a row
/// without that Book filed thirty days ahead: the history's latest day reaches past the
/// Book's own, so the Book row is inside the history's horizon and outside one anchored
/// on the Book's days alone. Every record of today is stamped after it, as the
/// recorder stamps every record after the rows inside the history's horizon; the
/// Book's figures are read by that same horizon. Before, the Book was read by its own
/// days: no count taken last, and the 80 words typed into it today showed as none.
#[test]
fn a_book_is_read_by_the_horizon_of_the_whole_history() {
    let p = new_project();
    let today = midnight_today();
    let now = Utc::now();
    plant_on(
        &p,
        plus(today, -1),
        row_of(
            100,
            Some(100),
            &[(BOOK, 100, 100)],
            now + progress_management::figures::BEYOND_ANY_CLOCK + TimeDelta::days(10),
        ),
    );
    plant_on(
        &p,
        plus(today, 30),
        row_of(100, Some(100), &[], now - TimeDelta::hours(1)),
    );
    record(&p, plus(today, 0), 150, &[(BOOK, 150)]);
    record(&p, plus(today, 0), 180, &[(BOOK, 180)]);

    let (book, book_last) = read_around(&p, today, ProgressSeries::Book, BOOK, -1, 0);
    assert_eq!(book, vec![(-1, 0), (0, 80)]);
    assert_eq!(book_last, Some((180, 0)));
    let (totals, totals_last) = read_around(&p, today, ProgressSeries::Total, 0, -1, 30);
    assert_eq!(totals, vec![(-1, 0), (0, 80), (30, 0)]);
    assert_eq!(totals_last, Some((180, 0)));
}

/// Every series of `p`'s history takes the same count as taken last by the horizon of
/// the whole history as by the horizon of its own rows' days: in a history with no
/// row stamped near a century ahead the two anchors read alike.
fn both_anchors_agree(p: &Project) {
    use progress_management::figures::{DayCount, taken_last};
    let rows = progress_snapshot_controller::get_all(&p.db).unwrap();
    let now = Utc::now();
    let series = |row: &direct_access::ProgressSnapshotDto, s: Option<u64>| match s {
        None => Some((row.total_word_count, row.baseline_word_count)),
        Some(book) => {
            let n = row.book_item_ids.iter().position(|b| *b == book)?;
            Some((
                row.book_word_counts[n],
                row.baseline_book_word_counts.get(n).copied(),
            ))
        }
    };
    for s in [None, Some(BOOK), Some(OTHER_BOOK)] {
        let entries: Vec<(DayCount, DateTime<Utc>, u64)> = rows
            .iter()
            .filter_map(|row| {
                let (words, baseline) = series(row, s)?;
                let date = row.day.date_naive();
                Some((
                    DayCount {
                        date,
                        words,
                        baseline,
                    },
                    row.updated_at,
                    row.id,
                ))
            })
            .collect();
        let own_days: Vec<(NaiveDate, DateTime<Utc>)> =
            entries.iter().map(|(d, at, _)| (d.date, *at)).collect();
        let all_days: Vec<(NaiveDate, DateTime<Utc>)> = rows
            .iter()
            .map(|r| (r.day.date_naive(), r.updated_at))
            .collect();
        assert_eq!(
            taken_last(entries.clone(), own_days, now).map(|(_, _, id)| id),
            taken_last(entries, all_days, now).map(|(_, _, id)| id),
            "{s:?}"
        );
    }
}

fn ago(hours: i64) -> DateTime<Utc> {
    Utc::now() - TimeDelta::hours(hours)
}

/// A Book that appears in the history later than the totals, with a row of the totals
/// filed two days ahead: unchanged.
#[test]
fn a_book_added_later_reads_as_before() {
    let p = new_project();
    let today = midnight_today();
    plant_on(&p, plus(today, -5), row_of(100, Some(90), &[], ago(120)));
    plant_on(
        &p,
        plus(today, -3),
        row_of(150, Some(100), &[(BOOK, 20, 0)], ago(72)),
    );
    plant_on(
        &p,
        plus(today, -1),
        row_of(200, Some(150), &[(BOOK, 50, 20)], ago(24)),
    );
    plant_on(&p, plus(today, 2), row_of(210, Some(200), &[], ago(1)));
    both_anchors_agree(&p);
    let (book, last) = read_around(&p, today, ProgressSeries::Book, BOOK, -10, 10);
    assert_eq!(book, vec![(-3, 20), (-1, 30)]);
    assert_eq!(last, Some((50, -1)));
    let (totals, last) = read_around(&p, today, ProgressSeries::Total, 0, -10, 10);
    assert_eq!(totals, vec![(-5, 10), (-3, 50), (-1, 50), (2, 10)]);
    assert_eq!(last, Some((210, 2)));
}

/// A Book with no row for two months while the totals go on, one filed ahead:
/// unchanged.
#[test]
fn a_book_without_rows_for_a_long_time_reads_as_before() {
    let p = new_project();
    let today = midnight_today();
    plant_on(
        &p,
        plus(today, -60),
        row_of(500, Some(400), &[(BOOK, 300, 250)], ago(1440)),
    );
    plant_on(
        &p,
        plus(today, -59),
        row_of(520, Some(500), &[(BOOK, 320, 300)], ago(1416)),
    );
    plant_on(&p, plus(today, -1), row_of(900, Some(880), &[], ago(24)));
    plant_on(&p, plus(today, 3), row_of(950, Some(900), &[], ago(1)));
    both_anchors_agree(&p);
    let (book, last) = read_around(&p, today, ProgressSeries::Book, BOOK, -70, 10);
    assert_eq!(book, vec![(-60, 50), (-59, 20)]);
    assert_eq!(last, Some((320, -59)));
    let (totals, last) = read_around(&p, today, ProgressSeries::Total, 0, -70, 10);
    assert_eq!(totals, vec![(-60, 100), (-59, 20), (-1, 20), (3, 50)]);
    assert_eq!(last, Some((950, 3)));
}

/// Two Books whose last days differ, one removed ten days ago, the other going on
/// to a day ahead, and the totals to a later one: unchanged.
#[test]
fn books_removed_or_ending_on_other_days_read_as_before() {
    let p = new_project();
    let today = midnight_today();
    plant_on(
        &p,
        plus(today, -12),
        row_of(
            300,
            Some(250),
            &[(BOOK, 100, 80), (OTHER_BOOK, 200, 170)],
            ago(288),
        ),
    );
    plant_on(
        &p,
        plus(today, -10),
        row_of(
            360,
            Some(300),
            &[(BOOK, 130, 100), (OTHER_BOOK, 230, 200)],
            ago(240),
        ),
    );
    plant_on(
        &p,
        plus(today, 1),
        row_of(400, Some(360), &[(OTHER_BOOK, 270, 230)], ago(2)),
    );
    plant_on(&p, plus(today, 4), row_of(420, Some(400), &[], ago(1)));
    both_anchors_agree(&p);
    let (book, last) = read_around(&p, today, ProgressSeries::Book, BOOK, -20, 10);
    assert_eq!(book, vec![(-12, 20), (-10, 30)]);
    assert_eq!(last, Some((130, -10)));
    let (other, last) = read_around(&p, today, ProgressSeries::Book, OTHER_BOOK, -20, 10);
    assert_eq!(other, vec![(-12, 30), (-10, 30), (1, 40)]);
    assert_eq!(last, Some((270, 1)));
    let (_, last) = read_around(&p, today, ProgressSeries::Total, 0, -20, 10);
    assert_eq!(last, Some((420, 4)));
}

/// Back after thirty days away, with a row of the totals filed ahead in between:
/// today's record of the Book goes on from its count of thirty-one days ago, as before.
#[test]
fn a_record_after_thirty_days_away_reads_as_before() {
    let p = new_project();
    let today = midnight_today();
    plant_on(
        &p,
        plus(today, -31),
        row_of(300, Some(300), &[(BOOK, 300, 300)], ago(744)),
    );
    plant_on(&p, plus(today, 2), row_of(300, Some(300), &[], ago(2)));
    record(&p, plus(today, 0), 380, &[(BOOK, 380)]);
    both_anchors_agree(&p);
    let (book, last) = read_around(&p, today, ProgressSeries::Book, BOOK, -40, 10);
    assert_eq!(book, vec![(-31, 0), (0, 80)]);
    assert_eq!(last, Some((380, 0)));
    let (totals, last) = read_around(&p, today, ProgressSeries::Total, 0, -40, 10);
    assert_eq!(totals, vec![(-31, 0), (0, 80), (2, 0)]);
    assert_eq!(last, Some((380, 0)));
}

/// A first row, with no baseline, alone: it shows nothing, and is the count taken last.
#[test]
fn a_first_day_row_reads_as_before() {
    let p = new_project();
    let today = midnight_today();
    plant_on(
        &p,
        plus(today, 0),
        Row {
            day: 0,
            at: ago(1),
            rule: RULE,
            total: 100,
            baseline: None,
            books: vec![(BOOK, 100)],
            book_baselines: Vec::new(),
        },
    );
    both_anchors_agree(&p);
    let (book, last) = read_around(&p, today, ProgressSeries::Book, BOOK, -1, 1);
    assert_eq!(book, vec![(0, 0)]);
    assert_eq!(last, Some((100, 0)));
}

/// Reading the history writes nothing: a project holding the history of
/// `a_book_is_read_by_the_horizon_of_the_whole_history` is opened, every series read
/// and the opening record asked for, and its rows and the state its file holds once
/// saved again are as they were.
#[test]
fn reading_the_history_rewrites_nothing() {
    use common::long_operation::LongOperationManager;
    use work_management::{LoadWorkDto, SaveWorkDto};
    let p = new_project();
    let today = midnight_today();
    let now = Utc::now();
    plant_on(
        &p,
        plus(today, -1),
        row_of(
            100,
            Some(100),
            &[(BOOK, 100, 100)],
            now + progress_management::figures::BEYOND_ANY_CLOCK + TimeDelta::days(10),
        ),
    );
    plant_on(
        &p,
        plus(today, 30),
        row_of(100, Some(100), &[], now - TimeDelta::hours(1)),
    );
    record(&p, plus(today, 0), 180, &[(BOOK, 180)]);

    let save = |db: &DbContext, hub: &Arc<EventHub>, work_id: u64| {
        let mut mgr = LongOperationManager::new();
        let id = work_management_controller::save_work(
            db,
            hub,
            &mut mgr,
            &SaveWorkDto {
                media_root: String::new(),
                work_id,
                file_name: String::new(),
                replace: String::new(),
                without_history: false,
            },
        )
        .unwrap();
        assert!(mgr.wait_for_operation(&id, Some(std::time::Duration::from_secs(120))));
        work_management_controller::get_save_work_result(&mgr, &id)
            .unwrap()
            .unwrap()
            .output_path
    };
    let path = save(&p.db, &p.hub, p.work_id);

    let db = DbContext::new().unwrap();
    let hub = Arc::new(EventHub::new());
    work_management_controller::load_work(
        &db,
        &hub,
        &LoadWorkDto {
            file_name: path.clone(),
            media_root: String::new(),
        },
    )
    .unwrap();
    let opened = Project {
        work_id: work_controller::get_all(&db).unwrap().pop().unwrap().id,
        db,
        hub,
        _dir: tempfile::tempdir().unwrap(),
    };
    let rows_before = progress_snapshot_controller::get_all(&opened.db).unwrap();
    save(&opened.db, &opened.hub, opened.work_id);
    let state = |path: &str| {
        skrib_format::lineage::state_fingerprint(&skrib_format::read_bundle(path).unwrap())
    };
    let state_before = state(&path);

    for (s, book) in [
        (ProgressSeries::Total, 0),
        (ProgressSeries::Book, BOOK),
        (ProgressSeries::Book, OTHER_BOOK),
    ] {
        read(&opened, s, book, plus(today, -40), plus(today, 40));
    }
    let opening = progress_management::progress_management_controller::record_opening_snapshot(
        &opened.db,
        &opened.hub,
        &progress_management::RecordOpeningSnapshotDto {
            work_id: opened.work_id,
            day: plus(today, 0),
        },
    )
    .unwrap();
    assert!(!opening.written);

    let rows_after = progress_snapshot_controller::get_all(&opened.db).unwrap();
    assert_eq!(rows_after.len(), rows_before.len());
    assert_eq!(rows_after, rows_before);
    save(&opened.db, &opened.hub, opened.work_id);
    assert_eq!(state(&path), state_before);
}

/// Every day of the history past, so its horizon is anchored on now: a row stamped at
/// that bound, then the same record of the next day twice. The record is stamped a
/// step after the row, which stays, and the second record, made at once, finds the
/// first one the count taken last and writes nothing. Before, the record was past the
/// bound until the clock moved a millisecond on, and the same record, made within it,
/// wrote again. The same with the record of the row's own day, which replaces it.
#[test]
fn the_same_record_at_the_bound_of_the_horizon_writes_nothing_again() {
    let today = midnight_today();
    for recorded in (0..40).map(|n| if n % 2 == 0 { -39 } else { -40 }) {
        let p = new_project();
        plant_on(
            &p,
            plus(today, -40),
            row_of(
                100,
                Some(100),
                &[],
                Utc::now() + progress_management::figures::BEYOND_ANY_CLOCK,
            ),
        );
        let again = || {
            record_progress_snapshot(
                &p.db,
                &p.hub,
                &RecordProgressSnapshotDto {
                    work_id: p.work_id,
                    day: plus(today, recorded),
                    total_word_count: 100,
                    total_char_count: 500,
                    book_item_ids: vec![],
                    book_word_counts: vec![],
                },
            )
            .unwrap()
            .written
        };
        again();
        assert!(!again(), "the same record of day {recorded} wrote again");
    }
}
