// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The rule a record keeps the progress history to, held by what it does to the
//! history rather than by how it computes it.
//!
//! # What is held
//!
//! A. A history this recorder writes alone, from none: records of any day from three
//!    before today to three after it, in any order, typing and deleting, Books coming,
//!    going and coming back, the clock set back and moved on. Each record is followed
//!    by an account kept from the records alone, in the order they were made, never
//!    from the rows' instants or baselines: each day holds a net figure per series, and
//!    a record of day D at count c, for a series whose previous count (the last record
//!    holding it whose day still has that record's row) was p:
//!    - when that previous count is D's own, D's net figure moves by c − p;
//!    - otherwise D's net figure becomes what D showed (nothing when D's row does not
//!      hold the series) plus c − p;
//!    - with no previous count, D's net figure becomes what D showed.
//!
//!    Nothing else moves. Every day of every series shows its net figure, never less
//!    than nothing, after every operation. So, with typing only and the same Books
//!    throughout, the figures of a series add up to exactly the words typed into it
//!    since its first record: no word lost, none shown twice.
//! B. Any history, drawn with rows of either rule, with or without baselines, several
//!    rows on one day, rows written at one instant, ahead of now, a century ahead, at
//!    the edge of the horizon (a century and up to five days ahead, the bound itself
//!    included: past the horizon
//!    of a series whose latest day is today, inside the one of a history holding a later
//!    day, drawn with rows filed up to four days after the real today), at the last
//!    instant a project file can hold: a record deletes exactly its day's rows,
//!    changes no other row but by giving it baselines, and changes no other day's
//!    figure, for any series; a pinned Book list runs the length of its Book list.
//! C. The same record again writes nothing.
//! D. The record made as a project opens is due exactly when the count taken last of
//!    the totals is by another rule, is filed when due, and is never due again.
//! E. After every operation the window (`progress_management::figures`) reads each day
//!    from the row this file reads it from, takes the same count as taken last, and
//!    shows what this file shows; and the ways of reading which row was written last
//!    agree (`skribisto_model::counting::written_order`).
//! F. A record of a count no larger than the count taken last never raises a figure.
//!    Two records of a day with only typing between them keep its baseline: typing k
//!    words raises the day by k unless the text was below the day's start.
//! G. Saved and opened again through the real save and load, every day of every series
//!    shows what it showed.
//! H. After every operation `get_progress_history` answers, for every series and a Book
//!    no row holds, over the whole history and over a range of days, each day this file
//!    reads, from the row it reads it from, with what this file shows of it, and the
//!    count this file takes as taken last; of rows equal in the order rows are taken as
//!    written, the rule answered is the larger.
//!
//! Not drawn: Book counts that do not run beside their Book list, a Book listed twice
//! on a row, a total that is not the sum of its row's Books, a counting rule other than
//! the older one and today's, a drawn Book baseline list shorter than its Books (the
//! loader drops one). The clock is moved by moving every row's instant the other way,
//! which is the same history read by a clock moved; a row beyond any clock is not
//! moved.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use common::database::db_context::DbContext;
use common::event::EventHub;
use common::long_operation::LongOperationManager;
use direct_access::ProgressSnapshotDto;
use direct_access::progress_snapshot::dtos::CreateProgressSnapshotDto;
use direct_access::progress_snapshot::progress_snapshot_controller;
use direct_access::work::work_controller;
use progress_management::progress_management_controller::{
    get_progress_history, record_opening_snapshot, record_progress_snapshot,
};
use progress_management::{
    GetProgressHistoryDto, ProgressSeries, RecordOpeningSnapshotDto, RecordProgressSnapshotDto,
};
use proptest::prelude::*;
use skribisto_model::counting::{RULE, written_order};
use work_management::work_management_controller;
use work_management::{LoadWorkDto, NewWorkDto, NewWorkTemplate, SaveWorkDto};

const BOOKS: usize = 3;

fn today() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-11-10T00:00:00+00:00")
        .unwrap()
        .with_timezone(&Utc)
}

fn date(offset: i64) -> NaiveDate {
    (today() + TimeDelta::days(offset)).date_naive()
}

/// The last instant a project file can hold.
fn file_end() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("9999-12-31T23:59:59.999999999+00:00")
        .unwrap()
        .with_timezone(&Utc)
}

/// The last instant a row of `rows` can have been written at by a clock that told the
/// time, as of `now`: a century after the later of `now` and the end of the latest day
/// of `rows` that is itself within a century of `now`; and past it, every row stamped
/// within a millisecond after one taken so, as a record is stamped after the rows it
/// takes.
fn beyond_any_clock(rows: &[ProgressSnapshotDto], now: DateTime<Utc>) -> DateTime<Utc> {
    let mut bound = horizon_of(rows, now);
    let mut stamps: Vec<DateTime<Utc>> = rows.iter().map(|r| r.updated_at).collect();
    stamps.sort();
    for at in stamps {
        if at > bound {
            break;
        }
        bound = bound.max(at + TimeDelta::milliseconds(1));
    }
    bound
}

/// A century after the later of `now` and the end of the latest day of `rows` within a
/// century of `now`.
fn horizon_of(rows: &[ProgressSnapshotDto], now: DateTime<Utc>) -> DateTime<Utc> {
    let century = TimeDelta::days(36_525);
    let anchor = rows
        .iter()
        .filter_map(|r| {
            r.day
                .date_naive()
                .succ_opt()?
                .and_hms_opt(0, 0, 0)
                .map(|t| t.and_utc())
        })
        .filter(|end| *end <= now + century)
        .fold(now, DateTime::max);
    anchor + century
}

// ── Reading the history ───────────────────────────────────────────────────────────

/// One series: the totals, or one Book.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum S {
    Total,
    Book(u64),
}

/// What a row holds for one series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct E {
    id: u64,
    day: NaiveDate,
    at: DateTime<Utc>,
    rule: i64,
    count: i64,
    baseline: Option<i64>,
}

fn held(row: &ProgressSnapshotDto, s: S) -> Option<(i64, Option<i64>)> {
    match s {
        S::Total => Some((row.total_word_count, row.baseline_word_count)),
        S::Book(id) => {
            let at = row.book_item_ids.iter().position(|&b| b == id)?;
            Some((
                *row.book_word_counts.get(at)?,
                row.baseline_book_word_counts.get(at).copied(),
            ))
        }
    }
}

fn entries(rows: &[ProgressSnapshotDto], s: S) -> Vec<E> {
    rows.iter()
        .filter_map(|r| {
            let (count, baseline) = held(r, s)?;
            Some(E {
                id: r.id,
                day: r.day.date_naive(),
                at: r.updated_at,
                rule: r.counting_rule,
                count,
                baseline,
            })
        })
        .collect()
}

fn series_of(rows: &[ProgressSnapshotDto]) -> BTreeSet<S> {
    let mut all = BTreeSet::from([S::Total]);
    for r in rows {
        all.extend(r.book_item_ids.iter().map(|&b| S::Book(b)));
    }
    all
}

/// Where a row stands in the order rows are taken as written.
fn key(e: &E) -> ((DateTime<Utc>, i64, Option<i64>), NaiveDate) {
    (written_order(e.at, e.count, e.baseline), e.day)
}

/// Each day's entry, read from the row written last that day.
fn read(rows: &[ProgressSnapshotDto], s: S) -> BTreeMap<NaiveDate, E> {
    let mut days: BTreeMap<NaiveDate, E> = BTreeMap::new();
    for e in entries(rows, s) {
        match days.get(&e.day) {
            Some(held) if key(held) >= key(&e) => {}
            _ => {
                days.insert(e.day, e);
            }
        }
    }
    days
}

