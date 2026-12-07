// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

use super::*;
use crate::test_support::RealProject;

const DEVICE: &str = "0a1b2c3d";
const OTHER_DEVICE: &str = "9f8e7d6c";
const MARKED: &str = "Novel (conflicted copy 2026-12-07 140200).skrib";

/// A project saved once, the watch a window would hold on it, and the folder
/// standing for this installation's memory.
struct Desk {
    project: RealProject,
    save_state: SaveStateViewModel,
    backup_mode: Signal<bool>,
    watch: SyncWatchViewModel,
    state: tempfile::TempDir,
}

fn prefs() -> SyncPrefs {
    SyncPrefs {
        announce: true,
        label: "Bureau".to_string(),
    }
}

fn quiet() -> SyncPrefs {
    SyncPrefs {
        announce: false,
        label: String::new(),
    }
}

fn desk() -> Desk {
    let project = RealProject::empty_novel();
    let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
    save_state.bump_dirty();
    assert!(
        save_state.save_before_exit(Duration::from_secs(60)),
        "the first save"
    );
    desk_on(project, save_state)
}

/// The watch a window would hold on `project`.
fn desk_on(project: RealProject, save_state: SaveStateViewModel) -> Desk {
    let single_work = SingleWork::new(project.app_ctx.clone());
    single_work.set_id(project.ids.work_id.get());
    let single_work_info = SingleWorkInfo::new(project.app_ctx.clone());
    single_work_info.set_id(project.ids.work_info_id.get());
    let backup_mode = Signal::new(false);
    let state = tempfile::tempdir().unwrap();
    let watch = SyncWatchViewModel::new(
        project.app_ctx.clone(),
        project.ids.clone(),
        single_work,
        single_work_info,
        save_state.clone(),
        backup_mode.clone(),
    )
    .with_env(SyncEnv {
        device: Some(DEVICE.to_string()),
        host: "bureau".to_string(),
        state_dir: Some(state.path().to_path_buf()),
    });
    Desk {
        project,
        save_state,
        backup_mode,
        watch,
        state,
    }
}

impl Desk {
    /// Run everything due at `now`, as the wiring does: what the look
    /// changed, and whether the folder was listed.
    fn tick(&self, now: Instant, prefs: &SyncPrefs) -> (ProbeNews, bool) {
        let due = self.watch.due(now, prefs);
        let listed = match due.listing {
            Some(job) => {
                let listing = job.run();
                self.watch.absorb_listing(&job, listing, now);
                true
            }
            None => false,
        };
        let news = match due.probe {
            Some(job) => {
                let looked = job.run();
                self.watch.absorb_probe(&job, looked, now)
            }
            None => ProbeNews::Nothing,
        };
        (news, listed)
    }

    fn look_at(&self, now: Instant) -> ProbeNews {
        self.tick(now, &quiet()).0
    }

    fn list_at(&self, now: Instant, prefs: &SyncPrefs) -> bool {
        self.tick(now, prefs).1
    }

    fn presence_file(&self, device: &str) -> PathBuf {
        presence::path_for(&self.project.path, device).expect("a presence path")
    }

    fn other_computer(&self, seen_at: &str) {
        presence::write(
            &self.project.path,
            &Presence {
                v: presence::VERSION,
                device: OTHER_DEVICE.to_string(),
                host: "atelier".to_string(),
                label: "Atelier".to_string(),
                session: "s1".to_string(),
                app: "3.7.0".to_string(),
                opened_at: seen_at.to_string(),
                seen_at: seen_at.to_string(),
            },
        )
        .expect("the other computer's presence");
    }
}

/// Put `bytes` at `path` as a sync service that finished a while ago did: the
/// file has been left alone for longer than [`SETTLED_AFTER`].
fn arrive(path: &Path, bytes: impl AsRef<[u8]>) {
    std::fs::write(path, bytes).unwrap();
    age(path);
}

/// Date `path` as last written a minute ago.
fn age(path: &Path) {
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(std::time::SystemTime::now() - Duration::from_secs(60))
        .unwrap();
}

