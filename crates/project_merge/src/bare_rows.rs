// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The days of a file that a build keeping no baselines saved.
//!
//! Skribisto 3.6.2 opens a project of this format, and saves of each day's row its
//! counts alone ([`ProgressSnapshotFile::is_bare`]): not what the day is measured from,
//! nor the rule it was counted by, nor what it was joined from. Read as it stands, such
//! a row shows the rise since the row of the day before. That is what an ordinary day
//! showed already. It is another figure for a day two files were joined on (its
//! baseline is where the join is), for the first day of a history, and for the day a
//! build that keeps baselines had begun and 3.6.2 went on with.
//!
//! Its save leaves the instants and the counts of a row it does not write on as they
//! were, and gives a row it writes on new ones. So the rows are read for what they are
//! ([`counted`]), from the state the two files last had in common:
//!
//! - a row that is still that state's, or the other file's, is that row, and is given
//!   back what it lost;
//! - a row written on since goes on from what that state's row of the day showed: the
//!   words since are the rise of the count since the row written last before it;
//! - a row that is neither, or that cannot be measured (the common state's rows are not
//!   at hand, another file was brought into this one since, two counting rules), is one
//!   nothing is known of. The merge keeps this project's row of the day, and says so.

use crate::merge::{Days, Series, earlier, instant, lines_up, raw};
use common::entities::ContentRole;
use skrib_format::lineage::LineSince;
use skrib_format::{ProgressSnapshotFile, WorkBundle};
use skribisto_model::{counting, language};
use std::collections::{BTreeMap, BTreeSet};

/// The rows of a file, one a day, each showing what was written on its day, and the
/// days whose rows cannot be made to.
pub(crate) struct Counted {
    rows: BTreeMap<String, ProgressSnapshotFile>,
    pub(crate) unknown: BTreeSet<String>,
}

impl Counted {
    pub(crate) fn days(&self) -> Days<'_> {
        self.rows.iter().map(|(d, r)| (d.clone(), r)).collect()
    }
}

/// What [`counted`] reads a file's rows against.
pub(crate) struct Against<'a> {
    /// The other file's rows.
    pub(crate) other: &'a Days<'a>,
    /// What the file went through since the state the two last had in common.
    pub(crate) since: &'a LineSince,
    /// That state's rows, when they are at hand.
    pub(crate) common: Option<&'a Days<'a>>,
    /// Whether every counting rule counts the project alike ([`rules_agree`]).
    pub(crate) rules_agree: bool,
    /// Whether a day the other file does not hold is taken from this one (the copy's
    /// days are; this project's stay as they are).
    pub(crate) taken: bool,
}

/// The rows `own` of a file as `against` tells what they are (see the module docs). A row
/// that already shows what it should is left as it is.
pub(crate) fn counted(own: &Days<'_>, against: &Against<'_>) -> Counted {
    let mut rows: BTreeMap<String, ProgressSnapshotFile> = BTreeMap::new();
    let mut unknown: BTreeSet<String> = BTreeSet::new();
    let mut gone_on: Vec<(&String, &ProgressSnapshotFile)> = Vec::new();
    for (day, row) in own {
        let read = match against.read(day, row) {
            Read::AsItIs => (*row).clone(),
            Read::As(read) => *read,
            Read::GoneOn => {
                gone_on.push((day, row));
                (*row).clone()
            }
            Read::Unknown => {
                unknown.insert(day.clone());
                (*row).clone()
            }
        };
        rows.insert(day.clone(), read);
    }
    // Measured once every other row is given back the rule it was counted by.
    let given_back: Days<'_> = rows.iter().map(|(d, r)| (d.clone(), r)).collect();
    let mut measured = Vec::new();
    for (day, row) in gone_on {
        match against.gone_on(&given_back, day, row) {
            Some(read) if shows_alike(own, day, row, &Days::from([(day.clone(), &read)])) => {}
            Some(read) => measured.push((day, read)),
            None if !against.other.contains_key(day)
                && against.shows_its_day(&given_back, day, row) => {}
            None => {
                unknown.insert(day.clone());
            }
        }
    }
    drop(given_back);
    rows.extend(measured.into_iter().map(|(day, row)| (day.clone(), row)));
    Counted { rows, unknown }
}

