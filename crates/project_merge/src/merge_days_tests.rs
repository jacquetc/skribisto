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
    /// The count of each Book the text holds, for the forests' writes (`write_in`).
    books: BTreeMap<u64, i64>,
    /// Whether the file holds a state its record does not name: Skribisto 3.6.2 saved it
    /// last, or its record was lost. This build puts the state it finds on record before
    /// it writes ([`found_here`]).
    found: bool,
}

/// A clock for the instants a test writes at, one second a tick. Ahead of the real one,
/// by which a merge stamps the row it starts its day again with
/// (`progress_management::merged`): every row is stamped in the order it is written.
struct Clock(i64);

impl Clock {
    fn tick(&mut self) -> String {
        self.0 += 1;
        (chrono::DateTime::parse_from_rfc3339("2030-09-01T00:00:00+00:00")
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
        books: BTreeMap::new(),
        found: false,
    }
}

/// `words` written on day `d` (fewer when negative), then recorded and saved: the
/// day's row goes on from where the day started; a day with no row starts at the
/// count before.
fn write(f: &mut File, d: i64, words: i64, clock: &mut Clock) {
    found_here(f, d);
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
                joined: Vec::new(),
            });
        }
    }
    f.count += words;
    // What was typed: the text moves with every write, as a writer's does.
    set_text(&mut f.b, f.scene, &format!("Written at {at}.\n"));
    f.b = saved(std::mem::replace(&mut f.b, project()), &at);
}

/// The state `f` was found in put on its record, as this build does before it writes over
/// it (`work_io::stamp_lineage`).
fn put_on_record(f: &mut File) {
    if std::mem::take(&mut f.found) {
        f.b.lineage.stamp(&lineage::state_fingerprint(&f.b), "");
    }
}

/// [`put_on_record`], and the row of day `d` taken over as this build's next record takes
/// it over: a day another rule counted keeps what it showed, and goes on from its count
/// (`record_progress_snapshot_uc::day_start`).
fn found_here(f: &mut File, d: i64) {
    put_on_record(f);
    let key = day(d);
    let before = f.b.progress_snapshots.clone();
    let days = days_of(&before);
    let showed = |s: Series| raw(&days, &key, s).unwrap_or(0).max(0) as i64;
    let row = f.b.progress_snapshots.iter_mut().find(|r| r.day == key);
    if let Some(row) = row.filter(|r| r.is_bare()) {
        row.counting_rule = 2;
        row.baseline_word_count = Some(row.total_word_count - showed(Series::Total));
        row.baseline_book_word_counts = row
            .book_item_ids
            .iter()
            .zip(&row.book_word_counts)
            .map(|(b, c)| c - showed(Series::Book(*b)))
            .collect();
    }
}

/// A copy of `f` written for another computer.
fn fork(f: &mut File, clock: &mut Clock) -> File {
    put_on_record(f);
    let at = clock.tick();
    let mut copy = f.b.clone();
    f.b.lineage.mark_copied_out("another computer", &at);
    let as_written = copy.clone();
    copy.lineage.share(&as_written, "another computer", &at);
    File {
        b: copy,
        count: f.count,
        scene: if f.scene >= 5 { 2 } else { f.scene + 1 },
        books: f.books.clone(),
        found: false,
    }
}

/// `a` and `b` brought together, as `apply_copy_merge` seals it; `count` is what the
/// merged text holds. Also the notices.
fn merge(a: &File, b: &File, count: i64, clock: &mut Clock) -> (File, Vec<Notice>) {
    let (file, notices, _) = merge_on(a, b, count, None, clock);
    (file, notices)
}

/// [`merge`], today's row started again on the merged text before it is sealed, when
/// `today` is given, as `apply_copy_merge` does (`progress_management::merged`). The
/// text's own Books are not the forests' (`BOOKS`): `books`, each Book's count in the
/// merged text, are put on the row as the count would put them (those that hold words,
/// or that today's row held), each keeping what it showed. Also the Books put on the
/// row that today's row did not hold: the count starts them from nothing.
fn merge_on(
    a: &File,
    b: &File,
    count: i64,
    today: Option<(chrono::NaiveDate, &BTreeMap<u64, i64>)>,
    clock: &mut Clock,
) -> (File, Vec<Notice>, Vec<u64>) {
    let at = clock.tick();
    let mut merged = run(&a.b, &b.b, &[]);
    let mut from_nothing = Vec::new();
    if let Some((date, books)) = today {
        let before = merged.bundle.progress_snapshots.clone();
        let before = days_of(&before);
        let key = format!("{date}T00:00:00+00:00");
        progress_management::merged::start_day_again(&mut merged.bundle, date).unwrap();
        let row = merged
            .bundle
            .progress_snapshots
            .iter_mut()
            .find(|r| r.day == key)
            .unwrap();
        assert!(row.book_item_ids.iter().all(|b| !books.contains_key(b)));
        if !books.is_empty() {
            // The forests' text is their Books' words.
            let showed = raw(&before, &key, Series::Total).unwrap_or(0);
            let total: i64 = books.values().sum();
            row.total_word_count = total;
            row.baseline_word_count = Some(i64::try_from(i128::from(total) - showed).unwrap());
        }
        for (book, count) in books {
            let showed = raw(&before, &key, Series::Book(*book));
            if *count == 0 && showed.is_none() {
                continue;
            }
            if showed.is_none() {
                from_nothing.push(*book);
            }
            let showed = showed.unwrap_or(0);
            row.book_item_ids.push(*book);
            row.book_word_counts.push(*count);
            row.baseline_book_word_counts
                .push(i64::try_from(i128::from(*count) - showed).unwrap());
        }
    }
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
            books: a.books.clone(),
            found: false,
        },
        merged.plan.notices,
        from_nothing,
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
/// over a common row of 1000 from 1000, different words (each file writes its own
/// scene). The day shows the 100 words, whichever file is this project. (Had the two
/// written the same 50 words, it would show 100 all the same: a count cannot tell.)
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

/// `a` and `b` brought together as a merge did before rows carried what a day was
/// joined from: a day is joined from a snapshot only ([`PARTS_IGNORED`]).
fn merge_without_parts(a: &File, b: &File, count: i64, clock: &mut Clock) -> (File, Vec<Notice>) {
    PARTS_IGNORED.set(true);
    let out = merge(a, b, count, clock);
    PARTS_IGNORED.set(false);
    out
}

/// `f` with the parts of its rows taken out, and nothing else: a file edited by hand. (A
/// build that knows no parts takes the baselines out with them: [`saved_by_3_6_2`].)
fn parts_taken_out(f: &mut File, clock: &mut Clock) {
    let at = clock.tick();
    for row in &mut f.b.progress_snapshots {
        row.joined.clear();
    }
    f.b = saved(std::mem::replace(&mut f.b, project()), &at);
}

/// The parts of `f`'s row of day `d`, by state.
fn parts(f: &File, d: i64) -> BTreeMap<String, i64> {
    days_of(&f.b.progress_snapshots)[&day(d)]
        .joined
        .iter()
        .map(|p| (p.state.clone(), p.words))
        .collect()
}

/// Three computers: A wrote 10 on a day, B 20 and C 30, each from the same state.
/// A with B shows 30, A with C 40, and the two results together 60, A's 10 once.
///
/// Once the state A was in when both took it has no snapshot left in either file, the
/// day is joined all the same from what each row says it was joined from: both name
/// A's state, and what it showed, 10. Without that (a merge reading snapshots only),
/// the day keeps this file's 30 and says the copy's words of the day are not counted.
/// Never 70.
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
        let a_state = lineage::state_fingerprint(&a.b);
        assert_eq!(parts(&x, 1).get(&a_state), Some(&10));
        assert_eq!(parts(&y, 1).get(&a_state), Some(&10));
        if evicted {
            churn(&mut x, 5, 4, &mut clock);
            churn(&mut y, 6, 4, &mut clock);
            let (z, notices) = merge_without_parts(&x, &y, x.count + y.count - 10, &mut clock);
            assert_eq!(
                shows(&z, 1),
                30,
                "the snapshot is gone: the copy's left out"
            );
            assert!(left_out(&notices));
        }
        let (z, notices) = merge(&x, &y, x.count + y.count - 10, &mut clock);
        assert_eq!(shows(&z, 1), 60);
        assert!(!left_out(&notices));
    }
}

/// The three computers, the snapshot of A's state gone, and the parts left out of a
/// row by a build that does not know them. One row still naming A's state is enough:
/// both files were in it. With neither naming it, the day keeps this file's row and
/// says so, as a merge reading snapshots only does: never a word twice.
#[test]
fn parts_a_row_lacks_are_never_guessed() {
    for dropped in [[true, false], [false, true], [true, true]] {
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
        churn(&mut x, 5, 4, &mut clock);
        churn(&mut y, 6, 4, &mut clock);
        if dropped[0] {
            parts_taken_out(&mut x, &mut clock);
        }
        if dropped[1] {
            parts_taken_out(&mut y, &mut clock);
        }
        let (z, notices) = merge(&x, &y, x.count + y.count - 10, &mut clock);
        if dropped == [true, true] {
            assert_eq!(shows(&z, 1), 30, "this file's figure, the copy's left out");
            assert!(left_out(&notices));
        } else {
            assert_eq!(shows(&z, 1), 60, "{dropped:?}");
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

/// The same pair merged again, the copy having written 5 more that day since, the
/// result's snapshot of the copy's state gone: the part naming that state says what it
/// showed (20), and the day shows 35. Before rows carried parts: 30, and the notice.
#[test]
fn a_pair_merged_again_after_the_copy_wrote_more_counts_it_once() {
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    write(&mut a, 1, 10, &mut clock);
    write(&mut b, 1, 20, &mut clock);
    let (mut x, _) = merge(&a, &b, 30, &mut clock);
    churn(&mut x, 5, 4, &mut clock);
    write(&mut b, 1, 5, &mut clock);
    let (z, notices) = merge_without_parts(&x, &b, x.count + 5, &mut clock);
    assert_eq!(shows(&z, 1), 30);
    assert!(left_out(&notices));
    for (p, q) in [(&x, &b), (&b, &x)] {
        let (z, notices) = merge(p, q, x.count + 5, &mut clock);
        assert_eq!(shows(&z, 1), 35);
        assert!(!left_out(&notices));
    }
}

/// A file that took the other's state in, brought together with that other again:
/// the day shows both once, with the state's snapshot or, once it is gone, from the
/// part naming it, which the merged file's row carries and the other's plain row does
/// not. A merge reading snapshots only keeps this file's row then, and says so.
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
            // Still in the state the other took in, its own rows say what it showed.
            let (z, notices) = merge_without_parts(&a, &y, y.count, &mut clock);
            assert_eq!(shows(&z, 1), 30);
            assert!(!left_out(&notices));
        }
        let mut later = a.clone();
        write(&mut later, 7, 1, &mut clock);
        if evicted {
            let (z, notices) = merge_without_parts(&later, &y, y.count + 1, &mut clock);
            assert_eq!(shows(&z, 1), 10);
            assert!(left_out(&notices));
        }
        assert!(
            parts(&later, 1).is_empty(),
            "a row a record wrote has no part"
        );
        for (p, q) in [(&a, &y), (&y, &a), (&later, &y), (&y, &later)] {
            let (z, notices) = merge(p, q, y.count, &mut clock);
            assert_eq!(shows(&z, 1), 30);
            assert!(!left_out(&notices));
        }
    }
}

/// Joined several times: B and C each joined into A's line in turn (the day's row of
/// the result carries the parts of the first join among its own), and D into a copy
/// of A made before. With every snapshot of A's state gone, and the parts left out of
/// D's line by a build that does not know them, the part naming A's state that the
/// row of A's line carried over from its first join is the one that says what A's row
/// showed: 10 + 20 + 30 + 40.
#[test]
fn a_part_carried_from_an_earlier_join_joins_the_day() {
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    let mut c = fork(&mut a, &mut clock);
    let mut d = fork(&mut a, &mut clock);
    write(&mut a, 1, 10, &mut clock);
    let a_state = lineage::state_fingerprint(&a.b);
    let a2 = fork(&mut a, &mut clock);
    write(&mut b, 1, 20, &mut clock);
    write(&mut c, 1, 30, &mut clock);
    write(&mut d, 1, 40, &mut clock);
    let (x, _) = merge(&a, &b, 30, &mut clock);
    let (mut x, _) = merge(&x, &c, 60, &mut clock);
    assert_eq!(shows(&x, 1), 60);
    assert_eq!(parts(&x, 1).get(&a_state), Some(&10), "carried over");
    let (mut y, _) = merge(&a2, &d, 50, &mut clock);
    churn(&mut x, 5, 4, &mut clock);
    churn(&mut y, 6, 4, &mut clock);
    parts_taken_out(&mut y, &mut clock);
    let (z, notices) = merge(&x, &y, x.count + y.count - 10, &mut clock);
    assert_eq!(shows(&z, 1), 100);
    assert!(!left_out(&notices));
}

/// A day joined on the day of the merge is started again on the merged text, as a
/// merge applied starts it (`progress_management::merged`): the row it writes keeps
/// what the day was joined from, and a later merge with the snapshot gone still joins
/// the day from it.
#[test]
fn a_day_started_again_by_its_merge_keeps_what_it_was_joined_from() {
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    let mut c = fork(&mut a, &mut clock);
    write(&mut a, 1, 10, &mut clock);
    let a_state = lineage::state_fingerprint(&a.b);
    let a2 = fork(&mut a, &mut clock);
    write(&mut b, 1, 20, &mut clock);
    write(&mut c, 1, 30, &mut clock);
    let today = chrono::NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
    let none = BTreeMap::new();
    let (mut x, _, _) = merge_on(&a, &b, 30, Some((today, &none)), &mut clock);
    let (mut y, _, _) = merge_on(&a2, &c, 40, Some((today, &none)), &mut clock);
    assert_eq!((shows(&x, 1), shows(&y, 1)), (30, 40));
    assert_eq!(parts(&x, 1).get(&a_state), Some(&10));
    assert_eq!(parts(&y, 1).get(&a_state), Some(&10));
    churn(&mut x, 5, 4, &mut clock);
    churn(&mut y, 6, 4, &mut clock);
    let (z, notices) = merge(&x, &y, x.count + y.count - 10, &mut clock);
    assert_eq!(shows(&z, 1), 60);
    assert!(!left_out(&notices));
}

/// Words written on a joined day after the join are this file's own, on top of every
/// part the row carries: A with B (30), 5 more there that day, and 15 taken out; then
/// A's copy with C (40), every snapshot of A's state gone. The day shows
/// 30 + 5 − 15 + 40 − 10 = 50, A's 10 once. A row may show less than a part it
/// carries (words taken out since), which is no fault: the part says what its state's
/// row showed, and the row holds that and what was written since.
#[test]
fn words_written_on_a_joined_day_after_the_join_count_once() {
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    let mut c = fork(&mut a, &mut clock);
    write(&mut a, 1, 10, &mut clock);
    let a2 = fork(&mut a, &mut clock);
    write(&mut b, 1, 20, &mut clock);
    write(&mut c, 1, 30, &mut clock);
    let (mut x, _) = merge(&a, &b, 30, &mut clock);
    write(&mut x, 1, 5, &mut clock);
    write(&mut x, 1, -15, &mut clock);
    assert_eq!(shows(&x, 1), 20);
    let (mut y, _) = merge(&a2, &c, 40, &mut clock);
    churn(&mut x, 5, 4, &mut clock);
    churn(&mut y, 6, 4, &mut clock);
    for (p, q) in [(&x, &y), (&y, &x)] {
        let (z, notices) = merge(p, q, x.count + y.count - 10, &mut clock);
        assert_eq!(shows(&z, 1), 50);
        assert!(!left_out(&notices));
    }
}

/// The common state of a join is named on its row too. A wrote 10 and was copied to
/// B, C and P; B (20) and C (30) were joined on another computer over A's state, and P
/// wrote 40. Brought together, the two were last in A's state, which neither file was
/// in when a day was joined, only the join's common state: its part, the snapshot gone,
/// says it showed 10. 60 + 50 − 10 = 100.
#[test]
fn the_common_state_of_an_earlier_join_is_named_by_its_part() {
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    write(&mut a, 1, 10, &mut clock);
    let a_state = lineage::state_fingerprint(&a.b);
    let mut b = fork(&mut a, &mut clock);
    let mut c = fork(&mut a, &mut clock);
    let mut p = fork(&mut a, &mut clock);
    write(&mut b, 1, 20, &mut clock);
    write(&mut c, 1, 30, &mut clock);
    write(&mut p, 1, 40, &mut clock);
    let (mut x, _) = merge(&b, &c, 60, &mut clock);
    assert_eq!(shows(&x, 1), 60);
    assert_eq!(parts(&x, 1).get(&a_state), Some(&10));
    churn(&mut x, 5, 4, &mut clock);
    churn(&mut p, 6, 4, &mut clock);
    for (m, o) in [(&x, &p), (&p, &x)] {
        let (z, notices) = merge(m, o, x.count + p.count - 10, &mut clock);
        assert_eq!(shows(&z, 1), 100);
        assert!(!left_out(&notices));
    }
}

/// Both files hold a join of the same day, made from different states: A's line with
/// B, and A's copy, which wrote 5 more first, with C. Only the first names the state
/// the two were last in together (A's, at 10); the second names A's copy's later state
/// and the one before the lines parted. That one part is enough: 30 + 45 − 10 = 65.
#[test]
fn different_joins_of_one_day_are_joined_from_the_part_naming_the_common_state() {
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    let mut c = fork(&mut a, &mut clock);
    write(&mut a, 1, 10, &mut clock);
    let a_state = lineage::state_fingerprint(&a.b);
    let mut a2 = fork(&mut a, &mut clock);
    write(&mut a2, 1, 5, &mut clock);
    write(&mut b, 1, 20, &mut clock);
    write(&mut c, 1, 30, &mut clock);
    let (mut x, _) = merge(&a, &b, 30, &mut clock);
    let (mut y, _) = merge(&a2, &c, 45, &mut clock);
    assert!(parts(&x, 1).contains_key(&a_state));
    assert!(!parts(&y, 1).contains_key(&a_state));
    churn(&mut x, 5, 4, &mut clock);
    churn(&mut y, 6, 4, &mut clock);
    for (p, q) in [(&x, &y), (&y, &x)] {
        let (z, notices) = merge(p, q, x.count + y.count - 10, &mut clock);
        assert_eq!(shows(&z, 1), 65);
        assert!(!left_out(&notices));
    }
}

