// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Which file is the project's own when a Save As and other writes of one project
//! cross each other, and what an extension is told of the write it is asked during.

use super::*;
use crate::bundle_contributors::{BundleContributor, SaveContext};
use crate::disk_baseline::{self, OUTCOME_SAVED};
use crate::lifecycle::{LifecycleEvent, LifecycleListener, SaveKind};
use common::open_work::OpenWork;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

type Once = Mutex<Option<Box<dyn FnOnce() + Send>>>;

/// Runs something once, the moment a plain save of one project has put its file
/// down: after the write, before the save has said what the session now expects.
struct AfterTheWrite {
    work: OpenWork,
    then: Once,
}

impl LifecycleListener for AfterTheWrite {
    fn on_event(&self, event: &LifecycleEvent) {
        if let LifecycleEvent::Saved {
            work,
            kind: SaveKind::Save,
            ..
        } = event
            && *work == self.work
        {
            let then = self.then.lock().unwrap().take();
            if let Some(then) = then {
                then();
            }
        }
    }
}

fn title_at(path: &Path) -> String {
    skrib::read_bundle(path.to_str().unwrap())
        .unwrap()
        .manifest
        .work
        .title
}

/// Where the session holds the project to be.
fn place(c: &Computer) -> std::path::PathBuf {
    disk_baseline::baseline_of(c.work()).unwrap().0
}

/// Put the path of a finished Save As in the project's information, as the window
/// does.
fn note_in_work_info(c: &Computer, path: &Path) {
    let id = live_work_id(&c.db);
    let store = c.db.get_store();
    let mut infos = store.work_infos.write().unwrap();
    let mut info = infos
        .values()
        .find(|wi| wi.work == Some(id))
        .or_else(|| infos.values().next())
        .unwrap()
        .clone();
    info.file_name = Some(path.to_str().unwrap().to_string());
    infos.insert(info.id, info);
}

/// No version of the history at `path` is said to be another line's.
fn all_versions_are_ours(path: &Path) -> bool {
    skrib::history::load(path.to_str().unwrap())
        .entries
        .iter()
        .all(|e| !e.another_line)
}

/// A long operation on another thread, stopped once it has fixed what it reads of the
/// project and before it writes anything, until it is told to go on.
struct Stopped<T> {
    go: std::sync::mpsc::Sender<()>,
    running: std::thread::JoinHandle<anyhow::Result<T>>,
}

impl<T> Stopped<T> {
    fn go_on(self) -> anyhow::Result<T> {
        self.go.send(()).unwrap();
        self.running.join().unwrap()
    }
}

fn stopped_after_reading<O>(operation: O) -> Stopped<O::Output>
where
    O: LongOperation + Send + 'static,
    O::Output: Send + 'static,
{
    let (go, wait) = std::sync::mpsc::channel();
    let (reached, there) = std::sync::mpsc::channel();
    let running = std::thread::spawn(move || {
        let calls = std::sync::atomic::AtomicUsize::new(0);
        // The first call comes before the project is read, the second while it is.
        let progress = move |_: OperationProgress| {
            if calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 1 {
                reached.send(()).unwrap();
                wait.recv().unwrap();
            }
        };
        operation.execute(Box::new(progress), Arc::new(AtomicBool::new(false)))
    });
    there.recv().unwrap();
    Stopped { go, running }
}

fn a_save(c: &Computer) -> SaveWorkUseCase {
    SaveWorkUseCase::new(
        Box::new(SaveWorkUnitOfWorkFactory::new(&c.db, &c.hub)),
        &SaveWorkDto {
            work_id: live_work_id(&c.db),
            ..Default::default()
        },
    )
}

fn a_save_as(c: &Computer, path: &Path, as_folder: bool, replace: &str) -> SaveAsUseCase {
    SaveAsUseCase::new(
        Box::new(SaveAsUnitOfWorkFactory::new(&c.db, &c.hub)),
        &SaveAsDto {
            media_root: String::new(),
            work_id: live_work_id(&c.db),
            file_name: path.to_str().unwrap().to_string(),
            as_folder,
            replace: replace.to_string(),
        },
    )
}

fn open_again(c: &Computer, path: &Path) {
    let dto = LoadWorkDto {
        media_root: String::new(),
        file_name: path.to_str().unwrap().to_string(),
    };
    work_management_controller::load_work(&c.db, &c.hub, &dto).unwrap();
}

