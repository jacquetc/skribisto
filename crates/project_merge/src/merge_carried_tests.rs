// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Which carried files a merge asks about, and which it keeps by itself.

use super::tests::{project, run, saved};
use super::*;
use crate::carried::CarriedMerger;
use crate::plan::RowClass;
use std::sync::Arc;

const T1: &str = "2026-02-01T10:00:00+00:00";
const T2: &str = "2026-02-02T10:00:00+00:00";
const PART: &str = "extension/parts/001.dat";
const KEY: &str = "file/extension/parts/001.dat";

/// The file at [`PART`], in one version.
type Version = Option<&'static str>;

fn set(b: &mut WorkBundle, version: Version) {
    b.carried.clear();
    if let Some(text) = version {
        b.carried
            .insert(PART.into(), CarriedFile::new(text.as_bytes().to_vec()));
    }
}

/// A project and its copy whose common state, on record, held `was`.
fn known(was: Version, mine: Version, other: Version) -> (WorkBundle, WorkBundle) {
    // The snapshot of the common state is made by `pair` from `project`: the
    // file is put in it before anything is shared.
    let mut start = project();
    set(&mut start, was);
    let mut m = saved(start, "2026-01-01T10:00:00+00:00");
    let mut o = m.clone();
    m.lineage
        .mark_copied_out("the laptop", "2026-01-01T10:00:00+00:00");
    let as_written = o.clone();
    o.lineage
        .share(&as_written, "the laptop", "2026-01-01T10:00:00+00:00");
    set(&mut m, mine);
    set(&mut o, other);
    // Something else changed on each side, so that both are later states
    // whatever the file does.
    m.manifest.work.author_name = "A. Writer, at the desk".into();
    o.manifest.work.export_style = "plain".into();
    (saved(m, T1), saved(o, T2))
}

/// Two files of one project that say nothing of what they had in common.
fn unknown(mine: Version, other: Version) -> (WorkBundle, WorkBundle) {
    let (mut m, mut o) = known(None, mine, other);
    for b in [&mut m, &mut o] {
        b.lineage = Default::default();
        b.history = Default::default();
    }
    (m, o)
}

fn text(merged: &Merged) -> Option<String> {
    merged
        .bundle
        .carried
        .get(PART)
        .map(|f| String::from_utf8(f.bytes.clone()).unwrap())
}

fn asked(merged: &Merged) -> bool {
    merged.plan.conflicts().any(|(_, c)| c.key == KEY)
}

/// Merged each way round: `Some` is kept without a question, `None` is asked.
#[track_caller]
fn expect(files: (WorkBundle, WorkBundle), base: BaseKind, kept: Option<Version>) {
    let (a, b) = files;
    for (mine, other) in [(&a, &b), (&b, &a)] {
        let merged = run(mine, other, &[]);
        assert_eq!(merged.plan.base, base);
        assert_eq!(asked(&merged), kept.is_none(), "{:?}", text(&merged));
        if let Some(version) = kept {
            assert_eq!(text(&merged).as_deref(), version);
        }
    }
}

#[test]
fn a_hundred_files_only_one_side_has_are_kept_without_a_question() {
    let mut mine = project();
    let mut other = project();
    let put = |b: &mut WorkBundle, n: usize| {
        b.carried.insert(
            format!("extension/parts/{n:03}.dat"),
            CarriedFile::new(format!("part {n}\n").into_bytes()),
        );
    };
    (0..60).for_each(|n| put(&mut mine, n));
    (60..160).for_each(|n| put(&mut other, n));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(merged.plan.base, BaseKind::None);
        assert_eq!(merged.plan.count(RowClass::Conflict), 0);
        for (path, file) in mine.carried.iter().chain(&other.carried) {
            assert_eq!(merged.bundle.carried.get(path), Some(file), "{path}");
        }
        // Each is said to come from the side that has it.
        let of = |class: RowClass| {
            merged
                .plan
                .rows
                .iter()
                .filter(|r| r.kind == RowKind::File && r.class == class)
                .count()
        };
        let brought = b.carried.len() - 1;
        assert_eq!(
            (of(RowClass::Mine), of(RowClass::Other)),
            (160 - brought, brought)
        );
    }
}

