// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Round-trip and recording tests for the in-project history log.
//!
//! Kept beside `asset_tests` rather than inside `history.rs` because these need a
//! real bundle written to a real directory: the log's whole contract is about what
//! survives a write, and the zip shape in particular rebuilds from a fresh staging
//! directory, so only an actual round trip can prove anything.

use super::bundle::{ShapeTag, WorkBundle};
use super::history;
use super::{SkribShape, read_bundle, write_bundle};

/// A two-scene project, built through the same helper the format's own tests use.
fn bundle() -> WorkBundle {
    super::tests::build_bundle(ShapeTag::Zip)
}

/// Write `b`, read it back.
fn round_trip(b: &WorkBundle, shape: SkribShape) -> (tempfile::TempDir, String, WorkBundle) {
    let dir = tempfile::tempdir().expect("tmp");
    let path = dir
        .path()
        .join("Novel.skrib")
        .to_string_lossy()
        .into_owned();
    write_bundle(&path, shape, b).expect("write");
    let back = read_bundle(&path).expect("read");
    (dir, path, back)
}

fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339("2026-08-07T12:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc)
}

#[test]
fn recording_captures_every_prose_row_the_first_time() {
    let mut b = bundle();
    assert!(b.history.is_empty(), "a fresh bundle carries no history");

    history::record(&mut b, now());

    let prose_rows: usize = b
        .binders
        .iter()
        .flat_map(|bb| &bb.items)
        .map(|i| i.item.prose_refs.len())
        .sum();
    assert!(prose_rows > 0, "the fixture must have prose to record");
    assert_eq!(
        b.history.entries.len(),
        prose_rows,
        "the first record captures one entry per prose row",
    );
}

#[test]
fn recording_twice_without_an_edit_appends_nothing() {
    let mut b = bundle();
    history::record(&mut b, now());
    let after_first = b.history.entries.len();

    history::record(&mut b, now() + chrono::Duration::hours(1));

    assert_eq!(
        b.history.entries.len(),
        after_first,
        "an unchanged save must not grow the log — otherwise every autosave tick \
         would add a version indistinguishable from the last",
    );
}

#[test]
fn editing_one_row_appends_exactly_one_entry() {
    let mut b = bundle();
    history::record(&mut b, now());
    let before = b.history.entries.len();

    // Change one prose blob.
    let item = b
        .binders
        .iter_mut()
        .flat_map(|bb| &mut bb.items)
        .find(|i| !i.item.prose_refs.is_empty())
        .expect("a row with prose");
    let file_id = item.item.prose_refs[0].file_id;
    item.prose
        .insert(file_id, "a rewritten opening".to_string());

    history::record(&mut b, now() + chrono::Duration::hours(1));

    assert_eq!(
        b.history.entries.len(),
        before + 1,
        "one edited row is one new entry, not a fresh snapshot of the whole project",
    );
}

#[test]
fn identical_prose_shares_one_blob() {
    let mut b = bundle();
    // Force two rows to hold byte-identical text.
    let same = "the very same words".to_string();
    let mut touched = 0;
    for bb in b.binders.iter_mut() {
        for item in bb.items.iter_mut() {
            if let Some(pr) = item.item.prose_refs.first() {
                let id = pr.file_id;
                item.prose.insert(id, same.clone());
                touched += 1;
            }
        }
    }
    assert!(touched >= 2, "need at least two prose rows to share a blob");

    history::record(&mut b, now());

    let hashes: std::collections::BTreeSet<&str> =
        b.history.entries.iter().map(|e| e.hash.as_str()).collect();
    assert!(
        b.history.blobs.len() <= hashes.len(),
        "blobs are content-addressed, so identical prose must not be stored twice",
    );
    assert!(
        b.history.blobs.len() < touched,
        "{touched} rows holding identical text must collapse to fewer blobs, got {}",
        b.history.blobs.len(),
    );
}

