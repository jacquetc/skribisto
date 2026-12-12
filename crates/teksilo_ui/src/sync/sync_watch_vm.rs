// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `SyncWatchViewModel`: what an open project learns by looking at the disk
//! between two saves.
//!
//! A project kept in a folder a sync service copies between two computers can
//! change while it is open. The guarantee is the check every save makes
//! (`work_management::disk_baseline`); this is what tells the writer **before**
//! they type into the old version, and what tells the other computer the
//! project is open here.
//!
//! Three things, each on its own clock:
//!
//! - **The look** ([`PROBE_EVERY`]): is the project on disk still the one this
//!   session knows? A change seen twice in a row stops saving
//!   ([`SaveStateViewModel::hold_from_look`]) and the banner of the held state
//!   comes up; the project found as known again releases it. Twice, because a
//!   file a sync client is still writing is a different file at every look.
//! - **The presence** ([`PRESENCE_EVERY`]): one small file beside the project
//!   says it is open on this computer (`skrib_format::presence`), and the same
//!   files of other computers are read ([`SyncWatchViewModel::others`]).
//! - **The listing** ([`LIST_EVERY`]): other versions of the project a sync
//!   service kept beside it ([`SyncWatchViewModel::siblings`]), and, when the
//!   project is gone from its path, the file it may have been renamed to.
//!
//! No file watcher: blind on network mounts, on macOS it reports every event
//! under the watched folder (which may be a whole synced tree), and the save's
//! own check is the guarantee in any case.
//!
//! **Threads.** Everything that touches the disk is a job ([`ProbeJob`],
//! [`ListingJob`]): plain data that is `Send`, run wherever the caller likes,
//! whose result comes back through [`SyncWatchViewModel::absorb_probe`] and
//! [`SyncWatchViewModel::absorb_listing`]. The view-model itself never blocks
//! and holds no thread, so every rule here is a headless test. `app::wiring`
//! runs the jobs off the UI thread.
//!
//! Tier 2: one per open `Work`, shared by its windows (`sessions::WorkSession`).
//! Each window's timer asks [`SyncWatchViewModel::due`]; only one is handed a
//! job.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use common::open_work::OpenWork;
use frontend::work_management::disk_baseline::{self, Expect, Glance, Looked, Refused};
use skrib_format::presence::{self, Liveness, Presence};
use teksilo::prelude::Signal;

use super::device::{self, SyncEnv};
use super::local_state;
use super::siblings::{self, Sibling};
use crate::app_ids::AppIds;
use crate::save::{Held, SaveStateViewModel, StopReason};
use crate::singles::{SingleWork, SingleWorkInfo};
use frontend::AppContext;

/// How often the project on disk is looked at.
pub const PROBE_EVERY: Duration = Duration::from_secs(5);
/// How soon a change seen once is looked at again, to be believed.
pub const CONFIRM_AFTER: Duration = Duration::from_secs(2);
/// How often the folder beside the project is listed.
pub const LIST_EVERY: Duration = Duration::from_secs(60);
/// How often this computer says it still has the project open.
pub const PRESENCE_EVERY: Duration = Duration::from_secs(5 * 60);
/// A file written less than this long ago may still be being written: a change
/// is not believed before it has been left alone that long.
pub const SETTLED_AFTER: Duration = Duration::from_secs(10);
/// One look in this many reads the file whatever its size and date say: a sync
/// client that keeps both through a replacement is not trusted for ever.
const READ_EVERY: u32 = 12;
/// A job that has not come back after this long is taken as lost (its window
/// closed under it), and another may be handed out.
const JOB_LOST_AFTER: Duration = Duration::from_secs(90);

/// What the writer set in Settings ▸ Backup & sync ▸ Sync, as read when a timer
/// asks what is due.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncPrefs {
    /// `sync.announce_presence`.
    pub announce: bool,
    /// `sync.device_label`.
    pub label: String,
}

/// The project a watch is about: which open Work, where, and its lasting id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub work: OpenWork,
    pub path: PathBuf,
    pub unique_id: String,
}

/// One look at the project on disk.
#[derive(Debug, Clone)]
pub struct ProbeJob {
    pub subject: Subject,
    /// Which job this is, so that its answer frees its own slot and no other.
    id: u64,
    glance: Option<Glance>,
    /// The project is a folder open for reading: the look asks whether it
    /// could be opened for writing now.
    reading: bool,
}

/// What the folder of a project open for reading is like now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum FolderNow {
    /// Not looked at since the project was opened.
    #[default]
    NotLooked,
    /// It could be opened for writing.
    Whole,
    /// It could not: the reasons, as JSON (`skrib_format::seal::Reason`, plus
    /// the kinds `interrupted_here` and `unreadable`).
    Reasons(String),
}

/// What a [`ProbeJob`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probed {
    pub looked: Looked,
    /// Whether what is at the path has been left alone for [`SETTLED_AFTER`]
    /// (or nothing is there). A file written more recently may be half of a
    /// download.
    pub settled: bool,
    /// For a folder open for reading: what it is like now. `None` for any
    /// other project, which is not asked.
    pub folder_now: Option<FolderNow>,
}

