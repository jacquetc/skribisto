// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A save into a project folder something else is writing into: the door of
//! `folder_io`, the seal, and what a save would remove.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::bundle::{ShapeTag, WorkBundle};
use super::folder_io::{FolderChanged, FolderTerms, plan_removals, write_folder_checked};
use super::folder_state::{Listing, path_of};
use super::reader::read_bundle;
use super::seal::{self, Own, SealState};
use super::shape::MANIFEST_NAME;
use super::tests::{build_bundle, build_bundle_with, prose_paths};

fn own() -> Own {
    Own {
        device: "0a1b2c3d".into(),
        host: "bureau".into(),
        label: "Bureau".into(),
    }
}

/// A project saved once into a new folder, and what its session knows.
fn saved() -> (tempfile::TempDir, PathBuf, WorkBundle, FolderTerms) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    let bundle = build_bundle(ShapeTag::Folder);
    let mut terms = FolderTerms {
        own: own(),
        ..FolderTerms::default()
    };
    write_folder_checked(&root, &bundle, &mut terms).expect("the first save");
    (dir, root, bundle, terms)
}

fn changed(outcome: anyhow::Result<()>) -> FolderChanged {
    let e = outcome.expect_err("the save is stopped");
    e.downcast_ref::<FolderChanged>()
        .unwrap_or_else(|| panic!("a FolderChanged, got {e:#}"))
        .clone()
}

fn reopen(root: &Path) -> WorkBundle {
    read_bundle(root.join(MANIFEST_NAME).to_str().unwrap()).expect("reads back")
}

/// The first prose file of the bundle, as a listing spells it.
fn a_prose(bundle: &WorkBundle) -> String {
    prose_paths(bundle)
        .into_iter()
        .next()
        .expect("a prose file")
}

#[test]
fn a_save_leaves_the_folder_as_its_session_knows_it_and_sealed() {
    let (_dir, root, bundle, mut terms) = saved();
    assert_eq!(terms.known, Listing::scan(&root).unwrap());
    let seal = seal::read(&root).expect("a seal");
    assert_eq!(seal.state, SealState::Complete);
    assert_eq!(seal.listing(), terms.known);
    assert!(seal.is_by(&own()));
    assert!(
        !terms.known.files.contains_key(seal::SEAL_NAME),
        "the seal is about the listing, not in it"
    );

    // Saved again with nothing changed: nothing differs, nothing is refused.
    let before = terms.known.clone();
    write_folder_checked(&root, &bundle, &mut terms).expect("the second save");
    assert_eq!(terms.known, before);
    // And the project reads back, without the seal as a file of its own.
    let back = reopen(&root);
    assert!(!back.carried.contains_key(seal::SEAL_NAME));
}

#[test]
fn a_file_changed_by_something_else_stops_the_save_before_its_first_byte() {
    let (_dir, root, bundle, mut terms) = saved();
    let prose = a_prose(&bundle);
    fs::write(path_of(&root, &prose), "the other computer's words").unwrap();
    let before = Listing::scan(&root).unwrap();

    let stopped = changed(write_folder_checked(&root, &bundle, &mut terms));
    assert_eq!(stopped.diff.changed, std::slice::from_ref(&prose));
    assert!(!stopped.partly_written);
    assert_eq!(Listing::scan(&root).unwrap(), before, "nothing was written");
    assert_eq!(
        fs::read_to_string(path_of(&root, &prose)).unwrap(),
        "the other computer's words"
    );
    assert_eq!(
        seal::read(&root).unwrap().state,
        SealState::Complete,
        "not even the seal"
    );
}

#[test]
fn a_file_that_appeared_or_went_stops_the_save_too() {
    let (_dir, root, bundle, mut terms) = saved();
    let late = "binders/00-late/text/9-late.djot";
    fs::create_dir_all(path_of(&root, late).parent().unwrap()).unwrap();
    fs::write(path_of(&root, late), "arrived").unwrap();
    let stopped = changed(write_folder_checked(&root, &bundle, &mut terms));
    assert_eq!(stopped.diff.added, [late]);
    assert!(path_of(&root, late).exists(), "and is not pruned");
    fs::remove_file(path_of(&root, late)).unwrap();
    fs::remove_dir_all(root.join("binders/00-late")).unwrap();

    let prose = a_prose(&bundle);
    fs::remove_file(path_of(&root, &prose)).unwrap();
    let stopped = changed(write_folder_checked(&root, &bundle, &mut terms));
    assert_eq!(stopped.diff.removed, [prose]);
}