#[test]
fn with_no_common_state_the_side_that_has_the_file_or_more_of_it_is_kept() {
    let none = BaseKind::None;
    expect(unknown(Some("one\n"), None), none, Some(Some("one\n")));
    expect(
        unknown(Some("one\n"), Some("one\ntwo\n")),
        none,
        Some(Some("one\ntwo\n")),
    );
    // An empty file is the beginning of any other.
    expect(unknown(Some(""), Some("one\n")), none, Some(Some("one\n")));
    // Neither is the beginning of the other.
    expect(unknown(Some("one\n"), Some("two\n")), none, None);
    expect(unknown(Some("one\ntwo\n"), Some("one\nsix\n")), none, None);
    // The end of the other is not its beginning.
    expect(unknown(Some("two\n"), Some("one\ntwo\n")), none, None);
}

#[test]
fn with_a_common_state_the_longer_of_two_that_grew_is_kept() {
    let base = BaseKind::Snapshot;
    // Both made since the common state.
    expect(
        known(None, Some("one\n"), Some("one\ntwo\n")),
        base,
        Some(Some("one\ntwo\n")),
    );
    // Both longer than the common state.
    expect(
        known(Some("one\n"), Some("one\ntwo\n"), Some("one\ntwo\nsix\n")),
        base,
        Some(Some("one\ntwo\nsix\n")),
    );
    // From a file that was there and empty.
    expect(
        known(Some(""), Some("one"), Some("one two")),
        base,
        Some(Some("one two")),
    );
    // Both grew, not the same way.
    expect(
        known(Some("one\n"), Some("one\ntwo\n"), Some("one\nsix\n")),
        base,
        None,
    );
}

/// What the common state shows was removed or cut is not brought back by the
/// rule for a file that only grew.
#[test]
fn a_file_really_removed_or_cut_is_followed_or_asked_as_before() {
    let base = BaseKind::Snapshot;
    // By one side alone: followed.
    expect(
        known(Some("one\ntwo\n"), Some("one\ntwo\n"), None),
        base,
        Some(None),
    );
    expect(
        known(Some("one\ntwo\n"), Some("one\ntwo\n"), Some("one\n")),
        base,
        Some(Some("one\n")),
    );
    expect(
        known(Some("one\n"), Some("one\n"), Some("")),
        base,
        Some(Some("")),
    );
    // By one side, while the other added to it: asked.
    expect(known(Some("one\n"), None, Some("one\ntwo\n")), base, None);
    expect(
        known(Some("one\ntwo\n"), Some("one\n"), Some("one\ntwo\nsix\n")),
        base,
        None,
    );
    expect(
        known(Some("one\n"), Some(""), Some("one\ntwo\n")),
        base,
        None,
    );
    // Cut in the middle of a line too.
    expect(
        known(Some("one two"), Some("one"), Some("one two six")),
        base,
        None,
    );
}

/// The longer version is kept only where both are shown to have added to the
/// common one. Where that cannot be shown, one side may have cut the file, and
/// keeping the longer would undo it without a word.
#[test]
fn what_cannot_be_shown_to_have_grown_on_both_sides_is_asked() {
    let base = BaseKind::Snapshot;
    // Cut by one, and the lines cut rewritten by the other.
    expect(
        known(Some("one\ntwo\n"), Some("one\n"), Some("one\nTWO\nsix\n")),
        base,
        None,
    );
    // The last line, unfinished, rewritten in place.
    expect(
        known(Some("one\ntwo"), Some("one\n"), Some("one\ntwx")),
        base,
        None,
    );
    expect(
        known(Some("one\ntwo"), Some("one\ntw"), Some("one\ntwx")),
        base,
        None,
    );
    // Emptied by one, rewritten by the other.
    expect(known(Some("old\n"), Some(""), Some("new\n")), base, None);
    // Both written anew.
    expect(
        known(Some("old\n"), Some("one\n"), Some("one\ntwo\n")),
        base,
        None,
    );
    // Both grew from the middle of a line: true, and not shown.
    expect(
        known(Some("one"), Some("one two"), Some("one two six")),
        base,
        None,
    );
}