/// The count taken last as of `now`.
fn last(rows: &[ProgressSnapshotDto], s: S, now: DateTime<Utc>) -> Option<E> {
    entries(rows, s)
        .into_iter()
        .filter(|e| e.at <= beyond_any_clock(rows, now))
        .max_by_key(key)
}

/// What each day shows as written: its count less its baseline, or less the day
/// before's count with none, never less than nothing; a first day showing nothing is
/// not listed.
fn shows(rows: &[ProgressSnapshotDto], s: S) -> BTreeMap<NaiveDate, i64> {
    let mut out = BTreeMap::new();
    let mut before: Option<i64> = None;
    for (d, e) in read(rows, s) {
        let from = e.baseline.or(before);
        let first = before.is_none();
        before = Some(e.count);
        if let Some(from) = from {
            let words = (e.count - from).max(0);
            if !first || words > 0 {
                out.insert(d, words);
            }
        }
    }
    out
}

fn shown_on(rows: &[ProgressSnapshotDto], s: S, d: NaiveDate) -> i64 {
    shows(rows, s).get(&d).copied().unwrap_or(0)
}

/// The window's reading of `rows` for `s`: each day's entry, what each shows, and the
/// count taken last.
type Day = (NaiveDate, i64, Option<i64>);
fn window(
    rows: &[ProgressSnapshotDto],
    s: S,
    now: DateTime<Utc>,
) -> (Vec<Day>, BTreeMap<NaiveDate, i64>, Option<Day>) {
    use progress_management::figures::{DayCount, days_written, one_per_day, taken_last};
    let counts: Vec<(DayCount, DateTime<Utc>)> = rows
        .iter()
        .filter_map(|r| {
            let (words, baseline) = held(r, s)?;
            let count = DayCount {
                date: r.day.date_naive(),
                words,
                baseline,
            };
            Some((count, r.updated_at))
        })
        .collect();
    // The window's anchor: the days of every row of the history, whatever it holds.
    let last = taken_last(
        counts.iter().map(|(c, at)| (*c, *at, ())),
        rows.iter().map(|r| (r.day.date_naive(), r.updated_at)),
        now,
    )
    .map(|(c, _, ())| (c.date, c.words, c.baseline));
    let history = one_per_day(counts);
    (
        history
            .iter()
            .map(|d| (d.date, d.words, d.baseline))
            .collect(),
        days_written(&history).into_iter().collect(),
        last,
    )
}

/// E: the window reads as this file reads.
fn check_window(rows: &[ProgressSnapshotDto], now: DateTime<Utc>) -> Result<(), TestCaseError> {
    for s in series_of(rows) {
        let (days, figures, taken) = window(rows, s, now);
        let ours: Vec<Day> = read(rows, s)
            .into_values()
            .map(|e| (e.day, e.count, e.baseline))
            .collect();
        prop_assert_eq!(&days, &ours, "{:?}: the window reads other rows", s);
        prop_assert_eq!(
            &figures,
            &shows(rows, s),
            "{:?}: the window shows otherwise",
            s
        );
        prop_assert_eq!(
            taken,
            last(rows, s, now).map(|e| (e.day, e.count, e.baseline)),
            "{:?}: the window takes another count as taken last",
            s
        );
    }
    Ok(())
}

/// The largest rule among the rows of `s` equal to `e` in the order rows are taken as
/// written, on its day.
fn rule_of(rows: &[ProgressSnapshotDto], s: S, e: &E) -> i64 {
    entries(rows, s)
        .iter()
        .filter(|o| key(o) == key(e))
        .map(|o| o.rule)
        .max()
        .unwrap_or(e.rule)
}

/// H: `get_progress_history` answers as this file reads.
fn check_history(p: &Project, now: DateTime<Utc>) -> Result<(), TestCaseError> {
    let rows = p.rows();
    let midnight = |d: NaiveDate| d.and_hms_opt(0, 0, 0).unwrap().and_utc();
    let mut series: Vec<S> = series_of(&rows).into_iter().collect();
    series.push(S::Book(u64::MAX));
    let ranges = [
        (date(-30), date(30)),
        (date(-1), date(2)),
        (date(2), date(-1)),
    ];
    for s in series {
        let (kind, book) = match s {
            S::Total => (ProgressSeries::Total, 0),
            S::Book(id) => (ProgressSeries::Book, id),
        };
        let figures = shows(&rows, s);
        for (first, last_day) in ranges {
            let h = get_progress_history(
                &p.db,
                &p.hub,
                &GetProgressHistoryDto {
                    work_id: p.work_id,
                    series: kind.clone(),
                    book_item_id: book,
                    first_day: midnight(first) + TimeDelta::hours(13),
                    last_day: midnight(last_day) + TimeDelta::hours(2),
                },
            )
            .unwrap();
            let ours: Vec<E> = read(&rows, s)
                .into_values()
                .filter(|e| first <= e.day && e.day <= last_day)
                .collect();
            prop_assert_eq!(
                &h.days,
                &ours.iter().map(|e| midnight(e.day)).collect::<Vec<_>>(),
                "{:?}: other days",
                s
            );
            for (n, e) in ours.iter().enumerate() {
                prop_assert_eq!(h.day_counts[n], e.count, "{:?} {}: count", s, e.day);
                prop_assert_eq!(
                    h.day_counting_rules[n],
                    rule_of(&rows, s, e),
                    "{:?} {}: rule",
                    s,
                    e.day
                );
                prop_assert_eq!(
                    h.day_words[n],
                    figures.get(&e.day).copied().unwrap_or(0),
                    "{:?} {}: words",
                    s,
                    e.day
                );
            }
            let taken = last(&rows, s, now);
            prop_assert_eq!(h.count_taken_last, taken.map(|e| e.count), "{:?}", s);
            prop_assert_eq!(h.day_taken_last, taken.map(|e| midnight(e.day)));
        }
    }
    Ok(())
}

// ── The account kept from the records alone (A) ───────────────────────────────────

#[derive(Default)]
struct Account {
    /// Each day's record: when it was made, and its counts.
    rows: BTreeMap<NaiveDate, (usize, BTreeMap<S, i64>)>,
    net: BTreeMap<(NaiveDate, S), i64>,
    made: usize,
}

impl Account {
    fn record(&mut self, day: NaiveDate, counts: &BTreeMap<S, i64>) {
        let mut moved = BTreeMap::new();
        for (&s, &c) in counts {
            let holds = self.rows.get(&day).is_some_and(|(_, r)| r.contains_key(&s));
            let net = self.net.get(&(day, s)).copied().unwrap_or(0);
            let showed = if holds { net.max(0) } else { 0 };
            let previous = self
                .rows
                .iter()
                .filter(|(_, (_, r))| r.contains_key(&s))
                .max_by_key(|(_, (made, _))| *made)
                .map(|(d, (_, r))| (*d, r[&s]));
            moved.insert(
                s,
                match previous {
                    Some((d, p)) if d == day => net + (c - p),
                    Some((_, p)) => showed + (c - p),
                    None => showed,
                },
            );
        }
        self.net.retain(|(d, _), _| *d != day);
        for (s, net) in moved {
            self.net.insert((day, s), net);
        }
        self.made += 1;
        self.rows.insert(day, (self.made, counts.clone()));
    }

    fn shows(&self, s: S) -> BTreeMap<NaiveDate, i64> {
        self.net
            .iter()
            .filter(|((_, t), _)| *t == s)
            .map(|((d, _), net)| (*d, (*net).max(0)))
            .collect()
    }
}

// ── The project ───────────────────────────────────────────────────────────────────

/// When a drawn row was written: minutes before this clock's now, or after it, a
/// century and more after it, or at the last instant a project file can hold.
#[derive(Clone, Copy, Debug)]
enum When {
    Before(i64),
    After(i64),
    Far,
    /// A century and so many hours ahead of now: at the edge of the horizon.
    Edge(i64),
    FileEnd,
}

