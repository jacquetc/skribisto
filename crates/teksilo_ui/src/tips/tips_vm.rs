// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `TipsViewModel`: the one tip the application is showing, shared by every
//! window that shows it.
//!
//! ## One per process
//!
//! "One tip per launch" is a promise about the process, so the state is a
//! process global, reached through [`view_model`], the same shape and for the
//! same reason as `crate::updates::update_vm`. Every project window's status
//! bar binds the same signals. Hiding the tip in one window hides it in all of
//! them, and closing the window it first appeared in does not lose it.
//!
//! ## What a window gives it, and why
//!
//! Two things the view-model needs exist only where there is a window:
//!
//! - **The chords.** A shortcut registry is reachable from a `BuildContext` and
//!   nowhere else, so the view reads the few bindings the catalogue asks for
//!   and hands them over ([`TipsViewModel::attach`]) every time it is built.
//! - **The settings store,** for the handful of facts some tips depend on.
//!
//! From those it resolves the sentence itself, here, in one place: the same
//! string is what the bar shows, what the tooltip repeats and what a screen
//! reader is told. A view that resolved its own copy could disagree with the
//! announcement.
//!
//! The resolved sentence is refreshed on every `attach`, which is every build
//! of the view. A language switch and a rebound key both rebuild the shell, so
//! neither leaves a stale sentence behind.
//!
//! ## Said once
//!
//! A tip is announced to a screen reader when it appears, by whichever caller
//! made it appear: the window whose clock found the startup tip due, or the
//! window whose button or command asked for another. Never by the views as
//! they render it, or two open windows would say it twice and every rebuild
//! would say it again.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use teksilo::prelude::*;
use teksilo::settings::SettingsStore;

use super::catalogue::{self, FollowUp, Keys, TipFacts, TipSpec};
use super::clock::{Tick, TipClock};
use super::rotation;
use crate::models::tips_file::TipsService;

/// The tip on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShownTip {
    /// The catalogue key.
    pub key: &'static str,
    /// Goes up by one each time a tip appears, including the same tip again.
    /// What tells "another tip" from "the same state, read twice".
    pub seq: u64,
}

struct Inner {
    current: Signal<Option<ShownTip>>,
    /// Whether a tip is showing. Its own signal, written only when the answer
    /// changes, so a view can rebuild on appear and disappear without
    /// rebuilding (and dropping the keyboard focus) on "next tip".
    visible: Signal<bool>,
    /// The sentence of the tip on screen, in the interface language. Empty
    /// when none is.
    text: Signal<String>,
    /// Whether the tip on screen has somewhere to lead.
    has_follow_up: Signal<bool>,
    keys: RefCell<Keys>,
    settings: RefCell<Option<SettingsStore>>,
    clock: RefCell<Option<TipClock>>,
    /// When the startup tip is to appear, while it is still waiting to.
    due: Cell<Option<Instant>>,
    /// Guards the once-per-process startup tip.
    kicked: Cell<bool>,
    /// What may be holding the tip paused: one flag per mounted view.
    holds: RefCell<Vec<Weak<Cell<bool>>>>,
    store: TipsService,
    seq: Cell<u64>,
    dwell: Cell<Duration>,
    startup_delay: Cell<Duration>,
}

/// Handle on the tip state. Cloneable; every clone shares one state.
#[derive(Clone)]
pub struct TipsViewModel {
    inner: Rc<Inner>,
}

impl std::fmt::Debug for TipsViewModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TipsViewModel").finish()
    }
}

/// A view's say in whether the tip is paused.
///
/// The view owns it and sets it; the view-model only holds a weak reference. A
/// view that is dropped, with its window or by a rebuild of the shell, stops
/// counting without having to say so, which is the whole reason this is not a
/// counter. See `super::clock`.
#[derive(Debug, Clone)]
pub struct Hold {
    flag: Rc<Cell<bool>>,
}

impl Hold {
    /// Say whether this view is holding the tip.
    pub fn set(&self, held: bool) {
        self.flag.set(held);
    }
}

thread_local! {
    static VIEW_MODEL: RefCell<Option<TipsViewModel>> = const { RefCell::new(None) };
}

/// The process's tip state, created on first use.
pub fn view_model() -> TipsViewModel {
    VIEW_MODEL.with(|slot| {
        if let Some(vm) = slot.borrow().as_ref() {
            return vm.clone();
        }
        let vm = TipsViewModel::new(open_store());
        *slot.borrow_mut() = Some(vm.clone());
        vm
    })
}

/// `tips.toml` under this edition's config directory, or an in-memory stand-in
/// when there is no usable one.
///
/// Under `cfg(test)` it is **always** in-memory: a unit test must neither read
/// which tips the developer has seen nor record that a test "showed" one.
#[cfg(test)]
fn open_store() -> TipsService {
    TipsService::in_memory_default()
}