/// The same of long files, and without a slow answer.
#[test]
fn a_long_file_is_settled_by_the_same_rule() {
    let settled = |was: &[u8], short: &[u8], long: &[u8]| {
        crate::carried::settled(
            CarriedBase::Digest(&CarriedFile::new(was.to_vec()).digest),
            Some(short),
            Some(long),
        )
    };
    // 300 KiB in one line, cut by one side and added to by the other.
    let line = vec![b'a'; 300 * 1024];
    let more = [&line[..], b"b"].concat();
    assert_eq!(settled(&line, &line[..100], &more), None);
    assert_eq!(settled(&line, &line[..200 * 1024], &more), None);

    // 16 MiB of nothing but line ends: only the last of them are tried.
    let ends = vec![b'\n'; 16 << 20];
    let short = &ends[..ends.len() - 1];
    assert_eq!(
        settled(&ends[..short.len() - 1], short, &ends),
        Some(Side::Other)
    );
    assert_eq!(
        settled(b"\n", short, &ends),
        None,
        "too far back to be shown"
    );
    assert_eq!(settled(b"old", short, &ends), None);
}

/// The files that cannot stand side by side, as the project's and the copy's.
type Asked = Vec<(String, String)>;

/// Two files whose common state, on record, had the paths `was`, and which have
/// `here` and `there`, merged each way round and with each answer: the questions,
/// and that each keeps one side's files, all of them, and nothing in their way.
/// Every file one side added to says so in its text.
fn asked_since(was: &[&str], here: &[&str], there: &[&str], known_state: bool) -> Asked {
    let put = |b: &mut WorkBundle, paths: &[&str]| {
        b.carried = paths
            .iter()
            .map(|path| {
                let changed = path.strip_prefix('*');
                let text = if changed.is_some() {
                    "one\ntwo\n"
                } else {
                    "one\n"
                };
                let file = CarriedFile::new(text.as_bytes().to_vec());
                (changed.unwrap_or(path).to_string(), file)
            })
            .collect();
    };
    let mut start = project();
    put(&mut start, was);
    let mut a = saved(start, "2026-01-01T10:00:00+00:00");
    let mut b = a.clone();
    a.lineage
        .mark_copied_out("the laptop", "2026-01-01T10:00:00+00:00");
    let as_written = b.clone();
    b.lineage
        .share(&as_written, "the laptop", "2026-01-01T10:00:00+00:00");
    put(&mut a, here);
    put(&mut b, there);
    let (mut a, mut b) = (saved(a, T1), saved(b, T2));
    if !known_state {
        for side in [&mut a, &mut b] {
            side.lineage = Default::default();
            side.history = Default::default();
        }
    }
    let asked = |mine: &WorkBundle, other: &WorkBundle| -> Asked {
        let merged = run(mine, other, &[]);
        let base = if known_state {
            BaseKind::Snapshot
        } else {
            BaseKind::None
        };
        assert_eq!(merged.plan.base, base);
        let mut asked = Asked::new();
        for (_, c) in merged.plan.conflicts() {
            assert_eq!(c.kind, ConflictKind::Clash, "{}", c.key);
            assert_eq!(c.default, None);
            assert_eq!(c.allowed, [Choice::Mine, Choice::Other]);
            for answer in [Choice::Mine, Choice::Other] {
                let merged = run(mine, other, &[(&c.key, answer)]);
                let has = |paths: &str| {
                    paths
                        .split(", ")
                        .filter(|path| merged.bundle.carried.contains_key(*path))
                        .count()
                };
                let all = |paths: &str| paths.split(", ").count();
                let (kept, left) = match answer {
                    Choice::Other => (&c.other, &c.mine),
                    _ => (&c.mine, &c.other),
                };
                assert_eq!((has(kept), has(left)), (all(kept), 0), "{}", c.key);
            }
            asked.push((c.mine.clone(), c.other.clone()));
        }
        asked
    };
    let questions = asked(&a, &b);
    let turned: Asked = asked(&b, &a).into_iter().map(|(m, o)| (o, m)).collect();
    assert_eq!(questions, turned);
    questions
}