#[test]
fn a_new_project_is_written_only_where_nothing_is() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("tags.ron"), "someone else's").unwrap();
    let mut terms = FolderTerms::default();
    let stopped = changed(write_folder_checked(
        &root,
        &build_bundle(ShapeTag::Folder),
        &mut terms,
    ));
    assert_eq!(stopped.diff.added, ["tags.ron"]);
    assert_eq!(
        fs::read_to_string(root.join("tags.ron")).unwrap(),
        "someone else's"
    );
    assert!(!root.join(MANIFEST_NAME).exists());
}

#[test]
fn what_this_session_wrote_outside_a_save_is_its_own() {
    let (_dir, root, bundle, mut terms) = saved();
    // A picture pasted and taken out again before the save: in `assets/`,
    // named by no row.
    let pasted = "assets/0123456789abcdef.png";
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::write(path_of(&root, pasted), b"\x89PNG").unwrap();
    terms.own_writes.insert(
        pasted.to_string(),
        Some(super::folder_state::OwnWrite {
            len: 4,
            digest: blake3::hash(b"\x89PNG").to_hex().to_string(),
        }),
    );
    write_folder_checked(&root, &bundle, &mut terms).expect("its own picture is no change");
    assert!(
        !path_of(&root, pasted).exists(),
        "and, named by no row, it is pruned like any picture of the session's"
    );
    assert_eq!(terms.known, Listing::scan(&root).unwrap());
}

#[test]
fn a_file_that_is_not_what_the_session_knows_is_not_written_over_at_its_turn() {
    let (_dir, root, bundle, mut terms) = saved();
    // The look each file gets right before it is replaced, on its own: the
    // session rewrites one scene and the disk holds the other computer's
    // version of it. Staged by running the write without its look at the whole
    // folder, as if the file had landed after that look; nothing here changes
    // the disk while the write runs.
    let prose = a_prose(&bundle);
    let mut edited = bundle.clone();
    for binder in &mut edited.binders {
        for item in &mut binder.items {
            for text in item.prose.values_mut() {
                text.push_str("\n\nA new paragraph.\n");
            }
        }
    }
    let theirs = "the other computer's words";
    fs::write(path_of(&root, &prose), theirs).unwrap();
    // Pass the whole-folder check by hand, as if the file had landed after it.
    let mut door_terms = terms.clone();
    let stopped = {
        // The session believes the folder is as it was, apart from nothing:
        // run the write itself under the door with that belief.
        let known = std::mem::take(&mut door_terms.known);
        super::folder_io::write_under_door_for_tests(&root, &edited, known, &mut door_terms)
    };
    let stopped = changed(stopped);
    assert_eq!(stopped.diff.changed, std::slice::from_ref(&prose));
    assert_eq!(fs::read_to_string(path_of(&root, &prose)).unwrap(), theirs);
    // What the save did write before it stopped, the session now knows.
    let disk = Listing::scan(&root).unwrap();
    let diff = door_terms.known.diff(&disk);
    assert_eq!(diff.changed, [prose], "everything else is known as it is");
    assert!(diff.added.is_empty() && diff.removed.is_empty());
    terms.known = door_terms.known;
    // And the folder is not written again until it is what the session knows.
    changed(write_folder_checked(&root, &edited, &mut terms));
}

#[test]
fn a_save_cut_short_leaves_the_seal_saying_so() {
    let (_dir, root, bundle, mut terms) = saved();
    let mut broken = bundle.clone();
    // A bundle the writer refuses half way: a prose row with no text.
    let dropped = broken
        .binders
        .iter_mut()
        .flat_map(|b| &mut b.items)
        .find_map(|item| item.prose.pop_first());
    assert!(dropped.is_some(), "the fixture has prose");
    let e = write_folder_checked(&root, &broken, &mut terms).expect_err("the save fails");
    assert!(e.downcast_ref::<FolderChanged>().is_none(), "{e:#}");
    assert_eq!(seal::read(&root).unwrap().state, SealState::Saving);
    assert_eq!(
        seal::judge(
            &Listing::scan(&root).unwrap(),
            seal::read(&root).as_ref(),
            seal::SEALED_FROM,
            &own(),
            &[],
            &BTreeSet::new()
        ),
        seal::Health::Reading(vec![seal::Reason::InterruptedHere])
    );
    // The session knows the folder as the failed save left it, so the next
    // save goes through and seals it.
    write_folder_checked(&root, &bundle, &mut terms).expect("the next save");
    assert_eq!(seal::read(&root).unwrap().state, SealState::Complete);
    assert_eq!(terms.known, Listing::scan(&root).unwrap());
}