#[cfg(not(test))]
fn open_store() -> TipsService {
    match crate::identity::app_paths() {
        Some(paths) => TipsService::open(&paths).unwrap_or_else(|e| {
            eprintln!(
                "skribisto: could not open tips.toml ({e}); not remembering which tips were shown"
            );
            TipsService::in_memory_default()
        }),
        None => TipsService::in_memory_default(),
    }
}

impl TipsViewModel {
    pub fn new(store: TipsService) -> Self {
        Self {
            inner: Rc::new(Inner {
                current: Signal::new(None),
                visible: Signal::new(false),
                text: Signal::new(String::new()),
                has_follow_up: Signal::new(false),
                keys: RefCell::new(Keys::default()),
                settings: RefCell::new(None),
                clock: RefCell::new(None),
                due: Cell::new(None),
                kicked: Cell::new(false),
                holds: RefCell::new(Vec::new()),
                store,
                seq: Cell::new(0),
                dwell: Cell::new(super::TIP_DWELL),
                startup_delay: Cell::new(super::STARTUP_DELAY),
            }),
        }
    }

    /// The same, with the two durations supplied. Tests only: nothing in the
    /// application shows a tip for any time but [`super::TIP_DWELL`].
    #[cfg(test)]
    pub(crate) fn with_timing(
        store: TipsService,
        dwell: Duration,
        startup_delay: Duration,
    ) -> Self {
        let vm = Self::new(store);
        vm.inner.dwell.set(dwell);
        vm.inner.startup_delay.set(startup_delay);
        vm
    }

    // ── What a view binds ───────────────────────────────────────────────────