fn rfc(t: chrono::DateTime<chrono::Utc>) -> String {
    t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

// ── The look ─────────────────────────────────────────────────────────────────

#[test]
fn nothing_is_looked_at_before_its_time() {
    let d = desk();
    let t0 = Instant::now();
    let first = d.watch.due(t0, &quiet());
    assert!(first.probe.is_none(), "the first look waits its turn");
    assert!(first.listing.is_some(), "the folder is listed at once");
    assert!(first.next.is_some());
    let again = d.watch.due(t0 + Duration::from_secs(1), &quiet());
    assert!(again.probe.is_none());
    assert!(
        again.listing.is_none(),
        "a listing that has not come back is not handed out twice"
    );
}

#[test]
fn an_unchanged_project_is_no_news() {
    let d = desk();
    let t0 = Instant::now();
    d.list_at(t0, &quiet());
    assert_eq!(d.look_at(t0 + PROBE_EVERY), ProbeNews::Nothing);
    assert_eq!(d.look_at(t0 + PROBE_EVERY * 2), ProbeNews::Nothing);
    assert!(!d.save_state.is_held());
}

#[test]
fn a_change_is_believed_the_second_time_and_stops_saving() {
    let d = desk();
    let t0 = Instant::now();
    d.list_at(t0, &quiet());
    // Unsaved text here, and the other computer's version arrives.
    d.save_state.bump_dirty();
    arrive(&d.project.path, b"the other computer's version");

    let t1 = t0 + PROBE_EVERY;
    assert_eq!(
        d.look_at(t1),
        ProbeNews::Nothing,
        "seen once: it may still be arriving"
    );
    assert!(!d.save_state.is_held());
    // The confirming look comes sooner than the usual one.
    assert_eq!(d.look_at(t1 + Duration::from_secs(1)), ProbeNews::Nothing);
    let news = d.look_at(t1 + CONFIRM_AFTER);
    let ProbeNews::Held(held) = news else {
        panic!("the second look stops saving, got {news:?}");
    };
    assert_eq!(held.reason, StopReason::ChangedOnDisk);
    assert_eq!(held.path, d.project.path.to_string_lossy());
    assert!(held.disk_digest.is_some());
    assert_eq!(d.save_state.held().get(), Some(held));
}

#[test]
fn a_file_still_arriving_is_never_believed() {
    let d = desk();
    let t0 = Instant::now();
    d.list_at(t0, &quiet());
    d.save_state.bump_dirty();
    let mut now = t0 + PROBE_EVERY;
    // A different file at every look: a download in progress.
    for n in 0..6 {
        std::fs::write(&d.project.path, format!("part {n}")).unwrap();
        assert_eq!(d.look_at(now), ProbeNews::Nothing, "look {n}");
        now += PROBE_EVERY;
    }
    assert!(!d.save_state.is_held());
}

#[test]
fn a_change_with_nothing_unsaved_is_handed_to_the_caller() {
    let d = desk();
    let t0 = Instant::now();
    d.list_at(t0, &quiet());
    arrive(&d.project.path, b"the other computer's version");
    let t1 = t0 + PROBE_EVERY;
    assert_eq!(d.look_at(t1), ProbeNews::Nothing);
    let news = d.look_at(t1 + CONFIRM_AFTER);
    let ProbeNews::ChangedWhileClean(held) = news else {
        panic!("a clean session is the caller's to reopen or to stop, got {news:?}");
    };
    assert!(
        !d.save_state.is_held(),
        "nothing is stopped until the caller says so"
    );
    assert!(d.save_state.hold_from_look(held));
    assert!(d.save_state.is_held());
}

#[test]
fn the_project_found_as_known_again_releases_saving() {
    let d = desk();
    let t0 = Instant::now();
    d.list_at(t0, &quiet());
    let original = std::fs::read(&d.project.path).unwrap();
    d.save_state.bump_dirty();
    arrive(&d.project.path, b"something else");
    let t1 = t0 + PROBE_EVERY;
    d.look_at(t1);
    assert!(matches!(d.look_at(t1 + CONFIRM_AFTER), ProbeNews::Held(_)));

    // Still different: nothing new to say.
    assert_eq!(
        d.look_at(t1 + CONFIRM_AFTER + PROBE_EVERY),
        ProbeNews::Nothing
    );
    assert!(d.save_state.is_held());

    // The sync service puts the file back.
    arrive(&d.project.path, original);
    assert_eq!(
        d.look_at(t1 + CONFIRM_AFTER + PROBE_EVERY * 2),
        ProbeNews::Released
    );
    assert!(!d.save_state.is_held());
    assert!(d.save_state.is_unsaved(), "what was typed is still to save");
}

#[test]
fn an_answer_already_given_is_not_taken_back_by_a_look() {
    let d = desk();
    let t0 = Instant::now();
    d.list_at(t0, &quiet());
    let original = std::fs::read(&d.project.path).unwrap();
    d.save_state.bump_dirty();
    arrive(&d.project.path, b"something else");
    let t1 = t0 + PROBE_EVERY;
    d.look_at(t1);
    assert!(matches!(d.look_at(t1 + CONFIRM_AFTER), ProbeNews::Held(_)));

    // "Keep my version": the other one is set aside, the save is to come.
    let aside = tempfile::tempdir().unwrap();
    d.save_state.keep_mine(aside.path()).expect("set aside");
    arrive(&d.project.path, original);
    assert_eq!(
        d.look_at(t1 + CONFIRM_AFTER + PROBE_EVERY),
        ProbeNews::Nothing,
        "the answer's own save settles it"
    );
    assert!(d.save_state.is_held());
}

#[test]
fn a_project_gone_from_its_path_stops_saving_and_is_looked_for() {
    let d = desk();
    let t0 = Instant::now();
    assert!(d.list_at(t0, &quiet()));
    d.save_state.bump_dirty();
    let renamed = d.project.path.with_file_name("Novel, second draft.skrib");
    std::fs::rename(&d.project.path, &renamed).unwrap();

    let t1 = t0 + PROBE_EVERY;
    d.look_at(t1);
    let news = d.look_at(t1 + CONFIRM_AFTER);
    let ProbeNews::Held(held) = news else {
        panic!("a missing project stops saving, got {news:?}");
    };
    assert_eq!(held.reason, StopReason::MissingOnDisk);

    // The folder is listed at once, not a minute later.
    assert!(d.list_at(t1 + CONFIRM_AFTER + Duration::from_millis(1), &quiet()));
    assert_eq!(d.watch.renamed().get(), Some(renamed));
}

#[test]
fn a_backup_window_watches_nothing() {
    let d = desk();
    d.backup_mode.set(true);
    let due = d.watch.due(Instant::now(), &prefs());
    assert!(due.probe.is_none() && due.listing.is_none() && due.next.is_none());
    assert!(!d.presence_file(DEVICE).exists());
}

// ── Presence ─────────────────────────────────────────────────────────────────

#[test]
fn an_open_project_is_announced_and_a_closed_one_is_not() {
    let d = desk();
    let t0 = Instant::now();
    assert!(d.list_at(t0, &prefs()));
    let file = d.presence_file(DEVICE);
    let written = presence::read(&file).expect("this computer's presence");
    assert_eq!(written.device, DEVICE);
    assert_eq!(written.host, "bureau");
    assert_eq!(written.label, "Bureau");
    assert!(written.opened().is_some() && written.seen().is_some());
    assert!(
        d.watch.others().get().is_empty(),
        "this computer is not another computer"
    );

    d.watch.leave();
    assert!(!file.exists(), "closing the project removes it");
}

#[test]
fn the_presence_is_refreshed_on_its_own_clock_and_rewritten_when_gone() {
    let d = desk();
    let t0 = Instant::now();
    assert!(d.list_at(t0, &prefs()));
    let file = d.presence_file(DEVICE);
    let first = std::fs::read(&file).unwrap();

    // The next listing leaves it alone.
    std::fs::write(&file, b"untouched").unwrap();
    assert!(d.list_at(t0 + LIST_EVERY, &prefs()));
    assert_eq!(std::fs::read(&file).unwrap(), b"untouched");

    // Removed by something else: written again at the next listing.
    std::fs::remove_file(&file).unwrap();
    assert!(d.list_at(t0 + LIST_EVERY * 2, &prefs()));
    assert!(presence::read(&file).is_some());

    // And refreshed when its time has come, keeping the session and its start.
    // What stands there is this session's own, dated as an hour ago: only a
    // file this session can read as its own is written over.
    let first: Presence = serde_json::from_slice(&first).expect("the first presence");
    let mut stale = presence::read(&file).expect("this session's presence");
    stale.seen_at = rfc(chrono::Utc::now() - chrono::Duration::hours(1));
    std::fs::write(&file, serde_json::to_vec(&stale).unwrap()).unwrap();
    let later = t0 + LIST_EVERY * 2 + PRESENCE_EVERY;
    assert!(d.list_at(later, &prefs()));
    let refreshed = presence::read(&file).expect("refreshed");
    assert_ne!(refreshed.seen_at, stale.seen_at, "seen again now");
    assert_eq!(refreshed.session, first.session);
    assert_eq!(refreshed.opened_at, first.opened_at);

    // A file there that does not read is not this session's to replace.
    std::fs::write(&file, b"untouched").unwrap();
    assert!(d.list_at(later + PRESENCE_EVERY, &prefs()));
    assert_eq!(std::fs::read(&file).unwrap(), b"untouched");
}

#[test]
fn turning_the_announcement_off_removes_the_file_at_once() {
    let d = desk();
    let t0 = Instant::now();
    assert!(d.list_at(t0, &prefs()));
    let file = d.presence_file(DEVICE);
    assert!(file.exists());
    // Not a minute later: the change of mind is a listing due now.
    assert!(d.list_at(t0 + Duration::from_secs(1), &quiet()));
    assert!(!file.exists());
    // And nothing is listed again before its time.
    assert!(!d.list_at(t0 + Duration::from_secs(2), &quiet()));
    // Back on: announced again, at once.
    assert!(d.list_at(t0 + Duration::from_secs(3), &prefs()));
    assert!(file.exists());
}

#[test]
fn another_computer_is_shown_and_its_notice_can_be_closed() {
    let d = desk();
    let now = chrono::Utc::now();
    d.other_computer(&rfc(now - chrono::Duration::minutes(2)));
    let t0 = Instant::now();
    assert!(d.list_at(t0, &prefs()));
    let others = d.watch.others().get();
    assert_eq!(others.len(), 1, "{others:?}");
    assert_eq!(others[0].name, "Atelier");
    assert_eq!(others[0].liveness, Liveness::Open);

    d.watch.close_other(&others[0]);
    assert!(d.watch.others().get().is_empty());
    // Still closed while it says the same thing.
    assert!(d.list_at(t0 + LIST_EVERY, &prefs()));
    assert!(d.watch.others().get().is_empty());

    // The other computer closes the project: nothing left to say, and nothing
    // of this computer's was removed with it.
    presence::remove(&d.project.path, OTHER_DEVICE).unwrap();
    assert!(d.list_at(t0 + LIST_EVERY * 2, &prefs()));
    assert!(d.watch.others().get().is_empty());
    assert!(d.presence_file(DEVICE).exists());
}

#[test]
fn a_presence_nobody_refreshes_is_called_left_open() {
    let d = desk();
    let old = chrono::Utc::now() - chrono::Duration::hours(30);
    d.other_computer(&rfc(old));
    let t0 = Instant::now();
    assert!(d.list_at(t0, &quiet()));
    let others = d.watch.others().get();
    assert_eq!(others.len(), 1);
    assert_eq!(others[0].liveness, Liveness::LeftOpen);

    // It moves between two looks: open, whatever the two clocks say.
    d.other_computer(&rfc(old + chrono::Duration::minutes(5)));
    assert!(d.list_at(t0 + LIST_EVERY, &quiet()));
    assert_eq!(d.watch.others().get()[0].liveness, Liveness::Open);
}

#[test]
fn a_cloned_disk_is_another_computer() {
    // Same device id, another network name: not this installation's file.
    let d = desk();
    let now = rfc(chrono::Utc::now());
    let clone = Presence {
        v: presence::VERSION,
        device: DEVICE.to_string(),
        host: "portable".to_string(),
        label: "Portable".to_string(),
        session: "s9".to_string(),
        app: "3.7.0".to_string(),
        opened_at: now.clone(),
        seen_at: now,
    };
    presence::write(&d.project.path, &clone).unwrap();
    // Not announcing, so the file is not overwritten by our own.
    assert!(d.list_at(Instant::now(), &quiet()));
    let others = d.watch.others().get();
    assert_eq!(others.len(), 1, "{others:?}");
    assert_eq!(others[0].name, "Portable");
    assert!(
        d.presence_file(DEVICE).exists(),
        "and what is not ours is not removed"
    );
}

#[test]
fn a_project_saved_under_a_new_name_is_announced_there_instead() {
    let d = desk();
    let t0 = Instant::now();
    assert!(d.list_at(t0, &prefs()));
    let old = d.presence_file(DEVICE);
    assert!(old.exists());

    // Save As: the window follows the copy.
    let moved = d.project.path.with_file_name("Roman.skrib");
    std::fs::copy(&d.project.path, &moved).unwrap();
    d.project.follow(&moved);
    d.watch
        .inner
        .single_work_info
        .set_id(d.project.ids.work_info_id.get());

    assert!(d.list_at(t0 + Duration::from_secs(1), &prefs()));
    assert!(!old.exists(), "the old place is no longer announced");
    assert!(presence::path_for(&moved, DEVICE).unwrap().exists());
}

#[test]
fn a_download_that_stalled_is_not_taken_for_the_whole_file() {
    let d = desk();
    let t0 = Instant::now();
    d.list_at(t0, &quiet());
    d.save_state.bump_dirty();
    // Half of the other version, written a moment ago, and then nothing: the
    // same bytes at every look.
    std::fs::write(&d.project.path, b"half of the other comp").unwrap();
    let mut now = t0 + PROBE_EVERY;
    for n in 0..4 {
        assert_eq!(d.look_at(now), ProbeNews::Nothing, "look {n}");
        now += CONFIRM_AFTER;
    }
    assert!(
        !d.save_state.is_held(),
        "the same twice is not enough while it was written a moment ago"
    );
    // Left alone long enough, it is what is there.
    age(&d.project.path);
    assert!(matches!(d.look_at(now), ProbeNews::Held(_)));
}

#[test]
fn a_replacement_that_kept_its_size_and_date_is_found_in_the_end() {
    let d = desk();
    let t0 = Instant::now();
    d.list_at(t0, &quiet());
    // Saved a while ago, so that its date is not what holds the change back.
    age(&d.project.path);
    let mut now = t0 + PROBE_EVERY;
    assert_eq!(d.look_at(now), ProbeNews::Nothing);
    // Another file of the same length, dated as the first was.
    let md = std::fs::metadata(&d.project.path).unwrap();
    let dated = md.modified().unwrap();
    std::fs::write(&d.project.path, vec![b'x'; md.len() as usize]).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&d.project.path)
        .unwrap()
        .set_modified(dated)
        .unwrap();
    d.save_state.bump_dirty();

    let mut held = false;
    for _ in 0..(READ_EVERY * 2 + 2) {
        now += PROBE_EVERY;
        if matches!(d.look_at(now), ProbeNews::Held(_)) {
            held = true;
            break;
        }
    }
    assert!(
        held,
        "one look in {READ_EVERY} reads the file whatever it looks like"
    );
}