/// `b` with every item numbered `by` more, as a load and a save may number them: the
/// same project, the same state (a state's name restates ids by place).
fn shift_items(b: &mut WorkBundle, by: u64) {
    let shift = |id: &mut u64| *id += by;
    for bb in &mut b.binders {
        bb.binder.item_order.iter_mut().for_each(shift);
        for it in &mut bb.items {
            let item = &mut it.item;
            shift(&mut item.file_id);
            item.reference_ids.iter_mut().for_each(shift);
            item.point_of_view_ids.iter_mut().for_each(shift);
            item.book_ids.iter_mut().for_each(shift);
        }
    }
    for t in &mut b.trash_infos {
        t.trashed_binder_item.iter_mut().for_each(shift);
    }
    for p in &mut b.paces {
        p.book_item.iter_mut().for_each(shift);
        for ms in &mut p.milestones {
            ms.target_item.iter_mut().for_each(shift);
        }
    }
    for row in &mut b.progress_snapshots {
        row.book_item_ids.iter_mut().for_each(shift);
        for part in &mut row.joined {
            part.book_item_ids.iter_mut().for_each(shift);
        }
    }
}

/// The three computers writing in a Book, the copy's file numbering its items otherwise
/// than this one: a part's Books are the merge's numbering like the row's, and the Book
/// shows 60 as the totals do.
#[test]
fn a_parts_books_are_read_in_the_merges_numbering() {
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    let mut c = fork(&mut a, &mut clock);
    write_in(&mut a, 1, 1, 10, &mut clock);
    let a2 = fork(&mut a, &mut clock);
    write_in(&mut b, 1, 1, 20, &mut clock);
    write_in(&mut c, 1, 1, 30, &mut clock);
    let (mut x, _) = merge(&a, &b, 30, &mut clock);
    let (mut y, _) = merge(&a2, &c, 40, &mut clock);
    churn(&mut x, 5, 4, &mut clock);
    churn(&mut y, 6, 4, &mut clock);
    let named = lineage::state_fingerprint(&y.b);
    shift_items(&mut y.b, 100);
    assert_eq!(lineage::state_fingerprint(&y.b), named, "the same state");
    for (p, q) in [(&x, &y), (&y, &x)] {
        let (z, notices) = merge(p, q, x.count + y.count - 10, &mut clock);
        assert!(!left_out(&notices));
        let days = days_of(&z.b.progress_snapshots);
        let row = days[&day(1)];
        assert_eq!(shows(&z, 1), 60);
        assert_eq!(row.book_item_ids.len(), 1);
        assert_eq!(
            raw(&days, &day(1), Series::Book(row.book_item_ids[0])),
            Some(60)
        );
    }
}

/// Parts that do not hold together are not read: the two rows' parts naming the common
/// state say different figures (a file edited by hand), or the part's Book lists do not
/// line up. The day keeps this file's row and says so, as with no part.
#[test]
fn parts_that_disagree_are_never_read() {
    for spoil in 0..3 {
        let mut clock = Clock(0);
        let mut a = start(0, &mut clock);
        let mut b = fork(&mut a, &mut clock);
        let mut c = fork(&mut a, &mut clock);
        write(&mut a, 1, 10, &mut clock);
        let a_state = lineage::state_fingerprint(&a.b);
        let a2 = fork(&mut a, &mut clock);
        write(&mut b, 1, 20, &mut clock);
        write(&mut c, 1, 30, &mut clock);
        let (mut x, _) = merge(&a, &b, 30, &mut clock);
        let (mut y, _) = merge(&a2, &c, 40, &mut clock);
        churn(&mut x, 5, 4, &mut clock);
        churn(&mut y, 6, 4, &mut clock);
        let at = clock.tick();
        let row =
            y.b.progress_snapshots
                .iter_mut()
                .find(|r| r.day == day(1))
                .unwrap();
        let part = row.joined.iter_mut().find(|p| p.state == a_state).unwrap();
        match spoil {
            0 => part.words = 11,
            1 => part.book_word_counts.push(3),
            _ => {
                part.book_item_ids = vec![1, 1];
                part.book_word_counts = vec![0, 0];
            }
        }
        if spoil > 0 {
            // Only one row names the state: the spoiled one.
            let row =
                x.b.progress_snapshots
                    .iter_mut()
                    .find(|r| r.day == day(1))
                    .unwrap();
            row.joined.retain(|p| p.state != a_state);
        }
        x.b = saved(std::mem::replace(&mut x.b, project()), &at);
        y.b = saved(std::mem::replace(&mut y.b, project()), &at);
        let (z, notices) = merge(&x, &y, x.count + y.count - 10, &mut clock);
        assert_eq!(shows(&z, 1), 30, "spoiled {spoil}");
        assert!(left_out(&notices), "spoiled {spoil}");
    }
}

/// A joined row's parts: one for each state the join read (this file's, the copy's and
/// the common state's), each saying what that state's row of the day showed, totals and
/// Books; and those the rows carried, a name two of them say differently left out.
#[test]
fn a_join_writes_the_parts_it_was_made_from() {
    let at = "2026-08-01T10:00:00+00:00";
    let (a, b) = three_rows(
        row(1, at, (60, 50), [Some((40, 35)), Some((20, 15))], false),
        row(1, at, (63, 50), [Some((43, 35)), Some((20, 15))], false),
        row(1, at, (75, 50), [Some((40, 35)), Some((35, 15))], false),
    );
    let (mine_state, other_state) = (
        lineage::state_fingerprint(&a.b),
        lineage::state_fingerprint(&b.b),
    );
    let m = run(&a.b, &b.b, &[]);
    let joined = &days_of(&m.bundle.progress_snapshots)[&day(1)].joined;
    let base = joined
        .iter()
        .find(|p| p.state != mine_state && p.state != other_state)
        .expect("the common state's part");
    let part = |state: &str| joined.iter().find(|p| p.state == state).unwrap().clone();
    assert_eq!(joined.len(), 3);
    let (one, five) = (
        part(&mine_state).book_item_ids[0],
        part(&mine_state).book_item_ids[1],
    );
    let expect = |state: &str, words: i64, books: [i64; 2]| JoinedPart {
        state: state.to_string(),
        words,
        book_item_ids: vec![one, five],
        book_word_counts: books.to_vec(),
    };
    assert_eq!(part(&mine_state), expect(&mine_state, 13, [8, 5]));
    assert_eq!(part(&other_state), expect(&other_state, 25, [5, 20]));
    assert_eq!(base.clone(), expect(&base.state, 10, [5, 5]));

    // Carried parts: one kept, one said two ways left out, one of this join's own
    // states said otherwise by a carried part read off its row instead.
    let carried = |state: &str, words: i64| JoinedPart {
        state: state.to_string(),
        words,
        book_item_ids: vec![],
        book_word_counts: vec![],
    };
    let mut mine_rows = a.b.progress_snapshots.clone();
    let mut theirs_rows = b.b.progress_snapshots.clone();
    let first = "0000000000000000000000000000000a";
    let second = "0000000000000000000000000000000b";
    for r in mine_rows.iter_mut().filter(|r| r.day == day(1)) {
        r.joined = vec![
            carried(first, 1),
            carried(second, 2),
            carried(&other_state, 99),
        ];
    }
    for r in theirs_rows.iter_mut().filter(|r| r.day == day(1)) {
        r.joined = vec![carried(first, 1), carried(second, 3)];
    }
    let parts = parts_of_join(
        &day(1),
        (&mine_state, &days_of(&mine_rows)),
        (&other_state, &days_of(&theirs_rows)),
        None,
        [days_of(&mine_rows)[&day(1)], days_of(&theirs_rows)[&day(1)]],
        &BTreeMap::new(),
    );
    let names: Vec<&str> = parts.iter().map(|p| p.state.as_str()).collect();
    assert!(names.contains(&first));
    assert!(!names.contains(&second), "said two ways");
    assert_eq!(
        parts.iter().find(|p| p.state == other_state).unwrap().words,
        25,
        "read off its row"
    );

    // Never more than the cap: this join's own parts first, then those of the states a
    // file still to come is likeliest to have parted from.
    for r in mine_rows.iter_mut().filter(|r| r.day == day(1)) {
        r.joined = (0..16).map(|n| carried(&format!("{n:032x}"), n)).collect();
    }
    let last = format!("{:032x}", 15);
    let parts = parts_of_join(
        &day(1),
        (&mine_state, &days_of(&mine_rows)),
        (&other_state, &days_of(&theirs_rows)),
        None,
        [days_of(&mine_rows)[&day(1)], days_of(&theirs_rows)[&day(1)]],
        &BTreeMap::from([(last.as_str(), (2, 1)), (first, (1, 1))]),
    );
    assert_eq!(parts.len(), JoinedPart::CAP);
    for state in [&mine_state, &other_state, &last] {
        assert!(parts.iter().any(|p| p.state == *state), "{state}");
    }

    // A row holding more parts than a join writes, or parts that cannot be read, hands
    // none of them on.
    let handed_on = |joined: Vec<JoinedPart>| {
        let mut rows = a.b.progress_snapshots.clone();
        for r in rows.iter_mut().filter(|r| r.day == day(1)) {
            r.joined = joined.clone();
        }
        let none = b.b.progress_snapshots.clone();
        parts_of_join(
            &day(1),
            (&mine_state, &days_of(&rows)),
            (&other_state, &days_of(&none)),
            None,
            [days_of(&rows)[&day(1)], days_of(&none)[&day(1)]],
            &BTreeMap::new(),
        )
        .len()
    };
    let many = (0..17).map(|n| carried(&format!("{n:032x}"), n)).collect();
    assert_eq!(handed_on(many), 2);
    let books = |ids: Vec<u64>, counts: Vec<i64>| JoinedPart {
        book_item_ids: ids,
        book_word_counts: counts,
        ..carried(first, 5)
    };
    assert_eq!(handed_on(vec![books(vec![one], vec![5])]), 3);
    for bad in [
        books(vec![0], vec![5]),
        books(vec![one, one], vec![2, 3]),
        books(vec![one], vec![2, 3]),
    ] {
        assert_eq!(handed_on(vec![bad]), 2);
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
        joined: Vec::new(),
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

/// A Book the copy began that day (15 words in Book 5, which neither the common state
/// nor this file holds) while this file wrote 3 in Book 1: the Book shows the copy's 15
/// and is put on the row, Book 1 shows 3, the totals 18, whichever file is this project.
#[test]
fn a_book_only_one_row_holds_since_the_common_state_shows_that_rows_day() {
    let at = "2026-08-01T10:00:00+00:00";
    let (a, b) = three_rows(
        row(1, at, (60, 60), [Some((60, 60)), None], false),
        row(1, at, (63, 60), [Some((63, 60)), None], false),
        row(1, at, (75, 60), [Some((60, 60)), Some((15, 0))], false),
    );
    for (x, y) in [(&a, &b), (&b, &a)] {
        let ((total, books), notices) = day_one(x, y);
        assert_eq!(total, 18);
        assert_eq!(books, BTreeMap::from([(1, 3), (5, 15)]));
        assert!(!left_out(&notices));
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

/// The two Books of the forests.
const BOOKS: [u64; 2] = [1, 5];

/// `words` written in `book` on day `d` (taken out when negative), then recorded and
/// saved, as `write` does, the row holding every Book the text holds: a Book the day's
/// row does not hold yet starts from its count on the latest row.
fn write_in(f: &mut File, d: i64, book: u64, words: i64, clock: &mut Clock) {
    found_here(f, d);
    let at = clock.tick();
    let key = day(d);
    let before = f.books.get(&book).copied().unwrap_or(0);
    // A Book the day's row does not hold is measured from its count on the latest row,
    // nothing when that row does not hold it either (taken out, or never there).
    let last = days_of(&f.b.progress_snapshots)
        .values()
        .next_back()
        .and_then(|r| held(r, Series::Book(book)))
        .map_or(0, |(c, _)| c);
    match f.b.progress_snapshots.iter_mut().find(|r| r.day == key) {
        Some(row) => {
            row.total_word_count += words;
            row.updated_at = at.clone();
            match row.book_item_ids.iter().position(|b| *b == book) {
                Some(n) => row.book_word_counts[n] += words,
                None => {
                    row.book_item_ids.push(book);
                    row.book_word_counts.push(before + words);
                    row.baseline_book_word_counts.push(last);
                }
            }
        }
        None => {
            let mut books = f.books.clone();
            books.entry(book).or_insert(0);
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
                book_item_ids: books.keys().copied().collect(),
                book_word_counts: books
                    .iter()
                    .map(|(b, c)| if *b == book { c + words } else { *c })
                    .collect(),
                counting_rule: 2,
                baseline_word_count: Some(f.count),
                baseline_book_word_counts: books.values().copied().collect(),
                joined: Vec::new(),
            });
        }
    }
    f.count += words;
    f.books.insert(book, before + words);
    set_text(&mut f.b, f.scene, &format!("Written at {at}.\n"));
    f.b = saved(std::mem::replace(&mut f.b, project()), &at);
}

/// `book` taken out of the text on day `d`, every word of it: off the day's row, and
/// its words off the totals.
fn remove_book(f: &mut File, d: i64, book: u64, clock: &mut Clock) -> i64 {
    found_here(f, d);
    let at = clock.tick();
    let key = day(d);
    let words = -f.books.remove(&book).unwrap_or(0);
    match f.b.progress_snapshots.iter_mut().find(|r| r.day == key) {
        Some(row) => {
            row.total_word_count += words;
            row.updated_at = at.clone();
            if let Some(n) = row.book_item_ids.iter().position(|b| *b == book) {
                row.book_item_ids.remove(n);
                row.book_word_counts.remove(n);
                if row.baseline_book_word_counts.len() > n {
                    row.baseline_book_word_counts.remove(n);
                }
            }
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
                book_item_ids: f.books.keys().copied().collect(),
                book_word_counts: f.books.values().copied().collect(),
                counting_rule: 2,
                baseline_word_count: Some(f.count),
                baseline_book_word_counts: f.books.values().copied().collect(),
                joined: Vec::new(),
            });
        }
    }
    f.count += words;
    set_text(&mut f.b, f.scene, &format!("Written at {at}.\n"));
    f.b = saved(std::mem::replace(&mut f.b, project()), &at);
    words
}

#[derive(Clone, Debug)]
enum Op {
    /// Words written in a file, in one of the two Books, on the current day; taken
    /// out when negative (at most what the file may take out: `Held::own`).
    Write(usize, usize, i64),
    /// The same write made in two files: the same words written on both sides (one
    /// write, held by both).
    Shared(usize, usize, usize, i64),
    /// A Book taken out of a file's text, every word of it (when the file may take
    /// them all out: `Held::own`).
    RemoveBook(usize, usize),
    /// The next day.
    NextDay,
    /// A copy of a file, for another computer (up to four files).
    Fork(usize),
    /// The second file brought into the first.
    Merge(usize, usize),
    /// Snapshots of a file pushed out: copies of it written, a word typed in each,
    /// and each brought back.
    Churn(usize),
    /// The same, by hand: a file put in two places, with no mark in either.
    Duplicate(usize),
    /// A copy of the first file, for the computer that has the second, in whose place it is
    /// put.
    Send(usize, usize),
    /// A file written to a single file (or a folder) and read back.
    Through(usize, bool),
    /// A file opened and saved by Skribisto 3.6.2 ([`saved_by_3_6_2`]).
    OldSave(usize),
    /// Words written in a file with Skribisto 3.6.2, as `Write`.
    OldWrite(usize, usize, i64),
    /// A file's record lost: damaged, or gone; its snapshots left, or gone too.
    Lose(usize, bool, bool),
}

fn op() -> impl proptest::strategy::Strategy<Value = Op> {
    use proptest::prelude::*;
    prop_oneof![
        5 => (0usize..4, 0usize..2, -30i64..40).prop_map(|(f, b, w)| Op::Write(f, b, w)),
        1 => (0usize..4, 0usize..4, 0usize..2, 0i64..30)
            .prop_map(|(f, g, b, w)| Op::Shared(f, g, b, w)),
        1 => (0usize..4, 0usize..2).prop_map(|(f, b)| Op::RemoveBook(f, b)),
        2 => Just(Op::NextDay),
        3 => (0usize..4).prop_map(Op::Fork),
        4 => (0usize..4, 0usize..4).prop_map(|(a, b)| Op::Merge(a, b)),
        1 => (0usize..4).prop_map(Op::Churn),
        1 => (0usize..4).prop_map(Op::Duplicate),
        1 => (0usize..4, 0usize..4).prop_map(|(f, g)| Op::Send(f, g)),
        1 => (0usize..4).prop_map(Op::OldSave),
        2 => (0usize..4, 0usize..2, -30i64..40).prop_map(|(f, b, w)| Op::OldWrite(f, b, w)),
        1 => (0usize..4, any::<bool>(), any::<bool>()).prop_map(|(f, d, s)| Op::Lose(f, d, s)),
    ]
}

/// One write of the forest: its day, its Book (none for the totals alone), its words,
/// whether it was made in two files at once, whether it took a Book out, and whether
/// the day's row started that Book from anything but nothing.
#[derive(Clone, Copy, Default)]
struct Write {
    day: i64,
    book: Option<u64>,
    words: i64,
    shared: bool,
    removal: bool,
    earlier: bool,
}

/// What a row shows: the totals, and each Book it holds.
type Shown = (i128, BTreeMap<u64, i128>);

