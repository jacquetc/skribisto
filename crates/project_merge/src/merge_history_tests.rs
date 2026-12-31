// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Histories a second reading of the merge found it got wrong: a version a
//! file held long before the two parted, a reference one side added to a row
//! another item already wore, a picture the writer answered to remove, and
//! names a merge has to make that nothing else holds.

use super::tests::{T0, it, pair, project, run, saved, set_text, text_of, uid};
use super::*;
use crate::plan::{Choice, ConflictKind, Notice};
use skrib_format::history::{HistoryEntry, HistoryLog};
use skrib_format::{AssetFile, CommentFile, CommentReplyFile, FootnoteFile, WorkBundle};

const TA: &str = "2026-07-01T09:00:00+00:00";
const TB: &str = "2026-07-02T09:00:00+00:00";
const T1: &str = "2026-08-04T09:00:00+00:00";
const T2: &str = "2026-08-05T09:00:00+00:00";

const UNDER_THE_STONE: &str = "The key was under the third stone.\n";
const IN_THE_WELL: &str = "The key was in the well.\n";

/// A project and a copy that start from `base`.
fn pair_of(base: WorkBundle) -> (WorkBundle, WorkBundle) {
    let mut mine = saved(base, T0);
    let mut other = mine.clone();
    mine.lineage.mark_copied_out("the laptop", T0);
    let as_written = other.clone();
    other.lineage.share(&as_written, "the laptop", T0);
    (mine, other)
}

fn conflict<'a>(merged: &'a Merged, key: &str) -> Option<&'a crate::plan::Conflict> {
    merged
        .plan
        .conflicts()
        .map(|(_, c)| c)
        .find(|c| c.key == key)
}

// ── A version held before the two parted ────────────────────────────────────

/// Before the copy was written, scene 3 read "under the stone", then "in the
/// well", then "under the stone" again: that last is the common state.
fn read_twice_before_the_copy() -> (WorkBundle, WorkBundle) {
    let start = saved(project(), TA);
    let mut start = start;
    set_text(&mut start, 3, IN_THE_WELL);
    let mut start = saved(start, TB);
    set_text(&mut start, 3, UNDER_THE_STONE);
    pair_of(start)
}

#[test]
fn a_version_put_back_after_the_copy_is_the_change_of_the_side_that_put_it_back() {
    // Mine puts back "in the well" from its history; the other file never
    // touches scene 3 and edits the epilogue.
    let (mut mine, mut other) = read_twice_before_the_copy();
    set_text(&mut mine, 3, IN_THE_WELL);
    set_text(&mut other, 5, "Years later, theirs.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert!(merged.plan.unanswered().is_empty());
        assert_eq!(
            text_of(&merged.bundle, 3).as_deref(),
            Some(IN_THE_WELL),
            "a text put back after the copy, which the other file never touched, was lost"
        );
        assert_eq!(
            text_of(&merged.bundle, 5).as_deref(),
            Some("Years later, theirs.\n")
        );
    }
}

/// A version this file's log keeps as recorded on another line is no
/// version this file held: the other file's change to that text is taken.
#[test]
fn a_version_recorded_on_another_line_is_not_one_this_file_left() {
    let (mut mine, mut other) = pair();
    set_text(&mut mine, 2, "Mine, elsewhere.\n");
    let mut mine = saved(mine, T1);
    // The other computer's version of scene 3, kept in this file's history
    // under the moment of one of this file's own saves.
    let hash = skrib_format::lineage::text_hash(IN_THE_WELL);
    mine.history.entries.push(HistoryEntry {
        at: chrono::DateTime::parse_from_rfc3339(T1)
            .unwrap()
            .with_timezone(&chrono::Utc)
            .to_rfc3339(),
        item_uid: uid(3),
        role: common::entities::ContentRole::SceneText,
        hash: hash.clone(),
        bytes: IN_THE_WELL.len() as u64,
        thinned_away: 0,
        another_line: true,
    });
    mine.history.blobs.insert(hash, IN_THE_WELL.into());
    set_text(&mut other, 3, IN_THE_WELL);
    let other = saved(other, T2);
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert!(merged.plan.unanswered().is_empty());
        assert_eq!(text_of(&merged.bundle, 3).as_deref(), Some(IN_THE_WELL));
    }
}

fn entry(at: &str, hash: &str, another_line: bool) -> HistoryEntry {
    HistoryEntry {
        at: at.into(),
        item_uid: uid(3),
        role: common::entities::ContentRole::SceneText,
        hash: hash.into(),
        bytes: 1,
        thinned_away: 0,
        another_line,
    }
}

fn log_of(entries: Vec<HistoryEntry>) -> HistoryLog {
    let blobs = entries
        .iter()
        .map(|e| (e.hash.clone(), e.hash.clone()))
        .collect();
    HistoryLog { entries, blobs }
}

#[test]
fn a_version_one_log_holds_as_its_own_is_of_the_merged_file_s_own_past() {
    let mine = log_of(vec![
        entry(TA, "shared", true),
        entry(TB, "both-marked", true),
        entry(T1, "mine-only", true),
    ]);
    let other = log_of(vec![
        entry(TA, "shared", false),
        entry(TB, "both-marked", true),
        entry(T2, "other-only", true),
    ]);
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let united = crate::log::unite(a, b);
        let marked = |hash: &str| {
            united
                .entries
                .iter()
                .find(|e| e.hash == hash)
                .map(|e| e.another_line)
        };
        assert_eq!(marked("shared"), Some(false));
        assert_eq!(marked("both-marked"), Some(true));
        assert_eq!(marked("mine-only"), Some(true));
        assert_eq!(marked("other-only"), Some(true));
        assert_eq!(united.entries.len(), 4);
    }
}

// ── A reference one side added to a row the other removed ───────────────────

#[test]
fn a_status_removed_on_one_side_and_put_on_another_scene_on_the_other_is_asked() {
    let mut base = project();
    it(&mut base, 2).item.status_id = Some(1);
    let (mut mine, mut other) = pair_of(base);
    // Mine removes the status (its one scene loses it); the other puts it on
    // a second scene.
    mine.statuses.clear();
    it(&mut mine, 2).item.status_id = None;
    it(&mut other, 3).item.status_id = Some(1);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert!(
            merged
                .plan
                .conflicts()
                .any(|(_, c)| c.kind == ConflictKind::RemovedVsChanged && c.what == "To do"),
            "the status went, and the scene the other side put it on lost it, unasked"
        );
        assert_eq!(merged.bundle.statuses.len(), 1);
        let mut out = merged.bundle.clone();
        assert!(it(&mut out, 3).item.status_id.is_some());
    }
}

#[test]
fn a_tag_removed_on_one_side_and_put_on_another_scene_on_the_other_is_asked() {
    let mut base = project();
    it(&mut base, 2).item.tag_ids = vec![1];
    let (mut mine, mut other) = pair_of(base);
    mine.tags.clear();
    mine.manifest.work.tag_ids.clear();
    it(&mut mine, 2).item.tag_ids.clear();
    it(&mut other, 3).item.tag_ids = vec![1];
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert!(
            merged
                .plan
                .conflicts()
                .any(|(_, c)| c.kind == ConflictKind::RemovedVsChanged && c.what == "Draft")
        );
        let mut out = merged.bundle.clone();
        assert_eq!(out.tags.len(), 1);
        assert_eq!(it(&mut out, 3).item.tag_ids.len(), 1);
    }
}