#[test]
fn an_answer_about_the_place_a_save_as_left_says_nothing_of_the_new_one() {
    let d = desk();
    let t0 = Instant::now();
    d.list_at(t0, &quiet());
    d.save_state.bump_dirty();
    arrive(&d.project.path, b"something else");
    let t1 = t0 + PROBE_EVERY;
    d.look_at(t1);
    let job = d
        .watch
        .due(t1 + CONFIRM_AFTER, &quiet())
        .probe
        .expect("the confirming look");
    let probed = job.run();

    // Save As lands while the look is out: the window follows the copy.
    let moved = d.project.path.with_file_name("Roman.skrib");
    std::fs::write(&moved, b"the copy").unwrap();
    d.project.follow(&moved);
    d.watch
        .inner
        .single_work_info
        .set_id(d.project.ids.work_info_id.get());

    assert_eq!(
        d.watch.absorb_probe(&job, probed, t1 + CONFIRM_AFTER),
        ProbeNews::Nothing
    );
    assert!(!d.save_state.is_held(), "the new place was not looked at");
}

#[test]
fn a_look_given_up_for_lost_is_not_heard_when_it_answers_after_all() {
    let d = desk();
    let t0 = Instant::now();
    d.list_at(t0, &quiet());
    d.save_state.bump_dirty();
    // A slow look: it reads the project as this session knows it.
    let slow = d
        .watch
        .due(t0 + PROBE_EVERY, &quiet())
        .probe
        .expect("a look");
    let answer = slow.run();
    assert!(matches!(answer.looked, Looked::Same(_)));

    // Given up for lost. The other computer's version arrives, and the looks
    // that follow stop saving.
    arrive(&d.project.path, b"the other computer's version");
    let later = t0 + PROBE_EVERY + JOB_LOST_AFTER;
    assert_eq!(d.look_at(later), ProbeNews::Nothing);
    assert!(matches!(
        d.look_at(later + CONFIRM_AFTER),
        ProbeNews::Held(_)
    ));

    // The slow one comes back with its old "all is as known".
    assert_eq!(
        d.watch.absorb_probe(&slow, answer, later + CONFIRM_AFTER),
        ProbeNews::Nothing
    );
    assert!(d.save_state.is_held(), "an old answer releases nothing");
    // And the next look is still handed out on its own clock.
    assert!(
        d.watch
            .due(later + CONFIRM_AFTER + PROBE_EVERY, &quiet())
            .probe
            .is_some()
    );
}

