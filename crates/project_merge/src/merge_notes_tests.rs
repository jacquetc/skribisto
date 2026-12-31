// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What one file deleted inside a text or a writing plan (a comment, a reply, a
//! footnote, a day off, a milestone), after both files made one same change: no file
//! holds the state they last had in common, and only the earlier ones say that the
//! other file still has something the first one had too.

use super::tests::{T0, it, item, project, run, saved, set_text, tag, text_of, uid};
use super::*;
use crate::plan::{BaseKind, Choice, ConflictKind, RowClass};
use common::entities::{BinderItemRole, BinderItemSubRole};
use skrib_format::lineage::state_fingerprint;
use skrib_format::{
    CommentFile, CommentReplyFile, FootnoteFile, HolidayFile, MilestoneFile, PaceFile, WorkBundle,
};

const T1: &str = "2026-08-04T09:00:00+00:00";
const T2: &str = "2026-08-05T09:00:00+00:00";

fn comment(n: u128, body: &str) -> CommentFile {
    CommentFile {
        file_id: 0,
        uid: uid(3000 + n),
        created_at: T0.into(),
        updated_at: T0.into(),
        kind: common::entities::CommentAnchorKind::Document,
        author_name: "A. Writer".into(),
        author_initials: "AW".into(),
        body: body.into(),
        resolved: false,
        orphaned: false,
        orphan_reason: common::entities::CommentOrphanReason::NotOrphaned,
        range_start: 0,
        range_length: 0,
        quote_prefix: String::new(),
        quote_exact: String::new(),
        quote_exact_truncated: false,
        quote_suffix: String::new(),
        block_ordinal_hint: 0,
        replies: Vec::new(),
    }
}

fn reply(n: u128, body: &str) -> CommentReplyFile {
    CommentReplyFile {
        file_id: 0,
        uid: uid(3500 + n),
        created_at: T0.into(),
        updated_at: T0.into(),
        author_name: "An Editor".into(),
        author_initials: "AE".into(),
        body: body.into(),
    }
}

fn footnote(n: u128, label: &str, body: &str) -> FootnoteFile {
    FootnoteFile {
        file_id: 0,
        uid: uid(4000 + n),
        created_at: T0.into(),
        updated_at: T0.into(),
        label: label.into(),
        body: body.into(),
    }
}

fn holiday(label: &str) -> HolidayFile {
    HolidayFile {
        file_id: 0,
        created_at: T0.into(),
        updated_at: T0.into(),
        label: label.into(),
        start_date: "2026-08-15".into(),
        end_date: None,
    }
}

fn milestone(label: &str) -> MilestoneFile {
    MilestoneFile {
        file_id: 0,
        created_at: T0.into(),
        updated_at: T0.into(),
        label: label.into(),
        target_item: Some(2),
        target_date: "2026-09-01".into(),
        target_word_count: None,
        kind: Default::default(),
    }
}

fn comments(b: &mut WorkBundle, n: u128) -> &mut Vec<CommentFile> {
    let item = it(b, n);
    let key = *item.prose.keys().next().unwrap();
    item.comments.entry(key).or_default()
}

fn footnotes(b: &mut WorkBundle, n: u128) -> &mut Vec<FootnoteFile> {
    let item = it(b, n);
    let key = *item.prose.keys().next().unwrap();
    item.footnotes.entry(key).or_default()
}

const CITING: &str = "Years[^fn1] later.\n";
const PLAIN: &str = "Years later.\n";

/// A project with one thing of each kind: a comment with a reply on scene 2, a footnote
/// in scene 5, a comment with a reply and a footnote of no text, and a plan with a day
/// off and a milestone.
fn start() -> WorkBundle {
    let mut b = project();
    let mut on_scene = comment(1, "Is it late enough?");
    on_scene.replies.push(reply(1, "Later still."));
    comments(&mut b, 2).push(on_scene);
    set_text(&mut b, 5, CITING);
    footnotes(&mut b, 5).push(footnote(1, "fn1", "Eleven of them."));
    let mut detached = comment(2, "Keep for the sequel.");
    detached.orphaned = true;
    detached.replies.push(reply(2, "Which one?"));
    b.orphan_comments.push(detached);
    b.orphan_footnotes
        .push(footnote(2, "fn2", "From the old ending."));
    b.paces.push(PaceFile {
        file_id: 1,
        created_at: T0.into(),
        updated_at: T0.into(),
        start_date: "2026-08-01".into(),
        end_date: "2026-10-01".into(),
        weekday_mask: 127,
        active: true,
        book_item: None,
        holidays: vec![holiday("The coast")],
        milestones: vec![milestone("First draft")],
    });
    b
}

fn copies_of(b: WorkBundle) -> (WorkBundle, WorkBundle) {
    let mut mine = saved(b, T0);
    let mut other = mine.clone();
    mine.lineage.mark_copied_out("the laptop", T0);
    let as_written = other.clone();
    other.lineage.share(&as_written, "the laptop", T0);
    (mine, other)
}

type Change<'c> = &'c dyn Fn(&mut WorkBundle);

/// Two copies of `start`. With `same`, both first make that change and save; then `in_a`
/// is done in the first and `in_b` in the second, and both are saved.
fn files(
    start: WorkBundle,
    same: Option<Change<'_>>,
    in_a: Change<'_>,
    in_b: Change<'_>,
) -> (WorkBundle, WorkBundle) {
    let (mut a, mut b) = copies_of(start);
    if let Some(same) = same {
        same(&mut a);
        same(&mut b);
        (a, b) = (saved(a, T1), saved(b, "2026-08-04T10:00:00+00:00"));
        assert_eq!(state_fingerprint(&a), state_fingerprint(&b));
    }
    in_a(&mut a);
    in_b(&mut b);
    (saved(a, T2), saved(b, "2026-08-05T10:00:00+00:00"))
}

/// The change both make: a scene that has nothing to do with the rest.
fn same(b: &mut WorkBundle) {
    set_text(b, 3, "The key was gone.\n");
}

fn elsewhere(b: &mut WorkBundle) {
    set_text(b, 4, "She slept.\n");
}

fn asked(merged: &Merged) -> Vec<&str> {
    merged.plan.conflicts().map(|(_, c)| &*c.key).collect()
}

/// No mark of a footnote without its note in the same text, no note of a text without
/// its mark there, and no note twice.
fn marks_and_notes_agree(b: &WorkBundle) {
    let mut seen = BTreeSet::new();
    for it in b.binders.iter().flat_map(|bb| &bb.items) {
        for (key, text) in &it.prose {
            let notes = it.footnotes.get(key).cloned().unwrap_or_default();
            for note in &notes {
                assert!(cites(text, &note.label), "no mark for {note:?} in {text}");
                assert!(seen.insert(note.uid), "{note:?} is there twice");
            }
            let marks = text.matches("[^").count();
            assert_eq!(marks, notes.len(), "a mark without its note: {text}");
        }
    }
    for note in &b.orphan_footnotes {
        assert!(seen.insert(note.uid), "{note:?} is there twice");
    }
}

/// Where the comment `n` is in `b`: the number of the item of each text, `None` for a
/// detached one.
fn places_of(b: &WorkBundle, n: u128) -> Vec<Option<u64>> {
    let on = b.binders.iter().flat_map(|bb| &bb.items).flat_map(|it| {
        let list = it.comments.values().flatten();
        list.filter(|c| c.uid == uid(n))
            .map(|_| Some(it.item.file_id))
    });
    let detached = b.orphan_comments.iter().filter(|c| c.uid == uid(n));
    on.chain(detached.map(|_| None)).collect()
}

