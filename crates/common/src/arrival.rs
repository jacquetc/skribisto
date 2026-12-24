// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! How much text arrived by each route, per open project.
//!
//! ## What this counts, and what it does not
//!
//! Characters, by the channel they came down: typed, pasted, dictated, imported,
//! inserted by the application, or handed over several words at once by the
//! system's input method. That is a fact about **input**, and it is the
//! only kind of fact this holds.
//!
//! It is emphatically **not** a measure of authorship. A writer who drafts in
//! another application and pastes chapters in has pasted; a writer who dictates
//! has dictated; a writer who types has typed. None of those says anything about
//! who wrote the words, and any reader of these numbers who concludes otherwise
//! has gone beyond what is here. Nothing in this module weighs one route against
//! another, orders them, or has a threshold in it.
//!
//! ## Why the counts live here rather than in the editor
//!
//! An editor is per **window**, and a project can have several open on it. The
//! count that means anything is the project's, so it is kept where the project
//! is — beside the plan store and the lifecycle hook, keyed the same way, and
//! evicted the same way when the project closes.
//!
//! `Send + Sync`, because the save that reads it runs on a worker thread while
//! the editor that writes it runs on the UI thread.
//!
//! ## Two buckets, because two consumers ask different questions
//!
//! [`Arrivals::take`](crate::arrival::Arrivals::take) empties what it returns. A
//! record writing an entry per save wants *what arrived since the last entry* —
//! leaving the totals would mean every save reporting the whole session again,
//! and the same characters counted once per save for the rest of the day.
//!
//! [`Arrivals::session_total`](crate::arrival::Arrivals::session_total) does not
//! empty, and is cleared only when the project closes. A readout on screen wants
//! *what this session has come to*, and one reading the other bucket would show
//! the gap since the last autosave and call it a session.
//!
//! One counter cannot be both, and neither is derivable from the other in the
//! direction that matters.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::open_work::OpenWork;

/// Which route text came down. The application's own vocabulary, mapped from
/// the toolkit's at the point where it is reported.
///
/// Deliberately the same shape as `teksilo`'s `EditSource` but a separate type:
/// the toolkit names input channels, and this names what the *manuscript* cares
/// about — which is why [`Self::Imported`] exists here and has no toolkit
/// equivalent. An import never passes through an editor at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Arrival {
    /// Typed, one key at a time — including a correction the writer made by
    /// hand, and including an autocorrect they undid to put their own
    /// characters back.
    Typed,
    /// Pasted or dropped in from somewhere else.
    Pasted,
    /// Arrived through an accessibility channel: dictation, a braille display.
    ///
    /// **Never folded into [`Self::Typed`].** For some writers this is how
    /// writing happens, and a count that erased the distinction would be
    /// reporting them as something they are not.
    Dictated,
    /// Came in through a document import.
    Imported,
    /// Inserted by the application: a template, an expansion, a typographic
    /// substitution, a spelling suggestion the writer accepted from a menu.
    Programmatic,
    /// Handed over by the system's input method **several words at once**: its
    /// own clipboard, a sentence it suggested, a shortcut it expanded, some
    /// dictation. Which of these it was, the application is not told.
    ///
    /// Neither [`Self::Typed`], which would be untrue, nor any one of the
    /// causes above, which would be a guess: it states the one fact seen. A
    /// single word from an input method is typed, as is the settled result of a
    /// composition in a script that does not separate its words.
    ///
    /// The toolkit does not yet say how much an input method handed over at once,
    /// so nothing is recorded here for now; a zero means not measured.
    Phrases,
}

impl Arrival {
    /// Every route, for a consumer that wants a complete breakdown.
    pub const ALL: [Arrival; 6] = [
        Arrival::Typed,
        Arrival::Pasted,
        Arrival::Dictated,
        Arrival::Imported,
        Arrival::Programmatic,
        Arrival::Phrases,
    ];
}

/// Characters by route, for one project.
///
/// A plain map rather than a struct with a field each, so a route added later
/// does not change this type's shape for every consumer.
pub type Counts = HashMap<Arrival, u64>;