#[test]
fn files_that_cannot_stand_side_by_side_are_one_question() {
    let one = |mine: &str, other: &str| vec![(mine.to_string(), other.to_string())];
    let none = Asked::new();
    // Whether or not the common state is known: each side added its own.
    for known in [true, false] {
        let asked = |here: &[&str], there: &[&str]| asked_since(&[], here, there, known);
        // A file where the other needs a folder, right above it or further up.
        assert_eq!(asked(&["ext/a"], &["ext/a/b"]), one("ext/a", "ext/a/b"));
        assert_eq!(asked(&["ext"], &["ext/a/b"]), one("ext", "ext/a/b"));
        // Names one disk takes for one: by case, in a folder's name too, and by
        // the way an accent is written.
        assert_eq!(asked(&["ext/A"], &["ext/a"]), one("ext/A", "ext/a"));
        assert_eq!(asked(&["Ext/a"], &["ext/b"]), one("Ext/a", "ext/b"));
        assert_eq!(
            asked(&["ext/\u{e9}"], &["ext/e\u{301}"]),
            one("ext/\u{e9}", "ext/e\u{301}")
        );
        // One name the beginning of the other, or one name in two folders, is no
        // clash; and a clash asks about nothing else.
        assert_eq!(asked(&["ext/a", "one/c"], &["ext/ab", "two/c"]), none);
        assert_eq!(
            asked(&["ext/a", "ext/c"], &["ext/a/b", "ext/d"]),
            one("ext/a", "ext/a/b")
        );
        // All that is in the way of one file is one question, even through
        // another; two that have nothing to do with each other are two.
        assert_eq!(
            asked(&["a", "B/x"], &["a/b", "a/c", "A/d", "b/y"]),
            [("a", "A/d, a/b, a/c"), ("B/x", "b/y")].map(|(m, o)| (m.to_string(), o.to_string()))
        );
        assert_eq!(
            asked(&["x", "X/z"], &["X/y", "x/w"]),
            one("X/z, x", "X/y, x/w")
        );
    }
}

/// What both had, and what one of them removed, is in nobody's way.
#[test]
fn only_files_that_may_both_stay_are_asked_about() {
    let one = |mine: &str, other: &str| vec![(mine.to_string(), other.to_string())];
    let none = Asked::new();
    let asked = |was: &[&str], here: &[&str], there: &[&str]| asked_since(was, here, there, true);
    // Both had the two of them, and have them still, or one touched one.
    assert_eq!(asked(&["A", "a"], &["A", "a"], &["A", "a", "c"]), none);
    assert_eq!(asked(&["A", "a"], &["A", "*a"], &["A", "a"]), none);
    // One added beside what both had: it holds the two already.
    assert_eq!(asked(&["a"], &["a", "c"], &["A", "a"]), none);
    // One renamed it, or put a folder in its place, and the other left it.
    assert_eq!(asked(&["a"], &["a", "c"], &["A"]), none);
    assert_eq!(asked(&["a"], &["a", "c"], &["a/b"]), none);
    // And the other changed it: it may stay, so the two are one question.
    assert_eq!(asked(&["a"], &["*a"], &["A"]), one("a", "A"));
    assert_eq!(asked(&["a"], &["*a"], &["a/b"]), one("a", "a/b"));
}

