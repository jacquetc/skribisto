// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Histories in which a merge by rows alone would leave something pointing
//! at nothing, or take away something one of the two files still used.

use super::tests::{T0, it, item, pair, project, run, saved, set_text, text_of, uid};
use super::*;
use crate::plan::{BaseKind, Choice, ConflictKind, Notice, RowClass};
use skrib_format::{
    AssetFile, BinderStatusFile, CarriedFile, FootnoteFile, TrashInfoFile, WorkBundle,
};

const T1: &str = "2026-08-04T09:00:00+00:00";
const T2: &str = "2026-08-05T09:00:00+00:00";

fn text_key(n: u128) -> String {
    format!("text/{}/SceneText", uid(n).hyphenated())
}

fn item_key(n: u128) -> String {
    format!("item/{}", uid(n).hyphenated())
}

/// A project and a copy that start from `base`.
fn pair_of(base: WorkBundle) -> (WorkBundle, WorkBundle) {
    let mut mine = saved(base, T0);
    let mut other = mine.clone();
    mine.lineage.mark_copied_out("the laptop", T0);
    let as_written = other.clone();
    other.lineage.share(&as_written, "the laptop", T0);
    (mine, other)
}

/// Two files of one project with nothing on record in common.
fn strangers(mut mine: WorkBundle, mut other: WorkBundle) -> (WorkBundle, WorkBundle) {
    for b in [&mut mine, &mut other] {
        b.lineage = Default::default();
        b.history = Default::default();
    }
    (mine, other)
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

fn has(b: &WorkBundle, n: u128) -> bool {
    b.binders
        .iter()
        .flat_map(|bb| &bb.items)
        .any(|i| i.item.uid == uid(n))
}

fn live(b: &WorkBundle, n: u128) -> bool {
    b.binders
        .iter()
        .flat_map(|bb| &bb.items)
        .find(|i| i.item.uid == uid(n))
        .is_some_and(|i| i.item.activated)
}

fn remove(b: &mut WorkBundle, n: u128) {
    let id = it(b, n).item.file_id;
    b.trash_infos
        .retain(|ti| ti.trashed_binder_item != Some(id));
    for bb in &mut b.binders {
        bb.items.retain(|i| i.item.uid != uid(n));
    }
}

/// Put the item `root` in the trash with the rows `under` it.
fn trash(b: &mut WorkBundle, root: u128, under: &[u128]) {
    let id = it(b, root).item.file_id;
    for n in std::iter::once(&root).chain(under) {
        it(b, *n).item.activated = false;
    }
    b.trash_infos.push(TrashInfoFile {
        file_id: 90 + id,
        created_at: T1.into(),
        updated_at: T1.into(),
        trashed_at: T1.into(),
        origin_binder_id: 1,
        trashed_binder: None,
        trashed_binder_item: Some(id),
    });
}

fn conflict_of<'a>(merged: &'a Merged, key: &str) -> Option<&'a crate::plan::Conflict> {
    merged
        .plan
        .conflicts()
        .map(|(_, c)| c)
        .find(|c| c.key == key)
}

fn class_of(merged: &Merged, key: &str) -> Option<RowClass> {
    merged
        .plan
        .rows
        .iter()
        .find(|r| r.key == key)
        .map(|r| r.class)
}

/// No item out of the trash stands under one that is in it, and every item
/// in the trash is under an entry.
fn trash_is_whole(b: &WorkBundle) {
    let roots: Vec<u64> = b
        .trash_infos
        .iter()
        .filter_map(|ti| ti.trashed_binder_item)
        .collect();
    for bb in &b.binders {
        let mut open: Vec<(i64, bool, bool)> = Vec::new();
        for i in &bb.items {
            while open.last().is_some_and(|o| o.0 >= i.item.indent) {
                open.pop();
            }
            let above = open.last().copied();
            let covered = roots.contains(&i.item.file_id) || above.is_some_and(|a| a.2);
            assert!(
                i.item.activated || covered,
                "{} is in the trash under no entry",
                i.item.title
            );
            assert!(
                !(i.item.activated && above.is_some_and(|a| !a.1)),
                "{} is out of the trash under a row that is in it",
                i.item.title
            );
            open.push((i.item.indent, i.item.activated, covered));
        }
    }
}

// ── Footnotes go by the text that was kept ───────────────────────────────────

fn with_a_footnote() -> (WorkBundle, WorkBundle) {
    let mut base = project();
    set_text(
        &mut base,
        3,
        "The key was under the third stone.[^fn1]\n\nSecond paragraph.\n",
    );
    add_footnote(&mut base, 3, footnote(1, "fn1", "A note."));
    pair_of(base)
}

#[test]
fn a_footnote_one_side_removed_stays_when_the_text_kept_cites_it() {
    let (mut mine, mut other) = with_a_footnote();
    set_text(
        &mut mine,
        3,
        "The key was under the third stone.\n\nSecond paragraph, mine.\n",
    );
    it(&mut mine, 3).footnotes.clear();
    set_text(
        &mut other,
        3,
        "The key was under the third stone.[^fn1]\n\nSecond paragraph, theirs.\n",
    );
    let (mine, other) = (saved(mine, T1), saved(other, T2));

    // The copy's text is kept: it cites the note, and the note is there.
    let theirs = run(&mine, &other, &[(&text_key(3), Choice::Other)]);
    assert!(text_of(&theirs.bundle, 3).unwrap().contains("[^fn1]"));
    let notes = footnotes_of(&theirs.bundle, 3);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].body, "A note.");

    // The project's text is kept: no reference, and no note left behind it.
    let ours = run(&mine, &other, &[(&text_key(3), Choice::Mine)]);
    assert!(!text_of(&ours.bundle, 3).unwrap().contains("[^fn1]"));
    assert!(footnotes_of(&ours.bundle, 3).is_empty());

    // Both: the copy's paragraphs come with the reference, and so the note.
    let both = run(&mine, &other, &[(&text_key(3), Choice::Both)]);
    let cited = text_of(&both.bundle, 3).unwrap().contains("[^fn1]");
    assert_eq!(cited, !footnotes_of(&both.bundle, 3).is_empty());
}

/// Each side adds a footnote under the label the application gives next.
/// `apart`: the copy's is in a paragraph of its own, so the texts merge;
/// otherwise both are in the one paragraph, and the writer is asked.
fn each_adds_a_footnote(apart: bool) -> (WorkBundle, WorkBundle) {
    let (mut mine, mut other) = pair();
    set_text(&mut mine, 3, "The key was under the third stone.[^fn1]\n");
    add_footnote(&mut mine, 3, footnote(1, "fn1", "Mine."));
    let theirs = if apart {
        "The key was under the third stone.\n\nA new paragraph.[^fn1]\n"
    } else {
        "The key was under the third stone, they said.[^fn1]\n"
    };
    set_text(&mut other, 3, theirs);
    add_footnote(&mut other, 3, footnote(2, "fn1", "Theirs."));
    (saved(mine, T1), saved(other, T2))
}