impl ProbeJob {
    /// Look. Reads the file only when its size or date moved.
    pub fn run(&self) -> Probed {
        let looked =
            disk_baseline::look(self.subject.work, &self.subject.path, self.glance.as_ref());
        // Asked after the read, so a write that landed during it counts.
        // Only a date that was read and lies far enough back says so. One
        // that cannot be read, or lies ahead of this computer's clock, proves
        // nothing, and the look comes again in a moment.
        let settled = match std::fs::metadata(&self.subject.path) {
            Ok(_) => disk_baseline::last_touched(&self.subject.path)
                .and_then(|touched| touched.elapsed().ok())
                .is_some_and(|age| age >= SETTLED_AFTER),
            Err(e) => matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ),
        };
        // Reads every file of the folder: only for a project open for reading,
        // where it is the one thing the writer waits for.
        //
        // A folder that is whole, but was touched a moment ago, may be in the
        // middle of arriving: it is said to be whole once it is left alone.
        // "A moment ago" is a date that was read and lies within the last few
        // seconds. One ahead of this computer's clock (the other computer's
        // runs fast, and the sync client keeps its dates) is not: held to
        // `settled`, such a folder would never be said to be whole, and the
        // open that follows judges it again in any case.
        let just_touched = disk_baseline::last_touched(&self.subject.path)
            .and_then(|touched| touched.elapsed().ok())
            .is_some_and(|age| age < SETTLED_AFTER);
        let folder_now =
            self.reading.then(
                || match disk_baseline::folder_reasons_now(&self.subject.path) {
                    None if just_touched => FolderNow::NotLooked,
                    None => FolderNow::Whole,
                    Some(reasons) => FolderNow::Reasons(reasons),
                },
            );
        Probed {
            looked,
            settled,
            folder_now,
        }
    }
}

/// One pass over the folder beside the project.
#[derive(Debug, Clone)]
pub struct ListingJob {
    pub subject: Subject,
    /// Which job this is, so that its answer frees its own slot and no other.
    id: u64,
    /// The watch's count of projects left, and its value when this job was
    /// made: a job that outlived its project announces nothing.
    epoch: Arc<AtomicU64>,
    at_epoch: u64,
    /// This computer's presence, to write when `refresh` says so or when its
    /// file is not there. `None`: nothing is announced.
    own: Option<Presence>,
    refresh: bool,
    /// Projects this computer no longer announces.
    retire: Vec<Announcement>,
    device: Option<String>,
    host: String,
    /// The project is gone from its path: look for what it was renamed to.
    missing: bool,
    /// Contents this installation wrote since the last pass, to remember.
    written: Vec<String>,
    /// Where the installation's memory of copies is (`sync::local_state`).
    state_dir: Option<PathBuf>,
}

/// What a [`ListingJob`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    /// Every presence beside the project that is not this computer's own.
    pub others: Vec<Presence>,
    /// Other versions of the project the writer has not chosen to leave, and
    /// whether each is a version this computer wrote.
    pub siblings: Vec<(Sibling, bool)>,
    pub renamed: Option<PathBuf>,
    /// This computer's presence file was written in this pass.
    pub announced: bool,
}

impl ListingJob {
    /// List. Every failure is silent: a folder that cannot be read has nothing
    /// to say, and a presence that cannot be written is not the writer's
    /// problem.
    pub fn run(&self) -> Listing {
        for gone in &self.retire {
            gone.remove();
        }
        let project = &self.subject.path;
        let current = || self.epoch.load(Ordering::SeqCst) == self.at_epoch;
        let mut announced = false;
        if let Some(own) = &self.own
            && current()
        {
            let there = presence::path_for(project, &own.device).is_some_and(|p| p.is_file());
            if (self.refresh || !there) && matches!(presence::write_own(project, own), Ok(true)) {
                announced = true;
                // The project was left while this was being written: what was
                // written is taken back, since nothing else will.
                if !current() {
                    let _ = presence::remove_own(project, &own.device, &own.host, &own.session);
                    announced = false;
                }
            }
        }
        let others = presence::list(project)
            .into_iter()
            .filter(|p| match &self.device {
                Some(device) => !presence::is_own(p, device, &self.host),
                // No id of our own: nothing here can be ours.
                None => true,
            })
            .collect();

        let copies = match &self.state_dir {
            Some(dir) => {
                if !self.written.is_empty() {
                    local_state::update_in(dir, |c| c.note_all_written(&self.written));
                }
                local_state::load_in(dir)
            }
            None => local_state::Copies::default(),
        };
        let siblings = siblings::find(project, &self.subject.unique_id)
            .into_iter()
            .filter(|s| !copies.is_left(&s.path, &s.digest))
            .map(|s| {
                let own = copies.wrote(&s.digest) || self.written.contains(&s.digest);
                (s, own)
            })
            .collect();
        let renamed = self
            .missing
            .then(|| siblings::renamed_candidate(project, &self.subject.unique_id))
            .flatten();
        Listing {
            others,
            siblings,
            renamed,
            announced,
        }
    }
}

/// Another computer that has, or had, the project open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherComputer {
    pub device: String,
    /// The name to show for it.
    pub name: String,
    pub liveness: Liveness,
    /// When it opened the project.
    pub opened: Option<chrono::DateTime<chrono::Utc>>,
    /// When it last said it was still there.
    pub seen: Option<chrono::DateTime<chrono::Utc>>,
}

/// Another version of the project, as the banner shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiblingNotice {
    pub sibling: Sibling,
    /// Its content is a version this installation wrote: with a sync service
    /// that keeps the local version as the copy (Nextcloud), it is this
    /// computer's own work.
    pub own_version: bool,
}