fn title_in(c: &Computer) -> String {
    let id = live_work_id(&c.db);
    let store = c.db.get_store();
    let works = store.works.read().unwrap();
    works[&id].title.clone()
}

fn close(c: &Computer) {
    work_management_controller::close_work(
        &c.db,
        &c.hub,
        &crate::CloseWorkDto {
            work_id: live_work_id(&c.db),
        },
    )
    .unwrap();
}

/// A project open from `path`, one file or a folder.
fn a_project(path: &Path, as_folder: bool) -> Computer {
    let mut bundle = sample_bundle();
    let (shape, tag) = if as_folder {
        (SkribShape::ExplodedFolder, ShapeTag::Folder)
    } else {
        (SkribShape::ZipFile, ShapeTag::Zip)
    };
    bundle.manifest.shape = tag;
    skrib::write_bundle(path.to_str().unwrap(), shape, &bundle).unwrap();
    let here = Computer::open(path);
    assert_eq!(here.save("").outcome, OUTCOME_SAVED);
    here
}

/// The project at `path` holds `title`, opens for writing, and takes a save.
fn is_whole_with(path: &Path, title: &str) {
    assert_eq!(title_at(path), title);
    let again = Computer::open(path);
    assert_eq!(disk_baseline::reading(again.work()), None);
    again.retitle("And again");
    assert_eq!(again.save("").outcome, OUTCOME_SAVED);
    assert!(all_versions_are_ours(path));
}

/// Two saves under way as the project is closed: whichever ends last, the file or the
/// folder holds the later text, whole, and the project opens for writing.
#[test]
fn a_project_closed_while_two_saves_run_is_whole_with_the_later_text() {
    for as_folder in [true, false] {
        for later_first in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("Novel");
            let here = a_project(&path, as_folder);
            let work = here.work();
            here.retitle("One");
            let one = stopped_after_reading(a_save(&here));
            here.retitle("Two");
            let two = stopped_after_reading(a_save(&here));
            close(&here);
            let ends = if later_first { [two, one] } else { [one, two] };
            for save in ends {
                let saved = save.go_on().unwrap();
                assert_eq!(saved.outcome, OUTCOME_SAVED, "{saved:?}");
            }
            assert!(disk_baseline::baseline_of(work).is_none());
            is_whole_with(&path, "Two");
        }
    }
}

/// Closed with its last save still running and opened again in the same window: the open
/// waits for that save, reads its text, and the next save goes through.
#[test]
fn a_project_opened_again_while_its_last_save_runs_has_the_text_of_that_save() {
    for as_folder in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel");
        let here = a_project(&path, as_folder);
        here.retitle("Mine");
        let save = stopped_after_reading(a_save(&here));
        close(&here);
        let (db, hub, file_name) = (here.db.clone(), here.hub.clone(), path.clone());
        let open = std::thread::spawn(move || {
            let dto = LoadWorkDto {
                media_root: String::new(),
                file_name: file_name.to_str().unwrap().to_string(),
            };
            work_management_controller::load_work(&db, &hub, &dto).unwrap();
        });
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!open.is_finished(), "opened before the save was done");
        assert_eq!(save.go_on().unwrap().outcome, OUTCOME_SAVED);
        open.join().unwrap();
        let id = live_work_id(&here.db);
        let title = here.db.get_store().works.read().unwrap()[&id].title.clone();
        assert_eq!(title, "Mine");
        here.retitle("Next");
        assert_eq!(here.save("").outcome, OUTCOME_SAVED);
        is_whole_with(&path, "Next");
    }
}

/// The window opens a project on the thread that started its last save, reads what the
/// save says and draws. The save ends without it.
#[test]
fn a_save_ends_while_the_thread_that_started_it_opens_the_project_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Novel");
    let here = a_project(&path, true);
    here.retitle("Mine");
    // Another write of that place goes on for a while, which the save waits for.
    let (taken, there) = std::sync::mpsc::channel();
    let busy = path.clone();
    let slow = std::thread::spawn(move || {
        let lock = disk_baseline::lock(&busy);
        let _writing = disk_baseline::guard(&lock);
        taken.send(()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
    });
    there.recv().unwrap();
    let mut manager = LongOperationManager::new();
    manager.set_event_hub(&here.hub);
    let dto = SaveWorkDto {
        work_id: live_work_id(&here.db),
        ..Default::default()
    };
    work_management_controller::save_work(&here.db, &here.hub, &mut manager, &dto).unwrap();
    // It has read the project once it says so.
    std::thread::sleep(std::time::Duration::from_millis(100));
    close(&here);
    open_again(&here, &path);
    assert_eq!(title_in(&here), "Mine");
    slow.join().unwrap();
    here.retitle("Next");
    assert_eq!(here.save("").outcome, OUTCOME_SAVED);
}

