// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The days of the progress history, through real forks, saves and merges: each
//! file's rows are written as a record writes them, its record (`lineage`) moves as
//! a save, a copy and a merge move it, snapshots included, and what each day shows
//! after a merge is held to what was written on it.

use super::tests::{project, run, saved, set_text};
use super::*;
use crate::plan::Notice;
use skrib_format::{ProgressSnapshotFile, WorkBundle};

/// One file, the count its text stands at, and the scene its writer writes in (each
/// computer its own, so that what two write differs and nothing asks a question).
#[derive(Clone)]
struct File {
    b: WorkBundle,
    count: i64,
    scene: u128,
}

/// A clock for the instants a test writes at, one second a tick.
struct Clock(i64);

impl Clock {
    fn tick(&mut self) -> String {
        self.0 += 1;
        (chrono::DateTime::parse_from_rfc3339("2026-09-01T00:00:00+00:00")
            .unwrap()
            .with_timezone(&chrono::Utc)
            + chrono::TimeDelta::seconds(self.0))
        .to_rfc3339()
    }
}

fn day(n: i64) -> String {
    format!("2026-08-{n:02}T00:00:00+00:00")
}

/// A new project whose text stands at `count`.
fn start(count: i64, clock: &mut Clock) -> File {
    File {
        b: saved(project(), &clock.tick()),
        count,
        scene: 2,
    }
}

/// `words` written on day `d` (fewer when negative), then recorded and saved: the
/// day's row goes on from where the day started; a day with no row starts at the
/// count before.
fn write(f: &mut File, d: i64, words: i64, clock: &mut Clock) {
    let at = clock.tick();
    let key = day(d);
    match f.b.progress_snapshots.iter_mut().find(|r| r.day == key) {
        Some(row) => {
            row.total_word_count += words;
            row.updated_at = at.clone();
        }
        None => {
            let file_id =
                f.b.progress_snapshots
                    .iter()
                    .map(|r| r.file_id)
                    .max()
                    .unwrap_or(0)
                    + 1;
            f.b.progress_snapshots.push(ProgressSnapshotFile {
                file_id,
                created_at: at.clone(),
                updated_at: at.clone(),
                day: key,
                total_word_count: f.count + words,
                total_char_count: None,
                book_item_ids: Vec::new(),
                book_word_counts: Vec::new(),
                counting_rule: 2,
                baseline_word_count: Some(f.count),
                baseline_book_word_counts: Vec::new(),
            });
        }
    }
    f.count += words;
    // What was typed: the text moves with every write, as a writer's does.
    set_text(&mut f.b, f.scene, &format!("Written at {at}.\n"));
    f.b = saved(std::mem::replace(&mut f.b, project()), &at);
}

/// A copy of `f` written for another computer.
fn fork(f: &mut File, clock: &mut Clock) -> File {
    let at = clock.tick();
    let mut copy = f.b.clone();
    f.b.lineage.mark_copied_out("another computer", &at);
    let as_written = copy.clone();
    copy.lineage.share(&as_written, "another computer", &at);
    File {
        b: copy,
        count: f.count,
        scene: if f.scene >= 5 { 2 } else { f.scene + 1 },
    }
}

/// `a` and `b` brought together, as `apply_copy_merge` seals it; `count` is what the
/// merged text holds. Also the notices.
fn merge(a: &File, b: &File, count: i64, clock: &mut Clock) -> (File, Vec<Notice>) {
    let at = clock.tick();
    let mut merged = run(&a.b, &b.b, &[]);
    crate::seal(
        &mut merged,
        &a.b,
        &b.b,
        chrono::DateTime::parse_from_rfc3339(&at)
            .unwrap()
            .with_timezone(&chrono::Utc),
    );
    (
        File {
            b: merged.bundle,
            count,
            scene: a.scene,
        },
        merged.plan.notices,
    )
}

/// What the history of `f` shows on day `d`, for the totals.
fn shows(f: &File, d: i64) -> i64 {
    shown(&days_of(&f.b.progress_snapshots), &day(d), Series::Total)
}

/// Whether `notices` say a day's count of the copy was left out.
fn left_out(notices: &[Notice]) -> bool {
    notices
        .iter()
        .any(|n| matches!(n, Notice::DayKeptMine { .. }))
}