/// What a look changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeNews {
    Nothing,
    /// The project changed on disk; saving is now stopped.
    Held(Held),
    /// It changed on disk and nothing here is unsaved: the caller may reopen it
    /// (the writer's setting), or call
    /// [`SaveStateViewModel::hold_from_look`] with this. Saving is **not**
    /// stopped yet.
    ChangedWhileClean(Held),
    /// The project on disk is the one this session knows again; saving is no
    /// longer stopped.
    Released,
}

/// What is due at a tick.
#[derive(Debug)]
pub struct Due {
    pub probe: Option<ProbeJob>,
    pub listing: Option<ListingJob>,
    /// When to ask again at the latest. `None`: nothing to watch.
    pub next: Option<Instant>,
}

/// A presence file this computer wrote: where, and whose it must be to be
/// removed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Announcement {
    project: PathBuf,
    device: String,
    host: String,
    /// The session that wrote it: a file a later session wrote at the same
    /// place is not this one's to remove.
    session: String,
}

impl Announcement {
    /// Remove the file, unless another computer's stands there now.
    fn remove(&self) {
        let _ = presence::remove_own(&self.project, &self.device, &self.host, &self.session);
    }
}

struct Announced {
    file: Announcement,
    opened_at: String,
}

struct Inner {
    app_ctx: Rc<AppContext>,
    ids: AppIds,
    single_work: SingleWork,
    single_work_info: SingleWorkInfo,
    save_state: SaveStateViewModel,
    backup_mode: Signal<bool>,
    /// Which computer this is, resolved when first needed: a session that never
    /// looks at the disk mints no device id.
    env: OnceCell<SyncEnv>,

    others: Signal<Vec<OtherComputer>>,
    siblings: Signal<Vec<SiblingNotice>>,
    renamed: Signal<Option<PathBuf>>,

    /// The project the state below is about.
    subject: RefCell<Option<Subject>>,
    next_probe: Cell<Option<Instant>>,
    next_listing: Cell<Option<Instant>>,
    /// The look and the listing that are out: which job, since when.
    probing: Cell<Option<(u64, Instant)>>,
    listing: Cell<Option<(u64, Instant)>>,
    next_job: Cell<u64>,
    /// Looks handed out for this project, for [`READ_EVERY`].
    looks: Cell<u32>,
    /// Counts the projects this watch has left: see [`ListingJob::epoch`].
    epoch: Arc<AtomicU64>,
    glance: RefCell<Option<Glance>>,
    /// A difference seen once, waiting to be seen again.
    unconfirmed: RefCell<Option<Refused>>,
    /// What this computer announces now.
    announced: RefCell<Option<Announced>>,
    presence_written: Cell<Option<Instant>>,
    /// Presence files to remove at the next pass.
    retire: RefCell<Vec<Announcement>>,
    /// `seen_at` of each other device at the previous look.
    seen_before: RefCell<HashMap<String, String>>,
    /// Every other computer the last listing found, shown or not.
    all_others: RefCell<Vec<OtherComputer>>,
    /// The notices about other computers the writer closed, for this session:
    /// one comes back when what it says changes (left open, then open again).
    closed_others: RefCell<HashSet<(String, Liveness)>>,
    /// The content of the project as last written by this session.
    last_written: RefCell<Option<String>>,
    /// Contents written since the last listing, to remember.
    written: RefCell<Vec<String>>,
    /// Whether the last tick found the project missing from its path.
    was_missing: Cell<bool>,
    /// Copies of other versions made to be opened: content → where.
    opened_copies: RefCell<HashMap<String, PathBuf>>,
    /// For a folder open for reading: what the last look found it to be.
    folder_now: Signal<FolderNow>,
}

/// What an open project learns by looking at the disk. Cheap to clone.
/// Why the other version a sync service kept could not be copied or moved.
/// It is left where it is in every one of these cases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SiblingError {
    /// The platform gives the app no folder to keep it in.
    NoFolder,
    /// The copy made of it, at this path, does not hold it.
    CopyDiffers(String),
    /// No name was free beside it to take it out of the sync service's way.
    NoFreeName,
    /// It changed while it was being moved; it is at this path.
    ChangedWhileMoving(String),
    /// Copying or moving failed, for the reason the system gave.
    Failed(String),
}

impl SiblingError {
    /// What the writer is told.
    pub fn said(&self) -> teksilo::i18n::LocalizedString {
        use teksilo::prelude::tr;
        match self {
            SiblingError::NoFolder => tr!(sync_sibling_no_aside_folder()),
            SiblingError::CopyDiffers(path) => tr!(sync_sibling_copy_differs(path = path.clone())),
            SiblingError::NoFreeName => tr!(sync_sibling_no_free_name()),
            SiblingError::ChangedWhileMoving(path) => {
                tr!(sync_sibling_changed_while_moving(path = path.clone()))
            }
            SiblingError::Failed(error) => tr!(sync_sibling_failed(error = error.clone())),
        }
    }
}

#[derive(Clone)]
pub struct SyncWatchViewModel {
    inner: Rc<Inner>,
}

/// The presence files this process has written and not removed, so that leaving
/// the application removes them whatever state its windows are in.
fn announced_by_process() -> &'static Mutex<HashSet<Announcement>> {
    static SET: OnceLock<Mutex<HashSet<Announcement>>> = OnceLock::new();
    SET.get_or_init(Default::default)
}