/// A backup, a copy or a Save As elsewhere can take long, and leaves the project's own
/// place as it is: opening the project again waits for none of them. Ended after that,
/// they take nothing from the session that opened it.
#[test]
fn a_project_opened_again_waits_for_no_write_of_another_place() {
    for backup in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel");
        let here = a_project(&path, true);
        let backups = dir.path().join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        let elsewhere = dir.path().join("Elsewhere.skrib");
        let backups = vec![backups.to_str().unwrap().to_string()];
        let running: Box<dyn FnOnce()> = if backup {
            let backup = stopped_after_reading(BackupNowUseCase::new(
                Box::new(BackupNowUnitOfWorkFactory::new(&here.db, &here.hub)),
                &plain_backup_dto(live_work_id(&here.db), backups, vec![]),
            ));
            Box::new(|| drop(backup.go_on().unwrap()))
        } else {
            let save_as = stopped_after_reading(a_save_as(&here, &elsewhere, false, ""));
            Box::new(|| drop(save_as.go_on().unwrap()))
        };
        close(&here);
        let started = std::time::Instant::now();
        open_again(&here, &path);
        assert!(started.elapsed() < std::time::Duration::from_secs(3));
        // A picture pasted into the folder, for the next save to name.
        let pasted = path.join("assets").join("pasted.png");
        std::fs::create_dir_all(pasted.parent().unwrap()).unwrap();
        std::fs::write(&pasted, b"pasted").unwrap();
        skrib::folder_state::note_own_write(&pasted);
        running();
        assert!(!skrib::folder_state::own_writes_under(&path).is_empty());
        here.retitle("Next");
        assert_eq!(here.save("").outcome, OUTCOME_SAVED);
    }
}

/// A save the writer answered for, which another one overtook, does not say that the
/// project is saved when it is no longer there: they are asked again.
#[test]
fn an_overtaken_save_does_not_say_saved_of_a_project_that_is_gone() {
    for as_folder in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel");
        let here = a_project(&path, as_folder);
        here.retitle("One");
        let answered = stopped_after_reading(SaveWorkUseCase::new(
            Box::new(SaveWorkUnitOfWorkFactory::new(&here.db, &here.hub)),
            &SaveWorkDto {
                work_id: live_work_id(&here.db),
                replace: disk_baseline::REPLACE_NOTHING.to_string(),
                ..Default::default()
            },
        ));
        here.retitle("Two");
        assert_eq!(here.save("").outcome, OUTCOME_SAVED);
        std::fs::rename(&path, dir.path().join("elsewhere")).unwrap();
        let saved = answered.go_on().unwrap();
        assert_eq!(saved.outcome, disk_baseline::OUTCOME_MISSING_ON_DISK);
        assert!(!path.exists());
        // Answered once more, it is written with everything.
        let again = here.save(disk_baseline::REPLACE_NOTHING);
        assert_eq!(again.outcome, OUTCOME_SAVED);
        is_whole_with(&path, "Two");
    }
}

/// A save accepted before the project was closed is checked like any other after it.
#[test]
fn a_save_ending_after_a_close_does_not_write_over_another_computers_version() {
    for as_folder in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel");
        let here = a_project(&path, as_folder);
        here.retitle("Mine");
        let save = stopped_after_reading(a_save(&here));
        close(&here);
        let there = Computer::open(&path);
        there.retitle("Theirs");
        assert_eq!(there.save("").outcome, OUTCOME_SAVED);
        let saved = save.go_on().unwrap();
        assert_eq!(saved.outcome, disk_baseline::OUTCOME_CHANGED_ON_DISK);
        assert_eq!(title_at(&path), "Theirs");
    }
}