#[test]
fn a_binder_s_folder_goes_file_by_file_and_keeps_what_the_session_does_not_know() {
    let (_dir, root, bundle, mut terms) = saved();
    // The writer renames the binder: it gets another folder, and the one it
    // had goes.
    let renamed = build_bundle_with(ShapeTag::Folder, |s| {
        s.binders[0].binder.name = format!("{} renamed", s.binders[0].binder.name);
    });
    let uid = bundle.binders[0].binder.uid.to_string();
    let folder = fs::read_dir(root.join("binders"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| fs::read_to_string(p.join("items.ron")).is_ok_and(|text| text.contains(&uid)))
        .expect("the binder's folder");
    // A sync client's own file in that folder: hidden, never listed.
    fs::write(folder.join(".sync-state"), "client").unwrap();
    fs::write(folder.join(".DS_Store"), "litter").unwrap();

    write_folder_checked(&root, &renamed, &mut terms).expect("saved under the new name");
    assert!(!folder.join("items.ron").exists());
    assert!(!folder.join("text").exists());
    assert!(
        folder.join(".sync-state").exists(),
        "a file that is not the project's is not removed with the folder"
    );
    assert!(!folder.join(".DS_Store").exists(), "litter is");
    assert_eq!(terms.known, Listing::scan(&root).unwrap());
    reopen(&root);
}

#[test]
fn a_folder_just_saved_would_lose_nothing_to_a_save() {
    let (_dir, root, _bundle, _terms) = saved();
    let back = reopen(&root);
    assert_eq!(plan_removals(&root, &back).unwrap(), Vec::<String>::new());
    let before = Listing::scan(&root).unwrap();
    plan_removals(&root, &back).unwrap();
    assert_eq!(
        Listing::scan(&root).unwrap(),
        before,
        "planning touches nothing"
    );
}

#[test]
fn a_text_no_list_names_is_what_a_save_would_remove() {
    let (_dir, root, bundle, _terms) = saved();
    // A scene from the other computer, arrived before the list that names it.
    let prose = a_prose(&bundle);
    let late = path_of(&root, &prose).with_file_name("99-late-scene.djot");
    fs::write(&late, "arrived early").unwrap();
    let back = reopen(&root);
    let removals = plan_removals(&root, &back).unwrap();
    assert_eq!(removals.len(), 1, "{removals:?}");
    assert!(removals[0].ends_with("99-late-scene.djot"));
    assert!(late.exists());

    // Kept by the writer: no save removes it.
    let mut terms = FolderTerms {
        known: Listing::scan(&root).unwrap(),
        unnamed: removals.iter().cloned().collect(),
        own: own(),
        ..FolderTerms::default()
    };
    write_folder_checked(&root, &back, &mut terms).expect("saved");
    assert!(late.exists());
    assert_eq!(terms.known, Listing::scan(&root).unwrap());

    // The project is closed and opened again: the session that kept the file
    // is gone, and its word is in the seal.
    let sealed = seal::read(&root).expect("a seal");
    assert_eq!(sealed.kept, removals.iter().cloned().collect());
    let again = reopen(&root);
    let listing = Listing::scan(&root).unwrap();
    let orphans = plan_removals(&root, &again).unwrap();
    assert_eq!(orphans, removals, "still named by no list");
    assert_eq!(
        seal::judge(
            &listing,
            Some(&sealed),
            seal::SEALED_FROM,
            &own(),
            &orphans,
            &BTreeSet::new()
        ),
        seal::Health::Whole
    );
    let mut later = FolderTerms {
        known: listing,
        unnamed: sealed.kept.clone(),
        own: own(),
        ..FolderTerms::default()
    };
    write_folder_checked(&root, &again, &mut later).expect("saved by the later session");
    assert!(late.exists(), "kept once, kept by every session after");
    assert_eq!(seal::read(&root).unwrap().kept, sealed.kept);

    // Removed by hand under the open session: a file it knows is gone, so the
    // save stops like for any other change, and the seal still names it.
    fs::remove_file(&late).unwrap();
    let stopped = changed(write_folder_checked(&root, &again, &mut later));
    assert_eq!(stopped.diff.removed, removals);
    assert_eq!(seal::read(&root).unwrap().kept, sealed.kept);
    // The next open takes the folder as it is, and the save of that session
    // drops the name from the list: nothing bears it any more.
    let sealed = seal::read(&root).unwrap();
    let mut opened = FolderTerms {
        known: Listing::scan(&root).unwrap(),
        unnamed: sealed.kept.clone(),
        own: own(),
        ..FolderTerms::default()
    };
    write_folder_checked(&root, &again, &mut opened).expect("saved by the session after");
    assert!(seal::read(&root).unwrap().kept.is_empty());
    assert!(opened.unnamed.is_empty());
}

#[test]
fn a_second_folder_holding_the_same_binder_is_what_a_save_would_remove() {
    let (_dir, root, _bundle, _terms) = saved();
    let first = fs::read_dir(root.join("binders"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("items.ron").exists())
        .min()
        .expect("a binder folder");
    // The other computer renamed the binder: its folder arrives under the new
    // name while the old one is still here.
    let twin = first.with_file_name("zz-renamed");
    fs::create_dir_all(twin.join("text")).unwrap();
    fs::copy(first.join("items.ron"), twin.join("items.ron")).unwrap();
    fs::write(twin.join("text/1-theirs.djot"), "their scene").unwrap();
    let back = reopen(&root);
    let removals = plan_removals(&root, &back).unwrap();
    // One of the two folders is the binder's and the other would be emptied,
    // whole: every file of it and none of the other's. Whichever it is, the
    // writer is asked before a save does it.
    let under = |folder: &Path| {
        let name = folder.file_name().unwrap().to_str().unwrap();
        let prefix = format!("binders/{name}/");
        removals
            .iter()
            .filter(|r| r.starts_with(&prefix))
            .cloned()
            .collect::<Vec<_>>()
    };
    let (theirs, ours) = (under(&twin), under(&first));
    assert!(
        theirs.is_empty() != ours.is_empty(),
        "one folder and only one: {removals:?}"
    );
    if ours.is_empty() {
        assert!(
            theirs.iter().any(|r| r.ends_with("/text/1-theirs.djot"))
                && theirs.iter().any(|r| r.ends_with("/items.ron")),
            "the twin goes with its list and its scene: {removals:?}"
        );
    } else {
        let listed = Listing::scan(&root).unwrap();
        let name = first.file_name().unwrap().to_str().unwrap();
        let all = listed
            .files
            .keys()
            .filter(|rel| rel.starts_with(&format!("binders/{name}/")))
            .count();
        assert_eq!(ours.len(), all, "every file of the first: {removals:?}");
    }
}

#[test]
fn a_stored_folder_marked_removed_goes_at_a_later_save_and_not_before() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    let with = build_bundle_with(ShapeTag::Folder, |_| {});
    let mut terms = FolderTerms {
        own: own(),
        ..FolderTerms::default()
    };
    write_folder_checked(&root, &with, &mut terms).unwrap();
    let Some(stored) = terms.known.stored.iter().next().cloned() else {
        // The fixture stores no file: nothing to prove here.
        return;
    };
    // The writer removes every stored row in this session.
    let mut without = with.clone();
    without.resources.clear();
    without.resource_blobs.clear();
    write_folder_checked(&root, &without, &mut terms).unwrap();
    assert!(
        path_of(&root, &stored).is_dir(),
        "kept for the session's Undo"
    );
    let seal = seal::read(&root).unwrap();
    assert!(seal.removed.contains(&stored));

    // A later session: its first save removes what the seal listed.
    let mut later = FolderTerms {
        known: Listing::scan(&root).unwrap(),
        remove_stored: seal.removed.clone(),
        own: own(),
        ..FolderTerms::default()
    };
    write_folder_checked(&root, &without, &mut later).unwrap();
    assert!(!path_of(&root, &stored).exists());
    assert!(later.remove_stored.is_empty());
    assert!(seal::read(&root).unwrap().removed.is_empty());
    assert_eq!(later.known, Listing::scan(&root).unwrap());

    // Unless the row came back meanwhile.
    let mut again = FolderTerms {
        own: own(),
        ..FolderTerms::default()
    };
    let other = dir.path().join("other");
    write_folder_checked(&other, &with, &mut again).unwrap();
    again.remove_stored = vec![stored.clone()];
    write_folder_checked(&other, &with, &mut again).unwrap();
    assert!(
        path_of(&other, &stored).is_dir(),
        "a live row keeps its file"
    );
}

// ── Two spellings of one name ───────────────────────────────────────────────

fn listing_of(paths: &[&str], stored: &[&str]) -> Listing {
    let mut listing = Listing::default();
    for path in paths {
        listing.files.insert(
            path.to_string(),
            super::folder_state::entry_of_bytes(path, b"x"),
        );
    }
    listing.stored = stored.iter().map(|s| s.to_string()).collect();
    listing
}

#[test]
fn a_path_is_turned_into_the_folder_s_own_spelling_of_it() {
    use super::folder_io::Spellings;
    use unicode_normalization::UnicodeNormalization;
    let nfd = |s: &str| s.nfd().collect::<String>();
    let chapter = format!(
        "binders/{}/text/{}",
        nfd("01-été"),
        nfd("1-l-île.scene.djot")
    );
    let known = listing_of(
        &[
            chapter.as_str(),
            "binders/02-Hiver/text/1-One.scene.djot",
            "tags.ron",
        ],
        &["resources/AAAAAAAA-0000-4000-8000-000000000001"],
    );
    let spellings = Spellings::of(&known);
    let is_known = |rel: &str| known.files.contains_key(rel);
    // A volume that folds names: two spellings that agree once folded are one.
    let folding = |_: &str, _: &str| true;
    // A byte-exact one: never.
    let exact = |_: &str, _: &str| false;

    // Known as spelled: no question asked of the disk.
    assert_eq!(spellings.on_disk("tags.ron", &is_known, &exact), "tags.ron");
    // The writer's composed, lowercase spelling of a file the folder spells
    // otherwise.
    assert_eq!(
        spellings.on_disk(
            "binders/01-été/text/1-l-île.scene.djot",
            &is_known,
            &folding
        ),
        chapter
    );
    assert_eq!(
        spellings.on_disk(
            "binders/02-hiver/text/1-one.scene.djot",
            &is_known,
            &folding
        ),
        "binders/02-Hiver/text/1-One.scene.djot"
    );
    // A new file lands in the folder as the folder is spelled.
    assert_eq!(
        spellings.on_disk(
            "binders/02-hiver/text/2-two.scene.djot",
            &is_known,
            &folding
        ),
        "binders/02-Hiver/text/2-two.scene.djot"
    );
    assert_eq!(
        spellings.on_disk(
            "resources/aaaaaaaa-0000-4000-8000-000000000001/report.pdf",
            &is_known,
            &folding
        ),
        "resources/AAAAAAAA-0000-4000-8000-000000000001/report.pdf"
    );
    // Where names are told apart byte for byte, each spelling is its own
    // file, and the writer's is used as given.
    for rel in [
        "binders/02-hiver/text/1-one.scene.djot",
        "binders/02-hiver/text/2-two.scene.djot",
        "binders/01-été/text/1-l-île.scene.djot",
    ] {
        assert_eq!(spellings.on_disk(rel, &is_known, &exact), rel);
    }
    // A name that only resembles another is not it.
    assert_eq!(
        spellings.on_disk(
            "binders/02-hivers/text/1-one.scene.djot",
            &is_known,
            &folding
        ),
        "binders/02-hivers/text/1-one.scene.djot"
    );
    // A session that knows nothing has nothing to respell.
    let empty = Spellings::of(&Listing::default());
    assert_eq!(empty.on_disk("a/B.djot", &|_| false, &folding), "a/B.djot");
}

/// Whether the volume holding `dir` takes two cases of a name for one file.
fn folds_case(dir: &Path) -> bool {
    fs::write(dir.join("probe-a"), b"").unwrap();
    let folds = dir.join("PROBE-A").exists();
    fs::remove_file(dir.join("probe-a")).unwrap();
    folds
}

/// Rename `from` to `to`, which may be the same name in another case.
fn respell(from: &Path, to: &Path) {
    let aside = from.with_file_name("respelling-in-progress");
    fs::rename(from, &aside).unwrap();
    fs::rename(&aside, to).unwrap();
}

#[test]
fn a_prune_keeps_the_file_a_kept_name_is_and_removes_a_twin_beside_it() {
    use super::folder_io::is_kept;
    let dir = tempfile::tempdir().unwrap();
    let keep: BTreeSet<String> = ["1-one.scene.djot".to_string()].into();
    assert!(is_kept(dir.path(), &keep, "1-one.scene.djot"));
    if folds_case(dir.path()) {
        // One file, spelled in capitals by the folder: it is the kept one.
        fs::write(dir.path().join("1-ONE.scene.djot"), b"prose").unwrap();
        assert!(is_kept(dir.path(), &keep, "1-ONE.scene.djot"));
    } else {
        // Two files side by side: the capitals are a stale twin.
        fs::write(dir.path().join("1-one.scene.djot"), b"prose").unwrap();
        fs::write(dir.path().join("1-ONE.scene.djot"), b"stale").unwrap();
        assert!(!is_kept(dir.path(), &keep, "1-ONE.scene.djot"));
    }
    assert!(!is_kept(dir.path(), &keep, "2-two.scene.djot"));
}

/// On a volume that folds case (the default on macOS and Windows): a folder
/// that spells a binder's folder and a scene in capitals is saved into as it
/// is spelled, loses nothing, and is sealed as a scan then finds it. Elsewhere
/// the situation cannot arise, the lists then name files that do not exist,
/// and the test has nothing to say.
#[test]
fn a_folder_spelled_in_another_case_is_saved_into_as_it_is_spelled() {
    let (_dir, root, bundle, _terms) = saved();
    if !folds_case(&root) {
        eprintln!("a byte-exact volume: nothing to test here");
        return;
    }
    let prose = a_prose(&bundle);
    let file = path_of(&root, &prose);
    let name = file.file_name().unwrap().to_str().unwrap().to_uppercase();
    respell(&file, &file.with_file_name(&name));
    let binder = file.parent().unwrap().parent().unwrap().to_path_buf();
    let folder = binder.file_name().unwrap().to_str().unwrap().to_uppercase();
    respell(&binder, &binder.with_file_name(&folder));

    // A session opens it: what it knows is spelled as the folder is.
    let back = reopen(&root);
    let opened = Listing::scan(&root).unwrap();
    let spelled = opened
        .files
        .keys()
        .find(|rel| rel.ends_with(&name))
        .expect("listed in capitals")
        .clone();
    assert_ne!(spelled, prose);
    assert!(
        plan_removals(&root, &back).unwrap().is_empty(),
        "a save would remove nothing"
    );
    // A scene no list names, in the folder spelled in capitals: what a save
    // would remove is named as the folder spells it, so that keeping it by
    // that name holds.
    let late_name = "99-late.scene.djot";
    let spelled_dir = path_of(&root, &spelled).parent().unwrap().to_path_buf();
    fs::write(spelled_dir.join(late_name), "arrived early").unwrap();
    let opened = Listing::scan(&root).unwrap();
    let late = opened
        .files
        .keys()
        .find(|rel| rel.ends_with(late_name))
        .expect("listed")
        .clone();
    assert_eq!(
        plan_removals(&root, &back).unwrap(),
        std::slice::from_ref(&late)
    );
    let mut terms = FolderTerms {
        known: opened.clone(),
        unnamed: [late.clone()].into(),
        own: own(),
        ..FolderTerms::default()
    };

    // Saved with nothing changed: the same folder, the same spelling.
    write_folder_checked(&root, &back, &mut terms).expect("saved unchanged");
    assert_eq!(Listing::scan(&root).unwrap(), opened);
    assert_eq!(terms.known, opened);

    // Saved with every scene rewritten.
    let mut edited = back.clone();
    for binder in &mut edited.binders {
        for item in &mut binder.items {
            for text in item.prose.values_mut() {
                text.push_str("\n\nA new paragraph.\n");
            }
        }
    }
    write_folder_checked(&root, &edited, &mut terms).expect("saved with edits");
    let disk = Listing::scan(&root).unwrap();
    assert_eq!(terms.known, disk, "known as a scan finds it");
    assert!(disk.files.contains_key(&spelled), "nothing was renamed");
    assert_eq!(disk.files.len(), opened.files.len(), "no twin, no loss");
    assert!(disk.files.contains_key(&late), "and what was kept is kept");
    assert!(
        fs::read_to_string(path_of(&root, &spelled))
            .unwrap()
            .contains("A new paragraph."),
    );
    // And the next session finds the folder as its seal says.
    let sealed = seal::read(&root).expect("a seal");
    assert!(sealed.listing().diff(&disk).is_empty());
    assert_eq!(
        seal::judge(
            &disk,
            Some(&sealed),
            seal::SEALED_FROM,
            &own(),
            &plan_removals(&root, &reopen(&root)).unwrap(),
            &BTreeSet::new()
        ),
        seal::Health::Whole
    );
}