#[test]
fn a_file_dated_ahead_of_this_computer_s_clock_is_not_believed() {
    let d = desk();
    let t0 = Instant::now();
    d.list_at(t0, &quiet());
    d.save_state.bump_dirty();
    std::fs::write(&d.project.path, b"the other computer's version").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&d.project.path)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + Duration::from_secs(3600))
        .unwrap();
    let mut now = t0 + PROBE_EVERY;
    for n in 0..4 {
        assert_eq!(d.look_at(now), ProbeNews::Nothing, "look {n}");
        now += CONFIRM_AFTER;
    }
    assert!(!d.save_state.is_held());
}

// ── Other versions ───────────────────────────────────────────────────────────

/// A sync copy of the project as it is on disk now.
fn conflict_copy(d: &Desk) -> PathBuf {
    let copy = d.project.path.with_file_name(MARKED);
    std::fs::copy(&d.project.path, &copy).unwrap();
    copy
}

#[test]
fn another_version_is_shown_until_it_is_left() {
    let d = desk();
    let copy = conflict_copy(&d);
    let t0 = Instant::now();
    assert!(d.list_at(t0, &quiet()));
    let found = d.watch.siblings().get();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].sibling.path, copy);

    d.watch.leave_sibling(&found[0].sibling);
    assert!(d.watch.siblings().get().is_empty());
    assert!(copy.exists(), "left where it is");
    // Remembered across listings, and by this installation.
    assert!(d.list_at(t0 + LIST_EVERY, &quiet()));
    assert!(d.watch.siblings().get().is_empty());
    assert!(local_state::load_in(d.state.path()).is_left(&copy, &found[0].sibling.digest));

    // Other content under the same name is another version, and is announced.
    let scene = d.project.scenes()[0].0;
    d.project.add_scene_after(scene, "Another scene");
    d.project.save();
    std::fs::copy(&d.project.path, &copy).unwrap();
    assert!(d.list_at(t0 + LIST_EVERY * 2, &quiet()));
    assert_eq!(d.watch.siblings().get().len(), 1);
}

