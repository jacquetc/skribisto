// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What each day of the progress history shows as written: the one rule the window
//! reads the history by, and the one the records keep the history to.
//!
//! The history is read one series at a time: a Book's counts, or the totals. A day's
//! entry holds the cumulative count recorded for it and, when it has one, the baseline
//! its day is measured from. A day shows as written its count less its baseline, and
//! never less than nothing. An entry with no baseline (a row recorded before every row
//! carried one) is measured from the count of the entry before it, and shows nothing
//! when there is none: there is nothing to measure it from.
//!
//! A day held by several rows (two copies brought together, or a hand-edited history)
//! is read from the one written last, the very row a record takes the day's figure
//! from ([`one_per_day`]).
//!
//! The count a series stands at is the one taken last: the row of the whole history,
//! of whatever day, written last ([`taken_last`]). A record counts the words since from
//! it, and the window reads it as the current count. It is not the newest day's: a row
//! can be filed under a later day than today by a calendar ahead of the writer's.
//!
//! Which rows a clock can have written is one question for the whole history, not one
//! per series: the [`horizon`] is anchored on the days of every row, whatever series it
//! holds, closed over the step a record is stamped by ([`reach`]), and every reader
//! passes the rows ([`taken_last`]'s `history`). A record is stamped
//! after every row inside that horizon, so it is the count taken last of every series
//! it holds. Anchored on one series' days, a Book whose latest day is earlier than the
//! history's would leave out the very row a record of it had just written.
//!
//! Hand-written, not generated.

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use skribisto_model::counting::written_order;

/// How far ahead a row can have been written by a clock that was merely wrong: a
/// century, counted from [`horizon`]'s anchor. A row stamped further ahead was not
/// written by any clock that told the time; it is not taken for the count taken last,
/// and no row is stamped after it. Without this bound a row stamped at the end of what
/// a project file can hold would push every row written after it past that end, and
/// the file would no longer open.
pub const BEYOND_ANY_CLOCK: TimeDelta = TimeDelta::days(36_525);

/// The latest instant a row of a history whose days are `days` (the days of every row of
/// it, whatever series each holds) can have been written
/// at by a clock that told the time, as of `now`: a century ([`BEYOND_ANY_CLOCK`])
/// after the later of `now` and the end of the latest of those days that is itself
/// within a century of `now`. `None` when that is past what an instant can hold:
/// nothing is then beyond.
///
/// Anchored on the days and not on `now` alone, so that a small change of the clock
/// cannot move a row out: a row accepted as written last, and every row then stamped
/// after it (a millisecond each), belong to days of the history, and stay within a
/// century of the end of the latest of them however the clock is set back. A day
/// itself beyond a century of `now` anchors nothing: it was not given by a calendar
/// that told the date either.
pub fn horizon(
    days: impl IntoIterator<Item = NaiveDate>,
    now: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    let limit = now.checked_add_signed(BEYOND_ANY_CLOCK);
    let anchor = days
        .into_iter()
        .filter_map(|d| d.succ_opt()?.and_hms_opt(0, 0, 0).map(|t| t.and_utc()))
        .filter(|end| limit.is_some_and(|limit| *end <= limit))
        .fold(now, DateTime::max);
    anchor.checked_add_signed(BEYOND_ANY_CLOCK)
}

/// How far after a row a record is stamped: one millisecond, the coarsest an instant
/// is kept to anywhere (the entity's own serialized form), so the order holds whatever
/// an instant goes through.
pub const STAMP_STEP: TimeDelta = TimeDelta::milliseconds(1);

/// The latest instant a row of the history `rows` (each row's day, and the instant it
/// was last written) is taken as written by a clock, as of `now`: the [`horizon`] of
/// their days, and past it every row stamped within [`STAMP_STEP`] after one taken so,
/// as a record stamps itself after the rows it takes. Without that closure a row inside
/// the horizon by less than a step would be followed by a record stamped just past it,
/// which no reader would take for the count taken last until the clock moved on. The
/// bound grows by one step a row at most. `None` when nothing is beyond.
pub fn reach(
    rows: impl IntoIterator<Item = (NaiveDate, DateTime<Utc>)>,
    now: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    let rows: Vec<(NaiveDate, DateTime<Utc>)> = rows.into_iter().collect();
    let mut bound = horizon(rows.iter().map(|(day, _)| *day), now)?;
    let mut stamps: Vec<DateTime<Utc>> = rows.iter().map(|(_, at)| *at).collect();
    stamps.sort();
    for at in stamps {
        if at > bound {
            break;
        }
        if let Some(next) = at.checked_add_signed(STAMP_STEP) {
            bound = bound.max(next);
        }
    }
    Some(bound)
}