/// Read alike the days whose bare row is the same in both files, `found` in them, when
/// one of the two alone was given back what it lost: the other is that row too, unless a
/// third file was brought in there. It may then have been joined with that file's words,
/// which its counts do not tell.
pub(crate) fn agree(found: [&Days<'_>; 2], read: [&mut Counted; 2], since: &[LineSince; 2]) {
    let [mine, theirs] = read;
    for (day, row) in found[0] {
        let Some(other) = found[1].get(day) else {
            continue;
        };
        if !(row.is_bare() && other.is_bare() && same_but_numbering(row, other)) {
            continue;
        }
        let given = [mine.rows[day] != **row, theirs.rows[day] != **other];
        let (to, from, merged) = match given {
            [true, false] => (&mut *theirs, &*mine, since[1].merged),
            [false, true] => (&mut *mine, &*theirs, since[0].merged),
            // Neither was: each shows the rise since its own day before, and where the two
            // differ, nothing says which of them was joined, or lost the row it rose from.
            [false, false] if !shows_alike(found[0], day, row, found[1]) => {
                theirs.unknown.insert(day.clone());
                continue;
            }
            _ => continue,
        };
        if merged {
            to.unknown.insert(day.clone());
        } else if !to.unknown.contains(day) && !from.unknown.contains(day) {
            let file_id = to.rows[day].file_id;
            let read = ProgressSnapshotFile {
                file_id,
                ..from.rows[day].clone()
            };
            to.rows.insert(day.clone(), read);
        }
    }
}

/// What a row is read as.
enum Read {
    AsItIs,
    As(Box<ProgressSnapshotFile>),
    /// Written on since the common state: to be measured ([`Against::gone_on`]).
    GoneOn,
    Unknown,
}

impl Against<'_> {
    fn read(&self, day: &str, row: &ProgressSnapshotFile) -> Read {
        let bare = row.is_bare();
        let there = self.other.get(day).copied();
        // A build that keeps baselines wrote every row but these, and a row it wrote
        // after one that does not takes the day up from what that one showed.
        if !(bare || self.since.unrecorded) || (there.is_none() && !self.taken) {
            return Read::AsItIs;
        }
        let was = self.common.and_then(|days| days.get(day)).copied();
        // A bare row found after a merge may have been joined by it and saved bare after,
        // and then nothing tells it from the one it was.
        let joined_for_all_it_says = bare && self.since.merged_then_unrecorded;
        if !joined_for_all_it_says && was.is_some_and(|was| same_but_numbering(was, row)) {
            return Read::AsItIs;
        }
        let as_row = |of: &ProgressSnapshotFile| {
            Read::As(Box::new(ProgressSnapshotFile {
                file_id: row.file_id,
                ..of.clone()
            }))
        };
        // With no other file brought in since, the row not written on is the common
        // state's: the other file's holds at least what that one did, since joining a day
        // changes neither its counts nor its instants. After a merge it may have been
        // joined with a third file's words, which its bare counts do not tell.
        if bare && let Some(of) = was.filter(|was| same_counts(was, row) && !self.since.merged) {
            return as_row(of);
        }
        if bare && let Some(of) = there.filter(|there| same_counts(there, row)) {
            let same = same_but_numbering(of, row);
            return if same && !joined_for_all_it_says {
                Read::AsItIs
            } else if self.since.merged {
                Read::Unknown
            } else {
                as_row(of)
            };
        }
        Read::GoneOn
    }

    /// Whether a day only this file holds, not measured, shows its words all the same:
    /// the rise since the day before, which is what its row was recorded as. Not when it
    /// may have been joined before its baseline was dropped, when no day before it holds
    /// the text or one of its Books, nor when the counts are of two rules. Nothing is
    /// asked of a file that never met this one and was never recorded: its first day
    /// shows nothing there either.
    fn shows_its_day(&self, own: &Days<'_>, day: &str, row: &ProgressSnapshotFile) -> bool {
        let risen = std::iter::once(Series::Total)
            .chain(row.book_item_ids.iter().map(|b| Series::Book(*b)))
            .all(|s| earlier(own, day, s).is_some());
        let never_met = self.since.common.is_none() && !self.since.unrecorded;
        !self.since.merged_then_unrecorded && (never_met || (risen && self.rules_agree))
    }

    /// `row`, written on since the common state, measured: the day shows what that
    /// state's row of it showed, and the rise of the count since the row written last
    /// before it. `None` when that cannot be told.
    fn gone_on(
        &self,
        own: &Days<'_>,
        day: &str,
        row: &ProgressSnapshotFile,
    ) -> Option<ProgressSnapshotFile> {
        if self.since.merged || (self.common.is_none() && self.other.contains_key(day)) {
            return None;
        }
        let was = self.common.and_then(|days| days.get(day)).copied();
        let at = instant(&row.updated_at)?;
        let mut last = was.map(|was| Some((instant(&was.updated_at)?, was)));
        for (d, r) in own.iter().filter(|(d, _)| *d != day) {
            let written = instant(&r.updated_at)?;
            if (d.as_str() < day) != (written < at) {
                // Days not written on in their order: by a clock set back, and the
                // instants no longer say what came before what.
                return None;
            }
            if written < at && last.flatten().is_none_or(|(l, _)| l < written) {
                last = Some(Some((written, r)));
            }
        }
        if was.is_some_and(|was| instant(&was.updated_at).is_none_or(|was| was >= at)) {
            return None;
        }
        let (_, last) = last??;
        let readable = lines_up(last)
            && lines_up(row)
            && was.is_none_or(lines_up)
            && (self.rules_agree || last.counting_rule == row.counting_rule)
            // A row with no Books of a text that had some says nothing of theirs.
            && (row.book_item_ids.is_empty()
                || !last.book_item_ids.is_empty()
                || last.total_word_count == 0);
        if !readable {
            return None;
        }
        let from = |last: i64, s: Series| {
            let showed = self
                .common
                .and_then(|days| raw(days, day, s))
                .filter(|_| was.is_some())
                .unwrap_or(0);
            i64::try_from(i128::from(last) - showed).ok()
        };
        let mut read = row.clone();
        read.baseline_word_count = Some(from(last.total_word_count, Series::Total)?);
        read.baseline_book_word_counts = row
            .book_item_ids
            .iter()
            .map(|book| {
                let n = last.book_item_ids.iter().position(|b| b == book);
                from(
                    n.map_or(0, |n| last.book_word_counts[n]),
                    Series::Book(*book),
                )
            })
            .collect::<Option<_>>()?;
        if let Some(was) = was.filter(|_| row.joined.is_empty()) {
            read.joined.clone_from(&was.joined);
        }
        Some(read)
    }
}

