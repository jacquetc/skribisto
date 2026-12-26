// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What the lineage record answers, and what it survives.
//!
//! The comparisons are pure and tested on records built by hand. What survives a
//! write needs a real bundle in a real directory, in both shapes: the zip is
//! packed from a fresh staging folder, so only a round trip proves anything.

use super::*;
use crate::bundle::ShapeTag;
use crate::history::blob_relpath;
use crate::{SkribShape, read_bundle, write_bundle};

const T0: &str = "2026-08-07T12:00:00+00:00";

/// A state's name, made from a number.
fn fp(n: u32) -> String {
    format!("{n:032x}")
}

/// A line that went through the states `states`, in order.
fn line(states: &[u32]) -> Record {
    let mut record = Record::begin(&fp(states[0]), T0);
    for s in &states[1..] {
        record.advance(&fp(*s), T0);
    }
    record
}

fn copy<'a>(record: &'a Record, fp: &'a str) -> Copy<'a> {
    Copy {
        unique_id: "novel",
        fp,
        record: Some(record),
        lost: false,
    }
}

fn relation(mine: &Record, other: &Record) -> Relation {
    relate(&copy(mine, &mine.head.fp), &copy(other, &other.head.fp)).relation
}

fn bundle() -> WorkBundle {
    crate::tests::build_bundle(ShapeTag::Zip)
}

/// Change one text of `b`, so that it holds another state.
fn edit(b: &mut WorkBundle, to: &str) {
    let text = b
        .binders
        .iter_mut()
        .flat_map(|bb| bb.items.iter_mut())
        .find_map(|i| i.prose.values_mut().next())
        .expect("the fixture has prose");
    *text = to.to_string();
}

fn path_in(dir: &tempfile::TempDir, name: &str) -> String {
    dir.path().join(name).to_string_lossy().into_owned()
}

// ── The six relations ────────────────────────────────────────────────────────

#[test]
fn two_copies_holding_the_same_state_are_identical() {
    let mine = line(&[1, 2, 3]);
    let other = line(&[1, 2, 3]);
    assert_eq!(relation(&mine, &other), Relation::Identical);
}

#[test]
fn a_copy_that_went_on_from_my_state_is_newer() {
    let mine = line(&[1, 2]);
    let other = line(&[1, 2, 3, 4]);
    assert_eq!(relation(&mine, &other), Relation::OtherIsNewer);
}

#[test]
fn a_copy_i_went_on_from_is_an_earlier_state_of_mine() {
    let mine = line(&[1, 2, 3, 4]);
    let other = line(&[1, 2]);
    assert_eq!(relation(&mine, &other), Relation::MineIsNewer);
}

#[test]
fn two_copies_that_each_went_on_both_changed_since_their_newest_common_state() {
    let mine = line(&[1, 2, 3, 10, 11]);
    let other = line(&[1, 2, 3, 20]);
    let related = relate(&copy(&mine, &mine.head.fp), &copy(&other, &other.head.fp));
    assert_eq!(related.relation, Relation::BothChanged);
    assert_eq!(
        related.common,
        Some(Ancestor {
            fp: fp(3),
            generation: 3,
            at: String::new(),
        }),
        "the newest state both went through, not the first",
    );
}

#[test]
fn two_copies_of_one_project_with_no_state_in_common_say_so() {
    let mine = line(&[1, 2]);
    let other = line(&[7, 8]);
    assert_eq!(relation(&mine, &other), Relation::NoCommonState);
}

#[test]
fn another_project_is_another_project_whatever_the_records_say() {
    let record = line(&[1, 2]);
    let head = record.head.fp.clone();
    let mine = Copy {
        unique_id: "novel",
        fp: &head,
        record: Some(&record),
        lost: false,
    };
    let other = Copy {
        unique_id: "another",
        fp: &head,
        record: Some(&record),
        lost: false,
    };
    assert_eq!(relate(&mine, &other).relation, Relation::DifferentProject);
    // A project with no identity cannot be said to be the same as anything.
    let nameless = Copy {
        unique_id: "",
        fp: &head,
        record: Some(&record),
        lost: false,
    };
    assert_eq!(
        relate(&nameless, &nameless).relation,
        Relation::DifferentProject
    );
}

// ── What a comparison must not depend on ─────────────────────────────────────

/// A copy saved by a build that does not know lineage: the record still names
/// the state the copy was written at, and the content is another.
#[test]
fn a_head_left_behind_reads_as_a_later_state_of_it() {
    let mine = line(&[1, 2, 3]);
    let stale = line(&[1, 2, 3]);
    let edited_without_record = fp(50);
    let related = relate(
        &copy(&mine, &mine.head.fp),
        &copy(&stale, &edited_without_record),
    );
    assert_eq!(related.relation, Relation::OtherIsNewer);

    // And when mine changed too, the state the record names is the common one.
    let mut mine_on = mine.clone();
    mine_on.advance(&fp(60), T0);
    let related = relate(
        &copy(&mine_on, &mine_on.head.fp),
        &copy(&stale, &edited_without_record),
    );
    assert_eq!(related.relation, Relation::BothChanged);
    assert_eq!(related.common.map(|c| c.fp), Some(fp(3)));
}

/// The ancestry forgets its oldest states; a state a copy was written of is
/// remembered apart from it.
#[test]
fn a_shared_state_outlives_the_ancestry_that_forgot_it() {
    let mut mine = line(&[1]);
    mine.mark_shared("the laptop", T0, false);
    let other = mine.clone();
    for n in 0..(ANCESTRY_CAP as u32 + 50) {
        mine.advance(&fp(1000 + n), T0);
    }
    assert_eq!(mine.ancestry.len(), ANCESTRY_CAP, "the ancestry is capped");
    assert!(
        !mine.ancestry.iter().any(|a| a.fp == fp(1)),
        "the fixture must have forgotten the shared state from its ancestry",
    );
    assert_eq!(
        relation(&mine, &other),
        Relation::MineIsNewer,
        "the copy's state is still known as one this line went through",
    );
    let mut other_on = other.clone();
    other_on.advance(&fp(9000), T0);
    let related = relate(
        &copy(&mine, &mine.head.fp),
        &copy(&other_on, &other_on.head.fp),
    );
    assert_eq!(related.relation, Relation::BothChanged);
    assert_eq!(related.common.map(|c| c.fp), Some(fp(1)));
}

#[test]
fn the_shared_marks_are_capped_and_keep_the_newest() {
    let mut record = line(&[1]);
    for n in 0..(SHARED_CAP as u32 + 5) {
        record.advance(&fp(100 + n), T0);
        record.mark_shared(&format!("copy {n}"), T0, false);
    }
    assert_eq!(record.shared.len(), SHARED_CAP);
    assert_eq!(
        record.shared.last().map(|s| s.fp.clone()),
        Some(record.head.fp.clone())
    );
    // Marking the same state twice keeps one mark, with the later label.
    record.mark_shared("again", T0, false);
    assert_eq!(record.shared.len(), SHARED_CAP);
    assert_eq!(
        record
            .shared_mark(&record.head.fp)
            .map(|s| s.label.as_str()),
        Some("again")
    );
}

/// One computer's clock is a year behind. Every date on its side is earlier than
/// every date on the other, and the answer is the same.
#[test]
fn a_clock_set_backwards_changes_no_answer() {
    let build = |late: &str, early: &str| {
        let mut mine = Record::begin(&fp(1), late);
        mine.advance(&fp(2), late);
        let mut other = mine.clone();
        // The other computer works on, stamping dates from before the copy was made.
        other.advance(&fp(3), early);
        other.advance(&fp(4), early);
        (mine, other)
    };
    let (mine, other) = build("2026-08-07T12:00:00+00:00", "2025-01-01T00:00:00+00:00");
    assert_eq!(relation(&mine, &other), Relation::OtherIsNewer);
    assert_eq!(relation(&other, &mine), Relation::MineIsNewer);
    let (mine, other) = build("2025-01-01T00:00:00+00:00", "2026-08-07T12:00:00+00:00");
    assert_eq!(relation(&mine, &other), Relation::OtherIsNewer);

    // Both changed, the later work stamped earlier: the common state is the same.
    let (mut mine, other) = build("2026-08-07T12:00:00+00:00", "2025-01-01T00:00:00+00:00");
    mine.advance(&fp(9), "2026-08-08T12:00:00+00:00");
    let related = relate(&copy(&mine, &mine.head.fp), &copy(&other, &other.head.fp));
    assert_eq!(related.relation, Relation::BothChanged);
    assert_eq!(related.common.map(|c| c.fp), Some(fp(2)));
}

/// A backup taken at state 3 is restored after a copy was written at state 5, and
/// worked on. The copy went on from 5. Both changed since 3.
#[test]
fn a_restored_backup_and_a_later_copy_both_changed_since_the_backup() {
    let backup = line(&[1, 2, 3]);
    let copy_of_5 = line(&[1, 2, 3, 4, 5, 6]);
    let mut restored = backup.clone();
    restored.advance(&fp(30), T0);
    let related = relate(
        &copy(&restored, &restored.head.fp),
        &copy(&copy_of_5, &copy_of_5.head.fp),
    );
    assert_eq!(related.relation, Relation::BothChanged);
    assert_eq!(related.common.map(|c| c.fp), Some(fp(3)));
    // Restored and left alone, the backup is an earlier state of the copy.
    assert_eq!(relation(&backup, &copy_of_5), Relation::OtherIsNewer);
}

/// A writer who undoes their way back to an earlier content is at a later state
/// that reads the same: the generation says which copy is the later one.
#[test]
fn coming_back_to_an_earlier_content_is_still_the_later_state() {
    let other = line(&[1, 2]);
    let mine = line(&[1, 2, 1]);
    assert_eq!(relation(&mine, &other), Relation::MineIsNewer);
    assert_eq!(relation(&other, &mine), Relation::OtherIsNewer);
}

#[test]
fn a_copy_with_no_record_answers_with_its_present_state_alone() {
    let mine = line(&[1, 2, 3]);
    let no_record = |fp: &'static str| Copy {
        unique_id: "novel",
        fp,
        record: None,
        lost: false,
    };
    let same = fp(3);
    let earlier = fp(2);
    let unknown = fp(77);
    let me = copy(&mine, &mine.head.fp);
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    assert_eq!(
        relate(&me, &no_record(leak(same))).relation,
        Relation::Identical
    );
    assert_eq!(
        relate(&me, &no_record(leak(earlier.clone()))).relation,
        Relation::MineIsNewer,
        "its content is a state my record names",
    );
    assert_eq!(
        relate(&no_record(leak(earlier)), &me).relation,
        Relation::OtherIsNewer
    );
    assert_eq!(
        relate(&me, &no_record(leak(unknown))).relation,
        Relation::NoCommonState
    );
    // Neither has one.
    assert_eq!(
        relate(&no_record("a"), &no_record("b")).relation,
        Relation::NoCommonState
    );
    assert_eq!(
        relate(&no_record("a"), &no_record("a")).relation,
        Relation::Identical
    );
}

#[test]
fn a_generation_is_one_more_than_the_state_it_came_from() {
    let record = line(&[1, 2, 3]);
    assert_eq!(record.head.generation, 3);
    assert_eq!(record.generation_of(&fp(1)), Some(1));
    assert_eq!(record.generation_of(&fp(2)), Some(2));
    assert_eq!(record.generation_of(&fp(9)), None);
    // Saving the same content again is no new state.
    let mut again = record.clone();
    assert!(!again.advance(&fp(3), "later"));
    assert_eq!(again, record);
}

// ── What it must leave alone ─────────────────────────────────────────────────

#[test]
fn lineage_never_reaches_the_content_fingerprint() {
    let plain = bundle();
    let mut with = bundle();
    with.lineage.stamp(&state_fingerprint(&with), T0);
    with.lineage.share(&with.clone(), "the laptop", T0);
    assert!(!with.lineage.snapshots.is_empty());
    assert_eq!(
        crate::content_fingerprint(&plain),
        crate::content_fingerprint(&with),
        "a bundle that differs only by its lineage holds the same content",
    );
    assert_eq!(state_fingerprint(&plain), state_fingerprint(&with));
}

/// A state is named over each text's hash, not over the text. Every text still
/// decides the name: one changed character, in a scene or in a note template's
/// body, is another state, and so is two texts trading places.
#[test]
fn every_text_decides_the_name_of_the_state() {
    let plain = bundle();
    let named = state_fingerprint(&plain);
    assert_eq!(named.len(), FP_LEN);
    assert_eq!(named, state_fingerprint(&plain.clone()));

    let mut edited = plain.clone();
    let text = edited
        .binders
        .iter_mut()
        .flat_map(|bb| bb.items.iter_mut())
        .find_map(|i| i.prose.values_mut().next())
        .expect("the fixture has prose");
    text.push('.');
    assert_ne!(state_fingerprint(&edited), named);

    let mut template = plain.clone();
    template
        .note_template_bodies
        .insert(7, "A body of a template.".to_string());
    let with_template = state_fingerprint(&template);
    assert_ne!(with_template, named);
    template
        .note_template_bodies
        .insert(7, "A body of a template!".to_string());
    assert_ne!(state_fingerprint(&template), with_template);

    let mut traded = plain.clone();
    let item = traded
        .binders
        .iter_mut()
        .flat_map(|bb| bb.items.iter_mut())
        .find(|i| {
            let texts: Vec<&String> = i.prose.values().collect();
            texts.len() > 1 && texts[0] != texts[1]
        })
        .expect("the fixture has an item with two different texts");
    let keys: Vec<u64> = item.prose.keys().copied().collect();
    let (first, second) = (item.prose[&keys[0]].clone(), item.prose[&keys[1]].clone());
    item.prose.insert(keys[0], second);
    item.prose.insert(keys[1], first);
    assert_ne!(state_fingerprint(&traded), named);

    // What is no text decides it too.
    let mut retitled = plain.clone();
    retitled.manifest.work.title.push('!');
    assert_ne!(state_fingerprint(&retitled), named);
}