fn process_set() -> std::sync::MutexGuard<'static, HashSet<Announcement>> {
    announced_by_process()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Remove every presence file this process still announces. For the one place
/// the whole application leaves from (`startup`), beside the release of its
/// open-project claims.
pub fn leave_all() {
    leave_where(|_| true);
}

/// [`leave_all`] for the announcements `which` picks. Its own function because
/// the set is the process's: a test leaving everything would take the files of
/// every test running beside it.
fn leave_where(which: impl Fn(&Announcement) -> bool) {
    let gone: Vec<Announcement> = {
        let mut set = process_set();
        let gone: Vec<Announcement> = set.iter().filter(|a| which(a)).cloned().collect();
        for a in &gone {
            set.remove(a);
        }
        gone
    };
    for a in gone {
        a.remove();
    }
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

impl SyncWatchViewModel {
    pub fn new(
        app_ctx: Rc<AppContext>,
        ids: AppIds,
        single_work: SingleWork,
        single_work_info: SingleWorkInfo,
        save_state: SaveStateViewModel,
        backup_mode: Signal<bool>,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                app_ctx,
                ids,
                single_work,
                single_work_info,
                save_state,
                backup_mode,
                env: OnceCell::new(),
                others: Signal::new(Vec::new()),
                siblings: Signal::new(Vec::new()),
                renamed: Signal::new(None),
                subject: RefCell::new(None),
                next_probe: Cell::new(None),
                next_listing: Cell::new(None),
                probing: Cell::new(None),
                listing: Cell::new(None),
                next_job: Cell::new(0),
                looks: Cell::new(0),
                epoch: Arc::new(AtomicU64::new(0)),
                glance: RefCell::new(None),
                unconfirmed: RefCell::new(None),
                announced: RefCell::new(None),
                presence_written: Cell::new(None),
                retire: RefCell::new(Vec::new()),
                seen_before: RefCell::new(HashMap::new()),
                all_others: RefCell::new(Vec::new()),
                closed_others: RefCell::new(HashSet::new()),
                last_written: RefCell::new(None),
                written: RefCell::new(Vec::new()),
                was_missing: Cell::new(false),
                opened_copies: RefCell::new(HashMap::new()),
                folder_now: Signal::new(FolderNow::NotLooked),
            }),
        }
    }

    /// Give this watch a computer and a memory of its own, in place of the
    /// installation's.
    #[cfg(test)]
    pub fn with_env(self, env: SyncEnv) -> Self {
        let _ = self.inner.env.set(env);
        self
    }

    fn env(&self) -> &SyncEnv {
        self.inner.env.get_or_init(|| {
            if cfg!(test) {
                // A test that gave no computer of its own must not mint an id
                // in, or write a memory into, the developer's own data
                // directory.
                SyncEnv::none()
            } else {
                SyncEnv::installation()
            }
        })
    }

    /// The other computers that have, or had, the project open.
    pub fn others(&self) -> Signal<Vec<OtherComputer>> {
        self.inner.others.clone()
    }

    /// The other versions of the project a sync service kept beside it.
    pub fn siblings(&self) -> Signal<Vec<SiblingNotice>> {
        self.inner.siblings.clone()
    }

    /// The file the project may have been renamed to, while it is gone from its
    /// path.
    pub fn renamed(&self) -> Signal<Option<PathBuf>> {
        self.inner.renamed.clone()
    }

    /// The project to watch now: an open Work that has a place on disk and is
    /// not a backup or a kept copy shown in its own window.
    fn current_subject(&self) -> Option<Subject> {
        let i = &self.inner;
        if i.backup_mode.get() {
            return None;
        }
        let work = i.ids.open_work(&i.app_ctx)?;
        let path = i.single_work_info.file_name().get()?;
        if path.trim().is_empty() {
            return None;
        }
        Some(Subject {
            work,
            path: PathBuf::from(path),
            unique_id: i.single_work.unique_id().get(),
        })
    }

    /// Start over for `subject`: nothing known of one project is true of
    /// another, and a project saved under a new name is another place.
    fn adopt(&self, subject: Option<Subject>, now: Instant) {
        let i = &self.inner;
        // A listing still out for the project being left announces nothing.
        i.epoch.fetch_add(1, Ordering::SeqCst);
        i.looks.set(0);
        // The presence at the old place goes, at the next pass or now.
        if let Some(old) = i.announced.borrow_mut().take() {
            i.retire.borrow_mut().push(old.file);
        }
        i.presence_written.set(None);
        *i.glance.borrow_mut() = None;
        *i.unconfirmed.borrow_mut() = None;
        i.seen_before.borrow_mut().clear();
        i.all_others.borrow_mut().clear();
        i.closed_others.borrow_mut().clear();
        *i.last_written.borrow_mut() = None;
        i.was_missing.set(false);
        i.opened_copies.borrow_mut().clear();
        set_if_changed(&i.folder_now, FolderNow::NotLooked);
        i.probing.set(None);
        i.listing.set(None);
        set_if_changed(&i.others, Vec::new());
        set_if_changed(&i.siblings, Vec::new());
        set_if_changed(&i.renamed, None);
        let watching = subject.is_some();
        *i.subject.borrow_mut() = subject;
        if watching {
            i.next_probe.set(Some(now + PROBE_EVERY));
            // The folder is looked at as soon as the project is open: that is
            // when "also open on another computer" is news.
            i.next_listing.set(Some(now));
        } else {
            i.next_probe.set(None);
            i.next_listing.set(None);
            self.retire_now();
        }
    }

    /// Remove, now, the presence files waiting to be removed. Only where no
    /// pass will come to do it: one `unlink` each.
    fn retire_now(&self) {
        let retire: Vec<Announcement> = self.inner.retire.borrow_mut().drain(..).collect();
        let mut set = process_set();
        for gone in retire {
            gone.remove();
            set.remove(&gone);
        }
    }

    /// The project is being closed (or its window's session ends): stop
    /// announcing it, now, and remember what this session wrote.
    pub fn leave(&self) {
        let i = &self.inner;
        let written: Vec<String> = i.written.borrow_mut().drain(..).collect();
        if !written.is_empty()
            && let Some(dir) = &self.env().state_dir
        {
            local_state::update_in(dir, |c| c.note_all_written(&written));
        }
        self.adopt(None, Instant::now());
    }

    /// A save of this session landed: remember what it wrote, so that a sync
    /// copy holding exactly that is known for this computer's own version.
    pub fn note_saved(&self) {
        let i = &self.inner;
        // Asked afresh, not read from the last tick: the first save of a
        // project can land before any timer has looked at it.
        let Some(subject) = self.current_subject() else {
            return;
        };
        let Some(Expect::File(digest)) = disk_baseline::get(subject.work, &subject.path) else {
            return;
        };
        if i.last_written.borrow().as_deref() == Some(digest.as_str()) {
            return;
        }
        *i.last_written.borrow_mut() = Some(digest.clone());
        i.written.borrow_mut().push(digest);
    }

    /// For a folder open for reading: what the last look found it to be.
    pub fn folder_now(&self) -> Signal<FolderNow> {
        self.inner.folder_now.clone()
    }

    /// Why the open project's folder is open for reading, when that is what
    /// stops saving here.
    fn reading_reasons(&self) -> Option<String> {
        let held = self.inner.save_state.held().get()?;
        let path = self.inner.single_work_info.file_name().get()?;
        (held.path == path)
            .then(|| held.reading().map(str::to_string))
            .flatten()
    }

    /// The project has just been opened: if its folder was not whole, it is
    /// open for reading, and saving is stopped from the first moment, before
    /// anything is typed, exactly as the first save would have stopped it.
    /// Returns whether it is.
    ///
    /// `path` is where the project was opened from, as its `WorkInfo` states
    /// it: given, not read from the single, which may not have caught up with
    /// a project loaded a moment ago.
    pub fn note_opened(&self, path: &str) -> bool {
        let i = &self.inner;
        let Some(work) = i.ids.open_work(&i.app_ctx) else {
            return false;
        };
        let Some(reasons) = disk_baseline::reading(work) else {
            return false;
        };
        set_if_changed(&i.folder_now, FolderNow::NotLooked);
        i.save_state.hold_from_look(Held {
            reason: StopReason::ChangedOnDisk,
            path: path.to_string(),
            disk_digest: None,
            folder: Some(crate::save::FolderDetail {
                reading: reasons,
                ..Default::default()
            }),
        });
        i.save_state
            .held()
            .get()
            .is_some_and(|h| h.reading().is_some())
    }

    /// What is due at `now`. Cheap when nothing is: two comparisons.
    ///
    /// A job handed out is owed back, to [`Self::absorb_probe`] or
    /// [`Self::absorb_listing`]; until then (or until it is taken as lost) no
    /// second one of its kind is handed out, to this window or another.
    pub fn due(&self, now: Instant, prefs: &SyncPrefs) -> Due {
        let i = &self.inner;
        let subject = self.current_subject();
        if *i.subject.borrow() != subject {
            self.adopt(subject.clone(), now);
        }
        let Some(subject) = subject else {
            return Due {
                probe: None,
                listing: None,
                next: None,
            };
        };

        // A project that has just gone missing is looked for at once.
        let missing = i
            .save_state
            .held()
            .get()
            .is_some_and(|h| h.reason == StopReason::MissingOnDisk);
        if missing != i.was_missing.replace(missing) {
            if missing {
                i.next_listing.set(Some(now));
            } else {
                set_if_changed(&i.renamed, None);
            }
        }
        // So is a change of mind about announcing.
        let announcing = i.announced.borrow().is_some();
        let wants = prefs.announce && self.env().device.is_some();
        if announcing != wants {
            i.next_listing.set(Some(now));
        }

        let lost = |out: Option<(u64, Instant)>| out.is_none_or(|(_, t)| now >= t + JOB_LOST_AFTER);

        let mut probe = None;
        if i.next_probe.get().is_some_and(|at| now >= at) && lost(i.probing.get()) {
            i.next_probe.set(Some(now + PROBE_EVERY));
            // A save of our own is a write the look must not read as news; it
            // answers "writing" anyway, and asking is cheaper.
            if !i.save_state.saving().get() {
                let id = self.job_id();
                i.probing.set(Some((id, now)));
                let look = i.looks.get();
                i.looks.set(look.wrapping_add(1));
                // The size and the date spare a read only while nothing is in
                // doubt: never while saving is stopped (the answer may release
                // it), and not for ever (a replacement can keep both).
                let read = i.save_state.is_held() || look % READ_EVERY == READ_EVERY - 1;
                probe = Some(ProbeJob {
                    subject: subject.clone(),
                    id,
                    glance: if read {
                        None
                    } else {
                        i.glance.borrow().clone()
                    },
                    reading: self.reading_reasons().is_some(),
                });
            }
        }

        let mut listing = None;
        if i.next_listing.get().is_some_and(|at| now >= at) && lost(i.listing.get()) {
            i.next_listing.set(Some(now + LIST_EVERY));
            let id = self.job_id();
            i.listing.set(Some((id, now)));
            listing = Some(self.listing_job(id, &subject, now, prefs, missing));
        }

        let next = [i.next_probe.get(), i.next_listing.get()]
            .into_iter()
            .flatten()
            .min();
        Due {
            probe,
            listing,
            next,
        }
    }

    fn job_id(&self) -> u64 {
        let id = self.inner.next_job.get();
        self.inner.next_job.set(id.wrapping_add(1));
        id
    }

    fn listing_job(
        &self,
        id: u64,
        subject: &Subject,
        now: Instant,
        prefs: &SyncPrefs,
        missing: bool,
    ) -> ListingJob {
        let i = &self.inner;
        let env = self.env();
        let device = env.device.clone();
        let host = env.host.clone();
        let mut own = None;
        let mut refresh = false;
        match (&device, prefs.announce) {
            (Some(device), true) => {
                let mut announced = i.announced.borrow_mut();
                let a = announced.get_or_insert_with(|| Announced {
                    file: Announcement {
                        project: subject.path.clone(),
                        device: device.clone(),
                        host: host.clone(),
                        session: uuid::Uuid::new_v4().simple().to_string(),
                    },
                    opened_at: now_rfc3339(),
                });
                refresh = i
                    .presence_written
                    .get()
                    .is_none_or(|t| now >= t + PRESENCE_EVERY);
                process_set().insert(a.file.clone());
                own = Some(Presence {
                    v: presence::VERSION,
                    device: device.clone(),
                    host: host.clone(),
                    label: device::label(&prefs.label, &host),
                    session: a.file.session.clone(),
                    app: env!("CARGO_PKG_VERSION").to_string(),
                    opened_at: a.opened_at.clone(),
                    seen_at: now_rfc3339(),
                });
            }
            _ => {
                // Not announcing (any more): what was announced goes.
                if let Some(old) = i.announced.borrow_mut().take() {
                    i.retire.borrow_mut().push(old.file);
                }
                i.presence_written.set(None);
            }
        }
        // A presence retired and announced at the same place in one pass (the
        // setting turned off and on) is simply written.
        let retire: Vec<Announcement> = i
            .retire
            .borrow_mut()
            .drain(..)
            .filter(|gone| own.is_none() || gone.project != subject.path)
            .collect();
        {
            let mut set = process_set();
            for gone in &retire {
                set.remove(gone);
            }
        }
        ListingJob {
            subject: subject.clone(),
            id,
            epoch: i.epoch.clone(),
            at_epoch: i.epoch.load(Ordering::SeqCst),
            retire,
            own,
            refresh,
            device,
            host,
            missing,
            written: i.written.borrow_mut().drain(..).collect(),
            state_dir: env.state_dir.clone(),
        }
    }

    /// Take a look's answer.
    pub fn absorb_probe(&self, job: &ProbeJob, probed: Probed, now: Instant) -> ProbeNews {
        let i = &self.inner;
        // Only the look that is out is heard. One given up for lost and
        // answered after all read the file as it was then: a newer look may
        // have stopped saving since, and an old "all is as known" must not
        // release it.
        if i.probing.get().map(|(id, _)| id) != Some(job.id) {
            return ProbeNews::Nothing;
        }
        i.probing.set(None);
        // Asked of the project as it is now, not as the last tick found it: a
        // Save As may have moved the window since, and an answer about the old
        // place says nothing of the new one.
        if i.subject.borrow().as_ref() != Some(&job.subject)
            || self.current_subject().as_ref() != Some(&job.subject)
        {
            return ProbeNews::Nothing;
        }
        let Probed {
            looked,
            settled,
            folder_now,
        } = probed;
        if let Some(folder_now) = folder_now {
            // Only while that is still what stops saving: an answer that
            // arrives after the project was reopened says nothing of it.
            if self.reading_reasons().is_some() {
                set_if_changed(&i.folder_now, folder_now);
            }
        }
        match looked {
            Looked::Writing | Looked::NotTracked => {
                *i.unconfirmed.borrow_mut() = None;
                ProbeNews::Nothing
            }
            Looked::Same(glance) => {
                *i.glance.borrow_mut() = glance;
                *i.unconfirmed.borrow_mut() = None;
                if i.save_state.release_from_look(&job.subject.path) {
                    ProbeNews::Released
                } else {
                    ProbeNews::Nothing
                }
            }
            Looked::Differs(refused) => {
                *i.glance.borrow_mut() = None;
                if i.save_state.is_held() || i.save_state.saving().get() {
                    *i.unconfirmed.borrow_mut() = None;
                    return ProbeNews::Nothing;
                }
                let confirmed = settled && i.unconfirmed.borrow().as_ref() == Some(&refused);
                if !confirmed {
                    // Seen once, or written a moment ago: a file still arriving
                    // differs from itself at the next look, and one whose
                    // download paused has only just been written. Look again
                    // soon.
                    *i.unconfirmed.borrow_mut() = Some(refused);
                    i.next_probe.set(Some(now + CONFIRM_AFTER));
                    return ProbeNews::Nothing;
                }
                *i.unconfirmed.borrow_mut() = None;
                let Some(reason) = StopReason::from_outcome(refused.refusal.code()) else {
                    return ProbeNews::Nothing;
                };
                let held = Held {
                    reason,
                    path: job.subject.path.to_string_lossy().into_owned(),
                    disk_digest: refused.disk_digest,
                    folder: refused.folder,
                };
                if reason == StopReason::ChangedOnDisk && !i.save_state.is_unsaved() {
                    return ProbeNews::ChangedWhileClean(held);
                }
                if i.save_state.hold_from_look(held.clone()) {
                    ProbeNews::Held(held)
                } else {
                    ProbeNews::Nothing
                }
            }
        }
    }

    /// Take a listing's answer.
    pub fn absorb_listing(&self, job: &ListingJob, listing: Listing, now: Instant) {
        let i = &self.inner;
        // As for a look: only the listing that is out is heard.
        if i.listing.get().map(|(id, _)| id) != Some(job.id) {
            return;
        }
        i.listing.set(None);
        if i.subject.borrow().as_ref() != Some(&job.subject)
            || self.current_subject().as_ref() != Some(&job.subject)
        {
            return;
        }
        if listing.announced {
            i.presence_written.set(Some(now));
        }
        let utc_now = chrono::Utc::now();
        let mut seen_now = HashMap::new();
        let others: Vec<OtherComputer> = {
            let before = i.seen_before.borrow();
            listing
                .others
                .iter()
                .map(|p| {
                    seen_now.insert(p.device.clone(), p.seen_at.clone());
                    OtherComputer {
                        device: p.device.clone(),
                        name: p.display_name().to_string(),
                        liveness: presence::liveness(
                            p,
                            before.get(&p.device).map(String::as_str),
                            utc_now,
                        ),
                        opened: p.opened(),
                        seen: p.seen(),
                    }
                })
                .collect()
        };
        // A computer seen open stays "open" while its file does not move only
        // until it is old: the judgement is made afresh at every look, from the
        // previous look's reading.
        *i.seen_before.borrow_mut() = seen_now;
        *i.all_others.borrow_mut() = others;
        self.publish_others();
        set_if_changed(
            &i.siblings,
            listing
                .siblings
                .into_iter()
                .map(|(sibling, own_version)| SiblingNotice {
                    sibling,
                    own_version,
                })
                .collect(),
        );
        set_if_changed(&i.renamed, listing.renamed);
    }

    /// Show every other computer whose notice the writer has not closed.
    fn publish_others(&self) {
        let i = &self.inner;
        let closed = i.closed_others.borrow();
        let shown: Vec<OtherComputer> = i
            .all_others
            .borrow()
            .iter()
            .filter(|o| !closed.contains(&(o.device.clone(), o.liveness)))
            .cloned()
            .collect();
        drop(closed);
        set_if_changed(&i.others, shown);
    }

    /// The writer closed the notice about `other`. It stays closed for this
    /// session while it would say the same thing.
    pub fn close_other(&self, other: &OtherComputer) {
        self.inner
            .closed_others
            .borrow_mut()
            .insert((other.device.clone(), other.liveness));
        self.publish_others();
    }

    // ── The writer's answers about another version ───────────────────────────

    /// "Leave it": the copy stays where it is and is not announced again, on
    /// this computer, unless its content changes.
    pub fn leave_sibling(&self, sibling: &Sibling) {
        if let Some(dir) = &self.env().state_dir {
            local_state::update_in(dir, |c| c.leave(&sibling.path, &sibling.digest));
        }
        self.forget_sibling(sibling);
    }

    fn forget_sibling(&self, sibling: &Sibling) {
        let mut list = self.inner.siblings.get();
        list.retain(|n| n.sibling.path != sibling.path);
        set_if_changed(&self.inner.siblings, list);
    }

    /// A copy of the other version in `set_aside_dir`, to open in a window of
    /// its own beside this project. The version itself stays where it is and
    /// nothing is decided. Asked twice about the same content, it answers with
    /// the copy it already made.
    pub fn sibling_to_open(
        &self,
        sibling: &Sibling,
        set_aside_dir: &Path,
    ) -> Result<PathBuf, SiblingError> {
        if let Some(kept) = self
            .inner
            .opened_copies
            .borrow()
            .get(&sibling.digest)
            .filter(|p| p.is_file())
        {
            return Ok(kept.clone());
        }
        let kept = self.set_sibling_aside(sibling, set_aside_dir)?;
        self.inner
            .opened_copies
            .borrow_mut()
            .insert(sibling.digest.clone(), kept.clone());
        Ok(kept)
    }

    /// "Move it to my backups": the other version is copied, byte for byte,
    /// into `set_aside_dir`, where the Backups list shows it under this project,
    /// and only then removed from beside the project.
    ///
    /// Nothing is removed that was not copied. The copy is read back and must
    /// hold the version's content (a copy made earlier to be opened may have
    /// been written into since, and is not trusted). The version is then taken
    /// out of the sync service's way under a name of ours, read there, and
    /// deleted only if it is still that content; a file the service wrote again
    /// in between is put back under its name and the answer is an error, with
    /// the notice left up.
    pub fn move_sibling_to_backups(
        &self,
        sibling: &Sibling,
        set_aside_dir: &Path,
    ) -> Result<PathBuf, SiblingError> {
        let digest_of = |path: &Path| {
            skrib_format::disk_state::probe(path)
                .ok()
                .and_then(|s| s.digest().map(str::to_string))
        };
        let opened = self
            .inner
            .opened_copies
            .borrow()
            .get(&sibling.digest)
            .filter(|p| digest_of(p).as_deref() == Some(sibling.digest.as_str()))
            .cloned();
        let kept = match opened {
            Some(kept) => kept,
            None => self.set_sibling_aside(sibling, set_aside_dir)?,
        };
        if digest_of(&kept).as_deref() != Some(sibling.digest.as_str()) {
            return Err(SiblingError::CopyDiffers(kept.display().to_string()));
        }

        let dir = sibling
            .path
            .parent()
            .ok_or_else(|| SiblingError::Failed(sibling.path.display().to_string()))?;
        // Out of the sync service's way under a name of its own, beside it. Not
        // a temporary name: should the file turn out to be another version, and
        // its place be taken meanwhile, it stays under this one, and nothing
        // that sweeps temporary files may ever take it for one.
        let parked = take_name_beside(&sibling.path, dir).ok_or(SiblingError::NoFreeName)?;
        if let Err(e) = std::fs::rename(&sibling.path, &parked) {
            give_name_back(&parked);
            return Err(SiblingError::Failed(format!(
                "{}: {e}",
                sibling.path.display()
            )));
        }
        if digest_of(&parked).as_deref() == Some(sibling.digest.as_str()) {
            std::fs::remove_file(&parked)
                .map_err(|e| SiblingError::Failed(format!("{}: {e}", parked.display())))?;
        } else {
            // Another version arrived under that name: back it goes, unless yet
            // another has taken the place, in which case it stays beside it
            // under the name it was given, for the writer to find.
            let left_at =
                if !sibling.path.exists() && std::fs::rename(&parked, &sibling.path).is_ok() {
                    sibling.path.clone()
                } else {
                    parked
                };
            return Err(SiblingError::ChangedWhileMoving(
                left_at.display().to_string(),
            ));
        }
        self.forget_sibling(sibling);
        Ok(kept)
    }

    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn parked_name_for_tests(sibling: &Path) -> Option<PathBuf> {
        take_name_beside(sibling, sibling.parent()?)
    }

    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn give_name_back_for_tests(taken: &Path) {
        give_name_back(taken);
    }

    fn set_sibling_aside(
        &self,
        sibling: &Sibling,
        set_aside_dir: &Path,
    ) -> Result<PathBuf, SiblingError> {
        let kept = disk_baseline::set_aside(&sibling.path, set_aside_dir, &sibling.digest)
            .map_err(|e| SiblingError::Failed(format!("{e:#}")))?;
        // It is a version of *the project*: filed under it, not under its own
        // decorated name, so the Backups list of the project shows it.
        if let Some(subject) = self.inner.subject.borrow().as_ref() {
            disk_baseline::write_origin(&kept, &subject.path)
                .map_err(|e| SiblingError::Failed(e.to_string()))?;
        }
        Ok(kept)
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // The last handle on a session that was never told to leave: its
        // presence must not outlive it.
        self.epoch.fetch_add(1, Ordering::SeqCst);
        let mut gone: Vec<Announcement> = self.retire.borrow_mut().drain(..).collect();
        if let Some(a) = self.announced.borrow_mut().take() {
            gone.push(a.file);
        }
        if gone.is_empty() {
            return;
        }
        let mut set = process_set();
        for file in gone {
            file.remove();
            set.remove(&file);
        }
    }
}