#[test]
fn an_item_removed_on_one_side_and_newly_referred_to_from_another_item_is_asked() {
    let mut base = project();
    it(&mut base, 2).item.reference_ids = vec![4];
    let (mut mine, mut other) = pair_of(base);
    for bb in &mut mine.binders {
        bb.items.retain(|i| i.item.uid != uid(4));
    }
    it(&mut mine, 2).item.reference_ids.clear();
    it(&mut other, 5).item.reference_ids = vec![4];
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        let key = format!("item/{}/removed", uid(4).hyphenated());
        assert!(conflict(&merged, &key).is_some(), "{:?}", merged.plan);
        let mut out = merged.bundle.clone();
        assert_eq!(it(&mut out, 5).item.reference_ids.len(), 1);
    }
}

/// The rule is per referrer, not per row: a row worn as it was, by the same
/// item, is no new use, and its removal is not asked.
#[test]
fn a_status_still_worn_only_where_it_was_is_removed_without_a_question() {
    let mut base = project();
    it(&mut base, 2).item.status_id = Some(1);
    let (mut mine, other) = pair_of(base);
    mine.statuses.clear();
    it(&mut mine, 2).item.status_id = None;
    let mine = saved(mine, T1);
    let merged = run(&mine, &other, &[]);
    assert!(merged.plan.unanswered().is_empty());
    assert_eq!(merged.plan.conflicts().count(), 0);
    assert!(merged.bundle.statuses.is_empty());
}

// ── A picture an item newly wears as its cover ──────────────────────────────

fn picture(hash: &str) -> AssetFile {
    AssetFile {
        file_id: 1,
        created_at: T0.into(),
        updated_at: T0.into(),
        content_hash: hash.into(),
        file_name: "cover.png".into(),
        mime_type: "image/png".into(),
        width: 1,
        height: 1,
        byte_size: 3,
        alt: String::new(),
        path: format!("assets/{hash}.png"),
    }
}

#[test]
fn a_cover_whose_picture_the_writer_answered_to_remove_is_taken_off() {
    let hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let mut base = project();
    base.assets.push(picture(hash));
    base.asset_blobs
        .insert(hash.into(), skrib_format::Blob::Bytes(vec![1, 2, 3]));
    let (mut mine, mut other) = pair_of(base);
    mine.assets.clear();
    mine.asset_blobs.clear();
    it(&mut other, 2).item.cover_id = Some(1);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b, keeps, removes) in [
        (&mine, &other, Choice::Other, Choice::Mine),
        (&other, &mine, Choice::Mine, Choice::Other),
    ] {
        let key = format!("asset/{hash}/removed");
        // By default the picture stays, and the item wears it.
        let kept = run(a, b, &[]);
        assert_eq!(conflict(&kept, &key).map(|c| c.default), Some(Some(keeps)));
        let mut out = kept.bundle.clone();
        let cover = it(&mut out, 2).item.cover_id;
        assert!(cover.is_some());
        assert!(out.assets.iter().any(|a| Some(a.file_id) == cover));
        assert!(out.asset_blobs.contains_key(hash));
        // Answered to remove: it goes, and the item no longer wears it.
        let gone = run(a, b, &[(&key, removes)]);
        let mut out = gone.bundle.clone();
        assert_eq!(
            it(&mut out, 2).item.cover_id,
            None,
            "the answer to remove the picture was not followed"
        );
        assert!(out.assets.is_empty() && out.asset_blobs.is_empty());
        assert!(
            gone.plan
                .notices
                .iter()
                .any(|n| matches!(n, Notice::ReferenceDropped { item } if item == "Arrival"))
        );
    }
}

/// A picture a text newly shows stays whatever is answered, so its removal
/// is not asked.
#[test]
fn a_picture_a_text_newly_shows_is_not_asked_about() {
    let hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let mut base = project();
    base.assets.push(picture(hash));
    base.asset_blobs
        .insert(hash.into(), skrib_format::Blob::Bytes(vec![1, 2, 3]));
    let (mut mine, mut other) = pair_of(base);
    mine.assets.clear();
    mine.asset_blobs.clear();
    set_text(
        &mut other,
        3,
        &format!("{UNDER_THE_STONE}\n![map](assets/{hash}.png)\n"),
    );
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(merged.plan.conflicts().count(), 0, "{:?}", merged.plan);
        assert_eq!(merged.bundle.assets.len(), 1);
        assert!(merged.bundle.asset_blobs.contains_key(hash));
    }
}

// ── Names a merge makes ──────────────────────────────────────────────────────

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

fn add_footnote(b: &mut WorkBundle, n: u128, note: FootnoteFile) {
    let item = it(b, n);
    let key = *item.prose.keys().next().unwrap();
    item.footnotes.entry(key).or_default().push(note);
}

fn footnotes_of(b: &WorkBundle, n: u128) -> Vec<FootnoteFile> {
    b.binders
        .iter()
        .flat_map(|bb| &bb.items)
        .find(|i| i.item.uid == uid(n))
        .map(|i| i.footnotes.values().flatten().cloned().collect())
        .unwrap_or_default()
}

#[test]
fn two_footnotes_under_the_highest_label_there_is_are_told_apart() {
    let top = format!("fn{}", u64::MAX);
    let (mut mine, mut other) = pair();
    set_text(
        &mut mine,
        3,
        &format!("{}[^{top}]\n", UNDER_THE_STONE.trim_end()),
    );
    add_footnote(&mut mine, 3, footnote(1, &top, "Mine."));
    set_text(
        &mut other,
        3,
        &format!("{UNDER_THE_STONE}\nA new paragraph.[^{top}]\n"),
    );
    add_footnote(&mut other, 3, footnote(2, &top, "Theirs."));
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    let notes = footnotes_of(&merged.bundle, 3);
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert_ne!(notes[0].label, notes[1].label);
    let text = text_of(&merged.bundle, 3).unwrap();
    for note in &notes {
        assert!(text.contains(&format!("[^{}]", note.label)), "{text}");
    }
}

#[test]
fn a_fresh_label_is_one_neither_file_has() {
    let mut labels: std::collections::BTreeSet<String> =
        ["fn1", "fn3"].into_iter().map(String::from).collect();
    let mut next = 1;
    assert_eq!(crate::notes::fresh_label(&mut labels, &mut next), "fn2");
    assert_eq!(crate::notes::fresh_label(&mut labels, &mut next), "fn4");
    let mut next = u64::MAX;
    labels.insert(format!("fn{}", u64::MAX));
    assert_eq!(crate::notes::fresh_label(&mut labels, &mut next), "fn5");
}

fn said(n: u128, body: &str, reply: Option<&str>) -> CommentFile {
    CommentFile {
        file_id: 0,
        uid: uid(3000 + n),
        created_at: T0.into(),
        updated_at: T0.into(),
        kind: common::entities::CommentAnchorKind::Paragraph,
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
        replies: reply
            .map(|body| CommentReplyFile {
                file_id: 0,
                uid: uid(3500 + n),
                created_at: T1.into(),
                updated_at: T1.into(),
                author_name: "A. Writer".into(),
                author_initials: "AW".into(),
                body: body.into(),
            })
            .into_iter()
            .collect(),
    }
}