#[test]
fn the_same_project_as_a_file_and_as_a_folder_is_one_state() {
    let dir = tempfile::tempdir().expect("tmp");
    let zip = path_in(&dir, "Novel.skrib");
    let folder = path_in(&dir, "Novel-folder");
    write_bundle(
        &zip,
        SkribShape::ZipFile,
        &crate::tests::build_bundle(ShapeTag::Zip),
    )
    .expect("zip");
    write_bundle(
        &folder,
        SkribShape::ExplodedFolder,
        &crate::tests::build_bundle(ShapeTag::Folder),
    )
    .expect("folder");
    let a = read_bundle(&zip).expect("read zip");
    let b = read_bundle(&folder).expect("read folder");
    assert_ne!(
        a.manifest.shape, b.manifest.shape,
        "the fixture must really be in two shapes"
    );
    let (fa, fb) = (state_fingerprint(&a), state_fingerprint(&b));
    assert_eq!(fa, fb);
    assert_eq!(
        relate(&Copy::of(&a, &fa), &Copy::of(&b, &fb)).relation,
        Relation::Identical
    );
}

/// The name a save gives the state it writes is the name the file has when it
/// is read back: a save never has to read its own file to know it.
#[test]
fn a_state_has_the_same_name_before_it_is_written_and_after_it_is_read() {
    for shape in [SkribShape::ZipFile, SkribShape::ExplodedFolder] {
        let dir = tempfile::tempdir().expect("tmp");
        let path = path_in(&dir, "Novel.skrib");
        let mut b = bundle();
        let before = state_fingerprint(&b);
        b.lineage.stamp(&before, T0);
        write_bundle(&path, shape, &b).expect("write");
        let back = read_bundle(&path).expect("read");
        assert_eq!(state_fingerprint(&back), before, "{shape:?}");
        assert_eq!(
            back.lineage.record.as_ref().map(|r| r.head.fp.clone()),
            Some(before),
            "{shape:?}"
        );
    }
}

// ── What it survives ─────────────────────────────────────────────────────────

/// A bundle with a record, a shared mark and its snapshot.
fn shared_bundle() -> WorkBundle {
    let mut b = bundle();
    let state = state_fingerprint(&b);
    b.lineage.stamp(&state, T0);
    let as_written = b.clone();
    b.lineage.share(&as_written, "the laptop", T0);
    b
}

#[test]
fn a_record_its_snapshot_and_the_texts_it_pins_survive_a_write_in_both_shapes() {
    for shape in [SkribShape::ZipFile, SkribShape::ExplodedFolder] {
        let dir = tempfile::tempdir().expect("tmp");
        let path = path_in(&dir, "Novel.skrib");
        let b = shared_bundle();
        assert!(!b.lineage.texts.is_empty(), "a snapshot pins its texts");
        write_bundle(&path, shape, &b).expect("write");

        let back = read_bundle(&path).expect("read");
        assert_eq!(back.lineage, b.lineage, "{shape:?}: through read_bundle");
        assert_eq!(load(&path), b.lineage, "{shape:?}: through load");
        // And once more, written from what was read.
        write_bundle(&path, shape, &back).expect("write again");
        assert_eq!(load(&path), b.lineage, "{shape:?}: after a second write");
    }
}

/// The history log thins on every save and knows nothing of snapshots. A text a
/// snapshot names and no log entry does must still be written.
#[test]
fn a_text_a_snapshot_names_outlives_the_history_that_dropped_it() {
    for shape in [SkribShape::ZipFile, SkribShape::ExplodedFolder] {
        let dir = tempfile::tempdir().expect("tmp");
        let path = path_in(&dir, "Novel.skrib");
        // A text no other row holds, so that changing it leaves the log without it.
        let mut b = bundle();
        edit(&mut b, "As it read when the copy was made.\n");
        let state = state_fingerprint(&b);
        b.lineage.stamp(&state, T0);
        let as_written = b.clone();
        b.lineage.share(&as_written, "the laptop", T0);
        let pinned: BTreeSet<String> = b.lineage.texts.keys().cloned().collect();
        // The writer changes the text; the history holds only the new one.
        edit(&mut b, "A text written after the copy was made.\n");
        let now = chrono::Utc::now();
        crate::history::record(&mut b, now);
        crate::history::thin(
            &mut b.history,
            &crate::retention::RetentionPolicy::KeepLastN { n: 1 },
            1,
            now,
        );
        assert!(
            pinned.iter().any(|h| !b.history.blobs.contains_key(h)),
            "the fixture must hold a pinned text the log does not",
        );
        write_bundle(&path, shape, &b).expect("write");

        let back = read_bundle(&path).expect("read");
        assert_eq!(
            back.lineage.texts.keys().cloned().collect::<BTreeSet<_>>(),
            pinned,
            "{shape:?}"
        );
        // The log itself is as it was written: pins are not entries.
        assert_eq!(back.history.entries, b.history.entries, "{shape:?}");
        // And a save that carries only the log (as every save does) keeps them.
        let mut next = back.clone();
        next.lineage = load(&path);
        next.history = crate::history::load(&path);
        write_bundle(&path, shape, &next).expect("write again");
        assert_eq!(
            load(&path).texts.keys().cloned().collect::<BTreeSet<_>>(),
            pinned,
            "{shape:?}: after a second write"
        );
    }
}

#[test]
fn a_write_removes_the_lineage_files_the_bundle_no_longer_holds() {
    for shape in [SkribShape::ZipFile, SkribShape::ExplodedFolder] {
        let dir = tempfile::tempdir().expect("tmp");
        let path = path_in(&dir, "Novel.skrib");
        let b = shared_bundle();
        write_bundle(&path, shape, &b).expect("write");
        assert!(!load(&path).snapshots.is_empty());

        let mut without = b.clone();
        without.lineage = Lineage::default();
        write_bundle(&path, shape, &without).expect("write");
        let after = load(&path);
        assert!(after.is_empty(), "{shape:?}: {after:?}");
        assert!(after.texts.is_empty(), "{shape:?}");
    }
}

#[test]
fn the_snapshots_are_capped_and_the_earliest_goes_first() {
    let mut b = bundle();
    let mut kept = Vec::new();
    for n in 0..(SNAPSHOT_CAP + 2) {
        edit(&mut b, &format!("State number {n}.\n"));
        let state = state_fingerprint(&b);
        b.lineage.stamp(&state, T0);
        let as_written = b.clone();
        b.lineage.share(&as_written, "", T0);
        kept.push(state);
    }
    let record = b.lineage.record.clone().expect("record");
    assert_eq!(record.snapshots.len(), SNAPSHOT_CAP);
    assert_eq!(b.lineage.snapshots.len(), SNAPSHOT_CAP);
    let listed: Vec<String> = record.snapshots.iter().map(|s| s.fp.clone()).collect();
    assert_eq!(listed, kept[2..].to_vec(), "the two earliest went");
    // The texts of the snapshots that went are no longer pinned.
    assert!(
        !b.lineage
            .texts
            .contains_key(&text_hash("State number 0.\n"))
    );
    assert!(
        b.lineage
            .texts
            .contains_key(&text_hash("State number 5.\n"))
    );
    // The shared marks outlive their snapshots.
    assert_eq!(record.shared.len(), SNAPSHOT_CAP + 2);
}

/// A build that does not know lineage carries the files untouched and changes the
/// project beside them. Stood in for here by a write of other content with the
/// lineage as it was.
#[test]
fn a_file_saved_without_recording_reads_as_a_later_state_than_its_head() {
    let dir = tempfile::tempdir().expect("tmp");
    let mine_path = path_in(&dir, "Mine.skrib");
    let other_path = path_in(&dir, "Other.skrib");
    let mine = shared_bundle();
    write_bundle(&mine_path, SkribShape::ZipFile, &mine).expect("write");
    let mut other = mine.clone();
    edit(&mut other, "Written where lineage is not known.\n");
    write_bundle(&other_path, SkribShape::ZipFile, &other).expect("write");

    let a = read_bundle(&mine_path).expect("read");
    let b = read_bundle(&other_path).expect("read");
    let (fa, fb) = (state_fingerprint(&a), state_fingerprint(&b));
    assert_eq!(
        b.lineage.record.as_ref().map(|r| r.head.fp.clone()),
        Some(fa.clone()),
        "the fixture's head must be the one left behind"
    );
    assert_ne!(fa, fb);
    assert_eq!(
        relate(&Copy::of(&a, &fa), &Copy::of(&b, &fb)).relation,
        Relation::OtherIsNewer
    );
    // The next save that knows lineage puts the head right, one generation on.
    let mut next = b.clone();
    assert!(next.lineage.stamp(&fb, T0));
    let record = next.lineage.record.expect("record");
    assert_eq!(record.head.fp, fb);
    assert_eq!(record.head.generation, 2);
    assert_eq!(record.generation_of(&fa), Some(1));
}

#[test]
fn a_record_of_a_later_layout_is_carried_untouched_and_nothing_is_recorded_beside_it() {
    for shape in [SkribShape::ZipFile, SkribShape::ExplodedFolder] {
        let dir = tempfile::tempdir().expect("tmp");
        let path = path_in(&dir, "Novel.skrib");
        let later = format!(
            "(version: 2, head: (fp: \"{}\", generation: 4, at: \"\", branch: \"x\"), lanes: [1, 2])\n",
            fp(1)
        );
        let snapshot_of_later =
            "(version: 2, fp: \"x\", generation: 4, texts: [], state: (shape: \"new\"))";
        let mut b = bundle();
        b.lineage.unread_record = Some(later.clone());
        b.lineage
            .snapshots
            .insert(fp(1), snapshot_of_later.to_string());
        write_bundle(&path, shape, &b).expect("write");

        let mut back = read_bundle(&path).expect("read");
        assert_eq!(back.lineage.record, None, "{shape:?}");
        assert_eq!(back.lineage.unread_record.as_deref(), Some(later.as_str()));
        assert_eq!(
            back.lineage.snapshots.get(&fp(1)).map(String::as_str),
            Some(snapshot_of_later),
            "{shape:?}: its snapshot files are kept as found"
        );
        assert_eq!(back.lineage.snapshot(&fp(1)), None, "and not read");
        assert!(!back.lineage.stamp(&fp(9), T0), "nothing is recorded");
        let as_written = back.clone();
        back.lineage.share(&as_written, "x", T0);
        assert_eq!(back.lineage, load(&path), "{shape:?}: nor shared");
    }
}

#[test]
fn a_damaged_record_is_no_record_and_never_a_refused_project() {
    for (shape, damaged) in [
        (SkribShape::ZipFile, "(version: 1, head: (fp: "),
        (SkribShape::ExplodedFolder, "not ron at all"),
        // A head that is no state's name would become a path.
        (
            SkribShape::ExplodedFolder,
            "(version: 1, head: (fp: \"../../etc\", generation: 1))",
        ),
    ] {
        let dir = tempfile::tempdir().expect("tmp");
        let path = path_in(&dir, "Novel.skrib");
        let mut b = bundle();
        // Written as a later layout's record is, so that the bytes land as given.
        b.lineage.unread_record = Some(damaged.to_string());
        write_bundle(&path, shape, &b).expect("write");
        let back = read_bundle(&path).expect("the project still opens");
        assert!(back.lineage.is_empty(), "{damaged}: {:?}", back.lineage);
    }
}

/// A snapshot's name is read from `lineage.ron` and becomes a path. One that is
/// not a state's name is not read, wherever it points.
#[test]
fn a_snapshot_named_as_a_path_is_not_read() {
    let dir = tempfile::tempdir().expect("tmp");
    let path = path_in(&dir, "Novel");
    let b = shared_bundle();
    write_bundle(&path, SkribShape::ExplodedFolder, &b).expect("write");
    let root = crate::shape::folder_root(&path);
    std::fs::write(dir.path().join("outside.ron"), "(version: 1)").expect("write");
    let mut record = b.lineage.record.clone().expect("record");
    record.snapshots.push(SnapshotRef {
        fp: "../../outside".to_string(),
        generation: 9,
    });
    // And a text a snapshot's list names as a path is no text's name.
    let listed = root.join(pins_relpath(&record.head.fp));
    let mut list = std::fs::read_to_string(&listed).expect("the list of texts");
    list.push_str("../../../outside\n");
    std::fs::write(&listed, list).expect("write");
    std::fs::write(
        root.join(LINEAGE_FILE),
        ron::ser::to_string(&record).expect("ron"),
    )
    .expect("write");
    let read = load(&path);
    assert_eq!(read.snapshots.len(), 1, "only the real one");
    assert!(read.snapshots.keys().all(|k| is_fp(k)));
    assert!(read.texts.keys().all(|k| is_text_hash(k)));
}

#[cfg(unix)]
#[test]
fn a_lineage_file_that_is_a_link_is_not_read() {
    let dir = tempfile::tempdir().expect("tmp");
    let path = path_in(&dir, "Novel");
    let b = shared_bundle();
    write_bundle(&path, SkribShape::ExplodedFolder, &b).expect("write");
    let root = crate::shape::folder_root(&path);
    let elsewhere = dir.path().join("elsewhere.ron");
    std::fs::rename(root.join(LINEAGE_FILE), &elsewhere).expect("move");
    std::os::unix::fs::symlink(&elsewhere, root.join(LINEAGE_FILE)).expect("link");
    let read = load(&path);
    assert_eq!(read.record, None);
    assert_eq!(read.unread_record, None);
    assert!(load_record(&path).is_none());
}

#[test]
fn every_lineage_path_is_modelled_and_nothing_else_under_it_is() {
    use crate::carry::is_modelled;
    assert!(is_modelled(LINEAGE_FILE));
    assert!(is_modelled(&snapshot_relpath(&fp(1))));
    assert!(!is_modelled("lineage/notes.txt"));
    assert!(!is_modelled("lineage/deeper/state.ron"));
    // So none of it is carried as a file this build does not know, which would
    // put it in the content fingerprint.
    let dir = tempfile::tempdir().expect("tmp");
    for shape in [SkribShape::ZipFile, SkribShape::ExplodedFolder] {
        let path = path_in(&dir, &format!("Novel-{shape:?}.skrib"));
        write_bundle(&path, shape, &shared_bundle()).expect("write");
        let back = read_bundle(&path).expect("read");
        assert!(
            back.carried.is_empty(),
            "{shape:?}: {:?}",
            back.carried.keys()
        );
        assert!(crate::carry::load(&path).expect("carry").is_empty());
    }
}

// ── The base ─────────────────────────────────────────────────────────────────

