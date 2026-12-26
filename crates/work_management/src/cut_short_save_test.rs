// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A project kept as a folder, really opened, edited and saved, its save stopped after
//! every single change it makes to the disk. The store numbers every row anew at each
//! opening, so what the save writes and what is there bear other numbers.
//! `skrib_format::cut_short_tests` holds the many edits; this holds that the real
//! sessions around them agree: the one that was stopped, and the next.

use super::*;
use crate::disk_baseline::{FolderDecision, OUTCOME_SAVED, decide_folder};
use std::collections::BTreeMap;
use std::path::Path;
use uuid::Uuid;

/// The project's store, its binders and items by uid.
struct Session(Computer);

impl Session {
    fn open(root: &Path) -> Session {
        Session(Computer::open(root))
    }

    fn binder(&self, name: &str) -> u64 {
        let binders = self.0.db.get_store().binders.read().unwrap();
        binders.values().find(|b| b.name == name).unwrap().id
    }

    /// The names of the binders, in the project's order.
    fn names(&self) -> Vec<String> {
        let work = live_work_id(&self.0.db);
        let store = self.0.db.get_store();
        let order = store.jn_binder_from_work_binders.read().unwrap();
        let binders = store.binders.read().unwrap();
        let order = order.get(&work).unwrap().iter();
        order
            .map(|id| binders.get(id).unwrap().name.clone())
            .collect()
    }

    fn rename(&self, from: &str, to: &str) {
        let id = self.binder(from);
        let mut binders = self.0.db.get_store().binders.write().unwrap();
        let mut binder = binders.get(&id).unwrap().clone();
        binder.name = to.into();
        binders.insert(id, binder);
    }

    fn turn_binders_round(&self) {
        let work = live_work_id(&self.0.db);
        let store = self.0.db.get_store();
        let mut order = store.jn_binder_from_work_binders.write().unwrap();
        let turned: Vec<u64> = order.get(&work).unwrap().iter().rev().copied().collect();
        order.insert(work, turned);
    }

    /// Take the last item of the binder `from` to the end of the binder `to`.
    fn move_last_item(&self, from: &str, to: &str) {
        let (from, to) = (self.binder(from), self.binder(to));
        let store = self.0.db.get_store();
        let mut items = store
            .jn_binder_item_from_binder_binder_items
            .write()
            .unwrap();
        let mut left = items.get(&from).unwrap().clone();
        let mut there = items.get(&to).cloned().unwrap_or_default();
        there.push(left.pop().expect("an item to move"));
        items.insert(from, left);
        items.insert(to, there);
    }

    fn try_save(&self) -> anyhow::Result<crate::SaveResultDto> {
        SaveWorkUseCase::new(
            Box::new(SaveWorkUnitOfWorkFactory::new(&self.0.db, &self.0.hub)),
            &SaveWorkDto {
                work_id: live_work_id(&self.0.db),
                ..Default::default()
            },
        )
        .execute(Box::new(|_| {}), Arc::new(AtomicBool::new(false)))
    }
}

/// What the edits below change: the binders in order, and for each item its binder,
/// its title and its texts.
#[derive(Debug, Clone, PartialEq)]
struct Holds {
    binders: Vec<(Uuid, String)>,
    items: BTreeMap<Uuid, (Uuid, String, Vec<String>)>,
}

fn holds(root: &Path) -> anyhow::Result<Holds> {
    let bundle = skrib::read_bundle(root.to_str().unwrap())?;
    let mut items = BTreeMap::new();
    for bb in &bundle.binders {
        for it in &bb.items {
            let short = it.item.inline_contents.iter().map(|c| c.text.clone());
            let texts = short.chain(it.prose.values().cloned()).collect();
            let what = (bb.binder.uid, it.item.title.clone(), texts);
            assert!(items.insert(it.item.uid, what).is_none(), "an item twice");
        }
    }
    let binders = bundle.binders.iter();
    Ok(Holds {
        binders: binders
            .map(|bb| (bb.binder.uid, bb.binder.name.clone()))
            .collect(),
        items,
    })
}