    /// The tip on screen, if any.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn current(&self) -> Signal<Option<ShownTip>> {
        self.inner.current.clone()
    }

    /// Whether a tip is on screen. Changes only when that answer does.
    pub fn visible(&self) -> Signal<bool> {
        self.inner.visible.clone()
    }

    /// The sentence on screen. Empty when no tip is.
    pub fn text(&self) -> Signal<String> {
        self.inner.text.clone()
    }

    /// Whether the tip on screen has a "Show me".
    pub fn has_follow_up(&self) -> Signal<bool> {
        self.inner.has_follow_up.clone()
    }

    /// Where the tip on screen leads, if anywhere.
    pub fn follow_up(&self) -> Option<FollowUp> {
        self.current_spec().and_then(|t| t.follow_up)
    }

    // ── What a view provides ────────────────────────────────────────────────

    /// Take this window's chords and settings, and re-resolve the sentence on
    /// screen with them. Called on every build of a view.
    pub fn attach(&self, keys: Keys, settings: SettingsStore) {
        *self.inner.keys.borrow_mut() = keys;
        *self.inner.settings.borrow_mut() = Some(settings);
        self.refresh_text();
    }

    /// A new say in whether the tip is paused, for one view.
    pub fn hold(&self) -> Hold {
        let flag = Rc::new(Cell::new(false));
        let mut holds = self.inner.holds.borrow_mut();
        holds.retain(|h| h.strong_count() > 0);
        holds.push(Rc::downgrade(&flag));
        Hold { flag }
    }

    // ── Showing and hiding ──────────────────────────────────────────────────

    /// Schedule the startup tip, the first time this is called in the process.
    ///
    /// Called when a normal project has finished loading, or a new one has
    /// been created: never from the Launcher, which has no status bar, and
    /// never for a backup file. Later calls, from a second window or a second
    /// project, do nothing: the answer for this launch was given by the first,
    /// whichever way it went. A launch with tips turned off therefore shows
    /// none even if they are turned on a minute later; the setting says "at
    /// startup".
    ///
    /// The setting is read from the store a view lent ([`Self::attach`]). A
    /// window builds its status bar before any project event reaches it, so
    /// the store is there; were it not, nothing could draw the tip either, and
    /// the call is left for a later window to make.
    pub fn start_if_due(&self, now: Instant) {
        let enabled = match self.inner.settings.borrow().as_ref() {
            Some(store) => store
                .signal(crate::SHOW_TIPS_KEY, crate::SHOW_TIPS_DEFAULT)
                .get(),
            None => return,
        };
        if self.inner.kicked.replace(true) || !enabled {
            return;
        }
        self.inner
            .due
            .set(Some(now + self.inner.startup_delay.get()));
    }

    /// Look at the clock. Shows the startup tip once it is due, takes the tip
    /// away once its time is up, and answers with the instant to look again at,
    /// if there is one.
    ///
    /// `speak` is how a tip that appears here is announced; see the module
    /// docs for why the caller supplies it.
    pub fn poll(&self, now: Instant, speak: impl FnOnce(String)) -> Option<Instant> {
        if let Some(due) = self.inner.due.get() {
            if now < due {
                return Some(due);
            }
            self.inner.due.set(None);
            self.show_another(now, speak);
        }
        let paused = self.is_held();
        let tick = self
            .inner
            .clock
            .borrow_mut()
            .as_mut()
            .map(|clock| clock.advance(now, paused));
        match tick {
            Some(Tick::Sleep(at)) => Some(at),
            Some(Tick::Expired) => {
                self.hide();
                None
            }
            Some(Tick::Paused) | None => None,
        }
    }

    /// Show another tip now and give it its full time. What "next tip" and
    /// Help ▸ Show a tip both do; it does not consult the startup setting,
    /// because the writer has just asked.
    pub fn show_another(&self, now: Instant, speak: impl FnOnce(String)) {
        // A startup tip still waiting is overtaken: the writer has asked for
        // one, and a second arriving seconds later would be the ticker this
        // feature is not.
        self.inner.due.set(None);
        let facts = self.facts();
        let keys = self.inner.keys.borrow().clone();
        let tips = catalogue::builtin_tips();
        let order: Vec<&'static str> = tips.iter().map(|t| t.key).collect();
        let eligible = |key: &str| {
            tips.iter()
                .find(|t| t.key == key)
                .is_some_and(|t| (t.shown_when)(&facts) && (t.text)(&keys).is_some())
        };
        let showing = self.inner.current.get().map(|s| s.key);
        let Some(key) = rotation::pick(&order, eligible, &self.inner.store.seen(), showing) else {
            self.hide();
            return;
        };
        self.inner.store.mark_seen(key);
        let seq = self.inner.seq.get() + 1;
        self.inner.seq.set(seq);
        self.inner.current.set(Some(ShownTip { key, seq }));
        *self.inner.clock.borrow_mut() = Some(TipClock::start(now, self.inner.dwell.get()));
        self.refresh_text();
        if !self.inner.visible.get() {
            self.inner.visible.set(true);
        }
        let text = self.inner.text.get();
        if !text.is_empty() {
            speak(tr!(tips_announcement(tip = text)).resolve_now());
        }
    }

    /// Take the tip away, and forget a startup tip that had not appeared yet.
    pub fn hide(&self) {
        self.inner.due.set(None);
        *self.inner.clock.borrow_mut() = None;
        if self.inner.current.get().is_some() {
            self.inner.current.set(None);
        }
        if self.inner.visible.get() {
            self.inner.visible.set(false);
        }
        self.refresh_text();
    }

    // ── Internals ───────────────────────────────────────────────────────────

    fn current_spec(&self) -> Option<TipSpec> {
        self.inner
            .current
            .get()
            .and_then(|shown| catalogue::tip(shown.key))
    }

    /// Whether any live view is holding the tip.
    fn is_held(&self) -> bool {
        self.inner
            .holds
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .any(|flag| flag.get())
    }

    /// Resolve the sentence on screen again, from the chords and the language
    /// in force now.
    fn refresh_text(&self) {
        let spec = self.current_spec();
        let text = spec
            .and_then(|t| (t.text)(&self.inner.keys.borrow()))
            .map(|s| s.resolve_now())
            .unwrap_or_default();
        if self.inner.text.get() != text {
            self.inner.text.set(text);
        }
        let leads = spec.is_some_and(|t| t.follow_up.is_some());
        if self.inner.has_follow_up.get() != leads {
            self.inner.has_follow_up.set(leads);
        }
    }

    /// The facts some tips depend on, read from the settings store a view
    /// provided. With no store yet (no view has been built), every default
    /// holds, which are the defaults of a fresh install.
    fn facts(&self) -> TipFacts {
        let french = crate::shared::ui_locale::current_tag()
            .is_some_and(|tag| tag.to_ascii_lowercase().starts_with("fr"));
        let settings = self.inner.settings.borrow();
        let Some(store) = settings.as_ref() else {
            return TipFacts {
                french,
                ..TipFacts::default()
            };
        };
        TipFacts {
            autosave: store.signal(crate::AUTOSAVE_KEY, false).get(),
            user_name_set: !store
                .signal(crate::USER_NAME_KEY, String::new())
                .get()
                .trim()
                .is_empty(),
            suggest_names: store
                .signal(crate::SUGGEST_NAMES_KEY, crate::SUGGEST_NAMES_DEFAULT)
                .get(),
            french,
            french_spacing: store
                .signal(crate::PUNCT_SPACING_KEY, crate::PUNCT_SPACING_DEFAULT)
                .get(),
        }
    }
}