/// Mine and a copy written of it, each then changed: the snapshot the copy was
/// written with is the base, whichever file is asked first.
#[test]
fn the_base_of_two_changed_copies_is_the_snapshot_the_copy_was_written_with() {
    let mut mine = bundle();
    let shared_state = state_fingerprint(&mine);
    mine.lineage.stamp(&shared_state, T0);
    // The copy holds the mark and the snapshot; mine does not.
    let mut other = mine.clone();
    let as_written = other.clone();
    other.lineage.share(&as_written, "the laptop", T0);
    let original = as_written
        .binders
        .iter()
        .flat_map(|b| &b.items)
        .find_map(|i| i.prose.values().next())
        .expect("prose")
        .clone();

    edit(&mut mine, "Mine, changed.\n");
    let mine_fp = state_fingerprint(&mine);
    mine.lineage.stamp(&mine_fp, T0);
    edit(&mut other, "The other, changed.\n");
    let other_fp = state_fingerprint(&other);
    other.lineage.stamp(&other_fp, T0);

    for (a, a_fp, b, b_fp, from) in [
        (&mine, &mine_fp, &other, &other_fp, Side::Other),
        (&other, &other_fp, &mine, &mine_fp, Side::Mine),
    ] {
        let base = base(a, a_fp, b, b_fp);
        assert_eq!(base.kind, BaseKind::Snapshot);
        assert_eq!(
            base.newest_common.as_ref().map(|c| c.fp.clone()),
            Some(shared_state.clone())
        );
        let snapshot = base.snapshot.expect("snapshot");
        assert_eq!(snapshot.state.fp, shared_state);
        assert_eq!(snapshot.from, from);
        let restored = snapshot.snapshot.to_bundle(&snapshot.texts);
        assert!(restored.missing.is_empty(), "{:?}", restored.missing);
        assert_eq!(
            state_fingerprint(&restored.bundle),
            shared_state,
            "the snapshot, made a bundle again, is the state it names"
        );
        assert!(
            restored
                .bundle
                .binders
                .iter()
                .flat_map(|b| &b.items)
                .any(|i| i.prose.values().any(|t| *t == original)),
            "with the text as it was"
        );
    }
}

/// The state the two lines parted at has no snapshot; an earlier one has. The
/// earlier one is no base: merged over it, whatever one side undid since would
/// be put back from the other.
#[test]
fn a_snapshot_from_before_the_lines_parted_is_no_base() {
    let mut mine = bundle();
    let first = state_fingerprint(&mine);
    mine.lineage.stamp(&first, T0);
    let as_written = mine.clone();
    mine.lineage.share(&as_written, "", T0);
    edit(&mut mine, "A second state, never shared.\n");
    let second = state_fingerprint(&mine);
    mine.lineage.stamp(&second, T0);
    let mut other = mine.clone();
    edit(&mut mine, "Mine.\n");
    let mine_fp = state_fingerprint(&mine);
    mine.lineage.stamp(&mine_fp, T0);
    edit(&mut other, "Other.\n");
    let other_fp = state_fingerprint(&other);
    other.lineage.stamp(&other_fp, T0);

    assert!(mine.lineage.snapshot(&first).is_some(), "the fixture");
    let base = base(&mine, &mine_fp, &other, &other_fp);
    assert_eq!(base.newest_common.map(|c| c.fp), Some(second));
    assert_eq!(base.snapshot, None);
    assert_eq!(base.kind, BaseKind::None);
}

#[test]
fn with_no_snapshot_each_text_falls_back_to_the_version_both_histories_hold() {
    let now = chrono::DateTime::parse_from_rfc3339(T0)
        .unwrap()
        .with_timezone(&chrono::Utc);
    let mut mine = bundle();
    crate::history::record(&mut mine, now);
    let common = mine.history.entries.clone();
    let mut other = mine.clone();

    let later = now + chrono::Duration::hours(1);
    edit(&mut mine, "Mine.\n");
    crate::history::record(&mut mine, later);
    edit(&mut other, "Other.\n");
    crate::history::record(&mut other, later);

    let (mine_fp, other_fp) = (state_fingerprint(&mine), state_fingerprint(&other));
    let base = base(&mine, &mine_fp, &other, &other_fp);
    assert_eq!(base.kind, BaseKind::TextHistory);
    assert!(base.snapshot.is_none());
    // The one text both changed has later versions on both sides, and nothing
    // here says when the two parted: it has no base (see `text_bases`). Every
    // other text is untouched on both sides, and its newest version is its base.
    let changed = mine
        .history
        .entries
        .last()
        .map(|e| {
            (
                e.item_uid,
                crate::slug::prose_kind(&e.role).unwrap().to_string(),
            )
        })
        .unwrap();
    assert_eq!(base.texts.len(), common.len() - 1);
    for entry in &common {
        let key = (
            entry.item_uid,
            crate::slug::prose_kind(&entry.role).unwrap().to_string(),
        );
        let expected = (key != changed).then_some(entry.hash.as_str());
        assert_eq!(base.texts.get(&key).map(|t| t.hash.as_str()), expected);
    }

    // The same two, when each record shows that the later version is of a
    // state that came after the two parted: the text both changed has the
    // version it then had as its base.
    let after: BTreeSet<String> = [later.to_rfc3339()].into();
    let base = text_bases(&mine.history, &other.history, &after, &after);
    assert_eq!(base.len(), common.len());
    let original = common
        .iter()
        .find(|e| {
            (
                e.item_uid,
                crate::slug::prose_kind(&e.role).unwrap().to_string(),
            ) == changed
        })
        .unwrap();
    assert_eq!(base[&changed].hash, original.hash);

    // Nothing in common at all.
    let mut bare_mine = bundle();
    let mut bare_other = bundle();
    edit(&mut bare_mine, "Mine.\n");
    edit(&mut bare_other, "Other.\n");
    let base = super::base(
        &bare_mine,
        &state_fingerprint(&bare_mine),
        &bare_other,
        &state_fingerprint(&bare_other),
    );
    assert_eq!(base.kind, BaseKind::None);
}

/// A text the snapshot names and neither copy holds any more has no base; the
/// rest of the state has.
#[test]
fn a_text_whose_base_is_gone_is_reported_missing_and_the_rest_is_restored() {
    let b = shared_bundle();
    let snapshot = b
        .lineage
        .snapshot(&b.lineage.record.as_ref().unwrap().head.fp)
        .expect("snapshot");
    let mut texts = b.lineage.texts.clone();
    let dropped = texts.keys().next().expect("a text").clone();
    texts.remove(&dropped);
    let restored = snapshot.to_bundle(&texts);
    assert_eq!(restored.missing, BTreeSet::from([dropped]));
    assert_eq!(restored.bundle.tags, b.tags);
    assert_eq!(restored.bundle.manifest, b.manifest);
}

// ── How much differs ─────────────────────────────────────────────────────────

#[test]
fn the_outline_counts_texts_and_items_that_differ_and_no_row_id() {
    let base = bundle();
    let outline = Outline::of(&base);
    assert!(!outline.texts.is_empty() && !outline.items.is_empty());
    assert_eq!(outline.differences(&outline), Differences::default());

    let mut edited = base.clone();
    edit(&mut edited, "Another text.\n");
    assert_eq!(
        Outline::of(&edited).differences(&outline),
        Differences { texts: 1, items: 0 }
    );

    let mut retitled = base.clone();
    retitled.binders[0].items[0]
        .item
        .title
        .push_str(" (revised)");
    assert_eq!(
        Outline::of(&retitled).differences(&outline),
        Differences { texts: 0, items: 1 }
    );

    // Every row renumbered, as a load renumbers them: nothing differs.
    let dir = tempfile::tempdir().expect("tmp");
    let path = path_in(&dir, "Novel.skrib");
    write_bundle(&path, SkribShape::ZipFile, &base).expect("write");
    let reread = read_bundle(&path).expect("read");
    assert_eq!(
        Outline::of(&reread).differences(&outline),
        Differences::default()
    );

    // An item removed counts once, with each of its texts.
    let mut shorter = base.clone();
    let gone = shorter.binders[0].items.pop().expect("an item");
    let d = Outline::of(&shorter).differences(&outline);
    assert_eq!(d.items, 1);
    assert_eq!(d.texts, gone.prose.len() as u64);
}

// ── Going back, and what a line forgets ──────────────────────────────────────

/// A copy is made at state 2. I then go back to how the project read at state 1,
/// on purpose; the copy goes on to 3. The copy knows state 1, from before it was
/// made: that does not make it a later state of what I have now.
#[test]
fn going_back_to_a_state_from_before_the_copy_is_a_change_of_mine() {
    let mine = line(&[1, 2, 1]);
    let other = line(&[1, 2, 3]);
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let related = relate(&copy(a, &a.head.fp), &copy(b, &b.head.fp));
        assert_eq!(related.relation, Relation::BothChanged);
        assert_eq!(
            related.common,
            Some(Ancestor {
                fp: fp(2),
                generation: 2,
                at: String::new(),
            }),
            "since the state the copy was made of"
        );
    }
}

/// Typing a word and taking it out again leaves the state the copy was made of:
/// nothing changed here.
#[test]
fn coming_back_to_the_state_the_copy_was_made_of_is_no_change() {
    let mine = line(&[1, 2, 9, 2]);
    let other = line(&[1, 2, 3]);
    assert_eq!(relation(&mine, &other), Relation::OtherIsNewer);
    assert_eq!(relation(&other, &mine), Relation::MineIsNewer);
}

/// I went back to state 1 and on to 4. The newest state both lines were in is
/// the one they parted at, 2, and not 1 for my having been there later.
#[test]
fn the_newest_common_state_is_where_the_lines_parted() {
    let mine = line(&[1, 2, 1, 4]);
    let other = line(&[1, 2, 3]);
    let related = relate(&copy(&mine, &mine.head.fp), &copy(&other, &other.head.fp));
    assert_eq!(related.relation, Relation::BothChanged);
    assert_eq!(related.common.map(|c| c.fp), Some(fp(2)));
}

/// The same, on bundles: the snapshot the copy holds of state 1 is not the base
/// when the lines parted at 2.
#[test]
fn the_base_is_never_a_state_from_before_the_lines_parted() {
    let mut mine = bundle();
    let one = state_fingerprint(&mine);
    mine.lineage.stamp(&one, T0);
    let as_written = mine.clone();
    mine.lineage.share(&as_written, "", T0);
    let first_text = as_written
        .binders
        .iter()
        .flat_map(|b| &b.items)
        .find_map(|i| i.prose.values().next())
        .expect("prose")
        .clone();
    edit(&mut mine, "Two.\n");
    let two = state_fingerprint(&mine);
    mine.lineage.stamp(&two, T0);
    let mut other = mine.clone();
    // Mine goes back to one, then on.
    edit(&mut mine, &first_text);
    assert_eq!(state_fingerprint(&mine), one);
    mine.lineage.stamp(&one, T0);
    edit(&mut mine, "Four.\n");
    let four = state_fingerprint(&mine);
    mine.lineage.stamp(&four, T0);
    edit(&mut other, "Three.\n");
    let three = state_fingerprint(&other);
    other.lineage.stamp(&three, T0);

    let base = base(&mine, &four, &other, &three);
    assert_eq!(base.newest_common.map(|c| c.fp), Some(two));
    assert_eq!(
        base.snapshot, None,
        "state one has a snapshot and is no base"
    );
}

/// The project a copy was written from marks the state too. Long after its
/// ancestry forgot it, the copy held by the other side still gives the base:
/// the mark says the state is one this line was in.
#[test]
fn the_copy_s_snapshot_is_the_base_long_after_the_project_forgot_the_state() {
    let mut mine = bundle();
    let shared_state = state_fingerprint(&mine);
    mine.lineage.stamp(&shared_state, T0);
    assert!(mine.lineage.mark_copied_out("the laptop", T0));
    let mut other = mine.clone();
    let as_written = other.clone();
    other.lineage.share(&as_written, "the laptop", T0);
    assert!(mine.lineage.snapshots.is_empty(), "only the copy holds it");

    let record = mine.lineage.record.as_mut().expect("record");
    for n in 0..(ANCESTRY_CAP as u32 + 50) {
        record.advance(&fp(1000 + n), T0);
    }
    assert!(!record.ancestry.iter().any(|a| a.fp == shared_state));
    edit(&mut mine, "Mine, a thousand saves later.\n");
    let mine_fp = state_fingerprint(&mine);
    mine.lineage.stamp(&mine_fp, T0);

    // The copy, unchanged, is an earlier state of mine.
    assert_eq!(
        relate(&Copy::of(&mine, &mine_fp), &Copy::of(&other, &shared_state)).relation,
        Relation::MineIsNewer
    );
    // Changed, both changed, and the base is the snapshot it carries.
    edit(&mut other, "The other, changed.\n");
    let other_fp = state_fingerprint(&other);
    other.lineage.stamp(&other_fp, T0);
    assert_eq!(
        relate(&Copy::of(&mine, &mine_fp), &Copy::of(&other, &other_fp)).relation,
        Relation::BothChanged
    );
    let base = base(&mine, &mine_fp, &other, &other_fp);
    let snapshot = base.snapshot.expect("the copy's snapshot");
    assert_eq!(snapshot.state.fp, shared_state);
    assert_eq!(snapshot.from, Side::Other);
}

/// Without the mark, the same project has nothing left to say the copy came
/// from it.
#[test]
fn a_project_that_never_marked_the_copy_forgets_it() {
    let mut mine = line(&[1]);
    let mut other = mine.clone();
    other.mark_shared("the laptop", T0, true);
    for n in 0..(ANCESTRY_CAP as u32 + 50) {
        mine.advance(&fp(1000 + n), T0);
    }
    assert_eq!(relation(&mine, &other), Relation::NoCommonState);
}

#[test]
fn a_file_says_whether_it_is_the_copy_or_the_project_it_was_written_from() {
    let mut project = line(&[1, 2]);
    assert!(!project.is_copy(), "a project never copied");
    project.mark_shared("the laptop", T0, false);
    let mut copy = project.clone();
    copy.mark_shared("the laptop", T0, true);
    assert!(!project.is_copy());
    assert!(copy.is_copy());
    // Worked on, it is still the copy.
    copy.advance(&fp(3), T0);
    assert!(copy.is_copy());
    // A copy written from it makes it a project copies are written from.
    copy.mark_shared("a second one", T0, false);
    assert!(!copy.is_copy());
}

// ── The name of a state ──────────────────────────────────────────────────────