#[test]
fn the_log_survives_an_exploded_folder_round_trip() {
    let mut b = bundle();
    history::record(&mut b, now());
    let expected = b.history.entries.len();

    let (_dir, _path, back) = round_trip(&b, SkribShape::ExplodedFolder);

    assert_eq!(back.history.entries.len(), expected);
    for e in &back.history.entries {
        assert!(
            back.history.blobs.contains_key(&e.hash),
            "every surviving entry must come back with its prose",
        );
    }
}

#[test]
fn the_log_survives_a_zip_round_trip() {
    // The zip writer packs a *fresh* staging directory, so anything not carried in
    // `WorkBundle` is simply not in the next archive. This is the test that says
    // the history log is carried rather than left behind on disk.
    let mut b = bundle();
    history::record(&mut b, now());
    let expected: Vec<String> = b.history.entries.iter().map(|e| e.hash.clone()).collect();

    let (_dir, _path, back) = round_trip(&b, SkribShape::ZipFile);

    assert_eq!(
        back.history
            .entries
            .iter()
            .map(|e| e.hash.clone())
            .collect::<Vec<_>>(),
        expected,
    );
}

#[test]
fn load_reads_the_log_back_from_both_shapes_without_parsing_the_bundle() {
    for shape in [SkribShape::ExplodedFolder, SkribShape::ZipFile] {
        let mut b = bundle();
        history::record(&mut b, now());
        let expected = b.history.entries.len();

        let (_dir, path, _back) = round_trip(&b, shape);
        let loaded = history::load(&path);

        assert_eq!(
            loaded.entries.len(),
            expected,
            "history::load must recover the log for {shape:?} — it is what every \
             save uses to carry history forward",
        );
        for e in &loaded.entries {
            assert!(loaded.blobs.contains_key(&e.hash));
        }
    }
}

#[test]
fn load_of_a_project_with_no_history_is_empty_not_an_error() {
    let (_dir, path, _back) = round_trip(&bundle(), SkribShape::ZipFile);
    assert!(history::load(&path).is_empty());
    assert!(history::load("/nonexistent/Novel.skrib").is_empty());
}

#[test]
fn a_corrupt_index_degrades_to_no_history_and_still_opens_the_project() {
    let mut b = bundle();
    history::record(&mut b, now());
    let dir = tempfile::tempdir().expect("tmp");
    let root = dir.path().join("Novel");
    let path = root.to_string_lossy().into_owned();
    write_bundle(&path, SkribShape::ExplodedFolder, &b).expect("write");

    std::fs::write(root.join(history::HISTORY_INDEX), b"{ this is not ron").expect("corrupt");

    // The manuscript is not a convenience: a broken history index must never be
    // able to lock a writer out of their book.
    let back = read_bundle(&path).expect("a corrupt history index must not fail the open");
    assert!(back.history.is_empty());
    assert!(
        !back.binders.is_empty(),
        "the manuscript itself must still be there",
    );
    assert!(history::load(&path).is_empty());
}

/// What a save asks: a history that is there and cannot be read is said, so the
/// save does not write the project back without its past.
#[test]
fn a_save_is_told_when_the_history_is_there_and_unreadable() {
    let mut b = bundle();
    history::record(&mut b, now());
    let dir = tempfile::tempdir().expect("tmp");

    // A folder whose index no longer parses.
    let root = dir.path().join("Novel");
    let folder = root.to_string_lossy().into_owned();
    write_bundle(&folder, SkribShape::ExplodedFolder, &b).expect("write");
    assert!(!history::try_load(&folder).expect("whole").is_empty());
    std::fs::write(root.join(history::HISTORY_INDEX), b"{ this is not ron").expect("corrupt");
    assert!(history::try_load(&folder).is_err());

    // A single file that is no longer an archive.
    let zip = dir.path().join("Novel.skrib");
    let single = zip.to_string_lossy().into_owned();
    write_bundle(&single, SkribShape::ZipFile, &b).expect("write");
    assert!(!history::try_load(&single).expect("whole").is_empty());
    let whole = std::fs::read(&zip).expect("read");
    std::fs::write(&zip, &whole[..whole.len() / 2]).expect("truncate");
    assert!(history::try_load(&single).is_err());
}