#[test]
fn two_footnotes_under_one_label_are_told_apart_before_the_texts_are_merged() {
    for apart in [true, false] {
        let (mine, other) = each_adds_a_footnote(apart);
        let asked = run(&mine, &other, &[]);
        assert_eq!(asked.plan.unanswered().is_empty(), apart);
        for answer in [
            None,
            Some(Choice::Both),
            Some(Choice::Mine),
            Some(Choice::Other),
        ] {
            let answers: Vec<(String, Choice)> =
                answer.map(|a| (text_key(3), a)).into_iter().collect();
            let answers: Vec<(&str, Choice)> =
                answers.iter().map(|(k, a)| (k.as_str(), *a)).collect();
            let merged = run(&mine, &other, &answers);
            let text = text_of(&merged.bundle, 3).unwrap();
            let notes = footnotes_of(&merged.bundle, 3);
            // One note a label, and a note for every reference.
            let mut labels: Vec<&str> = notes.iter().map(|f| f.label.as_str()).collect();
            labels.sort();
            let before = labels.len();
            labels.dedup();
            assert_eq!(labels.len(), before, "{answer:?}: {notes:?}");
            for label in ["fn1", "fn2"] {
                assert_eq!(
                    text.contains(&format!("[^{label}]")),
                    labels.contains(&label),
                    "{answer:?}: {text:?} {labels:?}"
                );
            }
            assert!(
                merged
                    .plan
                    .notices
                    .iter()
                    .any(|n| matches!(n, Notice::FootnoteRelabelled { .. }))
            );
            let detached: Vec<&str> = merged
                .bundle
                .orphan_footnotes
                .iter()
                .map(|f| f.body.as_str())
                .collect();
            let body_of = |label: &str| {
                notes
                    .iter()
                    .find(|f| f.label == label)
                    .map(|f| f.body.as_str())
            };
            if apart || answer == Some(Choice::Both) {
                // Both texts are in the project, each with its own note.
                assert_eq!(body_of("fn1"), Some("Mine."), "{answer:?}");
                assert_eq!(body_of("fn2"), Some("Theirs."), "{answer:?}");
                assert!(detached.is_empty());
            } else if answer == Some(Choice::Mine) {
                // The note of the text that was not kept is kept, detached.
                assert_eq!(body_of("fn1"), Some("Mine."));
                assert_eq!(detached, ["Theirs."]);
            } else if answer == Some(Choice::Other) {
                assert_eq!(body_of("fn2"), Some("Theirs."));
                assert_eq!(detached, ["Mine."]);
            }
        }
    }
}

// ── A row one side removed and the other still uses ─────────────────────────

#[test]
fn an_item_taken_out_of_the_trash_is_not_deleted_by_a_trash_emptied_elsewhere() {
    let mut base = project();
    trash(&mut base, 4, &[]);
    let (mut mine, mut other) = pair_of(base);
    it(&mut mine, 4).item.activated = true;
    mine.trash_infos.clear();
    remove(&mut other, 4);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        let asked = conflict_of(&merged, &format!("{}/removed", item_key(4))).expect("asked");
        assert_eq!(asked.kind, ConflictKind::RemovedVsChanged);
        assert!(has(&merged.bundle, 4) && live(&merged.bundle, 4));
        trash_is_whole(&merged.bundle);
    }
    // Both wanted it gone: in the trash here, deleted there.
    let (mut mine, mut other) = pair();
    trash(&mut mine, 4, &[]);
    remove(&mut other, 4);
    let merged = run(&saved(mine, T1), &saved(other, T2), &[]);
    assert_eq!(merged.plan.count(RowClass::Conflict), 0);
    assert!(!has(&merged.bundle, 4));
    assert!(merged.bundle.trash_infos.is_empty());
}

#[test]
fn an_item_moved_on_one_side_is_not_deleted_by_the_other_without_a_question() {
    let (mut mine, mut other) = pair();
    let mut moved = mine.binders[0].items.remove(3);
    moved.item.indent = 0;
    mine.binders[0].items.push(moved);
    remove(&mut other, 4);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert!(conflict_of(&merged, &format!("{}/removed", item_key(4))).is_some());
    assert!(has(&merged.bundle, 4));
    let gone = run(
        &mine,
        &other,
        &[(&format!("{}/removed", item_key(4)), Choice::Other)],
    );
    assert!(!has(&gone.bundle, 4));
}

fn second_status() -> BinderStatusFile {
    BinderStatusFile {
        file_id: 2,
        uid: uid(701),
        created_at: T0.into(),
        updated_at: T0.into(),
        name: "Done".into(),
        category: common::entities::StatusCategory::Planned,
        details: String::new(),
    }
}

#[test]
fn a_status_removed_on_one_side_and_newly_worn_on_the_other_is_asked_and_kept() {
    let (mut mine, mut other) = pair();
    mine.statuses.clear();
    let mut new = item(6, "New scene", 0, Some("New.\n"));
    new.item.uid = uid(60);
    new.item.status_id = Some(1);
    other.binders[0].items.push(new);
    it(&mut other, 2).item.status_id = Some(1);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(merged.bundle.statuses.len(), 1);
        let status = merged.bundle.statuses[0].file_id;
        for n in [2, 60] {
            let mut bundle = merged.bundle.clone();
            assert_eq!(it(&mut bundle, n).item.status_id, Some(status));
        }
        assert!(
            merged
                .plan
                .conflicts()
                .any(|(_, c)| c.kind == ConflictKind::RemovedVsChanged && c.what == "To do")
        );
    }
    // Removed all the same: the items lose it, and the writer is told which.
    let asked = run(&mine, &other, &[]);
    let key = asked
        .plan
        .conflicts()
        .find(|(_, c)| c.what == "To do")
        .unwrap()
        .1
        .key
        .clone();
    let gone = run(&mine, &other, &[(&key, Choice::Mine)]);
    assert!(gone.bundle.statuses.is_empty());
    let told: Vec<&Notice> = gone
        .plan
        .notices
        .iter()
        .filter(|n| matches!(n, Notice::ReferenceDropped { .. }))
        .collect();
    assert_eq!(told.len(), 2, "{:?}", gone.plan.notices);
}

fn picture(hash: &str) -> AssetFile {
    AssetFile {
        file_id: 1,
        created_at: T0.into(),
        updated_at: T0.into(),
        content_hash: hash.into(),
        file_name: "map.png".into(),
        mime_type: "image/png".into(),
        width: 10,
        height: 10,
        byte_size: 3,
        alt: String::new(),
        path: format!("assets/{hash}.png"),
    }
}

#[test]
fn a_picture_removed_on_one_side_stays_when_a_merged_text_shows_it() {
    let hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let mut base = project();
    base.assets.push(picture(hash));
    base.asset_blobs
        .insert(hash.into(), skrib_format::Blob::Bytes(vec![1, 2, 3]));
    set_text(
        &mut base,
        2,
        &format!("The train was late.\n\n![map](assets/{hash}.png)\n"),
    );
    let (mut mine, mut other) = pair_of(base);
    // The project takes the picture out of its one scene, and so out of the
    // project. The copy puts it in another scene too.
    set_text(&mut mine, 2, "The train was late.\n");
    mine.assets.clear();
    mine.asset_blobs.clear();
    set_text(
        &mut other,
        3,
        &format!("The key was under the third stone.\n\n![map](assets/{hash}.png)\n"),
    );
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        // Whatever is answered about the row: the text shows the picture.
        for answer in [Choice::Mine, Choice::Other] {
            let asked = run(a, b, &[]);
            let answers: Vec<(String, Choice)> = asked
                .plan
                .conflicts()
                .map(|(_, c)| (c.key.clone(), answer))
                .collect();
            let answers: Vec<(&str, Choice)> =
                answers.iter().map(|(k, c)| (k.as_str(), *c)).collect();
            let merged = run(a, b, &answers);
            assert!(text_of(&merged.bundle, 3).unwrap().contains(hash));
            assert_eq!(merged.bundle.assets.len(), 1);
            assert!(merged.bundle.asset_blobs.contains_key(hash));
        }
    }
    // Nothing shows it any more: it goes.
    let (mut mine, other) = pair_of({
        let mut base = project();
        base.assets.push(picture(hash));
        base.asset_blobs
            .insert(hash.into(), skrib_format::Blob::Bytes(vec![1, 2, 3]));
        base
    });
    mine.assets.clear();
    mine.asset_blobs.clear();
    let merged = run(&saved(mine, T1), &other, &[]);
    assert!(merged.bundle.assets.is_empty() && merged.bundle.asset_blobs.is_empty());
}