/// One drawn row: its day from today, when it was written, its rule, what each Book
/// holds (`None`: not on the row), and its baselines as offsets from its counts (the
/// Books' for all of them, or none).
#[derive(Clone, Debug)]
struct Drawn {
    offset: i64,
    when: When,
    by_todays_rule: bool,
    counts: [Option<i64>; BOOKS],
    baseline: Option<i64>,
    book_baselines: Option<[i64; BOOKS]>,
    /// Filed on the calendar of the clock that runs the test rather than around the
    /// fixed today: a day that can be ahead of now, which anchors the horizon.
    ahead: bool,
}

#[derive(Clone, Debug)]
enum Op {
    /// The record made as a project opens, on the day so many from today.
    Open(i64),
    /// Words typed (or deleted) in each Book, then a record of the day so many from
    /// today with the Books marked present.
    Record {
        offset: i64,
        typed: [i64; BOOKS],
        present: [bool; BOOKS],
    },
    /// The clock moved by so many minutes (forward when positive).
    Clock(i64),
    /// The clock passes the earliest row written ahead of it.
    Pass,
}

struct Project {
    db: DbContext,
    hub: Arc<EventHub>,
    work_id: u64,
    books: Vec<u64>,
    texts: Vec<u64>,
    words: Vec<i64>,
    _dir: tempfile::TempDir,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db = DbContext::new().unwrap();
        let hub = Arc::new(EventHub::new());
        work_management_controller::new_work(
            &db,
            &hub,
            &NewWorkDto {
                goal_unit: Default::default(),
                file_name: dir.path().join("Novel.skrib").to_str().unwrap().into(),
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
        .unwrap();
        let work_id = work_controller::get_all(&db).unwrap().pop().unwrap().id;
        let mut project = Project {
            db,
            hub,
            work_id,
            books: Vec::new(),
            texts: Vec::new(),
            words: Vec::new(),
            _dir: dir,
        };
        for _ in 0..BOOKS {
            let (book, text) = project.book_with_a_scene();
            project.books.push(book);
            project.texts.push(text);
            project.words.push(0);
        }
        project
    }

    fn book_with_a_scene(&self) -> (u64, u64) {
        use common::direct_access::work::WorkRelationshipField;
        use common::entities::{BinderItemRole, BinderItemSubRole, ContentRole};
        use direct_access::binder_item::binder_item_controller;
        use direct_access::binder_item::dtos::CreateBinderItemDto;
        use direct_access::content::content_controller;
        use direct_access::content::dtos::CreateContentDto;
        let mut undo = common::undo_redo::UndoRedoManager::new();
        let binder = work_controller::get_relationship(
            &self.db,
            &self.work_id,
            &WorkRelationshipField::Binders,
        )
        .unwrap()[0];
        let mut row = |role, sub_role, indent| {
            binder_item_controller::create(
                &self.db,
                &self.hub,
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
            .unwrap()
            .id
        };
        let book = row(BinderItemRole::Folder, BinderItemSubRole::Book, 0);
        let scene = row(BinderItemRole::Item, BinderItemSubRole::Scene, 1);
        let text = content_controller::create(
            &self.db,
            &self.hub,
            &mut undo,
            None,
            &CreateContentDto {
                role: ContentRole::SceneText,
                activated: true,
                data: String::new(),
                ..Default::default()
            },
            scene,
            -1,
        )
        .unwrap()
        .id;
        (book, text)
    }

    /// Give Book `n` a text of `words` words.
    fn write(&mut self, n: usize, words: i64) {
        use direct_access::content::content_controller;
        let words = words.max(0);
        if words == self.words[n] {
            return;
        }
        let mut row = content_controller::get(&self.db, &self.texts[n])
            .unwrap()
            .unwrap();
        row.data = vec!["w"; words as usize].join(" ");
        content_controller::update(
            &self.db,
            &self.hub,
            &mut common::undo_redo::UndoRedoManager::new(),
            None,
            &row.into(),
        )
        .unwrap();
        self.words[n] = words;
    }

    fn work_info(&self) -> u64 {
        direct_access::work_info::work_info_controller::get_all(&self.db)
            .unwrap()
            .pop()
            .unwrap()
            .id
    }

    fn rows(&self) -> Vec<ProgressSnapshotDto> {
        let mut rows = progress_snapshot_controller::get_all(&self.db).unwrap();
        rows.sort_by_key(|r| r.id);
        rows
    }

    fn dto(&self, offset: i64, present: [bool; BOOKS]) -> RecordProgressSnapshotDto {
        let on: Vec<usize> = (0..BOOKS).filter(|&b| present[b]).collect();
        let total: i64 = on.iter().map(|&b| self.words[b]).sum();
        RecordProgressSnapshotDto {
            work_id: self.work_id,
            day: today() + TimeDelta::days(offset) + TimeDelta::hours(18),
            total_word_count: total,
            total_char_count: total * 2,
            book_item_ids: on.iter().map(|&b| self.books[b]).collect(),
            book_word_counts: on.iter().map(|&b| self.words[b]).collect(),
        }
    }

    /// Every row's instant moved by `by`: the clock moved the other way. A row beyond
    /// any clock stays where it is.
    fn shift(&self, by: TimeDelta) {
        let now = Utc::now();
        let rows = self.rows();
        for row in rows.clone() {
            if row.updated_at > beyond_any_clock(&rows, now) {
                continue;
            }
            let mut update = direct_access::UpdateProgressSnapshotDto::from(row);
            update.updated_at += by;
            progress_snapshot_controller::update(&self.db, &self.hub, &update).unwrap();
        }
    }

    /// The project saved and opened again in a store of its own: its rows, and the ids
    /// its Books have there by the ids they have here.
    fn reopened(&self) -> (Vec<ProgressSnapshotDto>, BTreeMap<u64, u64>) {
        let mut operations = LongOperationManager::new();
        let id = work_management_controller::save_work(
            &self.db,
            &self.hub,
            &mut operations,
            &SaveWorkDto {
                media_root: String::new(),
                work_id: self.work_id,
                file_name: String::new(),
                replace: String::new(),
                without_history: false,
            },
        )
        .unwrap();
        assert!(operations.wait_for_operation(&id, Some(Duration::from_secs(60))));
        let saved = work_management_controller::get_save_work_result(&operations, &id)
            .unwrap()
            .expect("saved");
        assert_eq!(saved.outcome, work_management::disk_baseline::OUTCOME_SAVED);
        let db = DbContext::new().unwrap();
        let hub = Arc::new(EventHub::new());
        work_management_controller::load_work(
            &db,
            &hub,
            &LoadWorkDto {
                media_root: String::new(),
                file_name: saved.output_path,
            },
        )
        .expect("the project opens again");
        let rows = progress_snapshot_controller::get_all(&db).unwrap();
        // The Books there, by the ids they have here: the reopened binder's Books, in
        // its order, which is the order they were made in here. Not paired through the
        // rows: two rows can tie on every key a sort could take and hold other Books,
        // and the reopened rows come back in no set order.
        let books: BTreeMap<u64, u64> = self.books.iter().copied().zip(books_of(&db)).collect();
        assert_eq!(books.len(), self.books.len(), "every Book is read back");
        // Every row, field by field, with its Books named as there.
        let here: Vec<Row> = self.rows().iter().map(|r| stored(r, &books)).collect();
        let there: Vec<Row> = rows.iter().map(|r| stored(r, &BTreeMap::new())).collect();
        assert_eq!(
            sorted(here),
            sorted(there),
            "every row is saved and read back"
        );
        (rows, books)
    }
}

/// A row as stored, its Books named through `books` (as they are when absent), its
/// instants to the millisecond the project file keeps them to.
type Row = (
    DateTime<Utc>,
    DateTime<Utc>,
    DateTime<Utc>,
    i64,
    Option<i64>,
    Vec<u64>,
    Vec<i64>,
    i64,
    Option<i64>,
    Vec<i64>,
);

fn stored(r: &ProgressSnapshotDto, books: &BTreeMap<u64, u64>) -> Row {
    use chrono::DurationRound;
    let ms = |t: DateTime<Utc>| t.duration_trunc(TimeDelta::milliseconds(1)).unwrap_or(t);
    (
        r.day,
        ms(r.created_at),
        ms(r.updated_at),
        r.total_word_count,
        r.total_char_count,
        r.book_item_ids
            .iter()
            .map(|id| books.get(id).copied().unwrap_or(*id))
            .collect(),
        r.book_word_counts.clone(),
        r.counting_rule,
        r.baseline_word_count,
        r.baseline_book_word_counts.clone(),
    )
}

fn sorted(mut rows: Vec<Row>) -> Vec<Row> {
    rows.sort();
    rows
}

/// The Books of the open Work of `db`, in its binder's order.
fn books_of(db: &DbContext) -> Vec<u64> {
    use common::direct_access::binder::BinderRelationshipField;
    use common::direct_access::work::WorkRelationshipField;
    use common::entities::BinderItemSubRole;
    use direct_access::binder::binder_controller;
    use direct_access::binder_item::binder_item_controller;
    let work = work_controller::get_all(db).unwrap().pop().unwrap().id;
    let binder =
        work_controller::get_relationship(db, &work, &WorkRelationshipField::Binders).unwrap()[0];
    let items =
        binder_controller::get_relationship(db, &binder, &BinderRelationshipField::BinderItems)
            .unwrap();
    binder_item_controller::get_multi(db, &items)
        .unwrap()
        .into_iter()
        .flatten()
        .filter(|item| item.sub_role == BinderItemSubRole::Book)
        .map(|item| item.id)
        .collect()
}

impl Project {}

/// The counts a record holds, series by series.
fn recorded(dto: &RecordProgressSnapshotDto) -> BTreeMap<S, i64> {
    let mut out = BTreeMap::from([(S::Total, dto.total_word_count)]);
    for (id, count) in dto.book_item_ids.iter().zip(&dto.book_word_counts) {
        out.insert(S::Book(*id), *count);
    }
    out
}

/// What a case leaves: the rows, the Books' ids, and the counts of every record made,
/// in order.
struct Outcome {
    rows: Vec<ProgressSnapshotDto>,
    books: Vec<u64>,
    records: Vec<BTreeMap<S, i64>>,
}

/// Store the drawn rows, then run `ops`, holding the history to A to F after each,
/// and to G at the end when `reopen`.
fn case(
    drawn: Vec<Drawn>,
    initial: [i64; BOOKS],
    ops: Vec<Op>,
    reopen: bool,
) -> Result<Outcome, TestCaseError> {
    let mut p = Project::new();
    let alone = drawn.is_empty();
    let start = Utc::now();
    let real_today = start.date_naive().and_hms_opt(0, 0, 0).unwrap().and_utc();
    let work_info = p.work_info();
    for d in &drawn {
        let at = match d.when {
            When::Before(m) => start - TimeDelta::minutes(10 + m),
            When::After(m) => start + TimeDelta::minutes(60 + m),
            When::Far => start + TimeDelta::days(200 * 366),
            When::Edge(h) => {
                start + progress_management::figures::BEYOND_ANY_CLOCK + TimeDelta::hours(h)
            }
            When::FileEnd => file_end(),
        };
        let on: Vec<usize> = (0..BOOKS).filter(|&b| d.counts[b].is_some()).collect();
        let counts: Vec<i64> = on.iter().map(|&b| d.counts[b].unwrap()).collect();
        let total: i64 = counts.iter().sum();
        progress_snapshot_controller::create(
            &p.db,
            &p.hub,
            &CreateProgressSnapshotDto {
                created_at: at,
                updated_at: at,
                day: if d.ahead {
                    real_today + TimeDelta::days(d.offset)
                } else {
                    today() + TimeDelta::days(d.offset)
                },
                total_word_count: total,
                total_char_count: Some(total * 2),
                book_item_ids: on.iter().map(|&b| p.books[b]).collect(),
                book_word_counts: counts.clone(),
                counting_rule: if d.by_todays_rule { RULE } else { 0 },
                baseline_word_count: d.baseline.map(|o| total + o),
                baseline_book_word_counts: d
                    .book_baselines
                    .map(|o| on.iter().map(|&b| d.counts[b].unwrap() + o[b]).collect())
                    .unwrap_or_default(),
                ..Default::default()
            },
            work_info,
            -1,
        )
        .unwrap();
    }
    for (b, &words) in initial.iter().enumerate() {
        p.write(b, words);
    }

    let mut account = Account::default();
    let mut records = Vec::new();
    let mut opened = false;
    // The day and row of a record just made, for F.
    let mut follows: Option<(NaiveDate, ProgressSnapshotDto)> = None;
    for op in ops {
        let before = p.rows();
        let (day, written, dto, again, now) = match &op {
            Op::Clock(minutes) => {
                follows = None;
                p.shift(-TimeDelta::minutes(*minutes));
                check_window(&p.rows(), Utc::now())?;
                check_history(&p, Utc::now())?;
                continue;
            }
            Op::Pass => {
                follows = None;
                let now = Utc::now();
                if let Some(ahead) = before
                    .iter()
                    .map(|r| r.updated_at)
                    .filter(|at| *at > now && *at <= beyond_any_clock(&before, now))
                    .min()
                {
                    p.shift(-(ahead - now + TimeDelta::seconds(1)));
                }
                check_window(&p.rows(), Utc::now())?;
                check_history(&p, Utc::now())?;
                continue;
            }
            Op::Open(offset) => {
                follows = None;
                let now = Utc::now();
                let due = last(&before, S::Total, now).is_some_and(|l| l.rule != RULE);
                let answer = record_opening_snapshot(
                    &p.db,
                    &p.hub,
                    &RecordOpeningSnapshotDto {
                        work_id: p.work_id,
                        day: today() + TimeDelta::days(*offset) + TimeDelta::hours(8),
                    },
                )
                .unwrap();
                // D.
                prop_assert_eq!(answer.due, due, "opening due: {:?}", before);
                prop_assert!(!answer.due || answer.written, "due and not filed");
                prop_assert!(!(opened && answer.due), "due again: {:?}", before);
                opened |= answer.written;
                if !answer.due {
                    prop_assert_eq!(&p.rows(), &before, "an opening not due changed the store");
                    check_window(&before, now)?;
                    check_history(&p, now)?;
                    continue;
                }
                (
                    date(*offset),
                    answer.written,
                    p.dto(*offset, [true; BOOKS]),
                    false,
                    now,
                )
            }
            Op::Record {
                offset,
                typed,
                present,
            } => {
                for b in 0..BOOKS {
                    p.write(b, p.words[b] + typed[b]);
                }
                let dto = p.dto(*offset, *present);
                let now = Utc::now();
                let written = record_progress_snapshot(&p.db, &p.hub, &dto)
                    .unwrap()
                    .written;
                (date(*offset), written, dto, true, now)
            }
        };
        let after = p.rows();
        check_window(&after, now)?;
        check_history(&p, now)?;
        let counts = recorded(&dto);
        records.push(counts.clone());
        if !written {
            prop_assert_eq!(&after, &before, "written: false changed the store");
        } else {
            check_record(&before, &after, day, now)?;
        }
        // A.
        if alone {
            account.record(day, &counts);
            for s in series_of(&after) {
                let ours = account.shows(s);
                let theirs = shows(&after, s);
                for d in ours.keys().chain(theirs.keys()) {
                    prop_assert_eq!(
                        theirs.get(d).copied().unwrap_or(0),
                        ours.get(d).copied().unwrap_or(0),
                        "{:?} on {}: {:?}",
                        s,
                        d,
                        after
                    );
                }
            }
        }
        // F.
        for (&s, &count) in &counts {
            if let Some(l) = last(&before, s, now)
                && count <= l.count
            {
                prop_assert!(
                    shown_on(&after, s, day) <= shown_on(&before, s, day),
                    "{:?}: a smaller count raised the day",
                    s
                );
            }
        }
        let own_row = after
            .iter()
            .filter(|r| r.day.date_naive() == day)
            .max_by_key(|r| r.updated_at)
            .cloned()
            .expect("the day's row");
        if again
            && let Some((was_day, was)) = &follows
            && *was_day == day
        {
            for (&s, &count) in &counts {
                let (Some((was_count, Some(was_base))), Some((_, now_base))) =
                    (held(was, s), held(&own_row, s))
                else {
                    continue;
                };
                prop_assert_eq!(now_base, Some(was_base), "{:?}: the day's start moved", s);
                if was_count >= was_base && count >= was_base {
                    prop_assert_eq!(
                        shown_on(&after, s, day) - shown_on(&before, s, day),
                        count - was_count,
                        "{:?}: typed {}",
                        s,
                        count - was_count
                    );
                }
            }
        }
        follows = again.then_some((day, own_row));
        // C.
        if again {
            let rows = p.rows();
            prop_assert!(
                !record_progress_snapshot(&p.db, &p.hub, &dto)
                    .unwrap()
                    .written,
                "the same record wrote again"
            );
            prop_assert_eq!(&p.rows(), &rows);
        }
    }
    // G.
    if reopen {
        let rows = p.rows();
        let (again, books) = p.reopened();
        for s in series_of(&rows) {
            let there = match s {
                S::Total => S::Total,
                S::Book(id) => S::Book(books[&id]),
            };
            prop_assert_eq!(
                shows(&again, there),
                shows(&rows, s),
                "{:?} shows otherwise once opened again",
                s
            );
        }
    }
    Ok(Outcome {
        rows: p.rows(),
        books: p.books.clone(),
        records,
    })
}

/// B for a record of `day` at `now`, written.
fn check_record(
    before: &[ProgressSnapshotDto],
    after: &[ProgressSnapshotDto],
    day: NaiveDate,
    now: DateTime<Utc>,
) -> Result<(), TestCaseError> {
    let new: Vec<&ProgressSnapshotDto> = after
        .iter()
        .filter(|r| !before.iter().any(|b| b.id == r.id))
        .collect();
    prop_assert_eq!(new.len(), 1, "one row is written");
    let new = new[0];
    prop_assert_eq!(new.day.date_naive(), day);
    prop_assert_eq!(new.counting_rule, RULE);
    prop_assert_eq!(
        new.baseline_book_word_counts.len(),
        new.book_item_ids.len(),
        "every Book has its baseline"
    );
    prop_assert!(new.baseline_word_count.is_some());
    // After every row that stays: the day's own rows are replaced, and gone.
    let stays: Vec<ProgressSnapshotDto> = before
        .iter()
        .filter(|b| b.day.date_naive() != day)
        .cloned()
        .collect();
    prop_assert!(
        stays
            .iter()
            .filter(|b| b.updated_at <= beyond_any_clock(&stays, now))
            .all(|b| b.updated_at < new.updated_at),
        "the new row is written after every row that stays"
    );
    prop_assert!(
        new.updated_at <= beyond_any_clock(after, now),
        "the new row is a clock's at once"
    );
    prop_assert!(
        new.updated_at <= file_end(),
        "a project file holds the new row's instant"
    );
    // Exactly the day's own rows are gone.
    let deleted: BTreeSet<u64> = before
        .iter()
        .filter(|b| !after.iter().any(|a| a.id == b.id))
        .map(|b| b.id)
        .collect();
    let own: BTreeSet<u64> = before
        .iter()
        .filter(|b| b.day.date_naive() == day)
        .map(|b| b.id)
        .collect();
    prop_assert_eq!(&deleted, &own, "deleted: {:?}", before);
    // A row that stays changes only by gaining baselines, and a pinned Book list runs
    // the length of its Books.
    for b in before.iter().filter(|b| !own.contains(&b.id)) {
        let a = after.iter().find(|a| a.id == b.id).unwrap();
        let mut same = a.clone();
        same.baseline_word_count = b.baseline_word_count;
        same.baseline_book_word_counts = b.baseline_book_word_counts.clone();
        prop_assert_eq!(&same, b, "a row that stays changed");
        prop_assert!(
            a.baseline_word_count == b.baseline_word_count || b.baseline_word_count.is_none(),
            "a baseline was changed"
        );
        if a.baseline_book_word_counts != b.baseline_book_word_counts {
            prop_assert!(
                a.baseline_book_word_counts
                    .starts_with(&b.baseline_book_word_counts)
            );
            prop_assert_eq!(a.baseline_book_word_counts.len(), a.book_item_ids.len());
        }
    }
    // No other day's figure changes, for any series.
    for s in series_of(before).union(&series_of(after)) {
        let (was, is) = (shows(before, *s), shows(after, *s));
        for d in was.keys().chain(is.keys()) {
            if *d != day {
                prop_assert_eq!(
                    is.get(d).copied().unwrap_or(0),
                    was.get(d).copied().unwrap_or(0),
                    "{:?}: day {} changed: {:?} -> {:?}",
                    s,
                    d,
                    before,
                    after
                );
            }
        }
    }
    Ok(())
}

// ── Generators ────────────────────────────────────────────────────────────────────

fn drawn() -> impl Strategy<Value = Drawn> {
    (
        -4i64..=4,
        prop_oneof![
            8 => (0i64..20).prop_map(When::Before),
            4 => (0i64..20).prop_map(When::After),
            1 => Just(When::Far),
            3 => (0i64..130).prop_map(When::Edge),
            1 => Just(When::FileEnd),
        ],
        any::<bool>(),
        [
            proptest::option::weighted(0.8, 0i64..1500),
            proptest::option::weighted(0.6, 0i64..1500),
            proptest::option::weighted(0.4, 0i64..1500),
        ],
        proptest::option::of(-400i64..400),
        proptest::option::of([-400i64..400, -400i64..400, -400i64..400]),
        prop::bool::weighted(0.2),
    )
        .prop_map(
            |(offset, when, by_todays_rule, counts, baseline, book_baselines, ahead)| Drawn {
                offset,
                when,
                by_todays_rule,
                counts,
                baseline,
                book_baselines,
                ahead,
            },
        )
}

fn record_op(typing_only: bool) -> impl Strategy<Value = Op> {
    let low = if typing_only { 0 } else { -300 };
    (
        -3i64..=3,
        [low..300i64, low..300i64, low..300i64],
        [
            prop::bool::weighted(0.8),
            prop::bool::weighted(0.7),
            prop::bool::weighted(0.5),
        ],
    )
        .prop_map(|(offset, typed, present)| Op::Record {
            offset,
            typed,
            present,
        })
}

fn clock() -> impl Strategy<Value = Op> {
    prop_oneof![
        3 => prop_oneof![
            Just(61i64), Just(3000), Just(60_000), Just(-61), Just(-3000), Just(-60_000)
        ]
        .prop_map(Op::Clock),
        1 => Just(Op::Pass),
    ]
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        1 => (-2i64..=2).prop_map(Op::Open),
        4 => record_op(false),
        2 => clock(),
    ]
}

fn cases(default: u32) -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(300), ..ProptestConfig::default() })]

    /// A, and B to F on such histories.
    #[test]
    fn a_history_this_recorder_wrote_alone_shows_what_the_records_account_for(
        initial in [0i64..1500, 0i64..1500, 0i64..1500],
        ops in prop::collection::vec(op(), 1..=14),
    ) {
        case(Vec::new(), initial, ops, false)?;
    }

    /// A with typing only and the same Books throughout: every series shows, in all,
    /// exactly the words typed into it since its first record.
    #[test]
    fn typing_only_every_word_typed_is_shown_once(
        initial in [0i64..1500, 0i64..1500, 0i64..1500],
        present in [any::<bool>(), any::<bool>(), any::<bool>()],
        ops in prop::collection::vec(
            prop_oneof![3 => record_op(true), 1 => clock()],
            1..=14,
        ),
    ) {
        let ops: Vec<Op> = ops
            .into_iter()
            .map(|op| match op {
                Op::Record { offset, typed, .. } => Op::Record { offset, typed, present },
                other => other,
            })
            .collect();
        let out = case(Vec::new(), initial, ops, false)?;
        if let (Some(first), Some(latest)) = (out.records.first(), out.records.last()) {
            for (s, c) in latest {
                let all: i64 = shows(&out.rows, *s).values().sum();
                prop_assert_eq!(all, c - first[s], "{:?}: {:?}", s, out.rows);
            }
        }
    }

    /// A value, held on any drawn history (rows of the older rule, rows with no
    /// baseline, several on a day, written at one instant, ahead of now, far
    /// ahead), with no model of how it came to be: after a record of today, typing
    /// k words and recording today again raises today's figure by exactly k, for
    /// the totals and for the Book typed into, and changes no other day's figure,
    /// whenever the text stood at or above today's start (below it, typing back
    /// to the start shows nothing).
    #[test]
    fn typing_k_after_a_record_raises_today_by_exactly_k_and_no_other_day(
        drawn in prop::collection::vec(drawn(), 0..=7),
        initial in [0i64..1500, 0i64..1500, 0i64..1500],
        k in 0i64..300,
    ) {
        let first = Op::Record { offset: 0, typed: [0, 0, 0], present: [true; BOOKS] };
        let again = Op::Record { offset: 0, typed: [k, 0, 0], present: [true; BOOKS] };
        let once = case(drawn.clone(), initial, vec![first.clone()], false)?;
        let twice = case(drawn, initial, vec![first, again], false)?;
        let today_row = row_on(&once, 0);
        let at_or_above = |count: i64, baseline: Option<i64>| baseline.is_none_or(|b| count >= b);
        let series = [
            (
                S::Total,
                S::Total,
                at_or_above(today_row.total_word_count, today_row.baseline_word_count),
            ),
            (
                S::Book(once.books[0]),
                S::Book(twice.books[0]),
                at_or_above(
                    today_row.book_word_counts.first().copied().unwrap_or(0),
                    today_row.baseline_book_word_counts.first().copied(),
                ),
            ),
        ];
        let d0 = date(0);
        for (in_once, in_twice, above) in series {
            let (s1, s2) = (shows(&once.rows, in_once), shows(&twice.rows, in_twice));
            for d in s1.keys().chain(s2.keys()) {
                let (was, is) = (
                    s1.get(d).copied().unwrap_or(0),
                    s2.get(d).copied().unwrap_or(0),
                );
                if *d == d0 {
                    if above {
                        prop_assert_eq!(is, was + k, "{:?}: today", in_twice);
                    }
                } else {
                    prop_assert_eq!(is, was, "{:?}: day {} changed", in_twice, d);
                }
            }
        }
    }

    /// B to G on any history.
    #[test]
    fn a_record_changes_no_other_day_and_the_history_reopens_as_it_shows(
        drawn in prop::collection::vec(drawn(), 0..=7),
        initial in [0i64..1500, 0i64..1500, 0i64..1500],
        ops in prop::collection::vec(op(), 1..=8),
    ) {
        case(drawn, initial, ops, true)?;
    }
}