/// Two files given their uids on two computers, each with two comments made
/// at one moment with the same words, and two footnotes under one label:
/// nothing tells which is which, so none is paired, and none is lost.
#[test]
fn rows_two_files_name_alike_twice_are_not_paired_and_none_is_lost() {
    let mut mine = saved(project(), T0);
    let key = *it(&mut mine, 3).prose.keys().next().unwrap();
    it(&mut mine, 3)
        .comments
        .insert(key, vec![said(1, "Check.", None), said(2, "Check.", None)]);
    it(&mut mine, 3).footnotes.insert(
        key,
        vec![
            footnote(1, "fn1", "A note."),
            footnote(2, "fn1", "Another."),
        ],
    );
    let mut other = mine.clone();
    for b in [&mut mine, &mut other] {
        b.lineage = Default::default();
        b.history = Default::default();
    }
    other.binders[0].binder.uid = uid(9900);
    for (n, i) in other.binders[0].items.iter_mut().enumerate() {
        i.item.uid = uid(9000 + n as u128);
    }
    let theirs = it_by_title(&mut other, "The house");
    let key = *theirs.prose.keys().next().unwrap();
    theirs.comments.insert(
        key,
        vec![
            said(11, "Check.", Some("Done there.")),
            said(12, "Check.", Some("Also done there.")),
        ],
    );
    theirs.footnotes.insert(
        key,
        vec![
            footnote(11, "fn1", "Theirs."),
            footnote(12, "fn1", "Theirs too."),
        ],
    );
    let merged = run(&mine, &saved(other, T2), &[]);
    // The notice names the items it paired.
    let paired: Vec<&String> = merged
        .plan
        .notices
        .iter()
        .flat_map(|n| match n {
            Notice::PairedByTitle { items } => items.iter().collect(),
            _ => Vec::new(),
        })
        .collect();
    assert!(
        paired.iter().any(|t| t.as_str() == "The house"),
        "{paired:?}"
    );
    let house = merged
        .bundle
        .binders
        .iter()
        .flat_map(|bb| &bb.items)
        .find(|i| i.item.title == "The house")
        .unwrap();
    let replies: Vec<&str> = house
        .comments
        .values()
        .flatten()
        .flat_map(|c| &c.replies)
        .map(|r| r.body.as_str())
        .collect();
    for reply in ["Done there.", "Also done there."] {
        assert!(replies.contains(&reply), "{replies:?}");
    }
    assert_eq!(house.comments.values().flatten().count(), 4);
    let notes: Vec<&str> = house
        .footnotes
        .values()
        .flatten()
        .chain(&merged.bundle.orphan_footnotes)
        .map(|f| f.body.as_str())
        .collect();
    for body in ["A note.", "Another.", "Theirs.", "Theirs too."] {
        assert!(notes.contains(&body), "{notes:?}");
    }
}

fn it_by_title<'a>(b: &'a mut WorkBundle, title: &str) -> &'a mut skrib_format::BundledItem {
    b.binders
        .iter_mut()
        .flat_map(|bb| bb.items.iter_mut())
        .find(|i| i.item.title == title)
        .unwrap()
}

// ── A binder in the trash and an item moved out of it ───────────────────────

/// The project with a second binder, "Notes", holding one note.
fn with_notes() -> WorkBundle {
    let mut b = project();
    let mut notes = b.binders[0].clone();
    notes.binder.file_id = 2;
    notes.binder.uid = uid(901);
    notes.binder.name = "Notes".into();
    notes.items = vec![super::tests::item(7, "Note A", 0, Some("A note.\n"))];
    b.binders.push(notes);
    b.manifest.binder_order = vec![1, 2];
    b
}

#[test]
fn an_item_moved_out_of_a_binder_the_other_side_put_in_the_trash_is_not_lost_in_it() {
    let (mut mine, mut other) = pair_of(with_notes());
    // Mine puts the whole manuscript in the trash.
    mine.binders[0].binder.activated = false;
    for i in &mut mine.binders[0].items {
        i.item.activated = false;
    }
    mine.trash_infos.push(skrib_format::TrashInfoFile {
        file_id: 50,
        created_at: T1.into(),
        updated_at: T1.into(),
        trashed_at: T1.into(),
        origin_binder_id: 1,
        trashed_binder: Some(1),
        trashed_binder_item: None,
    });
    // The other file moves the epilogue to the notes.
    let epilogue = other.binders[0].items.remove(4);
    other.binders[1].items.push(epilogue);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        let notes = merged
            .bundle
            .binders
            .iter()
            .find(|bb| bb.binder.name == "Notes")
            .unwrap();
        let moved = notes
            .items
            .iter()
            .find(|i| i.item.uid == uid(5))
            .expect("the epilogue is in the notes");
        assert!(
            moved.item.activated,
            "the epilogue stands in the trash under no entry: out of sight for good"
        );
        // What stayed in the manuscript went to the trash with it.
        let manuscript = merged
            .bundle
            .binders
            .iter()
            .find(|bb| bb.binder.name == "Manuscript")
            .unwrap();
        assert!(!manuscript.binder.activated);
        assert!(manuscript.items.iter().all(|i| !i.item.activated));
    }
}

#[test]
fn a_binder_removed_after_an_item_was_moved_out_of_it_goes_without_a_question() {
    let (mut mine, other) = pair_of(with_notes());
    let epilogue = mine.binders[0].items.remove(4);
    mine.binders[1].items.push(epilogue);
    mine.binders.remove(0);
    mine.manifest.binder_order = vec![2];
    let mine = saved(mine, T1);
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(merged.plan.conflicts().count(), 0, "{:?}", merged.plan);
        let names: Vec<&str> = merged
            .bundle
            .binders
            .iter()
            .map(|bb| bb.binder.name.as_str())
            .collect();
        assert_eq!(names, ["Notes"]);
        assert!(
            merged.bundle.binders[0]
                .items
                .iter()
                .any(|i| i.item.uid == uid(5))
        );
    }
    // A scene the other file added to that binder since: asked, and kept.
    let (mut mine, mut other) = pair_of(with_notes());
    mine.binders.remove(0);
    mine.manifest.binder_order = vec![2];
    let mut added = super::tests::item(6, "Added there", 0, Some("New.\n"));
    added.item.uid = uid(60);
    other.binders[0].items.push(added);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert!(
        merged
            .plan
            .conflicts()
            .any(|(_, c)| c.kind == ConflictKind::RemovedVsChanged && c.what == "Manuscript")
    );
}