#[test]
fn a_copy_of_what_this_computer_saved_is_known_for_its_own() {
    let d = desk();
    let t0 = Instant::now();
    d.list_at(t0, &quiet());
    // A save lands; the watch is told, as the wiring tells it.
    d.watch.note_saved();
    // Nextcloud keeps the local version as the copy.
    conflict_copy(&d);
    assert!(d.list_at(t0 + LIST_EVERY, &quiet()));
    let found = d.watch.siblings().get();
    assert_eq!(found.len(), 1);
    assert!(found[0].own_version);
    // And it is remembered by the installation, for a later session.
    assert!(local_state::load_in(d.state.path()).wrote(&found[0].sibling.digest));
}

#[test]
fn a_copy_this_computer_did_not_write_is_not_called_its_own() {
    let d = desk();
    conflict_copy(&d);
    assert!(d.list_at(Instant::now(), &quiet()));
    let found = d.watch.siblings().get();
    assert_eq!(found.len(), 1);
    assert!(!found[0].own_version);
}

#[test]
fn moving_another_version_to_the_backups_copies_it_first() {
    let d = desk();
    let copy = conflict_copy(&d);
    assert!(d.list_at(Instant::now(), &quiet()));
    let notice = d.watch.siblings().get().remove(0);
    let aside = tempfile::tempdir().unwrap();

    let kept = d
        .watch
        .move_sibling_to_backups(&notice.sibling, aside.path())
        .expect("moved");
    assert!(kept.starts_with(aside.path()));
    assert_eq!(
        skrib_format::disk_state::probe(&kept).unwrap().digest(),
        Some(notice.sibling.digest.as_str()),
        "byte for byte"
    );
    assert!(!copy.exists());
    assert!(d.watch.siblings().get().is_empty());
    // Filed under the project, so its Backups list shows it.
    assert_eq!(
        disk_baseline::read_origin(&kept).as_deref(),
        Some(d.project.path.to_string_lossy().as_ref())
    );
}