fn copy(from: &Path, to: &Path) {
    if to.exists() {
        std::fs::remove_dir_all(to).unwrap();
    }
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

type Edit = fn(&Session);

#[test]
fn a_reopened_folder_whose_save_stops_anywhere_opens_and_saves() {
    let dir = tempfile::tempdir().unwrap();
    let (before, root) = (dir.path().join("before"), dir.path().join("Novel"));

    // Another session wrote it, after turning the binders round: their numbers run
    // against their order.
    let mut bundle = sample_bundle();
    bundle.manifest.shape = ShapeTag::Folder;
    skrib::write_bundle(
        before.to_str().unwrap(),
        SkribShape::ExplodedFolder,
        &bundle,
    )
    .unwrap();
    decide_folder(&before, FolderDecision::Trust);
    let earlier = Session::open(&before);
    earlier.turn_binders_round();
    assert_eq!(earlier.try_save().unwrap().outcome, OUTCOME_SAVED);
    drop(earlier);
    let was = holds(&before).unwrap();
    assert_eq!(was.binders.len(), 2);

    let edits: [Edit; 4] = [
        |s| s.0.retitle("Only the title"),
        |s| s.turn_binders_round(),
        |s| {
            s.rename(&s.names()[0], "Zzz");
        },
        |s| {
            let names = s.names();
            s.move_last_item(&names[0], &names[1]);
            s.rename(&names[1], "Aaa");
            s.turn_binders_round();
        },
    ];
    for (which, edit) in edits.into_iter().enumerate() {
        // The same, not stopped: what the writer wanted.
        copy(&before, &root);
        let session = Session::open(&root);
        edit(&session);
        assert_eq!(session.try_save().unwrap().outcome, OUTCOME_SAVED);
        let wanted = holds(&root).unwrap();
        drop(session);

        let mut steps = 0;
        loop {
            let when = format!("edit {which}, stopped after {steps}");
            copy(&before, &root);
            let session = Session::open(&root);
            edit(&session);
            let (saved, stopped) = skrib::cut_short::after(steps, || session.try_save());
            if !stopped {
                assert_eq!(saved.unwrap().outcome, OUTCOME_SAVED, "{when}");
                break;
            }
            let got = holds(&root).unwrap_or_else(|e| panic!("{when}: does not open: {e:#}"));
            let order = |h: &Holds| h.binders.iter().map(|b| b.0).collect::<Vec<_>>();
            assert!(
                [order(&was), order(&wanted)].contains(&order(&got)),
                "{when}: {:?}",
                got.binders
            );
            assert!(got.items.keys().eq(was.items.keys()), "{when}: items lost");
            for (uid, is) in &got.items {
                let sides = [&was.items[uid], &wanted.items[uid]];
                assert!(sides.iter().any(|side| side.0 == is.0), "{when}: {uid}");
                assert!(sides.iter().any(|side| side.1 == is.1), "{when}: {uid}");
                assert!(sides.iter().any(|side| side.2 == is.2), "{when}: {uid}");
            }

            // The computer went down: another session opens what is there, and saves.
            let left = dir.path().join("left");
            copy(&root, &left);
            decide_folder(&left, FolderDecision::Accept);
            let next = Session::open(&left);
            assert_eq!(
                next.0.db.get_store().binder_items.read().unwrap().len(),
                was.items.len(),
                "{when}"
            );
            assert_eq!(next.try_save().unwrap().outcome, OUTCOME_SAVED, "{when}");
            assert_eq!(holds(&left).unwrap(), got, "{when}: the next session");
            drop(next);

            // The session is still there (a full disk, say): it saves again.
            assert_eq!(session.try_save().unwrap().outcome, OUTCOME_SAVED, "{when}");
            assert_eq!(holds(&root).unwrap(), wanted, "{when}: saved again");
            steps += 1;
        }
        assert!(steps >= 4, "edit {which}: only {steps} changes to the disk");
    }
}

/// A folder an earlier build left half written, with nothing left to tell which tag an
/// item had: the writer is told so before writing into it, whatever was decided about
/// the folder without having been told, and once only.
#[test]
fn what_may_be_wrong_in_a_half_written_folder_is_said_until_accepted() {
    use crate::disk_baseline::{Links, answer_folder, folder_reasons_now, reading, shown_mark};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Novel");
    let mut bundle = sample_bundle();
    bundle.manifest.shape = ShapeTag::Folder;
    bundle.binders[0].items[0].item.tag_ids = vec![bundle.tags[0].file_id];
    skrib::write_bundle(root.to_str().unwrap(), SkribShape::ExplodedFolder, &bundle).unwrap();
    // Whole, and with no seal, as an earlier build left it: nothing is said.
    let said = |s: &Session| {
        reading(common::open_work::OpenWork::of(
            &s.0.db,
            live_work_id(&s.0.db),
        ))
    };
    assert!(!root.join("seal.ron").exists());
    assert_eq!(said(&Session::open(&root)), None);

    let tags = std::fs::read_to_string(root.join("tags.ron")).unwrap();
    let mut rows: Vec<skrib::BinderTagFile> = ron::from_str(&tags).unwrap();
    rows.iter_mut().for_each(|row| row.file_id += 5000);
    std::fs::write(root.join("tags.ron"), ron::to_string(&rows).unwrap()).unwrap();
    let doubt = skrib::seal::Reason::Doubtful {
        links: vec![Links::Tags],
    };
    let doubt = serde_json::to_string(&[doubt]).unwrap();

    let session = Session::open(&root);
    assert_eq!(said(&session), Some(doubt.clone()));
    assert_eq!(folder_reasons_now(&root), Some(doubt.clone()));
    assert_ne!(session.try_save().unwrap().outcome, OUTCOME_SAVED);
    drop(session);
    // Never judged, by a decision made when nothing was wrong.
    decide_folder(&root, FolderDecision::Trust);
    let session = Session::open(&root);
    assert_eq!(said(&session), Some(doubt.clone()));

    let mark = shown_mark(&root, &doubt);
    answer_folder(&root, FolderDecision::Accept, &doubt, mark.as_deref());
    let session = Session::open(&root);
    assert_eq!(said(&session), None, "the writer agreed to it");
    assert_eq!(session.try_save().unwrap().outcome, OUTCOME_SAVED);
    drop(session);
    assert_eq!(said(&Session::open(&root)), None, "and is not asked again");
}