/// Answered to remove a picture a merged text still shows: the picture
/// stays for the text, and the item newly wearing it as its cover keeps it.
#[test]
fn a_cover_whose_picture_a_text_keeps_is_not_taken_off() {
    let hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let mut base = project();
    base.assets.push(picture(hash));
    base.asset_blobs
        .insert(hash.into(), skrib_format::Blob::Bytes(vec![1, 2, 3]));
    set_text(
        &mut base,
        5,
        &format!("Years later.\n\n![map](assets/{hash}.png)\n"),
    );
    let (mut mine, mut other) = pair_of(base);
    // Mine wears it as the epilogue's cover and shows it in another scene;
    // the other file removes the picture, and the epilogue's showing it.
    it(&mut mine, 5).item.cover_id = Some(1);
    set_text(
        &mut mine,
        3,
        &format!("{UNDER_THE_STONE}\n![map](assets/{hash}.png)\n"),
    );
    other.assets.clear();
    other.asset_blobs.clear();
    set_text(&mut other, 5, "Years later.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let key = format!("asset/{hash}/removed");
    let merged = run(&mine, &other, &[(&key, Choice::Other)]);
    assert!(conflict(&merged, &key).is_some());
    let mut out = merged.bundle.clone();
    assert!(text_of(&out, 3).unwrap().contains(hash));
    assert!(out.assets.iter().any(|a| a.content_hash == hash));
    assert!(
        it(&mut out, 5).item.cover_id.is_some(),
        "the cover was taken off a picture the project keeps"
    );
}

// ── A move asked about whatever is answered about where it went ─────────────

#[test]
fn a_move_into_a_folder_the_other_side_removed_is_asked_whatever_the_answer_about_the_folder() {
    let mut base = project();
    let mut folder = super::tests::item(6, "Loose ends", 0, None);
    folder.item.uid = uid(6);
    base.binders[0].items.push(folder);
    let (mut mine, mut other) = pair_of(base);
    // Mine renames the folder and puts the arrival in it.
    it(&mut mine, 6).item.title = "Loose ends, sorted".into();
    let mut arrival = mine.binders[0].items.remove(1);
    arrival.item.indent = 1;
    mine.binders[0].items.push(arrival);
    // The other file removes the folder and puts the arrival at the top.
    other.binders[0].items.retain(|i| i.item.uid != uid(6));
    let mut arrival = other.binders[0].items.remove(1);
    arrival.item.indent = 0;
    other.binders[0].items.push(arrival);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let moved = format!("item/{}/moved", uid(2).hyphenated());
    let removed = format!("item/{}/removed", uid(6).hyphenated());
    let asked = run(&mine, &other, &[]);
    assert!(conflict(&asked, &moved).is_some(), "{:?}", asked.plan);
    assert!(conflict(&asked, &removed).is_some());
    for answer in [Choice::Mine, Choice::Other] {
        let merged = run(&mine, &other, &[(&removed, answer)]);
        assert!(
            conflict(&merged, &moved).is_some(),
            "answered {answer:?} about the folder, the move is no longer asked"
        );
        let keys = |m: &Merged| -> std::collections::BTreeSet<String> {
            m.plan.conflicts().map(|(_, c)| c.key.clone()).collect()
        };
        assert_eq!(keys(&merged), keys(&asked));
    }
}

/// A folder one side put in the trash, with a scene under it, while the
/// other side moved that scene out and removed the folder: whether the scene
/// goes to the trash with the folder is asked whatever is answered about
/// removing the folder.
#[test]
fn the_trash_question_stays_whatever_the_answer_about_removing_its_folder() {
    let (mut mine, mut other) = pair();
    // Mine renames "Part one" and puts it in the trash with what is under it.
    it(&mut mine, 1).item.title = "Part one, kept".into();
    for n in [1, 2, 3, 4] {
        it(&mut mine, n).item.activated = false;
    }
    let root = it(&mut mine, 1).item.file_id;
    mine.trash_infos.push(skrib_format::TrashInfoFile {
        file_id: 51,
        created_at: T1.into(),
        updated_at: T1.into(),
        trashed_at: T1.into(),
        origin_binder_id: 1,
        trashed_binder: None,
        trashed_binder_item: Some(root),
    });
    // The other file takes "Night" out of the folder, then removes the folder
    // and what is left in it.
    let mut night = other.binders[0].items.remove(3);
    night.item.indent = 0;
    other.binders[0].items.push(night);
    other.binders[0]
        .items
        .retain(|i| ![uid(1), uid(2), uid(3)].contains(&i.item.uid));
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let removed = format!("item/{}/removed", uid(1).hyphenated());
    let keys = |m: &Merged| -> std::collections::BTreeSet<String> {
        m.plan.conflicts().map(|(_, c)| c.key.clone()).collect()
    };
    for (a, b, remove) in [
        (&mine, &other, Choice::Other),
        (&other, &mine, Choice::Mine),
    ] {
        let asked = run(a, b, &[]);
        assert!(conflict(&asked, &removed).is_some(), "{:?}", asked.plan);
        let gone = run(a, b, &[(&removed, remove)]);
        assert_eq!(
            keys(&gone),
            keys(&asked),
            "an answer about the folder changed what else is asked"
        );
    }
}

/// Two rows of one list that nothing tells apart (here two comments a file
/// holds under one uid) are each kept: neither is dropped as the same row
/// again, on either side, and each is paired with its like on the other.
#[test]
fn two_rows_of_one_list_under_one_name_are_both_kept() {
    let (mut mine, mut other) = pair();
    let key = *it(&mut mine, 3).prose.keys().next().unwrap();
    let mut second = said(1, "Second.", None);
    second.created_at = T1.into();
    let twins = vec![said(1, "First.", None), second];
    it(&mut mine, 3).comments.insert(key, twins.clone());
    it(&mut other, 3).comments.insert(key, twins);
    // Each side then changes something else.
    set_text(&mut mine, 5, "Years later, mine.\n");
    it(&mut other, 2).item.title = "Renamed there".into();
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        let bodies: Vec<&str> = merged
            .bundle
            .binders
            .iter()
            .flat_map(|bb| &bb.items)
            .flat_map(|i| i.comments.values().flatten())
            .chain(&merged.bundle.orphan_comments)
            .map(|c| c.body.as_str())
            .collect();
        assert!(bodies.contains(&"First."), "{bodies:?}");
        assert!(bodies.contains(&"Second."), "{bodies:?}");
    }
}

/// An answer a conflict does not offer ("both" to whether a removed item
/// stays) is no answer: the conflict stays open, and its default is not
/// taken for the writer's choice.
#[test]
fn an_answer_a_conflict_does_not_offer_leaves_it_open() {
    let (mut mine, mut other) = pair();
    it(&mut mine, 2).item.title = "Renamed here".into();
    other.binders[0].items.retain(|i| i.item.uid != uid(2));
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let removed = format!("item/{}/removed", uid(2).hyphenated());
    let asked = run(&mine, &other, &[]);
    let offered = conflict(&asked, &removed).expect("the removal is asked");
    assert!(!offered.allowed.contains(&Choice::Both));
    assert!(offered.chosen.is_some(), "it has a default");
    let answered = run(&mine, &other, &[(&removed, Choice::Both)]);
    assert_eq!(
        conflict(&answered, &removed).and_then(|c| c.chosen),
        None,
        "an answer it does not offer was replaced by the default"
    );
    assert!(answered.plan.unanswered().iter().any(|c| c.key == removed));
}

// ── A whole binder put in the trash ─────────────────────────────────────────

/// Put the binder "Manuscript", and everything in it, in the trash.
fn trash_binder(b: &mut WorkBundle) {
    b.binders[0].binder.activated = false;
    for i in &mut b.binders[0].items {
        i.item.activated = false;
    }
    b.trash_infos.push(skrib_format::TrashInfoFile {
        file_id: 60,
        created_at: T1.into(),
        updated_at: T1.into(),
        trashed_at: T1.into(),
        origin_binder_id: 1,
        trashed_binder: Some(1),
        trashed_binder_item: None,
    });
}

fn binder_question(merged: &Merged) -> Option<String> {
    merged
        .plan
        .conflicts()
        .map(|(_, c)| c)
        .find(|c| c.kind == ConflictKind::TrashedVsEdited && c.key.starts_with("binder/"))
        .map(|c| c.key.clone())
}

fn is_live(b: &WorkBundle, n: u128) -> Option<bool> {
    b.binders
        .iter()
        .flat_map(|bb| &bb.items)
        .find(|i| i.item.uid == uid(n))
        .map(|i| i.item.activated)
}