/// The two merged with the first question whose key holds `part` answered to remove,
/// and `more`.
fn removed(mine: &WorkBundle, other: &WorkBundle, part: &str, more: &[(&str, Choice)]) -> Merged {
    let merged = run(mine, other, &[]);
    let questions = merged.plan.conflicts().map(|(_, c)| c);
    let question = questions
        .into_iter()
        .find(|c| c.key.contains(part) && c.key.ends_with("/removed"))
        .unwrap_or_else(|| panic!("{part} is not asked about: {:?}", asked(&merged)));
    let gone = match question.default {
        Some(Choice::Mine) => Choice::Other,
        _ => Choice::Mine,
    };
    let answers: Vec<(&str, Choice)> = more
        .iter()
        .copied()
        .chain([(&*question.key, gone)])
        .collect();
    let answered = run(mine, other, &answers);
    assert_eq!(asked(&answered), asked(&merged));
    answered
}

fn text_question(n: u128) -> String {
    format!("text/{}/SceneText", uid(n).hyphenated())
}

/// `text` in the scene `n`, with nothing on record of what it was before.
fn rewrite(b: &mut WorkBundle, n: u128, text: &str) {
    b.history = Default::default();
    set_text(b, n, text);
}

/// One kind of row: how it is deleted, how another is added, how many there are, and
/// what a question calls the deleted one.
struct Row {
    what: &'static str,
    said: &'static str,
    delete: fn(&mut WorkBundle),
    add: fn(&mut WorkBundle),
    count: fn(&mut WorkBundle) -> usize,
}

fn rows() -> Vec<Row> {
    vec![
        Row {
            what: "a comment of a text",
            said: "Is it late enough?",
            delete: |b| comments(b, 2).clear(),
            add: |b| comments(b, 2).push(comment(9, "A new one.")),
            count: |b| comments(b, 2).len(),
        },
        Row {
            what: "a reply",
            said: "Later still.",
            delete: |b| comments(b, 2)[0].replies.clear(),
            add: |b| comments(b, 2)[0].replies.push(reply(9, "A new one.")),
            count: |b| comments(b, 2)[0].replies.len(),
        },
        Row {
            what: "a footnote of a text",
            said: "Eleven of them.",
            // As the application deletes it: with its mark.
            delete: |b| {
                footnotes(b, 5).clear();
                set_text(b, 5, PLAIN);
            },
            add: |b| {
                footnotes(b, 5).push(footnote(9, "fn9", "A new one."));
                set_text(b, 5, "Years[^fn1] later[^fn9].\n");
            },
            // Detached when its mark is gone from the text that is kept.
            count: |b| {
                footnotes(b, 5).len()
                    + b.orphan_footnotes
                        .iter()
                        .filter(|f| f.uid != uid(4002))
                        .count()
            },
        },
        Row {
            what: "a detached comment",
            said: "Keep for the sequel.",
            delete: |b| b.orphan_comments.clear(),
            add: |b| b.orphan_comments.push(comment(9, "A new one.")),
            count: |b| b.orphan_comments.len(),
        },
        Row {
            what: "a reply of a detached comment",
            said: "Which one?",
            delete: |b| b.orphan_comments[0].replies.clear(),
            add: |b| b.orphan_comments[0].replies.push(reply(9, "A new one.")),
            count: |b| b.orphan_comments[0].replies.len(),
        },
        Row {
            what: "a detached footnote",
            said: "From the old ending.",
            delete: |b| b.orphan_footnotes.clear(),
            add: |b| b.orphan_footnotes.push(footnote(9, "fn9", "A new one.")),
            count: |b| b.orphan_footnotes.len(),
        },
        Row {
            what: "a day off",
            said: "The coast, 2026-08-15",
            delete: |b| b.paces[0].holidays.clear(),
            add: |b| b.paces[0].holidays.push(holiday("The mountains")),
            count: |b| b.paces[0].holidays.len(),
        },
        Row {
            what: "a milestone",
            said: "First draft, 2026-09-01",
            delete: |b| b.paces[0].milestones.clear(),
            add: |b| b.paces[0].milestones.push(milestone("Second draft")),
            count: |b| b.paces[0].milestones.len(),
        },
    ]
}

/// One question, naming what was deleted; it stays until answered, goes when answered
/// so, and the question is the same whatever is answered.
#[test]
fn what_one_deleted_in_a_text_or_a_plan_is_asked_about() {
    for row in rows() {
        let (a, b) = files(start(), Some(&same), &row.delete, &elsewhere);
        for (mine, other, keep) in [(&a, &b, Choice::Other), (&b, &a, Choice::Mine)] {
            let merged = run(mine, other, &[]);
            assert_eq!(merged.plan.base, BaseKind::TextHistory);
            let questions: Vec<_> = merged.plan.conflicts().collect();
            assert_eq!(questions.len(), 1, "{}: {:?}", row.what, asked(&merged));
            let (_, question) = questions[0];
            assert_eq!(question.kind, ConflictKind::RemovedVsChanged);
            assert_eq!(question.what, row.said);
            assert_eq!(question.default, Some(keep));
            let (has, has_not) = match keep {
                Choice::Mine => (&question.mine, &question.other),
                _ => (&question.other, &question.mine),
            };
            assert_eq!((has.as_str(), has_not.as_str()), (row.said, ""));
            assert_eq!((row.count)(&mut merged.bundle.clone()), 1, "{}", row.what);
            marks_and_notes_agree(&merged.bundle);

            let gone = match keep {
                Choice::Mine => Choice::Other,
                _ => Choice::Mine,
            };
            for (answer, left) in [(keep, 1), (gone, 0)] {
                let answered = run(mine, other, &[(&question.key, answer)]);
                assert_eq!(asked(&answered), asked(&merged), "{}", row.what);
                assert_eq!(answered.plan.fingerprint, merged.plan.fingerprint);
                assert_eq!(
                    (row.count)(&mut answered.bundle.clone()),
                    left,
                    "{}, answered {answer:?}",
                    row.what
                );
                marks_and_notes_agree(&answered.bundle);
            }
        }
    }
}

/// A question about a comment is on the row of its text, which is named; one about a
/// detached comment on a row named by the comment.
#[test]
fn a_question_about_a_comment_names_its_text() {
    for (row, title) in rows().into_iter().zip([
        "Arrival",
        "Arrival",
        "Epilogue",
        "Keep for the sequel.",
        "Keep for the sequel.",
        "From the old ending.",
        "",
        "",
    ]) {
        let (a, b) = files(start(), Some(&same), &row.delete, &elsewhere);
        for (mine, other) in [(&a, &b), (&b, &a)] {
            let merged = run(mine, other, &[]);
            let (on, _) = merged.plan.conflicts().next().expect(row.what);
            assert_eq!(on.title, title, "{}", row.what);
        }
    }
}

/// With the state both had in common at hand, nothing is asked: it goes.
#[test]
fn over_a_common_state_what_one_deleted_goes_without_a_question() {
    for row in rows() {
        let (a, b) = files(start(), None, &row.delete, &elsewhere);
        for (mine, other) in [(&a, &b), (&b, &a)] {
            let merged = run(mine, other, &[]);
            assert_eq!(merged.plan.base, BaseKind::Snapshot);
            assert_eq!(asked(&merged), [""; 0], "{}", row.what);
            assert_eq!((row.count)(&mut merged.bundle.clone()), 0, "{}", row.what);
        }
    }
}