/// The name `state_fingerprint` gives the project in
/// `tests/fixtures/named-state.skrib`, a file written once and never again.
///
/// **If this fails, every state of every project has been renamed**, and two
/// computers on two builds will read every pair of copies as changed on both
/// sides. A field was added to the bundle with a default that is not an empty
/// value, a field was renamed, or what is left out of a name changed. Either
/// make the name what it was (see `crate::canon`), or raise [`NAMING_SCHEME`]
/// and then, and only then, change the name below.
#[test]
fn the_name_of_a_state_is_the_same_on_every_build() {
    const NAME: &str = "80798a607d2e206dc82fdad84b07ce88";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/named-state.skrib")
        .to_string_lossy()
        .into_owned();
    let read = read_bundle(&path).expect("the fixture reads");
    assert_eq!(NAMING_SCHEME, 1, "the name below is the first scheme's");
    assert_eq!(state_fingerprint(&read), NAME);
    // The file's own record, written by the build that made it, says the same.
    let record = read.lineage.record.expect("the fixture has a record");
    assert_eq!(record.scheme, 1);
    assert_eq!(record.head.fp, NAME);
}

#[test]
fn the_version_of_the_format_is_no_part_of_a_state_s_name() {
    let b = bundle();
    let mut later = b.clone();
    later.manifest.format_version += 7;
    later.manifest.format_min_read_version = Some(b.manifest.format_version + 3);
    assert_eq!(state_fingerprint(&b), state_fingerprint(&later));
}

/// A record whose names were made by a later scheme is carried as a later
/// layout is. One of an earlier scheme is dropped with its snapshots. Either
/// way the copy is compared as one with no record, never by names that mean
/// something else here.
#[test]
fn a_record_under_another_naming_scheme_is_not_read() {
    for (scheme, carried) in [(NAMING_SCHEME + 1, true), (NAMING_SCHEME - 1, false)] {
        let dir = tempfile::tempdir().expect("tmp");
        let path = path_in(&dir, "Novel.skrib");
        let mut b = shared_bundle();
        let state = state_fingerprint(&b);
        let mut record = b.lineage.record.take().expect("record");
        record.scheme = scheme;
        // Under that scheme, the head has another name for this content.
        record.head.fp = fp(424242);
        let text = ron::ser::to_string(&record).expect("ron");
        b.lineage.unread_record = Some(text.clone());
        write_bundle(&path, SkribShape::ZipFile, &b).expect("write");

        let back = read_bundle(&path).expect("read");
        assert_eq!(back.lineage.record, None, "scheme {scheme}");
        assert_eq!(back.lineage.unread_record.is_some(), carried);
        assert_eq!(back.lineage.snapshots.is_empty(), !carried);
        assert!(load_record(&path).is_none());
        // Against a line that knows this content: an earlier state of it, and
        // not "changed since the head", which is what reading the head would say.
        let mut mine = Record::begin(&state, T0);
        mine.advance(&fp(5), T0);
        let me = Copy {
            unique_id: &back.manifest.work.unique_id,
            fp: &mine.head.fp,
            record: Some(&mine),
            lost: false,
        };
        assert_eq!(
            relate(&me, &Copy::of(&back, &state)).relation,
            Relation::MineIsNewer,
            "scheme {scheme}"
        );
    }
}

// ── What a file can lie about ────────────────────────────────────────────────

/// A text is found by its file's name. One whose content is not what the name
/// says is not the text the snapshot means: it has no base.
#[test]
fn a_text_that_does_not_hash_to_its_name_is_no_base() {
    let dir = tempfile::tempdir().expect("tmp");
    let path = path_in(&dir, "Copy");
    let mut other = shared_bundle();
    let shared_state = state_fingerprint(&other);
    write_bundle(&path, SkribShape::ExplodedFolder, &other).expect("write");
    let root = crate::shape::folder_root(&path);
    let hash = other
        .lineage
        .texts
        .keys()
        .next()
        .expect("a pinned text")
        .clone();
    std::fs::write(root.join(blob_relpath(&hash)), "Not what was written.\n").expect("tamper");

    let read = load(&path);
    assert!(!read.texts.contains_key(&hash), "not pinned as that text");
    assert_eq!(read.texts.len(), other.lineage.texts.len() - 1);

    // And through a bundle whose history holds the same lie.
    let mut mine = other.clone();
    mine.lineage.mark_copied_out("", T0);
    mine.lineage.snapshots.clear();
    mine.lineage.pins.clear();
    mine.lineage.texts.clear();
    other.lineage = read;
    other
        .history
        .blobs
        .insert(hash.clone(), "Not what was written.\n".to_string());
    edit(&mut mine, "Mine.\n");
    let mine_fp = state_fingerprint(&mine);
    mine.lineage.stamp(&mine_fp, T0);
    edit(&mut other, "Other.\n");
    let other_fp = state_fingerprint(&other);
    other.lineage.stamp(&other_fp, T0);
    let base = base(&mine, &mine_fp, &other, &other_fp);
    let snapshot = base.snapshot.expect("the snapshot is still the base");
    assert_eq!(snapshot.state.fp, shared_state);
    assert!(!snapshot.texts.contains_key(&hash));
    let restored = snapshot.snapshot.to_bundle(&snapshot.texts);
    assert_eq!(restored.missing, [hash].into_iter().collect());
}

#[test]
fn a_version_both_histories_name_is_a_base_only_if_it_is_that_version() {
    let now = chrono::DateTime::parse_from_rfc3339(T0)
        .unwrap()
        .with_timezone(&chrono::Utc);
    let mut mine = bundle();
    crate::history::record(&mut mine, now);
    let mut other = mine.clone();
    assert!(!text_bases(&mine.history, &other.history, &none(), &none()).is_empty());
    for log in [&mut mine.history, &mut other.history] {
        for text in log.blobs.values_mut() {
            *text = "Something else.\n".to_string();
        }
    }
    assert!(text_bases(&mine.history, &other.history, &none(), &none()).is_empty());
}

/// A version one file keeps as another line's was never held by it: the two
/// files do not share it, whichever of them marks it.
#[test]
fn a_version_kept_as_another_lines_is_no_version_two_files_share() {
    let now = chrono::DateTime::parse_from_rfc3339(T0)
        .unwrap()
        .with_timezone(&chrono::Utc);
    let mine = {
        let mut mine = bundle();
        crate::history::record(&mut mine, now);
        mine
    };
    let other = mine.clone();
    assert!(!text_bases(&mine.history, &other.history, &none(), &none()).is_empty());
    for marked_in_mine in [true, false] {
        let (mut m, mut o) = (mine.history.clone(), other.history.clone());
        let log = if marked_in_mine { &mut m } else { &mut o };
        for entry in &mut log.entries {
            entry.another_line = true;
        }
        assert!(
            text_bases(&m, &o, &none(), &none()).is_empty(),
            "marked in mine: {marked_in_mine}"
        );
    }
}

/// A write that goes on from the lineage a session left keeps that lineage
/// whole, and takes from the file found only what is of states it knows.
#[test]
fn going_on_from_the_sessions_lineage_keeps_it_whole() {
    let mut own = bundle();
    let state = state_fingerprint(&own);
    own.lineage.stamp(&state, T0);
    let shared = own.clone();
    own.lineage.share(&shared, "the laptop", T0);
    assert!(own.lineage.snapshot(&state).is_some());

    // The file found: the project the copy was written from, a later state of
    // another line, holding no snapshot.
    let mut found = bundle();
    found.lineage.stamp(&state, T0);
    found.lineage.mark_copied_out("the laptop", T0);
    edit(&mut found, "Written at the desk.\n");
    let desk = state_fingerprint(&found);
    found.lineage.stamp(&desk, T0);

    let kept = Lineage::on_own_line(&own.lineage, &found.lineage);
    assert_eq!(kept.record, own.lineage.record);
    assert!(kept.snapshot(&state).is_some(), "the snapshot is gone");
    assert_eq!(kept.texts, own.lineage.texts);
    assert!(kept.record.as_ref().unwrap().generation_of(&desk).is_none());

    // A snapshot and a mark the file holds of a state the session knows are
    // taken in; nothing of a state it does not know is.
    let mut later = found.clone();
    let desk_bundle = later.clone();
    later.lineage.share(&desk_bundle, "a stick", T0);
    let mut own_without = own.lineage.clone();
    own_without.snapshots.clear();
    own_without.pins.clear();
    own_without.texts.clear();
    if let Some(record) = own_without.record.as_mut() {
        record.snapshots.clear();
        record.shared.clear();
    }
    let mut found_with = later.lineage.clone();
    found_with.snapshots.insert(
        state.clone(),
        own.lineage.snapshots.get(&state).cloned().unwrap(),
    );
    found_with.pins.insert(
        state.clone(),
        own.lineage.pins.get(&state).cloned().unwrap(),
    );
    for (hash, text) in &own.lineage.texts {
        found_with.texts.insert(hash.clone(), text.clone());
    }
    found_with
        .record
        .as_mut()
        .unwrap()
        .snapshots
        .push(SnapshotRef {
            fp: state.clone(),
            generation: 1,
        });
    let kept = Lineage::on_own_line(&own_without, &found_with);
    let record = kept.record.as_ref().unwrap();
    assert!(kept.snapshot(&state).is_some());
    assert!(kept.snapshot(&desk).is_none());
    assert_eq!(
        record.shared_mark(&state).map(|s| s.label.as_str()),
        Some("the laptop")
    );
    assert!(record.shared_mark(&desk).is_none());
}

// ── A record that was lost ───────────────────────────────────────────────────

/// `lineage.ron` is damaged, or gone. The snapshots beside it are of states
/// this line was in: they stay, with the texts they pin, and the line does not
/// start again below them.
#[test]
fn a_lost_record_keeps_its_snapshots_and_does_not_start_again_below_them() {
    for (shape, damage) in [
        (SkribShape::ExplodedFolder, Some("not ron at all")),
        (SkribShape::ExplodedFolder, None),
        (SkribShape::ZipFile, Some("(version: 1, head: (fp: ")),
    ] {
        let dir = tempfile::tempdir().expect("tmp");
        let path = path_in(&dir, "Novel.skrib");
        let mut b = shared_bundle();
        let shared_state = state_fingerprint(&b);
        // The shared state is three states in.
        {
            let record = b.lineage.record.as_mut().expect("record");
            record.head.generation = 3;
            record.shared[0].generation = 3;
            record.snapshots[0].generation = 3;
        }
        let as_written = b.clone();
        b.lineage.snapshots.clear();
        b.lineage.share(&as_written, "the laptop", T0);
        let whole = b.lineage.clone();
        write_bundle(&path, shape, &b).expect("write");
        match (shape, damage) {
            (SkribShape::ExplodedFolder, Some(text)) => {
                std::fs::write(crate::shape::folder_root(&path).join(LINEAGE_FILE), text)
                    .expect("damage");
            }
            (SkribShape::ExplodedFolder, None) => {
                std::fs::remove_file(crate::shape::folder_root(&path).join(LINEAGE_FILE))
                    .expect("remove");
            }
            (_, text) => {
                let mut damaged = b.clone();
                damaged.lineage.record = None;
                damaged.lineage.unread_record = text.map(str::to_string);
                write_bundle(&path, shape, &damaged).expect("write");
            }
        }

        let mut back = read_bundle(&path).expect("the project still opens");
        assert_eq!(back.lineage.record, None, "{shape:?} {damage:?}");
        assert_eq!(back.lineage.unread_record, None);
        assert_eq!(
            back.lineage.snapshots, whole.snapshots,
            "the snapshot stays"
        );
        assert_eq!(back.lineage.texts, whole.texts, "and its texts");

        // The next save.
        edit(&mut back, "Written after the record was lost.\n");
        let next = state_fingerprint(&back);
        assert!(back.lineage.stamp(&next, T0));
        let record = back.lineage.record.clone().expect("a record again");
        assert_eq!(record.head.generation, 4, "above the snapshot's");
        assert_eq!(record.snapshots.len(), 1);
        assert_eq!(record.generation_of(&shared_state), Some(3));
        write_bundle(&path, shape, &back).expect("write");
        let after = load(&path);
        assert_eq!(
            after.snapshots, whole.snapshots,
            "{shape:?}: kept by the save"
        );
        assert_eq!(after.texts, whole.texts);
        // A copy made of the shared state and changed elsewhere still finds it.
        let mut copy_record = whole.record.clone().expect("record");
        copy_record.advance(&fp(77), T0);
        assert_eq!(
            relate(
                &copy(&record, &record.head.fp),
                &copy(&copy_record, &copy_record.head.fp)
            )
            .common
            .map(|c| c.fp),
            Some(shared_state.clone())
        );
        // Another took this line in at a state the lost record named: the shared state
        // is the latest the two still name in common, and is not said to be the last.
        let mut lost = whole.record.clone().expect("record");
        lost.advance(&fp(88), T0);
        copy_record.take_in(&lost, &fp(99), T0);
        let (latest, whole) = latest_of(&record, &copy_record);
        assert_eq!((latest.len(), whole), (1, false));
    }
}

// ── What a save reads ────────────────────────────────────────────────────────

/// The record is read and written by every save. What a snapshot names is a
/// list of thousands for a novel, and is beside the snapshot instead.
#[test]
fn the_record_does_not_list_the_texts_its_snapshots_name() {
    for shape in [SkribShape::ZipFile, SkribShape::ExplodedFolder] {
        let dir = tempfile::tempdir().expect("tmp");
        let path = path_in(&dir, "Novel");
        let b = shared_bundle();
        let state = state_fingerprint(&b);
        let named = b
            .lineage
            .pins
            .get(&state)
            .expect("the snapshot's texts")
            .clone();
        assert!(!named.is_empty());
        write_bundle(&path, SkribShape::ExplodedFolder, &b).expect("write");
        let root = crate::shape::folder_root(&path);
        let record = std::fs::read_to_string(root.join(LINEAGE_FILE)).expect("record");
        for hash in &named {
            assert!(!record.contains(hash.as_str()), "{record}");
        }
        let list = std::fs::read_to_string(root.join(pins_relpath(&state))).expect("list");
        assert_eq!(
            list.lines().map(str::to_string).collect::<BTreeSet<_>>(),
            named
        );
        // A snapshot that lost its list still pins what its own head names.
        let other = path_in(&dir, "Other.skrib");
        write_bundle(&other, shape, &b).expect("write");
        if shape == SkribShape::ExplodedFolder {
            std::fs::remove_file(crate::shape::folder_root(&other).join(pins_relpath(&state)))
                .expect("remove");
        }
        let read = load(&other);
        assert_eq!(read.pins.get(&state), Some(&named), "{shape:?}");
        assert_eq!(read.texts, b.lineage.texts, "{shape:?}");
    }
}