/// Of two saves under way, the one that read the project first and ends last puts no
/// older text back.
#[test]
fn an_older_save_ending_last_writes_nothing() {
    for as_folder in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel");
        let here = a_project(&path, as_folder);
        here.retitle("One");
        let older = stopped_after_reading(a_save(&here));
        here.retitle("Two");
        assert_eq!(here.save("").outcome, OUTCOME_SAVED);
        let versions = skrib::history::load(path.to_str().unwrap()).entries.len();
        let saved = older.go_on().unwrap();
        assert_eq!(saved.outcome, OUTCOME_SAVED);
        assert_eq!(saved.output_path, path.to_str().unwrap());
        assert_eq!(title_at(&path), "Two");
        let now = skrib::history::load(path.to_str().unwrap()).entries.len();
        assert_eq!(now, versions);
        here.retitle("Three");
        assert_eq!(here.save("").outcome, OUTCOME_SAVED);
        is_whole_with(&path, "Three");
    }
}

/// What was saved while a Save As ran is in the new file, whatever the shapes.
#[test]
fn a_save_as_holds_what_was_saved_while_it_ran() {
    for (from, to) in [(false, false), (false, true), (true, false), (true, true)] {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("Novel"), dir.path().join("Copy"));
        let here = a_project(&old, from);
        here.retitle("One");
        let save_as = stopped_after_reading(a_save_as(&here, &new, to, ""));
        here.retitle("Two");
        assert_eq!(here.save("").outcome, OUTCOME_SAVED);
        assert_eq!(title_at(&old), "Two");
        save_as.go_on().unwrap();
        assert_eq!(place(&here), disk_baseline::key(&new));
        assert_eq!(title_at(&new), "Two", "{from} to {to}");
        here.retitle("Three");
        assert_eq!(here.save("").outcome, OUTCOME_SAVED);
        is_whole_with(&new, "Three");
        assert_eq!(title_at(&old), "Two");
    }
}

/// A Save As onto the project's own place and a save, in either order: the later text
/// stays.
#[test]
fn a_save_as_onto_the_projects_own_place_never_puts_older_text_back() {
    for as_folder in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel");
        let here = Arc::new(a_project(&path, as_folder));
        here.retitle("One");
        let save_as = stopped_after_reading(a_save_as(&here, &path, as_folder, ""));
        here.retitle("Two");
        // It waits for the Save As.
        let save = stopped_after_reading(a_save(&here));
        save.go.send(()).unwrap();
        save_as.go_on().unwrap();
        let saved = save.running.join().unwrap().unwrap();
        assert_eq!(saved.outcome, OUTCOME_SAVED);
        assert_eq!(title_at(&path), "Two");

        here.retitle("Three");
        let save = stopped_after_reading(a_save(&here));
        here.retitle("Four");
        a_save_as(&here, &path, as_folder, "")
            .execute(Box::new(|_| {}), Arc::new(AtomicBool::new(false)))
            .unwrap();
        assert_eq!(save.go_on().unwrap().outcome, OUTCOME_SAVED);
        is_whole_with(&path, "Four");
    }
}

/// The project closed while a Save As and a save of later text both run: the save goes
/// where the Save As took the project.
#[test]
fn a_save_ending_after_a_save_as_and_a_close_goes_into_the_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (dir.path().join("Novel"), dir.path().join("Copy.skrib"));
    let here = a_project(&old, true);
    here.retitle("One");
    let save_as = stopped_after_reading(a_save_as(&here, &new, false, ""));
    here.retitle("Two");
    let save = stopped_after_reading(a_save(&here));
    close(&here);
    save_as.go_on().unwrap();
    let saved = save.go_on().unwrap();
    assert_eq!(saved.outcome, OUTCOME_SAVED);
    assert_eq!(saved.output_path, new.to_str().unwrap());
    is_whole_with(&new, "Two");
}

/// A project closed while a Save As runs cannot be read again: the Save As says that its
/// file is behind the project's, and does not pass for done.
#[test]
fn a_save_as_left_behind_by_a_close_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (dir.path().join("Novel"), dir.path().join("Copy.skrib"));
    let here = a_project(&old, true);
    let save_as = stopped_after_reading(a_save_as(&here, &new, false, ""));
    here.retitle("Two");
    assert_eq!(here.save("").outcome, OUTCOME_SAVED);
    close(&here);
    let said = format!("{:#}", save_as.go_on().expect_err("behind"));
    assert!(said.contains(old.to_str().unwrap()), "{said}");
    is_whole_with(&old, "Two");
}