// ── With nothing in common, nothing is removed ──────────────────────────────

#[test]
fn a_carried_file_only_one_of_the_two_has_is_kept_until_the_writer_says() {
    // No common state: only the copy has the file.
    let (mut mine, mut other) = strangers(saved(project(), T0), saved(project(), T0));
    mine.carried.clear();
    other.carried.insert(
        "pro/timeline.ron".into(),
        CarriedFile::new(b"theirs".to_vec()),
    );
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(merged.plan.base, BaseKind::None);
        assert!(merged.bundle.carried.contains_key("pro/timeline.ron"));
        assert!(merged.bundle.carried.contains_key("pro/plan.ron"));
    }
    // A common state: the project removed the file, the copy changed it.
    let (mut mine, mut other) = pair();
    mine.carried.clear();
    other.carried.insert(
        "pro/plan.ron".into(),
        CarriedFile::new(b"(steps: [1])".to_vec()),
    );
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        let asked = conflict_of(&merged, "file/pro/plan.ron").expect("asked");
        assert_eq!(asked.kind, ConflictKind::Bytes);
        assert_eq!(
            merged.bundle.carried["pro/plan.ron"].bytes,
            b"(steps: [1])".to_vec()
        );
    }
    let removed = run(&mine, &other, &[("file/pro/plan.ron", Choice::Mine)]);
    assert!(removed.bundle.carried.is_empty());
}

#[test]
fn with_nothing_in_common_every_row_of_either_file_is_in_the_merged_project() {
    let (mut mine, mut other) = pair();
    // Each side removes things and adds things; then the record is lost.
    remove(&mut mine, 4);
    mine.tags.clear();
    it(&mut mine, 2).item.status_id = None;
    it(&mut other, 2).item.status_id = Some(1);
    remove(&mut other, 5);
    other.statuses.push(second_status());
    it(&mut other, 3).item.sub_title = "A subtitle".into();
    add_footnote(&mut other, 3, footnote(1, "fn1", "A note."));
    set_text(&mut other, 3, "The key was under the third stone.[^fn1]\n");
    let (mine, other) = strangers(saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let asked = run(a, b, &[]);
        assert_eq!(asked.plan.base, BaseKind::None);
        // The defaults, and both for every text.
        let answers: Vec<(String, Choice)> = asked
            .plan
            .unanswered()
            .iter()
            .map(|c| (c.key.clone(), Choice::Both))
            .collect();
        let answers: Vec<(&str, Choice)> = answers.iter().map(|(k, c)| (k.as_str(), *c)).collect();
        let merged = run(a, b, &answers);
        for n in [1, 2, 3, 4, 5] {
            assert!(has(&merged.bundle, n), "item {n}");
        }
        assert_eq!(merged.bundle.tags.len(), 1);
        assert_eq!(merged.bundle.statuses.len(), 2);
        assert_eq!(footnotes_of(&merged.bundle, 3).len(), 1);
        let mut bundle = merged.bundle.clone();
        assert!(
            it(&mut bundle, 2).item.status_id.is_some(),
            "a status only one has"
        );
        assert_eq!(it(&mut bundle, 3).item.sub_title, "A subtitle");
    }
}

// ── The order of a list the writer sets ─────────────────────────────────────

#[test]
fn an_order_only_one_side_changed_is_that_side_s() {
    let mut base = project();
    base.statuses.push(second_status());
    let mut notes = base.binders[0].clone();
    notes.binder.file_id = 2;
    notes.binder.uid = uid(901);
    notes.binder.name = "Notes".into();
    notes.items = vec![item(7, "A note", 0, Some("Noted.\n"))];
    base.binders.push(notes);
    base.manifest.binder_order = vec![1, 2];
    let (mine, mut other) = pair_of(base);
    other.statuses.reverse();
    other.binders.reverse();
    other.manifest.binder_order = vec![2, 1];
    let other = saved(other, T2);
    let names = |b: &WorkBundle| -> (Vec<String>, Vec<String>) {
        (
            b.statuses.iter().map(|s| s.name.clone()).collect(),
            b.binders.iter().map(|bb| bb.binder.name.clone()).collect(),
        )
    };
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(
            merged.plan.count(RowClass::Conflict),
            0,
            "{:?}",
            merged.plan.rows
        );
        assert_eq!(names(&merged.bundle), names(&other));
        assert!(class_of(&merged, "status/order").is_some());
        assert!(class_of(&merged, "binder/order").is_some());
    }
    // Two different orders: asked, the project's until answered.
    let mut base = project();
    base.statuses.push(second_status());
    base.statuses.push(BinderStatusFile {
        file_id: 3,
        uid: uid(702),
        name: "Revised".into(),
        ..second_status()
    });
    let (mut mine, mut other) = pair_of(base);
    mine.statuses.swap(0, 1);
    other.statuses.swap(1, 2);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let asked = run(&mine, &other, &[]);
    assert!(conflict_of(&asked, "status/order").is_some());
    assert_eq!(names(&asked.bundle).0, names(&mine).0);
    let theirs = run(&mine, &other, &[("status/order", Choice::Other)]);
    assert_eq!(names(&theirs.bundle).0, names(&other).0);
}

// ── Nothing stays out of the trash inside what is in it ─────────────────────

#[test]
fn a_folder_goes_to_the_trash_with_what_the_other_side_put_in_it_only_when_asked() {
    let (mut mine, mut other) = pair();
    trash(&mut mine, 1, &[2, 3, 4]);
    let mut new = item(6, "The inn", 1, Some("Smoke.\n"));
    new.item.uid = uid(60);
    other.binders[0].items.insert(4, new);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let key = format!("{}/trashed", item_key(1));
    for (a, b, to_trash) in [
        (&mine, &other, Choice::Mine),
        (&other, &mine, Choice::Other),
    ] {
        // Until the writer says: out of the trash, the new scene with it.
        let asked = run(a, b, &[]);
        assert_eq!(
            conflict_of(&asked, &key).expect("asked").kind,
            ConflictKind::TrashedVsEdited
        );
        assert!(live(&asked.bundle, 1) && live(&asked.bundle, 60));
        trash_is_whole(&asked.bundle);
        // To the trash: the new scene goes with the folder, and it is said.
        let trashed = run(a, b, &[(&key, to_trash)]);
        assert!(!live(&trashed.bundle, 1) && !live(&trashed.bundle, 60));
        assert!(trashed.plan.notices.contains(&Notice::TrashedWith {
            item: "The inn".into()
        }));
        trash_is_whole(&trashed.bundle);
    }
}