#[test]
fn the_record_alone_is_read_without_the_rest() {
    for shape in [SkribShape::ZipFile, SkribShape::ExplodedFolder] {
        let dir = tempfile::tempdir().expect("tmp");
        let path = path_in(&dir, "Novel.skrib");
        let b = shared_bundle();
        write_bundle(&path, shape, &b).expect("write");
        assert_eq!(load_record(&path), b.lineage.record, "{shape:?}");
        assert!(load_record(&path).expect("record").is_copy());
    }
    assert_eq!(load_record("/no/such/file.skrib"), None);
}

// ── What a second look found ─────────────────────────────────────────────────

/// The two parted at state 2. The copy was then put back to how the project
/// read at state 1; I did nothing since. The copy's present state is one it
/// reached after the fork, on purpose, and mine is the fork itself: the copy is
/// the later state, and nothing of mine is lost in taking it. It is not "both
/// changed": only one side made a change since the two were one. (Had I gone
/// on as well, it would be; see
/// `going_back_to_a_state_from_before_the_copy_is_a_change_of_mine`.)
#[test]
fn a_copy_that_went_back_after_the_fork_while_i_did_nothing_is_the_later_state() {
    let desk = line(&[1, 2]);
    let laptop = line(&[1, 2, 1]);
    assert_eq!(relation(&desk, &laptop), Relation::OtherIsNewer);
    assert_eq!(relation(&laptop, &desk), Relation::MineIsNewer);
}

/// A snapshot is found by the name of its file. One that holds another state
/// than its name says is not the state two copies left.
#[test]
fn a_snapshot_that_is_not_the_state_its_name_says_is_no_base() {
    let shared = shared_bundle();
    let state = shared.lineage.record.as_ref().unwrap().head.fp.clone();
    assert!(shared.lineage.snapshot(&state).is_some(), "the fixture");
    assert_eq!(
        Snapshot::of(&bundle()).name(),
        state_fingerprint(&bundle()),
        "a snapshot has the name of the state it was made of"
    );
    let as_found = shared.lineage.snapshots[&state].clone();

    // Another body under the same head: the snapshot of an edited project.
    let mut edited = bundle();
    edit(&mut edited, "Never what both started from.\n");
    let mut elsewhere = edited.clone();
    let edited_state = state_fingerprint(&edited);
    elsewhere.lineage.stamp(&edited_state, T0);
    elsewhere.lineage.share(&edited, "", T0);
    let another_body = elsewhere.lineage.snapshots[&edited_state].replace(&edited_state, &state);
    // A head that names another state, and one named under another scheme.
    let another_name = as_found.replacen(&state, &fp(7), 1);
    let another_scheme = as_found.replacen(
        &format!("scheme:{NAMING_SCHEME}"),
        &format!("scheme:{}", NAMING_SCHEME + 1),
        1,
    );
    for (what, tampered) in [
        ("body", another_body),
        ("name", another_name),
        ("scheme", another_scheme),
    ] {
        assert_ne!(tampered, as_found, "{what}: the fixture");
        let mut other = shared.clone();
        other.lineage.snapshots.insert(state.clone(), tampered);
        assert_eq!(other.lineage.snapshot(&state), None, "{what}");

        // And so it is no base: both changed since `state`, and the only
        // snapshot of it is that one.
        let mut mine = shared.clone();
        mine.lineage.snapshots.clear();
        edit(&mut mine, "Mine.\n");
        let mine_fp = state_fingerprint(&mine);
        mine.lineage.stamp(&mine_fp, T0);
        edit(&mut other, "Other.\n");
        let other_fp = state_fingerprint(&other);
        other.lineage.stamp(&other_fp, T0);
        let base = base(&mine, &mine_fp, &other, &other_fp);
        assert_eq!(base.newest_common.map(|c| c.fp), Some(state.clone()));
        assert_eq!(base.snapshot, None, "{what}");
    }
}

fn none() -> BTreeSet<String> {
    BTreeSet::new()
}

/// The moments of states that came after the lines parted.
fn moments(at: &[&str]) -> BTreeSet<String> {
    at.iter().map(|at| at.to_string()).collect()
}

fn version(at: &str, hash: &str) -> crate::history::HistoryEntry {
    crate::history::HistoryEntry {
        at: at.to_string(),
        item_uid: uuid::Uuid::from_u128(1),
        role: common::entities::ContentRole::SceneText,
        hash: hash.to_string(),
        bytes: 0,
        thinned_away: 0,
        another_line: false,
    }
}

/// A log of one text's versions, each `(moment, text)`.
fn log(versions: &[(&str, &str)]) -> HistoryLog {
    let mut log = HistoryLog::default();
    for (at, text) in versions {
        let hash = text_hash(text);
        log.entries.push(version(at, &hash));
        log.blobs.insert(hash, text.to_string());
    }
    log
}

const MON: &str = "2026-08-03T09:00:00+00:00";
const TUE: &str = "2026-08-04T09:00:00+00:00";
/// When the copy was written.
const WED: &str = "2026-08-05T09:00:00+00:00";
const THU: &str = "2026-08-06T09:00:00+00:00";
const FRI: &str = "2026-08-07T09:00:00+00:00";

/// The text read "first" on Monday and "second" on Tuesday; the copy was made
/// on Wednesday. One log has since lost Tuesday's version to thinning. The
/// newest version the two still share is Monday's, which is not what the text
/// read when they parted: taken as the base, "second" would count as a change
/// one side made.
#[test]
fn a_version_from_before_the_lines_parted_is_no_base_of_a_text() {
    let whole = log(&[(MON, "first"), (TUE, "second"), (FRI, "theirs")]);
    let thinned = log(&[(MON, "first"), (THU, "mine")]);
    // What each record says came after the parting: the state saved on
    // Thursday here, the one saved on Friday there. Tuesday's is of neither.
    let (thu, fri) = (moments(&[THU]), moments(&[FRI]));
    for (a, b, a_after, b_after) in [
        (&thinned, &whole, &thu, &fri),
        (&whole, &thinned, &fri, &thu),
    ] {
        assert!(text_bases(a, b, a_after, b_after).is_empty());
        assert!(text_bases(a, b, &none(), &none()).is_empty());
    }

    // With Tuesday's version still in both, it is the base.
    let mine = log(&[(MON, "first"), (TUE, "second"), (THU, "mine")]);
    for (a, b, a_after, b_after) in [(&mine, &whole, &thu, &fri), (&whole, &mine, &fri, &thu)] {
        let bases = text_bases(a, b, a_after, b_after);
        assert_eq!(bases.len(), 1);
        assert_eq!(bases.values().next().unwrap().text, "second");
        // Unless no record says that Thursday's and Friday's versions are of
        // states from after the parting: they could as well be from before.
        assert!(text_bases(a, b, &none(), &none()).is_empty());
        // One side's word is not enough.
        assert!(text_bases(a, b, a_after, &none()).is_empty());
        assert!(text_bases(a, b, &none(), b_after).is_empty());
    }

    // A side that has not touched the text since needs no record: its newest
    // version is the one the text had when the two parted.
    let untouched = log(&[(MON, "first"), (TUE, "second")]);
    for (a, b) in [(&untouched, &whole), (&whole, &untouched)] {
        let bases = text_bases(a, b, &none(), &none());
        assert_eq!(bases.values().next().unwrap().text, "second");
    }

    // Both rewrote it more often than thinning is bound to keep: either log
    // may have lost what came between, and nothing shows it.
    let busy = |who: &str| {
        log(&[
            (MON, "first"),
            (THU, &format!("{who} 1")),
            (THU, &format!("{who} 2")),
            (FRI, &format!("{who} 3")),
        ])
    };
    let both = moments(&[THU, FRI]);
    assert!(text_bases(&busy("mine"), &busy("theirs"), &both, &both).is_empty());
}

/// A clock decides nothing. The version saved on Thursday is of a state from
/// before the parting, on a computer whose clock ran ahead: it reads as later
/// than the copy, written on Wednesday by the other's clock, and is still not
/// taken for a version from after it, because no state after the fork has its
/// moment.
#[test]
fn a_later_moment_alone_does_not_put_a_version_after_the_parting() {
    // Thursday's version was thinned out of `theirs`, so Monday's is the
    // newest the two share; in truth both had "second" when they parted.
    let mine = log(&[(MON, "first"), (THU, "second"), (FRI, "mine")]);
    let theirs = log(&[(MON, "first"), (FRI, "theirs")]);
    let fri = moments(&[FRI]);
    for (a, b) in [(&mine, &theirs), (&theirs, &mine)] {
        assert!(text_bases(a, b, &fri, &fri).is_empty());
    }
}

/// The count that shows nothing was thinned away is a count of the newest
/// versions by their moments. A log that is not in that order (a clock set
/// back between two saves) is not counted in.
#[test]
fn a_log_out_of_the_order_of_its_moments_proves_nothing_about_thinning() {
    let theirs = log(&[
        (TUE, "second"),
        (THU, "theirs 1"),
        (THU, "theirs 2"),
        (FRI, "theirs 3"),
    ]);
    let after = moments(&[MON, THU, FRI]);
    let in_order = log(&[(TUE, "second"), (THU, "mine")]);
    assert_eq!(text_bases(&in_order, &theirs, &after, &after).len(), 1);
    // The same, saved by a clock set back to Monday.
    let set_back = log(&[(TUE, "second"), (MON, "mine")]);
    for (a, b) in [(&set_back, &theirs), (&theirs, &set_back)] {
        assert!(text_bases(a, b, &after, &after).is_empty());
    }
}

/// Which versions are from after the parting is read off the records: the
/// states each line came to after the fork, and the moment each was saved at.
#[test]
fn the_base_of_a_text_both_changed_needs_the_states_saved_since_on_record() {
    let at = |t: &str| {
        chrono::DateTime::parse_from_rfc3339(t)
            .unwrap()
            .with_timezone(&chrono::Utc)
    };
    let mut mine = bundle();
    crate::history::record(&mut mine, at(TUE));
    let state = state_fingerprint(&mine);
    mine.lineage.stamp(&state, TUE);
    let mut other = mine.clone();
    let as_written = other.clone();
    assert!(mine.lineage.mark_copied_out("the laptop", WED));
    other.lineage.share(&as_written, "the laptop", WED);
    // No snapshot survives: only the histories are left to compare against.
    other.lineage.snapshots.clear();

    edit(&mut mine, "Mine.\n");
    crate::history::record(&mut mine, at(THU));
    let mine_fp = state_fingerprint(&mine);
    mine.lineage.stamp(&mine_fp, THU);
    edit(&mut other, "Other.\n");
    crate::history::record(&mut other, at(FRI));
    let other_fp = state_fingerprint(&other);
    other.lineage.stamp(&other_fp, FRI);

    let changed = mine.history.entries.last().unwrap();
    let key = (
        changed.item_uid,
        crate::slug::prose_kind(&changed.role).unwrap().to_string(),
    );
    let base = base(&mine, &mine_fp, &other, &other_fp);
    assert_eq!(base.kind, BaseKind::TextHistory);
    let original = as_written
        .binders
        .iter()
        .flat_map(|b| &b.items)
        .find_map(|i| i.prose.values().next())
        .unwrap();
    assert_eq!(&base.texts[&key].text, original);
}

// ── Two lines brought together ───────────────────────────────────────────────

/// `mine` after it took `other` in and came to the state `to`.
fn merged(mine: &Record, other: &Record, to: u32) -> Record {
    let mut record = mine.clone();
    record.take_in(other, &fp(to), T0);
    record
}

#[test]
fn each_source_of_a_merge_is_an_earlier_state_of_the_merged_file() {
    let mine = line(&[1, 2, 3, 10, 11]);
    let other = line(&[1, 2, 3, 20]);
    let both = merged(&mine, &other, 30);
    assert_eq!(both.head.generation, 6, "later than either");
    for source in [&mine, &other] {
        assert_eq!(relation(&both, source), Relation::MineIsNewer);
        assert_eq!(relation(source, &both), Relation::OtherIsNewer);
    }
    // And so is any state either source was in: an older copy of the other
    // line, a copy with no record at all.
    let older = line(&[1, 2, 3]);
    assert_eq!(relation(&both, &older), Relation::MineIsNewer);
    for state in [20, 10, 3] {
        let state = fp(state);
        let bare = Copy {
            unique_id: "novel",
            fp: &state,
            record: None,
            lost: false,
        };
        assert_eq!(
            relate(&copy(&both, &both.head.fp), &bare).relation,
            Relation::MineIsNewer
        );
    }
}

#[test]
fn a_merge_that_changes_nothing_of_mine_still_puts_the_other_behind_it() {
    let mine = line(&[1, 2, 10]);
    let other = line(&[1, 2, 20]);
    let both = merged(&mine, &other, 10);
    assert_eq!(relation(&both, &other), Relation::MineIsNewer);
    assert_eq!(relation(&both, &mine), Relation::Identical);
}

#[test]
fn a_source_that_went_on_after_the_merge_changed_since_the_state_merged() {
    let mine = line(&[1, 2, 3, 10, 11]);
    let other = line(&[1, 2, 3, 20]);
    let both = merged(&mine, &other, 30);

    let mut other_went_on = other.clone();
    other_went_on.advance(&fp(21), T0);
    for (a, b) in [(&both, &other_went_on), (&other_went_on, &both)] {
        let related = relate(&copy(a, &a.head.fp), &copy(b, &b.head.fp));
        assert_eq!(related.relation, Relation::BothChanged);
        assert_eq!(related.common.map(|c| c.fp), Some(fp(20)));
    }

    let mut mine_went_on = mine.clone();
    mine_went_on.advance(&fp(12), T0);
    for (a, b) in [(&both, &mine_went_on), (&mine_went_on, &both)] {
        let related = relate(&copy(a, &a.head.fp), &copy(b, &b.head.fp));
        assert_eq!(related.relation, Relation::BothChanged);
        assert_eq!(related.common.map(|c| c.fp), Some(fp(11)));
    }
}