fn set_if_changed<T: Clone + PartialEq + 'static>(signal: &Signal<T>, value: T) {
    if signal.get() != value {
        signal.set(value);
    }
}

#[cfg(all(test, not(feature = "mocks")))]
#[path = "sync_watch_vm_tests.rs"]
mod tests;

/// Take a name in `dir` for `file` while it is being moved: `Novel (conflicted
/// copy).skrib` gives `Novel (conflicted copy) (being moved).skrib`, numbered
/// if that is taken.
///
/// **Taken**, not found free: an empty file is created under it, exclusively,
/// and the move then replaces that file of ours. A name merely seen to be free
/// could be given to another file before the move, and a move replaces what it
/// finds: a version arriving from another computer under that very name would
/// be gone. A name that cannot be created, for whatever reason, counts as
/// taken.
///
/// A run that stops between taking the name and the move leaves that empty
/// file behind. It is left there: nothing tells it from a file another
/// computer put under the name, or from the name of a file still in the
/// cloud, and removing either would lose a version.
fn take_name_beside(file: &Path, dir: &Path) -> Option<PathBuf> {
    let stem = file.file_stem()?.to_string_lossy().into_owned();
    let ext = file
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (1..1000)
        .map(|n| {
            let mark = if n == 1 {
                " (being moved)".to_string()
            } else {
                format!(" (being moved {n})")
            };
            dir.join(format!("{stem}{mark}{ext}"))
        })
        .find(|candidate| {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(candidate)
                .is_ok()
        })
}

/// Give back a name [`take_name_beside`] took and the move did not use: the
/// empty file is removed, and only while it is still that.
fn give_name_back(taken: &Path) {
    if std::fs::symlink_metadata(taken).is_ok_and(|md| md.is_file() && md.len() == 0) {
        let _ = std::fs::remove_file(taken);
    }
}