/// A file of the forest: the file, the writes it holds (by number), the days a merge
/// into it said it left words out of, and the states it was in.
#[derive(Clone)]
struct Held {
    file: File,
    writes: BTreeSet<usize>,
    /// Of each of those days, what the row kept shows, the words written on it since
    /// included; `None` once Skribisto 3.6.2 saved it, whose row shows another figure.
    short: BTreeMap<i64, Option<Shown>>,
    /// The days whose figure a save by Skribisto 3.6.2 dropped with the baselines: what
    /// the row shows in this file since is no longer what was written.
    dropped: BTreeSet<i64>,
    /// The days that lack words and that nothing names so any more: the record that did
    /// was lost. No merge can tell.
    forgot: BTreeSet<i64>,
    /// The state the file is in (its text's name, `lineage::state_fingerprint`), the
    /// states it absorbed, and the two its state was merged from, when a merge made
    /// it. A state it absorbed is one its own line was in (a save, a merge, the line it
    /// was copied from), or the state of the file a merge on its line took in; never
    /// one of that file's earlier states, which it may have taken words out of.
    state: String,
    absorbed: BTreeSet<String>,
    made_of: Option<(String, String)>,
    /// The days and Books a merge's count of the day started from nothing: the day's
    /// row did not hold the Book, the merged text does ([`check`] says which of them
    /// it cannot hold to the rule).
    from_nothing: BTreeSet<(i64, u64)>,
    /// Of each Book, the words this file wrote that no other file holds: what it may
    /// take out. Words two files hold are taken out by the first file alone, so that no
    /// two files take out the same words (that is the same write made twice:
    /// `Op::Shared`, which the forests make only of words written).
    own: BTreeMap<u64, i64>,
}

impl Held {
    /// The file moved to a new state of its own: a save.
    fn saved(&mut self) {
        self.state = skrib_format::lineage::state_fingerprint(&self.file.b);
        self.absorbed.insert(self.state.clone());
        self.made_of = None;
    }

    /// Whether day `d` is held to no figure.
    fn unheld(&self, d: i64) -> bool {
        self.dropped.contains(&d) || self.forgot.contains(&d) || self.short.get(&d) == Some(&None)
    }

    /// Whether day `d` shows what was written on it, as far as a count can tell, in the
    /// history `b`.
    fn whole_in(&self, b: &WorkBundle, d: i64, writes: &[Write]) -> bool {
        let days = days_of(&b.progress_snapshots);
        let (total, books) = showed(b, &day(d));
        [
            Series::Total,
            Series::Book(BOOKS[0]),
            Series::Book(BOOKS[1]),
        ]
        .into_iter()
        .all(|s| {
            let truth = truth(self, writes, s).get(&d).copied();
            let (net, down, up) = truth.unwrap_or_default();
            raw(&days, &day(d), s).is_none_or(|r| net + down <= r && r <= net + up)
        }) && (books.is_empty() || books.values().sum::<i128>() == total)
    }

    /// Whether day `d` stands below its start in the row Skribisto 3.6.2 recorded: this
    /// build's next record takes the day over from what it shows, never less than nothing
    /// ([`found_here`]), and the words taken out past its start are then counted when
    /// typed back. The forests write no such day.
    fn below_its_start(&self, d: i64) -> bool {
        let days = days_of(&self.file.b.progress_snapshots);
        days.get(&day(d)).is_some_and(|r| {
            let books = r.book_item_ids.iter().map(|b| Series::Book(*b));
            r.is_bare()
                && std::iter::once(Series::Total)
                    .chain(books)
                    .any(|s| raw(&days, &day(d), s).is_some_and(|r| r < 0))
        })
    }

    /// `words` written in `book` on day `d`: on a day named short, on top of what it
    /// shows.
    fn wrote(&mut self, d: i64, book: u64, words: i64, removal: bool) {
        if let Some(Some((total, books))) = self.short.get_mut(&d) {
            *total += i128::from(words);
            if removal {
                books.remove(&book);
            } else if let Some(showed) = books.get_mut(&book) {
                *showed += i128::from(words);
            }
        }
    }

    /// The file was saved by Skribisto 3.6.2: the days that no longer show what was
    /// written on them, and those named short, are not held to a figure from now on.
    fn saved_by_3_6_2(&mut self, writes: &[Write]) {
        self.saved();
        for kept in self.short.values_mut() {
            *kept = None;
        }
        let days = days_of(&self.file.b.progress_snapshots);
        let dropped: Vec<i64> = days
            .keys()
            .map(|k| day_of(k))
            .filter(|d| !self.whole_in(&self.file.b, *d, writes))
            .collect();
        self.dropped.extend(dropped);
    }
}

/// `row`'s count and baseline of Book `book`.
fn held_by(row: &ProgressSnapshotFile, book: u64) -> Option<(i64, Option<i64>)> {
    held(row, Series::Book(book))
}

fn day_of(key: &str) -> i64 {
    key[8..10].parse().unwrap()
}

/// What each day holds of `h`'s writes for `s`: the net words (each write once), and
/// how far a write made in two files can move what a join shows (counted on both
/// sides: up for words written, down for words taken out).
fn truth(h: &Held, writes: &[Write], s: Series) -> BTreeMap<i64, (i128, i128, i128)> {
    let mut by_day: BTreeMap<i64, (i128, i128, i128)> = BTreeMap::new();
    for w in h.writes.iter().map(|n| writes[*n]) {
        let counts = match s {
            Series::Total => true,
            Series::Book(b) => w.book == Some(b),
        };
        if !counts {
            continue;
        }
        let e = by_day.entry(w.day).or_default();
        let words = i128::from(w.words);
        e.0 += words;
        if w.shared {
            if words > 0 {
                e.2 += words;
            } else {
                e.1 += words;
            }
        }
    }
    by_day
}

/// Every day of `h` against what was written on it ([`truth`]), its row read as
/// written ([`raw`]), a day with no row as nothing:
/// - a day no merge into this file said it left words out of shows exactly its words, no
///   more and no less, but for words written in two files at once, which a join counts on
///   both sides;
/// - a day such a merge said shows the figure of the row it kept, and what was written on
///   it since; no more than the words written on it;
/// - a day whose figure Skribisto 3.6.2 dropped as it saved the file is held to nothing
///   while no merge gives it back ([`join_in`] says when one must);
/// - the days said are the days the file's record names short;
/// - each Book on a row: the same, but on a day it was taken out when the day's row
///   started it from anything but nothing, or a merge's count started it from nothing
///   (`Held::from_nothing`);
/// - on a day no such Book was taken out, the Books a row holds show, together, what
///   the totals show.
fn check(h: &Held, writes: &[Write]) -> Result<(), proptest::test_runner::TestCaseError> {
    use proptest::prelude::*;
    let days = days_of(&h.file.b.progress_snapshots);
    let named_short: BTreeSet<i64> = h
        .file
        .b
        .lineage
        .record
        .iter()
        .flat_map(|r| &r.short_days)
        .map(|s| day_of(&s.day))
        .collect();
    prop_assert_eq!(
        &named_short,
        &h.short.keys().copied().collect::<BTreeSet<i64>>(),
        "the days named short are those said"
    );
    // Days a Book the day's row started from anything but nothing was taken out: a
    // row that no longer holds a Book shows nothing in it, and the words it started
    // from are off the totals only (`with_words_of`).
    let removal_days: BTreeSet<(i64, u64)> = h
        .writes
        .iter()
        .map(|n| writes[*n])
        .filter(|w| w.removal && w.earlier)
        .filter_map(|w| Some((w.day, w.book?)))
        .collect();
    // A Book a merge's count started from nothing (today's row did not hold it) shows
    // what it should, from its count, unless it was taken out that day here and the
    // copy's words bring it back: its figure then loses the removal, as a record's does
    // of a Book back the day it left (`record_progress_snapshot_uc`, what it cannot
    // tell). Only those are left unchecked.
    let back_the_day_it_left = |d: i64, b: u64| {
        h.from_nothing.contains(&(d, b))
            && h.writes.iter().any(|n| {
                let w = writes[*n];
                w.removal && w.day == d && w.book == Some(b)
            })
    };
    let written_up = |d: i64, s: Series| -> i128 {
        h.writes
            .iter()
            .map(|n| writes[*n])
            .filter(|w| w.day == d && w.words > 0)
            .filter(|w| match s {
                Series::Total => true,
                Series::Book(b) => w.book == Some(b),
            })
            .map(|w| i128::from(w.words) * if w.shared { 2 } else { 1 })
            .sum()
    };
    let mut series = vec![Series::Total];
    series.extend(BOOKS.map(Series::Book));
    for s in series {
        let truth = truth(h, writes, s);
        let keys: BTreeSet<i64> = days
            .keys()
            .map(|k| day_of(k))
            .chain(truth.keys().copied())
            .collect();
        for d in keys {
            if let Series::Book(b) = s
                && (back_the_day_it_left(d, b) || removal_days.contains(&(d, b)))
            {
                continue;
            }
            if h.unheld(d) {
                continue;
            }
            let shows = raw(&days, &day(d), s);
            let Some(shows) = shows.or(matches!(s, Series::Total).then_some(0)) else {
                // A Book the day's row does not hold: taken out, or never there.
                continue;
            };
            let (net, down, up) = truth.get(&d).copied().unwrap_or_default();
            if let Some(Some((total, books))) = h.short.get(&d) {
                let kept = match s {
                    Series::Total => Some(total),
                    Series::Book(b) => books.get(&b),
                };
                prop_assert!(
                    kept.is_none_or(|kept| *kept == shows),
                    "day {} {:?}, short: shows {}, kept {:?}",
                    d,
                    s,
                    shows,
                    kept
                );
                prop_assert!(
                    shows <= written_up(d, s),
                    "day {} {:?}: shows {}, at most {} written",
                    d,
                    s,
                    shows,
                    written_up(d, s)
                );
            } else {
                prop_assert!(
                    net + down <= shows && shows <= net + up,
                    "day {} {:?}: shows {}, {} written ({} {})",
                    d,
                    s,
                    shows,
                    net,
                    down,
                    up
                );
            }
        }
    }
    for (key, row) in &days {
        let d = day_of(key);
        if removal_days.iter().any(|(x, _)| *x == d) || row.book_item_ids.is_empty() || h.unheld(d)
        {
            continue;
        }
        let books: i128 = row
            .book_item_ids
            .iter()
            .filter_map(|b| raw(&days, key, Series::Book(*b)))
            .sum();
        prop_assert_eq!(
            Some(books),
            raw(&days, key, Series::Total),
            "day {} Books",
            d
        );
    }
    Ok(())
}

thread_local! {
    /// The days the forests' merges counted whole from parts, where a merge reading
    /// snapshots only said it left the copy's count out.
    static COUNTED_WHOLE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The days the forests' merges kept or took because one of the two rows lacked words
    /// an earlier merge had left out.
    static MET_SHORT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The merges of two files with one latest state in common, whose records could not
    /// prove it the only one.
    static NOT_WHOLE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The days Skribisto 3.6.2 had dropped the figure of, exact again after a merge.
    static GIVEN_BACK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The parts the forests held to what their state's row showed.
    static PARTS_HELD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(
        std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(200)
    ))]

    /// Forks, writes in two Books, words taken out, Books taken out, the same write
    /// made in two files, merges (each starting the day again on the merged text) and
    /// snapshots pushed out, and saves by a build that leaves out what a day was joined
    /// from, over up to four files: every day shows the words written on it, a word
    /// written once never twice, unless a merge said it could not count the copy's; a
    /// merge says so only when the copy holds a write this file lacks, and a day it
    /// joins from parts is one it would otherwise have said so of, or kept silently.
    #[test]
    fn a_forest_of_merges_never_counts_a_word_twice(
        ops in proptest::collection::vec(op(), 1..30),
        cap in cap(),
    ) {
        forest(ops, cap)?;
    }
}

/// How many states each file's record holds: all of them, or a few, so that records
/// forget what two files have in common.
fn cap() -> impl proptest::strategy::Strategy<Value = Option<usize>> {
    use proptest::prelude::*;
    prop_oneof![2 => Just(None), 1 => (1usize..8).prop_map(Some)]
}

/// The same forests, started from three computers that each wrote on one day and were
/// brought together two by two, with more merges, snapshots pushed out and copies than
/// writes: where days are joined from parts, days kept are joined again and records
/// forget. Each is met, and often.
#[test]
fn a_forest_of_files_long_merged_counts_each_day_exactly_or_says_it() {
    use proptest::prelude::*;
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    let config = proptest::test_runner::Config {
        cases,
        failure_persistence: None,
        ..Default::default()
    };
    let more = prop_oneof![
        4 => (0usize..4, 0usize..2, -30i64..40).prop_map(|(f, b, w)| Op::Write(f, b, w)),
        1 => Just(Op::NextDay),
        2 => (0usize..4).prop_map(Op::Churn),
        6 => (0usize..4, 0usize..4).prop_map(|(a, b)| Op::Merge(a, b)),
        1 => (0usize..4).prop_map(Op::OldSave),
        1 => (0usize..4, 0usize..2, -30i64..40).prop_map(|(f, b, w)| Op::OldWrite(f, b, w)),
    ];
    COUNTED_WHOLE.set(0);
    MET_SHORT.set(0);
    NOT_WHOLE.set(0);
    PARTS_HELD.set(0);
    GIVEN_BACK.set(0);
    proptest::test_runner::TestRunner::new(config)
        .run(
            &(proptest::collection::vec(more, 1..16), cap()),
            |(more, cap)| {
                let mut ops = vec![
                    Op::Fork(0),
                    Op::Fork(0),
                    Op::Write(0, 0, 10),
                    Op::Fork(0),
                    Op::Write(1, 0, 20),
                    Op::Write(2, 1, 30),
                    Op::Merge(0, 1),
                    Op::Merge(3, 2),
                    Op::Churn(0),
                    Op::Churn(0),
                    Op::Churn(3),
                    Op::Churn(3),
                ];
                ops.extend(more);
                forest(ops, cap)
            },
        )
        .unwrap();
    let met = (COUNTED_WHOLE.get(), MET_SHORT.get(), NOT_WHOLE.get());
    let back = GIVEN_BACK.get();
    println!("{cases} cases: from parts, short, not whole: {met:?}; given back: {back}");
    let least = cases as usize / 12;
    assert!(
        met.0 >= least && met.1 >= least && met.2 >= least,
        "{met:?} in {cases}"
    );
    assert!(PARTS_HELD.get() >= cases as usize, "{}", PARTS_HELD.get());
}

/// The same forests for two or three computers, one of them on Skribisto 3.6.2 and
/// another updated some day: copies of the desktop's file sent to the others and brought
/// back, saved by 3.6.2 or written on with it, records lost, files written and read back
/// in both shapes. The figures 3.6.2 drops come back, and often.
#[test]
fn a_forest_with_a_computer_on_3_6_2_gives_back_what_it_drops() {
    use proptest::prelude::*;
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    let config = proptest::test_runner::Config {
        cases,
        failure_persistence: None,
        ..Default::default()
    };
    let more = prop_oneof![
        4 => (0usize..3, 0usize..2, -30i64..40).prop_map(|(f, b, w)| Op::Write(f, b, w)),
        4 => (0usize..2, -30i64..40).prop_map(|(b, w)| Op::OldWrite(1, b, w)),
        2 => Just(Op::OldSave(1)),
        3 => Just(Op::NextDay),
        3 => (1usize..3).prop_map(|g| Op::Send(0, g)),
        5 => (0usize..3, 0usize..3).prop_map(|(a, b)| Op::Merge(a, b)),
        1 => (0usize..3, any::<bool>()).prop_map(|(f, folder)| Op::Through(f, folder)),
        1 => (0usize..3, any::<bool>(), any::<bool>()).prop_map(|(f, d, s)| Op::Lose(f, d, s)),
    ];
    GIVEN_BACK.set(0);
    proptest::test_runner::TestRunner::new(config)
        .run(
            &(proptest::collection::vec(more, 1..20), cap()),
            |(more, cap)| {
                let mut ops = vec![
                    Op::Write(0, 0, 100),
                    Op::NextDay,
                    Op::Fork(0),
                    Op::Fork(0),
                    Op::Write(0, 0, 10),
                    Op::Write(2, 1, 20),
                    Op::Merge(0, 2),
                ];
                ops.extend(more);
                forest(ops, cap)
            },
        )
        .unwrap();
    println!("{cases} cases: given back: {}", GIVEN_BACK.get());
    assert!(
        GIVEN_BACK.get() >= cases as usize / 20,
        "{}",
        GIVEN_BACK.get()
    );
}