/// An extension's own way of merging a file is asked what these rules leave,
/// so that a computer without the extension keeps the same files.
#[test]
fn a_merger_is_asked_only_what_the_rules_do_not_settle() {
    struct Joined;
    impl CarriedMerger for Joined {
        fn merge(&self, v: &CarriedVersions<'_>) -> CarriedOutcome {
            CarriedOutcome::Merged(Some([v.mine.unwrap(), v.other.unwrap()].concat()))
        }
    }
    let mut mergers = Mergers::none();
    mergers.register("extension/", Arc::new(Joined));
    let merged = |(mine, other): &(WorkBundle, WorkBundle)| {
        text(&merge(&Inputs {
            mine,
            other,
            choices: &BTreeMap::new(),
            mergers: &mergers,
        }))
        .unwrap()
    };
    assert_eq!(merged(&unknown(Some("one\n"), None)), "one\n");
    assert_eq!(
        merged(&unknown(Some("one\n"), Some("one\ntwo\n"))),
        "one\ntwo\n"
    );
    assert_eq!(merged(&unknown(Some("one\n"), Some("two\n"))), "one\ntwo\n");

    // Nor is it asked which of two that cannot stand side by side stays.
    let (mine, mut other) = unknown(Some("one\n"), None);
    other
        .carried
        .insert(format!("{PART}/below"), CarriedFile::new(b"one\n".to_vec()));
    let merged = merge(&Inputs {
        mine: &mine,
        other: &other,
        choices: &BTreeMap::new(),
        mergers: &mergers,
    });
    let files = merged
        .plan
        .conflicts()
        .filter(|(_, c)| c.key.starts_with("file/"));
    assert_eq!(files.count(), 1);
}

/// Two files that each took the other in, on its own computer, and settled a
/// question differently: both states from before are common to them, and one of
/// the two had the file. What it says is not what the other says, so nothing is
/// known, and the file stays.
#[test]
fn common_states_that_disagree_leave_the_file_kept() {
    let (mut a, mut b) = known(None, Some("one\n"), None);
    a.manifest.work.title = "The novel, one".into();
    b.manifest.work.title = "The novel, two".into();
    let (a, b) = (saved(a, T2), saved(b, T2));
    let take = |mine: &WorkBundle, other: &WorkBundle| {
        let mut merged = run(mine, other, &[("settings/title", Choice::Mine)]);
        assert!(merged.plan.unanswered().is_empty());
        let now = "2026-02-03T10:00:00Z".parse().unwrap();
        crate::seal(&mut merged, mine, other, now);
        merged.bundle
    };
    let (x, mut y) = (take(&a, &b), take(&b, &a));
    assert_ne!(x.manifest.work.title, y.manifest.work.title);
    assert_eq!(x.carried, y.carried);
    set(&mut y, None);
    let y = saved(y, "2026-02-04T10:00:00+00:00");
    let found = lineage::base(&x, &state_fingerprint(&x), &y, &state_fingerprint(&y));
    assert_eq!(found.also.len(), 1, "two common states");
    expect((x, y), BaseKind::Snapshot, Some(Some("one\n")));
}

/// Answers for any file with a fixed text.
struct Says(&'static str);

impl CarriedMerger for Says {
    fn merge(&self, _versions: &CarriedVersions<'_>) -> CarriedOutcome {
        CarriedOutcome::Merged(Some(self.0.as_bytes().to_vec()))
    }
}

/// A merger registered for the whole application answers for as long as its handle is
/// held, and dropping the handle takes back that registration and no later one.
#[test]
fn a_registered_merger_answers_until_its_handle_is_dropped() {
    use crate::carried::{Mergers, register_carried_merger};
    // A folder this test alone uses: the registry is the whole process's.
    const FOLDER: &str = "extension/registered-until-dropped/";
    let path = format!("{FOLDER}001.dat");
    let answer = || {
        let nothing = CarriedVersions {
            path: &path,
            base: CarriedBase::Unknown,
            mine: None,
            other: None,
        };
        let mergers = Mergers::registered();
        let merger = mergers.for_path(&path)?;
        match merger.merge(&nothing) {
            CarriedOutcome::Merged(bytes) => bytes.map(|b| String::from_utf8(b).unwrap()),
            CarriedOutcome::Conflict => None,
        }
    };
    assert_eq!(answer(), None);
    let first = register_carried_merger(FOLDER, Arc::new(Says("first")));
    assert_eq!(answer().as_deref(), Some("first"));
    let second = register_carried_merger(FOLDER, Arc::new(Says("second")));
    drop(first);
    assert_eq!(answer().as_deref(), Some("second"), "the later one stays");
    drop(second);
    assert_eq!(answer(), None);
}