#[test]
fn a_folder_is_not_trashed_over_a_scene_the_other_side_rewrote_without_a_question() {
    let (mut mine, mut other) = pair();
    // The copy removes one scene of the folder and trashes the folder with
    // the rest. The project rewrote the scene the copy removed.
    remove(&mut other, 3);
    trash(&mut other, 1, &[2, 4]);
    set_text(&mut mine, 3, "The key was gone.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let asked = run(a, b, &[]);
        assert!(conflict_of(&asked, &format!("{}/removed", item_key(3))).is_some());
        assert!(conflict_of(&asked, &format!("{}/trashed", item_key(1))).is_some());
        assert!(live(&asked.bundle, 3) && live(&asked.bundle, 1));
        trash_is_whole(&asked.bundle);
        // The questions are the same whatever is answered: an answer never
        // raises one the writer was not shown.
        let keys = |m: &Merged| -> Vec<String> {
            let mut keys: Vec<String> = m.plan.conflicts().map(|(_, c)| c.key.clone()).collect();
            keys.sort();
            keys
        };
        for answer in [Choice::Mine, Choice::Other] {
            let answers: Vec<(String, Choice)> =
                keys(&asked).into_iter().map(|k| (k, answer)).collect();
            let answers: Vec<(&str, Choice)> =
                answers.iter().map(|(k, c)| (k.as_str(), *c)).collect();
            let answered = run(a, b, &answers);
            assert_eq!(keys(&answered), keys(&asked));
            assert_eq!(answered.plan.fingerprint, asked.plan.fingerprint);
            trash_is_whole(&answered.bundle);
        }
    }
}

// ── What is written is this build's ─────────────────────────────────────────

#[test]
fn a_merged_file_is_stamped_with_the_format_of_the_build_that_wrote_it() {
    let (mut mine, mut other) = pair();
    set_text(&mut mine, 3, "The key was gone.\n");
    set_text(&mut other, 4, "She slept.\n");
    // A copy last written in an earlier format, and one that claims a later.
    for claimed in [
        skrib_format::FORMAT_VERSION - 1,
        skrib_format::FORMAT_VERSION + 3,
    ] {
        other.manifest.format_version = claimed;
        other.manifest.format_min_read_version = Some(claimed);
        let (a, b) = (saved(mine.clone(), T1), saved(other.clone(), T2));
        for (x, y) in [(&a, &b), (&b, &a)] {
            let merged = run(x, y, &[]);
            assert_eq!(
                merged.bundle.manifest.format_version,
                skrib_format::FORMAT_VERSION
            );
            assert_eq!(merged.bundle.manifest.format_min_read_version, None);
        }
    }
}

// ── Two files that name nothing alike ───────────────────────────────────────

#[test]
fn two_files_given_their_uids_on_two_computers_are_paired_by_binder_and_title() {
    let (mine, mut other) = strangers(saved(project(), T0), saved(project(), T0));
    // The other computer gave every row a uid of its own.
    other.binders[0].binder.uid = uid(9900);
    for (n, i) in other.binders[0].items.iter_mut().enumerate() {
        i.item.uid = uid(9000 + n as u128);
        for r in &mut i.item.prose_refs {
            r.uid = uid(9500 + n as u128);
        }
    }
    other.tags[0].uid = uid(9901);
    other.statuses[0].uid = uid(9902);
    // And one scene was rewritten there, one added.
    other.binders[0].items[2]
        .prose
        .values_mut()
        .for_each(|t| *t = "The key was gone.\n".into());
    let mut new = item(6, "The inn", 0, Some("Smoke.\n"));
    new.item.uid = uid(9060);
    other.binders[0].items.push(new);
    let other = saved(other, T2);

    let asked = run(&mine, &other, &[]);
    assert!(
        asked
            .plan
            .notices
            .iter()
            .any(|n| matches!(n, Notice::PairedByTitle { .. }))
    );
    // Nothing twice: the five items, and the one the copy added.
    assert_eq!(asked.bundle.binders.len(), 1);
    assert_eq!(asked.bundle.binders[0].items.len(), 6);
    assert_eq!(asked.bundle.tags.len(), 1);
    assert_eq!(asked.bundle.statuses.len(), 1);
    // The scene that differs is a question, with both texts to read.
    let open = asked.plan.unanswered();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].key, text_key(3));
    let versions = &asked.texts[&text_key(3)];
    assert_eq!(
        versions.mine.as_deref(),
        Some("The key was under the third stone.\n")
    );
    assert_eq!(versions.other.as_deref(), Some("The key was gone.\n"));

    // Two files that share one item are files of one numbering: no pairing.
    let (mine, mut other) = strangers(saved(project(), T0), saved(project(), T0));
    other.binders[0].items[1].item.uid = uid(9001);
    let merged = run(&mine, &saved(other, T2), &[]);
    assert!(
        !merged
            .plan
            .notices
            .iter()
            .any(|n| matches!(n, Notice::PairedByTitle { .. }))
    );
    assert_eq!(merged.bundle.binders[0].items.len(), 6);
}

/// A title or a binder name is one name whichever way its letters were typed: a copy
/// whose rows were renamed with the accents typed apart is still paired with the
/// project, row by row, and nothing is kept twice.
#[test]
fn titles_typed_in_another_form_are_paired_all_the_same() {
    let mut base = project();
    base.binders[0].binder.name = "Manuscrit \u{e9}t\u{e9}".into();
    base.binders[0].items[2].item.title = "La maison d'\u{e9}t\u{e9}".into();
    let (mine, mut other) = strangers(saved(base.clone(), T0), saved(base, T0));
    other.binders[0].binder.uid = uid(9900);
    for (n, i) in other.binders[0].items.iter_mut().enumerate() {
        i.item.uid = uid(9000 + n as u128);
        for r in &mut i.item.prose_refs {
            r.uid = uid(9500 + n as u128);
        }
    }
    other.tags[0].uid = uid(9901);
    other.statuses[0].uid = uid(9902);
    other.binders[0].binder.name = "Manuscrit e\u{301}te\u{301}".into();
    other.binders[0].items[2].item.title = "La maison d'e\u{301}te\u{301}".into();
    let other = saved(other, T2);

    let merged = run(&mine, &other, &[]);
    assert_eq!(merged.bundle.binders.len(), 1, "one binder, not two");
    assert_eq!(
        merged.bundle.binders[0].items.len(),
        5,
        "every item paired, the one titled in another form too"
    );
}

// ── A scene cut in two against a paragraph added at its end ─────────────────

#[test]
fn a_paragraph_added_at_the_end_of_a_scene_stays_there_when_the_other_side_cut_the_scene_in_two() {
    let mut base = project();
    set_text(&mut base, 3, "One.\n\nTwo.\n\nThree.\n");
    let (mut mine, mut other) = pair_of(base);
    // The project cuts the end of the scene into a new scene.
    set_text(&mut mine, 3, "One.\n");
    let mut second = item(6, "The house, later", 1, Some("Two.\n\nThree.\n"));
    second.item.uid = uid(60);
    mine.binders[0].items.insert(3, second);
    // The copy goes on writing at the very end.
    set_text(&mut other, 3, "One.\n\nTwo.\n\nThree.\n\nFour.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        // No question, and nothing lost: the new paragraph is in the scene
        // it was written in, after what is left of it, not in the new scene.
        // A merge follows the texts, not what the writer meant by the cut.
        assert!(
            merged.plan.unanswered().is_empty(),
            "{:?}",
            merged.plan.rows
        );
        assert_eq!(text_of(&merged.bundle, 3).unwrap(), "One.\n\nFour.\n");
        assert_eq!(text_of(&merged.bundle, 60).unwrap(), "Two.\n\nThree.\n");
    }
}

// ── Whole histories ─────────────────────────────────────────────────────────