#[test]
fn what_one_added_comes_in_without_a_question() {
    for row in rows() {
        for same in [None, Some(&same as Change<'_>)] {
            let (a, b) = files(start(), same, &row.add, &elsewhere);
            for (mine, other) in [(&a, &b), (&b, &a)] {
                let merged = run(mine, other, &[]);
                assert_eq!(merged.plan.count(RowClass::Conflict), 0, "{}", row.what);
                assert_eq!((row.count)(&mut merged.bundle.clone()), 2, "{}", row.what);
                marks_and_notes_agree(&merged.bundle);
            }
        }
    }
}

/// With nothing on record at all, a deletion cannot be told from an addition: what one
/// file has is kept, and nothing is asked about it.
#[test]
fn with_nothing_on_record_what_one_deleted_is_kept() {
    for row in rows() {
        let (mut a, mut b) = files(start(), Some(&same), &row.delete, &|_| {});
        for file in [&mut a, &mut b] {
            file.lineage = Default::default();
            file.history = Default::default();
        }
        for (mine, other) in [(&a, &b), (&b, &a)] {
            let merged = run(mine, other, &[]);
            assert_eq!(merged.plan.base, BaseKind::None);
            assert!(
                asked(&merged).iter().all(|key| !key.ends_with("/removed")),
                "{}: {:?}",
                row.what,
                asked(&merged)
            );
            assert_eq!((row.count)(&mut merged.bundle.clone()), 1, "{}", row.what);
        }
    }
}

/// A scene deleted with ten comments is one question. The application keeps the comments
/// of a deleted scene, detached: they are no deletion of their own.
#[test]
fn a_scene_deleted_with_its_comments_is_one_question() {
    let mut start = start();
    for n in 10..20 {
        comments(&mut start, 4).push(comment(n, &format!("Remark {n}")));
    }
    for detached in [false, true] {
        let delete = |b: &mut WorkBundle| {
            let held = std::mem::take(comments(b, 4));
            b.binders[0].items.retain(|i| i.item.uid != uid(4));
            if detached {
                b.orphan_comments.extend(held);
            }
        };
        let write = |b: &mut WorkBundle| set_text(b, 2, "The train was early.\n");
        let (a, b) = files(start.clone(), Some(&same), &delete, &write);
        for (mine, other, gone) in [(&a, &b, Choice::Mine), (&b, &a, Choice::Other)] {
            let merged = run(mine, other, &[]);
            let key = format!("item/{}/removed", uid(4).hyphenated());
            assert_eq!(asked(&merged), [&*key]);
            assert_eq!(comments(&mut merged.bundle.clone(), 4).len(), 10);
            let answered = run(mine, other, &[(&key, gone)]);
            assert_eq!(asked(&answered), [&*key]);
            let left = answered.bundle.orphan_comments.len();
            assert_eq!(left, 1 + if detached { 10 } else { 0 });
        }
    }
}

/// Both delete a scene, whose comment is then detached in both; one deletes it for good.
/// The earlier state has it on its scene.
#[test]
fn a_comment_detached_by_both_and_then_deleted_by_one_is_asked_about() {
    let detach = |b: &mut WorkBundle| {
        let held = std::mem::take(comments(b, 2));
        b.binders[0].items.retain(|i| i.item.uid != uid(2));
        for ms in &mut b.paces[0].milestones {
            ms.target_item = None;
        }
        b.orphan_comments.extend(held);
    };
    let delete = |b: &mut WorkBundle| b.orphan_comments.retain(|c| c.uid != uid(3001));
    let (a, b) = files(start(), Some(&detach), &delete, &elsewhere);
    for (mine, other) in [(&a, &b), (&b, &a)] {
        let merged = run(mine, other, &[]);
        let key = format!("notes/detached/{}/removed", uid(3001).hyphenated());
        assert_eq!(asked(&merged), [&*key]);
        assert_eq!(merged.bundle.orphan_comments.len(), 2);
    }
}

/// The text a footnote is in was written on by both, and nothing says what it was: the
/// text is a question of its own. Whatever is kept of it, a footnote answered to be
/// removed takes its marks with it, and one that is kept is never left with a mark
/// missing in its text.
#[test]
fn a_footnote_answered_to_be_removed_leaves_no_mark_in_the_text_kept() {
    let rewrite = |b: &mut WorkBundle| {
        b.history = Default::default();
        set_text(b, 5, "Many years[^fn1] later.\n\nThe end[^fn1].\n");
    };
    let delete = |b: &mut WorkBundle| {
        b.history = Default::default();
        footnotes(b, 5).clear();
        set_text(b, 5, "Some years later.\n");
    };
    let (a, b) = files(start(), Some(&same), &delete, &rewrite);
    for (mine, other, side) in [(&a, &b, Choice::Other), (&b, &a, Choice::Mine)] {
        let plan = run(mine, other, &[]).plan;
        let text = format!("text/{}/SceneText", uid(5).hyphenated());
        let note = format!(
            "notes/{}/SceneText/footnote/{}/removed",
            uid(5).hyphenated(),
            uid(4001).hyphenated()
        );
        let keys: Vec<&str> = plan.conflicts().map(|(_, c)| &*c.key).collect();
        assert!(keys.contains(&&*text) && keys.contains(&&*note), "{keys:?}");
        let gone = match side {
            Choice::Mine => Choice::Other,
            _ => Choice::Mine,
        };
        for of_text in [Choice::Mine, Choice::Other, Choice::Both] {
            let answers = [(&*text, of_text), (&*note, gone)];
            let merged = run(mine, other, &answers);
            assert_eq!(asked(&merged), keys);
            let kept = text_of(&merged.bundle, 5).unwrap();
            assert!(!kept.contains("[^"), "{of_text:?}: {kept}");
            assert_eq!(merged.texts[&text].merged, kept);
            assert_eq!(kept.contains("The end."), of_text != gone, "{kept}");
            assert!(footnotes(&mut merged.bundle.clone(), 5).is_empty());
            assert!(
                !merged
                    .bundle
                    .orphan_footnotes
                    .iter()
                    .any(|f| f.uid == uid(4001))
            );

            let merged = run(mine, other, &[(&text, of_text), (&note, side)]);
            let mut kept = merged.bundle.clone();
            let in_text = footnotes(&mut kept, 5).len();
            let detached = kept.orphan_footnotes.iter().filter(|f| f.uid == uid(4001));
            assert_eq!(in_text + detached.count(), 1);
            let cited = text_of(&merged.bundle, 5).unwrap().contains("[^fn1]");
            assert_eq!(in_text == 1, cited, "{of_text:?}");
        }
    }
}

/// A comment moved to another text by one of the two is still held by both: nothing
/// deleted it.
#[test]
fn a_comment_moved_to_another_text_is_not_asked_about() {
    let join = |b: &mut WorkBundle| {
        let held = std::mem::take(comments(b, 2));
        comments(b, 4).extend(held);
    };
    let write = |b: &mut WorkBundle| set_text(b, 5, "Many years[^fn1] later.\n");
    let (a, b) = files(start(), Some(&same), &join, &write);
    for (mine, other) in [(&a, &b), (&b, &a)] {
        let merged = run(mine, other, &[]);
        assert_eq!(asked(&merged), [""; 0]);
        assert_eq!(places_of(&merged.bundle, 3001), [Some(4)]);
    }
}

/// A text only one of the two still has stays with its notes: they are not asked about
/// one by one.
#[test]
fn the_notes_of_a_text_only_one_has_are_no_questions() {
    let drop_text = |b: &mut WorkBundle| {
        let item = it(b, 2);
        item.item.prose_refs.clear();
        item.prose.clear();
        item.comments.clear();
    };
    let (a, b) = files(start(), Some(&same), &drop_text, &elsewhere);
    for (mine, other) in [(&a, &b), (&b, &a)] {
        let merged = run(mine, other, &[]);
        assert_eq!(asked(&merged), [""; 0]);
        assert_eq!(comments(&mut merged.bundle.clone(), 2).len(), 1);
    }
}

// ── What an untitled item is called ──────────────────────────────────────────

fn typed(n: u64, sub_role: BinderItemSubRole, text: &str) -> skrib_format::BundledItem {
    let mut it = item(n, "", 0, Some(text));
    it.item.sub_role = sub_role;
    it
}

/// A plan names an untitled scene or chapter by the binder's own rule, as a mark the
/// window words in the language of the row; a note, which has no such name, by its
/// binder and place.
#[test]
fn an_untitled_item_is_called_what_the_binder_calls_it() {
    let mut b = project();
    b.tags = vec![tag(1, "Draft")];
    b.binders[0].items = vec![
        typed(1, BinderItemSubRole::ChapterScene, "One.\n"),
        typed(2, BinderItemSubRole::Scene, "Two.\n"),
        typed(3, BinderItemSubRole::ChapterScene, "Three.\n"),
        typed(4, BinderItemSubRole::Scene, "Four.\n"),
        typed(5, BinderItemSubRole::Note, "Five.\n"),
    ];
    b.binders[0].items[1].item.role = BinderItemRole::Item;
    b.binders[0].items[3].item.dict_language = vec!["fr-FR".into()];
    let (mut mine, mut other) = copies_of(b);
    for n in 1..=5 {
        set_text(&mut mine, n, "Here.\n");
        set_text(&mut other, n, "There.\n");
    }
    // A scene the copy adds before the second one: the project's own numbers, the ones
    // its binder shows, are the ones said.
    other.binders[0]
        .items
        .insert(1, typed(8, BinderItemSubRole::Scene, "New.\n"));
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    let said = |n: u128| {
        let key = format!("text/{}/SceneText", uid(n).hyphenated());
        let row = merged.plan.rows.iter().find(|r| r.key == key).unwrap();
        row.title.clone()
    };
    let name = |title: &str| {
        let between = title.trim_matches(UNNAMED_BINDER_MARK).to_string();
        marked_name(&between).map(|(name, lang)| (name, lang.to_string()))
    };
    use GeneratedName::{Level, Scene};
    let chapter = |n| Level(StreamLevel::Chapter, Some(n));
    assert_eq!(name(&said(1)), Some((chapter(1), "en-GB".into())));
    assert_eq!(name(&said(2)), Some((Scene(Some(2)), "en-GB".into())));
    assert_eq!(name(&said(3)), Some((chapter(2), "en-GB".into())));
    assert_eq!(name(&said(4)), Some((Scene(Some(2)), "fr-FR".into())));
    // The project's own place, not the one it will have.
    assert_eq!(said(5), "Manuscript 5");
    // In the trash it has no number, and with numbering off no chapter has one.
    let mut b = mine.clone();
    b.binders[0].items[1].item.activated = false;
    b.manifest.work.number_chapters = false;
    let naming = Naming::of([&b, &b, &b]);
    let said = |n| name(&naming.said(&item_token(uid(n))));
    assert_eq!(said(2), Some((Scene(None), "en-GB".into())));
    let bare = mark_of(Level(StreamLevel::Chapter, None), "en-GB");
    let said = naming.said(&item_token(uid(3)));
    assert_eq!(said, format!("{bare} (Manuscript 2)"));
}

#[test]
fn every_name_an_untitled_item_can_have_is_read_back_from_its_mark() {
    use GeneratedName::{BookEnd, Level, Scene};
    let levels = [StreamLevel::Book, StreamLevel::Part, StreamLevel::Chapter];
    let names = [BookEnd, Scene(None), Scene(Some(3))]
        .into_iter()
        .chain(levels.map(|level| Level(level, None)))
        .chain(levels.map(|level| Level(level, Some(12))));
    for name in names {
        for lang in ["", "fr-FR", "en GB"] {
            let mark = mark_of(name, lang);
            let between = mark.trim_matches(UNNAMED_BINDER_MARK);
            assert_eq!(marked_name(between), Some((name, lang)), "{mark:?}");
        }
    }
    for other in ["", "2", "scene", "scene x fr", "note 2 fr"] {
        assert_eq!(marked_name(other), None, "{other:?}");
    }
}

/// An untitled scene one of the two deleted is named on its row too.
#[test]
fn an_untitled_scene_one_deleted_is_named() {
    let mut start = project();
    it(&mut start, 4).item.title = String::new();
    let delete = |b: &mut WorkBundle| b.binders[0].items.retain(|i| i.item.uid != uid(4));
    let write = |b: &mut WorkBundle| set_text(b, 2, "The train was early.\n");
    let (a, b) = files(start, Some(&same), &delete, &write);
    let scene = mark_of(GeneratedName::Scene(None), "en-GB");
    let of_copy = format!("{scene} ({UNNAMED_BINDER_MARK}{IN_COPY}{UNNAMED_BINDER_MARK})");
    for (mine, other, name) in [(&a, &b, &of_copy), (&b, &a, &scene)] {
        let merged = run(mine, other, &[]);
        let (row, _) = merged.plan.conflicts().next().unwrap();
        assert_eq!(row.title, *name);
    }
}

/// The scene `n` deleted as the application does it: its comments are kept, detached,
/// and a milestone set on it loses it.
fn delete_scene(b: &mut WorkBundle, n: u128) {
    let held = std::mem::take(comments(b, n));
    b.binders[0].items.retain(|i| i.item.uid != uid(n));
    for ms in &mut b.paces[0].milestones {
        ms.target_item = ms.target_item.filter(|id| u128::from(*id) != n);
    }
    b.orphan_comments.extend(held);
}

// ── A mark and its footnote ──────────────────────────────────────────────────

/// A mark cut from a scene and pasted in another: the footnote is on record in the first
/// scene. Answered to be removed, it leaves the other's text too.
#[test]
fn a_footnote_answered_to_be_removed_leaves_every_text() {
    let mut start = start();
    set_text(&mut start, 5, PLAIN);
    set_text(&mut start, 4, "She did not sleep[^fn1].\n");
    let delete = |b: &mut WorkBundle| {
        footnotes(b, 5).clear();
        rewrite(b, 4, "She did not sleep at all.\n");
    };
    let write = |b: &mut WorkBundle| rewrite(b, 4, "She slept badly[^fn1].\n");
    let (a, b) = files(start, Some(&same), &delete, &write);
    let text = text_question(4);
    for (mine, other) in [(&a, &b), (&b, &a)] {
        for kept in [Choice::Mine, Choice::Other, Choice::Both] {
            let merged = removed(mine, other, "/footnote/", &[(&text, kept)]);
            let words = text_of(&merged.bundle, 4).unwrap();
            assert!(!words.contains("[^"), "{kept:?}: {words}");
            assert_eq!(merged.texts[&text].merged, words);
        }
    }
}

/// So does the text of a scene only one of the two has, which the merge keeps as it is:
/// a comment on the words after the mark follows them.
#[test]
fn a_footnote_answered_to_be_removed_leaves_a_scene_only_one_has() {
    let delete = |b: &mut WorkBundle| {
        footnotes(b, 5).clear();
        set_text(b, 5, PLAIN);
    };
    let add = |b: &mut WorkBundle| {
        let new = item(8, "The storm", 0, Some("Rain[^fn1] at last.\n"));
        b.binders[0].items.push(new);
        let mut on_words = comment(8, "Rain, or snow?");
        on_words.kind = common::entities::CommentAnchorKind::Range;
        (on_words.range_start, on_words.range_length) = (9, 4);
        on_words.quote_exact = "last".into();
        comments(b, 8).push(on_words);
    };
    let (a, b) = files(start(), Some(&same), &delete, &add);
    for (mine, other) in [(&a, &b), (&b, &a)] {
        let merged = removed(mine, other, "/footnote/", &[]);
        let mut left = merged.bundle.clone();
        assert_eq!(text_of(&left, 8).unwrap(), "Rain at last.\n");
        let on_words = &comments(&mut left, 8)[0];
        assert_eq!((on_words.range_start, on_words.range_length), (8, 4));
        assert!(!on_words.orphaned);
        marks_and_notes_agree(&merged.bundle);
    }
}

/// The same for a detached footnote whose mark is in a text again.
#[test]
fn a_detached_footnote_answered_to_be_removed_leaves_the_text_that_cites_it() {
    let mut start = start();
    set_text(&mut start, 4, "She did not sleep[^fn2].\n");
    let delete = |b: &mut WorkBundle| {
        b.orphan_footnotes.clear();
        rewrite(b, 4, "She did not sleep at all.\n");
    };
    let write = |b: &mut WorkBundle| rewrite(b, 4, "She slept badly[^fn2].\n");
    let (a, b) = files(start, Some(&same), &delete, &write);
    let text = text_question(4);
    for (mine, other) in [(&a, &b), (&b, &a)] {
        for kept in [Choice::Mine, Choice::Other, Choice::Both] {
            let merged = removed(mine, other, "/footnote/", &[(&text, kept)]);
            let words = text_of(&merged.bundle, 4).unwrap();
            assert!(!words.contains("[^"), "{kept:?}: {words}");
        }
    }
}

/// The two files name their footnotes otherwise: the one that is left has in one file
/// the label the removed one has in the other. Only the marks of the removed one go.
#[test]
fn the_marks_of_another_footnote_stay_when_the_labels_differ() {
    let mut start = start();
    set_text(&mut start, 5, "One[^fn1]. Two[^fn3].\n");
    footnotes(&mut start, 5).push(footnote(3, "fn3", "The other one."));
    let delete = |b: &mut WorkBundle| {
        footnotes(b, 5).remove(0);
        footnotes(b, 5)[0].label = "fn1".into();
        rewrite(b, 5, "One. Two, new[^fn1].\n");
    };
    let write = |b: &mut WorkBundle| rewrite(b, 5, "One more[^fn1]. Two[^fn3].\n");
    let (a, b) = files(start, Some(&same), &delete, &write);
    let text = text_question(5);
    let gone = uid(4001).hyphenated().to_string();
    for (mine, other) in [(&a, &b), (&b, &a)] {
        // Until then neither takes the label of the other: this project's stay, and none
        // is announced as a new one.
        let merged = run(mine, other, &[]);
        let labels: BTreeMap<Uuid, &str> = notes::rows::<FootnoteFile>(&merged.bundle)
            .map(|(_, f)| (f.uid, f.label.as_str()))
            .collect();
        assert_eq!((labels[&uid(4001)], labels[&uid(4003)]), ("fn1", "fn3"));
        let told = |n: &Notice| matches!(n, Notice::FootnoteRelabelled { .. });
        assert!(!merged.plan.notices.iter().any(told));
        for kept in [Choice::Mine, Choice::Other, Choice::Both] {
            let merged = removed(mine, other, &gone, &[(&text, kept)]);
            let words = text_of(&merged.bundle, 5).unwrap();
            let left = footnotes(&mut merged.bundle.clone(), 5).clone();
            assert_eq!(left.len(), 1, "{kept:?}: {left:?}");
            assert_eq!(left[0].uid, uid(4003));
            let mark = format!("[^{}]", left[0].label);
            let marks = if kept == Choice::Both { 2 } else { 1 };
            assert_eq!(words.matches(&mark).count(), marks, "{kept:?}: {words}");
            assert_eq!(words.matches("[^").count(), marks, "{kept:?}: {words}");
        }
    }
}

/// A footnote deleted, then another made, which the application gives the same label:
/// the texts read alike. The new one keeps its mark whatever is answered about the
/// first, and one without a uid is told from it all the same.
#[test]
fn a_footnote_made_under_the_label_of_a_deleted_one_keeps_its_mark() {
    for (first, text) in [
        (uid(4001), CITING),
        (uid(4001), "Years later, she wrote[^fn1].\n"),
        (Uuid::nil(), "Years later, she wrote[^fn1].\n"),
    ] {
        let mut start = start();
        start.orphan_footnotes.clear();
        footnotes(&mut start, 5)[0].uid = first;
        let replace = |b: &mut WorkBundle| {
            footnotes(b, 5).clear();
            footnotes(b, 5).push(footnote(7, "fn1", "The new one."));
            set_text(b, 5, text);
        };
        let (a, b) = files(start, Some(&same), &replace, &elsewhere);
        for (mine, other) in [(&a, &b), (&b, &a)] {
            for merged in [
                run(mine, other, &[]),
                removed(mine, other, "/footnote/", &[]),
            ] {
                let kept = footnotes(&mut merged.bundle.clone(), 5).clone();
                let new = kept.iter().find(|f| f.uid == uid(4007));
                let new = new.unwrap_or_else(|| panic!("{text}: {kept:?}"));
                let words = text_of(&merged.bundle, 5).unwrap();
                assert!(words.contains(&format!("[^{}]", new.label)), "{words}");
                marks_and_notes_agree(&merged.bundle);
            }
        }
    }
}

/// Two footnotes made since, one in each file, in two scenes, under one label: a book
/// printed from the merged project would show one of them at both marks.
#[test]
fn two_new_footnotes_in_two_scenes_do_not_share_a_label() {
    let add = |n: u128, note: u128| {
        move |b: &mut WorkBundle| {
            set_text(b, n, "She did not sleep[^fn3].\n");
            footnotes(b, n).push(footnote(note, "fn3", &format!("On {n}.")));
        }
    };
    for same in [None, Some(&same as Change<'_>)] {
        let (a, b) = files(start(), same, &add(4, 8), &add(2, 9));
        for (mine, other) in [(&a, &b), (&b, &a)] {
            let merged = run(mine, other, &[]);
            assert_eq!(asked(&merged), [""; 0]);
            marks_and_notes_agree(&merged.bundle);
            let mut left = merged.bundle.clone();
            let labels = [4, 2].map(|n| footnotes(&mut left, n)[0].label.clone());
            assert_ne!(labels[0], labels[1]);
            // The project's own keeps the label it has there.
            let own = if std::ptr::eq(mine, &a) { 0 } else { 1 };
            assert_eq!(labels[own], "fn3");
            let told = |n: &Notice| matches!(n, Notice::FootnoteRelabelled { .. });
            assert!(merged.plan.notices.iter().any(told));
        }
    }
}

/// A footnote one file deleted, then another it made elsewhere under the same label: when
/// both stay, the project's own footnote keeps the label it has there.
#[test]
fn of_two_footnotes_of_one_label_the_copy_s_gets_another() {
    let replace = |b: &mut WorkBundle| {
        footnotes(b, 5).clear();
        set_text(b, 5, PLAIN);
        footnotes(b, 4).push(footnote(7, "fn1", "The new one."));
        set_text(b, 4, "She did not sleep[^fn1].\n");
    };
    let (a, b) = files(start(), Some(&same), &replace, &|b| {
        set_text(b, 2, "The train was early.\n")
    });
    for (mine, other, own) in [(&a, &b, 4), (&b, &a, 5)] {
        let merged = run(mine, other, &[]);
        // The text of the first is kept where its mark is, by an answer.
        let key = text_question(5);
        let kept = if own == 5 {
            Choice::Mine
        } else {
            Choice::Other
        };
        let merged = if asked(&merged).contains(&&*key) {
            run(mine, other, &[(&key, kept)])
        } else {
            merged
        };
        marks_and_notes_agree(&merged.bundle);
        let all: Vec<FootnoteFile> = notes::rows::<FootnoteFile>(&merged.bundle)
            .map(|(_, note)| note.clone())
            .collect();
        let label = |n: u128| &all.iter().find(|f| f.uid == uid(n)).unwrap().label;
        assert_ne!(label(4007), label(4001));
        let own = if own == 4 { 4007 } else { 4001 };
        assert_eq!(label(own), "fn1");
    }
}

/// The same of two that no uid tells apart: they are not one footnote that moved.
#[test]
fn two_new_footnotes_with_no_uid_in_two_scenes_are_both_kept() {
    let add = |n: u128| {
        move |b: &mut WorkBundle| {
            let mut new = footnote(8, "fn3", &format!("On {n}."));
            new.uid = Uuid::nil();
            footnotes(b, n).push(new);
            set_text(b, n, "She did not sleep[^fn3].\n");
        }
    };
    for same in [None, Some(&same as Change<'_>)] {
        let (a, b) = files(start(), same, &add(4), &add(2));
        for (mine, other) in [(&a, &b), (&b, &a)] {
            let merged = run(mine, other, &[]);
            assert_eq!(asked(&merged), [""; 0]);
            for n in [2, 4] {
                let kept = footnotes(&mut merged.bundle.clone(), n).clone();
                assert_eq!(kept.len(), 1);
                assert_eq!(kept[0].body, format!("On {n}."));
            }
        }
    }
}

/// A mark with no footnote, typed by hand, is not taken for that of a footnote given a new
/// label.
#[test]
fn a_new_label_is_none_a_text_already_holds() {
    let mut start = start();
    start.orphan_footnotes.clear();
    set_text(&mut start, 4, "By hand[^fn3].\n");
    let add = |n: u128, note: u128| {
        move |b: &mut WorkBundle| {
            footnotes(b, n).push(footnote(note, "fn2", "A new one."));
            set_text(b, n, "She slept[^fn2].\n");
        }
    };
    let (a, b) = files(start, None, &add(2, 7), &add(3, 8));
    for (mine, other) in [(&a, &b), (&b, &a)] {
        let merged = run(mine, other, &[]);
        let mut labels: Vec<&str> = notes::rows::<FootnoteFile>(&merged.bundle)
            .map(|(_, f)| f.label.as_str())
            .collect();
        labels.sort();
        assert_eq!(labels, ["fn1", "fn2", "fn4"]);
    }
}

/// Over a common state a footnote deleted goes without a question. A text that is kept
/// and still cites it keeps it: no mark is left without its footnote.
#[test]
fn over_a_common_state_a_footnote_the_kept_text_cites_stays() {
    // In its own text: one deleted it with its mark, the other wrote on the same words.
    let delete = |b: &mut WorkBundle| {
        footnotes(b, 5).clear();
        set_text(b, 5, "Some years later.\n");
    };
    let write = |b: &mut WorkBundle| set_text(b, 5, "Many years[^fn1] later on.\n");
    let (a, b) = files(start(), None, &delete, &write);
    let text = text_question(5);
    for (mine, other) in [(&a, &b), (&b, &a)] {
        for kept in [Choice::Mine, Choice::Other, Choice::Both] {
            let merged = run(mine, other, &[(&text, kept)]);
            assert_eq!(merged.plan.base, BaseKind::Snapshot);
            assert_eq!(asked(&merged), [&*text]);
            marks_and_notes_agree(&merged.bundle);
        }
    }
    // In another text, which the other file made cite it since.
    let write = |b: &mut WorkBundle| set_text(b, 4, "She did not sleep[^fn1].\n");
    let (a, b) = files(start(), None, &delete, &write);
    for (mine, other) in [(&a, &b), (&b, &a)] {
        let merged = run(mine, other, &[]);
        assert!(text_of(&merged.bundle, 4).unwrap().contains("[^fn1]"));
        let left = footnotes(&mut merged.bundle.clone(), 4).clone();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].uid, uid(4001));
        marks_and_notes_agree(&merged.bundle);
    }
}

/// What followed a mark at the start of its line is still words once the mark is gone,
/// not the start of a list or a heading.
#[test]
fn the_words_after_a_mark_that_opened_its_line_stay_words() {
    let gone: BTreeSet<String> = ["fn1".to_string()].into();
    let plain = |text: &str| skrib_format::convert::djot_plain_text(text).unwrap().0;
    for (text, words) in [
        ("[^fn1]- he said, and left.\n", "- he said, and left."),
        ("[^fn1]# not a heading\n", "# not a heading"),
        ("[^fn1][^fn1]1. not a list\n", "1. not a list"),
        (
            "One.\n\n[^fn1]> not a quote\n\nTwo[^fn1].\n",
            "> not a quote",
        ),
        ("> [^fn1]- in a quote\n", "- in a quote"),
    ] {
        let without = notes::without_marks(text, &gone);
        assert!(!without.contains("[^"), "{without}");
        assert!(plain(&without).contains(words), "{text:?}: {without:?}");
    }
    // Elsewhere nothing but the mark goes, and no mark but those.
    for (text, without) in [
        ("One[^fn1] - two[^fn2].\n", "One - two[^fn2].\n"),
        ("- One[^fn1]\n- Two\n", "- One\n- Two\n"),
        ("As written: `[^fn1]`\n", "As written: `[^fn1]`\n"),
    ] {
        assert_eq!(notes::without_marks(text, &gone), without);
    }
}

// ── A comment and its place ──────────────────────────────────────────────────

/// A scene deleted in one file, whose comment is detached there, and kept by the merge:
/// the comment is on its scene, and nowhere else.
#[test]
fn a_comment_of_a_deleted_scene_that_is_kept_is_there_once() {
    let (a, b) = files(start(), Some(&same), &|b| delete_scene(b, 2), &elsewhere);
    let key = format!("item/{}/removed", uid(2).hyphenated());
    for (mine, other, gone) in [(&a, &b, Choice::Mine), (&b, &a, Choice::Other)] {
        let merged = run(mine, other, &[]);
        assert_eq!(asked(&merged), [&*key]);
        assert_eq!(places_of(&merged.bundle, 3001), [Some(2)]);
        let answered = run(mine, other, &[(&key, gone)]);
        assert_eq!(asked(&answered), [&*key]);
        assert_eq!(places_of(&answered.bundle, 3001), [None]);
    }
}

/// A file an earlier merge left a comment twice in, on its text and detached: one of the
/// two deletes the first, and that is asked about. Answered so, both go.
#[test]
fn a_comment_held_twice_does_not_hide_that_one_deleted_it() {
    let mut start = start();
    let twin = comments(&mut start, 2)[0].clone();
    start.orphan_comments.push(twin);
    let delete = |b: &mut WorkBundle| comments(b, 2).clear();
    let (a, b) = files(start, Some(&same), &delete, &elsewhere);
    let id = uid(3001).hyphenated().to_string();
    for (mine, other) in [(&a, &b), (&b, &a)] {
        let merged = run(mine, other, &[]);
        assert_eq!(asked(&merged).len(), 1, "{:?}", asked(&merged));
        assert_eq!(places_of(&merged.bundle, 3001), [Some(2)]);
        let answered = removed(mine, other, &id, &[]);
        assert_eq!(places_of(&answered.bundle, 3001), []);
    }
}

/// Deleted from both of its places, it is one question; from one of them alone, none.
#[test]
fn a_comment_held_twice_is_asked_about_once() {
    let mut start = start();
    let twin = comments(&mut start, 2)[0].clone();
    start.orphan_comments.push(twin);
    let detached = |b: &mut WorkBundle| b.orphan_comments.retain(|c| c.uid != uid(3001));
    let both = |b: &mut WorkBundle| {
        comments(b, 2).clear();
        detached(b);
    };
    for (delete, questions) in [(&both as Change<'_>, 1), (&detached, 0)] {
        let (a, b) = files(start.clone(), Some(&same), delete, &elsewhere);
        for (mine, other) in [(&a, &b), (&b, &a)] {
            let merged = run(mine, other, &[]);
            assert_eq!(asked(&merged).len(), questions, "{:?}", asked(&merged));
            assert_eq!(places_of(&merged.bundle, 3001), [Some(2)]);
        }
    }
}

/// `c` in each of `places` and nowhere else (2, 3 and 4 are scenes, 0 is detached), with
/// a reply of its own in each when `who` wrote one.
fn place_comment(b: &mut WorkBundle, c: &CommentFile, places: &[u128], who: Option<u128>) {
    b.orphan_comments.retain(|other| other.uid != c.uid);
    for n in [2, 3, 4] {
        comments(b, n).retain(|other| other.uid != c.uid);
    }
    for place in places {
        let mut c = c.clone();
        if let Some(who) = who {
            let words = format!("Reply {who} on {place}.");
            c.replies.push(reply(100 * who + place, &words));
        }
        if *place == 0 {
            c.orphaned = true;
            b.orphan_comments.push(c);
        } else {
            comments(b, *place).push(c);
        }
    }
}

/// One comment on one or two of four places, or twice on one, in the common state and in
/// each file, in every combination, with a reply written on each row: every reply is in
/// the merged project, and the comment is in one place.
#[test]
fn no_reply_is_lost_wherever_a_comment_stands_in_the_two_files() {
    let mut placings: Vec<Vec<u128>> = vec![vec![2, 2], vec![0, 0]];
    for (at, first) in [0, 2, 3, 4].into_iter().enumerate() {
        placings.push(vec![first]);
        placings.extend(
            [0, 2, 3, 4][at + 1..]
                .iter()
                .map(|second| vec![first, *second]),
        );
    }
    let comment = comments(&mut start(), 2)[0].clone();
    let twice_on_one = |places: &[u128]| places.len() == 2 && places[0] == places[1];
    for same in [None, Some(&same as Change<'_>)] {
        for was in placings.iter().filter(|places| !twice_on_one(places)) {
            let mut start = start();
            place_comment(&mut start, &comment, was, None);
            for in_mine in &placings {
                for in_other in &placings {
                    let write = |b: &mut WorkBundle| place_comment(b, &comment, in_mine, Some(1));
                    let there = |b: &mut WorkBundle| place_comment(b, &comment, in_other, Some(2));
                    let (mine, other) = files(start.clone(), same, &write, &there);
                    let merged = run(&mine, &other, &[]).bundle;
                    let case = format!("{was:?}, then {in_mine:?} and {in_other:?}");
                    let all: Vec<&CommentFile> = notes::rows::<CommentFile>(&merged)
                        .map(|(_, c)| c)
                        .filter(|c| c.uid == comment.uid)
                        .collect();
                    for (who, places) in [(1, in_mine), (2, in_other)] {
                        for place in places {
                            let words = format!("Reply {who} on {place}.");
                            let mut replies = all.iter().flat_map(|c| &c.replies);
                            assert!(replies.any(|r| r.body == words), "{words} is lost: {case}");
                        }
                    }
                    if !twice_on_one(in_mine) && !twice_on_one(in_other) {
                        assert_eq!(all.len(), 1, "{case}");
                    }
                }
            }
        }
    }
}

/// The comment is moved to a synopsis both files gave the scene since the state they had
/// in common: what the other changed in it is still told by that state.
#[test]
fn a_comment_moved_to_a_text_the_common_state_had_not_is_merged_over_it() {
    let add_synopsis = |b: &mut WorkBundle| {
        let scene = it(b, 2);
        let mut text = scene.item.prose_refs[0].clone();
        text.file_id = 7_000;
        text.role = common::entities::ContentRole::SynopsisText;
        text.path = format!("{}.synopsis", text.path);
        scene.item.prose_refs.push(text);
        scene.prose.insert(7_000, "In short.\n".into());
    };
    let join = |b: &mut WorkBundle| {
        add_synopsis(b);
        let held = std::mem::take(comments(b, 2));
        it(b, 2).comments = [(7_000, held)].into();
    };
    let write = |b: &mut WorkBundle| {
        add_synopsis(b);
        let held = &mut comments(b, 2)[0];
        held.body = "Is it too late?".into();
        held.replies.clear();
    };
    let (a, b) = files(start(), None, &join, &write);
    for (mine, other) in [(&a, &b), (&b, &a)] {
        let merged = run(mine, other, &[]);
        assert_eq!(asked(&merged), [""; 0]);
        let left: Vec<&CommentFile> = notes::rows::<CommentFile>(&merged.bundle)
            .map(|(_, c)| c)
            .filter(|c| c.uid == uid(3001))
            .collect();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].body, "Is it too late?");
        assert!(left[0].replies.is_empty());
    }
}

/// A comment moved into a scene the other file puts in the trash: with the state both had
/// in common at hand, the writer is asked, and the scene stays out of the trash until
/// then. The one that moved it there and then put the scene in the trash is not asked.
#[test]
fn a_scene_a_comment_was_moved_into_is_not_trashed_unasked() {
    let join = |b: &mut WorkBundle| {
        let held = std::mem::take(comments(b, 2));
        comments(b, 4).extend(held);
    };
    let trash = |b: &mut WorkBundle| {
        let scene = it(b, 4);
        scene.item.activated = false;
        let id = scene.item.file_id;
        b.trash_infos.push(skrib_format::TrashInfoFile {
            file_id: 9_000,
            created_at: T2.into(),
            updated_at: T2.into(),
            trashed_at: T2.into(),
            origin_binder_id: 1,
            trashed_binder: None,
            trashed_binder_item: Some(id),
        });
    };
    let key = format!("item/{}/trashed", uid(4).hyphenated());
    let (a, b) = files(start(), None, &join, &trash);
    for (mine, other) in [(&a, &b), (&b, &a)] {
        let mut merged = run(mine, other, &[]);
        assert_eq!(asked(&merged), [&*key]);
        assert!(it(&mut merged.bundle, 4).item.activated);
    }
    let both = |b: &mut WorkBundle| {
        join(b);
        trash(b);
    };
    let write = |b: &mut WorkBundle| set_text(b, 5, "Many years[^fn1] later.\n");
    let (a, b) = files(start(), None, &both, &write);
    for (mine, other) in [(&a, &b), (&b, &a)] {
        assert_eq!(asked(&run(mine, other, &[])), [""; 0]);
    }
}

/// A reply deleted in one file while the other deleted the scene, which detached the
/// comment: the reply is asked about.
#[test]
fn a_reply_deleted_on_a_comment_the_other_detached_is_asked_about() {
    let delete = |b: &mut WorkBundle| comments(b, 2)[0].replies.clear();
    let (a, b) = files(start(), Some(&same), &delete, &|b| delete_scene(b, 2));
    for (mine, other) in [(&a, &b), (&b, &a)] {
        let merged = run(mine, other, &[]);
        let keys = asked(&merged);
        assert!(keys.iter().any(|k| k.contains("/reply/")), "{keys:?}");
    }
}

/// A detached comment one file deleted while the other wrote a reply to it, with the
/// state both had in common at hand: the reply is not lost without a question.
#[test]
fn a_reply_to_a_detached_comment_the_other_deleted_is_asked_about() {
    let write = |b: &mut WorkBundle| b.orphan_comments[0].replies.push(reply(9, "A new one."));
    let delete = |b: &mut WorkBundle| b.orphan_comments.clear();
    let (a, b) = files(start(), None, &delete, &write);
    for (mine, other) in [(&a, &b), (&b, &a)] {
        let merged = run(mine, other, &[]);
        assert_eq!(merged.plan.base, BaseKind::Snapshot);
        let key = format!("notes/detached/{}/removed", uid(3002).hyphenated());
        assert_eq!(asked(&merged), [&*key]);
        assert_eq!(merged.bundle.orphan_comments[0].replies.len(), 2);
    }
}

/// The notes are matched in a time that grows with their number, not with its square.
#[test]
fn thousands_of_detached_comments_are_matched_quickly() {
    let mut start = start();
    for n in 0..8000 {
        let mut one = comment(100_000 + n, "A remark");
        one.orphaned = true;
        one.replies.push(reply(200_000 + n, "An answer"));
        start.orphan_comments.push(one);
    }
    let delete = |b: &mut WorkBundle| {
        b.orphan_comments.pop();
    };
    let (a, b) = files(start, Some(&same), &delete, &elsewhere);
    let began = std::time::Instant::now();
    let merged = run(&a, &b, &[]);
    assert_eq!(asked(&merged).len(), 1);
    assert_eq!(merged.bundle.orphan_comments.len(), 8001);
    let took = began.elapsed();
    assert!(took < std::time::Duration::from_secs(20), "{took:?}");
}

// ── A writing plan ───────────────────────────────────────────────────────────

/// A scene deleted takes the item of its milestone, not the milestone: one question, on
/// the scene, and one milestone, which has the scene back when it is kept.
#[test]
fn a_milestone_that_lost_its_scene_is_not_asked_about() {
    let (a, b) = files(start(), Some(&same), &|b| delete_scene(b, 2), &elsewhere);
    let key = format!("item/{}/removed", uid(2).hyphenated());
    for (mine, other, gone) in [(&a, &b, Choice::Mine), (&b, &a, Choice::Other)] {
        for (answers, target) in [(vec![], Some(2)), (vec![(&*key, gone)], None)] {
            let merged = run(mine, other, &answers);
            assert_eq!(asked(&merged), [&*key]);
            let left = &merged.bundle.paces[0].milestones;
            assert_eq!(left.len(), 1, "{left:?}");
            assert_eq!(left[0].target_item, target);
            let dropped = |n: &Notice| matches!(n, Notice::ReferenceDropped { .. });
            assert!(!merged.plan.notices.iter().any(dropped));
        }
    }
}

/// A day off or a milestone one of the two renamed, or put on another day, is that one:
/// the change is taken, with no question and no second row.
#[test]
fn a_row_of_a_plan_one_changed_is_not_taken_for_a_deleted_one() {
    let changes: [(&str, Change<'_>); 5] = [
        ("day off renamed", &|b| {
            b.paces[0].holidays[0].label = "The seaside".into();
        }),
        ("day off moved", &|b| {
            b.paces[0].holidays[0].start_date = "2026-08-20".into();
        }),
        ("milestone renamed", &|b| {
            b.paces[0].milestones[0].label = "A first draft".into();
        }),
        ("milestone moved", &|b| {
            b.paces[0].milestones[0].target_date = "2026-09-20".into();
        }),
        ("milestone set on another scene", &|b| {
            b.paces[0].milestones[0].target_item = Some(3);
        }),
    ];
    let plan = |b: &WorkBundle| {
        let p = &b.paces[0];
        let days: Vec<String> = p.holidays.iter().map(holiday_id).collect();
        let marks = p.milestones.iter();
        let marks: Vec<_> = marks
            .map(|ms| (ms.label.clone(), ms.target_date.clone(), ms.target_item))
            .collect();
        (days, marks)
    };
    for (what, change) in changes {
        let (a, b) = files(start(), Some(&same), change, &elsewhere);
        for (mine, other) in [(&a, &b), (&b, &a)] {
            let merged = run(mine, other, &[]);
            assert_eq!(asked(&merged), [""; 0], "{what}");
            assert_eq!(plan(&merged.bundle), plan(&a), "{what}");
            let on = merged.plan.rows.iter().find(|r| r.kind == RowKind::Pace);
            assert!(on.is_some(), "{what} is not in the plan");
        }
    }
}

/// Two days off of one day, one of them deleted: nothing says which of the two a new
/// name is, so the one that is gone is asked about and both others stay.
#[test]
fn a_day_off_nothing_tells_from_another_is_asked_about() {
    let mut start = start();
    start.paces[0].holidays.push(holiday("The mountains"));
    let change = |b: &mut WorkBundle| b.paces[0].holidays[0].label = "The seaside".into();
    let (a, b) = files(start, Some(&same), &change, &elsewhere);
    for (mine, other) in [(&a, &b), (&b, &a)] {
        let merged = run(mine, other, &[]);
        assert_eq!(asked(&merged).len(), 1);
        assert_eq!(merged.bundle.paces[0].holidays.len(), 3);
    }
}

// ── Two items of one name ────────────────────────────────────────────────────

/// Two untitled scenes that have the same number in two chapters are told apart by the
/// chapter; one the copy made is said to be the copy's, by the number it has there.
#[test]
fn two_untitled_items_never_bear_one_name() {
    let mut b = project();
    b.binders[0].items = vec![
        typed(1, BinderItemSubRole::ChapterScene, "One.\n"),
        typed(2, BinderItemSubRole::Scene, "Two.\n"),
        typed(3, BinderItemSubRole::ChapterScene, "Three.\n"),
        typed(4, BinderItemSubRole::Scene, "Four.\n"),
        typed(5, BinderItemSubRole::Scene, "Five.\n"),
        typed(6, BinderItemSubRole::Scene, "Six.\n"),
        typed(7, BinderItemSubRole::Scene, "Seven.\n"),
        typed(9, BinderItemSubRole::Note, "Nine.\n"),
    ];
    b.binders[0].items[2].item.title = "The return".into();
    // Two in the trash, in one chapter: neither has a number.
    b.binders[0].items[5].item.activated = false;
    b.binders[0].items[6].item.activated = false;
    let (mine, mut other) = copies_of(b);
    let new = typed(8, BinderItemSubRole::Scene, "New.\n");
    other.binders[0].items.insert(1, new);
    let naming = Naming::of([&other, &mine, &other]);
    let said = |n| {
        let mark = UNNAMED_BINDER_MARK;
        let said = naming.said(&item_token(uid(n)));
        said.replace(mark, "|").replace(" en-GB|", "|")
    };
    assert_eq!(said(1), "|chapter 1|");
    assert_eq!(said(2), "|scene 2| (|chapter 1|)");
    assert_eq!(said(4), "|scene 2| (The return)");
    assert_eq!(said(5), "|scene 3|");
    assert_eq!(said(6), "|scene 0| (Manuscript 7)");
    assert_eq!(said(7), "|scene 0| (Manuscript 8)");
    assert_eq!(said(8), "|scene 2| (|copy|)");
    assert_eq!(said(9), "Manuscript 6");
}