#[test]
fn a_version_that_changed_since_it_was_listed_is_not_removed() {
    let d = desk();
    let copy = conflict_copy(&d);
    assert!(d.list_at(Instant::now(), &quiet()));
    let notice = d.watch.siblings().get().remove(0);
    // The sync service writes it again before the writer answers.
    std::fs::write(&copy, b"a newer other version").unwrap();
    let aside = tempfile::tempdir().unwrap();
    let outcome = d
        .watch
        .move_sibling_to_backups(&notice.sibling, aside.path());
    assert!(outcome.is_err(), "nothing known was there to copy");
    assert!(copy.exists(), "and nothing was removed");
    assert_eq!(std::fs::read(&copy).unwrap(), b"a newer other version");
}

#[test]
fn a_copy_opened_and_written_into_is_not_what_is_kept() {
    let d = desk();
    let copy = conflict_copy(&d);
    assert!(d.list_at(Instant::now(), &quiet()));
    let notice = d.watch.siblings().get().remove(0);
    let aside = tempfile::tempdir().unwrap();
    let opened = d
        .watch
        .sibling_to_open(&notice.sibling, aside.path())
        .expect("a copy to open");
    // The writer typed in the opened copy and saved it.
    std::fs::write(&opened, b"the copy, worked on").unwrap();

    let kept = d
        .watch
        .move_sibling_to_backups(&notice.sibling, aside.path())
        .expect("moved");
    assert_ne!(kept, opened, "another copy was made");
    assert_eq!(
        skrib_format::disk_state::probe(&kept).unwrap().digest(),
        Some(notice.sibling.digest.as_str())
    );
    assert_eq!(std::fs::read(&opened).unwrap(), b"the copy, worked on");
    assert!(!copy.exists());
}

#[test]
fn the_name_a_copy_is_parked_under_is_taken_and_never_another_file_s() {
    let d = desk();
    let copy = conflict_copy(&d);
    // Where the move parks it: a name of its own, which no sweep of temporary
    // files takes for one, and which is taken as it is handed out.
    let parked = SyncWatchViewModel::parked_name_for_tests(&copy).expect("a name");
    let name = parked.file_name().unwrap().to_string_lossy().into_owned();
    assert!(!name.starts_with('.'), "{name}");
    assert!(name.ends_with(".skrib"), "{name}");
    assert!(
        !name.contains(".~skrib-") && !name.ends_with(".tmp"),
        "nothing that sweeps temporary files may take it for one: {name}"
    );
    assert_eq!(
        std::fs::read(&parked).unwrap(),
        b"",
        "held by an empty file"
    );
    // Asked again, with that one held: the next, never the same.
    let next = SyncWatchViewModel::parked_name_for_tests(&copy).expect("another name");
    assert_ne!(next, parked);
    // Another computer's version lands under the next name after that before
    // anything asks: it is not handed out, and not written over.
    let theirs = parked.with_file_name(name.replace("(being moved)", "(being moved 3)"));
    std::fs::write(&theirs, b"another computer's version").unwrap();
    let after = SyncWatchViewModel::parked_name_for_tests(&copy).expect("a third name");
    assert!(
        after != parked && after != next && after != theirs,
        "{after:?}"
    );
    assert_eq!(
        std::fs::read(&theirs).unwrap(),
        b"another computer's version"
    );

    // The move replaces the empty file that held the name, and nothing else.
    std::fs::rename(&copy, &parked).unwrap();
    assert!(!copy.exists());
    assert!(!std::fs::read(&parked).unwrap().is_empty());
    // A name given back is removed only while it is still the empty file:
    // what took its place meanwhile is somebody's version.
    SyncWatchViewModel::give_name_back_for_tests(&parked);
    assert!(parked.exists(), "not empty: not ours to remove");
    SyncWatchViewModel::give_name_back_for_tests(&next);
    assert!(!next.exists(), "the empty one goes");
    // A name taken and never used, by a run that stopped there, is never
    // cleared: nothing tells it from another computer's file of that name.
    let left = SyncWatchViewModel::parked_name_for_tests(&theirs).expect("a name");
    age(&left);
    let other = SyncWatchViewModel::parked_name_for_tests(&theirs).expect("another");
    assert_ne!(other, left);
    assert!(left.exists());
}