/// The states that are not a failure: nothing there, and a project with no history.
#[test]
fn a_save_is_not_stopped_by_a_history_that_does_not_exist() {
    let dir = tempfile::tempdir().expect("tmp");
    let missing = dir.path().join("Novel.skrib");
    assert!(
        history::try_load(&missing.to_string_lossy())
            .expect("nothing there")
            .is_empty()
    );
    for shape in [SkribShape::ExplodedFolder, SkribShape::ZipFile] {
        let (_dir, path, _back) = round_trip(&bundle(), shape);
        assert!(history::try_load(&path).expect("no history yet").is_empty());
    }
    // A file of another kind at the path holds no history of ours.
    let other = dir.path().join("notes.txt");
    std::fs::write(&other, b"plain text").expect("write");
    assert!(
        history::try_load(&other.to_string_lossy())
            .expect("not a project")
            .is_empty()
    );
}

#[test]
fn an_emptied_log_removes_its_index_rather_than_leaving_a_stale_one() {
    let mut b = bundle();
    history::record(&mut b, now());
    let dir = tempfile::tempdir().expect("tmp");
    let root = dir.path().join("Novel");
    let path = root.to_string_lossy().into_owned();
    write_bundle(&path, SkribShape::ExplodedFolder, &b).expect("write");
    assert!(root.join(history::HISTORY_INDEX).exists());

    b.history = history::HistoryLog::default();
    write_bundle(&path, SkribShape::ExplodedFolder, &b).expect("rewrite");

    assert!(
        !root.join(history::HISTORY_INDEX).exists(),
        "an emptied log must not leave an index behind for the next load to resurrect",
    );
}

/// Replace one member of the zip at `path`, keeping every other member as it was.
fn rewrite_zip_member(path: &str, member: &str, contents: &[u8]) {
    use std::io::{Read, Write};
    use zip::write::SimpleFileOptions;

    let bytes = std::fs::read(path).expect("read zip");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("open zip");
    let file = std::fs::File::create(path).expect("rewrite zip");
    let mut writer = zip::ZipWriter::new(file);
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).expect("entry");
        let name = entry.name().expect("entry name").into_owned();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).expect("entry bytes");
        writer
            .start_file(name.as_str(), SimpleFileOptions::default())
            .expect("start member");
        let replaced = if name == member { contents } else { &data[..] };
        writer.write_all(replaced).expect("write member");
    }
    writer.finish().expect("finish zip");
}

/// A blob whose paragraph holds more lines than the ceiling, which `read_bundle` joins
/// into one line rather than refusing, is kept by `history::load` the same way: joined,
/// with every entry naming it. Before, such a blob was dropped with its entries, and a
/// pasted preformatted passage cost its row the whole of its past, at every later save
/// as well, since a save carries forward only the log it reads.
#[test]
fn history_load_keeps_a_blob_whose_lines_the_load_joins_in_both_shapes() {
    for (name, held, _) in super::djot_depth::tests::joined_by_the_load() {
        let Ok(joined) = super::djot_depth::admit(held.clone()) else {
            panic!("{name}: the load joins it");
        };
        for shape in [SkribShape::ExplodedFolder, SkribShape::ZipFile] {
            let mut b = bundle();
            history::record(&mut b, now());
            let recorded = b.history.entries.len();
            let planted = b.history.entries[0].hash.clone();

            let dir = tempfile::tempdir().expect("tmp");
            let path = dir
                .path()
                .join("Novel.skrib")
                .to_string_lossy()
                .into_owned();
            write_bundle(&path, shape, &b).expect("write");
            let member = history::blob_relpath(&planted);
            match shape {
                SkribShape::ExplodedFolder => {
                    let root = super::shape::folder_root(&path);
                    std::fs::write(root.join(&member), &held).expect("plant the blob");
                }
                _ => rewrite_zip_member(&path, &member, held.as_bytes()),
            }

            let loaded = history::load(&path);
            assert_eq!(
                loaded.blobs.get(&planted),
                Some(&joined),
                "{name}, {shape:?}: kept, its lines joined"
            );
            assert_eq!(
                loaded.entries.len(),
                recorded,
                "{name}, {shape:?}: every entry is kept"
            );
            let parsed = super::djot_depth::tests::parse_on_a_long_operation_stack(joined.clone());
            assert!(parsed.is_ok(), "{name}, {shape:?}: {parsed:?}");
        }
    }
}