// ── Named histories ───────────────────────────────────────────────────────────────

/// A row holding only the first Book, its total the same.
fn row(offset: i64, when: When, by_todays_rule: bool, count: i64, baseline: Option<i64>) -> Drawn {
    Drawn {
        offset,
        when,
        by_todays_rule,
        counts: [Some(count), None, None],
        baseline: baseline.map(|b| b - count),
        book_baselines: baseline.map(|b| [b - count, 0, 0]),
        ahead: false,
    }
}

fn type_first(offset: i64, k: i64) -> Op {
    Op::Record {
        offset,
        typed: [k, 0, 0],
        present: [true, false, false],
    }
}

/// What each day shows of the first Book, by its offset from today.
fn first_book(out: &Outcome) -> BTreeMap<i64, i64> {
    let total = shows(&out.rows, S::Total);
    let book = shows(&out.rows, S::Book(out.books[0]));
    assert_eq!(total, book, "the total is the first Book");
    by_offset(book)
}

fn by_offset(figures: BTreeMap<NaiveDate, i64>) -> BTreeMap<i64, i64> {
    figures
        .into_iter()
        .map(|(d, w)| ((d - today().date_naive()).num_days(), w))
        .collect()
}

fn row_on(out: &Outcome, offset: i64) -> &ProgressSnapshotDto {
    out.rows
        .iter()
        .filter(|r| r.day == today() + TimeDelta::days(offset))
        .max_by_key(|r| r.updated_at)
        .expect("the day's row")
}