/// The other line goes on, after the merge, to a text that reads like a state
/// my line was in before the merge. My line was there on its own branch, not
/// since the state the two last shared: the other has changed, and is not an
/// earlier state of mine.
#[test]
fn a_state_of_my_branch_from_before_the_merge_is_not_one_since_the_other_was_taken_in() {
    let mine = line(&[1, 2, 3, 10, 11]);
    let other = line(&[1, 2, 3, 20]);
    let both = merged(&mine, &other, 30);
    let mut back = other.clone();
    back.advance(&fp(10), T0);
    for (a, b) in [(&both, &back), (&back, &both)] {
        let related = relate(&copy(a, &a.head.fp), &copy(b, &b.head.fp));
        assert_eq!(related.relation, Relation::BothChanged);
        assert_eq!(related.common.map(|c| c.fp), Some(fp(20)));
    }
}

/// The same two files merged on each of the two computers.
#[test]
fn two_merges_of_the_same_pair_both_changed_since_one_of_the_two_sources() {
    let a = line(&[1, 2, 3, 10, 11]);
    let b = line(&[1, 2, 3, 20]);
    // Decided differently on each side.
    let here = merged(&a, &b, 30);
    let there = merged(&b, &a, 31);
    for (x, y) in [(&here, &there), (&there, &here)] {
        let related = relate(&copy(x, &x.head.fp), &copy(y, &y.head.fp));
        assert_eq!(related.relation, Relation::BothChanged);
        // The source of the later generation, on whichever computer it is
        // asked: both name the same state.
        assert_eq!(
            related.common,
            Some(Ancestor {
                fp: fp(11),
                generation: 5,
                at: String::new(),
            })
        );
    }
    // Decided the same way: the same content.
    let there = merged(&b, &a, 30);
    assert_eq!(relation(&here, &there), Relation::Identical);
}

#[test]
fn a_merge_of_a_merge_puts_every_line_taken_in_behind_it() {
    let a = line(&[1, 2, 10]);
    let b = line(&[1, 2, 20]);
    let c = line(&[1, 2, 40, 41]);
    let ab = merged(&a, &b, 30);
    let abc = merged(&c, &ab, 50);
    for source in [&a, &b, &c, &ab] {
        assert_eq!(relation(&abc, source), Relation::MineIsNewer);
    }
    // What `ab` took in came with it.
    assert!(abc.merged.iter().any(|m| m.fp == fp(20)));
    // A line taken in second hand that went on: since the state taken in.
    let mut b_on = b.clone();
    b_on.advance(&fp(21), T0);
    let related = relate(&copy(&abc, &abc.head.fp), &copy(&b_on, &b_on.head.fp));
    assert_eq!(related.relation, Relation::BothChanged);
    assert_eq!(related.common.map(|c| c.fp), Some(fp(20)));
}

#[test]
fn the_states_taken_in_are_held_to_the_cap_and_survive_the_file() {
    let mine = line(&[1, 2]);
    let long: Vec<u32> = (1..=(ANCESTRY_CAP as u32 + 50)).map(|n| n + 100).collect();
    let mut other = line(&[1]);
    for state in &long {
        other.advance(&fp(*state), T0);
    }
    let both = merged(&mine, &other, 30);
    assert_eq!(both.merged.len(), ANCESTRY_CAP);
    assert_eq!(both.merged.last().unwrap().fp, other.head.fp);
    let text = both.to_file_text().unwrap();
    let back: Record = ron::from_str(&text).unwrap();
    assert_eq!(back, both);
    // A record written before a merge was possible reads as one that took
    // nothing in.
    let before = line(&[1, 2]).to_file_text().unwrap();
    let before = before.replace("    merged: [],\n", "");
    assert!(!before.contains("merged"), "the fixture");
    assert_eq!(ron::from_str::<Record>(&before).unwrap(), line(&[1, 2]));
}

/// A moment this record gives both to a state from before the parting and to
/// one after it does not place a version after the parting: the record cannot
/// tell which save recorded it.
#[test]
fn a_moment_shared_with_a_state_before_the_parting_is_not_after_it() {
    let mut record = Record::begin(&fp(1), MON);
    record.advance(&fp(2), TUE);
    // A save after the parting stamped with a moment, to the nanosecond, that
    // an earlier save had: a clock put back.
    record.advance(&fp(3), MON);
    record.advance(&fp(4), THU);
    let fork = Ancestor {
        fp: fp(2),
        generation: 2,
        at: TUE.to_string(),
    };
    assert_eq!(record.moments_after(&fork), [THU].into());
    // The fork's own moment, given again to a later save, is not after it.
    let mut again = Record::begin(&fp(1), MON);
    again.advance(&fp(2), TUE);
    again.advance(&fp(3), TUE);
    assert!(again.moments_after(&fork).is_empty());
}

/// A mark taken from a file this session did not write never says that what
/// the session writes is the copy: the project does not become a copy of
/// itself.
#[test]
fn a_mark_taken_from_a_file_found_never_makes_the_project_a_copy() {
    let mut own = bundle();
    let state = state_fingerprint(&own);
    own.lineage.stamp(&state, T0);
    assert!(!own.lineage.record.as_ref().unwrap().is_copy());
    // The file found is a copy written of that very state.
    let mut found = own.clone();
    let written = found.clone();
    found.lineage.share(&written, "the laptop", T0);
    assert!(found.lineage.record.as_ref().unwrap().is_copy());

    let kept = Lineage::on_own_line(&own.lineage, &found.lineage);
    let record = kept.record.as_ref().unwrap();
    assert_eq!(
        record.shared_mark(&state).map(|s| s.label.as_str()),
        Some("the laptop"),
        "the mark that a copy exists is kept"
    );
    assert!(!record.is_copy(), "the project now says it is the copy");

    // Nor that this project was once a copy put in the project's place: two files that
    // both said so of one state would read as two parted by copying there.
    let mark = found.lineage.record.as_mut().unwrap();
    assert!(mark.settle_as_the_project());
    let kept = Lineage::on_own_line(&own.lineage, &found.lineage);
    let taken = kept.record.unwrap().shared_mark(&state).cloned();
    assert_eq!(taken.map(|s| (s.copy, s.settled)), Some((false, false)));
}

#[test]
fn an_ancestor_keeps_the_moment_its_state_was_saved_at() {
    let mut record = Record::begin(&fp(1), MON);
    record.advance(&fp(2), TUE);
    record.advance(&fp(3), THU);
    assert_eq!(
        record
            .ancestry
            .iter()
            .map(|a| a.at.as_str())
            .collect::<Vec<_>>(),
        [MON, TUE]
    );
    let fork = Ancestor {
        fp: fp(2),
        generation: 2,
        at: String::new(),
    };
    assert_eq!(record.moments_after(&fork), [THU].into());
    // A record from before ancestors had moments.
    let text = record
        .to_file_text()
        .unwrap()
        .replace(&format!("at: \"{MON}\""), "at: \"\"");
    let old: Record = ron::from_str(&text).unwrap();
    assert_eq!(old.ancestry[0].at, "");
}

/// A file copied by hand, with no copy written by Skribisto: no snapshot and no
/// mark anywhere. Each side then changed the same text. The records name the
/// states saved since, so the version the text had when the two parted is
/// its base.
#[test]
fn two_files_copied_by_hand_still_have_a_base_for_a_text_both_changed() {
    let at = |t: &str| {
        chrono::DateTime::parse_from_rfc3339(t)
            .unwrap()
            .with_timezone(&chrono::Utc)
    };
    let mut mine = bundle();
    crate::history::record(&mut mine, at(TUE));
    let state = state_fingerprint(&mine);
    mine.lineage.stamp(&state, TUE);
    let original = mine
        .binders
        .iter()
        .flat_map(|b| &b.items)
        .find_map(|i| i.prose.values().next())
        .unwrap()
        .clone();
    // Copied in the file manager.
    let mut other = mine.clone();

    // The other computer's clock is a week behind: nothing is read off it.
    const LAST_WEEK: &str = "2026-07-28T09:00:00+00:00";
    edit(&mut mine, "Mine.\n");
    crate::history::record(&mut mine, at(THU));
    let mine_fp = state_fingerprint(&mine);
    mine.lineage.stamp(&mine_fp, THU);
    edit(&mut other, "Other.\n");
    crate::history::record(&mut other, at(LAST_WEEK));
    let other_fp = state_fingerprint(&other);
    other.lineage.stamp(&other_fp, LAST_WEEK);

    let changed = mine.history.entries.last().unwrap();
    let key = (
        changed.item_uid,
        crate::slug::prose_kind(&changed.role).unwrap().to_string(),
    );
    let found = base(&mine, &mine_fp, &other, &other_fp);
    assert_eq!(found.kind, BaseKind::TextHistory);
    assert_eq!(found.texts[&key].text, original);

    // A second change on each side, the first of them saved by a build that
    // gave its state no moment: nothing says that version is from after the
    // parting, and the text has no base.
    let mut unsure = mine.clone();
    unsure.lineage.record.as_mut().unwrap().head.at = String::new();
    let found = base(&unsure, &mine_fp, &other, &other_fp);
    assert!(!found.texts.contains_key(&key));
}

/// The merged file holds both parents' snapshots, so whichever source is
/// worked on next without the merge, the state it left is there to compare
/// against. And the merged file's history is told from the sources' by the
/// states, not by the clock.
#[test]
fn a_merged_file_keeps_both_parents_as_snapshots() {
    let mut mine = bundle();
    let first = state_fingerprint(&mine);
    mine.lineage.stamp(&first, MON);
    let mut other = mine.clone();
    edit(&mut mine, "Mine.\n");
    let mine_fp = state_fingerprint(&mine);
    mine.lineage.stamp(&mine_fp, TUE);
    edit(&mut other, "Other.\n");
    let other_fp = state_fingerprint(&other);
    other.lineage.stamp(&other_fp, TUE);

    let mut both = mine.clone();
    edit(&mut both, "Mine.\n\nOther.\n");
    let both_fp = state_fingerprint(&both);
    let mut lineage = mine.lineage.clone();
    assert!(lineage.merge_in(&mine, &mine_fp, &other, &other_fp, &both_fp, THU));
    both.lineage = lineage;
    let record = both.lineage.record.as_ref().unwrap();
    assert_eq!(record.head.fp, both_fp);
    assert_eq!(record.head.generation, 3);
    assert_eq!(record.head.at, THU);
    assert!(both.lineage.snapshot(&mine_fp).is_some());
    assert!(both.lineage.snapshot(&other_fp).is_some());

    for (source, fp) in [(&mine, &mine_fp), (&other, &other_fp)] {
        let related = relate(&Copy::of(&both, &both_fp), &Copy::of(source, fp));
        assert_eq!(related.relation, Relation::MineIsNewer);
    }

    // The other goes on from what it had.
    let mut later = other.clone();
    edit(&mut later, "Other, again.\n");
    let later_fp = state_fingerprint(&later);
    later.lineage.stamp(&later_fp, FRI);
    let found = base(&both, &both_fp, &later, &later_fp);
    assert_eq!(found.kind, BaseKind::Snapshot);
    let snapshot = found.snapshot.unwrap();
    assert_eq!(snapshot.state.fp, other_fp);
    assert_eq!(snapshot.from, Side::Mine);
    assert!(
        snapshot
            .snapshot
            .to_bundle(&snapshot.texts)
            .missing
            .is_empty()
    );

    // A full list of snapshots makes room for the parents, not the reverse.
    let mut crowded = mine.clone();
    for n in 0..SNAPSHOT_CAP {
        let mut state = crowded.clone();
        edit(&mut state, &format!("State {n}.\n"));
        let fp = state_fingerprint(&state);
        crowded.lineage.stamp(&fp, TUE);
        crowded.lineage.share(&state, "", TUE);
    }
    let crowded_fp = crowded.lineage.record.as_ref().unwrap().head.fp.clone();
    let mut held = crowded.clone();
    edit(&mut held, &format!("State {}.\n", SNAPSHOT_CAP - 1));
    let mut lineage = crowded.lineage.clone();
    assert!(lineage.merge_in(&held, &crowded_fp, &other, &other_fp, &both_fp, THU));
    assert_eq!(lineage.snapshots.len(), SNAPSHOT_CAP);
    assert!(lineage.snapshot(&other_fp).is_some());
    assert!(lineage.snapshot(&crowded_fp).is_some());

    // A record of a later layout is left as it is.
    let mut unread = Lineage {
        unread_record: Some("(version: 99)".into()),
        ..Default::default()
    };
    assert!(!unread.merge_in(&mine, &mine_fp, &other, &other_fp, &both_fp, THU));
    assert_eq!(unread.record, None);
}

/// The same two files merged on each computer, each merge keeping its own
/// file's version: each merged file holds the other's source behind it and
/// reads like its own source. Neither is an earlier state of the other, and
/// both sources are what they have in common: one alone, as the base, would
/// pass one merge's answer off as a change.
#[test]
fn two_merges_that_each_kept_their_own_file_are_compared_against_both_sources() {
    let mut a = bundle();
    let first = state_fingerprint(&a);
    a.lineage.stamp(&first, MON);
    let mut b = a.clone();
    edit(&mut a, "Mine.\n");
    let a_fp = state_fingerprint(&a);
    a.lineage.stamp(&a_fp, TUE);
    edit(&mut b, "Other.\n");
    let b_fp = state_fingerprint(&b);
    b.lineage.stamp(&b_fp, TUE);

    // Each merge comes out as its own file's content.
    let mut here = a.clone();
    assert!(here.lineage.merge_in(&a, &a_fp, &b, &b_fp, &a_fp, THU));
    let mut there = b.clone();
    assert!(there.lineage.merge_in(&b, &b_fp, &a, &a_fp, &b_fp, FRI));

    for (x, x_fp, y, y_fp) in [(&here, &a_fp, &there, &b_fp), (&there, &b_fp, &here, &a_fp)] {
        let related = relate(&Copy::of(x, x_fp), &Copy::of(y, y_fp));
        assert_eq!(related.relation, Relation::BothChanged);
        let found = base(x, x_fp, y, y_fp);
        assert_eq!(found.kind, BaseKind::Snapshot);
        let mut states = vec![found.snapshot.as_ref().unwrap().state.fp.clone()];
        states.extend(found.also.iter().map(|s| s.state.fp.clone()));
        states.sort();
        let mut both = vec![a_fp.clone(), b_fp.clone()];
        both.sort();
        assert_eq!(states, both);
        assert!(found.texts.is_empty());
    }
    // The sources themselves still read as earlier states of either merge.
    assert_eq!(
        relate(&Copy::of(&here, &a_fp), &Copy::of(&b, &b_fp)).relation,
        Relation::MineIsNewer
    );
    assert_eq!(
        relate(&Copy::of(&there, &b_fp), &Copy::of(&a, &a_fp)).relation,
        Relation::MineIsNewer
    );

    // With one of the two snapshots gone there is no base at all.
    here.lineage.snapshots.remove(&b_fp);
    there.lineage.snapshots.remove(&b_fp);
    let found = base(&here, &a_fp, &there, &b_fp);
    assert_eq!(found.kind, BaseKind::None);
    assert!(found.snapshot.is_none() && found.also.is_empty());
}