/// One side puts the whole manuscript in the trash; the other edited a scene
/// in it, added one, or took one out of the trash. That scene is not taken
/// out of the book without a question: kept by default, with the binder, and
/// put in the trash with everything else only when the writer says so.
#[test]
fn a_binder_put_in_the_trash_asks_about_a_scene_the_other_side_touched() {
    type Touch = fn(&mut WorkBundle);
    let edited: Touch = |o| set_text(o, 3, "The key was in the well after all.\n");
    let added: Touch = |o| {
        let mut new = super::tests::item(6, "Morning", 0, Some("Light came.\n"));
        new.item.uid = uid(6);
        o.binders[0].items.push(new);
    };
    for (name, touch, scene, start_trashed) in [
        ("edited", edited, 3u128, false),
        ("added", added, 6, false),
        (
            "restored",
            (|o: &mut WorkBundle| {
                it(o, 4).item.activated = true;
                o.trash_infos.clear();
            }) as Touch,
            4,
            true,
        ),
    ] {
        let mut base = project();
        if start_trashed {
            it(&mut base, 4).item.activated = false;
            let id = it(&mut base, 4).item.file_id;
            base.trash_infos.push(skrib_format::TrashInfoFile {
                file_id: 61,
                created_at: T0.into(),
                updated_at: T0.into(),
                trashed_at: T0.into(),
                origin_binder_id: 1,
                trashed_binder: None,
                trashed_binder_item: Some(id),
            });
        }
        let (mut mine, mut other) = pair_of(base);
        trash_binder(&mut mine);
        touch(&mut other);
        let (mine, other) = (saved(mine, T1), saved(other, T2));
        for (a, b, trash) in [
            (&mine, &other, Choice::Mine),
            (&other, &mine, Choice::Other),
        ] {
            let asked = run(a, b, &[]);
            let key = binder_question(&asked)
                .unwrap_or_else(|| panic!("{name}: not asked: {:?}", asked.plan));
            assert_eq!(
                is_live(&asked.bundle, scene),
                Some(true),
                "{name}: the scene left the book by default"
            );
            assert!(asked.bundle.binders[0].binder.activated, "{name}");
            assert!(
                asked
                    .bundle
                    .trash_infos
                    .iter()
                    .all(|ti| ti.trashed_binder.is_none() || ti.trashed_binder_item.is_some()),
                "{name}: an entry still puts the binder in the trash"
            );
            let trashed = run(a, b, &[(&key, trash)]);
            assert_eq!(is_live(&trashed.bundle, scene), Some(false), "{name}");
            assert!(!trashed.bundle.binders[0].binder.activated, "{name}");
            assert!(
                trashed.bundle.binders[0]
                    .items
                    .iter()
                    .all(|i| !i.item.activated),
                "{name}"
            );
        }
    }
}

/// When the other side touched nothing in it, a binder put in the trash goes
/// there with everything in it, unasked.
#[test]
fn a_binder_put_in_the_trash_with_nothing_touched_goes_unasked() {
    let (mut mine, mut other) = pair();
    trash_binder(&mut mine);
    other.manifest.work.title = "Renamed there".into();
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(binder_question(&merged), None, "{:?}", merged.plan);
        assert!(!merged.bundle.binders[0].binder.activated);
        assert!(
            merged.bundle.binders[0]
                .items
                .iter()
                .all(|i| !i.item.activated)
        );
    }
}

/// Two files given their uids on two computers, with no common state: a
/// "Monday" at the top of the manuscript in one, a "Monday" inside a folder
/// in the other. Two items in two places are not paired by their title:
/// both are in the merged project.
#[test]
fn two_items_of_one_title_under_different_parents_are_not_paired() {
    let mut mine = saved(project(), T0);
    let mut monday = super::tests::item(6, "Monday", 0, Some("It rained.\n"));
    monday.item.uid = uid(6);
    mine.binders[0].items.push(monday);
    let mut other = mine.clone();
    for b in [&mut mine, &mut other] {
        b.lineage = Default::default();
        b.history = Default::default();
    }
    other.binders[0].binder.uid = uid(9900);
    for (n, i) in other.binders[0].items.iter_mut().enumerate() {
        i.item.uid = uid(9000 + n as u128);
    }
    // In the other file, "Monday" stands inside "Part one".
    let mut theirs = other.binders[0].items.pop().unwrap();
    theirs.item.indent = 1;
    other.binders[0].items.insert(4, theirs);
    let merged = run(&mine, &saved(other, T2), &[]);
    assert!(
        merged
            .plan
            .notices
            .iter()
            .any(|n| matches!(n, Notice::PairedByTitle { .. }))
    );
    let paired: Vec<&String> = merged
        .plan
        .notices
        .iter()
        .flat_map(|n| match n {
            Notice::PairedByTitle { items } => items.iter().collect(),
            _ => Vec::new(),
        })
        .collect();
    assert!(!paired.iter().any(|t| t.as_str() == "Monday"), "{paired:?}");
    let mondays = merged
        .bundle
        .binders
        .iter()
        .flat_map(|bb| &bb.items)
        .filter(|i| i.item.title == "Monday")
        .count();
    assert_eq!(mondays, 2, "one Monday is gone");
    // What stands in the same place is still paired.
    let arrivals = merged
        .bundle
        .binders
        .iter()
        .flat_map(|bb| &bb.items)
        .filter(|i| i.item.title == "Arrival")
        .count();
    assert_eq!(arrivals, 1);
}

// ── Comments after a text is merged ────────────────────────────────────────

const GARDEN: &str = "The garden was wild.\n\nShe opened the door.\n";
const REWRITTEN: &str = "A storm had come.\n\nThe garden was wild.\n\nShe opened the window.\n";

/// A comment on `words` of `text` (Djot), on its paragraph or on the words.
fn note_on(n: u128, text: &str, words: &str, paragraph: bool) -> CommentFile {
    let (plain, starts) = skrib_format::convert::djot_plain_text(text).unwrap();
    let at = plain.find(words).unwrap();
    let start = plain[..at].chars().count();
    let (start, end, block) = if paragraph {
        let block = starts.iter().rposition(|s| *s <= start).unwrap();
        let end = starts
            .get(block + 1)
            .map(|s| s - 1)
            .unwrap_or(plain.chars().count());
        (starts[block], end, block)
    } else {
        (start, start + words.chars().count(), 0)
    };
    let anchor = skribisto_model::comment_anchor::capture(&plain, start, end, block);
    let mut c = said(n, "A note.", None);
    c.kind = if paragraph {
        common::entities::CommentAnchorKind::Paragraph
    } else {
        common::entities::CommentAnchorKind::Range
    };
    c.range_start = anchor.start as u64;
    c.range_length = anchor.length as u64;
    c.quote_prefix = anchor.prefix;
    c.quote_exact = anchor.exact;
    c.quote_exact_truncated = anchor.exact_truncated;
    c.quote_suffix = anchor.suffix;
    c.block_ordinal_hint = block as u64;
    c
}

fn comments_on(b: &WorkBundle, n: u128) -> Vec<CommentFile> {
    b.binders
        .iter()
        .flat_map(|bb| &bb.items)
        .find(|i| i.item.uid == uid(n))
        .map(|i| i.comments.values().flatten().cloned().collect())
        .unwrap_or_default()
}

fn with_comment(text: &str, note: CommentFile) -> WorkBundle {
    let mut base = project();
    set_text(&mut base, 3, text);
    let key = *it(&mut base, 3).prose.keys().next().unwrap();
    it(&mut base, 3).comments.insert(key, vec![note]);
    base
}