/// Two rows of one day written at one instant with the same total, one holding the
/// first Book and the other the third, then a third row: saved and opened again, every
/// row reads back with its own Books, and every series shows what it showed. The test
/// used to pair the Books here and there through rows sorted on day, instant and
/// total, which these two rows tie on, and the reopened rows come back in no set
/// order: it compared one Book here with another there, about half the time.
#[test]
fn rows_tied_on_day_instant_and_total_reopen_with_their_own_books() {
    let only = |offset, counts| Drawn {
        offset,
        when: When::Before(7),
        by_todays_rule: false,
        counts,
        baseline: None,
        book_baselines: None,
        ahead: false,
    };
    case(
        vec![
            only(1, [Some(99), None, None]),
            only(3, [Some(120), None, None]),
            only(3, [None, None, Some(120)]),
        ],
        [0, 0, 0],
        vec![type_first(0, 0)],
        true,
    )
    .unwrap();
}

/// The day before at 900 and the next day at 1000, both by the older rule, the next
/// written after now. Opened on 1100 words: due, today starts at 1100, and the next day
/// keeps its 100 by a baseline at the day before's 900. 500 typed are today's; the
/// clock passes the next day's instant, and the opening is not due again.
#[test]
fn a_day_ahead_keeps_what_it_showed_when_the_clock_passes_it() {
    let out = case(
        vec![
            row(-1, When::Before(100), false, 900, None),
            row(1, When::After(10), false, 1000, None),
        ],
        [1100, 0, 0],
        vec![
            Op::Open(0),
            type_first(0, 500),
            Op::Pass,
            Op::Open(0),
            type_first(0, 0),
        ],
        true,
    )
    .unwrap();
    assert_eq!(first_book(&out), BTreeMap::from([(0, 500), (1, 100)]));
}