/// The merged project, sealed, written as a file and read back: it must be
/// the state that was merged.
fn reads_back(merged: &Merged, mine: &WorkBundle, other: &WorkBundle) {
    let mut sealed = merged.clone();
    let when = chrono::DateTime::parse_from_rfc3339("2026-08-09T09:00:00+00:00")
        .unwrap()
        .with_timezone(&chrono::Utc);
    crate::seal(&mut sealed, mine, other, when);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("merged.skrib");
    let path = path.to_string_lossy();
    skrib_format::write_bundle(&path, skrib_format::SkribShape::ZipFile, &sealed.bundle).unwrap();
    let back = skrib_format::read_bundle(&path).unwrap();
    assert_eq!(
        skrib_format::lineage::state_fingerprint(&back),
        skrib_format::lineage::state_fingerprint(&sealed.bundle)
    );
}

/// The project with a second binder, "Notes", holding one note.
fn with_two_binders() -> WorkBundle {
    let mut b = project();
    let mut notes = b.binders[0].clone();
    notes.binder.file_id = 2;
    notes.binder.uid = uid(901);
    notes.binder.name = "Notes".into();
    notes.items = vec![item(7, "A note", 0, Some("Remember the key.\n"))];
    b.binders.push(notes);
    b.manifest.binder_order = vec![1, 2];
    b
}

/// Where an item stands: its binder's name, the title of the row above it
/// one level up, and its own level.
fn place_of(b: &WorkBundle, n: u128) -> (String, Option<String>, i64) {
    for binder in &b.binders {
        if let Some(at) = binder.items.iter().position(|i| i.item.uid == uid(n)) {
            let indent = binder.items[at].item.indent;
            let parent = binder.items[..at]
                .iter()
                .rev()
                .find(|i| i.item.indent < indent)
                .map(|i| i.item.title.clone());
            return (binder.binder.name.clone(), parent, indent);
        }
    }
    panic!("the item is gone");
}

#[test]
fn an_item_moved_on_one_side_and_renamed_on_the_other_is_moved_and_renamed() {
    let (mut mine, mut other) = pair();
    // Mine: "Night" out of its folder, to the end.
    let mut night = mine.binders[0].items.remove(3);
    night.item.indent = 0;
    mine.binders[0].items.push(night);
    it(&mut other, 4).item.title = "Dawn".into();
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(
            merged.plan.count(RowClass::Conflict),
            0,
            "{:?}",
            merged.plan.rows
        );
        let mut out = merged.bundle.clone();
        assert_eq!(it(&mut out, 4).item.title, "Dawn");
        assert_eq!(place_of(&out, 4), ("Manuscript".to_string(), None, 0));
        assert_eq!(text_of(&out, 4).unwrap(), "She did not sleep.\n");
        reads_back(&merged, a, b);
    }
}

#[test]
fn a_folder_moved_to_another_binder_takes_the_scene_the_other_side_rewrote() {
    let (mut mine, mut other) = pair_of(with_two_binders());
    // Mine: "Part one" and its three scenes go to the notes.
    let moved: Vec<_> = mine.binders[0].items.drain(0..4).collect();
    mine.binders[1].items.extend(moved);
    // The other: one of those scenes is rewritten where it was, and a scene
    // is added under the folder.
    set_text(&mut other, 3, "The key was gone.\n");
    let mut new = item(60, "The inn", 1, Some("Smoke.\n"));
    new.item.uid = uid(6000);
    other.binders[0].items.insert(1, new);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(
            merged.plan.count(RowClass::Conflict),
            0,
            "{:?}",
            merged.plan.rows
        );
        let out = &merged.bundle;
        assert_eq!(place_of(out, 1), ("Notes".to_string(), None, 0));
        for scene in [2, 3, 4, 6000] {
            assert_eq!(
                place_of(out, scene),
                ("Notes".to_string(), Some("Part one".to_string()), 1),
                "scene {scene}"
            );
        }
        assert_eq!(text_of(out, 3).unwrap(), "The key was gone.\n");
        assert_eq!(place_of(out, 5).0, "Manuscript");
        trash_is_whole(out);
        reads_back(&merged, a, b);
    }
}

#[test]
fn a_tag_given_two_names_is_asked_and_one_given_the_same_name_twice_is_not() {
    let (mut mine, mut other) = pair();
    mine.tags[0].name = "First draft".into();
    other.tags[0].name = "Rough".into();
    it(&mut other, 2).item.tag_ids = vec![1];
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    let asked: Vec<_> = merged.plan.conflicts().map(|(_, c)| c.clone()).collect();
    assert_eq!(asked.len(), 1, "{:?}", merged.plan.rows);
    assert_eq!(asked[0].kind, ConflictKind::Scalar);
    assert_eq!(
        (asked[0].mine.as_str(), asked[0].other.as_str()),
        ("First draft", "Rough")
    );
    assert_eq!(asked[0].chosen, Some(Choice::Mine));
    // One tag, under the name kept, worn where the other side put it.
    assert_eq!(merged.bundle.tags.len(), 1);
    assert_eq!(merged.bundle.tags[0].name, "First draft");
    let mut out = merged.bundle.clone();
    assert_eq!(
        it(&mut out, 2).item.tag_ids,
        vec![merged.bundle.tags[0].file_id]
    );
    let taken = run(&mine, &other, &[(asked[0].key.as_str(), Choice::Other)]);
    assert_eq!(taken.bundle.tags.len(), 1);
    assert_eq!(taken.bundle.tags[0].name, "Rough");

    // The same name on both sides is one change.
    let (mut mine, mut other) = pair();
    mine.tags[0].name = "Rough".into();
    other.tags[0].name = "Rough".into();
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert_eq!(merged.plan.count(RowClass::Conflict), 0);
    assert_eq!(merged.bundle.tags[0].name, "Rough");
}

/// Two files whose snapshot of the common state is gone: only their
/// histories say what a text was.
fn without_snapshots(mut mine: WorkBundle, mut other: WorkBundle) -> (WorkBundle, WorkBundle) {
    for b in [&mut mine, &mut other] {
        b.lineage.snapshots.clear();
        b.lineage.pins.clear();
        b.lineage.texts.clear();
        if let Some(record) = &mut b.lineage.record {
            record.snapshots.clear();
        }
    }
    (mine, other)
}

#[test]
fn a_text_whose_common_version_the_history_no_longer_holds_is_asked_not_guessed() {
    let (mut mine, mut other) = pair();
    // Each changes another paragraph of "Arrival", and each rewrites
    // "The house" to something else.
    set_text(
        &mut mine,
        2,
        "The train was early.\n\nNobody waited on the platform.\n",
    );
    set_text(
        &mut other,
        2,
        "The train was late.\n\nSomebody waited on the platform.\n",
    );
    set_text(&mut mine, 3, "The key was under the first stone.\n");
    set_text(&mut other, 3, "The key was under the last stone.\n");
    let (mine, other) = without_snapshots(saved(mine, T1), saved(other, T2));

    // With both histories whole, the texts have their common version.
    let merged = run(&mine, &other, &[]);
    assert_eq!(merged.plan.base, BaseKind::TextHistory);
    assert_eq!(
        text_of(&merged.bundle, 2).unwrap(),
        "The train was early.\n\nSomebody waited on the platform.\n"
    );
    assert!(conflict_of(&merged, &text_key(3)).is_some());

    // The history of "Arrival" thinned on both sides: the version both
    // started from is gone, and each log begins with its own.
    let thin = |b: &WorkBundle| {
        let mut b = b.clone();
        let first = b
            .history
            .entries
            .iter()
            .position(|e| e.item_uid == uid(2))
            .unwrap();
        b.history.entries.remove(first);
        b
    };
    let (mine, other) = (thin(&mine), thin(&other));
    let merged = run(&mine, &other, &[]);
    // Nothing says which paragraphs each side changed: the two texts are
    // shown, and neither is taken for the other's past.
    let asked = conflict_of(&merged, &text_key(2)).expect("asked");
    assert_eq!(asked.kind, ConflictKind::Text);
    assert_eq!(asked.chosen, None);
    assert_eq!(merged.texts[&text_key(2)].base, None);
    assert_eq!(text_of(&merged.bundle, 2), text_of(&mine, 2));
    let both = run(&mine, &other, &[(&text_key(2), Choice::Both)]);
    let text = text_of(&both.bundle, 2).unwrap();
    for wrote in ["The train was early.", "Somebody waited on the platform."] {
        assert!(text.contains(wrote), "{text}");
    }
}