/// `history::load` is how the Versions dock reads a project's past, and it parses
/// every blob it shows. `read_bundle` refuses a blob nested past the Djot ceiling
/// (the parser's recursion is unbounded and a stack overflow aborts the process);
/// `load` read the same blob unchecked, so the one reader that skipped the check
/// was the one whose output is parsed. Both shapes, because they are two readers,
/// and every shape of nesting, because the ceiling missed all but the first until
/// it counted every kind of container: a blob that got through is parsed here, as
/// the Versions dock would, and aborts the test binary.
#[test]
fn history_load_drops_a_blob_nested_past_the_djot_ceiling_in_both_shapes() {
    // With the Djot the parser cannot be given though it nests nothing: a heading
    // deeper than it counts, paragraphs it takes minutes to read, and paragraphs that
    // keep something open over more lines than its stack holds.
    let beyond = super::djot_depth::tests::beyond_the_parser()
        .into_iter()
        .map(|(name, text, _)| (name, text));
    for (name, deep) in super::djot_depth::tests::past_the_parsers_limit()
        .into_iter()
        .chain(beyond)
    {
        for shape in [SkribShape::ExplodedFolder, SkribShape::ZipFile] {
            let mut b = bundle();
            history::record(&mut b, now());
            let recorded = b.history.entries.len();
            assert!(recorded >= 2, "the fixture must record more than one row");
            let hostile = b.history.entries[0].hash.clone();
            let shared = b
                .history
                .entries
                .iter()
                .filter(|e| e.hash == hostile)
                .count();

            let dir = tempfile::tempdir().expect("tmp");
            let path = dir
                .path()
                .join("Novel.skrib")
                .to_string_lossy()
                .into_owned();
            write_bundle(&path, shape, &b).expect("write");
            let member = history::blob_relpath(&hostile);
            match shape {
                SkribShape::ExplodedFolder => {
                    let root = super::shape::folder_root(&path);
                    std::fs::write(root.join(&member), &deep).expect("plant the blob");
                }
                _ => rewrite_zip_member(&path, &member, deep.as_bytes()),
            }

            let loaded = history::load(&path);

            if let Some(kept) = loaded.blobs.get(&hostile) {
                let parsed =
                    super::djot_depth::tests::parse_on_a_long_operation_stack(kept.clone());
                panic!("{name}, {shape:?}: a blob past the Djot ceiling was kept: {parsed:?}");
            }
            assert!(
                loaded.entries.iter().all(|e| e.hash != hostile),
                "{name}, {shape:?}: its entries go with it, so the log never claims prose it \
                 cannot produce",
            );
            assert_eq!(
                loaded.entries.len(),
                recorded - shared,
                "{name}, {shape:?}: every other row's history must survive",
            );
        }
    }
}

// ── Versions of another line ─────────────────────────────────────────────────