/// One day's entry in one series of the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DayCount {
    pub date: NaiveDate,
    /// The cumulative count recorded for the day.
    pub words: i64,
    /// The count the day's words are measured from. `None` on a row recorded before
    /// every row carried one: it is then measured from the entry before it.
    pub baseline: Option<i64>,
}

/// `entries`, each with the instant its row was last written, as the history reads
/// them: in the order of their days, one per day, the one written last ([`written_key`]:
/// of two written at the same instant, the larger count, then the larger baseline). Two
/// equal on all of these show the same, so the order they are given in never decides.
pub fn one_per_day(entries: Vec<(DayCount, DateTime<Utc>)>) -> Vec<DayCount> {
    one_per_day_of(entries.into_iter().map(|(e, at)| (e, at, ())).collect())
        .into_iter()
        .map(|(e, ())| e)
        .collect()
}

/// [`one_per_day`], each entry with what it was read from.
pub fn one_per_day_of<T>(mut entries: Vec<(DayCount, DateTime<Utc>, T)>) -> Vec<(DayCount, T)> {
    entries.sort_by_key(|(d, at, _)| (d.date, written_key(d, *at)));
    let mut out: Vec<(DayCount, T)> = Vec::with_capacity(entries.len());
    for (d, _, t) in entries {
        match out.last_mut() {
            Some(last) if last.0.date == d.date => *last = (d, t),
            _ => out.push((d, t)),
        }
    }
    out
}

/// Of `entries`, each with the instant its row was last written, the count taken last
/// as of `now`: the one written last ([`written_key`], then the later day), leaving out
/// a row stamped past the [`reach`] of `history`, every row of the history the entries
/// are read from (its day and the instant it was written; not only the rows holding
/// their series).
///
/// A row left out so is still read for its own day ([`one_per_day`]): the day shows what
/// it holds, and a record of that day keeps what the day showed, as for any day. It is
/// only never the count others are counted from, nor one rows are stamped after.
pub fn taken_last<T>(
    entries: impl IntoIterator<Item = (DayCount, DateTime<Utc>, T)>,
    history: impl IntoIterator<Item = (NaiveDate, DateTime<Utc>)>,
    now: DateTime<Utc>,
) -> Option<(DayCount, DateTime<Utc>, T)> {
    taken_last_by(entries, history, now, |_| ())
}

/// [`taken_last`], a full tie (same instant, count, baseline and day) broken by `tie`,
/// the larger last, so that the order is total.
pub fn taken_last_by<T, K: Ord>(
    entries: impl IntoIterator<Item = (DayCount, DateTime<Utc>, T)>,
    history: impl IntoIterator<Item = (NaiveDate, DateTime<Utc>)>,
    now: DateTime<Utc>,
    tie: impl Fn(&T) -> K,
) -> Option<(DayCount, DateTime<Utc>, T)> {
    let horizon = reach(history, now);
    entries
        .into_iter()
        .filter(|(_, at, _)| horizon.is_none_or(|h| *at <= h))
        .max_by_key(|(d, at, t)| (written_key(d, *at), d.date, tie(t)))
}

/// Where `entry`, written at `at`, stands in the order rows are taken as written
/// (`skribisto_model::counting::written_order`).
pub fn written_key(entry: &DayCount, at: DateTime<Utc>) -> (DateTime<Utc>, i64, Option<i64>) {
    written_order(at, entry.words, entry.baseline)
}

/// The count `entry` is measured from: its baseline, or the count of the entry before
/// it. `None` for a first entry with no baseline, which shows nothing.
pub fn start(entry: &DayCount, before: Option<&DayCount>) -> Option<i64> {
    entry.baseline.or(before.map(|b| b.words))
}

/// The words `entry` shows as written, the entry `before` it in the history given:
/// `None` when it has nothing to be measured from.
pub fn written(entry: &DayCount, before: Option<&DayCount>) -> Option<i64> {
    let from = start(entry, before)?;
    Some(entry.words.saturating_sub(from).max(0))
}