#[test]
fn a_change_one_side_made_and_undid_is_not_made_again_by_the_merge() {
    let (mut mine, mut other) = pair();
    // Mine rewrites "The house", saves, and puts it back as it was.
    set_text(&mut mine, 3, "Changed.\n");
    it(&mut mine, 3).item.title = "The cottage".into();
    let mut mine = saved(mine, T1);
    set_text(&mut mine, 3, "The key was under the third stone.\n");
    it(&mut mine, 3).item.title = "The house".into();
    let mine = saved(mine, T2);
    set_text(&mut other, 2, "Other edit.\n");
    let other = saved(other, T2);
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(merged.plan.count(RowClass::Conflict), 0);
        assert_eq!(
            text_of(&merged.bundle, 3).unwrap(),
            "The key was under the third stone.\n"
        );
        let mut out = merged.bundle.clone();
        assert_eq!(it(&mut out, 3).item.title, "The house");
        assert_eq!(text_of(&merged.bundle, 2).unwrap(), "Other edit.\n");
        // Nothing of "The house" is a change of either side.
        assert_eq!(class_of(&merged, &text_key(3)), None);
        assert_eq!(class_of(&merged, &item_key(3)), None);
    }

    // The other side wrote the very text this one wrote and then left: this
    // side has been there and gone on, and its undoing holds.
    let (mut mine, mut other) = pair();
    set_text(&mut mine, 3, "Changed.\n");
    set_text(&mut other, 3, "Changed.\n");
    set_text(&mut other, 2, "Other edit.\n");
    let (mut mine, other) = (saved(mine, T1), saved(other, T1));
    set_text(&mut mine, 3, "The key was under the third stone.\n");
    let mine = saved(mine, T2);
    for (a, b, undoer) in [
        (&mine, &other, RowClass::Mine),
        (&other, &mine, RowClass::Other),
    ] {
        let merged = run(a, b, &[]);
        assert_eq!(merged.plan.base, BaseKind::Snapshot);
        assert_eq!(merged.plan.count(RowClass::Conflict), 0);
        assert_eq!(
            text_of(&merged.bundle, 3).unwrap(),
            "The key was under the third stone.\n"
        );
        assert_eq!(class_of(&merged, &text_key(3)), Some(undoer));
        assert_eq!(text_of(&merged.bundle, 2).unwrap(), "Other edit.\n");
    }

    // A text the other side went back to, from before the common state, is
    // that side's change and is taken: this side has not left it since.
    let mut start = project();
    set_text(&mut start, 3, "A first draft.\n");
    let mut start = saved(start, "2026-08-01T09:00:00+00:00");
    set_text(&mut start, 3, "The key was under the third stone.\n");
    let (mut mine, mut other) = pair_of(start);
    set_text(&mut other, 3, "A first draft.\n");
    set_text(&mut mine, 2, "Mine edit.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert_eq!(merged.plan.count(RowClass::Conflict), 0);
    assert_eq!(text_of(&merged.bundle, 3).unwrap(), "A first draft.\n");
}

// ── The same change on both sides, then something else on each ───────────────

/// Both files make the change `same`, which puts them in one state no file has a
/// snapshot of; then each makes its own. With `apart` the copy comes to that state one
/// save later than the project. Merged either way round, the project first.
fn after_the_same_change(
    (mut a, mut b): (WorkBundle, WorkBundle),
    apart: bool,
    same: impl Fn(&mut WorkBundle),
    in_a: impl Fn(&mut WorkBundle),
    in_b: impl Fn(&mut WorkBundle),
) -> [Merged; 2] {
    if apart {
        let as_it_was = text_of(&b, 5).unwrap();
        set_text(&mut b, 5, "Not for long.\n");
        b = saved(b, "2026-08-03T18:00:00+00:00");
        set_text(&mut b, 5, &as_it_was);
    }
    same(&mut a);
    same(&mut b);
    let (mut a, mut b) = (saved(a, T1), saved(b, "2026-08-04T10:00:00+00:00"));
    assert_eq!(state_fingerprint(&a), state_fingerprint(&b));
    in_a(&mut a);
    in_b(&mut b);
    let (a, b) = (saved(a, T2), saved(b, "2026-08-05T10:00:00+00:00"));
    let both = [run(&a, &b, &[]), run(&b, &a, &[])];
    for merged in &both {
        assert_eq!(merged.plan.base, BaseKind::TextHistory);
        trash_is_whole(&merged.bundle);
    }
    both
}

fn asked(merged: &Merged) -> Vec<&str> {
    merged.plan.conflicts().map(|(_, c)| &*c.key).collect()
}

/// Two copies of one project, both written of the same state, and compared with each
/// other: neither has a mark saying it was written as a copy of the other.
fn two_copies() -> (WorkBundle, WorkBundle) {
    let (mut project, laptop) = pair();
    let at = "2026-08-03T10:00:00+00:00";
    let mut stick = project.clone();
    project.lineage.mark_copied_out("the stick", at);
    let as_written = stick.clone();
    stick.lineage.share(&as_written, "the stick", at);
    (laptop, stick)
}

#[test]
fn an_item_both_put_in_the_trash_and_one_then_deleted_for_good_does_not_come_back() {
    for (files, apart) in [(pair(), false), (pair(), true), (two_copies(), false)] {
        // A scene, then a folder with the scenes in it. The other writes elsewhere.
        for (root, under) in [(4, &[][..]), (1, &[2, 3, 4][..])] {
            let merges = after_the_same_change(
                files.clone(),
                apart,
                |b| trash(b, root, under),
                |a| set_text(a, 5, "Many years later.\n"),
                |b| {
                    for n in under.iter().chain([&root]) {
                        remove(b, *n);
                    }
                },
            );
            for merged in merges {
                assert_eq!(asked(&merged), [""; 0]);
                assert!(
                    under
                        .iter()
                        .chain([&root])
                        .all(|n| !has(&merged.bundle, *n))
                );
                assert!(merged.bundle.trash_infos.is_empty());
                assert_eq!(
                    text_of(&merged.bundle, 5).as_deref(),
                    Some("Many years later.\n")
                );
            }
        }
    }
}

/// Both put a scene in the trash; one took it back out, the other emptied its trash.
/// The state they parted at has the scene out of the trash, as the first file does:
/// that it was put back since is nowhere on record, so the writer is asked.
#[test]
fn an_item_both_put_in_the_trash_and_one_took_back_out_is_not_deleted_unasked() {
    for (files, apart) in [(pair(), false), (pair(), true), (two_copies(), false)] {
        let merges = after_the_same_change(
            files,
            apart,
            |b| trash(b, 4, &[]),
            |a| {
                it(a, 4).item.activated = true;
                a.trash_infos.clear();
            },
            |b| remove(b, 4),
        );
        for merged in merges {
            assert_eq!(asked(&merged), [format!("{}/removed", item_key(4))]);
            assert!(live(&merged.bundle, 4));
        }
    }
}