/// A save that names the project's own path, and is overtaken by a Save As, is a save of
/// the project all the same.
#[test]
fn a_save_naming_the_place_the_project_had_follows_it() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (
        dir.path().join("Novel.skrib"),
        dir.path().join("Copy.skrib"),
    );
    let here = a_project(&old, false);
    here.retitle("One");
    let save_as = stopped_after_reading(a_save_as(&here, &new, false, ""));
    here.retitle("Two");
    let save = stopped_after_reading(SaveWorkUseCase::new(
        Box::new(SaveWorkUnitOfWorkFactory::new(&here.db, &here.hub)),
        &SaveWorkDto {
            work_id: live_work_id(&here.db),
            file_name: old.to_str().unwrap().to_string(),
            ..Default::default()
        },
    ));
    let left = std::fs::read(&old).unwrap();
    save_as.go_on().unwrap();
    let saved = save.go_on().unwrap();
    assert_eq!(saved.outcome, OUTCOME_SAVED, "{saved:?}");
    assert_eq!(title_at(&new), "Two");
    assert_eq!(std::fs::read(&old).unwrap(), left);
}

/// A picture put in the project's folder too late for the Save As that took the project
/// elsewhere is in the new file after the next save.
#[test]
fn a_picture_that_missed_the_save_as_comes_with_the_next_save() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (dir.path().join("Novel"), dir.path().join("Copy"));
    let with_cover = bundle_with_book_cover(700);
    let shape = SkribShape::ExplodedFolder;
    skrib::write_bundle(old.to_str().unwrap(), shape, &with_cover).unwrap();
    let here = Computer::open(&old);
    let pictures = std::fs::read_dir(old.join("assets")).unwrap();
    let picture = pictures.map(|e| e.unwrap().path()).next().unwrap();
    let away = dir.path().join("not-there-yet");
    std::fs::rename(&picture, &away).unwrap();
    save_as_folder(&here.db, &here.hub, &new).unwrap();
    std::fs::rename(&away, &picture).unwrap();
    assert_eq!(here.save("").outcome, OUTCOME_SAVED);
    let bundle = skrib::read_bundle(new.to_str().unwrap()).unwrap();
    assert_eq!(bundle.assets.len(), 1);
    assert!(
        new.join("assets")
            .join(picture.file_name().unwrap())
            .exists()
    );
    is_whole_with(&new, &title_at(&old));
}

/// A Save As asked for while an ordinary save is between its write and its end waits for
/// it, and the project is the copy.
#[test]
fn a_save_as_landing_while_a_save_ends_keeps_the_project_at_the_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (
        dir.path().join("Novel.skrib"),
        dir.path().join("Copy.skrib"),
    );
    let here = Arc::new(Computer::create(&old));
    here.retitle("Before");
    let (started, running) = std::sync::mpsc::channel();
    let save_as = {
        let (here, new) = (here.clone(), new.clone());
        Box::new(move || {
            let to = new.clone();
            let saving = std::thread::spawn(move || {
                here.save_as(&to, "").expect("save as");
            });
            // Its file is written, and the save is not over.
            while !new.exists() {
                std::thread::yield_now();
            }
            started.send(saving).unwrap();
        })
    };
    let _listening = crate::lifecycle::register(
        "test.moves.after-the-write",
        Arc::new(AfterTheWrite {
            work: here.work(),
            then: Mutex::new(Some(save_as)),
        }),
    );
    let saved = here.save("");
    assert_eq!(saved.outcome, OUTCOME_SAVED);
    running.recv().unwrap().join().unwrap();
    assert_eq!(place(&here), disk_baseline::key(&new));

    // The saves after go into the copy, checked against what is there, and what the
    // old file holds is left alone.
    note_in_work_info(&here, &new);
    let left = std::fs::read(&old).unwrap();
    here.retitle("After");
    assert_eq!(here.save("").outcome, OUTCOME_SAVED);
    assert_eq!(title_at(&new), "After");
    assert_eq!(std::fs::read(&old).unwrap(), left);
    assert!(all_versions_are_ours(&new));

    // And another computer's version of the copy is still seen.
    let there = Computer::open(&new);
    there.retitle("Theirs");
    assert_eq!(there.save("").outcome, OUTCOME_SAVED);
    here.retitle("Mine");
    assert_eq!(
        here.save("").outcome,
        disk_baseline::OUTCOME_CHANGED_ON_DISK
    );
}