/// What one project has seen: what is waiting to be recorded, and what the whole
/// session has seen.
///
/// **Two buckets, because two consumers ask different questions.** A record
/// writing an entry per save wants *what arrived since the last entry*, and must
/// empty what it takes or the same characters land in every entry for the rest of
/// the day. A readout on screen wants *what this working session has come to*,
/// and would show almost nothing if it could only see the gap since the last
/// autosave. One counter cannot be both, and deriving either from the other is
/// not possible in the direction that matters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Project {
    /// Emptied by [`Arrivals::take`].
    pending: Counts,
    /// Emptied only when the project closes.
    session: Counts,
}

/// One tally per open project, keyed by [`OpenWork`] rather than
/// `Work.unique_id`: two copies of one project open side by side are two
/// sessions, and must not count into one tally.
///
/// Cheap to clone; every clone shares one map.
#[derive(Clone, Default)]
pub struct Arrivals {
    inner: Arc<RwLock<HashMap<OpenWork, Project>>>,
}

impl std::fmt::Debug for Arrivals {
    /// The count of projects, never the tallies. A `Debug` that printed them
    /// would put a writer's working habits in a log line.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Arrivals")
            .field("projects", &self.read().len())
            .finish_non_exhaustive()
    }
}

impl Arrivals {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, HashMap<OpenWork, Project>> {
        // Poison-safe, like every other lock in this crate: a panic somewhere
        // unrelated must not make a manuscript unsaveable.
        self.inner.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, HashMap<OpenWork, Project>> {
        self.inner.write().unwrap_or_else(|e| e.into_inner())
    }

    /// Add `chars` of `arrival` to this project's tally.
    ///
    /// Zero is refused, as it is at every other layer: no characters arriving
    /// is not an event.
    pub fn record(&self, work: OpenWork, arrival: Arrival, chars: u64) {
        if chars == 0 {
            return;
        }
        // ⚠ **One lock, held across the read and the add.** An earlier cut read
        // the old value through `peek` and wrote the sum back, which took the
        // read lock and the write lock separately: correct only because Rust
        // evaluates an assignment's right side first, and *not* atomic — two
        // threads recording at once would each read the same old value and one
        // would overwrite the other's characters. `entry` gives the slot itself,
        // so there is nothing between the read and the add.
        let mut projects = self.write();
        let project = projects.entry(work).or_default();
        for bucket in [&mut project.pending, &mut project.session] {
            let slot = bucket.entry(arrival).or_insert(0);
            *slot = slot.saturating_add(chars);
        }
    }

    /// This project's count for one route, without disturbing it. For tests and
    /// for a readout that must not consume.
    pub fn peek(&self, work: OpenWork, arrival: Arrival) -> u64 {
        self.read()
            .get(&work)
            .and_then(|p| p.pending.get(&arrival))
            .copied()
            .unwrap_or(0)
    }

    /// This project's whole tally, without disturbing it.
    pub fn snapshot(&self, work: OpenWork) -> Counts {
        self.read()
            .get(&work)
            .map(|p| p.pending.clone())
            .unwrap_or_default()
    }

    /// Everything this project has seen **since it opened**, whatever has been
    /// taken in between.
    ///
    /// What a readout on screen wants. [`Self::take`] empties the other bucket
    /// on every save, so a surface reading that would show the gap since the
    /// last autosave and call it a session.
    pub fn session_total(&self, work: OpenWork) -> Counts {
        self.read()
            .get(&work)
            .map(|p| p.session.clone())
            .unwrap_or_default()
    }

    /// This project's tally, **emptied**.
    ///
    /// The read a save makes. Returning and clearing in one locked step is what
    /// stops a character typed between the two from being counted twice or lost
    /// — a snapshot-then-clear pair has a window in it, and the window is
    /// exactly one keystroke wide.
    pub fn take(&self, work: OpenWork) -> Counts {
        let mut projects = self.write();
        let Some(project) = projects.get_mut(&work) else {
            return Counts::default();
        };
        // Only the pending half. Removing the whole entry — which this used to
        // do — would take the session total with it, and every save would reset
        // the figure a reader is watching grow.
        std::mem::take(&mut project.pending)
    }