/// A text written in the trash since, the one the scene had where the two parted
/// included, is a change the deletion knew nothing of.
#[test]
fn an_item_both_put_in_the_trash_and_one_rewrote_there_is_not_deleted_unasked() {
    for written in ["She slept at last.\n", "She did not sleep.\n"] {
        for apart in [false, true] {
            let merges = after_the_same_change(
                pair(),
                apart,
                |b| {
                    set_text(b, 4, "She slept.\n");
                    trash(b, 4, &[]);
                },
                |a| set_text(a, 4, written),
                |b| remove(b, 4),
            );
            for merged in merges {
                assert_eq!(asked(&merged), [format!("{}/removed", item_key(4))]);
                assert_eq!(text_of(&merged.bundle, 4).as_deref(), Some(written));
            }
        }
    }
}

/// A project with one row of each kind a file can delete.
fn with_every_row() -> WorkBundle {
    let mut b = with_two_binders();
    b.note_templates
        .push(super::props::template(1, "Character"));
    b.note_template_bodies.insert(1, "Name:\n".into());
    let map = super::props::stored(1, "Map");
    b.resource_blobs.insert(
        map.uid.hyphenated().to_string(),
        skrib_format::Blob::Bytes(vec![1, 2, 3, 4]),
    );
    b.resources.push(map);
    b
}

/// A row that has no trash is in use until it is deleted: whether the file that still
/// has it did something to it since the two last had one state is unknown. One question
/// for each, and the row stays until it is answered.
#[test]
fn a_row_one_deleted_after_both_made_the_same_change_is_asked_about_once() {
    type Delete = fn(&mut WorkBundle);
    type Count = fn(&WorkBundle) -> usize;
    let rows: [(&str, Delete, Count); 5] = [
        (
            "tag/",
            |b| {
                b.tags.clear();
                b.manifest.work.tag_ids.clear();
            },
            |b| b.tags.len(),
        ),
        ("status/", |b| b.statuses.clear(), |b| b.statuses.len()),
        (
            "template/",
            |b| {
                b.note_templates.clear();
                b.note_template_bodies.clear();
            },
            |b| b.note_templates.len(),
        ),
        (
            "resource/",
            |b| {
                b.resources.clear();
                b.resource_blobs.clear();
            },
            |b| b.resources.len(),
        ),
        // With a scene that is in the book, itself asked about.
        (
            "binder/",
            |b| {
                b.binders.remove(1);
                b.manifest.binder_order = vec![1];
            },
            |b| b.binders.len() - 1,
        ),
    ];
    for (prefix, delete, count) in rows {
        for apart in [false, true] {
            let merges = after_the_same_change(
                pair_of(with_every_row()),
                apart,
                |b| trash(b, 4, &[]),
                |a| set_text(a, 5, "Many years later.\n"),
                delete,
            );
            for merged in merges {
                let asked = asked(&merged);
                let of_the_row: Vec<_> = asked.iter().filter(|k| k.starts_with(prefix)).collect();
                assert_eq!(of_the_row.len(), 1, "{asked:?}");
                assert!(of_the_row[0].ends_with("/removed"));
                let in_the_binder = usize::from(prefix == "binder/");
                assert_eq!(asked.len(), 1 + in_the_binder, "{asked:?}");
                assert_eq!(count(&merged.bundle), 1);
            }
        }
    }
}

/// Both make a change; one puts it back as it was, the other goes on elsewhere. Read
/// against the state the two parted at, only the other changed anything: the undoing
/// would be lost.
#[test]
fn a_change_both_made_and_one_undid_is_not_made_again_unasked() {
    type Change = fn(&mut WorkBundle);
    let title = format!("{}/title", item_key(4));
    let rows: [(&str, Change, Change); 5] = [
        (
            &title,
            |b| it(b, 4).item.title = "Dawn".into(),
            |b| it(b, 4).item.title = "Night".into(),
        ),
        (
            "tag/",
            |b| b.tags[0].name = "Second draft".into(),
            |b| b.tags[0].name = "Draft".into(),
        ),
        (
            "status/",
            |b| b.statuses[0].name = "To write".into(),
            |b| b.statuses[0].name = "To do".into(),
        ),
        (
            "template/",
            |b| {
                b.note_template_bodies.insert(1, "Name, age:\n".into());
            },
            |b| {
                b.note_template_bodies.insert(1, "Name:\n".into());
            },
        ),
        (
            "binder/",
            |b| b.binders[1].binder.name = "Research".into(),
            |b| b.binders[1].binder.name = "Notes".into(),
        ),
    ];
    for (key, change, undo) in rows {
        for apart in [false, true] {
            let merges =
                after_the_same_change(pair_of(with_every_row()), apart, change, undo, |b| {
                    set_text(b, 5, "Many years later.\n")
                });
            for merged in merges {
                let asked = asked(&merged);
                assert_eq!(asked.len(), 1, "{asked:?}");
                assert!(asked[0].starts_with(key), "{asked:?}");
            }
        }
    }
}

#[test]
fn a_scene_both_put_in_the_trash_and_one_took_back_out_stays_out() {
    for apart in [false, true] {
        let merges = after_the_same_change(
            pair(),
            apart,
            |b| trash(b, 4, &[]),
            |a| {
                it(a, 4).item.activated = true;
                a.trash_infos.clear();
            },
            |b| set_text(b, 5, "Many years later.\n"),
        );
        for merged in merges {
            assert!(live(&merged.bundle, 4), "{:?}", asked(&merged));
        }
    }
}

/// Both rewrite a scene alike, and one puts the old text back. What the text was when
/// the two last had one state is in the histories: against it, that side alone changed
/// the text when the other left it, and both did when the other wrote a third version.
#[test]
fn a_text_both_rewrote_and_one_put_back_is_kept_or_asked_about() {
    const OLD: &str = "She did not sleep.\n";
    for apart in [false, true] {
        let same = |b: &mut WorkBundle| set_text(b, 4, "She slept.\n");
        let put_back = |a: &mut WorkBundle| set_text(a, 4, OLD);
        let merges = after_the_same_change(pair(), apart, same, put_back, |b| {
            set_text(b, 5, "Many years later.\n")
        });
        for merged in merges {
            assert_eq!(asked(&merged), [""; 0]);
            assert_eq!(text_of(&merged.bundle, 4).as_deref(), Some(OLD));
        }
        let merges = after_the_same_change(pair(), apart, same, put_back, |b| {
            set_text(b, 4, "She slept until noon.\n")
        });
        for merged in merges {
            assert_eq!(asked(&merged), [text_key(4)]);
        }
        let merges = after_the_same_change(pair(), apart, same, put_back, |b| remove(b, 4));
        for merged in merges {
            assert_eq!(asked(&merged), [format!("{}/removed", item_key(4))]);
            assert_eq!(text_of(&merged.bundle, 4).as_deref(), Some(OLD));
        }
    }
}