/// Whether `a` and `b` are one row, but for the numbers their files give them.
fn same_but_numbering(a: &ProgressSnapshotFile, b: &ProgressSnapshotFile) -> bool {
    same_counts(a, b)
        && a.counting_rule == b.counting_rule
        && a.baseline_word_count == b.baseline_word_count
        && a.baseline_book_word_counts == b.baseline_book_word_counts
        && a.joined == b.joined
}

/// Whether nobody wrote on the day between `a` and `b`: the same counts, written at the
/// same instants.
fn same_counts(a: &ProgressSnapshotFile, b: &ProgressSnapshotFile) -> bool {
    a.total_word_count == b.total_word_count
        && a.total_char_count == b.total_char_count
        && a.book_item_ids == b.book_item_ids
        && a.book_word_counts == b.book_word_counts
        && instant(&a.updated_at).is_some()
        && instant(&a.updated_at) == instant(&b.updated_at)
        && instant(&a.created_at) == instant(&b.created_at)
}

/// Whether `day` shows in the history `there` what its row `row` does in `own`, in every
/// series, and was joined from the same states.
fn shows_alike(own: &Days<'_>, day: &str, row: &ProgressSnapshotFile, there: &Days<'_>) -> bool {
    there.get(day).is_some_and(|read| read.joined == row.joined)
        && std::iter::once(Series::Total)
            .chain(row.book_item_ids.iter().map(|b| Series::Book(*b)))
            .all(|s| raw(own, day, s) == raw(there, day, s))
}

/// Whether the counting rules there have been count the text of `bundle` alike
/// (`skribisto_model::counting::RULE`): nothing in it is Chinese or Japanese, and no
/// item holds its prose in several rows.
pub(crate) fn rules_agree(bundle: &WorkBundle) -> bool {
    let by_words = |tags: &[String]| !counting::is_cjk_language(language::primary(tags));
    by_words(&bundle.manifest.work.dict_language)
        && bundle.binders.iter().flat_map(|b| &b.items).all(|i| {
            let prose = |p: &&skrib_format::ProseRef| p.role == ContentRole::SceneText;
            by_words(&i.item.dict_language) && i.item.prose_refs.iter().filter(prose).count() < 2
        })
}