#[test]
fn moving_a_version_leaves_no_file_of_ours_beside_the_project() {
    let d = desk();
    conflict_copy(&d);
    assert!(d.list_at(Instant::now(), &quiet()));
    let notice = d.watch.siblings().get().remove(0);
    let aside = tempfile::tempdir().unwrap();
    d.watch
        .move_sibling_to_backups(&notice.sibling, aside.path())
        .expect("moved");
    let left: Vec<String> = std::fs::read_dir(d.project.path.parent().unwrap())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".~skrib-") || name.contains("being moved"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn opening_another_version_copies_it_once_and_leaves_it() {
    let d = desk();
    let copy = conflict_copy(&d);
    assert!(d.list_at(Instant::now(), &quiet()));
    let notice = d.watch.siblings().get().remove(0);
    let aside = tempfile::tempdir().unwrap();
    let first = d
        .watch
        .sibling_to_open(&notice.sibling, aside.path())
        .expect("a copy to open");
    let second = d
        .watch
        .sibling_to_open(&notice.sibling, aside.path())
        .expect("the same copy");
    assert_eq!(first, second);
    assert!(copy.exists(), "nothing is decided by reading it");
    assert_eq!(d.watch.siblings().get().len(), 1, "and the notice stays");
}

// ── Leaving ──────────────────────────────────────────────────────────────────

#[test]
fn a_session_dropped_without_a_word_leaves_no_presence() {
    let d = desk();
    assert!(d.list_at(Instant::now(), &prefs()));
    let file = d.presence_file(DEVICE);
    assert!(file.exists());
    let Desk { watch, .. } = d;
    drop(watch);
    assert!(!file.exists());
}

#[test]
fn leaving_the_application_removes_every_presence_it_wrote() {
    let d = desk();
    assert!(d.list_at(Instant::now(), &prefs()));
    let file = d.presence_file(DEVICE);
    assert!(file.exists());
    // What `leave_all` does, kept to this test's own project: the set is the
    // process's, and other tests announce beside this one.
    leave_where(|a| a.project == d.project.path);
    assert!(!file.exists());
}

#[test]
fn an_answer_about_a_project_the_watch_has_left_is_dropped() {
    let d = desk();
    let t0 = Instant::now();
    d.watch.due(t0, &quiet());
    d.save_state.bump_dirty();
    arrive(&d.project.path, b"something else");
    let job = d
        .watch
        .due(t0 + PROBE_EVERY, &quiet())
        .probe
        .expect("a look is due");
    let looked = job.run();
    // The project is closed while the look is out.
    d.watch.leave();
    assert_eq!(
        d.watch.absorb_probe(&job, looked, t0 + PROBE_EVERY),
        ProbeNews::Nothing
    );
    assert!(!d.save_state.is_held());
}

#[test]
fn a_listing_that_outlived_its_project_announces_nothing() {
    let d = desk();
    let t0 = Instant::now();
    let job = d.watch.due(t0, &prefs()).listing.expect("a listing");
    // The project is closed before the listing runs.
    d.watch.leave();
    let listing = job.run();
    assert!(!listing.announced);
    assert!(!d.presence_file(DEVICE).exists());
    d.watch.absorb_listing(&job, listing, t0);
    assert!(d.watch.others().get().is_empty());
}

#[test]
fn leaving_does_not_remove_another_computer_s_file_under_the_same_id() {
    let d = desk();
    assert!(d.list_at(Instant::now(), &prefs()));
    let file = d.presence_file(DEVICE);
    // A cloned disk: the other computer writes under the same id.
    let mut theirs: Presence =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).expect("a presence");
    theirs.host = "portable".to_string();
    std::fs::write(&file, serde_json::to_vec(&theirs).unwrap()).unwrap();
    d.watch.leave();
    assert!(file.exists(), "it is not this computer's to remove");
}

// ── A project kept as a folder ───────────────────────────────────────────────

/// Date every file under `root` as last written a minute ago.
fn age_folder(root: &Path) {
    for entry in std::fs::read_dir(root).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            age_folder(&path);
        } else {
            age(&path);
        }
    }
}

/// A folder project saved once, then found by a new session the way `spoil`
/// left it.
fn folder_desk(spoil: impl FnOnce(&Path)) -> Desk {
    let project = RealProject::folder_novel();
    let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
    save_state.bump_dirty();
    assert!(
        save_state.save_before_exit(Duration::from_secs(60)),
        "the first save"
    );
    let (path, dir) = project.into_place();
    let root = disk_baseline::folder_root(&path);
    assert!(root.join(skrib_format::seal::SEAL_NAME).is_file(), "sealed");
    spoil(&root);
    let project = RealProject::opened(path, dir);
    let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
    desk_on(project, save_state)
}

/// Make the folder look like another computer's save still arriving.
fn saving_elsewhere(root: &Path) {
    let mut seal = skrib_format::seal::read(root).expect("the seal of the first save");
    seal.state = skrib_format::seal::SealState::Saving;
    seal.device = OTHER_DEVICE.to_string();
    seal.host = "laptop".to_string();
    seal.label = "Laptop".to_string();
    skrib_format::seal::write(root, &seal).unwrap();
}

#[test]
fn a_whole_folder_opens_for_writing_and_is_watched_like_a_file() {
    let d = folder_desk(|_| {});
    let path = d.project.path.to_string_lossy().into_owned();
    assert!(!d.watch.note_opened(&path));
    assert!(!d.save_state.is_held());
    d.save_state.bump_dirty();
    assert!(d.save_state.save_before_exit(Duration::from_secs(60)));

    // Another computer's version of one file arrives.
    let root = disk_baseline::folder_root(&d.project.path);
    arrive(&root.join("project.skrib"), b"another computer's manifest");
    age_folder(&root);
    let t0 = Instant::now();
    d.tick(t0, &quiet());
    // Seen once, then confirmed.
    assert_eq!(d.look_at(t0 + PROBE_EVERY), ProbeNews::Nothing);
    let news = d.look_at(t0 + PROBE_EVERY + CONFIRM_AFTER);
    let held = match news {
        ProbeNews::ChangedWhileClean(held) => held,
        other => panic!("the change is seen: {other:?}"),
    };
    let folder = held.folder.expect("a folder says which files");
    assert_eq!(folder.differ, 1);
    assert_eq!(folder.names, vec!["project.skrib".to_string()]);
    assert!(held.disk_digest.is_none(), "no one file to write over");
}