/// Three computers. The desktop and the laptop both put a scene in the trash, and each
/// brings in what the third wrote: one and the same state again, a merge of its own on
/// each. Then the desktop takes the scene back out and the laptop empties its trash.
#[test]
fn a_scene_taken_back_out_after_both_brought_in_a_third_copy_is_not_deleted_unasked() {
    let (desktop, laptop) = pair();
    let mut third = laptop.clone();
    set_text(&mut third, 5, "Many years later.\n");
    let third = saved(third, "2026-08-04T07:00:00+00:00");
    let bring_in = |mut file: WorkBundle, at: &str| {
        trash(&mut file, 4, &[]);
        let file = saved(file, T1);
        let mut merged = run(&file, &third, &[]);
        assert_eq!(asked(&merged), [""; 0]);
        let when = chrono::DateTime::parse_from_rfc3339(at).unwrap();
        crate::seal(&mut merged, &file, &third, when.with_timezone(&chrono::Utc));
        merged.bundle
    };
    let mut desktop = bring_in(desktop, "2026-08-04T11:00:00+00:00");
    let laptop = bring_in(laptop, "2026-08-04T12:00:00+00:00");
    assert_eq!(state_fingerprint(&desktop), state_fingerprint(&laptop));
    let emptied = {
        let mut b = laptop.clone();
        remove(&mut b, 4);
        saved(b, T2)
    };
    // The desktop went on elsewhere: both had the scene in the trash, and it goes.
    let mut elsewhere = desktop.clone();
    set_text(&mut elsewhere, 3, "The key was gone.\n");
    let elsewhere = saved(elsewhere, T2);
    it(&mut desktop, 4).item.activated = true;
    desktop.trash_infos.clear();
    let desktop = saved(desktop, T2);
    for (a, b) in [(&desktop, &emptied), (&emptied, &desktop)] {
        let merged = run(a, b, &[]);
        assert_eq!(asked(&merged), [format!("{}/removed", item_key(4))]);
        assert!(live(&merged.bundle, 4));
    }
    for (a, b) in [(&elsewhere, &emptied), (&emptied, &elsewhere)] {
        let merged = run(a, b, &[]);
        assert_eq!(asked(&merged), [""; 0]);
        assert!(!has(&merged.bundle, 4));
    }
}

/// The state two files last had in common came to one of them by a merge: it was never in
/// it, and what it wrote itself before that merge is no text of that state. The laptop
/// writes a scene its own way, brings in a copy of what the desktop had written and keeps
/// its own text; the desktop then writes a third one.
#[test]
fn a_text_written_before_a_merge_is_not_taken_for_the_one_it_brought_in() {
    let (mut desktop, mut laptop) = pair();
    set_text(&mut desktop, 3, "The key was gone.\n");
    let mut desktop = saved(desktop, T1);
    let mut stick = desktop.clone();
    let at = "2026-08-04T09:30:00+00:00";
    desktop.lineage.mark_copied_out("the stick", at);
    let as_written = stick.clone();
    stick.lineage.share(&as_written, "the stick", at);
    set_text(&mut stick, 5, "Many years later.\n");
    let stick = saved(stick, "2026-08-04T10:00:00+00:00");
    set_text(&mut laptop, 3, "The key was in the lock.\n");
    let laptop = saved(laptop, "2026-08-04T10:30:00+00:00");
    let keep = [(&*text_key(3), Choice::Mine)];
    let mut merged = run(&laptop, &stick, &keep);
    assert!(merged.plan.unanswered().is_empty());
    let when = chrono::DateTime::parse_from_rfc3339("2026-08-04T11:00:00+00:00").unwrap();
    crate::seal(
        &mut merged,
        &laptop,
        &stick,
        when.with_timezone(&chrono::Utc),
    );
    let laptop = merged.bundle;
    set_text(&mut desktop, 3, "There was no key.\n");
    let desktop = saved(desktop, T2);
    for (a, b) in [(&laptop, &desktop), (&desktop, &laptop)] {
        assert_eq!(asked(&run(a, b, &[])), [text_key(3)]);
    }
}

/// Both rewrite a scene and put it in the trash, and both histories are lost. One then
/// puts the first text back, there in the trash, and the other deletes the scene. The
/// text reads as it did where the two parted, and nothing says it was not rewritten.
#[test]
fn an_item_in_the_trash_whose_text_nothing_places_is_not_deleted_unasked() {
    const OLD: &str = "She did not sleep.\n";
    let merges = after_the_same_change(
        pair(),
        false,
        |b| {
            set_text(b, 4, "She slept.\n");
            trash(b, 4, &[]);
        },
        |a| {
            a.history = Default::default();
            set_text(a, 4, OLD);
        },
        |b| {
            b.history = Default::default();
            remove(b, 4);
        },
    );
    for merged in merges {
        assert_eq!(asked(&merged), [format!("{}/removed", item_key(4))]);
        assert_eq!(text_of(&merged.bundle, 4).as_deref(), Some(OLD));
    }
    // One with no text, or a blank one, has nothing to lose: it goes.
    let mut start = project();
    let last = it(&mut start, 5).item.file_id;
    let binder = start
        .binders
        .iter_mut()
        .find(|bb| bb.items.iter().any(|i| i.item.file_id == last))
        .unwrap();
    binder.items.push(item(8, "No text", 0, None));
    binder.items.push(item(9, "Blank", 0, Some("\n")));
    let merges = after_the_same_change(
        pair_of(start),
        false,
        |b| {
            trash(b, 8, &[]);
            trash(b, 9, &[]);
        },
        |a| {
            a.history = Default::default();
            set_text(a, 3, "The key was gone.\n");
        },
        |b| {
            b.history = Default::default();
            remove(b, 8);
            remove(b, 9);
        },
    );
    for merged in merges {
        // Only the text the project wrote is asked about, its history lost too.
        assert_eq!(asked(&merged), [text_key(3)]);
        assert!(!has(&merged.bundle, 8) && !has(&merged.bundle, 9));
    }
}

/// A binder put in the trash on one side and deleted on the other goes. One given
/// another name first, or whose notes were put in another order, was changed by the side
/// that still has it, and is asked about.
#[test]
fn a_binder_changed_then_put_in_the_trash_is_not_deleted_unasked() {
    type Change = fn(&mut WorkBundle);
    let trash_it = |b: &mut WorkBundle| {
        let binder = b.binders[1].binder.file_id;
        b.binders[1].binder.activated = false;
        for i in &mut b.binders[1].items {
            i.item.activated = false;
        }
        b.trash_infos.push(TrashInfoFile {
            file_id: 80,
            created_at: T2.into(),
            updated_at: T2.into(),
            trashed_at: T2.into(),
            origin_binder_id: binder as i64,
            trashed_binder: Some(binder),
            trashed_binder_item: None,
        });
    };
    let changes: [(Change, bool); 3] = [
        (|_| {}, false),
        (|b| b.binders[1].binder.name = "Old notes".into(), true),
        (|b| b.binders[1].items.swap(0, 1), true),
    ];
    for (change, asks) in changes {
        for apart in [false, true] {
            let mut start = with_two_binders();
            let more = item(8, "Another note", 0, Some("Find the lock.\n"));
            start.binders[1].items.push(more);
            let merges = after_the_same_change(
                pair_of(start),
                apart,
                |b| trash(b, 4, &[]),
                |a| {
                    change(a);
                    trash_it(a);
                },
                |b| {
                    b.binders.remove(1);
                    b.manifest.binder_order = vec![1];
                },
            );
            for merged in merges {
                let asked = asked(&merged);
                assert_eq!(asked.len(), usize::from(asks), "{asked:?}");
                assert!(
                    asked
                        .iter()
                        .all(|k| k.starts_with("binder/") && k.ends_with("/removed"))
                );
                assert_eq!(merged.bundle.binders.len(), 1 + usize::from(asks));
            }
        }
    }
}