// ── What a copy holds that a file has not been through ─────────────────────────

/// A bundle whose record is `record`, with the state it names.
fn holding(record: &Record) -> WorkBundle {
    let mut b = bundle();
    b.lineage.record = Some(record.clone());
    b
}

/// [`only_merged_since`] of two records, each file in the state its record names.
fn nothing_new(mine: &Record, other: &Record) -> bool {
    only_merged_since(
        &holding(mine),
        &mine.head.fp,
        &holding(other),
        &other.head.fp,
    )
}

/// A, from the common state 1 on through 4, took in B's line (1, then B1 = 2, then
/// B2 = 3) as state 5: B2 is the head it took in, B1 only an ancestor of it.
fn a_took_in_b2() -> Record {
    let mut a = line(&[1, 4]);
    a.take_in(&line(&[1, 2, 3]), &fp(5), T0);
    a
}

/// A copy in a state on A's own line, or in the head A took in, holds nothing A has
/// not been through; one in a state A merged from the two, nothing saved since, holds
/// nothing either.
#[test]
fn a_state_of_my_line_or_a_head_i_took_in_holds_nothing_new() {
    let a = a_took_in_b2();
    assert!(nothing_new(&a, &line(&[1, 4])), "on A's own line");
    assert!(nothing_new(&a, &line(&[1, 2, 3])), "the head A took in");
    let mut merged = line(&[1, 4]);
    merged.take_in(&line(&[1, 2, 3]), &fp(6), T0);
    assert!(
        nothing_new(&a, &merged),
        "a merge of the two, nothing saved since"
    );
}

/// Grok round 3, finding 1: B1, an ancestor of the head A took in, is in A's record
/// beside that head, but A was never in it: its words may be words B2 took out, which
/// A never held. A copy in B1, or a merge made of B1, holds something new.
#[test]
fn an_ancestor_taken_in_beside_a_head_is_no_state_i_was_in() {
    let a = a_took_in_b2();
    assert!(!nothing_new(&a, &line(&[1, 2])), "B1");
    let mut merged = line(&[1, 4]);
    merged.take_in(&line(&[1, 2]), &fp(6), T0);
    assert!(!nothing_new(&a, &merged), "a merge of A's 4 and B1");
}

/// A copy whose state is a save, or that has no record, is never taken for nothing
/// new; nor one whose record names a merge it took B1 in by, its head a save A never
/// made (a record written by hand: it is believed only as far as A's own line and the
/// heads A took in reach).
#[test]
fn a_save_a_missing_record_or_a_crafted_merge_hold_something_new() {
    let a = a_took_in_b2();
    assert!(!nothing_new(&a, &line(&[1, 4, 7])), "a save after A's 4");
    let none = bundle();
    assert!(!only_merged_since(
        &holding(&a),
        &a.head.fp,
        &none,
        &state_fingerprint(&none)
    ));
    // Head 8 claims to be a merge of A's 4 and B1.
    let mut crafted = line(&[1, 4, 8]);
    crafted.merged.push(Merged {
        fp: fp(2),
        generation: 2,
        at: String::new(),
        into: crafted.head.generation,
    });
    assert!(!nothing_new(&a, &crafted));
}

// ── What a record has forgotten ──────────────────────────────────────────────

/// The latest states `mine` and `other` are seen to have in common, by name, and
/// whether they are all of them.
fn latest_of(mine: &Record, other: &Record) -> (BTreeSet<(String, u64)>, bool) {
    let latest = latest_common(mine, other);
    let whole = latest_is_whole(mine, other, &latest);
    let named = latest.into_iter().map(|a| (a.fp, a.generation)).collect();
    (named, whole)
}

/// `record` saved `times` times over, in states numbered from `from`.
fn saved_on(mut record: Record, from: u32, times: u32) -> Record {
    for n in from..from + times {
        record.advance(&fp(n), T0);
    }
    record
}

/// Two files that each took the other in, then one saved past the cap: it forgets its
/// own state the other took in, and the one state left in common is not said to be the
/// only one. The same when what fills the cap is a third file's states.
#[test]
fn a_forgotten_common_state_is_never_taken_for_none() {
    let (a, b) = (line(&[1, 2]), line(&[1, 3]));
    let (x, y) = (merged(&a, &b, 10), merged(&b, &a, 20));
    let (both, whole) = latest_of(&x, &y);
    assert_eq!((both.len(), whole), (2, true));

    let y_long = saved_on(y.clone(), 1000, 1100);
    let (seen, whole) = latest_of(&x, &y_long);
    assert_eq!(
        (seen.len(), whole),
        (1, false),
        "b is forgotten by its own line"
    );

    let c = saved_on(line(&[1]), 5000, 1100);
    let x_filled = merged(&x, &c, 30);
    for (p, q) in [(&x_filled, &y), (&y, &x_filled)] {
        let (seen, whole) = latest_of(p, q);
        assert_eq!((seen.len(), whole), (1, false), "b is forgotten by x");
    }
    // Both forgot it, and neither can say the other knew more.
    let (_, whole) = latest_of(&x_filled, &y_long);
    assert!(!whole);
}

/// Two computers, one bringing the other's work in again and again, for far longer than
/// a record remembers: what they last had in common is still known to be all of it, in
/// both ways of working (the second file taking the result back, or never).
#[test]
fn two_computers_exchanging_for_long_keep_one_common_state() {
    for takes_back in [false, true] {
        let mut desktop = line(&[1, 2]);
        let mut laptop = desktop.clone();
        desktop.mark_shared("laptop", T0, false);
        laptop.mark_shared("laptop", T0, true);
        let mut n = 10;
        for _ in 0..12 {
            desktop = saved_on(desktop, n, 300);
            laptop = saved_on(laptop, n + 300, 250);
            n += 550;
            let (latest, whole) = latest_of(&desktop, &laptop);
            assert_eq!((latest.len(), whole), (1, true), "{takes_back} {n}");
            desktop = merged(&desktop, &laptop, n);
            n += 1;
            if takes_back {
                laptop = desktop.clone();
            }
        }
        assert_ne!(desktop.forgotten, Forgotten::default());
    }
}

/// A copy worked on for longer than its record remembers, the project saved a little in
/// the meantime: they parted at the copy, which both mark. Unless the copy was put in
/// the project's place later and both went on from there: that state is then theirs in
/// common, the copy forgot it, and the state it was copied at is not the only one.
#[test]
fn a_copy_worked_on_for_long_parted_where_it_was_written() {
    let mut project = line(&[1, 2]);
    let mut copy = project.clone();
    project.mark_shared("laptop", T0, false);
    copy.mark_shared("laptop", T0, true);
    let long = saved_on(copy.clone(), 1000, 1500);
    let saved = saved_on(project.clone(), 100, 5);
    for (p, q) in [(&saved, &long), (&long, &saved)] {
        let (latest, whole) = latest_of(p, q);
        assert_eq!((latest.len(), whole), (1, true));
    }

    let copy = saved_on(copy, 500, 3);
    let mut in_its_place = copy.clone();
    assert!(in_its_place.settle_as_the_project());
    let in_its_place = saved_on(in_its_place, 600, 2);
    let long = saved_on(copy, 1000, 1500);
    let (latest, whole) = latest_of(&in_its_place, &long);
    assert_eq!((latest.len(), whole), (1, false));
}

/// A mark put on a state taken in from another line does not make it one of this line's
/// own, and the cap does not take the state from under its mark.
#[test]
fn a_mark_on_a_state_taken_in_is_not_of_this_line() {
    let a = line(&[1, 2, 3, 4, 5]);
    let b = line(&[1, 6]);
    let mut x = merged(&a, &b, 10);
    assert!(x.mark_copied_out_of(&fp(6), "stick", T0));
    assert!(x.own_occurrences().all(|(name, _)| name != fp(6)));
    x.hold_to(1);
    assert!(x.own_occurrences().all(|(name, _)| name != fp(6)));
    assert!(x.merged.iter().any(|m| m.fp == fp(6)));

    // With others taken in with it, they go and it stays, the oldest as it is.
    let b = line(&[1, 6, 7, 8]);
    let mut x = merged(&a, &b, 10);
    assert!(x.mark_copied_out_of(&fp(6), "stick", T0));
    x.hold_to(1);
    let kept: Vec<&str> = x.merged.iter().map(|m| m.fp.as_str()).collect();
    assert_eq!(kept, [fp(6)]);
    assert!(x.own_occurrences().all(|(name, _)| name != fp(6)));
    assert_eq!((x.forgotten.taken_in, x.forgotten.into), (4, 6));
}

/// One day is one day however its instant is spelled.
#[test]
fn a_day_named_short_is_found_under_any_spelling_of_it() {
    assert_eq!(day_key("2026-08-01T00:00:00Z"), "2026-08-01T00:00:00+00:00");
    assert_eq!(
        day_key("2026-08-01T02:00:00+02:00"),
        day_key("2026-08-01T00:00:00Z")
    );
    assert_eq!(day_key("no day"), "no day");
    let mut record = line(&[1]);
    record.short_days.insert(ShortDay {
        day: "2026-08-01T00:00:00Z".to_string(),
        state: fp(7),
    });
    let short = BTreeSet::from([fp(7)]);
    let found = record.short_of("2026-08-01T00:00:00+00:00");
    assert_eq!(
        found
            .into_iter()
            .map(str::to_string)
            .collect::<BTreeSet<_>>(),
        short
    );
    assert!(record.short_of("2026-08-02T00:00:00Z").is_empty());
}

/// What a record says of the states it was not told of: nothing after saves of this
/// build and merges of files that say nothing; that others came before one it was told
/// of afterwards; and everything, for a record begun in the place of a lost one.
#[test]
fn a_record_is_marked_by_the_states_it_was_not_told_of_and_no_other() {
    let plain = merged(&line(&[1, 2, 3]), &line(&[1, 4]), 10);
    assert_eq!(plain.forgotten, Forgotten::default());

    // Found holding a state no record names, after some that were recorded.
    let found = line(&[1, 2]).effective(&fp(9));
    assert_eq!(
        found.forgotten,
        Forgotten {
            own: 3,
            unrecorded: 3,
            ..Default::default()
        }
    );
    // The same state as the head's: nothing came between.
    assert_eq!(line(&[1, 2]).effective(&fp(2)), line(&[1, 2]));
    // A merge tells whoever takes it in, whatever comes after.
    let took = merged(&line(&[1]), &saved_on(found, 20, 3), 30);
    assert_eq!((took.forgotten.own, took.forgotten.unrecorded), (0, 0));
    assert_eq!((took.forgotten.taken_in, took.forgotten.into), (3, 7));

    // Never recorded: others may have come before, and no figure was dropped.
    let old = Record::begin(&fp(1), "");
    assert_eq!(
        old.forgotten,
        Forgotten {
            own: 1,
            ..Default::default()
        }
    );

    // Put at another generation, it says the same from there.
    let mut lineage = Lineage {
        lost: true,
        ..Default::default()
    };
    assert!(lineage.stamp(&fp(1), ""));
    assert!(!lineage.lost, "said by the record from now on");
    let mut lost = lineage.record.unwrap();
    let all = |at| Forgotten {
        own: at,
        taken_in: u64::MAX,
        into: at,
        unrecorded: at,
    };
    assert_eq!(lost.forgotten, all(1));
    lost.stand_at(5);
    assert_eq!((lost.head.generation, lost.forgotten), (5, all(5)));
    let text = lost.to_file_text().unwrap();
    assert!(matches!(parse_record(&text), Parsed::Record(r) if r == lost));
}

/// Two files parted from a state found saved by nobody knows whom: what came before it is
/// behind it, and it is the one they have in common.
#[test]
fn a_state_found_is_the_only_one_of_two_files_that_parted_there() {
    let found = line(&[1, 2]).effective(&fp(9));
    let (x, y) = (saved_on(found.clone(), 20, 1), saved_on(found, 30, 1));
    assert_eq!(latest_of(&x, &y), ([(fp(9), 3)].into(), true));
}

/// One of two files lost its record, then took the other in: what the other saves after is
/// later than the state the lost record stands at, and none that one named.
#[test]
fn what_came_after_the_state_a_lost_record_stands_at_is_not_missing_from_it() {
    let kept = line(&[1, 2, 20, 41]);
    let mut lineage = Lineage {
        lost: true,
        ..Default::default()
    };
    lineage.stamp(&fp(20), "");
    let mut lost = lineage.record.unwrap();
    lost.stand_at(3);
    let x = merged(&lost, &kept, 50);
    let y = saved_on(kept, 42, 1);
    assert_eq!(latest_of(&x, &y), ([(fp(41), 4)].into(), true));
}

/// The head of a file taken in is read as such, though this one knew it already and not
/// the states before it.
#[test]
fn the_head_of_a_merge_is_the_other_files_present_state() {
    let other = line(&[1, 2, 3]);
    let mut bare = Record::begin(&fp(3), T0);
    bare.stand_at(3);
    let knows_the_head = merged(&line(&[1, 6]), &bare, 10);
    let twice = merged(&knows_the_head, &other, 11);
    let head = taken_head(&twice, twice.head.generation).unwrap();
    assert_eq!((head.fp.clone(), head.generation), (fp(3), 3));
}

/// A file beside whose rows no record stands lost one when only a build that keeps one
/// can have written them.
#[test]
fn rows_only_a_recording_build_writes_tell_that_a_record_was_lost() {
    let row = |rule: i64| ProgressSnapshotFile {
        file_id: 1,
        created_at: T0.to_string(),
        updated_at: T0.to_string(),
        day: T0.to_string(),
        total_word_count: 1,
        total_char_count: None,
        book_item_ids: Vec::new(),
        book_word_counts: Vec::new(),
        counting_rule: rule,
        baseline_word_count: None,
        baseline_book_word_counts: Vec::new(),
        joined: Vec::new(),
    };
    for (rows, record, lost) in [
        (vec![], None, false),
        (vec![row(0)], None, false),
        (vec![row(0), row(2)], None, true),
        (vec![row(2)], Some(line(&[1])), false),
    ] {
        let mut lineage = Lineage {
            record,
            ..Default::default()
        };
        lineage.seen_beside(&rows);
        assert_eq!(lineage.lost, lost, "{rows:?}");
    }
}