#[test]
fn a_folder_that_is_not_whole_opens_for_reading_until_it_is() {
    let d = folder_desk(saving_elsewhere);
    let path = d.project.path.to_string_lossy().into_owned();
    let root = disk_baseline::folder_root(&d.project.path);

    assert!(d.watch.note_opened(&path), "open for reading");
    let held = d
        .save_state
        .held()
        .get()
        .expect("saving is stopped at once");
    assert_eq!(held.reason, StopReason::ChangedOnDisk);
    let reasons = held.reading().expect("and says why").to_string();
    assert!(reasons.contains("saving_elsewhere"), "{reasons}");
    assert!(reasons.contains("Laptop"), "{reasons}");

    // Nothing typed here reaches the folder.
    let before = std::fs::read(root.join("project.skrib")).unwrap();
    d.save_state.bump_dirty();
    assert!(!d.save_state.save_before_exit(Duration::from_secs(60)));
    assert_eq!(std::fs::read(root.join("project.skrib")).unwrap(), before);
    assert!(
        d.save_state
            .held()
            .get()
            .is_some_and(|h| h.reading().is_some())
    );

    // The look says what the folder is like now, and does not release it.
    age_folder(&root);
    let t0 = Instant::now();
    d.tick(t0, &quiet());
    assert_eq!(d.look_at(t0 + PROBE_EVERY), ProbeNews::Nothing);
    match d.watch.folder_now().get() {
        FolderNow::Reasons(now) => assert!(now.contains("saving_elsewhere"), "{now}"),
        other => panic!("still not whole: {other:?}"),
    }

    // The other computer's save arrives whole.
    let mut seal = skrib_format::seal::read(&root).unwrap();
    seal.state = skrib_format::seal::SealState::Complete;
    skrib_format::seal::write(&root, &seal).unwrap();
    // The seal is the proof: it lists every file as it must be, and they are.
    assert_eq!(d.look_at(t0 + PROBE_EVERY * 2), ProbeNews::Nothing);
    assert_eq!(d.watch.folder_now().get(), FolderNow::Whole);
    // Whole on disk, but this session read it while it was not: it stays
    // open for reading until it is opened again.
    assert!(
        d.save_state
            .held()
            .get()
            .is_some_and(|h| h.reading().is_some())
    );
}

/// Date every file under `root` an hour ahead of this computer's clock.
fn date_ahead(root: &Path) {
    for entry in std::fs::read_dir(root).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            date_ahead(&path);
        } else {
            let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
            file.set_modified(std::time::SystemTime::now() + Duration::from_secs(3600))
                .unwrap();
        }
    }
}

#[test]
fn a_folder_that_became_whole_is_said_so_once_it_is_left_alone_whatever_its_dates() {
    let d = folder_desk(saving_elsewhere);
    let root = disk_baseline::folder_root(&d.project.path);
    let path = d.project.path.to_string_lossy().into_owned();
    assert!(d.watch.note_opened(&path));
    let mut seal = skrib_format::seal::read(&root).unwrap();
    seal.state = skrib_format::seal::SealState::Complete;
    skrib_format::seal::write(&root, &seal).unwrap();

    // Its files were written a moment ago: it may still be arriving.
    let t0 = Instant::now();
    d.tick(t0, &quiet());
    assert_eq!(d.look_at(t0 + PROBE_EVERY), ProbeNews::Nothing);
    assert_eq!(d.watch.folder_now().get(), FolderNow::NotLooked);

    // The other computer's clock runs an hour fast, and the sync client kept
    // its dates: no wait ends that, and the folder is whole.
    date_ahead(&root);
    assert_eq!(d.look_at(t0 + PROBE_EVERY * 2), ProbeNews::Nothing);
    assert_eq!(d.watch.folder_now().get(), FolderNow::Whole);
}

#[test]
fn opening_a_folder_as_it_is_takes_the_writers_word_once() {
    use disk_baseline::FolderDecision;
    let project = RealProject::folder_novel();
    let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
    save_state.bump_dirty();
    assert!(save_state.save_before_exit(Duration::from_secs(60)));
    let (path, dir) = project.into_place();
    let root = disk_baseline::folder_root(&path);
    saving_elsewhere(&root);

    // The banner's answer, then the open it was given for.
    disk_baseline::decide_folder(&path, FolderDecision::Trust);
    let project = RealProject::opened(path, dir);
    let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
    let d = desk_on(project, save_state);
    let path = d.project.path.to_string_lossy().into_owned();
    assert!(!d.watch.note_opened(&path), "open for writing");
    d.save_state.bump_dirty();
    assert!(d.save_state.save_before_exit(Duration::from_secs(60)));
    // And the save sealed the folder as this session's.
    let seal = skrib_format::seal::read(&root).unwrap();
    assert_eq!(seal.state, skrib_format::seal::SealState::Complete);
    assert_ne!(seal.device, OTHER_DEVICE);

    // The word was for that open: the next one is judged again.
    saving_elsewhere(&root);
    let (path, dir) = d.project.into_place();
    let project = RealProject::opened(path, dir);
    let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
    let d = desk_on(project, save_state);
    let path = d.project.path.to_string_lossy().into_owned();
    assert!(d.watch.note_opened(&path), "open for reading again");
}
