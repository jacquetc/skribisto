// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The clock and the threads of [`SyncWatchViewModel`](crate::sync::SyncWatchViewModel).
//!
//! The view-model decides what is due and what an answer means; it never
//! touches the disk. This is the other half: a frame-tick effect, on the same
//! `wake_at` idiom as the autosave timers, asks what is due, runs each job off
//! the UI thread, and hands the answer back.
//!
//! One thing here needs the window, and so an `EventContext` a timer does not
//! have: reopening a project that changed on disk while nothing was unsaved
//! (`sync.catch_up_when_clean`). The look therefore comes back through
//! `spawn_local_with`, whose completion runs against this window's tree.
//!
//! Every window on a Work installs this; the view-model hands a job to one of
//! them at a time.

use std::rc::Rc;
use std::time::{Duration, Instant};

use teksilo::prelude::*;

use crate::app::reopen_from_disk::ReopenFromDisk;
use crate::app_ids::AppIds;
use crate::editors::EditorsViewModel;
use crate::save::SaveStateViewModel;
use crate::sync::{ProbeNews, SyncPrefs, SyncWatchViewModel};

/// How long after the window is built the first look at the folder is asked
/// for: once the project has had the time to be there.
const FIRST_LOOK_AFTER: Duration = Duration::from_secs(2);

pub(in crate::app) struct SyncWatchDeps {
    pub watch: SyncWatchViewModel,
    pub save_state: SaveStateViewModel,
    pub editors: EditorsViewModel,
    pub ids: AppIds,
    /// `editor.autosave`.
    pub autosave: Signal<bool>,
    /// `sync.announce_presence`.
    pub announce: Signal<bool>,
    /// `sync.device_label`.
    pub label: Signal<String>,
    /// `sync.catch_up_when_clean`.
    pub catch_up: Signal<bool>,
    pub reopen: ReopenFromDisk,
}

pub(in crate::app) fn install(ctx: &mut BuildContext, deps: &SyncWatchDeps) {
    let rt = ctx.app_state::<AsyncRuntimeHandle>().cloned();
    let window = ctx.window().map(|w| w.id());
    let wake = ctx.wake_at_handle();
    let tick = ctx.frame_tick();
    crate::shared::wake::request(&wake, Instant::now() + FIRST_LOOK_AFTER);

    {
        let watch = deps.watch.clone();
        let save_state = deps.save_state.clone();
        let editors = deps.editors.clone();
        let autosave = deps.autosave.clone();
        let announce = deps.announce.clone();
        let label = deps.label.clone();
        let catch_up = deps.catch_up.clone();
        let reopen = deps.reopen.clone();
        ctx.effect(&tick, move |_| {
            let now = Instant::now();
            let prefs = SyncPrefs {
                announce: announce.get(),
                label: label.get(),
            };
            let due = watch.due(now, &prefs);
            if let Some(next) = due.next {
                crate::shared::wake::request(&wake, next);
            }

            if let Some(job) = due.listing {
                let watch = watch.clone();
                match &rt {
                    Some(rt) => rt
                        .spawn_local(async move {
                            let asked = job.clone();
                            if let Ok(listing) = spawn_blocking(move || job.run()).await {
                                watch.absorb_listing(&asked, listing, Instant::now());
                            }
                        })
                        .detach(),
                    // No executor (a headless tree): the pass is a few small
                    // reads, done in place.
                    None => {
                        let listing = job.run();
                        watch.absorb_listing(&job, listing, now);
                    }
                }
            }

            if let Some(job) = due.probe {
                let after = Rc::new(AfterLook {
                    watch: watch.clone(),
                    save_state: save_state.clone(),
                    editors: editors.clone(),
                    autosave: autosave.clone(),
                    catch_up: catch_up.clone(),
                    reopen: reopen.clone(),
                });
                match (&rt, window) {
                    (Some(rt), Some(window)) => rt
                        .spawn_local_with(
                            window,
                            {
                                let job = job.clone();
                                async move { spawn_blocking(move || job.run()).await.ok() }
                            },
                            move |looked, c| {
                                if let Some(looked) = looked {
                                    let news =
                                        after.watch.absorb_probe(&job, looked, Instant::now());
                                    after.act(news, Some(c));
                                }
                            },
                        )
                        .detach(),
                    _ => {
                        let looked = job.run();
                        let news = watch.absorb_probe(&job, looked, now);
                        after.act(news, None);
                    }
                }
            }
        });
    }

    // The name the writer gave this computer goes into the seal of every
    // folder save: now, and whenever it is changed.
    crate::sync::device::announce_identity(&deps.label.get());
    ctx.effect(&deps.label, |label: &String| {
        crate::sync::device::announce_identity(label)
    });

    // What each save wrote is remembered, so that a sync copy holding exactly
    // that is known for this computer's own version.
    {
        let watch = deps.watch.clone();
        ctx.effect(&deps.save_state.saved_seq(), move |_| watch.note_saved());
    }

    // Closing the project stops announcing it, at once.
    {
        let watch = deps.watch.clone();
        super::guards::on_own_close(ctx, &deps.ids, move |_| watch.leave());
    }
}

/// What a look's news leads to.
struct AfterLook {
    watch: SyncWatchViewModel,
    save_state: SaveStateViewModel,
    editors: EditorsViewModel,
    autosave: Signal<bool>,
    catch_up: Signal<bool>,
    reopen: ReopenFromDisk,
}

impl AfterLook {
    fn act(&self, news: ProbeNews, c: Option<&mut EventContext>) {
        match news {
            ProbeNews::Nothing | ProbeNews::Held(_) => {}
            ProbeNews::ChangedWhileClean(held) => {
                let caught_up = match c {
                    Some(c) if self.catch_up.get() => self.reopen.catch_up(c, &held),
                    _ => false,
                };
                if !caught_up {
                    // Asked, like any other change: the banner comes up before
                    // the writer types into the old version. (A catch-up that
                    // started has stopped saving itself.)
                    self.save_state.hold_from_look(held);
                }
            }
            ProbeNews::Released => {
                // What was waiting to be saved while saving was stopped is
                // saved now, where the writer left saving to the application.
                if self.autosave.get() && self.save_state.is_unsaved() {
                    let _ = self.editors.request_save();
                }
            }
        }
    }
}