/// What a record forgot and the days its rows lack words of are kept by the file; a
/// record with neither is written without them, and one written without them reads.
#[test]
fn what_is_forgotten_and_the_short_days_survive_the_file() {
    let plain = line(&[1, 2]);
    let text = plain.to_file_text().unwrap();
    assert!(!text.contains("forgotten") && !text.contains("short_days"));
    assert!(matches!(parse_record(&text), Parsed::Record(r) if r == plain));
    let mut record = saved_on(plain, 100, 1100);
    record.short_days.insert(ShortDay {
        day: T0.to_string(),
        state: fp(7),
    });
    assert_eq!(record.short_of(T0), BTreeSet::from([fp(7).as_str()]));
    assert!(record.short_of("another day").is_empty());
    let text = record.to_file_text().unwrap();
    assert!(matches!(parse_record(&text), Parsed::Record(r) if r == record));
}

#[derive(Debug, Clone)]
enum Step {
    Save(usize),
    /// A copy written for another computer: both files mark it.
    Copy(usize),
    /// The file duplicated by hand: nothing marks it.
    Duplicate(usize),
    /// The first file put in the place of the second, itself staying where it is.
    PutInPlace(usize, usize),
    Merge(usize, usize),
    /// Two states saved by a build that keeps no record, one after the other.
    Unrecorded(usize),
    /// The record lost.
    Lose(usize),
}

thread_local! {
    /// How many comparisons of forgetful records were said to be whole.
    static WHOLE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many were wrong about the latest common states, and said not to be whole.
    static CAUGHT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Runs `steps` over files whose records hold `cap` states, each beside the record it
/// would have with no cap, no save unrecorded and none lost: when two of the first are said to know
/// all their latest common states, none of those the second know is missing.
fn whole_is_never_wrong(steps: &[Step], cap: usize) {
    let mut n = 1u32;
    let first = line(&[1]);
    let mut files = vec![(first.clone(), first)];
    for step in steps {
        let len = files.len();
        n += 1;
        // A build that keeps a record puts the state it finds on it before anything else.
        let reads = |file: &mut (Record, Record)| file.0 = file.0.effective(&file.1.head.fp);
        match step {
            Step::Save(f) | Step::Copy(f) => reads(&mut files[f % len]),
            Step::Merge(f, g) => {
                reads(&mut files[f % len]);
                reads(&mut files[g % len]);
            }
            _ => {}
        }
        match step {
            Step::Save(f) => {
                let file = &mut files[f % len];
                for record in [&mut file.0, &mut file.1] {
                    record.advance(&fp(n), T0);
                }
            }
            Step::Copy(f) if len < 5 => {
                let mut copy = files[f % len].clone();
                let file = &mut files[f % len];
                for record in [&mut file.0, &mut file.1] {
                    record.mark_shared("", T0, false);
                }
                for record in [&mut copy.0, &mut copy.1] {
                    record.mark_shared("", T0, true);
                }
                files.push(copy);
            }
            Step::Duplicate(f) if len < 5 => files.push(files[f % len].clone()),
            Step::Copy(_) | Step::Duplicate(_) => {}
            Step::PutInPlace(f, g) => {
                let mut file = files[f % len].clone();
                file.0.settle_as_the_project();
                file.1.settle_as_the_project();
                files[g % len] = file;
            }
            Step::Merge(f, g) => {
                let (f, g) = (f % len, g % len);
                if f == g {
                    continue;
                }
                let other = files[g].clone();
                files[f].0.take_in(&other.0, &fp(n), T0);
                files[f].1.take_in(&other.1, &fp(n), T0);
            }
            Step::Unrecorded(f) => {
                let whole = &mut files[f % len].1;
                whole.advance(&fp(n), T0);
                n += 1;
                whole.advance(&fp(n), T0);
            }
            Step::Lose(f) => {
                let file = &mut files[f % len];
                let mut lineage = Lineage {
                    lost: true,
                    ..Default::default()
                };
                lineage.stamp(&file.1.head.fp, "");
                file.0 = lineage.record.unwrap();
            }
        }
        for file in &mut files {
            file.0.hold_to(cap);
        }
        for (i, mine) in files.iter().enumerate() {
            for other in &files[i + 1..] {
                let read = |file: &(Record, Record)| file.0.effective(&file.1.head.fp);
                let (read_mine, read_other) = (read(mine), read(other));
                let (seen, whole) = latest_of(&read_mine, &read_other);
                let (truth, known) = latest_of(&mine.1, &other.1);
                // By name alone: a file whose record says less counts fewer states.
                let names = |of: BTreeSet<(String, u64)>| -> BTreeSet<String> {
                    of.into_iter().map(|(fp, _)| fp).collect()
                };
                let (seen, truth) = (names(seen), names(truth));
                assert!(known, "a record that forgot nothing knows them all");
                if whole {
                    // One more is a state the forgetful records no longer show to be
                    // behind another: nothing is then counted from any of them.
                    assert!(truth.is_subset(&seen), "{seen:?} {truth:?} {steps:?}");
                    if !read_mine.forgotten.is_none() || !read_other.forgotten.is_none() {
                        WHOLE.set(WHOLE.get() + 1);
                    }
                } else if !truth.is_subset(&seen) {
                    CAUGHT.set(CAUGHT.get() + 1);
                }
            }
        }
    }
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(
        std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(400)
    ))]

    #[test]
    fn records_that_forget_never_pass_for_whole(
        steps in proptest::collection::vec(
            {
                use proptest::prelude::*;
                prop_oneof![
                    6 => (0usize..5).prop_map(Step::Save),
                    2 => (0usize..5).prop_map(Step::Copy),
                    1 => (0usize..5).prop_map(Step::Duplicate),
                    1 => (0usize..5, 0usize..5).prop_map(|(f, g)| Step::PutInPlace(f, g)),
                    4 => (0usize..5, 0usize..5).prop_map(|(f, g)| Step::Merge(f, g)),
                    1 => (0usize..5).prop_map(Step::Unrecorded),
                    1 => (0usize..5).prop_map(Step::Lose),
                ]
            },
            1..60,
        ),
        cap in 1usize..6,
    ) {
        whole_is_never_wrong(&steps, cap);
    }
}

/// The check above says something both ways: over fixed runs, many comparisons of
/// forgetful records are whole, and many wrong ones are said not to be.
#[test]
fn forgetful_records_are_whole_often_and_caught_often() {
    WHOLE.set(0);
    CAUGHT.set(0);
    let mut seed = 7u64;
    let mut next = |below: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) % below) as usize
    };
    for _ in 0..200 {
        let steps: Vec<Step> = (0..40)
            .map(|_| {
                let (kind, f, g) = (next(12), next(5), next(5));
                match kind {
                    0..=5 => Step::Save(f),
                    6 | 7 => Step::Copy(f),
                    8 => Step::PutInPlace(f, g),
                    _ => Step::Merge(f, g),
                }
            })
            .collect();
        whole_is_never_wrong(&steps, 3);
    }
    assert!(WHOLE.get() > 1000, "whole: {}", WHOLE.get());
    assert!(CAUGHT.get() > 1000, "caught: {}", CAUGHT.get());
}

// ── A state both came to with no snapshot of it ──────────────────────────────

/// The project and a copy written of it make the same change, and are in one state
/// again, which no file has a snapshot of. The state they parted at is no base: a
/// change one of them undid since would read against it as never done. Its snapshot
/// is given apart, for the rows it names; and each text the change recorded has the
/// version it had in the newest state.
#[test]
fn the_state_two_files_parted_at_is_no_base_once_both_made_the_same_change() {
    let time = |t: &str| {
        chrono::DateTime::parse_from_rfc3339(t)
            .unwrap()
            .with_timezone(&chrono::Utc)
    };
    let save = |file: &mut WorkBundle, text: &str, at: &str| {
        edit(file, text);
        crate::history::record(file, time(at));
        let fp = state_fingerprint(file);
        file.lineage.stamp(&fp, at);
        fp
    };
    // The copy comes to the state in as many saves as the project, then in one more.
    for saves_more in [false, true] {
        let mut mine = bundle();
        crate::history::record(&mut mine, time(MON));
        let parted = state_fingerprint(&mine);
        mine.lineage.stamp(&parted, MON);
        let mut other = mine.clone();
        mine.lineage.mark_copied_out("the laptop", MON);
        let as_written = other.clone();
        other.lineage.share(&as_written, "the laptop", MON);
        if saves_more {
            save(&mut other, "On the way.\n", TUE);
        }
        let same = save(&mut mine, "The same change.\n", WED);
        assert_eq!(
            save(
                &mut other,
                "The same change.\n",
                "2026-08-05T10:00:00+00:00"
            ),
            same
        );
        let mine_fp = save(&mut mine, "Mine.\n", THU);
        let other_fp = save(&mut other, "Other.\n", FRI);
        let changed = mine.history.entries.last().unwrap();
        let key = (
            changed.item_uid,
            crate::slug::prose_kind(&changed.role).unwrap().to_string(),
        );
        for (a, a_fp, b, b_fp) in [
            (&mine, &mine_fp, &other, &other_fp),
            (&other, &other_fp, &mine, &mine_fp),
        ] {
            let found = base(a, a_fp, b, b_fp);
            assert_eq!(found.kind, BaseKind::TextHistory);
            assert!(found.snapshot.is_none() && found.also.is_empty());
            let before: Vec<&str> = found.before.iter().map(|s| &*s.state.fp).collect();
            assert_eq!(before, [&parted]);
            assert_eq!(found.newest_common.as_ref().unwrap().fp, same);
            assert_eq!(found.texts[&key].text, "The same change.\n");
        }
    }
}

/// Two files that each took the other in have both sources as their base, until they
/// come to one state since that no file has a snapshot of.
#[test]
fn a_state_both_came_to_after_two_merges_leaves_neither_source_a_base() {
    let mut a = bundle();
    let first = state_fingerprint(&a);
    a.lineage.stamp(&first, MON);
    let mut b = a.clone();
    let save = |file: &mut WorkBundle, text: &str, at: &str| {
        edit(file, text);
        let fp = state_fingerprint(file);
        file.lineage.stamp(&fp, at);
        fp
    };
    let a_fp = save(&mut a, "Mine.\n", TUE);
    let b_fp = save(&mut b, "Other.\n", TUE);
    for more_saves in [false, true] {
        let (mut here, mut there) = (a.clone(), b.clone());
        assert!(here.lineage.merge_in(&a, &a_fp, &b, &b_fp, &a_fp, WED));
        assert!(there.lineage.merge_in(&b, &b_fp, &a, &a_fp, &b_fp, WED));
        if more_saves {
            save(&mut there, "On the way.\n", WED);
        }
        let same = save(&mut here, "The same.\n", THU);
        assert_eq!(save(&mut there, "The same.\n", THU), same);
        let here_fp = save(&mut here, "Here.\n", FRI);
        let there_fp = save(&mut there, "There.\n", FRI);
        let found = base(&here, &here_fp, &there, &there_fp);
        assert!(found.snapshot.is_none() && found.also.is_empty());
        let before: BTreeSet<&str> = found.before.iter().map(|s| &*s.state.fp).collect();
        assert_eq!(before, BTreeSet::from([&*a_fp, &*b_fp]));
    }
}

/// Both make the same change, but one file's save did not record its text. Its history
/// then says the text was still the first one in the state both came to, and the other's
/// says it was the new one. The state holds one text: one of the two is wrong, and
/// neither is taken for the base.
#[test]
fn a_text_two_histories_disagree_on_has_no_base() {
    let time = |t: &str| {
        chrono::DateTime::parse_from_rfc3339(t)
            .unwrap()
            .with_timezone(&chrono::Utc)
    };
    let save = |file: &mut WorkBundle, text: &str, at: &str, recorded: bool| {
        edit(file, text);
        if recorded {
            crate::history::record(file, time(at));
        }
        let fp = state_fingerprint(file);
        file.lineage.stamp(&fp, at);
        fp
    };
    for recorded in [true, false] {
        let mut mine = bundle();
        crate::history::record(&mut mine, time(MON));
        let parted = state_fingerprint(&mine);
        mine.lineage.stamp(&parted, MON);
        let mut other = mine.clone();
        mine.lineage.mark_copied_out("the laptop", MON);
        let as_written = other.clone();
        other.lineage.share(&as_written, "the laptop", MON);
        let same = save(&mut mine, "The same change.\n", TUE, true);
        assert_eq!(save(&mut other, "The same change.\n", WED, recorded), same);
        let mine_fp = save(&mut mine, "Mine.\n", THU, true);
        let other_fp = save(&mut other, "Other.\n", FRI, true);
        let changed = mine.history.entries.last().unwrap();
        let key = (
            changed.item_uid,
            crate::slug::prose_kind(&changed.role).unwrap().to_string(),
        );
        for (a, a_fp, b, b_fp) in [
            (&mine, &mine_fp, &other, &other_fp),
            (&other, &other_fp, &mine, &mine_fp),
        ] {
            let found = base(a, a_fp, b, b_fp);
            assert_eq!(found.newest_common.as_ref().unwrap().fp, same);
            let text = found.texts.get(&key).map(|t| t.text.as_str());
            assert_eq!(text, recorded.then_some("The same change.\n"));
        }
    }
}

/// A version recorded at a moment two states of the line have may be of the later one:
/// it does not say what the text was in the earlier.
#[test]
fn a_version_at_the_moment_of_a_later_state_too_is_no_text_of_the_earlier() {
    let versions = log(&[(MON, "first"), (TUE, "second")]);
    let held = |last: &str| {
        let mut record = Record::begin(&fp(1), MON);
        assert!(record.advance(&fp(2), TUE));
        assert!(record.advance(&fp(3), last));
        let state = Ancestor {
            fp: fp(2),
            generation: 2,
            at: String::new(),
        };
        let found = texts_held_at(&record, &versions, &state);
        found.into_values().map(|t| t.text).collect::<Vec<_>>()
    };
    assert_eq!(held(WED), ["second"]);
    assert_eq!(held(TUE), [""; 0]);
}