/// `forest[a]` with `other` brought in, as a merge applied is: today started again on
/// the merged text. The merged file holds both files' writes; the days it lacks words of
/// are those its own merges said, never the copy's in silence.
fn join_in(
    forest: &mut [Held],
    a: usize,
    other: &Held,
    writes: &[Write],
    today: i64,
    clock: &mut Clock,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let writes_of: BTreeSet<usize> = forest[a].writes.union(&other.writes).copied().collect();
    let date = chrono::NaiveDate::from_ymd_opt(2026, 8, today as u32).unwrap();
    // What the merged text holds of each Book: every word written in it once.
    let books: BTreeMap<u64, i64> = BOOKS
        .iter()
        .map(|b| {
            let words = writes_of
                .iter()
                .map(|n| writes[*n])
                .filter(|w| w.book == Some(*b))
                .map(|w| w.words)
                .sum();
            (*b, words)
        })
        .collect();
    let joined_before = JOINED_FROM_PARTS.get();
    let (mut file, notices, from_nothing) =
        merge_on(&forest[a].file, &other.file, 0, Some((date, &books)), clock);
    let said_of = |notices: &[Notice]| -> BTreeSet<i64> {
        notices
            .iter()
            .filter_map(|n| match n {
                Notice::DayKeptMine { day } | Notice::DayShortInCopy { day } => Some(day_of(day)),
                _ => None,
            })
            .collect()
    };
    let said = said_of(&notices);
    // What a merge adds to a day that is not then exact is said by that merge, whatever
    // was said of the day before.
    let brought: BTreeSet<i64> = other
        .writes
        .difference(&forest[a].writes)
        .map(|n| writes[*n])
        .filter(|w| w.words != 0)
        .map(|w| w.day)
        .collect();
    // (A write of no words leaves nothing out, and a merge that kept this file's text over
    // it can come back to a state the other file was in, and named. Two files holding the same content hold nothing new of each other.)
    let alike =
        lineage::state_fingerprint(&forest[a].file.b) == lineage::state_fingerprint(&other.file.b);
    let brings = |d: &&i64| brought.contains(d) && !alike;
    for d in forest[a].short.keys().filter(brings) {
        proptest::prop_assert!(said.contains(d), "day {} was short, and is not said", d);
    }
    let both_hold = |d: &&i64| {
        [&forest[a], other].iter().all(|h| {
            h.file
                .b
                .progress_snapshots
                .iter()
                .any(|r| day_of(&r.day) == **d)
        })
    };
    let short_in_one: BTreeSet<i64> = forest[a]
        .short
        .keys()
        .chain(other.short.keys())
        .copied()
        .collect();
    let met = short_in_one.iter().filter(both_hold);
    MET_SHORT.set(MET_SHORT.get() + met.filter(|d| said.contains(d)).count());
    let states = [&forest[a].file.b, &other.file.b].map(skrib_format::lineage::state_fingerprint);
    let base = lineage::base(&forest[a].file.b, &states[0], &other.file.b, &states[1]);
    if base.latest.len() == 1 && !base.latest_is_whole {
        NOT_WHOLE.set(NOT_WHOLE.get() + 1);
    }
    // A day joined from a part is one a merge reading snapshots only would have kept
    // this file's row of, with or without saying so: joining from parts says less,
    // never more, and what it no longer says is a day now counted whole (`check`).
    if JOINED_FROM_PARTS.get() > joined_before {
        PARTS_IGNORED.set(true);
        let (_, before, _) = merge_on(
            &forest[a].file,
            &other.file,
            0,
            Some((date, &books)),
            &mut Clock(clock.0),
        );
        PARTS_IGNORED.set(false);
        let said_before = said_of(&before);
        proptest::prop_assert!(
            said.is_subset(&said_before),
            "joined from parts, said {:?}; from snapshots, {:?}",
            said,
            said_before
        );
        COUNTED_WHOLE.set(COUNTED_WHOLE.get() + said_before.difference(&said).count());
    }
    // The copy holds nothing this file was not through: it is in a state this file
    // absorbed, or was merged from two such states with nothing saved since, or holds
    // the same text. What the records say (`lineage::only_merged_since`) is never more
    // than that: a notice is withheld only of a copy holding nothing new. They may say
    // less (a merge that changed nothing reads as a save; capped lists), and the notice
    // is then said; when both say it, nothing is said.
    let (mine_b, other_b) = (&forest[a].file.b, &other.file.b);
    let state_of = skrib_format::lineage::state_fingerprint;
    let absorbed = &forest[a].absorbed;
    let nothing_new = absorbed.contains(&other.state)
        || state_of(mine_b) == state_of(other_b)
        || other
            .made_of
            .as_ref()
            .is_some_and(|(p, q)| absorbed.contains(p) && absorbed.contains(q));
    let records_say = skrib_format::lineage::only_merged_since(
        mine_b,
        &state_of(mine_b),
        other_b,
        &state_of(other_b),
    );
    proptest::prop_assert!(
        !records_say || nothing_new,
        "the records say the copy holds nothing new; it does (state {}, made of {:?})",
        other.state,
        other.made_of
    );
    proptest::prop_assert!(
        said.is_empty() || !(nothing_new && records_say) || alike && !other.short.is_empty(),
        "said {:?} of a copy holding nothing this file was not through",
        said
    );
    // The Books the merged text holds: those today's row holds, at its counts.
    let merged_days = days_of(&file.b.progress_snapshots);
    file.books = books
        .keys()
        .filter_map(|b| {
            merged_days[&day(today)]
                .book_item_ids
                .iter()
                .position(|x| x == b)
                .map(|n| (*b, merged_days[&day(today)].book_word_counts[n]))
        })
        .collect();
    file.count = merged_days[&day(today)].total_word_count;
    let (mine_days, theirs_days) = (
        days_of(&mine_b.progress_snapshots),
        days_of(&other_b.progress_snapshots),
    );
    let said_again = said.clone();
    let mut short = forest[a].short.clone();
    for d in &said {
        // This file's row is kept, or the copy's taken where this file holds none.
        let holder = if mine_days.contains_key(&day(*d)) {
            &forest[a]
        } else {
            other
        };
        let kept = showed(&holder.file.b, &day(*d));
        // A row 3.6.2 saved may be given back what it lost before it is kept.
        let now = showed(&file.b, &day(*d));
        let given_back = days_of(&holder.file.b.progress_snapshots)[&day(*d)].is_bare()
            && holder.whole_in(&file.b, *d, writes);
        short.insert(
            *d,
            match holder.unheld(*d) {
                true => None,
                false if given_back => Some(now),
                false => Some(kept),
            },
        );
    }
    // A day whose figure 3.6.2 dropped comes back exact, or is said, as soon as one of the
    // two files still holds it. Not when the copy holds nothing this file was not
    // through: nothing is taken from an earlier state. Nor when only one of them holds
    // the day and it dropped the figure of a file that was never this one.
    let met_before = base.since[1].common.is_some();
    let dropped: BTreeSet<i64> = forest[a]
        .dropped
        .union(&other.dropped)
        .copied()
        .filter(|d| !said.contains(d))
        .filter(|d| {
            let (here, there) = (forest[a].dropped.contains(d), other.dropped.contains(d));
            match (
                mine_days.contains_key(&day(*d)),
                theirs_days.contains_key(&day(*d)),
            ) {
                (true, true) => here && (there || records_say),
                (true, false) => here,
                _ => there && !met_before,
            }
        })
        .collect();
    let back = forest[a]
        .dropped
        .union(&other.dropped)
        .filter(|d| !dropped.contains(d) && !said.contains(d));
    GIVEN_BACK.set(GIVEN_BACK.get() + back.count());
    let state = skrib_format::lineage::state_fingerprint(&file.b);
    let mut absorbed = forest[a].absorbed.clone();
    absorbed.insert(other.state.clone());
    absorbed.insert(state.clone());
    let made_of = Some((forest[a].state.clone(), other.state.clone()));
    forest[a] = Held {
        file,
        writes: writes_of,
        short,
        dropped,
        forgot: forest[a]
            .forgot
            .union(&other.forgot)
            .copied()
            .filter(|d| !said_again.contains(d))
            .collect(),
        state,
        absorbed,
        made_of,
        own: forest[a].own.clone(),
        from_nothing: forest[a]
            .from_nothing
            .union(&other.from_nothing)
            .copied()
            .chain(from_nothing.into_iter().map(|b| (today, b)))
            .collect(),
    };
    Ok(())
}

/// Run `ops` on a forest that starts with one file, its opening recorded, holding every file to [`check`]
/// after each, and every record to `cap` states of each kind.
fn forest(ops: Vec<Op>, cap: Option<usize>) -> Result<(), proptest::test_runner::TestCaseError> {
    let mut clock = Clock(0);
    let mut writes: Vec<Write> = Vec::new();
    let mut today = 1i64;
    let mut showed_in: BTreeMap<(String, String), (i128, BTreeMap<u64, i128>)> = BTreeMap::new();
    let mut first = start(0, &mut clock);
    // The record this build makes as it opens a project.
    for book in BOOKS {
        write_in(&mut first, today, book, 0, &mut clock);
    }
    let first_state = skrib_format::lineage::state_fingerprint(&first.b);
    let mut forest = vec![Held {
        file: first,
        writes: Default::default(),
        short: Default::default(),
        dropped: Default::default(),
        forgot: Default::default(),
        state: first_state.clone(),
        absorbed: BTreeSet::from([first_state]),
        made_of: None,
        own: BTreeMap::new(),
        from_nothing: BTreeSet::new(),
    }];
    for op in ops {
        let n = forest.len();
        // A Book taken out of a file's text today is not written in again there that
        // day: the record would start it again from nothing, and lose its removal
        // from the day (`record_progress_snapshot_uc::day_start`, what it cannot tell).
        let gone_today = |h: &Held, book: u64, writes: &[Write]| {
            h.writes.iter().any(|w| {
                writes[*w].removal && writes[*w].day == today && writes[*w].book == Some(book)
            })
        };
        match op {
            Op::Write(f, b, words) => {
                let (f, book) = (f % n, BOOKS[b]);
                if gone_today(&forest[f], book, &writes) || forest[f].below_its_start(today) {
                    continue;
                }
                let own = forest[f].own.get(&book).copied().unwrap_or(0);
                let held = forest[f].file.books.get(&book).copied().unwrap_or(0);
                let words = words.max(-if f == 0 { held } else { own.min(held) });
                *forest[f].own.entry(book).or_default() = (own + words).max(0);
                write_in(&mut forest[f].file, today, book, words, &mut clock);
                writes.push(Write {
                    day: today,
                    book: Some(book),
                    words,
                    ..Default::default()
                });
                forest[f].writes.insert(writes.len() - 1);
                forest[f].wrote(today, book, words, false);
                forest[f].saved();
            }
            Op::OldWrite(f, b, words) => {
                let (f, book) = (f % n, BOOKS[b]);
                if gone_today(&forest[f], book, &writes) {
                    continue;
                }
                let own = forest[f].own.get(&book).copied().unwrap_or(0);
                let held = forest[f].file.books.get(&book).copied().unwrap_or(0);
                let words = words.max(-if f == 0 { held } else { own.min(held) });
                *forest[f].own.entry(book).or_default() = (own + words).max(0);
                let file = &mut forest[f].file;
                *file.books.entry(book).or_default() += words;
                write_with_3_6_2(file, today, words, &mut clock);
                writes.push(Write {
                    day: today,
                    book: Some(book),
                    words,
                    ..Default::default()
                });
                forest[f].writes.insert(writes.len() - 1);
                forest[f].saved_by_3_6_2(&writes);
            }
            Op::Shared(f, g, b, words) => {
                let (f, g, book) = (f % n, g % n, BOOKS[b]);
                let no_write = |h: &Held| gone_today(h, book, &writes) || h.below_its_start(today);
                if no_write(&forest[f]) || no_write(&forest[g]) {
                    continue;
                }
                let words = words.max(0);
                writes.push(Write {
                    day: today,
                    book: Some(book),
                    words,
                    shared: f != g,
                    ..Default::default()
                });
                for x in BTreeSet::from([f, g]) {
                    write_in(&mut forest[x].file, today, book, words, &mut clock);
                    forest[x].writes.insert(writes.len() - 1);
                    forest[x].wrote(today, book, words, false);
                    forest[x].saved();
                }
            }
            Op::RemoveBook(f, b) => {
                let (f, book) = (f % n, BOOKS[b]);
                let Some(held) = forest[f].file.books.get(&book).copied() else {
                    continue;
                };
                if forest[f].below_its_start(today) {
                    continue;
                }
                if f != 0 && forest[f].own.get(&book).copied().unwrap_or(0) < held {
                    continue;
                }
                forest[f].own.remove(&book);
                // Where the day's row starts the Book: its baseline, or its count when
                // the row is made now.
                let days = days_of(&forest[f].file.b.progress_snapshots);
                let started = days
                    .get(&day(today))
                    .and_then(|r| held_by(r, book))
                    .zip(raw(&days, &day(today), Series::Book(book)))
                    .map_or(i128::from(held), |((count, _), showed)| {
                        i128::from(count) - showed
                    });
                let earlier = started != 0;
                let words = remove_book(&mut forest[f].file, today, book, &mut clock);
                writes.push(Write {
                    day: today,
                    book: Some(book),
                    words,
                    removal: true,
                    earlier,
                    ..Default::default()
                });
                forest[f].writes.insert(writes.len() - 1);
                forest[f].wrote(today, book, words, true);
                forest[f].saved();
            }
            Op::NextDay => today = (today + 1).min(19),
            Op::Fork(f) => {
                if n < 4 {
                    let f = f % n;
                    let copy = fork(&mut forest[f].file, &mut clock);
                    forest[f].own.clear();
                    let held = Held {
                        file: copy,
                        ..forest[f].clone()
                    };
                    forest.push(held);
                }
            }
            Op::Merge(a, b) => {
                let (a, b) = (a % n, b % n);
                if a == b {
                    continue;
                }
                let other = forest[b].clone();
                join_in(&mut forest, a, &other, &writes, today, &mut clock)?;
                forest[b].own.clear();
            }
            Op::Send(f, g) => {
                let (f, g) = (f % n, g % n);
                if f != g {
                    let copy = fork(&mut forest[f].file, &mut clock);
                    forest[f].own.clear();
                    forest[g] = Held {
                        file: copy,
                        ..forest[f].clone()
                    };
                }
            }
            Op::Through(f, folder) => {
                let shape = SHAPES[usize::from(folder)];
                let read = through(&forest[f % n].file, shape);
                proptest::prop_assert_eq!(
                    lineage::state_fingerprint(&read.b),
                    forest[f % n].state.clone(),
                    "a file read back holds the state written"
                );
                forest[f % n].file = read;
            }
            Op::Duplicate(f) => {
                if n < 4 {
                    let f = f % n;
                    forest[f].own.clear();
                    let mut copy = forest[f].clone();
                    copy.file.scene = if copy.file.scene >= 5 {
                        2
                    } else {
                        copy.file.scene + 1
                    };
                    forest.push(copy);
                }
            }
            Op::OldSave(f) => {
                let f = f % n;
                saved_by_3_6_2(&mut forest[f].file);
                forest[f].saved_by_3_6_2(&writes);
            }
            Op::Lose(f, damaged, snapshots) => {
                let file = &mut forest[f % n].file;
                // What a reader of the file sees of it (`Lineage::seen_beside`). With the
                // record and the snapshots gone, and rows 3.6.2 saved, nothing shows that
                // there was one: a file no merge can tell from one that never had any.
                let seen = damaged || file.b.progress_snapshots.iter().any(|r| !r.is_bare());
                let snapshots = snapshots && !file.b.lineage.snapshots.is_empty();
                if !seen && !snapshots {
                    continue;
                }
                let left = std::mem::take(&mut file.b.lineage);
                if snapshots {
                    file.b.lineage = left;
                    file.b.lineage.record = None;
                }
                file.b.lineage.lost = seen;
                file.found = true;
                // Which days lack words was in the record: nothing says it any more.
                let short = std::mem::take(&mut forest[f % n].short);
                forest[f % n].forgot.extend(short.into_keys());
            }
            Op::Churn(f) => {
                let f = f % n;
                for _ in 0..3 {
                    if forest[f].below_its_start(today) {
                        break;
                    }
                    forest[f].own.clear();
                    let mut t = Held {
                        file: fork(&mut forest[f].file, &mut clock),
                        ..forest[f].clone()
                    };
                    let Some(book) = BOOKS.into_iter().find(|b| !gone_today(&t, *b, &writes))
                    else {
                        break;
                    };
                    write_in(&mut t.file, today, book, 1, &mut clock);
                    writes.push(Write {
                        day: today,
                        book: Some(book),
                        words: 1,
                        ..Default::default()
                    });
                    t.writes.insert(writes.len() - 1);
                    t.wrote(today, book, 1, false);
                    t.saved();
                    join_in(&mut forest, f, &t, &writes, today, &mut clock)?;
                }
            }
        }
        for h in &mut forest {
            if let (Some(cap), Some(record)) = (cap, &mut h.file.b.lineage.record) {
                record.hold_to(cap);
            }
            check(h, &writes)?;
            for (d, row) in days_of(&h.file.b.progress_snapshots) {
                let shows = showed(&h.file.b, &d);
                showed_in.insert((h.state.clone(), d.clone()), shows);
                // A part says what its state's row of the day showed, whatever has
                // happened to the row holding it since.
                for part in &row.joined {
                    if let Some(shows) = showed_in.get(&(part.state.clone(), d.clone())) {
                        let books = part.book_item_ids.iter().copied();
                        let counts = part.book_word_counts.iter().map(|w| i128::from(*w));
                        let said = (i128::from(part.words), books.zip(counts).collect());
                        proptest::prop_assert_eq!(&said, shows, "the part of {}", d);
                        PARTS_HELD.set(PARTS_HELD.get() + 1);
                    }
                }
            }
        }
    }
    Ok(())
}

/// What the row of day `d` in `b` shows: the totals, and each Book it holds.
fn showed(b: &WorkBundle, d: &str) -> (i128, BTreeMap<u64, i128>) {
    let days = days_of(&b.progress_snapshots);
    let books = days[d]
        .book_item_ids
        .iter()
        .filter_map(|b| Some((*b, raw(&days, d, Series::Book(*b))?)))
        .collect();
    (raw(&days, d, Series::Total).unwrap_or(0), books)
}

/// The three computers as a forest: A wrote on a day, B and C too, A's line and a copy
/// of A each took one in, both pushed their snapshots out, then the two were merged.
/// The day is counted whole from the parts, where a merge reading snapshots only said
/// it left the copy's count out; and once both files were saved by a build that leaves
/// the parts out, the day is said again, never guessed.
#[test]
fn a_forest_counts_whole_from_parts_what_snapshots_alone_left_out() {
    let ops = |older: bool| {
        let mut ops = vec![
            Op::Fork(0),
            Op::Fork(0),
            Op::Write(0, 0, 10),
            Op::Fork(0),
            Op::Write(1, 0, 20),
            Op::Write(2, 0, 30),
            Op::Merge(0, 1),
            Op::Merge(3, 2),
            Op::Churn(0),
            Op::Churn(0),
            Op::Churn(3),
            Op::Churn(3),
        ];
        if older {
            ops.extend([Op::OldSave(0), Op::OldSave(3)]);
        }
        ops.push(Op::Merge(0, 3));
        ops
    };
    COUNTED_WHOLE.set(0);
    forest(ops(false), None).unwrap();
    assert!(COUNTED_WHOLE.get() > 0, "a day counted whole from parts");
    COUNTED_WHOLE.set(0);
    forest(ops(true), None).unwrap();
    assert_eq!(COUNTED_WHOLE.get(), 0, "no part left to count from");
}

/// Found by the forest: two files that each took the other in, brought together again.
/// They have two latest states in common, and joining their day against either one
/// would count a word twice; the day keeps one row and says so.
#[test]
fn files_that_each_took_the_other_in_never_count_a_word_twice() {
    forest(
        vec![
            Op::Fork(0),
            Op::Fork(0),
            Op::Fork(0),
            Op::Churn(0),
            Op::Write(3, 0, 1),
            Op::Merge(2, 0),
            Op::Merge(0, 3),
            Op::Merge(3, 2),
            Op::Merge(0, 3),
        ],
        None,
    )
    .unwrap();
}

/// Found by the forest: a day both counted to the same figure, 6 words each, 3 of them
/// shared, with no snapshot of their latest common state left. The day keeps one row
/// and says the copy's words of it are not counted.
#[test]
fn equal_figures_with_no_common_snapshot_say_what_is_left_out() {
    forest(
        vec![
            Op::Churn(0),
            Op::Fork(0),
            Op::Churn(0),
            Op::Fork(0),
            Op::Write(1, 0, 1),
            Op::Write(0, 0, 1),
            Op::Churn(1),
            Op::Fork(3),
            Op::Merge(3, 1),
        ],
        None,
    )
    .unwrap();
}