/// The copy put a paragraph above the one a comment is about and rewrote
/// the words it was on; its own file holds the comment detached. The merged
/// text is the copy's: the comment is detached there too, and the writer is
/// told, instead of landing on the paragraph that now has its old number.
#[test]
fn a_paragraph_comment_whose_words_the_other_side_rewrote_is_detached_and_said() {
    let note = note_on(1, GARDEN, "She opened the door.", true);
    let (mut mine, mut other) = pair_of(with_comment(GARDEN, note));
    set_text(&mut other, 3, REWRITTEN);
    for c in it(&mut other, 3).comments.values_mut().flatten() {
        c.orphaned = true;
        c.orphan_reason = common::entities::CommentOrphanReason::TextNotFound;
    }
    set_text(&mut mine, 5, "Years later, mine.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(text_of(&merged.bundle, 3).as_deref(), Some(REWRITTEN));
        let comments = comments_on(&merged.bundle, 3);
        assert_eq!(comments.len(), 1);
        assert!(comments[0].orphaned, "stored as on another paragraph");
        if std::ptr::eq(a, &mine) {
            assert!(
                merged
                    .plan
                    .notices
                    .iter()
                    .any(|n| matches!(n, Notice::CommentDetached { .. })),
                "{:?}",
                merged.plan.notices
            );
        }
    }
}

/// A comment on a paragraph this project made after the copy was written,
/// whose words the copy rewrote: in the merged text its words are not there,
/// so it is kept detached and said, never put on another paragraph.
#[test]
fn a_paragraph_comment_whose_words_are_gone_from_the_merged_text_is_detached() {
    let (mut mine, mut other) = pair_of(with_comment(GARDEN, note_on(9, GARDEN, "wild", false)));
    for b in [&mut mine, &mut other] {
        it(b, 3).comments.clear();
    }
    let key = *it(&mut mine, 3).prose.keys().next().unwrap();
    it(&mut mine, 3)
        .comments
        .insert(key, vec![note_on(1, GARDEN, "She opened the door.", true)]);
    set_text(&mut other, 3, REWRITTEN);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert_eq!(text_of(&merged.bundle, 3).as_deref(), Some(REWRITTEN));
    let comments = comments_on(&merged.bundle, 3);
    assert_eq!(comments.len(), 1);
    assert!(
        comments[0].orphaned,
        "put on another paragraph: {comments:?}"
    );
    assert!(
        merged
            .plan
            .notices
            .iter()
            .any(|n| matches!(n, Notice::CommentDetached { .. }))
    );
}

/// The copy moved a comment to other words of a text only it changed: in
/// the merged text, which is the copy's, the comment is where the copy put
/// it, not back on the words it was on before.
#[test]
fn a_comment_the_other_side_moved_stays_where_it_put_it() {
    let text = "She opened the door and looked at the wall.\n";
    let (mine, mut other) = pair_of(with_comment(text, note_on(1, text, "door", false)));
    let moved_text = "She opened the door and looked long at the wall.\n";
    set_text(&mut other, 3, moved_text);
    let moved = note_on(1, moved_text, "wall", false);
    for c in it(&mut other, 3).comments.values_mut().flatten() {
        *c = moved.clone();
    }
    let mut mine = mine;
    set_text(&mut mine, 5, "Years later, mine.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        let comments = comments_on(&merged.bundle, 3);
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].quote_exact, "wall", "{comments:?}");
        assert_eq!(comments[0].range_start, moved.range_start);
        assert!(!comments[0].orphaned);
    }
}

/// A save made after the two parted, on a computer whose clock gave it the
/// very moment of a save from before they parted: a version that earlier
/// save recorded is not one this file held after the parting. The other
/// side's rewrite, which happens to read as that old version, is its change
/// and is kept.
#[test]
fn a_moment_shared_with_a_save_before_the_parting_proves_nothing() {
    // Before the copy: scene 3 read "in the well" at TA, then "under the
    // stone" again at TB, the common state.
    let mut start = saved(project(), T0);
    set_text(&mut start, 3, IN_THE_WELL);
    let mut start = saved(start, TA);
    set_text(&mut start, 3, UNDER_THE_STONE);
    let (mut mine, mut other) = pair_of(saved(start, TB));
    // Mine changes the epilogue, saved at a moment its clock makes TA again.
    set_text(&mut mine, 5, "Years later, mine.\n");
    let mine = saved(mine, TA);
    // The other rewrites scene 3, as it happens to the old words.
    set_text(&mut other, 3, IN_THE_WELL);
    let other = saved(other, T2);
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(
            text_of(&merged.bundle, 3).as_deref(),
            Some(IN_THE_WELL),
            "the other side's rewrite was taken for this side's undo"
        );
    }
}

/// A comment on the last time `words` stand in `text`.
fn note_on_last(n: u128, text: &str, words: &str) -> CommentFile {
    let (plain, starts) = skrib_format::convert::djot_plain_text(text).unwrap();
    let at = plain.rfind(words).unwrap();
    let start = plain[..at].chars().count();
    let end = start + words.chars().count();
    let anchor = skribisto_model::comment_anchor::capture(
        &plain,
        start,
        end,
        skribisto_model::comment_anchor::block_of(&starts, start),
    );
    let mut note = note_on(n, text, words, false);
    note.range_start = anchor.start as u64;
    note.range_length = anchor.length as u64;
    note.quote_prefix = anchor.prefix;
    note.quote_exact = anchor.exact;
    note.quote_exact_truncated = anchor.exact_truncated;
    note.quote_suffix = anchor.suffix;
    note.block_ordinal_hint = anchor.block_ordinal as u64;
    note
}

/// A text both sides changed in different paragraphs is merged three ways. A
/// comment on the second of two alike words in one side's paragraph follows
/// that side's text into the merged one by its edits: it stays on the word it
/// was on, not on the first word that reads the same.
#[test]
fn a_comment_in_a_text_merged_three_ways_follows_its_side_s_edits() {
    let text = "The key. The key.\n\nThe end.\n";
    let (mut mine, mut other) = pair_of(with_comment(text, note_on_last(1, text, "key")));
    // Mine adds a paragraph in front; the other rewrites the last one.
    let mine_text = "Morning.\n\nThe key. The key.\n\nThe end.\n";
    set_text(&mut mine, 3, mine_text);
    let moved = note_on_last(1, mine_text, "key");
    for c in it(&mut mine, 3).comments.values_mut().flatten() {
        *c = moved.clone();
    }
    set_text(&mut other, 3, "The key. The key.\n\nThe very end.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged_text = "Morning.\n\nThe key. The key.\n\nThe very end.\n";
    let expected = note_on_last(1, merged_text, "key");
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(text_of(&merged.bundle, 3).as_deref(), Some(merged_text));
        let comments = comments_on(&merged.bundle, 3);
        assert_eq!(comments.len(), 1);
        assert!(!comments[0].orphaned, "{comments:?}");
        assert_eq!(
            comments[0].range_start, expected.range_start,
            "{comments:?}"
        );
    }
}