/// `f` brought together with copies of itself, each with one word written on day
/// `d`, `times` times: each merge keeps snapshots of the two states it joins, and the
/// oldest the file held go.
fn churn(f: &mut File, d: i64, times: usize, clock: &mut Clock) {
    for _ in 0..times {
        let mut t = fork(f, clock);
        write(&mut t, d, 1, clock);
        let count = f.count + 1;
        *f = merge(f, &t, count, clock).0;
    }
}

/// Both files counted a day since they parted, with the same figures: 50 words each
/// over a common row of 1000 from 1000. The day shows the 100 words, whichever file is
/// this project.
#[test]
fn a_day_both_counted_with_the_same_figures_shows_both() {
    let mut clock = Clock(0);
    let mut a = start(1000, &mut clock);
    write(&mut a, 1, 0, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    write(&mut a, 1, 50, &mut clock);
    write(&mut b, 1, 50, &mut clock);
    for (x, y) in [(&a, &b), (&b, &a)] {
        let (m, notices) = merge(x, y, 1100, &mut clock);
        assert_eq!(shows(&m, 1), 100);
        assert!(!left_out(&notices));
    }
}

/// One side reduced a day the common state had counted (200 words; this file wrote
/// 100 more, the copy took 100 out): the day shows 200, whichever file is this project.
#[test]
fn a_day_one_side_reduced_shows_the_same_whichever_file_is_kept() {
    let mut clock = Clock(0);
    let mut a = start(800, &mut clock);
    write(&mut a, 1, 200, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    write(&mut a, 1, 100, &mut clock);
    write(&mut b, 1, -100, &mut clock);
    assert_eq!((shows(&a, 1), shows(&b, 1)), (300, 100));
    for (x, y) in [(&a, &b), (&b, &a)] {
        assert_eq!(shows(&merge(x, y, 1000, &mut clock).0, 1), 200);
    }
}

/// Both sides took words out of a day below the common state's start of it: the day
/// stores the net figure as it falls and shows nothing, whichever file is kept.
#[test]
fn a_day_both_sides_reduced_below_its_start_shows_nothing() {
    let mut clock = Clock(0);
    let mut a = start(800, &mut clock);
    write(&mut a, 1, 50, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    write(&mut a, 1, -80, &mut clock);
    write(&mut b, 1, -90, &mut clock);
    for (x, y) in [(&a, &b), (&b, &a)] {
        let m = merge(x, y, 680, &mut clock).0;
        assert_eq!(shows(&m, 1), 0);
        let row = days_of(&m.b.progress_snapshots)[&day(1)].clone();
        assert_eq!(
            row.total_word_count - row.baseline_word_count.unwrap(),
            50 - 80 - 90,
            "the net figure, stored"
        );
    }
}

/// Three computers: A wrote 10 on a day, B 20 and C 30, each from the same state.
/// A with B shows 30, A with C 40, and the two results together 60, A's 10 once. Once
/// the state A was in when both took it has no snapshot left in either file, the day
/// cannot be joined without guessing: it keeps this file's 30 and says the copy's
/// words of the day are not counted. Never 70.
#[test]
fn three_computers_joined_twice_count_each_word_once_or_say_what_is_left_out() {
    for evicted in [false, true] {
        let mut clock = Clock(0);
        let mut a = start(0, &mut clock);
        let mut b = fork(&mut a, &mut clock);
        let mut c = fork(&mut a, &mut clock);
        write(&mut a, 1, 10, &mut clock);
        let a2 = fork(&mut a, &mut clock);
        write(&mut b, 1, 20, &mut clock);
        write(&mut c, 1, 30, &mut clock);
        let (mut x, _) = merge(&a, &b, 30, &mut clock);
        let (mut y, _) = merge(&a2, &c, 40, &mut clock);
        assert_eq!((shows(&x, 1), shows(&y, 1)), (30, 40));
        if evicted {
            churn(&mut x, 5, 4, &mut clock);
            churn(&mut y, 6, 4, &mut clock);
        }
        let (z, notices) = merge(&x, &y, x.count + y.count - 10, &mut clock);
        if evicted {
            assert_eq!(shows(&z, 1), 30, "this file's figure, the copy's left out");
            assert!(left_out(&notices));
        } else {
            assert_eq!(shows(&z, 1), 60);
            assert!(!left_out(&notices));
        }
    }
}

/// The same pair merged twice, the second time after the result's snapshot of the
/// copy's state is gone: never the copy's words twice.
#[test]
fn a_pair_merged_again_counts_the_copys_words_once() {
    for evicted in [false, true] {
        let mut clock = Clock(0);
        let mut a = start(0, &mut clock);
        let mut b = fork(&mut a, &mut clock);
        write(&mut a, 1, 10, &mut clock);
        write(&mut b, 1, 20, &mut clock);
        let (mut x, _) = merge(&a, &b, 30, &mut clock);
        if evicted {
            churn(&mut x, 5, 4, &mut clock);
        }
        let (z, _) = merge(&x, &b, x.count, &mut clock);
        assert_eq!(shows(&z, 1), 30);
    }
}

/// A file that took the other's state in, brought together with that other again:
/// with the state's snapshot, the day shows both once; without it, this file's row is
/// kept, the left-out words said, never added twice.
#[test]
fn a_merge_back_counts_each_word_once_or_says_what_is_left_out() {
    for evicted in [false, true] {
        let mut clock = Clock(0);
        let mut o = start(0, &mut clock);
        let mut a = fork(&mut o, &mut clock);
        let mut b = fork(&mut a, &mut clock);
        write(&mut a, 1, 10, &mut clock);
        write(&mut b, 1, 20, &mut clock);
        let (mut y, _) = merge(&b, &a, 30, &mut clock);
        if evicted {
            churn(&mut y, 5, 4, &mut clock);
        }
        let (z, notices) = merge(&a, &y, y.count, &mut clock);
        if evicted {
            assert_eq!(shows(&z, 1), 10);
            assert!(left_out(&notices));
        } else {
            assert_eq!(shows(&z, 1), 30);
        }
    }
}

/// A row of `day(d)` written at `at`: the totals `(count, baseline)` and Books 1 and 5
/// (`None`: not on the row); baselines left out with `legacy`.
fn row(
    d: i64,
    at: &str,
    total: (i64, i64),
    books: [Option<(i64, i64)>; 2],
    legacy: bool,
) -> ProgressSnapshotFile {
    let on: Vec<(u64, (i64, i64))> = [1u64, 5]
        .into_iter()
        .zip(books)
        .filter_map(|(id, b)| Some((id, b?)))
        .collect();
    ProgressSnapshotFile {
        file_id: 70 + d as u64,
        created_at: at.into(),
        updated_at: at.into(),
        day: day(d),
        total_word_count: total.0,
        total_char_count: None,
        book_item_ids: on.iter().map(|(id, _)| *id).collect(),
        book_word_counts: on.iter().map(|(_, (c, _))| *c).collect(),
        counting_rule: 2,
        baseline_word_count: (!legacy).then_some(total.1),
        baseline_book_word_counts: if legacy {
            Vec::new()
        } else {
            on.iter().map(|(_, (_, b))| *b).collect()
        },
    }
}

/// `f` with its rows of day `d` replaced by `new` (nothing: none), then saved.
fn set_day(f: &mut File, d: i64, new: Option<ProgressSnapshotFile>, clock: &mut Clock) {
    let at = clock.tick();
    f.b.progress_snapshots.retain(|r| r.day != day(d));
    if let Some(mut r) = new {
        r.updated_at = at.clone();
        f.b.progress_snapshots.push(r);
    }
    set_text(&mut f.b, f.scene, &format!("Written at {at}.\n"));
    f.b = saved(std::mem::replace(&mut f.b, project()), &at);
}

/// What `f` shows on day `d` for the totals and Books 1 and 5 (`None`: the day's row
/// holds no such Book).
fn shows_all(f: &File, d: i64) -> (i64, Option<i64>, Option<i64>) {
    let days = days_of(&f.b.progress_snapshots);
    let row = &days[&day(d)];
    let by_position: Vec<i64> = row
        .book_item_ids
        .iter()
        .map(|b| shown(&days, &day(d), Series::Book(*b)))
        .collect();
    (
        shown(&days, &day(d), Series::Total),
        by_position.first().copied(),
        by_position.get(1).copied(),
    )
}

/// The common state's row of a day showed 5 words in Book 5. This file's row of that
/// day no longer holds the Book (its words gone from it here, or the Book removed);
/// the copy's shows 15 in it, or still 5 while it wrote in Book 1. The Book shows the
/// copy's whole day, its 5 words from before the two parted included, whichever file
/// is this project.
#[test]
fn a_book_one_row_no_longer_holds_shows_the_other_rows_whole_day() {
    for (copy_book5, copy_book1, expected_book5) in [(50, 60, 15), (40, 64, 5)] {
        let mut clock = Clock(0);
        let mut a = start(0, &mut clock);
        let at = clock.tick();
        set_day(
            &mut a,
            1,
            Some(row(
                1,
                &at,
                (100, 95),
                [Some((60, 60)), Some((40, 35))],
                false,
            )),
            &mut clock,
        );
        let mut b = fork(&mut a, &mut clock);
        let at = clock.tick();
        set_day(
            &mut a,
            1,
            Some(row(1, &at, (103, 95), [Some((63, 60)), None], false)),
            &mut clock,
        );
        let at = clock.tick();
        set_day(
            &mut b,
            1,
            Some(row(
                1,
                &at,
                (copy_book1 + copy_book5, 95),
                [Some((copy_book1, 60)), Some((copy_book5, 35))],
                false,
            )),
            &mut clock,
        );
        for (x, y) in [(&a, &b), (&b, &a)] {
            let (_, book1, book5) = shows_all(&merge(x, y, 0, &mut clock).0, 1);
            let mut books = [book1, book5];
            books.sort();
            let mine = 3;
            let theirs = copy_book1 - 60;
            let mut expected = [Some(mine + theirs), Some(expected_book5)];
            expected.sort();
            assert_eq!(books, expected, "copy Book 5 at {copy_book5}");
        }
    }
}

/// Rows written before every row carried a baseline, on both sides, each day measured
/// from the day before: the shared day shows what both wrote on it, and keeps the next
/// day as it was.
#[test]
fn rows_with_no_baselines_are_joined_by_what_each_shows() {
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    let at = clock.tick();
    set_day(
        &mut a,
        1,
        Some(row(1, &at, (100, 0), [None, None], true)),
        &mut clock,
    );
    let mut b = fork(&mut a, &mut clock);
    let at = clock.tick();
    set_day(
        &mut a,
        2,
        Some(row(2, &at, (130, 0), [None, None], true)),
        &mut clock,
    );
    let at = clock.tick();
    set_day(
        &mut b,
        2,
        Some(row(2, &at, (110, 0), [None, None], true)),
        &mut clock,
    );
    for (x, y) in [(&a, &b), (&b, &a)] {
        let m = merge(x, y, 140, &mut clock).0;
        assert_eq!(shows(&m, 2), 30 + 10);
        assert_eq!(
            shows(&m, 1),
            0,
            "a first row with no baseline shows nothing"
        );
    }
}

// ── Random forests of files ─────────────────────────────────────────────────────

#[derive(Clone, Debug)]
enum Op {
    /// Words written in a file, on the current day.
    Write(usize, i64),
    /// The next day.
    NextDay,
    /// A copy of a file, for another computer (up to four files).
    Fork(usize),
    /// The second file brought into the first.
    Merge(usize, usize),
    /// Snapshots of a file pushed out: copies of it written, a word typed in each on a
    /// day of its own, and each brought back.
    Churn(usize),
}

fn op() -> impl proptest::strategy::Strategy<Value = Op> {
    use proptest::prelude::*;
    prop_oneof![
        5 => (0usize..4, 1i64..40).prop_map(|(f, w)| Op::Write(f, w)),
        2 => Just(Op::NextDay),
        3 => (0usize..4).prop_map(Op::Fork),
        4 => (0usize..4, 0usize..4).prop_map(|(a, b)| Op::Merge(a, b)),
        1 => (0usize..4).prop_map(Op::Churn),
    ]
}

/// A file of the forest: the file, the writes it holds (by number), and the days a
/// merge said it left the copy's count of out.
#[derive(Clone)]
struct Held {
    file: File,
    writes: std::collections::BTreeSet<usize>,
    short: std::collections::BTreeSet<i64>,
}

fn day_of(key: &str) -> i64 {
    key[8..10].parse().unwrap()
}

/// No day shows more than the words written on it in the writes a file holds; every
/// day shows exactly that, but a day a merge said it left the copy's count of out
/// (there, at most that).
fn check(h: &Held, writes: &[(i64, i64)]) -> Result<(), proptest::test_runner::TestCaseError> {
    use proptest::prelude::*;
    let mut truth: BTreeMap<i64, i64> = BTreeMap::new();
    for w in &h.writes {
        let (d, words) = writes[*w];
        *truth.entry(d).or_default() += words;
    }
    let days = days_of(&h.file.b.progress_snapshots);
    for key in days.keys() {
        let d = day_of(key);
        let shows = shown(&days, key, Series::Total);
        let written = truth.get(&d).copied().unwrap_or(0);
        prop_assert!(shows <= written, "day {d} shows {shows}, {written} written");
        if !h.short.contains(&d) {
            prop_assert_eq!(shows, written, "day {} exact", d);
        }
    }
    Ok(())
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(
        std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(200)
    ))]

    /// Forks, writes, merges and snapshots pushed out, over up to four files: a day
    /// never shows a word twice, and shows every word written on it unless a merge said
    /// it could not count the copy's.
    #[test]
    fn a_forest_of_merges_never_counts_a_word_twice(
        ops in proptest::collection::vec(op(), 1..30),
    ) {
        forest(ops)?;
    }
}

/// Run `ops` on a forest that starts with one file, holding every file to [`check`]
/// after each.
fn forest(ops: Vec<Op>) -> Result<(), proptest::test_runner::TestCaseError> {
    let mut clock = Clock(0);
    let mut writes: Vec<(i64, i64)> = Vec::new();
    let mut today = 1i64;
    let mut forest = vec![Held {
        file: start(0, &mut clock),
        writes: Default::default(),
        short: Default::default(),
    }];
    let total = |h: &std::collections::BTreeSet<usize>, writes: &[(i64, i64)]| {
        h.iter().map(|w| writes[*w].1).sum::<i64>()
    };
    for op in ops {
        match op {
            Op::Write(f, words) => {
                let n = f % forest.len();
                write(&mut forest[n].file, today, words, &mut clock);
                writes.push((today, words));
                forest[n].writes.insert(writes.len() - 1);
            }
            Op::NextDay => today = (today + 1).min(19),
            Op::Fork(f) => {
                if forest.len() < 4 {
                    let n = f % forest.len();
                    let copy = fork(&mut forest[n].file, &mut clock);
                    let held = Held {
                        file: copy,
                        ..forest[n].clone()
                    };
                    forest.push(held);
                }
            }
            Op::Merge(a, b) => {
                let (a, b) = (a % forest.len(), b % forest.len());
                if a == b {
                    continue;
                }
                let writes_of: std::collections::BTreeSet<usize> =
                    forest[a].writes.union(&forest[b].writes).copied().collect();
                let count = total(&writes_of, &writes);
                let (file, notices) = merge(&forest[a].file, &forest[b].file, count, &mut clock);
                let mut short: std::collections::BTreeSet<i64> =
                    forest[a].short.union(&forest[b].short).copied().collect();
                for n in &notices {
                    if let Notice::DayKeptMine { day } = n {
                        short.insert(day_of(day));
                    }
                }
                forest[a] = Held {
                    file,
                    writes: writes_of,
                    short,
                };
            }
            Op::Churn(f) => {
                let n = f % forest.len();
                for _ in 0..3 {
                    let mut t = fork(&mut forest[n].file, &mut clock);
                    write(&mut t, 20, 1, &mut clock);
                    writes.push((20, 1));
                    let mut held_t = forest[n].writes.clone();
                    held_t.insert(writes.len() - 1);
                    let count = total(&held_t, &writes);
                    let (file, notices) = merge(&forest[n].file, &t, count, &mut clock);
                    for n2 in &notices {
                        if let Notice::DayKeptMine { day } = n2 {
                            forest[n].short.insert(day_of(day));
                        }
                    }
                    forest[n].file = file;
                    forest[n].writes = held_t;
                }
            }
        }
        for h in &forest {
            check(h, &writes)?;
        }
    }
    Ok(())
}

/// Found by the forest: two files that each took the other in, brought together again.
/// They have two latest states in common, and joining their day against either one
/// would count a word twice; the day keeps one row and says so.
#[test]
fn files_that_each_took_the_other_in_never_count_a_word_twice() {
    forest(vec![
        Op::Fork(0),
        Op::Fork(0),
        Op::Fork(0),
        Op::Churn(0),
        Op::Write(3, 1),
        Op::Merge(2, 0),
        Op::Merge(0, 3),
        Op::Merge(3, 2),
        Op::Merge(0, 3),
    ])
    .unwrap();
}

/// Found by the forest: a day both counted to the same figure, 6 words each, 3 of them
/// shared, with no snapshot of their latest common state left. The day keeps one row
/// and says the copy's words of it are not counted.
#[test]
fn equal_figures_with_no_common_snapshot_say_what_is_left_out() {
    forest(vec![
        Op::Churn(0),
        Op::Fork(0),
        Op::Churn(0),
        Op::Fork(0),
        Op::Write(1, 1),
        Op::Write(0, 1),
        Op::Churn(1),
        Op::Fork(3),
        Op::Merge(3, 1),
    ])
    .unwrap();
}