/// A Save As that reads the project after a save did and lands before it: the save, told
/// "the project's own file", has nothing left to write, and does not go over the file
/// left behind.
#[test]
fn a_save_as_landing_while_a_save_reads_the_project_takes_the_save_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (
        dir.path().join("Novel.skrib"),
        dir.path().join("Copy.skrib"),
    );
    let here = Computer::create(&old);
    let left = std::fs::read(&old).unwrap();
    here.retitle("Edited");
    let save = stopped_after_reading(a_save(&here));
    here.retitle("Edited again");
    here.save_as(&new, "").expect("save as");
    let saved = save.go_on().unwrap();
    assert_eq!(saved.outcome, OUTCOME_SAVED, "{saved:?}");
    assert_eq!(saved.output_path, new.to_str().unwrap());
    assert_eq!(title_at(&new), "Edited again");
    assert_eq!(std::fs::read(&old).unwrap(), left);
}

/// An empty path is the project's own, and after a Save As that is the copy, whether
/// or not anybody has told the project's information yet.
#[test]
fn an_empty_path_after_a_save_as_is_the_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new, third) = (
        dir.path().join("Novel.skrib"),
        dir.path().join("Copy.skrib"),
        dir.path().join("Third"),
    );
    let here = Computer::create(&old);
    let left = std::fs::read(&old).unwrap();
    here.save_as(&new, "").expect("save as");
    here.retitle("In the copy");
    let saved = here.save("");
    assert_eq!(saved.outcome, OUTCOME_SAVED, "{saved:?}");
    assert_eq!(saved.output_path, new.to_str().unwrap());
    assert_eq!(title_at(&new), "In the copy");
    assert_eq!(std::fs::read(&old).unwrap(), left);

    // A backup is of the copy, and named after it.
    let backups = dir.path().join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    BackupNowUseCase::new(
        Box::new(BackupNowUnitOfWorkFactory::new(&here.db, &here.hub)),
        &plain_backup_dto(
            live_work_id(&here.db),
            vec![backups.to_str().unwrap().to_string()],
            vec![],
        ),
    )
    .execute(Box::new(|_| {}), Arc::new(AtomicBool::new(false)))
    .expect("backup");
    let names: Vec<String> = std::fs::read_dir(&backups)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert!(names.iter().all(|n| n.starts_with("Copy-")), "{names:?}");
    assert_eq!(names.len(), 1);

    // A second Save As, as a folder, before the first is noted; the note of the first
    // arriving late names a place the project has left.
    save_as_folder(&here.db, &here.hub, &third).expect("save as a folder");
    note_in_work_info(&here, &new);
    here.retitle("In the folder");
    let saved = here.save("");
    assert_eq!(saved.outcome, OUTCOME_SAVED, "{saved:?}");
    assert_eq!(title_at(&third), "In the folder");
    assert_eq!(title_at(&new), "In the copy");

    // Once told, nothing is different.
    note_in_work_info(&here, &third);
    here.retitle("Still in the folder");
    assert_eq!(here.save("").outcome, OUTCOME_SAVED);
    assert_eq!(title_at(&third), "Still in the folder");
}

/// A Save As back to the first file, before anybody was told of the first Save As.
#[test]
fn a_save_as_there_and_back_is_the_first_file_again() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (
        dir.path().join("Novel.skrib"),
        dir.path().join("Copy.skrib"),
    );
    let here = Computer::create(&old);
    here.save_as(&new, "").expect("there");
    here.save_as(&old, &digest_of(&old)).expect("back");
    here.retitle("Back");
    assert_eq!(here.save("").outcome, OUTCOME_SAVED);
    assert_eq!(title_at(&old), "Back");
    assert_ne!(title_at(&new), "Back");
    // The note of the first one, arriving late.
    note_in_work_info(&here, &new);
    here.retitle("Back for good");
    assert_eq!(here.save("").outcome, OUTCOME_SAVED);
    assert_eq!(title_at(&old), "Back for good");
}