// ── Rows a merge must not trust: Books, sizes, lists ────────────────────────────

/// `f` forked after day 1's row was set to `base`, then this file's row set to `mine`
/// and the copy's to `theirs`: the three rows of a day both counted, joinable (the
/// fork's snapshot is the base).
fn three_rows(
    base: ProgressSnapshotFile,
    mine: ProgressSnapshotFile,
    theirs: ProgressSnapshotFile,
) -> (File, File) {
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    set_day(&mut a, 1, Some(base), &mut clock);
    let mut b = fork(&mut a, &mut clock);
    set_day(&mut a, 1, Some(mine), &mut clock);
    set_day(&mut b, 1, Some(theirs), &mut clock);
    (a, b)
}

/// What day 1 holds after `x` and `y` are brought together, as raw figures (not
/// clamped): the totals, and each Book the row holds by id. Also the notices.
fn day_one(x: &File, y: &File) -> ((i128, BTreeMap<u64, i128>), Vec<Notice>) {
    let mut clock = Clock(1000);
    let (m, notices) = merge(x, y, 0, &mut clock);
    let days = days_of(&m.b.progress_snapshots);
    let row = &days[&day(1)];
    let books = row
        .book_item_ids
        .iter()
        .map(|b| (*b, raw(&days, &day(1), Series::Book(*b)).unwrap()))
        .collect();
    (
        (raw(&days, &day(1), Series::Total).unwrap(), books),
        notices,
    )
}

/// Grok round 2, finding 1. The common state's row: Book 1 60 words that day, Book 5
/// 40, the totals 100, all from 0. This file wrote 10 in Book 1; the copy removed Book
/// 1 (its 60 words with it) and wrote 5 in Book 5. Each row's Books sum to its totals;
/// the joined row's do too: Book 1 shows 10 (this file's 70, nothing on the copy's
/// row, less the common state's 60), Book 5 45, the totals 55. Whichever file is this
/// project.
#[test]
fn a_book_the_common_state_held_and_one_row_lost_is_measured_from_its_start() {
    let at = "2026-08-01T10:00:00+00:00";
    let (a, b) = three_rows(
        row(1, at, (100, 0), [Some((60, 0)), Some((40, 0))], false),
        row(1, at, (110, 0), [Some((70, 0)), Some((40, 0))], false),
        row(1, at, (45, 0), [None, Some((45, 0))], false),
    );
    for (x, y) in [(&a, &b), (&b, &a)] {
        let ((total, books), notices) = day_one(x, y);
        assert_eq!(total, 55);
        assert_eq!(books, BTreeMap::from([(1, 10), (5, 45)]));
        assert_eq!(
            books.values().sum::<i128>(),
            total,
            "the Books sum to the totals"
        );
        assert!(!left_out(&notices));
    }
}

/// Grok round 2, finding 2: counts no text holds, read from a file. The merge never
/// panics nor wraps: a figure or a baseline that does not fit is not joined, and the
/// day keeps this file's row and says so.
#[test]
fn counts_out_of_range_are_never_joined_nor_wrapped() {
    let at = "2026-08-01T10:00:00+00:00";
    let max = i64::MAX;
    let min = i64::MIN;
    for (base, mine, theirs) in [
        ((0, 0), (max, 0), (max, 0)),
        ((0, 0), (min, 0), (min, 0)),
        ((0, 0), (max, min), (5, 0)),
        ((max, min), (5, 0), (6, 0)),
        ((min, max), (5, 0), (6, 0)),
        ((0, 0), (0, max), (0, max)),
    ] {
        let (a, b) = three_rows(
            row(1, at, base, [Some(base), None], false),
            row(1, at, mine, [Some(mine), None], false),
            row(1, at, theirs, [Some(theirs), None], false),
        );
        for (x, y) in [(&a, &b), (&b, &a)] {
            let mut clock = Clock(1000);
            let (m, notices) = merge(x, y, 0, &mut clock);
            let days = days_of(&m.b.progress_snapshots);
            let kept = days[&day(1)];
            let mine_row = days_of(&x.b.progress_snapshots)[&day(1)].clone();
            if left_out(&notices) {
                assert_eq!(
                    (kept.total_word_count, kept.baseline_word_count),
                    (mine_row.total_word_count, mine_row.baseline_word_count),
                    "{base:?} {mine:?} {theirs:?}"
                );
            } else {
                // Joined: the figure is what the three rows say, exactly.
                let figure = |r: (i64, i64)| i128::from(r.0) - i128::from(r.1);
                assert_eq!(
                    raw(&days, &day(1), Series::Total),
                    Some(figure(mine) + figure(theirs) - figure(base)),
                    "{base:?} {mine:?} {theirs:?}"
                );
            }
        }
    }
}

/// Grok round 2, finding 3: a row whose Book lists differ in length (a file cut short
/// or edited by hand). Never indexed past its end: the day is not joined, keeps this
/// file's row, and says so.
#[test]
fn a_row_whose_book_lists_differ_in_length_is_never_joined() {
    let at = "2026-08-01T10:00:00+00:00";
    let good = |c: i64| row(1, at, (c, 0), [Some((c, 0)), Some((0, 0))], false);
    let shorts: [fn(&mut ProgressSnapshotFile); 3] = [
        |r| {
            r.book_word_counts.pop();
        },
        |r| {
            r.baseline_book_word_counts.pop();
        },
        |r| {
            r.book_item_ids.push(9);
        },
    ];
    for cut in shorts {
        for which in 0..3 {
            let mut rows = [good(10), good(20), good(30)];
            cut(&mut rows[which]);
            let [base, mine, theirs] = rows;
            let (a, b) = three_rows(base, mine, theirs);
            for (x, y) in [(&a, &b), (&b, &a)] {
                let mut clock = Clock(1000);
                let (m, notices) = merge(x, y, 0, &mut clock);
                assert!(left_out(&notices), "row {which} cut");
                assert_eq!(
                    days_of(&m.b.progress_snapshots)[&day(1)].total_word_count,
                    days_of(&x.b.progress_snapshots)[&day(1)].total_word_count
                );
            }
        }
    }
}

/// Grok round 2, finding 6: each file took the other in (A wrote 10 on a day, B 20,
/// each merged a copy of the other made before), so the two have two latest states
/// in common and the day cannot be joined. Each row already holds every word written
/// that day (30), and the copy holds nothing this file has not been through: nothing
/// is said, and the day shows 30.
#[test]
fn files_that_each_took_the_other_in_say_nothing_of_a_day_already_whole() {
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    write(&mut a, 1, 10, &mut clock);
    write(&mut b, 1, 20, &mut clock);
    let a_copy = fork(&mut a, &mut clock);
    let b_copy = fork(&mut b, &mut clock);
    let (x, _) = merge(&a, &b_copy, 30, &mut clock);
    let (y, _) = merge(&b, &a_copy, 30, &mut clock);
    assert_eq!((shows(&x, 1), shows(&y, 1)), (30, 30));
    for (p, q) in [(&x, &y), (&y, &x)] {
        let (z, notices) = merge(p, q, 30, &mut clock);
        assert_eq!(shows(&z, 1), 30);
        assert!(!left_out(&notices), "{notices:?}");
    }
}

/// The other side of that line: the same two files, but the copy wrote 5 more on
/// the day after it took this file in. The copy holds words this file never had: the
/// day keeps this file's row and says so.
#[test]
fn a_copy_that_wrote_after_taking_this_file_in_is_said_when_its_day_is_kept() {
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    write(&mut a, 1, 10, &mut clock);
    write(&mut b, 1, 20, &mut clock);
    let a_copy = fork(&mut a, &mut clock);
    let b_copy = fork(&mut b, &mut clock);
    let (x, _) = merge(&a, &b_copy, 30, &mut clock);
    let (mut y, _) = merge(&b, &a_copy, 30, &mut clock);
    write(&mut y, 1, 5, &mut clock);
    let (z, notices) = merge(&x, &y, 35, &mut clock);
    assert!(left_out(&notices));
    assert_eq!(shows(&z, 1), 30, "this file's row, the copy's 5 left out");
}

// ── Any rows at all ─────────────────────────────────────────────────────────────

/// A count as a file may hold it: any number, the ends of the range more often.
fn any_count() -> impl proptest::strategy::Strategy<Value = i64> {
    use proptest::prelude::*;
    prop_oneof![
        3 => -2000i64..2000,
        1 => Just(i64::MAX),
        1 => Just(i64::MIN),
        1 => any::<i64>(),
    ]
}

/// Parts as a file may hold them: none, a few, more than a merge writes; naming the
/// common state ([`COMMON`]) or another, twice or not; any figures; Book lists of any
/// lengths, a Book twice, Book 0.
fn any_parts() -> impl proptest::strategy::Strategy<Value = Vec<JoinedPart>> {
    use proptest::collection::vec;
    use proptest::prelude::*;
    let id = || prop_oneof![1 => Just(0u64), 3 => Just(1u64), 3 => Just(5u64)];
    let part = || {
        (
            prop_oneof![3 => Just(COMMON), 1 => Just("a"), 1 => Just("b")],
            any_count(),
            prop_oneof![
                // As a merge writes them.
                3 => vec((id(), any_count()), 0..3).prop_map(|books| books.into_iter().unzip()),
                1 => (vec(id(), 0..3), vec(any_count(), 0..3)),
            ],
        )
            .prop_map(
                |(state, words, (book_item_ids, book_word_counts))| JoinedPart {
                    state: state.to_string(),
                    words,
                    book_item_ids,
                    book_word_counts,
                },
            )
    };
    prop_oneof![
        6 => vec(part(), 0..3),
        1 => (part(), 15usize..20).prop_map(|(part, n)| vec![part; n]),
    ]
}

/// Stands for the common state's name in the parts of [`any_row`].
const COMMON: &str = "the common state";

/// A row of day `d` as a file may hold it: any counts, Book lists of any lengths, a
/// Book named twice, Book 0 (what a Book that is gone is named as), any parts.
fn any_row(d: i64) -> impl proptest::strategy::Strategy<Value = ProgressSnapshotFile> {
    use proptest::collection::vec;
    use proptest::prelude::*;
    (
        any_count(),
        proptest::option::of(any_count()),
        vec(prop_oneof![Just(0u64), Just(1u64), Just(5u64)], 0..3),
        vec(any_count(), 0..3),
        vec(any_count(), 0..3),
        any_parts(),
    )
        .prop_map(move |(total, baseline, ids, counts, baselines, joined)| {
            let mut r = row(
                d,
                "2026-08-01T10:00:00+00:00",
                (total, 0),
                [None, None],
                false,
            );
            r.baseline_word_count = baseline;
            r.book_item_ids = ids;
            r.book_word_counts = counts;
            r.baseline_book_word_counts = baselines;
            r.joined = joined;
            r
        })
}

/// A row whose Book lists line up, or any row ([`any_row`]): what a day joined from a
/// part needs, often enough.
fn readable_row(d: i64) -> impl proptest::strategy::Strategy<Value = ProgressSnapshotFile> {
    use proptest::prelude::*;
    prop_oneof![
        1 => any_row(d),
        3 => any_row(d).prop_map(|mut r| {
            r.book_item_ids.sort_unstable();
            r.book_item_ids.dedup();
            r.book_word_counts.resize(r.book_item_ids.len(), 3);
            r.baseline_book_word_counts.resize(r.book_item_ids.len(), 1);
            r
        }),
    ]
}

/// The figures the parts of `rows` naming the common state agree on, read with none of
/// the merge's own code: `None` when there is none, two differ, or one cannot be read.
fn agreed_part(rows: [&ProgressSnapshotFile; 2]) -> Option<(i128, BTreeMap<u64, i128>)> {
    let mut said: Vec<&JoinedPart> = Vec::new();
    for row in rows.iter().filter(|row| row.joined.len() <= 16) {
        said.extend(row.joined.iter().filter(|p| p.state == COMMON));
    }
    let first = *said.first()?;
    let books: BTreeMap<u64, i128> = first
        .book_item_ids
        .iter()
        .copied()
        .zip(first.book_word_counts.iter().map(|w| i128::from(*w)))
        .collect();
    let readable = said.iter().all(|p| *p == first)
        && first.book_item_ids.len() == first.book_word_counts.len()
        && books.len() == first.book_item_ids.len()
        && !books.contains_key(&0);
    readable.then(|| (i128::from(first.words), books))
}

thread_local! {
    /// How many days of any rows a merge joined from a part.
    static ANY_JOINED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Day 1 of two files that hold `mine` and `theirs`, no snapshot left: it is joined,
/// every figure this file's plus the copy's less the part's, exactly, or this file's
/// row is kept and said. Nothing else, and no panic.
fn any_rows_from_parts(
    mine: ProgressSnapshotFile,
    theirs: ProgressSnapshotFile,
) -> Result<(), proptest::test_runner::TestCaseError> {
    use proptest::prelude::*;
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    let common = lineage::state_fingerprint(&a.b);
    let named = |row: &ProgressSnapshotFile| {
        let mut row = row.clone();
        for part in row.joined.iter_mut().filter(|p| p.state == COMMON) {
            part.state.clone_from(&common);
        }
        row
    };
    set_day(&mut a, 1, Some(named(&mine)), &mut clock);
    set_day(&mut b, 1, Some(named(&theirs)), &mut clock);
    let part = agreed_part([&mine, &theirs]);
    let (a, b) = (without_snapshots(&a), without_snapshots(&b));
    for (x, y) in [(&a, &b), (&b, &a)] {
        let (mut z, notices) = merge(x, y, 0, &mut clock);
        let (x_days, y_days) = (
            days_of(&x.b.progress_snapshots),
            days_of(&y.b.progress_snapshots),
        );
        let merged = days_of(&z.b.progress_snapshots);
        let row = merged[&day(1)];
        prop_assert!(row.joined.len() <= 16 || left_out(&notices));
        if left_out(&notices) {
            prop_assert_eq!(said_by(row), said_by(x_days[&day(1)]));
        } else {
            ANY_JOINED.set(ANY_JOINED.get() + 1);
            let Some((words, books)) = &part else {
                return Err(TestCaseError::fail("joined from no part that can be read"));
            };
            let sum = |s: Series, common: i128| {
                raw(&x_days, &day(1), s).unwrap_or(0) + raw(&y_days, &day(1), s).unwrap_or(0)
                    - common
            };
            prop_assert_eq!(
                raw(&merged, &day(1), Series::Total),
                Some(sum(Series::Total, *words))
            );
            for book in &row.book_item_ids {
                let common = books.get(book).copied().unwrap_or(0);
                prop_assert_eq!(
                    raw(&merged, &day(1), Series::Book(*book)),
                    Some(sum(Series::Book(*book), common))
                );
            }
        }
        let today = chrono::NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let _ = progress_management::merged::start_day_again(&mut z.b, today);
    }
    Ok(())
}

/// What `row` counts, its stamps, numbering and parts aside.
fn said_by(row: &ProgressSnapshotFile) -> ProgressSnapshotFile {
    ProgressSnapshotFile {
        file_id: 0,
        created_at: String::new(),
        updated_at: String::new(),
        joined: Vec::new(),
        ..row.clone()
    }
}

/// [`any_rows_from_parts`] over rows holding anything, and joined often enough to say
/// something.
#[test]
fn rows_and_parts_holding_anything_are_joined_exactly_or_kept() {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(400);
    ANY_JOINED.set(0);
    proptest::test_runner::TestRunner::new(proptest::test_runner::Config {
        cases,
        failure_persistence: None,
        ..Default::default()
    })
    .run(&(readable_row(1), readable_row(1)), |(mine, theirs)| {
        any_rows_from_parts(mine, theirs)
    })
    .unwrap();
    println!("{cases} cases of any rows: {} joined", ANY_JOINED.get());
    assert!(ANY_JOINED.get() >= cases as usize / 20);
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(
        std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(200)
    ))]

    /// Rows read from files can hold anything: the merge, and the day it is written on
    /// started again on the merged text (`progress_management::merged`), never panic
    /// nor wrap. Every merged day is one side's row, showing in every series what it
    /// showed there (a row with no baseline is given one when the row before it is
    /// another now), or a join whose every figure is exactly this file's plus the
    /// copy's less the common state's.
    #[test]
    fn rows_holding_anything_never_panic_nor_wrap(
        base in proptest::collection::vec(proptest::option::of(any_row(1)), 2),
        mine in proptest::collection::vec(proptest::option::of(any_row(1)), 2),
        theirs in proptest::collection::vec(proptest::option::of(any_row(1)), 2),
    ) {
        let mut clock = Clock(0);
        let mut a = start(0, &mut clock);
        let on_day = |r: Option<ProgressSnapshotFile>, d: i64| {
            r.map(|mut r| {
                r.day = day(d);
                r
            })
        };
        for (n, r) in base.into_iter().enumerate() {
            set_day(&mut a, n as i64 + 1, on_day(r, n as i64 + 1), &mut clock);
        }
        let mut b = fork(&mut a, &mut clock);
        let base_rows = a.b.progress_snapshots.clone();
        for (n, r) in mine.into_iter().enumerate() {
            set_day(&mut a, n as i64 + 1, on_day(r, n as i64 + 1), &mut clock);
        }
        for (n, r) in theirs.into_iter().enumerate() {
            set_day(&mut b, n as i64 + 1, on_day(r, n as i64 + 1), &mut clock);
        }
        for (x, y) in [(&a, &b), (&b, &a)] {
            let (mut m, notices) = merge(x, y, 0, &mut clock);
            let (mine_days, theirs_days) =
                (days_of(&x.b.progress_snapshots), days_of(&y.b.progress_snapshots));
            let base_days = days_of(&base_rows);
            let merged = days_of(&m.b.progress_snapshots);
            // Two rows saying the same, stamps and numbering aside.
            let alike = |p: &ProgressSnapshotFile, q: &ProgressSnapshotFile| {
                let mut p = p.clone();
                p.file_id = q.file_id;
                p.created_at.clone_from(&q.created_at);
                p.updated_at.clone_from(&q.updated_at);
                p == *q
            };
            // A day both changed since the fork is joined, or kept from this file with
            // the notice said: never kept in silence. On a joined day, a Book only the
            // copy's row holds is on the row at the copy's count, nothing included.
            for (key, mine_row) in &mine_days {
                let Some(theirs_row) = theirs_days.get(key) else {
                    continue;
                };
                let changed = |r: &ProgressSnapshotFile| {
                    base_days.get(key).is_none_or(|b| !alike(b, r))
                };
                if !changed(mine_row) || !changed(theirs_row) {
                    continue;
                }
                let said = notices.iter().any(|n| {
                    matches!(n, Notice::DayKeptMine { day } if day == key)
                });
                match with_words_of(mine_row, &mine_days, &theirs_days, Common::Snapshot(&base_days)) {
                    None => proptest::prop_assert!(said, "{} kept in silence", key),
                    Some(_) => {
                        proptest::prop_assert!(!said, "{} joined, and said", key);
                        let row = merged[key];
                        for (n, book) in theirs_row.book_item_ids.iter().enumerate() {
                            if mine_row.book_item_ids.contains(book) {
                                continue;
                            }
                            let at = row.book_item_ids.iter().position(|b| b == book);
                            proptest::prop_assert_eq!(
                                at.map(|at| row.book_word_counts[at]),
                                Some(theirs_row.book_word_counts[n]),
                                "{} Book {} only the copy holds",
                                key,
                                book
                            );
                        }
                    }
                }
            }
            for (key, row) in &merged {
                let one_side = [&mine_days, &theirs_days].into_iter().any(|days| {
                    days.get(key).is_some_and(|r| {
                        let mut row = said_by(row);
                        if r.baseline_word_count.is_none() {
                            row.baseline_word_count = None;
                        }
                        if r.baseline_book_word_counts.is_empty() {
                            row.baseline_book_word_counts.clear();
                        }
                        let series = std::iter::once(Series::Total)
                            .chain(r.book_item_ids.iter().map(|b| Series::Book(*b)));
                        said_by(r) == row
                            && series
                                .into_iter()
                                .all(|s| raw(days, key, s) == raw(&merged, key, s))
                    })
                });
                if one_side {
                    continue;
                }
                // A join: its rows line up, and its figures are the three rows', exact.
                proptest::prop_assert!(lines_up(row));
                let figure = |s: Series| {
                    raw(&mine_days, key, s).unwrap_or(0)
                        + raw(&theirs_days, key, s).unwrap_or(0)
                        - raw(&base_days, key, s).unwrap_or(0)
                };
                proptest::prop_assert_eq!(
                    raw(&merged, key, Series::Total),
                    Some(figure(Series::Total))
                );
                for book in &row.book_item_ids {
                    proptest::prop_assert_eq!(
                        raw(&merged, key, Series::Book(*book)),
                        Some(figure(Series::Book(*book)))
                    );
                }
            }
            let today = chrono::NaiveDate::from_ymd_opt(2026, 8, 2).unwrap();
            // Fails only on rows whose dates do not read; never panics.
            let _ = progress_management::merged::start_day_again(&mut m.b, today);
        }
    }

    /// Rows holding anything, some as 3.6.2 keeps them, at any instants, in files whose
    /// records name their state or not, with the common state at hand or not: never
    /// panic nor wrap, whichever file is this project.
    #[test]
    fn bare_rows_holding_anything_never_panic_nor_wrap(
        base in proptest::collection::vec(any_row(1), 3),
        sides in proptest::collection::vec(
            (proptest::collection::vec(
                (readable_row(1), proptest::prelude::any::<bool>(), 0u32..60, 0u32..60),
                3,
            ), proptest::prelude::any::<bool>()),
            2,
        ),
        snapshots in proptest::prelude::any::<bool>(),
    ) {
        let mut clock = Clock(0);
        let mut a = start(0, &mut clock);
        let mut b = a.clone();
        let on_day = |d: i64, r: ProgressSnapshotFile| ProgressSnapshotFile { day: day(d), ..r };
        for (d, r) in (1i64..).zip(base) {
            set_day(&mut a, d, Some(on_day(d, r)), &mut clock);
        }
        if snapshots {
            b = fork(&mut a, &mut clock);
        }
        for (f, (rows, old)) in [&mut a, &mut b].into_iter().zip(sides) {
            f.b.progress_snapshots = (1i64..)
                .zip(rows)
                .map(|(d, (r, bare, created, updated))| ProgressSnapshotFile {
                    created_at: format!("2026-08-0{d}T10:{created:02}:00+00:00"),
                    updated_at: format!("2026-08-0{d}T10:{updated:02}:00+00:00"),
                    ..on_day(d, if bare { as_3_6_2_keeps(&r) } else { r })
                })
                .collect();
            if !old {
                f.b = saved(f.b.clone(), &clock.tick());
            }
        }
        for (x, y) in [(&a, &b), (&b, &a)] {
            let (mut m, _) = merge(x, y, 0, &mut clock);
            let today = chrono::NaiveDate::from_ymd_opt(2026, 8, 3).unwrap();
            let _ = progress_management::merged::start_day_again(&mut m.b, today);
        }
    }
}