/// The next day written after now by the older rule; the two days after it, written
/// before now, behind it. Today counts from the count taken last, the next day's, by
/// the older rule: it shows nothing; every later day keeps its 100.
#[test]
fn a_row_behind_one_that_stays_is_neither_deleted_nor_read_into_another() {
    let out = case(
        vec![
            row(-1, When::Before(30), true, 100, None),
            row(1, When::After(10), false, 200, None),
            row(2, When::Before(20), true, 300, None),
            row(3, When::Before(10), true, 400, None),
        ],
        [400, 0, 0],
        vec![type_first(0, 0)],
        true,
    )
    .unwrap();
    assert_eq!(
        first_book(&out),
        BTreeMap::from([(0, 0), (1, 100), (2, 100), (3, 100)])
    );
}

/// The day before at 900, the next day at 1000 measured from 949, written after now:
/// today recorded at 1000 counts from the count taken last, 1000, and shows nothing.
#[test]
fn words_a_later_day_shows_are_not_shown_again_today() {
    let out = case(
        vec![
            row(-1, When::Before(10), true, 900, None),
            row(1, When::After(10), true, 1000, Some(949)),
        ],
        [1000, 0, 0],
        vec![type_first(0, 0)],
        true,
    )
    .unwrap();
    assert_eq!(first_book(&out), BTreeMap::from([(0, 0), (1, 51)]));
    assert_eq!(row_on(&out, 0).baseline_word_count, Some(1000));
}