    /// Forget a project entirely — what a close does.
    pub fn forget(&self, work: OpenWork) {
        self.write().remove(&work);
    }

    /// How many projects currently have a tally.
    pub fn len(&self) -> usize {
        self.read().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The application's own tally, for everything that has no other place to keep
/// one.
///
/// A process-wide singleton because the two ends are far apart and neither owns
/// the other: the editor that reports lives in a window, the save that reads
/// runs on a worker thread, and the project they are both about outlives both.
/// Threading a handle from one to the other would mean putting it in the DTOs —
/// the same argument `bundle_contributors` records for being a registry.
pub fn shared() -> Arrivals {
    static SHARED: std::sync::LazyLock<Arrivals> = std::sync::LazyLock::new(Arrivals::new);
    SHARED.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One key per number, stable within a test. Each test builds its own
    /// `Arrivals`, so tests sharing these keys cannot see each other.
    fn w(n: u64) -> OpenWork {
        static DB: std::sync::LazyLock<crate::database::db_context::DbContext> =
            std::sync::LazyLock::new(|| {
                crate::database::db_context::DbContext::new().expect("an in-memory store")
            });
        OpenWork::of(&DB, n)
    }

    #[test]
    fn counts_accumulate_per_route() {
        let a = Arrivals::new();
        a.record(w(1), Arrival::Typed, 100);
        a.record(w(1), Arrival::Typed, 40);
        a.record(w(1), Arrival::Pasted, 900);
        assert_eq!(a.peek(w(1), Arrival::Typed), 140);
        assert_eq!(a.peek(w(1), Arrival::Pasted), 900);
        assert_eq!(a.peek(w(1), Arrival::Dictated), 0);
    }

    /// **The count that means anything is the project's**, and two open at once
    /// must not pool into each other — the same bug `ProjectStore` exists to
    /// make unexpressible, one layer along.
    #[test]
    fn two_projects_never_see_each_others_typing() {
        let a = Arrivals::new();
        a.record(w(1), Arrival::Typed, 100);
        a.record(w(2), Arrival::Typed, 7);
        assert_eq!(a.peek(w(1), Arrival::Typed), 100);
        assert_eq!(a.peek(w(2), Arrival::Typed), 7);
        assert_eq!(a.len(), 2);
    }

    /// **`take` empties.** A consumer records what arrived since it last looked;
    /// leaving the totals would mean every save reporting the whole session
    /// again, and the same characters counted once per save for the rest of the
    /// day.
    #[test]
    fn taking_a_tally_empties_it() {
        let a = Arrivals::new();
        a.record(w(1), Arrival::Typed, 100);
        let first = a.take(w(1));
        assert_eq!(first.get(&Arrival::Typed), Some(&100));
        assert!(
            a.take(w(1)).is_empty(),
            "a second read must find nothing, or the same words are counted twice"
        );

        a.record(w(1), Arrival::Typed, 5);
        assert_eq!(a.take(w(1)).get(&Arrival::Typed), Some(&5));
    }

    /// …and `snapshot` does not, so a readout can show a figure without
    /// consuming the one the save is about to record.
    #[test]
    fn snapshot_leaves_the_tally_alone() {
        let a = Arrivals::new();
        a.record(w(1), Arrival::Typed, 100);
        assert_eq!(a.snapshot(w(1)).get(&Arrival::Typed), Some(&100));
        assert_eq!(a.snapshot(w(1)).get(&Arrival::Typed), Some(&100));
        assert_eq!(a.take(w(1)).get(&Arrival::Typed), Some(&100));
    }

    #[test]
    fn zero_characters_is_not_an_event() {
        let a = Arrivals::new();
        a.record(w(1), Arrival::Typed, 0);
        assert!(a.is_empty());
    }

    #[test]
    fn a_huge_tally_saturates_rather_than_wrapping() {
        let a = Arrivals::new();
        a.record(w(1), Arrival::Typed, u64::MAX);
        a.record(w(1), Arrival::Typed, 10);
        assert_eq!(a.peek(w(1), Arrival::Typed), u64::MAX);
    }

    #[test]
    fn closing_a_project_forgets_its_tally_and_no_others() {
        let a = Arrivals::new();
        a.record(w(1), Arrival::Typed, 1);
        a.record(w(2), Arrival::Typed, 2);
        a.forget(w(1));
        assert_eq!(a.peek(w(1), Arrival::Typed), 0);
        assert_eq!(a.peek(w(2), Arrival::Typed), 2);
    }

    /// Every clone shares one map — the whole reason this type exists is that
    /// the end that writes and the end that reads are in different places.
    #[test]
    fn every_clone_shares_one_tally() {
        let writer = Arrivals::new();
        let reader = writer.clone();
        writer.record(w(1), Arrival::Dictated, 42);
        assert_eq!(reader.peek(w(1), Arrival::Dictated), 42);
        assert!(!reader.take(w(1)).is_empty());
        assert_eq!(writer.peek(w(1), Arrival::Dictated), 0, "…and one clear");
    }

    /// A `Debug` that printed the tallies would put a writer's working habits
    /// into any log line that happened to format one.
    #[test]
    fn debug_shows_the_project_count_and_no_tallies() {
        let a = Arrivals::new();
        a.record(w(1), Arrival::Typed, 12345);
        let text = format!("{a:?}");
        assert!(text.contains('1'), "the project count is shown: {text}");
        assert!(!text.contains("12345"), "the tally is not: {text}");
    }

    /// **`take` must not take the session total with it.** It once removed the
    /// whole entry, which meant every save reset the figure a reader on screen
    /// was watching grow.
    #[test]
    fn taking_the_pending_half_leaves_the_session_total() {
        let a = Arrivals::new();
        a.record(w(1), Arrival::Typed, 100);
        assert_eq!(a.take(w(1)).get(&Arrival::Typed), Some(&100));
        assert!(a.take(w(1)).is_empty(), "the pending half really is empty");
        assert_eq!(
            a.session_total(w(1)).get(&Arrival::Typed),
            Some(&100),
            "…and the session still knows what it saw"
        );

        a.record(w(1), Arrival::Typed, 5);
        assert_eq!(a.take(w(1)).get(&Arrival::Typed), Some(&5));
        assert_eq!(
            a.session_total(w(1)).get(&Arrival::Typed),
            Some(&105),
            "the session total accumulates across every take"
        );
    }

    /// Closing the project is the only thing that empties the session total —
    /// which is what makes it a *session*.
    #[test]
    fn closing_the_project_empties_the_session_total() {
        let a = Arrivals::new();
        a.record(w(1), Arrival::Dictated, 42);
        assert_eq!(a.session_total(w(1)).get(&Arrival::Dictated), Some(&42));
        a.forget(w(1));
        assert!(a.session_total(w(1)).is_empty());
    }

    /// **Nothing is lost when two threads record at once.** The editor writes
    /// from the UI thread and an import's subscriber can write from another, so
    /// a read-then-write-back pair would drop characters under exactly the load
    /// that matters. Every one of these 8,000 must survive.
    #[test]
    fn concurrent_records_lose_nothing() {
        let a = Arrivals::new();
        std::thread::scope(|s| {
            for _ in 0..8 {
                let a = a.clone();
                s.spawn(move || {
                    for _ in 0..1000 {
                        a.record(w(1), Arrival::Typed, 1);
                    }
                });
            }
        });
        assert_eq!(a.peek(w(1), Arrival::Typed), 8000);
    }

    /// Phrases are a count of their own, in both buckets, and take nothing
    /// from what was typed.
    #[test]
    fn phrases_are_counted_apart_from_typing() {
        let a = Arrivals::new();
        a.record(w(1), Arrival::Typed, 10);
        a.record(w(1), Arrival::Phrases, 25);
        let taken = a.take(w(1));
        assert_eq!(
            taken,
            Counts::from([(Arrival::Typed, 10), (Arrival::Phrases, 25)])
        );
        assert_eq!(a.session_total(w(1)), taken);
        assert!(a.take(w(1)).is_empty());
    }

    #[test]
    fn every_route_is_in_all() {
        assert_eq!(Arrival::ALL.len(), 6);
        for route in Arrival::ALL {
            assert!(Arrival::ALL.iter().filter(|r| **r == route).count() == 1);
        }
    }
}