/// Grok round 2, finding 6, as a forest: A wrote 10 on a day, B 20; each took in a
/// copy of the other made before; the two results brought together. The copy holds
/// nothing this file was not through, and nothing is said.
#[test]
fn a_forest_of_files_that_each_took_the_other_in_says_nothing_more() {
    forest(
        vec![
            Op::Fork(0),
            Op::Write(0, 0, 10),
            Op::Write(1, 0, 20),
            Op::Fork(0),
            Op::Fork(1),
            Op::Merge(0, 3),
            Op::Merge(1, 2),
            Op::Merge(0, 1),
            Op::Merge(1, 0),
        ],
        None,
    )
    .unwrap();
}

/// Found by the forest: a day whose words were taken out past its start (one word of
/// the day before taken out: it stands at −1) is started again by a merge applied
/// (`progress_management::merged`). It keeps that figure, so a word typed back after
/// shows nothing, as it would with no merge.
#[test]
fn a_day_taken_below_its_start_keeps_its_figure_when_a_merge_starts_it_again() {
    forest(
        vec![
            Op::Fork(0),
            Op::Write(0, 1, 1),
            Op::NextDay,
            Op::Fork(0),
            Op::Write(0, 1, -1),
            Op::Merge(1, 0),
            Op::Write(1, 1, 1),
        ],
        None,
    )
    .unwrap();
}