/// The day before holds 100, today 500 (it shows 400). The writer deletes down to 50:
/// the day is net of its deletions and shows nothing, from where it started, 100. 300
/// words typed back show 250.
#[test]
fn deleting_below_the_days_start_shows_nothing_and_keeps_where_the_day_began() {
    let history = vec![
        row(-1, When::Before(20), true, 100, None),
        row(0, When::Before(10), true, 500, None),
    ];
    let out = case(
        history.clone(),
        [500, 0, 0],
        vec![type_first(0, -450)],
        true,
    )
    .unwrap();
    assert_eq!(row_on(&out, 0).baseline_word_count, Some(100));
    assert_eq!(first_book(&out), BTreeMap::from([(0, 0)]));
    let out = case(
        history,
        [500, 0, 0],
        vec![type_first(0, -450), type_first(0, 300)],
        true,
    )
    .unwrap();
    assert_eq!(row_on(&out, 0).baseline_word_count, Some(100));
    assert_eq!(first_book(&out), BTreeMap::from([(0, 250)]));
}

/// Today holds 200, the first row of the history; the next day, written before now,
/// 500 (it shows 300). A record of today at 500 deletes no row of the next day, which
/// keeps its 300 by a baseline at 200; today counts from the count taken last, 500, and
/// shows nothing.
#[test]
fn a_later_day_written_before_now_stays_with_its_figure() {
    let out = case(
        vec![
            row(0, When::Before(20), true, 200, None),
            row(1, When::Before(10), true, 500, None),
        ],
        [500, 0, 0],
        vec![type_first(0, 0)],
        true,
    )
    .unwrap();
    assert_eq!(out.rows.len(), 2);
    assert_eq!(row_on(&out, 1).baseline_word_count, Some(200));
    assert_eq!(first_book(&out), BTreeMap::from([(1, 300)]));
}

/// The day before at 1000; the next two days at 1200 and 1300, both measured from that
/// 1000 and written after now. Today recorded at 1600 counts from the count taken last,
/// 1300: it shows 300. (The two later days overlap, 200 of the 300 counts on both: a
/// history this recorder never writes, shown as it is.)
#[test]
fn two_later_days_measured_from_one_count_do_not_both_come_off_today() {
    let out = case(
        vec![
            row(-1, When::Before(10), true, 1000, None),
            row(1, When::After(10), true, 1200, Some(1000)),
            row(2, When::After(20), true, 1300, Some(1000)),
        ],
        [1600, 0, 0],
        vec![type_first(0, 0)],
        true,
    )
    .unwrap();
    assert_eq!(
        first_book(&out),
        BTreeMap::from([(0, 300), (1, 200), (2, 300)])
    );
}

/// The day before is held twice: 1000 written first, 800 after. The window reads it from
/// the 800, and today recorded at 900 counts from it: 800 and 100. The other way round:
/// the next day is held by 1000 written before now and 800 after it. The window reads
/// the 800; the record deletes neither, keeps what the 800 shows, and counts from it.
#[test]
fn a_day_held_twice_is_read_from_its_row_written_last() {
    let out = case(
        vec![
            row(-2, When::Before(30), true, 0, None),
            row(-1, When::Before(20), true, 1000, None),
            row(-1, When::Before(10), true, 800, None),
        ],
        [900, 0, 0],
        vec![type_first(0, 0)],
        true,
    )
    .unwrap();
    assert_eq!(first_book(&out), BTreeMap::from([(-1, 800), (0, 100)]));

    let out = case(
        vec![
            row(-1, When::Before(30), true, 0, None),
            row(1, When::Before(10), true, 1000, None),
            row(1, When::After(10), true, 800, None),
        ],
        [900, 0, 0],
        vec![type_first(0, 0)],
        true,
    )
    .unwrap();
    assert_eq!(out.rows.len(), 4);
    assert_eq!(first_book(&out), BTreeMap::from([(0, 100), (1, 800)]));
}

/// Two rows of one day written at the same instant with the same count, 1000, from 0
/// and from 900: in either order they are stored, every reader takes the one from 900
/// (the larger baseline), and the day shows 100.
#[test]
fn rows_written_at_one_instant_are_read_alike_by_every_reader() {
    for order in [[0, 900], [900, 0]] {
        let out = case(
            vec![
                row(-1, When::Before(5), true, 1000, Some(order[0])),
                row(-1, When::Before(5), true, 1000, Some(order[1])),
            ],
            [1000, 0, 0],
            vec![type_first(0, 0)],
            true,
        )
        .unwrap();
        assert_eq!(first_book(&out), BTreeMap::from([(-1, 100), (0, 0)]));
    }
}

/// Today's row holds 500 from 400; the next day, by the older rule, written after now,
/// is the count taken last. A record of today at 500 would write today's row as it
/// stands: it is written all the same, now written last, so the 50 words typed next
/// count from it, 150 in all.
#[test]
fn a_record_that_says_what_the_day_says_is_filed_when_another_row_was_written_since() {
    let out = case(
        vec![
            row(-1, When::Before(30), true, 0, None),
            row(0, When::Before(20), true, 500, Some(400)),
            row(1, When::After(10), false, 600, Some(500)),
        ],
        [500, 0, 0],
        vec![type_first(0, 0), type_first(0, 50)],
        true,
    )
    .unwrap();
    assert_eq!(row_on(&out, 0).baseline_word_count, Some(400));
    assert_eq!(first_book(&out)[&0], 150);
}

/// Today at 100, then 200; the next day at 300; the clock set back an hour, today at
/// 350; the clock passes, today at 360. No row of another day goes: the next day keeps
/// its 100, today shows 160, 260 in all for the 260 typed.
#[test]
fn a_day_recorded_again_after_a_later_day_and_a_clock_set_back_loses_no_word() {
    let out = case(
        Vec::new(),
        [100, 0, 0],
        vec![
            type_first(0, 0),
            type_first(0, 100),
            type_first(1, 100),
            Op::Clock(-61),
            type_first(0, 50),
            Op::Pass,
            type_first(0, 10),
        ],
        true,
    )
    .unwrap();
    assert_eq!(first_book(&out), BTreeMap::from([(0, 160), (1, 100)]));
}

/// Two days ahead at 100, then 200; the day before at 300; today at 400; the day before
/// again at 450. 350 typed, 350 shown: 100 two days ahead, 100 today, 150 the day
/// before.
#[test]
fn days_recorded_out_of_order_show_every_word_typed_once() {
    let out = case(
        Vec::new(),
        [100, 0, 0],
        vec![
            type_first(2, 0),
            type_first(2, 100),
            type_first(-1, 100),
            type_first(0, 100),
            type_first(-1, 50),
        ],
        true,
    )
    .unwrap();
    assert_eq!(
        first_book(&out),
        BTreeMap::from([(-1, 150), (0, 100), (2, 100)])
    );
}