/// Each day of `history` (in order, one per day: [`one_per_day`]) with the words it
/// shows as written. The first entry is left out when it shows nothing, with a baseline
/// or without, as it always was: a series' first day is drawn only for words written
/// on it.
pub fn days_written(history: &[DayCount]) -> Vec<(NaiveDate, i64)> {
    history
        .iter()
        .enumerate()
        .filter_map(|(n, e)| {
            let before = n.checked_sub(1).map(|b| &history[b]);
            let words = written(e, before)?;
            (before.is_some() || words > 0).then_some((e.date, words))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The history `rows` make: each one's day and instant.
    fn rows_of<T>(rows: &[(DayCount, DateTime<Utc>, T)]) -> Vec<(NaiveDate, DateTime<Utc>)> {
        rows.iter().map(|(d, at, _)| (d.date, *at)).collect()
    }

    fn day(d: u32, words: i64, baseline: Option<i64>) -> DayCount {
        DayCount {
            date: NaiveDate::from_ymd_opt(2026, 11, d).unwrap(),
            words,
            baseline,
        }
    }

    fn at(minute: i64) -> DateTime<Utc> {
        DateTime::<Utc>::UNIX_EPOCH + chrono::TimeDelta::minutes(minute)
    }

    #[test]
    fn a_day_is_measured_from_its_baseline_or_the_day_before() {
        let history = one_per_day(vec![
            (day(3, 1300, Some(1250)), at(5)),
            (day(1, 900, None), at(1)),
            (day(2, 1000, None), at(2)),
            (day(2, 950, None), at(3)),
            (day(4, 1200, None), at(4)),
        ]);
        assert_eq!(history.len(), 4);
        assert_eq!(history[1].words, 950, "the day's row written last");
        assert_eq!(
            days_written(&history)
                .into_iter()
                .map(|(_, w)| w)
                .collect::<Vec<_>>(),
            vec![50, 50, 0]
        );
        assert_eq!(start(&history[0], None), None);
        assert_eq!(start(&history[2], Some(&history[1])), Some(1250));
    }

    /// A first entry with a baseline shows what it was measured from it: whether a row
    /// stands before it never changes what it shows. One that shows nothing is left
    /// out, as a first entry always was.
    #[test]
    fn a_first_entry_with_a_baseline_shows_its_figure() {
        let alone = [day(2, 500, Some(200))];
        assert_eq!(days_written(&alone), vec![(alone[0].date, 300)]);
        assert_eq!(days_written(&[day(2, 500, Some(500))]), vec![]);
        let after = [day(1, 100, None), day(2, 500, Some(200))];
        assert_eq!(days_written(&after), vec![(after[1].date, 300)]);
    }

    /// The count taken last is the row written last, whatever its day; a row stamped
    /// beyond any clock is not it.
    #[test]
    fn the_count_taken_last_is_the_row_written_last() {
        let now = at(100);
        let rows = vec![
            (day(5, 900, None), at(10), 'a'),
            (day(3, 1000, None), at(20), 'b'),
            (day(9, 50, None), DateTime::<Utc>::MAX_UTC, 'c'),
        ];
        let history = rows_of(&rows);
        assert_eq!(taken_last(rows, history, now).map(|(_, _, t)| t), Some('b'));
        assert_eq!(taken_last(Vec::<(DayCount, _, ())>::new(), [], now), None);
    }

    /// Written at the same instant, the larger count is read, in whatever order the
    /// rows come.
    #[test]
    fn two_rows_written_at_one_instant_read_the_same_in_any_order() {
        let a = (day(2, 800, None), at(1));
        let b = (day(2, 1000, None), at(1));
        assert_eq!(one_per_day(vec![a, b]), one_per_day(vec![b, a]));
        assert_eq!(one_per_day(vec![a, b])[0].words, 1000);
    }

    /// A row accepted as written last, just inside the horizon, and the rows
    /// stamped after it (a millisecond each, as a record stamps them), stay the
    /// count taken last when the clock is then set back a few minutes. Before, the
    /// horizon moved with the clock and they all fell out of it, and the next
    /// record counted from an older row.
    #[test]
    fn rows_stamped_after_the_one_written_last_stay_within_any_clock_set_back() {
        let now = DateTime::parse_from_rfc3339("2026-11-10T12:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let today = now.date_naive();
        let entry = |words| DayCount {
            date: today,
            words,
            baseline: Some(0),
        };
        let edge = now + BEYOND_ANY_CLOCK - TimeDelta::seconds(1);
        let rows = vec![
            (entry(100), now - TimeDelta::hours(1), 'a'),
            (entry(200), edge, 'b'),
            (entry(300), edge + TimeDelta::milliseconds(1), 'c'),
            (entry(400), edge + TimeDelta::milliseconds(2), 'd'),
        ];
        for set_back in [0, 5, 60 * 11] {
            let then = now - TimeDelta::minutes(set_back);
            assert_eq!(
                taken_last(rows.clone(), rows_of(&rows), then).map(|(_, _, t)| t),
                Some('d'),
                "set back {set_back} minutes"
            );
        }
    }

    /// A row stamped a century after the end of the latest day of its history, or
    /// later, was written by no clock: it is never the count taken last, and its day
    /// is still read from it, as any day (a record of that day keeps what it shows).
    #[test]
    fn a_row_beyond_any_clock_is_never_taken_last_and_still_shows_its_day() {
        let now = DateTime::parse_from_rfc3339("2026-11-10T12:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let today = now.date_naive();
        let end_of_today = today
            .succ_opt()
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
            .and_utc();
        let entry = |words| DayCount {
            date: today,
            words,
            baseline: Some(0),
        };
        let limit = end_of_today + BEYOND_ANY_CLOCK;
        assert_eq!(horizon([today], now), Some(limit));
        let rows = vec![
            (entry(100), now, 'a'),
            (entry(999), limit + TimeDelta::milliseconds(1), 'z'),
        ];
        assert_eq!(
            taken_last(rows.clone(), rows_of(&rows), now).map(|(_, _, t)| t),
            Some('a')
        );
        assert_eq!(
            taken_last(
                vec![(entry(100), now, 'a'), (entry(999), limit, 'y')],
                [(today, now), (today, limit)],
                now
            )
            .map(|(_, _, t)| t),
            Some('y'),
            "at the horizon itself, still a clock's"
        );
        let shown = one_per_day(rows.iter().map(|(e, at, _)| (*e, *at)).collect());
        assert_eq!(shown, vec![entry(999)], "its day is read from it");
        // A day itself beyond a century anchors nothing.
        let far = (now + BEYOND_ANY_CLOCK * 2).date_naive();
        assert_eq!(
            horizon([far], now),
            now.checked_add_signed(BEYOND_ANY_CLOCK)
        );
    }

    /// A full tie between two rows is broken by what the caller names, so the
    /// order they come in never decides.
    #[test]
    fn a_full_tie_is_broken_the_same_in_any_order() {
        let now = at(100);
        let a = (day(2, 1000, Some(900)), at(1), 1_i64);
        let b = (day(2, 1000, Some(900)), at(1), 2_i64);
        for rows in [vec![a, b], vec![b, a]] {
            assert_eq!(
                taken_last_by(rows, [(a.0.date, a.1)], now, |r| *r).map(|(_, _, r)| r),
                Some(2)
            );
        }
    }

    /// The horizon is the whole history's: a row of one series stamped past the
    /// horizon of that series' own days, and inside the one of every row's days, is
    /// read as a clock's, so a row written after it is the count taken last.
    #[test]
    fn the_horizon_is_anchored_on_every_row_of_the_history() {
        let now = DateTime::parse_from_rfc3339("2026-11-10T12:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let today = now.date_naive();
        let ahead = today + TimeDelta::days(30);
        let entry = |words| DayCount {
            date: today,
            words,
            baseline: Some(0),
        };
        let far = now + BEYOND_ANY_CLOCK + TimeDelta::days(10);
        let rows = vec![
            (entry(100), far, 'a'),
            (entry(180), far + TimeDelta::milliseconds(1), 'b'),
        ];
        // The series' own days alone: both rows are past its horizon.
        assert_eq!(taken_last(rows.clone(), rows_of(&rows), now), None);
        // The history holds a day thirty days ahead: both are inside, and the later
        // one is the count taken last.
        assert_eq!(
            taken_last(
                rows.clone(),
                rows_of(&rows).into_iter().chain([(ahead, now)]),
                now
            )
            .map(|(_, _, t)| t),
            Some('b')
        );
    }

    /// A row inside the horizon by less than a step, and the record stamped a step
    /// after it, as a record stamps itself: both are a clock's, and the record is the
    /// count taken last at once, without waiting for the clock to move on. A row past
    /// the horizon by more than a step after the last one taken is still left out.
    #[test]
    fn a_record_stamped_a_step_after_a_row_inside_the_horizon_is_inside_it() {
        let now = DateTime::parse_from_rfc3339("2026-11-10T12:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let past = now.date_naive() - TimeDelta::days(30);
        let entry = |words| DayCount {
            date: past,
            words,
            baseline: Some(0),
        };
        let edge = horizon([past], now).unwrap();
        assert_eq!(
            edge,
            now + BEYOND_ANY_CLOCK,
            "anchored on now: every day is past"
        );
        let rows = vec![
            (entry(100), edge, 'a'),
            (entry(110), edge + STAMP_STEP, 'b'),
            (entry(120), edge + STAMP_STEP * 2, 'c'),
            (entry(999), edge + STAMP_STEP * 4, 'z'),
        ];
        assert_eq!(reach(rows_of(&rows), now), Some(edge + STAMP_STEP * 3));
        assert_eq!(
            taken_last(rows.clone(), rows_of(&rows), now).map(|(_, _, t)| t),
            Some('c')
        );
    }
}