/// A version another line recorded is not what a save compares the text
/// with: when this line's own newest version of a text is another one, the
/// text as it is now is recorded as this line's, even if the other line
/// recorded the very same words.
#[test]
fn a_save_compares_a_text_with_its_own_lines_newest_version_only() {
    let mut b = bundle();
    history::record(&mut b, now());
    let item = b
        .binders
        .iter_mut()
        .flat_map(|bb| &mut bb.items)
        .find(|i| !i.item.prose_refs.is_empty())
        .expect("a row with prose");
    let (uid, role, file_id) = (
        item.item.uid,
        item.item.prose_refs[0].role.clone(),
        item.item.prose_refs[0].file_id,
    );
    item.prose.insert(file_id, "Written there.".to_string());
    // Another computer's save recorded these words, and this file keeps that
    // version as its line's.
    history::record(&mut b, now() + chrono::Duration::hours(1));
    let theirs = b.history.entries.len() - 1;
    b.history.entries[theirs].another_line = true;
    let before = b.history.entries.len();

    history::record(&mut b, now() + chrono::Duration::hours(2));

    assert_eq!(b.history.entries.len(), before + 1);
    let own = b.history.entries.last().expect("an entry");
    assert_eq!((own.item_uid, &own.role), (uid, &role));
    assert!(!own.another_line);
    assert_eq!(own.hash, b.history.entries[theirs].hash);
}

/// Thinning never lets a busy other line push this line's own versions out:
/// each keeps its own newest whatever their age.
#[test]
fn versions_of_another_line_are_thinned_apart_from_this_lines() {
    let mut b = bundle();
    history::record(&mut b, now());
    let item = b
        .binders
        .iter_mut()
        .flat_map(|bb| &mut bb.items)
        .find(|i| !i.item.prose_refs.is_empty())
        .expect("a row with prose");
    let file_id = item.item.prose_refs[0].file_id;
    let uid = item.item.uid;
    let mut own_drafts = Vec::new();
    // Two drafts of this line, then many of another line's, in one hour.
    for (minute, other) in [
        (1, false),
        (2, false),
        (3, true),
        (4, true),
        (5, true),
        (6, true),
    ] {
        let text = format!("Draft at minute {minute}.");
        let item = b
            .binders
            .iter_mut()
            .flat_map(|bb| &mut bb.items)
            .find(|i| i.item.uid == uid)
            .expect("the row");
        item.prose.insert(file_id, text.clone());
        history::record(&mut b, now() + chrono::Duration::minutes(minute));
        if let Some(last) = b.history.entries.last_mut() {
            last.another_line = other;
        }
        if !other {
            own_drafts.push(text);
        }
    }

    history::thin(
        &mut b.history,
        &history::DEFAULT_POLICY,
        history::DEFAULT_MIN_KEEP,
        now() + chrono::Duration::minutes(10),
    );

    let kept: Vec<&str> = b
        .history
        .entries
        .iter()
        .filter(|e| e.item_uid == uid && !e.another_line)
        .filter_map(|e| b.history.blobs.get(&e.hash).map(String::as_str))
        .collect();
    for draft in &own_drafts {
        assert!(
            kept.contains(&draft.as_str()),
            "{draft} was thinned: {kept:?}"
        );
    }
    assert!(
        b.history
            .entries
            .iter()
            .filter(|e| e.item_uid == uid && e.another_line)
            .count()
            <= history::DEFAULT_MIN_KEEP as usize + 1,
        "the other line's versions are thinned too"
    );
}

/// The mark survives a write in both shapes, and a log whose versions carry
/// none is written as before.
#[test]
fn the_mark_of_another_line_survives_a_write() {
    for shape in [SkribShape::ZipFile, SkribShape::ExplodedFolder] {
        let mut b = bundle();
        if shape == SkribShape::ExplodedFolder {
            b.manifest.shape = ShapeTag::Folder;
        }
        history::record(&mut b, now());
        b.history.entries[0].another_line = true;
        let (_dir, _path, back) = round_trip(&b, shape);
        assert_eq!(
            back.history
                .entries
                .iter()
                .map(|e| e.another_line)
                .collect::<Vec<_>>(),
            b.history
                .entries
                .iter()
                .map(|e| e.another_line)
                .collect::<Vec<_>>()
        );
    }
    let mut plain = bundle();
    history::record(&mut plain, now());
    let text = ron::ser::to_string(&plain.history.entries).expect("ron");
    assert!(!text.contains("another_line"), "{text}");
}