/// A Save As that fails leaves the project where it was, even one that fails after
/// the copy itself is written, as its pictures are brought along.
#[test]
fn a_save_as_that_fails_leaves_the_project_where_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("WithCover");
    skrib::write_bundle(
        old.to_str().unwrap(),
        SkribShape::ExplodedFolder,
        &bundle_with_book_cover(700),
    )
    .unwrap();
    let here = Computer::open(&old);
    // A file where the folder of the pictures would go.
    let media_root = dir.path().join("in-the-way");
    std::fs::write(&media_root, b"not a folder").unwrap();
    let new = dir.path().join("Copy.skrib");
    SaveAsUseCase::new(
        Box::new(SaveAsUnitOfWorkFactory::new(&here.db, &here.hub)),
        &SaveAsDto {
            media_root: media_root.to_str().unwrap().to_string(),
            work_id: live_work_id(&here.db),
            file_name: new.to_str().unwrap().to_string(),
            as_folder: false,
            replace: String::new(),
        },
    )
    .execute(Box::new(|_| {}), Arc::new(AtomicBool::new(false)))
    .expect_err("the pictures cannot be brought along");
    assert_eq!(place(&here), disk_baseline::key(&old));
    here.retitle("Still here");
    assert_eq!(here.save("").outcome, OUTCOME_SAVED);
    assert_eq!(title_at(&old), "Still here");
}

/// A project closed while its Save As runs is not brought back.
#[test]
fn a_save_as_ending_after_a_close_brings_nothing_back() {
    let dir = tempfile::tempdir().unwrap();
    let here = Computer::create(&dir.path().join("Novel.skrib"));
    let work = here.work();
    let progress = move |p: OperationProgress| {
        if (0.1..100.0).contains(&p.percentage) {
            disk_baseline::forget(work);
        }
    };
    SaveAsUseCase::new(
        Box::new(SaveAsUnitOfWorkFactory::new(&here.db, &here.hub)),
        &SaveAsDto {
            media_root: String::new(),
            work_id: live_work_id(&here.db),
            file_name: dir.path().join("Copy.skrib").to_str().unwrap().to_string(),
            as_folder: false,
            replace: String::new(),
        },
    )
    .execute(Box::new(progress), Arc::new(AtomicBool::new(false)))
    .expect("save as");
    assert!(disk_baseline::baseline_of(work).is_none());
}

/// Notes the operation each write of one project says it is part of.
struct Operations {
    work: OpenWork,
    told: Mutex<Vec<(SaveKind, Option<String>)>>,
}

impl BundleContributor for Operations {
    fn files(&self, ctx: &SaveContext) -> anyhow::Result<BTreeMap<String, Vec<u8>>> {
        if ctx.work == self.work {
            self.told
                .lock()
                .unwrap()
                .push((ctx.kind, ctx.operation.clone()));
        }
        Ok(BTreeMap::new())
    }
}

/// Every write path says which long operation it is part of: the id its caller was
/// given, and the one the operation's events name.
#[test]
fn a_contributor_is_told_the_operation_the_caller_was_given() {
    use common::event::{LongOperationEvent, Origin};
    let dir = tempfile::tempdir().unwrap();
    let here = Computer::create(&dir.path().join("Novel.skrib"));
    let operations = Arc::new(Operations {
        work: here.work(),
        told: Mutex::default(),
    });
    let _asked = crate::bundle_contributors::register("test.moves.operations", operations.clone());

    // No operation: `Computer::save` runs the save on this very thread.
    assert_eq!(here.save("").outcome, OUTCOME_SAVED);

    let hub = Arc::new(EventHub::new());
    let events = hub.subscribe_receiver();
    let mut manager = LongOperationManager::new();
    manager.set_event_hub(&hub);
    let work_id = live_work_id(&here.db);
    let wait = |manager: &LongOperationManager, id: &str| {
        assert!(manager.wait_for_operation(id, Some(std::time::Duration::from_secs(60))));
        assert_eq!(
            manager.get_operation_status(id),
            Some(OperationStatus::Completed)
        );
    };
    let save = work_management_controller::save_work(
        &here.db,
        &here.hub,
        &mut manager,
        &SaveWorkDto {
            work_id,
            ..Default::default()
        },
    )
    .unwrap();
    wait(&manager, &save);
    let backups = dir.path().join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    let backup = work_management_controller::backup_now(
        &here.db,
        &here.hub,
        &mut manager,
        &plain_backup_dto(work_id, vec![backups.to_str().unwrap().into()], vec![]),
    )
    .unwrap();
    wait(&manager, &backup);
    let save_as = work_management_controller::save_as(
        &here.db,
        &here.hub,
        &mut manager,
        &SaveAsDto {
            work_id,
            file_name: dir.path().join("Copy.skrib").to_str().unwrap().into(),
            ..Default::default()
        },
    )
    .unwrap();
    wait(&manager, &save_as);

    assert_eq!(
        *operations.told.lock().unwrap(),
        [
            (SaveKind::Save, None),
            (SaveKind::Save, Some(save.clone())),
            (SaveKind::Backup, Some(backup.clone())),
            (SaveKind::SaveAs, Some(save_as.clone())),
        ]
    );
    let started: Vec<_> = events
        .try_iter()
        .filter(|e| matches!(e.origin, Origin::LongOperation(LongOperationEvent::Started)))
        .filter_map(|e| e.data.clone())
        .collect();
    assert_eq!(started, [save, backup, save_as]);
}