/// Today at 0, then 1; three days before at 2; the day before at 2; three days before
/// again at 2. Two words typed, two shown.
#[test]
fn a_day_recorded_again_with_nothing_typed_keeps_its_word() {
    let out = case(
        Vec::new(),
        [0, 0, 0],
        vec![
            type_first(0, 0),
            type_first(0, 1),
            type_first(-3, 1),
            type_first(-1, 0),
            type_first(-3, 0),
        ],
        true,
    )
    .unwrap();
    assert_eq!(first_book(&out), BTreeMap::from([(-3, 1), (-1, 0), (0, 1)]));
}

/// The day before holds Book A at 1000; the next day, written after now, A at 1100 and B
/// at 500 (B's first entry, showing nothing), with no baselines. Today recorded with A
/// alone at 1050: the next day is given baselines for the total and for every Book, A
/// the 1000 it was measured from and B its own 500, a list as long as its Books. Saved
/// and opened again, A still shows 100 on the next day.
#[test]
fn a_pinned_book_list_runs_the_length_of_its_books_and_reopens_as_it_shows() {
    let out = case(
        vec![
            row(-1, When::Before(10), true, 1000, None),
            Drawn {
                offset: 1,
                when: When::After(10),
                by_todays_rule: true,
                counts: [Some(1100), Some(500), None],
                baseline: None,
                book_baselines: None,
                ahead: false,
            },
        ],
        [1050, 400, 0],
        vec![type_first(0, 0)],
        true,
    )
    .unwrap();
    let next = row_on(&out, 1);
    assert_eq!(
        (
            next.baseline_word_count,
            next.baseline_book_word_counts.clone()
        ),
        (Some(1000), vec![1000, 500])
    );
    let a = by_offset(shows(&out.rows, S::Book(out.books[0])));
    assert_eq!(a, BTreeMap::from([(0, 0), (1, 100)]));
    assert_eq!(shows(&out.rows, S::Book(out.books[1])), BTreeMap::new());
}

/// Two copies brought together. Both started at 100. One wrote 100 words today, (100,
/// 200]; the other 80 the day before, (100, 180], written after. The text holds 280. The
/// next record counts today from the count taken last, the other copy's 180, and shows
/// 200: the other copy's 80 are shown twice, 280 for 180 typed. A record cannot tell
/// the two texts apart (see `day_start` in the recorder); this is the behaviour as it
/// stands.
#[test]
fn after_two_copies_are_brought_together_the_next_record_counts_from_the_other_copys_count() {
    let out = case(
        vec![
            row(-2, When::Before(30), true, 100, None),
            row(0, When::Before(20), true, 200, Some(100)),
            row(-1, When::Before(10), true, 180, Some(100)),
        ],
        [280, 0, 0],
        vec![type_first(0, 0)],
        true,
    )
    .unwrap();
    assert_eq!(first_book(&out), BTreeMap::from([(-1, 80), (0, 200)]));
}

/// A Book recorded today at 50, then 70, left out of a record (it had no prose to
/// count), and back at 80. No other day holds it: the record that left it out replaced
/// the row that held where its day started, so it starts again at 80 and its 20 are
/// lost. When the day before holds it at 50, it starts again from there: 30.
#[test]
fn a_book_left_out_and_back_the_same_day_starts_again_from_its_count_taken_last() {
    let both = |typed: [i64; BOOKS]| Op::Record {
        offset: 0,
        typed,
        present: [true, true, false],
    };
    let day = vec![
        both([0, 0, 0]),
        both([0, 20, 0]),
        type_first(0, 0),
        both([0, 10, 0]),
    ];
    let out = case(Vec::new(), [100, 50, 0], day.clone(), true).unwrap();
    assert_eq!(shows(&out.rows, S::Book(out.books[1])), BTreeMap::new());

    let mut ops = vec![Op::Record {
        offset: -1,
        typed: [0, 0, 0],
        present: [true, true, false],
    }];
    ops.extend(day);
    let out = case(Vec::new(), [100, 50, 0], ops, true).unwrap();
    assert_eq!(
        by_offset(shows(&out.rows, S::Book(out.books[1]))),
        BTreeMap::from([(0, 30)])
    );
}

/// A row stamped at the last instant a project file can hold. It is beyond any clock:
/// the rows recorded after it are stamped by this clock, not after it, the project
/// saves and opens again, and recording the same totals again writes nothing.
#[test]
fn a_row_at_the_end_of_time_neither_moves_the_next_nor_stops_the_project_opening() {
    let out = case(
        vec![row(-1, When::FileEnd, true, 1000, None)],
        [1100, 0, 0],
        vec![type_first(0, 0), type_first(0, 50), type_first(0, 0)],
        true,
    )
    .unwrap();
    assert!(row_on(&out, 0).updated_at < Utc::now() + TimeDelta::days(1));
    assert_eq!(first_book(&out), BTreeMap::from([(0, 50)]));
}

/// Two rows given as found: 11 Nov (1300, 1400] written before now and 12 Nov
/// (1000, 1300] written after it, by two clocks (this recorder alone would have written
/// 11 Nov last). A record of 10 Nov at 1400 deletes neither. It counts from the count
/// taken last, 12 Nov's 1300, and shows 100, the 100 that 11 Nov shows too: two clocks
/// that disagree cannot be told from the rows.
#[test]
fn a_record_of_an_earlier_day_keeps_both_later_rows_and_counts_from_the_one_written_last() {
    let out = case(
        vec![
            row(1, When::Before(10), true, 1400, Some(1300)),
            row(2, When::After(10), true, 1300, Some(1000)),
        ],
        [1400, 0, 0],
        vec![type_first(0, 0)],
        true,
    )
    .unwrap();
    assert_eq!(out.rows.len(), 3);
    assert_eq!(
        first_book(&out),
        BTreeMap::from([(0, 100), (1, 100), (2, 300)])
    );
}

/// 10 Nov at 1000, then 1200; 12 Nov (a calendar ahead) at 1200, then 1250; the clock
/// set back, the text cut to 900 and 10 Nov recorded. 12 Nov keeps its 50, typed on its
/// day; 10 Nov counts from 12 Nov's 1250 and keeps its 200, from 1050, and the cut
/// takes it to nothing.
#[test]
fn words_typed_on_a_later_day_stay_there_when_the_clock_goes_back_and_the_text_is_cut() {
    let out = case(
        Vec::new(),
        [1000, 0, 0],
        vec![
            type_first(0, 0),
            type_first(0, 200),
            type_first(2, 0),
            type_first(2, 50),
            Op::Clock(-3000),
            type_first(0, -350),
        ],
        true,
    )
    .unwrap();
    assert_eq!(row_on(&out, 0).baseline_word_count, Some(1050));
    assert_eq!(first_book(&out), BTreeMap::from([(2, 50)]));
}

/// Today is held by a row stamped a century ahead (by the older rule, 0 words) and one
/// written before now (948). The window reads today from the century-ahead row; the
/// count taken last is the other. Recorded at 50, today is not read as going on from
/// the row it is read from: it counts from the 948 and shows nothing.
#[test]
fn a_day_read_from_a_row_beyond_any_clock_does_not_go_on_from_it() {
    let out = case(
        vec![
            Drawn {
                offset: 0,
                when: When::Far,
                by_todays_rule: false,
                counts: [Some(0), None, None],
                baseline: None,
                book_baselines: None,
                ahead: false,
            },
            row(0, When::Before(0), true, 948, None),
        ],
        [50, 0, 0],
        vec![type_first(0, 0)],
        true,
    )
    .unwrap();
    assert_eq!(row_on(&out, 0).baseline_word_count, Some(948));
    assert_eq!(first_book(&out), BTreeMap::new());
}