/// The row `row` of `day`, taken from the history `from` into `merged`, showing what it
/// showed there. A series it holds with no baseline is measured from the row of the day
/// before, and that may be another row now: it is then given the count it was measured
/// from, or its own when it was measured from nothing and showed nothing. (The rule a
/// record keeps the days after its own by: `record_progress_snapshot_uc::kept_as_shown`.)
pub(crate) fn kept_as_shown(
    day: &str,
    row: &ProgressSnapshotFile,
    from: &Days<'_>,
    merged: &Days<'_>,
) -> Option<ProgressSnapshotFile> {
    // The count to measure `s` from, and whether the one it is measured from changes.
    let start = |s: Series, own: i64| {
        let was = earlier(from, day, s);
        (was.unwrap_or(own), was != earlier(merged, day, s))
    };
    let mut kept = row.clone();
    if row.baseline_word_count.is_none()
        && let (count, true) = start(Series::Total, row.total_word_count)
    {
        kept.baseline_word_count = Some(count);
    }
    if lines_up(row) && row.baseline_book_word_counts.is_empty() {
        let starts: Vec<(i64, bool)> = row
            .book_item_ids
            .iter()
            .zip(&row.book_word_counts)
            .map(|(book, count)| start(Series::Book(*book), *count))
            .collect();
        if starts.iter().any(|(_, changes)| *changes) {
            kept.baseline_book_word_counts = starts.into_iter().map(|(count, _)| count).collect();
        }
    }
    (kept != *row).then_some(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use skrib_format::JoinedPart;
    use skrib_format::lineage::Ancestor;

    fn key(d: u32) -> String {
        format!("2026-08-{d:02}T00:00:00+00:00")
    }

    /// Day `d`'s row, one Book in it holding every word, written at `hour` of that day.
    fn row(d: u32, hour: u32, count: i64, baseline: Option<i64>) -> ProgressSnapshotFile {
        let at = format!("2026-08-{d:02}T{hour:02}:00:00+00:00");
        ProgressSnapshotFile {
            file_id: u64::from(d),
            created_at: at.clone(),
            updated_at: at,
            day: key(d),
            total_word_count: count,
            total_char_count: None,
            book_item_ids: vec![1],
            book_word_counts: vec![count],
            counting_rule: if baseline.is_some() { 2 } else { 0 },
            baseline_word_count: baseline,
            baseline_book_word_counts: baseline.into_iter().collect(),
            joined: Vec::new(),
        }
    }

    fn days(rows: &[ProgressSnapshotFile]) -> Days<'_> {
        rows.iter().map(|r| (r.day.clone(), r)).collect()
    }

    /// A line that parted at a state on record and was saved by 3.6.2 since.
    fn since() -> LineSince {
        LineSince {
            common: Some(Ancestor {
                fp: "f".repeat(32),
                generation: 1,
                at: String::new(),
            }),
            merged: false,
            unrecorded: true,
            merged_then_unrecorded: false,
        }
    }

    /// What `own` is read as, against a copy's days `other` and, when they are at hand,
    /// the common state's rows: what each day shows, `None` for one that cannot be told.
    fn read(
        own: &[ProgressSnapshotFile],
        other: &[ProgressSnapshotFile],
        common: Option<&[ProgressSnapshotFile]>,
        since: &LineSince,
    ) -> Vec<Option<i128>> {
        let (own, other, common) = (days(own), days(other), common.map(days));
        let counted = counted(
            &own,
            &Against {
                other: &other,
                since,
                common: common.as_ref(),
                rules_agree: true,
                taken: true,
            },
        );
        own.keys()
            .map(|day| {
                let shows = raw(&counted.days(), day, Series::Total);
                shows.filter(|_| !counted.unknown.contains(day))
            })
            .collect()
    }

    #[test]
    fn a_day_written_on_since_goes_on_from_what_the_common_state_showed() {
        // Day 2 joined: 30 words up to 130, then 5 more with 3.6.2.
        let common = [row(1, 9, 100, Some(0)), row(2, 9, 130, Some(100))];
        let own = [row(1, 9, 100, None), row(2, 12, 135, None)];
        let shown = read(&own, &common, Some(&common), &since());
        assert_eq!(shown, [Some(100), Some(35)]);
        // With nothing of the common state at hand, the other file holding the day: not
        // the five words of the rise alone, nor any other figure.
        let shown = read(&own, &common, None, &since());
        assert_eq!(shown, [Some(100), None]);
        // Another file brought in since may have written on it too.
        let merged = LineSince {
            merged: true,
            ..since()
        };
        let shown = read(&own, &common, Some(&common), &merged);
        assert_eq!(shown[1], None);
    }

    #[test]
    fn a_day_written_on_since_keeps_what_it_was_joined_from() {
        let mut common = [row(2, 9, 130, Some(100))];
        common[0].joined = vec![JoinedPart {
            state: "a".repeat(32),
            words: 10,
            book_item_ids: vec![1],
            book_word_counts: vec![10],
        }];
        let own = [row(2, 12, 135, None)];
        let (own, common_days) = (days(&own), days(&common));
        let since = since();
        let read = counted(
            &own,
            &Against {
                other: &common_days,
                since: &since,
                common: Some(&common_days),
                rules_agree: true,
                taken: true,
            },
        );
        assert_eq!(read.rows[&key(2)].joined, common[0].joined);
    }

    #[test]
    fn days_whose_instants_are_out_of_their_order_are_not_measured() {
        // Day 1 written on after day 2: its count is no longer what day 2 rose from.
        let common = [row(1, 9, 100, Some(0)), row(2, 9, 110, Some(100))];
        let mut early = row(1, 9, 125, None);
        early.updated_at = "2026-08-02T20:00:00+00:00".to_string();
        let own = [early, row(2, 12, 120, None)];
        let shown = read(&own, &common, Some(&common), &since());
        assert_eq!(shown, [None, None]);
    }

    #[test]
    fn a_book_no_row_before_holds_is_not_measured_from_nothing() {
        // The row before holds words and names no Book: whose they were is not known.
        let mut common = [row(1, 9, 100, Some(0))];
        common[0].book_item_ids.clear();
        common[0].book_word_counts.clear();
        common[0].baseline_book_word_counts.clear();
        let own = [common[0].clone(), row(2, 12, 107, None)];
        let shown = read(&own, &common, Some(&common), &since());
        assert_eq!(shown, [Some(100), None]);
        // Nor does a first day tell what it rose from, in a file whose earlier rows may
        // have been dropped. In one never recorded, it shows nothing there either.
        let own = [row(2, 12, 107, None)];
        let shown = read(&own, &[], None, &since());
        assert_eq!(shown, [None]);
        let unmet = LineSince {
            common: None,
            ..since()
        };
        assert_eq!(read(&own, &[], None, &unmet), [None]);
        let old = LineSince {
            unrecorded: false,
            ..unmet
        };
        assert_eq!(read(&own, &[], None, &old), [Some(0)]);
    }

    #[test]
    fn one_bare_row_in_two_files_is_read_alike_in_both() {
        let common = [row(1, 9, 100, Some(0)), row(2, 9, 130, Some(100))];
        let bare = [row(1, 9, 100, None), row(2, 9, 130, None)];
        let found = days(&bare);
        let common = days(&common);
        for third in [false, true] {
            // The common state's rows are at hand for one of the two files alone.
            let lines = [
                since(),
                LineSince {
                    merged: third,
                    ..since()
                },
            ];
            let read = |n: usize| {
                counted(
                    &found,
                    &Against {
                        other: &found,
                        since: &lines[n],
                        common: (n == 0).then_some(&common),
                        rules_agree: true,
                        taken: n == 1,
                    },
                )
            };
            let (mut mine, mut theirs) = (read(0), read(1));
            assert_eq!(raw(&theirs.days(), &key(2), Series::Total), Some(30));
            assert_eq!(raw(&theirs.days(), &key(1), Series::Total), Some(0));
            agree([&found, &found], [&mut mine, &mut theirs], &lines);
            assert_eq!(raw(&mine.days(), &key(1), Series::Total), Some(100));
            // A third file brought in there may have been joined into it.
            assert_eq!(theirs.unknown.contains(&key(1)), third);
            let shows = raw(&theirs.days(), &key(1), Series::Total);
            assert_eq!(shows, Some(if third { 0 } else { 100 }));
        }
    }

    #[test]
    fn one_bare_row_that_shows_two_figures_is_of_neither() {
        let (mine, theirs) = (
            [row(1, 9, 100, Some(0)), row(2, 9, 130, None)],
            [row(1, 9, 120, Some(0)), row(2, 9, 130, None)],
        );
        let found = [days(&mine), days(&theirs)];
        let as_found = |n: usize| Counted {
            rows: found[n]
                .iter()
                .map(|(d, r)| (d.clone(), (*r).clone()))
                .collect(),
            unknown: BTreeSet::new(),
        };
        let (mut a, mut b) = (as_found(0), as_found(1));
        agree(
            [&found[0], &found[1]],
            [&mut a, &mut b],
            &[since(), since()],
        );
        assert_eq!(b.unknown, BTreeSet::from([key(2)]));
    }
}