/// Both sides hold the comment's row as the base had it, but only the other's text
/// still has the comment's words at that place: mine put a paragraph in front and its
/// row was never moved. The comment is followed from the other's text, whichever
/// side is mine; mine's stale place, among words all alike, would have been a guess.
#[test]
fn a_comment_is_followed_from_the_side_whose_text_holds_it_at_its_place() {
    let words = vec!["key"; 30].join(" ");
    let text = format!("{words}\n\nThe end.\n");
    let start = 14 * 4;
    let (plain, starts) = skrib_format::convert::djot_plain_text(&text).unwrap();
    let anchor = skribisto_model::comment_anchor::capture(
        &plain,
        start,
        start + 3,
        skribisto_model::comment_anchor::block_of(&starts, start),
    );
    let mut note = note_on(1, &text, "key", false);
    note.range_start = anchor.start as u64;
    note.range_length = anchor.length as u64;
    note.quote_prefix = anchor.prefix;
    note.quote_exact = anchor.exact;
    note.quote_exact_truncated = anchor.exact_truncated;
    note.quote_suffix = anchor.suffix;
    note.block_ordinal_hint = anchor.block_ordinal as u64;
    let (mut mine, mut other) = pair_of(with_comment(&text, note));
    set_text(&mut mine, 3, &format!("Morning.\n\n{text}"));
    set_text(&mut other, 3, &format!("{words}\n\nThe very end.\n"));
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged_text = format!("Morning.\n\n{words}\n\nThe very end.\n");
    let (merged_plain, _) = skrib_format::convert::djot_plain_text(&merged_text).unwrap();
    let expected = merged_plain[..merged_plain.find("key").unwrap()]
        .chars()
        .count()
        + start;
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(
            text_of(&merged.bundle, 3).as_deref(),
            Some(merged_text.as_str())
        );
        let comments = comments_on(&merged.bundle, 3);
        assert_eq!(comments.len(), 1);
        assert!(!comments[0].orphaned, "{comments:?}");
        assert_eq!(comments[0].range_start, expected as u64, "{comments:?}");
    }
}

/// The same, where the stale place happens to spell the quote: mine put nine
/// characters in front of "The key. The key.", so its row's place, never moved, now
/// lies on the first "key". The words around the quote are not the ones the comment
/// was made between, and mine's row is the base's while mine's text before it
/// changed: the comment is followed from the other's text, whichever side is mine.
#[test]
fn a_stale_place_that_spells_the_quote_is_not_followed() {
    let text = "The key. The key.\n\nThe end.\n";
    let (mut mine, mut other) = pair_of(with_comment(text, note_on_last(1, text, "key")));
    set_text(&mut mine, 3, "Morning. The key. The key.\n\nThe end.\n");
    set_text(&mut other, 3, "The key. The key.\n\nThe very end.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged_text = "Morning. The key. The key.\n\nThe very end.\n";
    let expected = note_on_last(1, merged_text, "key");
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(text_of(&merged.bundle, 3).as_deref(), Some(merged_text));
        let comments = comments_on(&merged.bundle, 3);
        assert_eq!(comments.len(), 1);
        assert!(!comments[0].orphaned, "{comments:?}");
        assert_eq!(
            comments[0].range_start, expected.range_start,
            "{comments:?}"
        );
    }
}

/// Mine's row is the common one and its text changed before the comment, but by an
/// edit of the same length, so the row is still in step with it: it is passed over
/// as stale all the same, and the comment, followed from the other's text, lands on
/// the same word, whichever side is mine.
#[test]
fn a_row_in_step_after_an_edit_of_the_same_length_lands_where_it_was() {
    let text = "The cat sat. The key.\n\nThe end.\n";
    let (mut mine, mut other) = pair_of(with_comment(text, note_on_last(1, text, "key")));
    set_text(&mut mine, 3, "The dog sat. The key.\n\nThe end.\n");
    set_text(&mut other, 3, "The cat sat. The key.\n\nThe very end.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged_text = "The dog sat. The key.\n\nThe very end.\n";
    let expected = note_on_last(1, merged_text, "key");
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(text_of(&merged.bundle, 3).as_deref(), Some(merged_text));
        let comments = comments_on(&merged.bundle, 3);
        assert_eq!(comments.len(), 1);
        assert!(!comments[0].orphaned, "{comments:?}");
        assert_eq!(
            (comments[0].range_start, comments[0].range_length),
            (expected.range_start, expected.range_length),
            "{comments:?}"
        );
    }
}

/// A day both files hold with the same totals, which the copy counted again
/// by a new counting rule, measured from a baseline: the copy's row is taken
/// whole, rule and baseline with it, never the project's totals under the
/// copy's rule or the reverse.
#[test]
fn a_day_counted_again_by_a_new_rule_on_one_side_is_that_side_s() {
    let day = |rule: i64, baseline: Option<i64>| skrib_format::ProgressSnapshotFile {
        file_id: 70,
        created_at: T0.into(),
        updated_at: T0.into(),
        day: "2026-08-03".into(),
        total_word_count: 1200,
        total_char_count: Some(6400),
        book_item_ids: Vec::new(),
        book_word_counts: Vec::new(),
        counting_rule: rule,
        baseline_word_count: baseline,
        baseline_book_word_counts: Vec::new(),
        joined: Vec::new(),
    };
    let mut base = project();
    base.progress_snapshots.push(day(0, None));
    let (mut mine, mut other) = pair_of(base);
    set_text(&mut mine, 5, "Years later, mine.\n");
    other.progress_snapshots = vec![day(2, Some(1150))];
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        let row = merged
            .bundle
            .progress_snapshots
            .iter()
            .find(|r| r.day == "2026-08-03")
            .expect("the day is kept");
        assert_eq!(
            (row.counting_rule, row.baseline_word_count),
            (2, Some(1150)),
            "{row:?}"
        );
    }
}

/// The copy holds a day twice, as two copies brought together before can: 1300 written
/// first and 1250 written after it. The window reads the day from the row written last,
/// and so does the merge: the copy counted the day again, at 1250, and that is the row
/// kept, whichever order the copy lists the two in.
#[test]
fn a_day_held_twice_is_said_by_its_row_written_last() {
    let day = |total: i64, written: &str| skrib_format::ProgressSnapshotFile {
        file_id: 70,
        created_at: written.into(),
        updated_at: written.into(),
        day: "2026-08-03".into(),
        total_word_count: total,
        total_char_count: None,
        book_item_ids: Vec::new(),
        book_word_counts: Vec::new(),
        counting_rule: 2,
        baseline_word_count: Some(1000),
        baseline_book_word_counts: Vec::new(),
        joined: Vec::new(),
    };
    for twice in [
        vec![day(1300, TA), day(1250, TB)],
        vec![day(1250, TB), day(1300, TA)],
    ] {
        let mut base = project();
        base.progress_snapshots.push(day(1200, T0));
        let (mut mine, mut other) = pair_of(base);
        set_text(&mut mine, 5, "Years later, mine.\n");
        other.progress_snapshots = twice;
        let (mine, other) = (saved(mine, T1), saved(other, T2));
        for (a, b) in [(&mine, &other), (&other, &mine)] {
            let merged = run(a, b, &[]);
            let rows: Vec<i64> = merged
                .bundle
                .progress_snapshots
                .iter()
                .filter(|r| r.day == "2026-08-03")
                .map(|r| r.total_word_count)
                .collect();
            assert_eq!(rows, vec![1250]);
        }
    }
}