/// Panics when asked about one project.
struct Panics(OpenWork);

impl BundleContributor for Panics {
    fn files(&self, ctx: &SaveContext) -> anyhow::Result<BTreeMap<String, Vec<u8>>> {
        assert!(ctx.work != self.0, "deliberately broken");
        Ok(BTreeMap::new())
    }
}

/// Gives one file to one project.
struct Gives(OpenWork, &'static str);

impl BundleContributor for Gives {
    fn files(&self, ctx: &SaveContext) -> anyhow::Result<BTreeMap<String, Vec<u8>>> {
        Ok(if ctx.work == self.0 {
            BTreeMap::from([(self.1.to_string(), b"()".to_vec())])
        } else {
            BTreeMap::new()
        })
    }
}

/// A save survives an extension that panics, writes the files of the others, and
/// leaves the registry usable.
#[test]
fn a_contributor_that_panics_loses_its_own_files_and_nothing_else() {
    use crate::bundle_contributors::register;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Novel.skrib");
    let here = Computer::create(&path);
    let _before = register(
        "test.moves.before",
        Arc::new(Gives(here.work(), "ext/before.ron")),
    );
    let panics = register("test.moves.panics", Arc::new(Panics(here.work())));
    let _after = register(
        "test.moves.after",
        Arc::new(Gives(here.work(), "ext/after.ron")),
    );
    let carried = || {
        skrib::read_bundle(path.to_str().unwrap())
            .unwrap()
            .carried
            .into_keys()
            .collect::<Vec<_>>()
    };
    for n in 0..2 {
        here.retitle(&format!("Draft {n}"));
        assert_eq!(here.save("").outcome, OUTCOME_SAVED);
        assert_eq!(title_at(&path), format!("Draft {n}"));
        assert_eq!(carried(), ["ext/after.ron", "ext/before.ron"]);
    }
    drop(panics);
    let _late = register(
        "test.moves.late",
        Arc::new(Gives(here.work(), "ext/late.ron")),
    );
    here.retitle("Afterwards");
    assert_eq!(here.save("").outcome, OUTCOME_SAVED);
    assert_eq!(
        carried(),
        ["ext/after.ron", "ext/before.ron", "ext/late.ron"]
    );
}

/// An extension may register or take back a contributor while it is asked for its
/// files: the registry is not held meanwhile.
#[test]
fn a_contributor_may_change_the_registry_while_it_is_asked() {
    use crate::bundle_contributors::register;
    struct Registers(
        OpenWork,
        Mutex<Vec<crate::bundle_contributors::ContributorHandle>>,
    );
    impl BundleContributor for Registers {
        fn files(&self, ctx: &SaveContext) -> anyhow::Result<BTreeMap<String, Vec<u8>>> {
            if ctx.work == self.0 {
                self.1.lock().unwrap().push(register(
                    "test.moves.nested",
                    Arc::new(Gives(self.0, "ext/nested.ron")),
                ));
            }
            Ok(BTreeMap::new())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let here = Arc::new(Computer::create(&dir.path().join("Novel.skrib")));
    let registers = Arc::new(Registers(here.work(), Mutex::default()));
    let _asked = register("test.moves.registers", registers);
    let (done, wait) = std::sync::mpsc::channel();
    let saving = here.clone();
    std::thread::spawn(move || done.send(saving.save("").outcome));
    assert_eq!(
        wait.recv_timeout(std::time::Duration::from_secs(60))
            .expect("the save ends"),
        OUTCOME_SAVED
    );
}

/// Every tag a Save As refuses with is in the one list of the tags.
#[test]
fn the_list_of_refusal_tags_has_those_of_a_save_as() {
    let list = include_str!("../../common/src/refusal_tags.rs");
    for tag in [
        crate::SAVE_AS_REFUSED_TAG,
        crate::SAVE_AS_FOLDER_HOLDS_TAG,
        crate::SAVE_AS_NAME_KEPT_TAG,
    ] {
        assert!(list.contains(&format!("`{tag}`")), "{tag}");
    }
}