/// Grok round 3, finding 1. Monday starts at 1000. B writes 25 (B1), then takes them
/// out and writes 5 others (B2); A writes 10 and takes B2 in: Monday joins to 15. The
/// file still at B1 is then brought into A. A was never in B1 (only B2, which took its
/// 25 words out), and B1's snapshot is gone: the day cannot be joined, A's row is kept,
/// and that what only the copy wrote may not be counted is said.
#[test]
fn a_copy_in_an_ancestor_of_a_head_taken_in_is_said_when_its_day_is_kept() {
    let mut clock = Clock(0);
    let mut a = start(1000, &mut clock);
    write(&mut a, 1, 0, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    write(&mut b, 1, 25, &mut clock);
    let b1 = b.clone();
    write(&mut b, 1, -25, &mut clock);
    write(&mut b, 1, 5, &mut clock);
    write(&mut a, 1, 10, &mut clock);
    let (x, notices) = merge(&a, &b, 1015, &mut clock);
    assert_eq!(shows(&x, 1), 15);
    assert!(!left_out(&notices));
    let (z, notices) = merge(&x, &b1, 1015, &mut clock);
    assert_eq!(shows(&z, 1), 15);
    assert!(left_out(&notices), "{notices:?}");
}

/// Grok round 3, finding 2. On Aug 2, a day both counted, only the copy's row holds
/// Book 5: 100 words, from 100 (it shows nothing that day). Aug 3 is the copy's alone,
/// a row recorded before rows carried Book baselines: Book 5 at 110, measured from
/// the day before. The joined Aug 2 keeps Book 5 at its count, figure 0 included, so
/// Aug 3 shows the 10 it shows in the copy, whichever file is this project.
#[test]
fn a_book_only_the_copy_holds_is_kept_on_a_joined_day_even_at_nothing() {
    let at = "2026-08-02T10:00:00+00:00";
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    set_day(
        &mut a,
        2,
        Some(row(2, at, (100, 100), [None, None], false)),
        &mut clock,
    );
    let mut b = fork(&mut a, &mut clock);
    set_day(
        &mut a,
        2,
        Some(row(2, at, (110, 100), [None, None], false)),
        &mut clock,
    );
    set_day(
        &mut b,
        2,
        Some(row(2, at, (205, 100), [None, Some((100, 100))], false)),
        &mut clock,
    );
    set_day(
        &mut b,
        3,
        Some(row(3, at, (215, 0), [None, Some((110, 0))], true)),
        &mut clock,
    );
    let copy_days = days_of(&b.b.progress_snapshots);
    assert_eq!(raw(&copy_days, &day(3), Series::Book(5)), Some(10));
    for (x, y) in [(&a, &b), (&b, &a)] {
        let (m, _) = merge(x, y, 0, &mut clock);
        let days = days_of(&m.b.progress_snapshots);
        assert_eq!(raw(&days, &day(2), Series::Book(5)), Some(0));
        assert_eq!(raw(&days, &day(3), Series::Book(5)), Some(10));
    }
}

// ── A state in common the records have forgotten ─────────────────────────────

/// `f` saved `times` times, a word changed each time and none counted.
fn keep_saving(f: &mut File, times: usize, clock: &mut Clock) {
    for _ in 0..times {
        let at = clock.tick();
        let at_state = format!("{:032x}", 0xf000_0000_0000u64 + clock.0 as u64);
        f.b.lineage.stamp(&at_state, &at);
    }
    let at = clock.tick();
    set_text(&mut f.b, f.scene, &format!("Written at {at}.\n"));
    f.b = saved(std::mem::replace(&mut f.b, project()), &at);
}

/// A wrote 10 and B 20 from one state; X is A with B brought in, Y is B with A.
fn criss_cross(clock: &mut Clock) -> (File, File, File) {
    let mut o = start(0, clock);
    let mut a = fork(&mut o, clock);
    let mut b = fork(&mut o, clock);
    write(&mut a, 1, 10, clock);
    write(&mut b, 1, 20, clock);
    let (x, _) = merge(&a, &b, 30, clock);
    let (y, _) = merge(&b, &a, 30, clock);
    assert_eq!((shows(&x, 1), shows(&y, 1)), (30, 30));
    (o, x, y)
}

/// The day of `mine` kept at `figure` and said, whichever of the two paths the common
/// state would be read by.
fn kept_and_said(mine: &File, theirs: &File, figure: i64, clock: &mut Clock) -> File {
    let (z, notices) = merge(mine, theirs, 0, clock);
    assert_eq!(shows(&z, 1), figure);
    assert!(left_out(&notices), "said");
    let record = z.b.lineage.record.as_ref().unwrap();
    assert!(!record.short_of(&day(1)).is_empty(), "and named short");
    z
}

/// Two files that each took the other in have two latest states in common. One has
/// been saved past what its record holds, or took in a third file that had: the state it
/// went through is forgotten, one is left in common, and the day's 30 words would show
/// 50 counted from it. With the snapshots at hand and without.
#[test]
fn a_common_state_a_record_forgot_is_never_counted_twice() {
    for snapshots in [true, false] {
        for third_file in [false, true] {
            let mut clock = Clock(0);
            let (mut o, mut x, mut y) = criss_cross(&mut clock);
            if !snapshots {
                churn(&mut x, 5, 4, &mut clock);
                churn(&mut y, 6, 4, &mut clock);
            }
            if third_file {
                let mut c = fork(&mut o, &mut clock);
                keep_saving(&mut c, 1100, &mut clock);
                x = merge(&x, &c, 30, &mut clock).0;
            } else {
                keep_saving(&mut y, 1100, &mut clock);
            }
            kept_and_said(&x, &y, 30, &mut clock);
            kept_and_said(&y, &x, 30, &mut clock);
        }
    }
}

// ── A day kept, then joined again ────────────────────────────────────────────

/// `f` with no snapshot left in it.
fn without_snapshots(f: &File) -> File {
    let mut f = f.clone();
    if let Some(record) = &mut f.b.lineage.record {
        record.snapshots.clear();
    }
    f.b.lineage.snapshots.clear();
    f.b.lineage.settle();
    f
}

/// A wrote 10, B 20 and D 5 from one state. A takes B in with nothing left to count
/// their day from, keeps 10 and says so; B takes D in and shows 25. B's state is then
/// what the two have in common, but A's row does not hold B's words: counted from it,
/// the day would show 15. It keeps its row and says so, either way round, B's snapshot
/// at hand or only a part naming it, and at every merge after.
#[test]
fn a_day_kept_is_not_counted_from_the_state_it_left_out() {
    for snapshots in [true, false] {
        let mut clock = Clock(0);
        let mut o = start(0, &mut clock);
        let mut a = fork(&mut o, &mut clock);
        let mut b = fork(&mut o, &mut clock);
        let mut d = fork(&mut o, &mut clock);
        write(&mut a, 1, 10, &mut clock);
        write(&mut b, 1, 20, &mut clock);
        write(&mut d, 1, 5, &mut clock);
        let (bare_a, bare_b) = (without_snapshots(&a), without_snapshots(&b));
        let mut a1 = kept_and_said(&bare_a, &bare_b, 10, &mut clock);
        let (mut b1, notices) = merge(&b, &d, 25, &mut clock);
        assert_eq!(shows(&b1, 1), 25);
        assert!(!left_out(&notices));
        if !snapshots {
            churn(&mut a1, 6, 4, &mut clock);
            churn(&mut b1, 7, 4, &mut clock);
        }
        kept_and_said(&a1, &b1, 10, &mut clock);
        let z = kept_and_said(&b1, &a1, 25, &mut clock);
        let mut more = fork(&mut b1, &mut clock);
        write(&mut more, 1, 7, &mut clock);
        kept_and_said(&z, &more, 25, &mut clock);
        kept_and_said(&more, &z, 32, &mut clock);
    }
}

/// The same with no snapshot missing at first: X and Y each took the other in, then X
/// wrote 3 and Y 4. X takes Y in: two latest states in common, 33 kept and said. Y
/// takes D's 5 in: 39. Then Y takes X in: 39 kept and said, never 38.
#[test]
fn a_day_kept_for_two_common_states_is_not_counted_from_the_next() {
    for snapshots in [true, false] {
        let mut clock = Clock(0);
        let (mut o, mut x, mut y) = criss_cross(&mut clock);
        let mut d = fork(&mut o, &mut clock);
        write(&mut d, 1, 5, &mut clock);
        write(&mut x, 1, 3, &mut clock);
        write(&mut y, 1, 4, &mut clock);
        let mut x = kept_and_said(&x, &y, 33, &mut clock);
        let (mut y, notices) = merge(&y, &d, 39, &mut clock);
        assert_eq!(shows(&y, 1), 39);
        assert!(!left_out(&notices));
        if !snapshots {
            churn(&mut x, 5, 4, &mut clock);
            churn(&mut y, 6, 4, &mut clock);
        }
        kept_and_said(&y, &x, 39, &mut clock);
        kept_and_said(&x, &y, 33, &mut clock);
    }
}

/// A copy whose day lacks words is brought into a file that never saw the merge that
/// left them out, both still going on from the one state they have in common: this file
/// is told, though the common state's figure is known. A file that did not count the day
/// takes the copy's count and is told what it lacks.
#[test]
fn a_copy_whose_day_lacks_words_is_said_where_it_goes() {
    let mut clock = Clock(0);
    let mut o = start(0, &mut clock);
    let mut a = fork(&mut o, &mut clock);
    let mut b = fork(&mut o, &mut clock);
    let mut c = fork(&mut o, &mut clock);
    let mut idle = fork(&mut o, &mut clock);
    write(&mut a, 1, 10, &mut clock);
    write(&mut b, 1, 20, &mut clock);
    write(&mut c, 1, 5, &mut clock);
    write(&mut idle, 2, 1, &mut clock);
    let (bare_a, bare_b) = (without_snapshots(&a), without_snapshots(&b));
    let a1 = kept_and_said(&bare_a, &bare_b, 10, &mut clock);
    let c1 = kept_and_said(&c, &a1, 5, &mut clock);
    // Told once: the copy, written in on another day, brings nothing more of this one.
    let mut later = a1.clone();
    write(&mut later, 4, 2, &mut clock);
    let (again, notices) = merge(&c1, &later, 0, &mut clock);
    assert_eq!(shows(&again, 1), 5);
    assert!(!left_out(&notices), "{notices:?}");

    let (z, notices) = merge(&idle, &a1, 0, &mut clock);
    assert_eq!(shows(&z, 1), 10);
    assert!(notices.contains(&Notice::DayShortInCopy { day: day(1) }));
    assert!(!left_out(&notices));
    // Told once here too.
    let mut a2 = a1.clone();
    write(&mut a2, 3, 2, &mut clock);
    let (_, notices) = merge(&z, &a2, 0, &mut clock);
    assert!(!left_out(&notices), "{notices:?}");
    assert!(
        !notices
            .iter()
            .any(|n| matches!(n, Notice::DayShortInCopy { .. }))
    );
    // And a file holding every word of the day keeps its count, told nothing: the copy
    // was only made of states it went through.
    let (whole, _) = merge(&a, &b, 30, &mut clock);
    let (z, notices) = merge(&whole, &a1, 30, &mut clock);
    assert_eq!(shows(&z, 1), 30);
    assert!(!left_out(&notices));
    assert!(z.b.lineage.record.unwrap().short_days.is_empty());
}

/// Two computers, one evening. The desktop wrote nothing that day and takes in the
/// laptop's 20; both then write, and the laptop is brought in again. The desktop's row
/// of the day was the laptop's own, taken whole: it names no state, and the day is
/// still counted whole, with the laptop's snapshot or without one of the first state.
#[test]
fn a_day_taken_whole_from_the_copy_is_joined_again() {
    let mut clock = Clock(0);
    let mut desktop = start(0, &mut clock);
    let mut laptop = fork(&mut desktop, &mut clock);
    write(&mut laptop, 1, 20, &mut clock);
    let (mut desktop, _) = merge(&desktop, &laptop, 20, &mut clock);
    assert_eq!(shows(&desktop, 1), 20);
    assert!(parts(&desktop, 1).is_empty());
    for (words, sum) in [(3, 30), (4, 41)] {
        write(&mut desktop, 1, words, &mut clock);
        write(&mut laptop, 1, 7, &mut clock);
        let (z, notices) = merge(&desktop, &laptop, sum, &mut clock);
        assert_eq!(shows(&z, 1), sum);
        assert!(!left_out(&notices));
        desktop = z;
    }
}

/// Old days, the same record in both files, are nothing to say when no snapshot is
/// left; the same figures recorded by each on its own are.
#[test]
fn a_day_neither_counted_again_is_never_said() {
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    write(&mut a, 1, 10, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    write(&mut a, 2, 5, &mut clock);
    write(&mut b, 2, 5, &mut clock);
    let (a, b) = (without_snapshots(&a), without_snapshots(&b));
    let (z, notices) = merge(&a, &b, 20, &mut clock);
    assert_eq!((shows(&z, 1), shows(&z, 2)), (10, 5));
    assert!(!notices.contains(&Notice::DayKeptMine { day: day(1) }));
    assert!(notices.contains(&Notice::DayKeptMine { day: day(2) }));
}

// ── What a part holds ────────────────────────────────────────────────────────

/// A took 5 words out of a Book that day, below where the day started: its part says
/// −5, for the totals and for the Book. Joined with B and with C, the two results
/// together show each once: read as nothing, the 5 would be off the day twice.
#[test]
fn a_part_below_nothing_is_read_as_it_is() {
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    write_in(&mut a, 1, 1, 100, &mut clock);
    let mut b = fork(&mut a, &mut clock);
    let mut c = fork(&mut a, &mut clock);
    write_in(&mut a, 2, 1, -5, &mut clock);
    let a_state = lineage::state_fingerprint(&a.b);
    let a2 = fork(&mut a, &mut clock);
    write_in(&mut b, 2, 1, 20, &mut clock);
    write_in(&mut c, 2, 1, 30, &mut clock);
    let (x, _) = merge(&a, &b, 115, &mut clock);
    let (y, _) = merge(&a2, &c, 125, &mut clock);
    let days = days_of(&x.b.progress_snapshots);
    let part = days[&day(2)]
        .joined
        .iter()
        .find(|p| p.state == a_state)
        .unwrap();
    assert_eq!(
        (part.words, part.book_word_counts.as_slice()),
        (-5, &[-5][..])
    );
    let (x, y) = (without_snapshots(&x), without_snapshots(&y));
    for (p, q) in [(&x, &y), (&y, &x)] {
        let (z, notices) = merge(p, q, 145, &mut clock);
        assert!(!left_out(&notices));
        let days = days_of(&z.b.progress_snapshots);
        assert_eq!(raw(&days, &day(2), Series::Total), Some(45));
        let book = days[&day(2)].book_item_ids[0];
        assert_eq!(raw(&days, &day(2), Series::Book(book)), Some(45));
    }
}

/// The state two files started a day from had no row of it: the part says it showed
/// nothing, and the day is joined from it once the snapshot is gone.
#[test]
fn a_state_with_no_row_of_the_day_leaves_a_part_showing_nothing() {
    let mut clock = Clock(0);
    let mut o = start(0, &mut clock);
    let mut a = fork(&mut o, &mut clock);
    let mut b = fork(&mut o, &mut clock);
    let mut c = fork(&mut o, &mut clock);
    write(&mut a, 1, 10, &mut clock);
    write(&mut b, 1, 20, &mut clock);
    write(&mut c, 1, 5, &mut clock);
    let first = lineage::state_fingerprint(&o.b);
    let (x, _) = merge(&a, &b, 30, &mut clock);
    assert_eq!(parts(&x, 1).get(&first), Some(&0));
    let (x, c) = (without_snapshots(&x), without_snapshots(&c));
    for (p, q) in [(&x, &c), (&c, &x)] {
        let (z, notices) = merge(p, q, 35, &mut clock);
        assert_eq!(shows(&z, 1), 35);
        assert!(!left_out(&notices));
    }
}

/// Nine copies each taken in on one day, the file writing between them: past the cap,
/// the parts that stay are those of the copies' states, and each copy, written in again,
/// is joined whole.
#[test]
fn past_the_cap_the_parts_of_the_copies_taken_in_stay() {
    let mut clock = Clock(0);
    let mut x = start(0, &mut clock);
    let mut copies = Vec::new();
    for _ in 0..9 {
        let mut copy = fork(&mut x, &mut clock);
        write(&mut copy, 1, 10, &mut clock);
        write(&mut x, 1, 1, &mut clock);
        let count = x.count + 10;
        x = merge(&x, &copy, count, &mut clock).0;
        copies.push(copy);
    }
    assert_eq!(shows(&x, 1), 99);
    assert_eq!(parts(&x, 1).len(), JoinedPart::CAP);
    let x = without_snapshots(&x);
    for (n, copy) in copies.iter_mut().enumerate() {
        write(copy, 1, 7, &mut clock);
        let (z, notices) = merge(&x, &without_snapshots(copy), 106, &mut clock);
        assert_eq!(shows(&z, 1), 106, "copy {n}");
        assert!(!left_out(&notices));
    }
}

/// The three computers in two Books, every snapshot gone, and the part naming A's state
/// on one row alone, changed by hand. One naming a Book that is gone, or whose Books no
/// longer add up to its totals while both rows' do, is not read: the day is kept and
/// said.
#[test]
fn a_lone_part_that_cannot_be_right_is_not_read() {
    for spoil in 0..4 {
        let mut clock = Clock(0);
        let mut a = start(0, &mut clock);
        let mut b = fork(&mut a, &mut clock);
        let mut c = fork(&mut a, &mut clock);
        write_in(&mut a, 1, 1, 10, &mut clock);
        let a_state = lineage::state_fingerprint(&a.b);
        let a2 = fork(&mut a, &mut clock);
        write_in(&mut b, 1, 1, 20, &mut clock);
        write_in(&mut c, 1, 1, 30, &mut clock);
        let (x, _) = merge(&a, &b, 30, &mut clock);
        let (mut y, _) = merge(&a2, &c, 40, &mut clock);
        parts_taken_out(&mut y, &mut clock);
        let (mut x, y) = (without_snapshots(&x), without_snapshots(&y));
        for row in &mut x.b.progress_snapshots {
            for part in row.joined.iter_mut().filter(|p| p.state == a_state) {
                match spoil {
                    0 => {}
                    1 => part.words = 0,
                    2 => part.book_word_counts[0] = 0,
                    _ => part.book_item_ids[0] = 4000,
                }
            }
        }
        x.b = saved(x.b, &clock.tick());
        for (p, q) in [(&x, &y), (&y, &x)] {
            let (z, notices) = merge(p, q, 60, &mut clock);
            assert_eq!(left_out(&notices), spoil != 0, "spoil {spoil}");
            assert_eq!(shows(&z, 1), if spoil == 0 { 60 } else { shows(p, 1) });
        }
    }
}

/// A Book taken out of the project for good by the merge itself: the parts naming it are
/// dropped with it, as a load would drop them, and the others stay.
#[test]
fn the_parts_of_a_book_a_merge_takes_out_go_with_it() {
    let at = "2026-08-01T10:00:00+00:00";
    let part = |state: &str, book: u64| JoinedPart {
        state: state.to_string(),
        words: 5,
        book_item_ids: vec![book],
        book_word_counts: vec![5],
    };
    let mut clock = Clock(0);
    let mut a = start(0, &mut clock);
    let mut counted = row(1, at, (60, 50), [Some((60, 50)), None], false);
    counted.joined = vec![part("a", 1), part("b", 5)];
    set_day(&mut a, 1, Some(counted), &mut clock);
    let mut b = fork(&mut a, &mut clock);
    write(&mut a, 2, 1, &mut clock);
    for binder in &mut b.b.binders {
        binder.items.retain(|i| i.item.file_id != 5);
    }
    write(&mut b, 3, 1, &mut clock);
    for (p, q) in [(&a, &b), (&b, &a)] {
        let mut merged = run(&p.b, &q.b, &[]);
        let titles: Vec<&str> = merged
            .bundle
            .binders
            .iter()
            .flat_map(|b| &b.items)
            .map(|i| i.item.title.as_str())
            .collect();
        assert!(!titles.contains(&"Epilogue"), "{titles:?}");
        let row = merged
            .bundle
            .progress_snapshots
            .iter_mut()
            .find(|r| r.day == day(1))
            .unwrap();
        let named: Vec<&str> = row.joined.iter().map(|p| p.state.as_str()).collect();
        assert_eq!(named, ["a"]);
    }
}

/// Two rows of one day alike but for their parts: the order the file lists them in does
/// not decide which is read.
#[test]
fn two_rows_alike_but_for_their_parts_are_read_in_one_order() {
    let at = "2026-08-01T10:00:00+00:00";
    let with = |state: &str| {
        let mut r = row(1, at, (60, 50), [None, None], false);
        r.joined = vec![JoinedPart {
            state: state.to_string(),
            words: 5,
            book_item_ids: Vec::new(),
            book_word_counts: Vec::new(),
        }];
        r
    };
    let (one, two) = (vec![with("a"), with("b")], vec![with("b"), with("a")]);
    assert_eq!(days_of(&one), days_of(&two));
}

// ── A file saved by Skribisto 3.6.2 ──────────────────────────────────────────

/// `row` as Skribisto 3.6.2 saves it: the fields it knows, and nothing else.
fn as_3_6_2_keeps(row: &ProgressSnapshotFile) -> ProgressSnapshotFile {
    ProgressSnapshotFile {
        counting_rule: 0,
        baseline_word_count: None,
        baseline_book_word_counts: Vec::new(),
        joined: Vec::new(),
        ..row.clone()
    }
}

/// `f` opened and saved by Skribisto 3.6.2: every row left as it saves them, the record
/// and the snapshots as they were.
fn saved_by_3_6_2(f: &mut File) {
    for row in &mut f.b.progress_snapshots {
        *row = as_3_6_2_keeps(row);
    }
    f.found = true;
}

/// The row Skribisto 3.6.2 records for day `d`, the text of `f` as it stands: it takes the
/// place of the day's row and of any filed up to two days ahead, whatever they held.
fn recorded_by_3_6_2(f: &mut File, d: i64, clock: &mut Clock) {
    let at = clock.tick();
    let rows = &mut f.b.progress_snapshots;
    let file_id = rows.iter().map(|r| r.file_id).max().unwrap_or(0) + 1;
    rows.retain(|r| !(d..=d + 2).contains(&day_of(&r.day)));
    rows.push(ProgressSnapshotFile {
        file_id,
        created_at: at.clone(),
        updated_at: at.clone(),
        day: day(d),
        total_word_count: f.count,
        total_char_count: None,
        book_item_ids: f.books.keys().copied().collect(),
        book_word_counts: f.books.values().copied().collect(),
        counting_rule: 0,
        baseline_word_count: None,
        baseline_book_word_counts: Vec::new(),
        joined: Vec::new(),
    });
    set_text(&mut f.b, f.scene, &format!("Written at {at}.\n"));
    saved_by_3_6_2(f);
}

/// `words` written in `f` on day `d` with Skribisto 3.6.2.
fn write_with_3_6_2(f: &mut File, d: i64, words: i64, clock: &mut Clock) {
    f.count += words;
    recorded_by_3_6_2(f, d, clock);
}

/// `f` opened by this build, that records the state it finds and saves its own after.
fn opened_here(f: &mut File, clock: &mut Clock) {
    put_on_record(f);
    let at = clock.tick();
    set_text(&mut f.b, f.scene, &format!("Written at {at}.\n"));
    f.b = saved(std::mem::replace(&mut f.b, project()), &at);
}

/// `f` as it is read back from a file of `shape` it was written to.
fn through(f: &File, shape: skrib_format::SkribShape) -> File {
    let dir = tempfile::tempdir().unwrap();
    let path = match shape {
        skrib_format::SkribShape::ZipFile => dir.path().join("Novel.skrib"),
        _ => dir.path().join("Novel"),
    };
    let path = path.to_string_lossy().into_owned();
    skrib_format::write_bundle(&path, shape, &f.b).unwrap();
    let mut read = f.clone();
    read.b = skrib_format::read_bundle(&path).unwrap();
    read
}

const SHAPES: [skrib_format::SkribShape; 2] = [
    skrib_format::SkribShape::ZipFile,
    skrib_format::SkribShape::ExplodedFolder,
];

/// `mine` with `other` brought in, each read off a single file, then off a folder, with
/// the snapshots they hold and without: what each of `days` shows, the same in all four,
/// and whether it was said. A day not said shows its first figure, the exact one; a day
/// said shows this project's own.
fn exact_or_said(mine: &File, other: &File, days: &[(i64, i64)], clock: &mut Clock) {
    for shape in SHAPES {
        for snapshots in [true, false] {
            let (m, o) = (through(mine, shape), through(other, shape));
            let (m, o) = if snapshots {
                (m, o)
            } else {
                (without_snapshots(&m), without_snapshots(&o))
            };
            let (z, notices) = merge(&m, &o, 0, clock);
            for (d, exact) in days {
                let said = notices.contains(&Notice::DayKeptMine { day: day(*d) });
                let figure = if said { shows(&m, *d) } else { *exact };
                assert_eq!(
                    shows(&z, *d),
                    figure,
                    "day {d}, {shape:?}, snapshots {snapshots}, said {said}"
                );
                let short =
                    !z.b.lineage
                        .record
                        .as_ref()
                        .unwrap()
                        .short_of(&day(*d))
                        .is_empty();
                assert_eq!(short, said, "named short as it is said");
            }
        }
    }
}

/// The desktop and a laptop on 3.6.2, the laptop's file "Save a copy for another device"
/// of the desktop's: a hundred words on day 1, then the laptop wrote 20 on day 2 and the
/// desktop `desktop`, and the laptop's file was brought in.
fn a_laptop_on_3_6_2(desktop: i64, clock: &mut Clock) -> (File, File) {
    let mut d = start(0, clock);
    write(&mut d, 1, 100, clock);
    let mut l = fork(&mut d, clock);
    if desktop != 0 {
        write(&mut d, 2, desktop, clock);
    }
    write_with_3_6_2(&mut l, 2, 20, clock);
    let (z, notices) = merge(&d, &l, d.count + 20, clock);
    assert!(!left_out(&notices));
    assert_eq!((shows(&z, 1), shows(&z, 2)), (100, 20 + desktop));
    (z, l)
}

/// Review 2, major 1. The laptop, on 3.6.2, was brought in once (7 and 20 words on day 2:
/// 27), and goes on from its own file: 4 words on day 3 and none on day 2. Its record says
/// nothing of the state brought in the first time: counted from the only state it does
/// name, day 2 showed 47.
#[test]
fn a_laptop_on_3_6_2_brought_in_again_never_counts_its_words_twice() {
    for updated in [false, true] {
        let mut clock = Clock(0);
        let (desktop, mut laptop) = a_laptop_on_3_6_2(7, &mut clock);
        write_with_3_6_2(&mut laptop, 3, 4, &mut clock);
        if updated {
            opened_here(&mut laptop, &mut clock);
        }
        exact_or_said(&desktop, &laptop, &[(1, 100), (2, 27), (3, 4)], &mut clock);
    }
}

/// Review 2, major 1: the laptop wrote 5 more on day 2 after it was brought in. With
/// nothing written on the desktop that day, 45 was shown for 25; with 7, 52 for 32.
#[test]
fn a_laptop_on_3_6_2_that_wrote_more_that_day_is_counted_once_or_said() {
    for (desktop, exact) in [(0, 25), (7, 32)] {
        for updated in [false, true] {
            let mut clock = Clock(0);
            let (desktop, mut laptop) = a_laptop_on_3_6_2(desktop, &mut clock);
            write_with_3_6_2(&mut laptop, 2, 5, &mut clock);
            if updated {
                opened_here(&mut laptop, &mut clock);
            }
            exact_or_said(&desktop, &laptop, &[(1, 100), (2, exact)], &mut clock);
        }
    }
}

/// Once the laptop is on this build and has been brought in, the state it was brought in
/// at is on its record, and its days are counted whole again.
#[test]
fn a_laptop_updated_and_brought_in_is_counted_whole_from_then_on() {
    let mut clock = Clock(0);
    let (desktop, mut laptop) = a_laptop_on_3_6_2(7, &mut clock);
    write_with_3_6_2(&mut laptop, 3, 4, &mut clock);
    opened_here(&mut laptop, &mut clock);
    let (mut desktop, _) = merge(&desktop, &laptop, 131, &mut clock);
    write(&mut desktop, 4, 10, &mut clock);
    write(&mut laptop, 4, 30, &mut clock);
    let (z, notices) = merge(&desktop, &laptop, 171, &mut clock);
    assert_eq!((shows(&z, 3), shows(&z, 4)), (4, 40));
    assert!(!notices.contains(&Notice::DayKeptMine { day: day(4) }));
}

/// Review 2, major 1, the other way in: a copy whose `lineage.ron` is damaged, or gone.
/// The desktop took in the laptop's word of day 2; the laptop's record is then lost, and
/// its file brought in again with another word on day 3. Its snapshots left or not, the
/// word of day 2 is never counted twice. And a file that took such a copy in does not
/// pass for one that knows every state behind it.
#[test]
fn a_copy_whose_record_is_lost_never_counts_a_word_twice() {
    for damaged in [true, false] {
        for snapshots in [true, false] {
            let mut clock = Clock(0);
            let mut desktop = start(0, &mut clock);
            write(&mut desktop, 1, 100, &mut clock);
            let mut laptop = fork(&mut desktop, &mut clock);
            write(&mut laptop, 2, 1, &mut clock);
            let (desktop, _) = merge(&desktop, &laptop, 101, &mut clock);
            write(&mut laptop, 3, 1, &mut clock);
            let lost = losing_its_record(&laptop, damaged, snapshots);
            assert!(lost.b.lineage.record.is_none());
            let (z, _) = merge(&desktop, &lost, 102, &mut clock);
            assert_eq!((shows(&z, 1), shows(&z, 2)), (100, 1));
            let record = z.b.lineage.record.as_ref().unwrap();
            assert_eq!(
                record.forgotten.taken_in,
                u64::MAX,
                "what it named is not known"
            );
        }
    }
}

/// `f` read back from a folder whose `lineage.ron` was damaged, or is gone, its snapshots
/// with it when `snapshots` is false.
fn losing_its_record(f: &File, damaged: bool, snapshots: bool) -> File {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Novel");
    let path = folder.to_string_lossy().into_owned();
    skrib_format::write_bundle(&path, skrib_format::SkribShape::ExplodedFolder, &f.b).unwrap();
    let record = folder.join(lineage::LINEAGE_FILE);
    if damaged {
        std::fs::write(&record, "(version: 1, head: (fp: \"").unwrap();
    } else {
        std::fs::remove_file(&record).unwrap();
    }
    if !snapshots {
        let _ = std::fs::remove_dir_all(folder.join(lineage::LINEAGE_DIR));
    }
    let mut read = f.clone();
    read.b = skrib_format::read_bundle(&path).unwrap();
    read
}

/// Review 2, major 2. The desktop and a copy wrote 10 and 20 on day 2, joined to 30. The
/// project goes to a laptop on 3.6.2, which opens and saves it. The desktop writes on day
/// 3 and brings it back: day 2 showed 10, and day 1, the first of the history, nothing.
/// Then with 5 more on day 2 on the desktop, which showed 15 for 35.
#[test]
fn rows_that_went_through_3_6_2_never_replace_this_files_own() {
    for more in [0, 5] {
        let mut clock = Clock(0);
        let mut desktop = start(0, &mut clock);
        write(&mut desktop, 1, 100, &mut clock);
        let mut copy = fork(&mut desktop, &mut clock);
        write(&mut desktop, 2, 10, &mut clock);
        write(&mut copy, 2, 20, &mut clock);
        let (mut desktop, _) = merge(&desktop, &copy, 130, &mut clock);
        assert_eq!((shows(&desktop, 1), shows(&desktop, 2)), (100, 30));
        let mut laptop = fork(&mut desktop, &mut clock);
        saved_by_3_6_2(&mut laptop);
        assert_eq!((shows(&laptop, 1), shows(&laptop, 2)), (0, 10));
        if more > 0 {
            write(&mut desktop, 2, more, &mut clock);
        }
        write(&mut desktop, 3, 7, &mut clock);
        let days = [(1, 100), (2, 30 + more), (3, 7)];
        exact_or_said(&desktop, &laptop, &days, &mut clock);
        exact_or_said(&laptop, &desktop, &days, &mut clock);
        // Not written on by the laptop, nothing is said of the days: with no snapshot
        // either, but of the one written on since.
        for (p, q) in [(&desktop, &laptop), (&laptop, &desktop)] {
            let (z, notices) = merge(p, q, 137 + more, &mut clock);
            assert!(!left_out(&notices), "{notices:?}");
            assert_eq!((shows(&z, 1), shows(&z, 2)), (100, 30 + more));
            let (z, notices) = merge(&without_snapshots(p), &without_snapshots(q), 0, &mut clock);
            assert_eq!(shows(&z, 1), 100);
            assert_eq!(left_out(&notices), more > 0);
        }
    }
}

/// Review 2, major 2: 5 words written on the joined day with 3.6.2. The row is not the one
/// the two files had in common: it shows 35, and with the desktop's own 4 that day, 39.
#[test]
fn a_row_3_6_2_wrote_more_words_on_is_not_taken_for_the_one_it_was() {
    for (more, updated) in [(0, false), (4, false), (0, true), (4, true)] {
        let mut clock = Clock(0);
        let mut desktop = start(0, &mut clock);
        write(&mut desktop, 1, 100, &mut clock);
        let mut copy = fork(&mut desktop, &mut clock);
        write(&mut desktop, 2, 10, &mut clock);
        write(&mut copy, 2, 20, &mut clock);
        let (mut desktop, _) = merge(&desktop, &copy, 130, &mut clock);
        // The merge starts its day again on the merged text.
        {
            let row = desktop
                .b
                .progress_snapshots
                .iter_mut()
                .find(|r| r.day == day(2))
                .unwrap();
            row.total_word_count = 130;
            row.baseline_word_count = Some(100);
            row.updated_at = clock.tick();
        }
        desktop.b = saved(desktop.b, &clock.tick());
        let mut laptop = fork(&mut desktop, &mut clock);
        write_with_3_6_2(&mut laptop, 2, 5, &mut clock);
        if updated {
            opened_here(&mut laptop, &mut clock);
            write(&mut laptop, 2, 1, &mut clock);
        }
        let typed = if updated { 6 } else { 5 };
        if more > 0 {
            write(&mut desktop, 2, more, &mut clock);
        }
        let days = [(1, 100), (2, 30 + more + typed)];
        exact_or_said(&desktop, &laptop, &days, &mut clock);
        let (z, notices) = merge(&desktop, &laptop, 0, &mut clock);
        assert_eq!(shows(&z, 2), 30 + more + typed, "the snapshot is there");
        assert!(!left_out(&notices));
    }
}

/// Review 2, major 2: 25 days of history in a folder a sync service keeps, no snapshot
/// anywhere, one save by 3.6.2 and a day written on each side. The days nobody wrote on
/// are not said, nor named short.
#[test]
fn a_history_saved_once_by_3_6_2_says_nothing_of_the_days_nobody_wrote_on() {
    let mut clock = Clock(0);
    let mut desktop = start(0, &mut clock);
    for d in 1..=25 {
        write(&mut desktop, d, 10 + d, &mut clock);
    }
    let mut laptop = desktop.clone();
    laptop.scene = 3;
    write_with_3_6_2(&mut laptop, 27, 8, &mut clock);
    write(&mut desktop, 26, 9, &mut clock);
    for (p, q) in [(&desktop, &laptop), (&laptop, &desktop)] {
        let (p, q) = (
            through(p, skrib_format::SkribShape::ExplodedFolder),
            through(q, skrib_format::SkribShape::ExplodedFolder),
        );
        let (z, notices) = merge(&p, &q, 0, &mut clock);
        assert!(!left_out(&notices), "{notices:?}");
        assert!(z.b.lineage.record.as_ref().unwrap().short_days.is_empty());
        for d in 1..=25 {
            assert_eq!(shows(&z, d), 10 + d, "day {d}");
        }
        assert_eq!((shows(&z, 26), shows(&z, 27)), (9, 8));
    }
}

/// A row with no baseline is measured from the row of the day before. Taken from the copy
/// into a history where another count stands there, it still shows what it showed: the
/// laptop's 4 words of day 3, on 3.6.2, are not made 17 by the desktop's own day 2.
#[test]
fn a_day_taken_from_the_copy_shows_what_it_showed_there() {
    let mut clock = Clock(0);
    let (mut desktop, mut laptop) = a_laptop_on_3_6_2(7, &mut clock);
    write_with_3_6_2(&mut laptop, 3, 4, &mut clock);
    let (z, _) = merge(&desktop, &laptop, 131, &mut clock);
    assert_eq!(shows(&z, 3), 4);
    // And a row of this project, a day of the copy's put before it.
    write_with_3_6_2(&mut desktop, 5, 6, &mut clock);
    write_with_3_6_2(&mut laptop, 4, 50, &mut clock);
    let showed = shows(&desktop, 5);
    let (z, _) = merge(&desktop, &laptop, 0, &mut clock);
    assert_eq!((shows(&z, 4), shows(&z, 5)), (50, showed));
}

/// A project of Japanese is counted by another rule in 3.6.2: its count and this build's
/// are not two counts of one text, and the difference between them is no figure. The day
/// is kept and said; a day only the copy holds is taken, and said to lack words.
#[test]
fn a_day_counted_by_two_rules_is_never_measured_across_them() {
    let mut clock = Clock(0);
    let mut desktop = start(0, &mut clock);
    desktop.b.manifest.work.dict_language = vec!["ja-JP".into()];
    write(&mut desktop, 1, 100, &mut clock);
    let mut laptop = fork(&mut desktop, &mut clock);
    write(&mut desktop, 2, 7, &mut clock);
    laptop.count = 30;
    write_with_3_6_2(&mut laptop, 2, 5, &mut clock);
    write_with_3_6_2(&mut laptop, 3, 5, &mut clock);
    let (z, notices) = merge(&desktop, &laptop, 0, &mut clock);
    assert_eq!(shows(&z, 2), 7);
    assert!(notices.contains(&Notice::DayKeptMine { day: day(2) }));
    // Day 3 is measured from 3.6.2's own day 2, by its own rule.
    assert_eq!(shows(&z, 3), 5);
    assert!(!notices.contains(&Notice::DayShortInCopy { day: day(3) }));
    let mut idle = fork(&mut desktop, &mut clock);
    let mut other = fork(&mut idle, &mut clock);
    other.count = 40;
    write_with_3_6_2(&mut other, 4, 5, &mut clock);
    write(&mut idle, 5, 1, &mut clock);
    let (_, notices) = merge(&idle, &other, 0, &mut clock);
    assert!(notices.contains(&Notice::DayShortInCopy { day: day(4) }));
}

/// What the forests found, kept: each sequence, before the rule it names, showed another
/// figure than the words written, and said nothing.
#[test]
fn the_sequences_the_forests_found_stay_exact_or_said() {
    use Op::*;
    let of_three = |more: &[Op]| {
        let mut ops = vec![
            Write(0, 0, 100),
            NextDay,
            Fork(0),
            Fork(0),
            Write(0, 0, 10),
            Write(2, 1, 20),
            Merge(0, 2),
        ];
        ops.extend_from_slice(more);
        ops
    };
    let sequences: [(&str, Vec<Op>, Option<usize>); 11] = [
        (
            "a figure given back is not counted again from a state that showed none",
            vec![
                Fork(0),
                Fork(0),
                OldWrite(2, 0, 1),
                Merge(0, 2),
                Duplicate(3),
                Write(3, 0, 0),
                Write(2, 0, 0),
                Merge(2, 1),
                Merge(2, 3),
            ],
            None,
        ),
        (
            "of the merges a record forgot, others may come before the latest",
            vec![
                Fork(0),
                Write(1, 0, 0),
                Write(2, 0, 1),
                NextDay,
                Merge(1, 2),
                OldSave(1),
                Fork(0),
                Churn(1),
                Merge(2, 1),
            ],
            Some(1),
        ),
        (
            "a Book first held by a row 3.6.2 wrote shows nothing there",
            vec![
                OldSave(0),
                RemoveBook(0, 1),
                Fork(0),
                NextDay,
                Lose(0, false, false),
                OldWrite(1, 1, 1),
                Fork(2),
                Merge(1, 2),
                Merge(0, 1),
                Merge(2, 3),
            ],
            None,
        ),
        (
            "one bare row in two files, given back in one alone",
            vec![
                Duplicate(0),
                Write(1, 0, 1),
                NextDay,
                Churn(2),
                NextDay,
                Merge(1, 0),
                OldSave(0),
                OldSave(1),
                Write(0, 0, 0),
                Merge(2, 1),
            ],
            None,
        ),
        (
            "one bare row that shows another figure in each of two files",
            vec![
                Fork(0),
                OldWrite(1, 0, 1),
                NextDay,
                OldWrite(2, 0, 0),
                NextDay,
                Merge(1, 0),
                OldSave(1),
                Shared(0, 0, 0, 0),
                Merge(1, 2),
            ],
            None,
        ),
        (
            "a row found after a merge is not measured, nor shown as it stands",
            vec![
                Duplicate(0),
                Write(1, 0, 0),
                Fork(1),
                Fork(3),
                Write(3, 0, 1),
                NextDay,
                Merge(2, 3),
                OldSave(2),
                Merge(0, 2),
            ],
            None,
        ),
        (
            "two rows of one count written at two instants are two",
            vec![
                OldSave(0),
                Duplicate(0),
                OldWrite(1, 1, 1),
                Write(1, 1, -1),
                Merge(0, 1),
            ],
            None,
        ),
        (
            "a day only the copy holds, that nothing can measure",
            vec![
                Fork(0),
                Duplicate(0),
                RemoveBook(0, 0),
                NextDay,
                Write(0, 0, 1),
                OldSave(3),
                Churn(3),
                Merge(1, 0),
            ],
            None,
        ),
        (
            "a row joined, then saved bare, that reads as the one it was",
            vec![
                Fork(0),
                NextDay,
                Write(1, 0, 1),
                Fork(0),
                Duplicate(0),
                OldWrite(0, 0, 0),
                NextDay,
                Send(0, 2),
                Merge(0, 1),
                OldWrite(0, 0, 0),
                Merge(2, 0),
            ],
            None,
        ),
        (
            "a file in the place of one that lost its record",
            of_three(&[
                Write(1, 0, 1),
                Merge(1, 2),
                Send(0, 2),
                NextDay,
                Merge(2, 1),
                Lose(2, false, false),
                Send(0, 1),
                NextDay,
                Merge(2, 0),
            ]),
            None,
        ),
        (
            "two files saved bare after each took the other in",
            vec![
                Churn(0),
                Fork(0),
                Fork(0),
                NextDay,
                Shared(0, 2, 0, 1),
                OldSave(0),
                NextDay,
                Merge(1, 0),
                Merge(3, 2),
                Fork(0),
                OldSave(3),
                Merge(1, 0),
                Merge(3, 1),
            ],
            None,
        ),
    ];
    for (what, ops, cap) in sequences {
        if let Err(e) = forest(ops, cap) {
            panic!("{what}: {e}");
        }
    }
}

/// A laptop saved the project with 3.6.2, was updated, and is brought into the desktop. It
/// then takes in a file that never went through 3.6.2, which gives its day 1 back what
/// 3.6.2 had dropped, and both write on that day. The state the two have in common showed
/// none of the 100 words: counted from it, the day would show them twice.
#[test]
fn a_day_two_files_were_given_back_is_not_counted_from_the_state_that_lacked_it() {
    let mut clock = Clock(0);
    let mut desktop = start(0, &mut clock);
    write(&mut desktop, 1, 100, &mut clock);
    let mut third = fork(&mut desktop, &mut clock);
    let mut laptop = fork(&mut desktop, &mut clock);
    saved_by_3_6_2(&mut laptop);
    set_text(&mut laptop.b, laptop.scene, "Saved with 3.6.2.\n");
    let from_laptop = fork(&mut laptop, &mut clock);
    assert_eq!(shows(&from_laptop, 1), 0);
    write(&mut desktop, 2, 1, &mut clock);
    write(&mut third, 2, 1, &mut clock);
    let mut brought_in = |f: &File, other: &File| {
        let (f, notices) = merge(f, other, 101, &mut clock);
        assert!(!left_out(&notices), "{notices:?}");
        assert_eq!(shows(&f, 1), 100);
        f
    };
    let mut desktop = brought_in(&desktop, &from_laptop);
    let mut laptop = brought_in(&laptop, &third);
    write(&mut desktop, 1, 5, &mut clock);
    write(&mut laptop, 1, 4, &mut clock);
    for (mine, other, own) in [(&desktop, &laptop, 105), (&laptop, &desktop, 104)] {
        let (z, notices) = merge(mine, other, 111, &mut clock);
        let said = notices.contains(&Notice::DayKeptMine { day: day(1) });
        assert_eq!(shows(&z, 1), if said { own } else { 109 });
    }
}

/// Two files hold the same content, and the copy's record names a state whose words of
/// day 1 are not in it that this project was never told of: said, and named here too.
#[test]
fn a_file_of_the_same_content_tells_what_its_day_lacks() {
    let mut clock = Clock(0);
    let mut mine = start(0, &mut clock);
    write(&mut mine, 1, 10, &mut clock);
    let mut other = mine.clone();
    let left_out_of_it = "a".repeat(32);
    let record = other.b.lineage.record.as_mut().unwrap();
    record.short_days.insert(lineage::ShortDay {
        day: day(1),
        state: left_out_of_it.clone(),
    });
    let (z, notices) = merge(&mine, &other, 10, &mut clock);
    assert!(notices.contains(&Notice::DayKeptMine { day: day(1) }));
    let record = z.b.lineage.record.as_ref().unwrap();
    assert!(record.short_of(&day(1)).contains(left_out_of_it.as_str()));
    // Told once, it is not said again.
    let (_, notices) = merge(&z, &other, 10, &mut clock);
    assert!(!left_out(&notices));
}

/// Two files put side by side by hand, each with as many words on the same day and no
/// state on record in common: the day keeps this file's 49 of the 98 written, and says
/// so, though the two rows say the same.
#[test]
fn equal_counts_with_no_state_in_common_are_said_when_the_day_is_named_short() {
    let mut clock = Clock(0);
    let mut mine = start(0, &mut clock);
    let mut other = File {
        b: mine.b.clone(),
        ..mine.clone()
    };
    for f in [&mut mine, &mut other] {
        f.b.lineage = Default::default();
        write(f, 1, 49, &mut clock);
    }
    let (m, notices) = merge(&mine, &other, 98, &mut clock);
    assert_eq!(shows(&m, 1), 49);
    assert!(left_out(&notices), "{notices:?}");
    let record = m.b.lineage.record.as_ref().unwrap();
    assert!(!record.short_of(&day(1)).is_empty());
}

/// A day spelled another way in the copy is the same day: joined, and named short under
/// one name.
#[test]
fn a_day_spelled_another_way_is_the_same_day() {
    let mut clock = Clock(0);
    let mut mine = start(100, &mut clock);
    let mut other = fork(&mut mine, &mut clock);
    write(&mut mine, 2, 10, &mut clock);
    write(&mut other, 2, 20, &mut clock);
    for row in &mut other.b.progress_snapshots {
        row.day = row.day.replace("+00:00", "Z");
    }
    let at = clock.tick();
    other.b = saved(other.b, &at);
    let (m, notices) = merge(&mine, &other, 130, &mut clock);
    let rows = |f: &File| f.b.progress_snapshots.len();
    assert_eq!((rows(&m), shows(&m, 2)), (rows(&mine), 30));
    assert!(!left_out(&notices), "{notices:?}");
    let other = without_snapshots(&other);
    let (m, notices) = merge(&without_snapshots(&mine), &other, 130, &mut clock);
    assert!(left_out(&notices));
    assert_eq!(shows(&m, 2), 10);
    let record = m.b.lineage.record.as_ref().unwrap();
    let named: BTreeSet<&str> = record.short_days.iter().map(|s| s.day.as_str()).collect();
    assert_eq!(named, BTreeSet::from([day(2).as_str()]));
}