/// The copy holds a day twice, both rows written at the same instant with the same
/// total, from different baselines. Every reader of the history takes the one from the
/// larger baseline (`skribisto_model::counting::written_order`), and so does the merge,
/// whichever order the copy lists the two in.
#[test]
fn a_day_held_twice_at_one_instant_is_said_by_the_row_every_reader_takes() {
    let day = |baseline: i64| skrib_format::ProgressSnapshotFile {
        file_id: 70,
        created_at: TB.into(),
        updated_at: TB.into(),
        day: "2026-08-03".into(),
        total_word_count: 1000,
        total_char_count: None,
        book_item_ids: Vec::new(),
        book_word_counts: Vec::new(),
        counting_rule: 2,
        baseline_word_count: Some(baseline),
        baseline_book_word_counts: Vec::new(),
        joined: Vec::new(),
    };
    for twice in [vec![day(0), day(900)], vec![day(900), day(0)]] {
        let mut base = project();
        base.progress_snapshots.push(day(500));
        let (mut mine, mut other) = pair_of(base);
        set_text(&mut mine, 5, "Years later, mine.\n");
        other.progress_snapshots = twice;
        let (mine, other) = (saved(mine, T1), saved(other, T2));
        for (a, b) in [(&mine, &other), (&other, &mine)] {
            let merged = run(a, b, &[]);
            let rows: Vec<Option<i64>> = merged
                .bundle
                .progress_snapshots
                .iter()
                .filter(|r| r.day == "2026-08-03")
                .map(|r| r.baseline_word_count)
                .collect();
            assert_eq!(rows, vec![Some(900)]);
        }
    }
}

// ── Days both files counted ─────────────────────────────────────────────────

/// A progress row of `day` written at `at`: the totals and two Books (items 1 and 5),
/// each `(count, baseline)`; a Book given `None` is not on the row.
fn counted(
    day: &str,
    at: &str,
    total: (i64, i64),
    books: [Option<(i64, i64)>; 2],
) -> skrib_format::ProgressSnapshotFile {
    let on: Vec<(u64, (i64, i64))> = [1u64, 5]
        .into_iter()
        .zip(books)
        .filter_map(|(id, b)| Some((id, b?)))
        .collect();
    skrib_format::ProgressSnapshotFile {
        file_id: 70,
        created_at: at.into(),
        updated_at: at.into(),
        day: day.into(),
        total_word_count: total.0,
        total_char_count: None,
        book_item_ids: on.iter().map(|(id, _)| *id).collect(),
        book_word_counts: on.iter().map(|(_, (c, _))| *c).collect(),
        counting_rule: 2,
        baseline_word_count: Some(total.1),
        baseline_book_word_counts: on.iter().map(|(_, (_, b))| *b).collect(),
        joined: Vec::new(),
    }
}

/// What the merged history shows on `day`: for the totals, and for each Book of the
/// day's row in the row's order.
fn shown_on(merged: &Merged, day: &str) -> (i64, Vec<i64>) {
    let days = days_of(&merged.bundle.progress_snapshots);
    let books: Vec<u64> = days
        .get(day)
        .map(|r| r.book_item_ids.clone())
        .unwrap_or_default();
    (
        shown(&days, day, Series::Total),
        books
            .into_iter()
            .map(|b| shown(&days, day, Series::Book(b)))
            .collect(),
    )
}

/// Three days both files counted after they parted, two Books, one of which the copy
/// left as it was on the last of them: each day shows the words written on it on both
/// sides, for the totals and for each Book, and keeps this project's counts. A day
/// counted before they parted shows its words once. Either file taken as this project
/// gives the same figures, and nothing is said of a count left out.
#[test]
fn a_day_both_files_counted_shows_the_words_both_wrote_on_it() {
    let mut base = project();
    base.progress_snapshots.push(counted(
        "2026-08-01",
        TA,
        (100, 90),
        [Some((60, 55)), Some((40, 35))],
    ));
    let (mut mine, mut other) = pair_of(base);
    set_text(&mut mine, 5, "Years later, mine.\n");
    set_text(&mut other, 4, "She did not sleep, the copy.\n");
    mine.progress_snapshots.extend([
        counted(
            "2026-08-02",
            T1,
            (110, 100),
            [Some((65, 60)), Some((45, 40))],
        ),
        counted(
            "2026-08-03",
            T1,
            (120, 110),
            [Some((70, 65)), Some((50, 45))],
        ),
        counted(
            "2026-08-04",
            T1,
            (125, 120),
            [Some((75, 70)), Some((50, 50))],
        ),
    ]);
    other.progress_snapshots.extend([
        counted(
            "2026-08-02",
            T2,
            (104, 100),
            [Some((62, 60)), Some((42, 40))],
        ),
        counted(
            "2026-08-03",
            T2,
            (110, 104),
            [Some((64, 62)), Some((46, 42))],
        ),
        counted(
            "2026-08-04",
            T2,
            (117, 110),
            [Some((71, 64)), Some((46, 46))],
        ),
    ]);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(shown_on(&merged, "2026-08-01"), (10, vec![5, 5]));
        assert_eq!(shown_on(&merged, "2026-08-02"), (14, vec![7, 7]));
        assert_eq!(shown_on(&merged, "2026-08-03"), (16, vec![7, 9]));
        assert_eq!(shown_on(&merged, "2026-08-04"), (12, vec![12, 0]));
        let last = days_of(&merged.bundle.progress_snapshots)["2026-08-04"].clone();
        let kept = days_of(&a.progress_snapshots)["2026-08-04"].clone();
        assert_eq!(
            last.total_word_count, kept.total_word_count,
            "its count is kept"
        );
        assert_eq!(last.book_word_counts, kept.book_word_counts);
        assert!(
            !merged
                .plan
                .notices
                .iter()
                .any(|n| matches!(n, Notice::DayKeptMine { .. })),
            "nothing is left out to be said"
        );
    }
}

/// A Book only the copy's row of a shared day holds is put on the kept row with the
/// copy's count and its words of the day; one neither changed shows nothing.
#[test]
fn a_book_only_the_copys_row_holds_is_counted_on_the_shared_day() {
    let mut base = project();
    base.progress_snapshots.push(counted(
        "2026-08-01",
        TA,
        (100, 100),
        [Some((60, 60)), None],
    ));
    let (mut mine, mut other) = pair_of(base);
    set_text(&mut mine, 5, "Years later, mine.\n");
    set_text(&mut other, 4, "She did not sleep, the copy.\n");
    mine.progress_snapshots.push(counted(
        "2026-08-02",
        T1,
        (103, 100),
        [Some((63, 60)), None],
    ));
    other.progress_snapshots.push(counted(
        "2026-08-02",
        T2,
        (106, 100),
        [Some((60, 60)), Some((46, 40))],
    ));
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert_eq!(shown_on(&merged, "2026-08-02"), (9, vec![3, 6]));
}

/// The two parted in the middle of a day the common state had already counted: the
/// words of that day written before they parted are counted once, and each side's
/// words after it once.
#[test]
fn the_words_of_a_day_written_before_parting_are_counted_once() {
    let mut base = project();
    base.progress_snapshots.push(counted(
        "2026-08-02",
        TA,
        (103, 100),
        [Some((63, 60)), None],
    ));
    let (mut mine, mut other) = pair_of(base);
    set_text(&mut mine, 5, "Years later, mine.\n");
    set_text(&mut other, 4, "She did not sleep, the copy.\n");
    mine.progress_snapshots = vec![counted(
        "2026-08-02",
        T1,
        (108, 100),
        [Some((68, 60)), None],
    )];
    other.progress_snapshots = vec![counted(
        "2026-08-02",
        T2,
        (110, 100),
        [Some((70, 60)), None],
    )];
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(
            shown_on(&merged, "2026-08-02"),
            (3 + 5 + 7, vec![3 + 5 + 7])
        );
    }
}
