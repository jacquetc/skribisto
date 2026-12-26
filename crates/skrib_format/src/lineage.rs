// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! **Lineage**: which states a project file went through, so that two copies of
//! one project can be told apart as "the same", "one is a later state of the
//! other" or "both changed since they were the same".
//!
//! A writer carries a copy of a project to another computer, works there, and
//! brings it back. Without a record inside the file, all a comparison has is two
//! dates, and a date says which copy was *written* last, never whether the other
//! one holds work the newer one lacks. This module is that record.
//!
//! ## Shape on disk
//!
//! ```text
//! lineage.ron            Record: head, ancestry, shared marks, snapshot list
//! lineage/<fp>.ron       one past state without its bytes (a snapshot)
//! lineage/<fp>.texts     the hashes of the texts that snapshot names, one a line
//! history/<blake3>.djot  the texts a snapshot names, shared with the history log
//! ```
//!
//! A **state** is named by its [`state_fingerprint`]: a digest of the project's
//! content, 128 bits, blind to the shape it is stored in and to where the file
//! sits. Two copies holding the same content name the same state on any
//! computer, **and on any build that names states by the same scheme**
//! ([`NAMING_SCHEME`]). The digest is taken in an encoding that leaves out
//! every field holding an empty value ([`crate::canon`]), so a build that adds
//! such a field names every existing state as before. A build that cannot keep
//! to that raises the scheme, and a record under another scheme than the
//! reader's is one it does not read: its names mean nothing to it, and the two
//! copies are then compared as copies with no record, never as changed.
//!
//! ## Rules that are not obvious
//!
//! 1. **Never a clock.** Which state is newer is decided by `generation`, one
//!    more than the state it came from. `at` is there to be shown, and a computer
//!    whose clock is wrong changes no decision.
//! 2. **Lineage never enters the content fingerprint.** It is `#[serde(skip)]` on
//!    [`WorkBundle`], as the history log is, and for the same reason: a record
//!    that moves at every save would make every save a new content.
//! 3. **A head that does not match the content is not an error.** A build that
//!    does not know these files carries them untouched while it changes the
//!    project beside them, any number of times. The content is then *a later
//!    state than the head* ([`Record::effective`]), the ancestry stays true, and the
//!    record says that states it does not name came in between ([`Forgotten`]).
//! 4. **A snapshot's texts are pinned.** A snapshot names each text by its hash
//!    and the text itself is a `history/` blob. The history's own thinning does
//!    not know the snapshot, so the texts are held here ([`Lineage::texts`]) and
//!    written back by every save beside the ones the log names.
//! 5. **Nothing here can refuse a save or an open.** A record that cannot be read
//!    is a comparison that knows less, never a project that will not open.
//! 6. **A field a count depends on raises [`VERSION`].** A build that reads the
//!    record and does not know a field of it drops that field at its next save. For
//!    one that is only shown, that is a loss. For one that says a figure may not be
//!    counted from (as [`Record::forgotten`] and [`Record::short_days`] do), it is a
//!    wrong figure said to be right, on every computer the file goes to next. Under a
//!    later version the older build carries the whole record untouched, and compares
//!    the file as one whose states it does not know.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::bundle::{
    AssetFile, BinderFile, BinderItemFile, BinderStatusFile, BinderTagFile, BundledBinder,
    BundledItem, CarriedFile, CommentFile, DictWordFile, FootnoteFile, NoteTemplateFile, PaceFile,
    ProgressSnapshotFile, ProjectManifest, ResourceFile, ShapeTag, TextReplacementRuleFile,
    TrashInfoFile, WorkBundle,
};
use crate::history::{HistoryLog, blob_relpath};

/// Bundle-root-relative path of the record.
pub const LINEAGE_FILE: &str = "lineage.ron";
/// Directory holding the snapshots, relative to the bundle root.
pub const LINEAGE_DIR: &str = "lineage";
/// The version of the record's own layout, and of a snapshot's. Raised by any
/// change an older build must not write over, a new field a count depends on
/// included (the module docs, rule 6).
pub const VERSION: u32 = 1;
/// How many past states the ancestry names. Past it the oldest is forgotten.
pub const ANCESTRY_CAP: usize = 1024;
/// How many states known to exist elsewhere are remembered. They are kept apart
/// from the ancestry, so the ancestry's cap never forgets one.
pub const SHARED_CAP: usize = 16;
/// How many snapshots a file keeps.
pub const SNAPSHOT_CAP: usize = 4;
/// Hex digits of a state's name: 128 bits.
pub const FP_LEN: usize = 32;
/// Which way of naming states the names in a record were made by: what
/// [`state_fingerprint`] hashes, and how. Raised whenever the same content
/// would be given another name. Pinned by a test over a fixed project.
pub const NAMING_SCHEME: u32 = 1;

/// Bundle-root-relative path of the snapshot of state `fp`.
pub fn snapshot_relpath(fp: &str) -> String {
    format!("{LINEAGE_DIR}/{fp}.ron")
}

/// Bundle-root-relative path of the list of texts the snapshot of state `fp`
/// names: their hashes, one a line. Beside the snapshot and not in the record,
/// which every save reads and writes: a novel's snapshot names thousands.
pub fn pins_relpath(fp: &str) -> String {
    format!("{LINEAGE_DIR}/{fp}.texts")
}

/// Whether `name` can be a state's name: [`FP_LEN`] lowercase hex digits. A
/// name read from a file becomes a path, so nothing else is accepted.
pub fn is_fp(name: &str) -> bool {
    name.len() == FP_LEN
        && name
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether `name` is a text's hash as the history names it: 64 lowercase hex
/// digits. Checked before it is made a path.
fn is_text_hash(name: &str) -> bool {
    name.len() == 64
        && name
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The name of the state `bundle` holds.
///
/// [`crate::content_fingerprint`]'s own reading of the bundle (the same fields
/// left out, the same ids restated by position), with these differences, cut
/// to 128 bits:
///
/// - the stored shape is left out: the same project as a single file and as a
///   folder is one state;
/// - so is the version of the format the file was written in: a build that
///   only stamps a later version has changed nothing;
/// - each text stands as its blake3, the way a [`Snapshot`] holds it. A state
///   is named at every write, and writing a novel's prose out a second time to
///   hash it was most of what naming it cost (measured on 300,000 words: 27 ms
///   of 28);
/// - it is hashed in [`crate::canon`]'s encoding, not as RON, so that a field
///   a later build adds and leaves empty changes no name ([`NAMING_SCHEME`]).
///
/// It is the same for a bundle about to be written and for that bundle read
/// back, which is what lets a write name the state it puts down without
/// reading it again.
///
/// A linked file is named by the path the file stores for it, which is
/// relative to the folder the project is in. A project saved under another
/// name in another folder therefore holds another state when it has linked
/// files, and that is what it is: its links, read where the first one sits,
/// point somewhere else.
pub fn state_fingerprint(bundle: &WorkBundle) -> String {
    name_of(bundle, false)
}

/// The name of the state `bundle` holds; `prose_named` when each text of its
/// items already stands as its blake3, as in a bundle made of a [`Snapshot`].
fn name_of(bundle: &WorkBundle, prose_named: bool) -> String {
    let mut fp = content_digest(bundle, prose_named, |_| {})
        .to_hex()
        .to_string();
    fp.truncate(FP_LEN);
    fp
}

/// What a state is named by, before it is cut to [`FP_LEN`], of `bundle` as
/// `also` leaves it. [`crate::manuscript`] takes out what is no part of the
/// manuscript.
pub(crate) fn content_digest(
    bundle: &WorkBundle,
    prose_named: bool,
    also: impl FnOnce(&mut WorkBundle),
) -> blake3::Hash {
    let content = crate::fingerprint::content_of(bundle, |b| {
        also(b);
        b.manifest.shape = ShapeTag::Zip;
        b.manifest.format_version = 0;
        if !prose_named {
            let prose = b
                .binders
                .iter_mut()
                .flat_map(|binder| binder.items.iter_mut())
                .flat_map(|item| item.prose.values_mut());
            for text in prose {
                *text = text_hash(text);
            }
        }
        for text in b.note_template_bodies.values_mut() {
            *text = text_hash(text);
        }
    });
    crate::canon::digest(&content)
}

/// The state a file describes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct State {
    pub fp: String,
    pub generation: u64,
    /// RFC 3339, UTC. Shown, never compared.
    #[serde(default)]
    pub at: String,
}

/// A state this line went through.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ancestor {
    pub fp: String,
    pub generation: u64,
    /// When the state was first written, as its save stamped it: the very
    /// string the history log gives the versions that save recorded. Read as a
    /// name, never as a time ([`text_bases`]). Empty when nobody knows (a state
    /// a build that kept no record wrote).
    #[serde(default)]
    pub at: String,
}

/// A state of another line that this one took in when the two were brought
/// together: the other file's head, and what that file's record knew.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Merged {
    pub fp: String,
    /// The generation it had on the line it comes from.
    pub generation: u64,
    #[serde(default)]
    pub at: String,
    /// The generation of the state of this line that took it in.
    pub into: u64,
}

/// A state known to exist somewhere else: a copy was written of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shared {
    pub fp: String,
    pub generation: u64,
    /// What the writer called the copy, or the place it went. May be empty.
    #[serde(default)]
    pub label: String,
    /// RFC 3339, UTC. Shown, never compared.
    #[serde(default)]
    pub at: String,
    /// Whether the file holding this mark is the copy that was written, not
    /// the project it was written from. Both hold the mark; only the copy
    /// holds it so.
    #[serde(default)]
    pub copy: bool,
    /// Whether [`Self::copy`] was so until the file was made the project
    /// ([`Record::settle_as_the_project`]). The copy it was put in place from may
    /// be worked on elsewhere: the two were one file after this state, where two
    /// files of which one alone was written as the copy never were.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub settled: bool,
}

/// How far the states this record does not name can reach: those its lists dropped,
/// and those nobody recorded (saved by a build that keeps no record, or named by a
/// record since lost). Kept so that a comparison knows when a state the two files have
/// in common may be missing from what they say ([`Base::latest_is_whole`]). All nothing
/// while every state is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Forgotten {
    /// The highest generation at which this line may have been in a state not named
    /// here. A state nobody recorded came before the one found after it, and may have
    /// been given its generation where it was brought in: so that generation itself.
    #[serde(default)]
    pub own: u64,
    /// The highest generation, on its own line, of a state of another line
    /// forgotten: dropped here, or already forgotten by a file taken in. The highest
    /// there is when a record was lost: nothing says what it named.
    #[serde(default)]
    pub taken_in: u64,
    /// The latest generation of this line that took such a state in.
    #[serde(default)]
    pub into: u64,
    /// The generation of the latest state of this line saved by a build that keeps no
    /// record, after states that were recorded. Such a build may have left out of the
    /// file what it does not know (`project_merge`, its bare rows).
    #[serde(default)]
    pub unrecorded: u64,
}

impl Forgotten {
    fn is_none(&self) -> bool {
        *self == Self::default()
    }

    fn add_taken_in(&mut self, generation: u64, into: u64) {
        self.taken_in = self.taken_in.max(generation);
        self.into = self.into.max(into);
    }
}

/// A day of the progress history whose row lacks words written on it: a merge kept
/// this file's row, since nothing told which words of the day the two files shared,
/// and said so. `state` is the state of the file whose words of the day the row lacks.
///
/// A day named here is never counted from again: the row does not hold what the
/// states behind it hold. A day not named here holds every word written on it in
/// every state behind this file's, but for what a build that knows no baselines left
/// out of the rows it saved (`project_merge` gives those back where it can).
///
/// It is in the record, not on the row: a build that keeps no record saves the rows
/// without what it does not know of them, and carries the record as it found it. A
/// build that does keep a record and did not know this field would drop it; none was
/// released, and one to come reads it or leaves the whole record alone (the module
/// docs, rule 6).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ShortDay {
    /// The row's day, as [`day_key`] spells it.
    pub day: String,
    pub state: String,
}

/// The one spelling of the instant `day`, a row's day: the same day written `Z` or
/// `+00:00` is one day. As it stands when it does not read as an instant.
pub fn day_key(day: &str) -> String {
    instant(day).map_or_else(|| day.to_string(), |at| at.to_rfc3339())
}

/// `lineage.ron`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Record {
    pub version: u32,
    /// The [`NAMING_SCHEME`] every name in here was made by.
    #[serde(default)]
    pub scheme: u32,
    /// The content this file describes.
    pub head: State,
    /// The states this line went through before `head`, newest last. At most
    /// [`ANCESTRY_CAP`].
    #[serde(default)]
    pub ancestry: Vec<Ancestor>,
    /// States known to exist elsewhere, newest last. At most [`SHARED_CAP`].
    #[serde(default)]
    pub shared: Vec<Shared>,
    /// The states whose `lineage/<fp>.ron` is in the file. At most
    /// [`SNAPSHOT_CAP`].
    #[serde(default)]
    pub snapshots: Vec<SnapshotRef>,
    /// The states of other lines taken in by a merge ([`Lineage::merge_in`]),
    /// newest last. At most [`ANCESTRY_CAP`].
    #[serde(default)]
    pub merged: Vec<Merged>,
    /// What the lists above have dropped.
    #[serde(default, skip_serializing_if = "Forgotten::is_none")]
    pub forgotten: Forgotten,
    /// The days whose rows lack words, sorted ([`ShortDay`]).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub short_days: BTreeSet<ShortDay>,
}

/// A snapshot the file holds, as the record lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotRef {
    pub fp: String,
    pub generation: u64,
}

/// Only what tells a record this build must leave alone from a damaged one.
#[derive(Deserialize)]
struct RecordHeader {
    version: u32,
    #[serde(default)]
    scheme: u32,
}

impl Record {
    /// The record of a file that had none: `fp` is its first state. With no `at`, a
    /// state somebody saved before anything was recorded, after others or not.
    pub fn begin(fp: &str, at: &str) -> Self {
        let mut record = Self {
            version: VERSION,
            scheme: NAMING_SCHEME,
            head: State {
                fp: fp.to_string(),
                generation: 1,
                at: at.to_string(),
            },
            ancestry: Vec::new(),
            shared: Vec::new(),
            snapshots: Vec::new(),
            merged: Vec::new(),
            forgotten: Forgotten::default(),
            short_days: BTreeSet::new(),
        };
        if at.is_empty() {
            record.others_came_before();
        }
        record
    }

    /// Note that states nobody recorded may have come right before the head.
    fn others_came_before(&mut self) {
        self.forgotten.own = self.forgotten.own.max(self.head.generation);
    }

    /// Note that a build that keeps no record saved the head, over states that were
    /// recorded.
    fn saved_unrecorded(&mut self) {
        self.others_came_before();
        self.forgotten.unrecorded = self.head.generation;
    }

    /// Note that this record stands for one that was lost: whatever that one named,
    /// states taken in included, is behind the head, and nothing says how far it went.
    fn stands_for_a_lost_one(&mut self) {
        self.saved_unrecorded();
        self.forgotten.add_taken_in(u64::MAX, self.head.generation);
    }

    /// Put the one state of a record just begun at `generation`, where another file's
    /// record has it.
    pub fn stand_at(&mut self, generation: u64) {
        self.head.generation = generation;
        let gone = &mut self.forgotten;
        for reach in [&mut gone.own, &mut gone.into, &mut gone.unrecorded] {
            if *reach > 0 {
                *reach = generation;
            }
        }
    }

    /// Hold the ancestry and the states taken in to `cap` each, the oldest going
    /// first, and remember how far what goes reaches ([`Forgotten`]). A state taken in
    /// that a mark names stays: without it, the mark would read as a state of this line.
    pub fn hold_to(&mut self, cap: usize) {
        if self.ancestry.len() > cap {
            let over = self.ancestry.len() - cap;
            for gone in self.ancestry.drain(..over) {
                self.forgotten.own = self.forgotten.own.max(gone.generation);
            }
        }
        if self.merged.len() > cap {
            let mut over = self.merged.len() - cap;
            let (shared, forgotten) = (&self.shared, &mut self.forgotten);
            self.merged.retain(|m| {
                let marked = shared
                    .iter()
                    .any(|s| s.fp == m.fp && s.generation == m.generation);
                if over == 0 || marked {
                    return true;
                }
                over -= 1;
                forgotten.add_taken_in(m.generation, m.into);
                false
            });
        }
    }

    /// Move the head to the state `fp`, if it is another one. Returns whether it
    /// moved.
    ///
    /// The old head joins the ancestry and the new one is one generation later.
    /// A head left behind by a build that does not know lineage is handled by the
    /// same step: whatever the file holds now came after what the head names. `at` is
    /// then empty, since nobody knows when it was written, nor how many states came in
    /// between: the record says it does not name them all ([`Forgotten`]).
    pub fn advance(&mut self, fp: &str, at: &str) -> bool {
        if self.head.fp == fp {
            return false;
        }
        let old = std::mem::replace(
            &mut self.head,
            State {
                fp: fp.to_string(),
                generation: 0,
                at: at.to_string(),
            },
        );
        self.head.generation = old.generation.saturating_add(1);
        self.ancestry.push(Ancestor {
            fp: old.fp,
            generation: old.generation,
            at: old.at,
        });
        if at.is_empty() {
            self.saved_unrecorded();
        }
        self.hold_to(ANCESTRY_CAP);
        true
    }

    /// Note that the head exists elsewhere, as `label`. `copy` says which of the
    /// two files this record is in: the copy written, or the project it was
    /// written from.
    pub fn mark_shared(&mut self, label: &str, at: &str, copy: bool) {
        self.shared.retain(|s| s.fp != self.head.fp);
        self.shared.push(Shared {
            fp: self.head.fp.clone(),
            generation: self.head.generation,
            label: label.to_string(),
            at: at.to_string(),
            copy,
            settled: false,
        });
        if self.shared.len() > SHARED_CAP {
            let over = self.shared.len() - SHARED_CAP;
            self.shared.drain(..over);
        }
    }

    /// The record as it reads for a file whose content is the state `fp`.
    ///
    /// The record itself when `fp` is its head. Otherwise a build that does not
    /// know lineage wrote the file last, once or many times, and the content is one
    /// state later than the head ([`Self::advance`]).
    pub fn effective(&self, fp: &str) -> Record {
        let mut record = self.clone();
        record.advance(fp, "");
        record
    }

    /// Each state this line itself was in, with the generation it was in it
    /// at. A state it came back to is there once for each time. A mark of a state
    /// taken in from another line is not of this one.
    pub fn own_occurrences(&self) -> impl Iterator<Item = (&str, u64)> {
        std::iter::once((self.head.fp.as_str(), self.head.generation))
            .chain(self.ancestry.iter().map(|a| (a.fp.as_str(), a.generation)))
            .chain(
                self.shared
                    .iter()
                    .filter(|s| {
                        !self
                            .merged
                            .iter()
                            .any(|m| m.generation == s.generation && m.fp == s.fp)
                    })
                    .map(|s| (s.fp.as_str(), s.generation)),
            )
    }

    /// How likely a file still to come is to have parted from this line at each state
    /// it names, the likeliest greatest: the head of a file taken in, whose own line
    /// may go on; then a state a copy was written of; then any other, the newest
    /// first within each.
    pub fn likely_partings(&self) -> BTreeMap<&str, (u8, u64)> {
        let mut out: BTreeMap<&str, (u8, u64)> = BTreeMap::new();
        let mut note = |fp, likely: (u8, u64)| {
            let slot = out.entry(fp).or_insert(likely);
            *slot = (*slot).max(likely);
        };
        for (fp, generation) in self.occurrences() {
            note(fp, (0, generation));
        }
        for mark in &self.shared {
            note(&mark.fp, (1, mark.generation));
        }
        // The head of each merge: the latest of what it took in (`taken_head`).
        let mut heads: BTreeMap<u64, &Merged> = BTreeMap::new();
        for m in &self.merged {
            let head = heads.entry(m.into).or_insert(m);
            if m.generation > head.generation {
                *head = m;
            }
        }
        for head in heads.values() {
            note(&head.fp, (2, head.generation));
        }
        out
    }

    /// Every moment on record: [`Self::own_occurrences`], and the states of
    /// other lines this one took in, each with the generation it had on its
    /// own line.
    pub fn occurrences(&self) -> impl Iterator<Item = (&str, u64)> {
        self.own_occurrences()
            .chain(self.merged.iter().map(|m| (m.fp.as_str(), m.generation)))
    }

    /// From which generation on this line's own states come after `state`, a
    /// moment on record: the state's own generation when this line was in it,
    /// the generation of the merge that took it in when it came from another
    /// line. `None` when the record does not hold that moment.
    fn follows_from(&self, state: &Ancestor) -> Option<(u64, bool)> {
        let is_it =
            |(fp, generation): (&str, u64)| fp == state.fp && generation == state.generation;
        if self.own_occurrences().any(is_it) {
            return Some((state.generation, true));
        }
        self.merged
            .iter()
            .filter(|m| is_it((m.fp.as_str(), m.generation)))
            .map(|m| m.into)
            .min()
            .map(|into| (into, false))
    }

    /// The moments (`at`, as written) of the states that came to this line
    /// after `fork`: those it was itself in after it, and those of other lines
    /// it took in after it. This is what tells a version of a text recorded
    /// after the two lines parted from one recorded before ([`text_bases`]). A
    /// state whose moment nobody knows is not in it.
    ///
    /// Nor is a moment this record also gives a state from before the parting
    /// (the fork itself, an earlier state, one taken in before): a version
    /// recorded at it could be of either save, and the record cannot tell which.
    /// A moment is a name a save gives its state and its versions alike; only
    /// when it names states after the parting alone does it place a version
    /// there.
    pub fn moments_after(&self, fork: &Ancestor) -> BTreeSet<&str> {
        let Some((from, own)) = self.follows_from(fork) else {
            return BTreeSet::new();
        };
        // A state taken in by the very merge that took the fork in is of the
        // fork's own branch, and older than it.
        let own_after = |generation: u64| generation > from || (!own && generation == from);
        let own_states = || {
            std::iter::once((&self.head.at, self.head.generation))
                .chain(self.ancestry.iter().map(|a| (&a.at, a.generation)))
        };
        let before: BTreeSet<&str> = own_states()
            .filter(|(_, generation)| !own_after(*generation))
            .map(|(at, _)| at.as_str())
            .chain(
                self.merged
                    .iter()
                    .filter(|m| m.into <= from)
                    .map(|m| m.at.as_str()),
            )
            .chain(std::iter::once(fork.at.as_str()))
            .collect();
        own_states()
            .filter(|(_, generation)| own_after(*generation))
            .chain(
                self.merged
                    .iter()
                    .filter(|m| m.into > from)
                    .map(|m| (&m.at, m.into)),
            )
            .filter(|(at, _)| !at.is_empty() && !before.contains(at.as_str()))
            .map(|(at, _)| at.as_str())
            .collect()
    }

    /// Take the line `other` in: this line's next state, `fp`, is made of its
    /// head and of `other`'s. Returns the generation of that state.
    ///
    /// The new head is one generation after the later of the two, so that it
    /// is later than everything either knew. `other`'s head, and every state
    /// its record names that this one does not, are kept as states of another
    /// line taken in at that generation ([`Self::merged`]): a copy in any of
    /// them reads from now on as an earlier state of this file.
    ///
    /// The head moves even when `fp` is the state it already names (a merge
    /// that changed nothing here): the state is the same and the moment is
    /// not, since `other` is now behind it.
    pub fn take_in(&mut self, other: &Record, fp: &str, at: &str) -> u64 {
        let generation = self
            .head
            .generation
            .max(other.head.generation)
            .saturating_add(1);
        let known: BTreeSet<(String, u64)> = self
            .occurrences()
            .map(|(fp, generation)| (fp.to_string(), generation))
            .collect();
        let old = std::mem::replace(
            &mut self.head,
            State {
                fp: fp.to_string(),
                generation,
                at: at.to_string(),
            },
        );
        self.ancestry.push(Ancestor {
            fp: old.fp,
            generation: old.generation,
            at: old.at,
        });
        // Oldest first, the other head last: the cap drops from the front.
        let mut theirs: Vec<Merged> = other
            .merged
            .iter()
            .map(|m| (m.fp.as_str(), m.generation, m.at.as_str()))
            .chain(
                other
                    .shared
                    .iter()
                    .map(|s| (s.fp.as_str(), s.generation, "")),
            )
            .chain(
                other
                    .ancestry
                    .iter()
                    .map(|a| (a.fp.as_str(), a.generation, a.at.as_str())),
            )
            .map(|(fp, generation, at)| Merged {
                fp: fp.to_string(),
                generation,
                at: at.to_string(),
                into: generation,
            })
            .collect();
        theirs.sort_by_key(|m| m.generation);
        theirs.push(Merged {
            fp: other.head.fp.clone(),
            generation: other.head.generation,
            at: other.head.at.clone(),
            into: generation,
        });
        let head = theirs.last().cloned();
        let had = self.merged.len();
        let mut seen = known;
        for mut state in theirs {
            // A moment is kept once, with the moment's own time when any of
            // its mentions has one (a mark does not).
            if !seen.insert((state.fp.clone(), state.generation)) {
                if !state.at.is_empty()
                    && let Some(kept) = self.merged.iter_mut().find(|m| {
                        m.into == generation
                            && m.fp == state.fp
                            && m.generation == state.generation
                            && m.at.is_empty()
                    })
                {
                    kept.at = state.at;
                }
                continue;
            }
            state.into = generation;
            self.merged.push(state);
        }
        // The head stands last among what its merge took in, known before or not: the
        // latest of them is read as the head ([`taken_head`]), and an earlier state of
        // the other line, which this one may never have been in, must not be.
        let lacks_head =
            |m: &Merged| (&m.fp, m.generation) != (&other.head.fp, other.head.generation);
        if self.merged.len() > had
            && self.merged.last().is_some_and(lacks_head)
            && let Some(head) = head
        {
            self.merged.push(head);
        }
        // What `other` had forgotten came in with it, and this record cannot name it.
        let gone = other.forgotten;
        if !gone.is_none() {
            self.forgotten
                .add_taken_in(gone.own.max(gone.taken_in), generation);
        }
        self.hold_to(ANCESTRY_CAP);
        generation
    }

    /// The generation at which this line was in the state `fp`, the latest one
    /// when it was there more than once; `None` when nothing on record says it
    /// ever was.
    pub fn generation_of(&self, fp: &str) -> Option<u64> {
        self.occurrences()
            .filter(|(known, _)| *known == fp)
            .map(|(_, generation)| generation)
            .max()
    }

    /// Whether this file was written as a copy for another computer and has
    /// not had a copy written from it since: its newest mark says so.
    pub fn is_copy(&self) -> bool {
        self.shared
            .iter()
            .max_by_key(|s| s.generation)
            .is_some_and(|s| s.copy)
    }

    /// Say that this file is the project itself and no longer a copy of it:
    /// its newest mark stays (the state does exist elsewhere, under that name)
    /// and stops saying the file was written as the copy. Returns whether
    /// anything changed.
    ///
    /// For a copy put in place of the project it is a copy of: from then on the
    /// file at the project's place is the project.
    pub fn settle_as_the_project(&mut self) -> bool {
        match self.shared.iter_mut().max_by_key(|s| s.generation) {
            Some(mark) if mark.copy => {
                mark.copy = false;
                mark.settled = true;
                true
            }
            _ => false,
        }
    }

    /// Mark the state `fp`, which this record went through, as existing
    /// elsewhere under `label`, at the latest generation it knows it at. Returns
    /// whether the record now marks it: `false` when it no longer names that
    /// state. See [`Lineage::mark_copied_out_of`].
    pub fn mark_copied_out_of(&mut self, fp: &str, label: &str, at: &str) -> bool {
        if self.shared.iter().any(|s| s.fp == fp) {
            return true;
        }
        let Some(generation) = self.generation_of(fp) else {
            return false;
        };
        self.shared.push(Shared {
            fp: fp.to_string(),
            generation,
            label: label.to_string(),
            at: at.to_string(),
            copy: false,
            settled: false,
        });
        self.shared.sort_by_key(|s| s.generation);
        if self.shared.len() > SHARED_CAP {
            let over = self.shared.len() - SHARED_CAP;
            self.shared.drain(..over);
        }
        true
    }

    /// `lineage.ron`, as a write puts it down.
    pub(crate) fn to_file_text(&self) -> Result<String, ron::Error> {
        let mut text = ron::ser::to_string_pretty(self, crate::folder_io::ron_layout())?;
        text.push('\n');
        Ok(text)
    }

    /// The states whose words of `day` its row lacks ([`ShortDay`]), however the day is
    /// spelled.
    pub fn short_of(&self, day: &str) -> BTreeSet<&str> {
        let day = day_key(day);
        self.short_days
            .iter()
            .filter(|s| day_key(&s.day) == day)
            .map(|s| s.state.as_str())
            .collect()
    }

    /// The mark left when a copy was written of the state `fp`, if one was.
    pub fn shared_mark(&self, fp: &str) -> Option<&Shared> {
        self.shared.iter().rev().find(|s| s.fp == fp)
    }
}

/// A project's lineage in memory: the record and the files beside it.
///
/// On [`WorkBundle`], `#[serde(skip)]`. A write puts down exactly what is here,
/// and removes the rest of `lineage/`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lineage {
    /// The record, when the file has one this build reads.
    pub record: Option<Record>,
    /// A `lineage.ron` of a later layout, as found. Written back untouched, and
    /// nothing is recorded beside it: a build that reads it then sees what it
    /// sees after any save that did not know lineage.
    pub unread_record: Option<String>,
    /// Each snapshot's file, as found or as made, by the state it is of.
    pub snapshots: BTreeMap<String, String>,
    /// The hashes of the texts each snapshot names, by the state it is of
    /// (`lineage/<fp>.texts`): what a save has to keep of `history/`, known
    /// without reading a snapshot.
    pub pins: BTreeMap<String, BTreeSet<String>>,
    /// The texts the snapshots name, by blake3 (hex): the `history/` blobs they
    /// pin.
    pub texts: BTreeMap<String, String>,
    /// Whether the file shows it had a record this build cannot give: a damaged
    /// `lineage.ron`, or none beside rows only a build that keeps one writes. Not
    /// written: what is begun in its place says so ([`Forgotten`]).
    pub lost: bool,
}

impl Lineage {
    /// Whether there is nothing to write.
    pub fn is_empty(&self) -> bool {
        self.record.is_none() && self.unread_record.is_none() && self.snapshots.is_empty()
    }

    /// Whether the file had a record this build cannot read: lost ([`Self::lost`], or
    /// snapshots with nothing to list them), or of a later layout.
    fn record_is_lost(&self) -> bool {
        self.record.is_none()
            && (self.lost || self.unread_record.is_some() || !self.snapshots.is_empty())
    }

    /// Whether rows `rows` beside no record at all show that one was lost: a counting
    /// rule, a baseline or the parts of a joined day are written only by a build that
    /// keeps a record at every save.
    pub(crate) fn seen_beside(&mut self, rows: &[ProgressSnapshotFile]) {
        self.lost |= self.record.is_none() && !rows.iter().all(ProgressSnapshotFile::is_bare);
    }

    /// Record that the file is about to hold the state `fp`, saved at `at`; or, with
    /// `at` empty, that it was found holding it, saved by nobody knows whom after what
    /// the record names ([`Record::advance`]). Returns whether the record changed.
    pub fn stamp(&mut self, fp: &str, at: &str) -> bool {
        if self.unread_record.is_some() {
            return false;
        }
        match &mut self.record {
            Some(record) => record.advance(fp, at),
            None => {
                let mut record = Record::begin(fp, at);
                let lost = self.record_is_lost();
                // Snapshots with no record to list them: the record was lost or
                // damaged. They are of states this line went through, so the
                // line does not start again below them, and each is a state
                // known to exist elsewhere, as it was when it was kept.
                let found = self.snapshot_heads();
                if let Some(top) = found.iter().map(|s| s.generation).max() {
                    record.stand_at(top.saturating_add(1));
                }
                if lost {
                    record.stands_for_a_lost_one();
                }
                record.shared = found
                    .iter()
                    .map(|s| Shared {
                        fp: s.fp.clone(),
                        generation: s.generation,
                        label: String::new(),
                        at: String::new(),
                        copy: false,
                        settled: false,
                    })
                    .collect();
                record.shared.sort_by_key(|s| s.generation);
                record.snapshots = found;
                self.record = Some(record);
                self.lost = false;
                self.settle();
                true
            }
        }
    }

    /// The snapshots held, as a record would list them, read from the head of
    /// each file. Only those named by this build's scheme.
    fn snapshot_heads(&self) -> Vec<SnapshotRef> {
        #[derive(Deserialize)]
        struct Head {
            version: u32,
            #[serde(default)]
            scheme: u32,
            fp: String,
            generation: u64,
        }
        self.snapshots
            .iter()
            .filter_map(|(fp, text)| {
                let head: Head = ron::from_str(text).ok()?;
                (head.version <= VERSION && head.scheme == NAMING_SCHEME && &head.fp == fp)
                    .then_some(SnapshotRef {
                        fp: head.fp,
                        generation: head.generation,
                    })
            })
            .collect()
    }

    /// Mark the head as existing elsewhere under `label`, in the record of the
    /// project a copy is written from. Returns whether there was a record to
    /// mark.
    ///
    /// Call after [`Self::stamp`]. The ancestry forgets a state after
    /// [`ANCESTRY_CAP`] later ones, a few days of work; the mark is what still
    /// says, long after, that the copy brought back started from here.
    pub fn mark_copied_out(&mut self, label: &str, at: &str) -> bool {
        match &mut self.record {
            Some(record) => {
                record.mark_shared(label, at, false);
                true
            }
            None => false,
        }
    }

    /// Mark the state `fp`, which this record went through, as existing
    /// elsewhere under `label` ([`Self::mark_copied_out`] for a state that is no
    /// longer the head): a copy was written of it and its mark could not be put
    /// down then. At the latest generation the record knows it at. Returns
    /// whether the record now marks it: `false` when there is no record, or it no
    /// longer names that state.
    pub fn mark_copied_out_of(&mut self, fp: &str, label: &str, at: &str) -> bool {
        match &mut self.record {
            Some(record) => record.mark_copied_out_of(fp, label, at),
            None => false,
        }
    }

    /// In the record of a copy being written: mark the head as existing
    /// elsewhere under `label`, and keep `bundle`, which holds that state, as
    /// its snapshot.
    ///
    /// Call after [`Self::stamp`] with the fingerprint of the same bundle. The
    /// snapshot is written with the copy, not at the first save that leaves the
    /// state: whichever side changes first, the state both started from is in
    /// the copy and in everything saved from it.
    pub fn share(&mut self, bundle: &WorkBundle, label: &str, at: &str) {
        let Some(record) = &mut self.record else {
            return;
        };
        record.mark_shared(label, at, true);
        let head = SnapshotRef {
            fp: record.head.fp.clone(),
            generation: record.head.generation,
        };
        self.keep_snapshot(bundle, head);
        self.settle();
    }

    /// Keep `bundle`, which holds the state `of`, as that state's snapshot,
    /// with the texts it names. Returns whether it was kept (there has to be a
    /// record to list it).
    fn keep_snapshot(&mut self, bundle: &WorkBundle, of: SnapshotRef) -> bool {
        let Some(record) = &mut self.record else {
            return false;
        };
        let snapshot = Snapshot::of(bundle);
        let texts = snapshot.text_hashes();
        let file = SnapshotFile {
            version: VERSION,
            scheme: NAMING_SCHEME,
            fp: of.fp.clone(),
            generation: of.generation,
            texts: texts.iter().cloned().collect(),
            state: snapshot,
        };
        let Ok(text) = ron::ser::to_string(&file) else {
            return false;
        };
        for item in bundle.binders.iter().flat_map(|b| &b.items) {
            for prose in item.prose.values() {
                let hash = text_hash(prose);
                self.texts.entry(hash).or_insert_with(|| prose.clone());
            }
        }
        self.snapshots.insert(of.fp.clone(), text);
        self.pins.insert(of.fp.clone(), texts);
        record.snapshots.retain(|s| s.fp != of.fp);
        record.snapshots.push(of);
        true
    }

    /// Record that the file is about to hold `merged_fp`, a state made of what
    /// `mine` holds (the state `mine_fp`, this lineage's own file) and of what
    /// `other` holds (the state `other_fp`). Returns whether the record
    /// changed: it does not when the file's record is of a later layout.
    ///
    /// Both parents are then behind the new head ([`Record::take_in`]), and
    /// each is kept as a snapshot. Whichever of the two files is worked on
    /// next without the merge, the state it leaves is in this file, to compare
    /// the two against; these two snapshots are the last to make room for
    /// another.
    ///
    /// `at` is the moment of the write, the one its history entries carry.
    pub fn merge_in(
        &mut self,
        mine: &WorkBundle,
        mine_fp: &str,
        other: &WorkBundle,
        other_fp: &str,
        merged_fp: &str,
        at: &str,
    ) -> bool {
        if self.unread_record.is_some() {
            return false;
        }
        // What the file holds now is on record before anything follows it.
        self.stamp(mine_fp, "");
        let theirs = Copy::of(other, other_fp).effective();
        let Some(record) = &mut self.record else {
            return false;
        };
        let parents = [
            (
                mine,
                SnapshotRef {
                    fp: record.head.fp.clone(),
                    generation: record.head.generation,
                },
            ),
            (
                other,
                SnapshotRef {
                    fp: theirs.head.fp.clone(),
                    generation: theirs.head.generation,
                },
            ),
        ];
        record.take_in(&theirs, merged_fp, at);
        let mut kept: Vec<String> = Vec::new();
        for (bundle, of) in parents {
            let fp = of.fp.clone();
            if self.keep_snapshot(bundle, of) {
                kept.push(fp);
            }
        }
        // The cap, with the two parents last in line to go.
        if let Some(record) = &mut self.record {
            while record.snapshots.len() > SNAPSHOT_CAP {
                let earliest = record
                    .snapshots
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| !kept.contains(&s.fp))
                    .min_by_key(|(_, s)| s.generation)
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                record.snapshots.remove(earliest);
            }
        }
        self.settle();
        true
    }

    /// The lineage a write puts down when it goes on from `own`, the lineage of
    /// the project's file as the writing session last read or wrote it, over
    /// `found`, the lineage of the file it now finds there.
    ///
    /// `own` is kept whole: its record, its snapshots and the texts they pin.
    /// From `found` are taken only what is of a state `own` knows: a mark of a
    /// copy written of it, a snapshot of it. A state `own` does not know is of
    /// another line than this session's, and nothing of it is taken.
    pub fn on_own_line(own: &Lineage, found: &Lineage) -> Lineage {
        let mut out = own.clone();
        let (Some(record), Some(theirs)) = (out.record.as_mut(), found.record.as_ref()) else {
            out.settle();
            return out;
        };
        let known: BTreeSet<String> = record.occurrences().map(|(fp, _)| fp.to_string()).collect();
        for mark in &theirs.shared {
            if known.contains(&mark.fp) && !record.shared.iter().any(|s| s.fp == mark.fp) {
                // That a copy was written of the state is true of the project.
                // That the file holding the mark is that copy is true only of
                // the file found, not of what this session writes: taken as
                // it is, it would make the project say it is a copy of
                // itself, and an older file be taken for the project.
                record.shared.push(Shared {
                    copy: false,
                    settled: false,
                    ..mark.clone()
                });
            }
        }
        record.shared.sort_by_key(|s| s.generation);
        if record.shared.len() > SHARED_CAP {
            let over = record.shared.len() - SHARED_CAP;
            record.shared.drain(..over);
        }
        for listed in &theirs.snapshots {
            if !known.contains(&listed.fp)
                || out.snapshots.contains_key(&listed.fp)
                || record.snapshots.iter().any(|s| s.fp == listed.fp)
            {
                continue;
            }
            let Some(file) = found.snapshots.get(&listed.fp) else {
                continue;
            };
            out.snapshots.insert(listed.fp.clone(), file.clone());
            if let Some(pins) = found.pins.get(&listed.fp) {
                for hash in pins {
                    if let Some(text) = found.texts.get(hash) {
                        out.texts
                            .entry(hash.clone())
                            .or_insert_with(|| text.clone());
                    }
                }
                out.pins.insert(listed.fp.clone(), pins.clone());
            }
            record.snapshots.push(listed.clone());
        }
        out.settle();
        out
    }

    /// Hold the snapshot list to its cap, and the files and texts to the list.
    ///
    /// The snapshot of the earliest generation goes first. A file the record
    /// does not list is dropped, and so is a text no kept snapshot names.
    pub fn settle(&mut self) {
        if let Some(record) = &mut self.record {
            record.snapshots.retain(|s| is_fp(&s.fp));
            record
                .snapshots
                .retain(|s| self.snapshots.contains_key(&s.fp));
            while record.snapshots.len() > SNAPSHOT_CAP {
                let earliest = record
                    .snapshots
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, s)| s.generation)
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                record.snapshots.remove(earliest);
            }
            let listed: BTreeSet<&str> = record.snapshots.iter().map(|s| s.fp.as_str()).collect();
            self.snapshots.retain(|fp, _| listed.contains(fp.as_str()));
        }
        self.pins.retain(|fp, _| self.snapshots.contains_key(fp));
        let named = self.named_texts();
        self.texts.retain(|hash, _| named.contains(hash));
    }

    /// Every text hash a snapshot here names.
    pub fn named_texts(&self) -> BTreeSet<String> {
        self.pins
            .values()
            .flatten()
            .filter(|h| is_text_hash(h))
            .cloned()
            .collect()
    }

    /// The snapshot of the state `fp`, when the file has one this build reads
    /// **and it is of that state**.
    ///
    /// A snapshot is found by its file's name, and a file can hold anything: one
    /// that says it is of another state, or was named under another scheme, or
    /// whose content does not have the name `fp` ([`Snapshot::name`]), is not
    /// the state two copies left, and comparing them against it would count
    /// changes nobody made. The name needs no text: a snapshot holds each text
    /// as its hash, which is how a state is named.
    pub fn snapshot(&self, fp: &str) -> Option<Snapshot> {
        let file: SnapshotFile = ron::from_str(self.snapshots.get(fp)?).ok()?;
        (file.version <= VERSION
            && file.scheme == NAMING_SCHEME
            && file.fp == fp
            && file.state.name() == fp)
            .then_some(file.state)
    }
}

/// The blake3 (hex) a text is named by, as the history log names it.
pub fn text_hash(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

/// The hashes the snapshot file `text` names, read from its head alone: for a
/// snapshot whose list of texts is not beside it.
fn snapshot_texts(text: &str) -> Vec<String> {
    #[derive(Deserialize)]
    struct Header {
        #[serde(default)]
        texts: Vec<String>,
    }
    ron::from_str::<Header>(text)
        .map(|h| h.texts)
        .unwrap_or_default()
        .into_iter()
        .filter(|h| is_text_hash(h))
        .collect()
}

/// `lineage/<fp>.ron`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct SnapshotFile {
    version: u32,
    /// The [`NAMING_SCHEME`] `fp` was made by.
    #[serde(default)]
    scheme: u32,
    fp: String,
    generation: u64,
    /// Every text hash `state` names. Also in `lineage/<fp>.texts`, which is
    /// what a save reads; here for a snapshot that lost that file.
    #[serde(default)]
    texts: Vec<String>,
    state: Snapshot,
}

/// A past state without its bytes: every list of the project, each text
/// replaced by its hash, each carried file by its digest, no picture and no
/// stored file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub manifest: ProjectManifest,
    #[serde(default)]
    pub tags: Vec<BinderTagFile>,
    #[serde(default)]
    pub dict_words: Vec<DictWordFile>,
    #[serde(default)]
    pub text_replacement_rules: Vec<TextReplacementRuleFile>,
    #[serde(default)]
    pub note_templates: Vec<NoteTemplateFile>,
    /// Template bodies by template `file_id`, in full: they are short, and the
    /// history log holds no blob of them.
    #[serde(default)]
    pub note_template_bodies: BTreeMap<u64, String>,
    #[serde(default)]
    pub statuses: Vec<BinderStatusFile>,
    #[serde(default)]
    pub assets: Vec<AssetFile>,
    #[serde(default)]
    pub resources: Vec<ResourceFile>,
    #[serde(default)]
    pub trash_infos: Vec<TrashInfoFile>,
    #[serde(default)]
    pub paces: Vec<PaceFile>,
    #[serde(default)]
    pub progress_snapshots: Vec<ProgressSnapshotFile>,
    #[serde(default)]
    pub orphan_comments: Vec<CommentFile>,
    #[serde(default)]
    pub orphan_footnotes: Vec<FootnoteFile>,
    #[serde(default)]
    pub binders: Vec<SnapshotBinder>,
    /// Each carried file's digest, by its path.
    #[serde(default)]
    pub carried: BTreeMap<String, String>,
}

/// One binder of a [`Snapshot`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotBinder {
    pub binder: BinderFile,
    #[serde(default)]
    pub items: Vec<SnapshotItem>,
}

/// One item of a [`Snapshot`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotItem {
    pub item: BinderItemFile,
    /// Each text's blake3 (hex), by content `file_id`.
    #[serde(default)]
    pub prose: BTreeMap<u64, String>,
    #[serde(default)]
    pub comments: BTreeMap<u64, Vec<CommentFile>>,
    #[serde(default)]
    pub footnotes: BTreeMap<u64, Vec<FootnoteFile>>,
}

impl Snapshot {
    /// The snapshot of the state `bundle` holds.
    pub fn of(bundle: &WorkBundle) -> Self {
        Self {
            manifest: bundle.manifest.clone(),
            tags: bundle.tags.clone(),
            dict_words: bundle.dict_words.clone(),
            text_replacement_rules: bundle.text_replacement_rules.clone(),
            note_templates: bundle.note_templates.clone(),
            note_template_bodies: bundle.note_template_bodies.clone(),
            statuses: bundle.statuses.clone(),
            assets: bundle.assets.clone(),
            resources: bundle.resources.clone(),
            trash_infos: bundle.trash_infos.clone(),
            paces: bundle.paces.clone(),
            progress_snapshots: bundle.progress_snapshots.clone(),
            orphan_comments: bundle.orphan_comments.clone(),
            orphan_footnotes: bundle.orphan_footnotes.clone(),
            binders: bundle
                .binders
                .iter()
                .map(|b| SnapshotBinder {
                    binder: b.binder.clone(),
                    items: b
                        .items
                        .iter()
                        .map(|i| SnapshotItem {
                            item: i.item.clone(),
                            prose: i
                                .prose
                                .iter()
                                .map(|(id, text)| (*id, text_hash(text)))
                                .collect(),
                            comments: i.comments.clone(),
                            footnotes: i.footnotes.clone(),
                        })
                        .collect(),
                })
                .collect(),
            carried: bundle
                .carried
                .iter()
                .map(|(path, file)| (path.clone(), file.digest.clone()))
                .collect(),
        }
    }

    /// The name of the state this snapshot holds: [`state_fingerprint`] of the
    /// bundle it was made of.
    pub fn name(&self) -> String {
        let named = self.text_hashes().into_iter().map(|h| (h.clone(), h));
        name_of(&self.to_bundle(&named.collect()).bundle, true)
    }

    /// Every text hash this snapshot names.
    pub fn text_hashes(&self) -> BTreeSet<String> {
        self.binders
            .iter()
            .flat_map(|b| &b.items)
            .flat_map(|i| i.prose.values().cloned())
            .collect()
    }

    /// The state as a bundle, with each text found in `texts` (by its hash) put
    /// back.
    ///
    /// A text `texts` lacks is left out of its item's `prose`, and its hash is in
    /// [`Restored::missing`]: that text has no base, the rest of the state does.
    /// The bundle holds no picture, no stored file and no carried bytes (a
    /// carried file keeps its digest), no history and no lineage.
    pub fn to_bundle(&self, texts: &BTreeMap<String, String>) -> Restored {
        let mut missing = BTreeSet::new();
        let binders = self
            .binders
            .iter()
            .map(|b| BundledBinder {
                binder: b.binder.clone(),
                items: b
                    .items
                    .iter()
                    .map(|i| BundledItem {
                        item: i.item.clone(),
                        prose: i
                            .prose
                            .iter()
                            .filter_map(|(id, hash)| match texts.get(hash) {
                                Some(text) => Some((*id, text.clone())),
                                None => {
                                    missing.insert(hash.clone());
                                    None
                                }
                            })
                            .collect(),
                        comments: i.comments.clone(),
                        footnotes: i.footnotes.clone(),
                    })
                    .collect(),
            })
            .collect();
        let bundle = WorkBundle {
            manifest: self.manifest.clone(),
            tags: self.tags.clone(),
            dict_words: self.dict_words.clone(),
            text_replacement_rules: self.text_replacement_rules.clone(),
            note_templates: self.note_templates.clone(),
            statuses: self.statuses.clone(),
            assets: self.assets.clone(),
            note_template_bodies: self.note_template_bodies.clone(),
            asset_blobs: BTreeMap::new(),
            resources: self.resources.clone(),
            resource_blobs: BTreeMap::new(),
            trash_infos: self.trash_infos.clone(),
            paces: self.paces.clone(),
            progress_snapshots: self.progress_snapshots.clone(),
            orphan_comments: self.orphan_comments.clone(),
            orphan_footnotes: self.orphan_footnotes.clone(),
            history: HistoryLog::default(),
            lineage: Lineage::default(),
            binders,
            carried: self
                .carried
                .iter()
                .map(|(path, digest)| {
                    (
                        path.clone(),
                        CarriedFile {
                            digest: digest.clone(),
                            bytes: Vec::new(),
                            binder: None,
                        },
                    )
                })
                .collect(),
        };
        Restored { bundle, missing }
    }
}

/// A snapshot made a bundle again ([`Snapshot::to_bundle`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Restored {
    pub bundle: WorkBundle,
    /// The hashes of the texts that could not be put back.
    pub missing: BTreeSet<String>,
}

// ─────────────────────────────────────────────────────────────────────────────
// Comparing two copies
// ─────────────────────────────────────────────────────────────────────────────

/// One copy, as a comparison sees it.
#[derive(Debug, Clone, Copy)]
pub struct Copy<'a> {
    /// `Work.unique_id`.
    pub unique_id: &'a str,
    /// The [`state_fingerprint`] of what the copy holds now.
    pub fp: &'a str,
    /// Its record, when it has one this build reads.
    pub record: Option<&'a Record>,
    /// With no record: whether it had one, now lost.
    pub lost: bool,
}

impl<'a> Copy<'a> {
    /// `bundle` as a comparison sees it, given its state's name.
    pub fn of(bundle: &'a WorkBundle, fp: &'a str) -> Self {
        Self {
            unique_id: &bundle.manifest.work.unique_id,
            fp,
            record: bundle.lineage.record.as_ref(),
            lost: bundle.lineage.record_is_lost(),
        }
    }

    /// The record this copy answers with: its own as it reads for its content,
    /// or, for a copy with none, one that knows its present state only.
    fn effective(&self) -> Record {
        match self.record {
            Some(record) => record.effective(self.fp),
            None => {
                let mut record = Record::begin(self.fp, "");
                if self.lost {
                    record.stands_for_a_lost_one();
                }
                record
            }
        }
    }
}

/// How two copies stand to each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    /// The same content.
    Identical,
    /// The other is a later state of mine: mine holds nothing the other lacks.
    OtherIsNewer,
    /// Mine is a later state of the other.
    MineIsNewer,
    /// Each changed since a state both went through.
    BothChanged,
    /// The same project, and nothing on record says they were ever the same.
    NoCommonState,
    /// Two projects.
    DifferentProject,
}

/// [`relate`]'s answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Related {
    pub relation: Relation,
    /// The newest state both copies went through, for [`Relation::BothChanged`].
    pub common: Option<Ancestor>,
}

/// The two lines a comparison is of.
///
/// A copy with no record knows the state it is in and not when: it stands at
/// the latest moment the other line was in that state, if it ever was.
fn lines(mine: &Copy<'_>, other: &Copy<'_>) -> (Record, Record) {
    let mut m = mine.effective();
    let mut o = other.effective();
    if mine.record.is_none() {
        if let Some(generation) = o.generation_of(&m.head.fp) {
            m.stand_at(generation);
        }
    } else if other.record.is_none()
        && let Some(generation) = m.generation_of(&o.head.fp)
    {
        o.stand_at(generation);
    }
    (m, o)
}

/// Where two lines were last one line: the newest state both hold **at the
/// same generation**.
///
/// The generation is what makes it a moment of one line and not a likeness. A
/// copy's record is the project's record up to the copy, so everything before
/// the copy is in both at the same generation. A later state is when one file was
/// put in the other's place, or when the two made the same change in as many saves
/// (the same scene put in the trash on each side).
fn fork(mine: &Record, other: &Record) -> Option<Ancestor> {
    let theirs: BTreeSet<(&str, u64)> = other.occurrences().collect();
    mine.occurrences()
        .filter(|moment| theirs.contains(moment))
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(fp, generation)| Ancestor {
            fp: fp.to_string(),
            generation,
            at: String::new(),
        })
}

/// Each state `line` was in at `fork` or after it, with the latest generation
/// it was in it at.
///
/// "After" follows the line, not the numbers. When `fork` is a state this line
/// took in from another line ([`Record::merged`]), what comes after it here is
/// the merge that took it in and what followed: the states this line was in
/// before that merge are on another branch, whatever their generation, and a
/// copy that reads like one of them has not been seen by this line since the
/// fork.
fn since<'a>(line: &'a Record, fork: &'a Ancestor) -> BTreeMap<&'a str, u64> {
    let mut out: BTreeMap<&str, u64> = BTreeMap::new();
    let Some((from, own)) = line.follows_from(fork) else {
        return out;
    };
    if !own {
        out.insert(fork.fp.as_str(), fork.generation);
    }
    for (fp, generation) in line.own_occurrences() {
        if generation >= from {
            let slot = out.entry(fp).or_insert(generation);
            *slot = (*slot).max(generation);
        }
    }
    out
}

/// How `mine` and `other` stand to each other. Pure, and blind to every clock.
///
/// One copy is a later state of the other when the other's present state is one
/// it was in **at the fork or after it** ([`fork`]). A state from before the
/// fork does not count: a writer who goes back to how chapter 3 read last week
/// has changed the project, and the copy made in between knows nothing of it.
/// Coming back to the very state the copy was made of (typing a word and
/// taking it out) is the fork itself, and reads as unchanged.
///
/// A copy with no record answers with its present state alone. That is enough to
/// say it is an earlier state of the other, when the other's record names that
/// state, and never enough to say it is a later one.
pub fn relate(mine: &Copy<'_>, other: &Copy<'_>) -> Related {
    let plain = |relation| Related {
        relation,
        common: None,
    };
    if mine.unique_id.is_empty() || mine.unique_id != other.unique_id {
        return plain(Relation::DifferentProject);
    }
    if mine.fp == other.fp {
        return plain(Relation::Identical);
    }
    let (m, o) = lines(mine, other);
    let Some(fork) = fork(&m, &o) else {
        return plain(Relation::NoCommonState);
    };
    // Each head, as the other line knows it since the fork.
    let since_fork = |fork: &Ancestor| -> Option<Relation> {
        let mine_in_other = since(&o, fork).get(m.head.fp.as_str()).copied();
        let other_in_mine = since(&m, fork).get(o.head.fp.as_str()).copied();
        match (mine_in_other, other_in_mine) {
            (Some(_), None) => Some(Relation::OtherIsNewer),
            (None, Some(_)) => Some(Relation::MineIsNewer),
            // Each was, since the fork, where the other is now. The later
            // generation is the later state.
            (Some(_), Some(_)) => match m.head.generation.cmp(&o.head.generation) {
                std::cmp::Ordering::Greater => Some(Relation::MineIsNewer),
                std::cmp::Ordering::Less => Some(Relation::OtherIsNewer),
                std::cmp::Ordering::Equal => None,
            },
            (None, None) => None,
        }
    };
    // Two files that each took the other's line in have more than one latest
    // common state ([`latest_common`]), and one is a later state of the
    // other only if it is so since every one of them: each file holds the
    // other's source behind it, and read since one source alone, either
    // would pass for an earlier state of the other.
    let verdict = since_fork(&fork);
    let everywhere = latest_common(&m, &o)
        .iter()
        .all(|state| since_fork(state) == verdict);
    if let Some(relation) = verdict.filter(|_| everywhere) {
        return plain(relation);
    }
    Related {
        relation: Relation::BothChanged,
        common: common_states(&m, &o).into_iter().next(),
    }
}

/// The states both lines were in at their fork or after it, newest first: the
/// fork, and any state each came to on its own since.
///
/// Nothing older. Two changed copies are merged over one of these, and a state
/// from before the fork is no ground for that: what one side undid since would
/// read, against it, as never done, and the other side's copy of it would be
/// put back.
///
/// Ranked by the generation both had reached the state by (the earlier of the
/// two), then by name so that both computers put them in the same order.
fn common_states(mine: &Record, other: &Record) -> Vec<Ancestor> {
    let Some(fork) = fork(mine, other) else {
        return Vec::new();
    };
    let theirs = since(other, &fork);
    let mut common: Vec<Ancestor> = since(mine, &fork)
        .into_iter()
        .filter_map(|(fp, generation)| {
            theirs.get(fp).map(|g| Ancestor {
                fp: fp.to_string(),
                generation: generation.min(*g),
                at: String::new(),
            })
        })
        .collect();
    common.sort_by(|a, b| {
        b.generation
            .cmp(&a.generation)
            .then_with(|| a.fp.cmp(&b.fp))
    });
    common
}

/// A state at a generation: a moment of one line.
type Moment = (String, u64);

/// Where a moment stands on a record: on its own line, or taken in from another by the
/// state of the own line of that generation.
#[derive(Clone, Copy)]
enum Stands {
    Own(u64),
    TakenIn(u64),
}

/// Every moment `record` names, and where it stands.
fn stands(record: &Record) -> BTreeMap<Moment, Stands> {
    let mut map: BTreeMap<Moment, Stands> = BTreeMap::new();
    for m in &record.merged {
        let slot = map
            .entry((m.fp.clone(), m.generation))
            .or_insert(Stands::TakenIn(m.into));
        if let Stands::TakenIn(into) = slot {
            *into = (*into).min(m.into);
        }
    }
    for (fp, generation) in record.own_occurrences() {
        map.insert((fp.to_string(), generation), Stands::Own(generation));
    }
    map
}

/// Whether the record `map` was made of ([`stands`]) shows `p` to be behind `q`. `false`
/// when it does not name both.
fn behind(map: &BTreeMap<Moment, Stands>, p: &Moment, q: &Moment) -> bool {
    match (map.get(p), map.get(q)) {
        (Some(Stands::Own(a)), Some(Stands::Own(b))) => a < b,
        (Some(Stands::TakenIn(into)), Some(Stands::Own(b))) => b >= into,
        _ => false,
    }
}

/// Whether `latest`, the latest states `mine` and `other` are seen to have in common
/// ([`latest_common`]), are all of them, whatever the two records have forgotten.
///
/// A state both went through can be missing from what they have in common because one
/// of them forgot it, or both did. It matters only when it is behind none of `latest`.
/// So, of each record:
/// - when one of `latest` is on its own line, at or after every state of that line
///   it forgot and every merge that brought one it forgot, all it forgot is
///   behind that one, or is it;
/// - otherwise a state the other names, that it does not and could have forgotten (by
///   its generation), and that is behind none of `latest`, may be one. But not a state
///   the other was in after the two parted by one being written as a copy of the other
///   ([`parted_by_copying`]): this line was never in it. Nor one the other shows to come
///   after a state both name that all this one forgot is behind.
///
/// And a state both forgot is behind one of `latest` as soon as one record shows all it
/// forgot to be.
fn latest_is_whole(mine: &Record, other: &Record, latest: &[Ancestor]) -> bool {
    let latest: Vec<Moment> = latest
        .iter()
        .map(|a| (a.fp.clone(), a.generation))
        .collect();
    let maps = (stands(mine), stands(other));
    let all_behind = |record: &Record, map: &BTreeMap<Moment, Stands>| {
        latest.iter().any(|n| {
            matches!(map.get(n), Some(Stands::Own(at))
                if after_all_forgotten(record, *at))
        })
    };
    let may_name_one = |names: &BTreeMap<Moment, Stands>, record: &Record, map: &_| {
        let map: &BTreeMap<Moment, Stands> = map;
        // From which generation on the other's own line comes after a state both name
        // that all this one forgot is behind.
        let known_from = map
            .iter()
            .filter(
                |(_, stand)| matches!(stand, Stands::Own(at) if after_all_forgotten(record, *at)),
            )
            .filter_map(|(moment, _)| match names.get(moment)? {
                Stands::Own(at) => Some(at.saturating_add(1)),
                Stands::TakenIn(into) => Some(*into),
            })
            .min();
        names.iter().any(|(state, stand)| {
            let own_after_the_copy = || {
                matches!(stand, Stands::Own(_))
                    && latest
                        .iter()
                        .any(|n| state.1 > n.1 && parted_by_copying(mine, other, n))
            };
            let own_since_known =
                matches!(stand, Stands::Own(at) if known_from.is_some_and(|from| *at >= from));
            !map.contains_key(state)
                && !own_since_known
                && !latest.iter().any(|n| behind(names, state, n))
                && (state.1 <= record.forgotten.taken_in
                    || (state.1 <= record.forgotten.own && !own_after_the_copy()))
        })
    };
    let (m, o) = (all_behind(mine, &maps.0), all_behind(other, &maps.1));
    (m || !may_name_one(&maps.1, mine, &maps.0))
        && (o || !may_name_one(&maps.0, other, &maps.1))
        && (m || o || mine.forgotten.is_none() || other.forgotten.is_none())
}

/// Whether every state `record` does not name is behind the one its own line was in at
/// generation `at`, or is that one.
fn after_all_forgotten(record: &Record, at: u64) -> bool {
    record.forgotten.own <= at && record.forgotten.into <= at
}

/// Whether one of the two files was written as a copy of the other at `state`, and the
/// other was not that copy: both mark it, one alone as the copy it was written as. The
/// two were not one file since, so no state of one's own line after it is of the
/// other's.
fn parted_by_copying(mine: &Record, other: &Record, state: &Moment) -> bool {
    let written_as_copy = |record: &Record| {
        record
            .shared
            .iter()
            .find(|s| s.fp == state.0 && s.generation == state.1)
            .map(|s| s.copy || s.settled)
    };
    matches!(
        (written_as_copy(mine), written_as_copy(other)),
        (Some(a), Some(b)) if a != b
    )
}

/// The states both records hold that neither shows to be behind another one
/// both hold: the latest things the two lines have in common.
///
/// Two copies of one line have one: where they parted. Two files that each
/// took the other's line in (the same two files merged on two computers) have
/// two, the two files merged, and neither is behind the other: each file went
/// through both. Compared against one of them alone, whatever one merge
/// decided for the other one's version would read as a change only that merge
/// made, and be taken without a word.
///
/// A state is behind another when one record shows it: both on that record's
/// own line, the earlier generation behind; or the one taken in from another
/// line and the other on the own line at or after the merge that took it in.
/// Newest generation first, then by name.
fn latest_common(mine: &Record, other: &Record) -> Vec<Ancestor> {
    let (m, o) = (stands(mine), stands(other));
    let common: Vec<&Moment> = m.keys().filter(|k| o.contains_key(*k)).collect();
    // What one line holds on its own line, newest first: a state behind any
    // of these is behind the newest of them it is behind, so one pass over
    // the candidates in that order finds the latest without comparing every
    // two.
    let mut latest: Vec<&Moment> = Vec::new();
    let mut by_generation = common.clone();
    by_generation.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for p in by_generation {
        let covered = latest
            .iter()
            .any(|q| *q != p && (behind(&m, p, q) || behind(&o, p, q)));
        if !covered {
            latest.push(p);
        }
    }
    // One found first may still be behind one found after it (taken in here,
    // on the own line there).
    let kept: Vec<&Moment> = latest
        .iter()
        .filter(|p| {
            !latest
                .iter()
                .any(|q| q != *p && (behind(&m, p, q) || behind(&o, p, q)))
        })
        .copied()
        .collect();
    kept.into_iter()
        .map(|(fp, generation)| Ancestor {
            fp: fp.clone(),
            generation: *generation,
            at: String::new(),
        })
        .collect()
}

// ─────────────────────────────────────────────────────────────────────────────
// The base two changed copies are merged over
// ─────────────────────────────────────────────────────────────────────────────

/// What two copies that both changed can be compared against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseKind {
    /// A snapshot of a state both went through: every list and every text.
    Snapshot,
    /// No snapshot. Some texts have a version both histories recorded.
    TextHistory,
    /// Nothing.
    None,
}

/// Which of the two copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Mine,
    Other,
}

/// A text, by what survives a save and a load: its item and the kind of text
/// (`skrib_format::prose_kind`).
pub type TextKey = (uuid::Uuid, String);

/// The version of one text both histories recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextBase {
    /// When it was recorded, as both logs say it.
    pub at: String,
    pub hash: String,
    pub text: String,
}

/// The snapshot two copies are compared against.
#[derive(Debug, Clone, PartialEq)]
pub struct BaseSnapshot {
    /// The state it is of.
    pub state: Ancestor,
    /// The copy it was read from.
    pub from: Side,
    pub snapshot: Snapshot,
    /// The texts it names, by hash, from both copies' pins and histories. One it
    /// names and this lacks has no base.
    pub texts: BTreeMap<String, String>,
}

/// What one file's own line went through since the two files were in one state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineSince {
    /// The latest of [`Base::latest`] this line was itself in, if any.
    pub common: Option<Ancestor>,
    /// Whether another file may have been brought into this one since.
    pub merged: bool,
    /// Whether it was saved since by a build that keeps no record.
    pub unrecorded: bool,
    /// Whether another file may have been brought into it before such a save.
    pub merged_then_unrecorded: bool,
}

impl LineSince {
    fn of(record: &Record, latest: &[Ancestor]) -> Self {
        let common = latest
            .iter()
            .filter(|a| {
                record
                    .own_occurrences()
                    .any(|(fp, generation)| fp == a.fp && generation == a.generation)
            })
            .max_by_key(|a| a.generation)
            .cloned();
        let at = common.as_ref().map_or(0, |a| a.generation);
        let merges = || {
            std::iter::once(record.forgotten.into)
                .chain(record.merged.iter().map(|m| m.into))
                .filter(|into| *into > at)
        };
        Self {
            merged: merges().next().is_some(),
            unrecorded: record.forgotten.unrecorded > at,
            // Of the merges no longer listed only the latest is known: others may have
            // come before it.
            merged_then_unrecorded: record.forgotten.unrecorded > at
                && merges().any(|into| {
                    into <= record.forgotten.unrecorded || into == record.forgotten.into
                }),
            common,
        }
    }
}

/// [`base`]'s answer: what each of the three tiers has to work with.
#[derive(Debug, Clone, PartialEq)]
pub struct Base {
    pub kind: BaseKind,
    /// The newest state both copies were in since they were one line, with or
    /// without a snapshot.
    pub newest_common: Option<Ancestor>,
    /// The latest states the two files have in common, none behind another, whether or
    /// not their snapshots are left ([`latest_common`]). Empty for two projects, or when
    /// nothing on record is common.
    pub latest: Vec<Ancestor>,
    /// Whether [`Self::latest`] is known to be all of them. `false` when one of the
    /// records may have forgotten another ([`latest_is_whole`]): nothing may then be
    /// counted from a single state.
    pub latest_is_whole: bool,
    /// What the line of each file, this project's then the copy's, went through since
    /// the latest state in common that is on it.
    pub since: [LineSince; 2],
    /// Tier 1: the snapshot of that state, when either file has it. Never one of an
    /// earlier state: what one side undid between the two would read as never done,
    /// and the other side's copy of it would be put back.
    pub snapshot: Option<BaseSnapshot>,
    /// The other states the two files have in common that are not behind
    /// [`Self::snapshot`]'s, each with its snapshot: two files that each took
    /// the other's line in have two common states, and what is merged over
    /// one must hold over the other. Empty for two copies of one line.
    pub also: Vec<BaseSnapshot>,
    /// With no [`Self::snapshot`], those of earlier states both files name, the newest
    /// first. What happened between one of these and the newest state in common is
    /// unknown, so none is a base. They say one thing: a row one of them holds, and
    /// one file no longer does, was removed there and not added by the other.
    pub before: Vec<BaseSnapshot>,
    /// Tier 2: for each text, the version it had when the lines parted, where
    /// the two histories still show which it was ([`text_bases`]). Filled
    /// whether or not there is a snapshot, so that a text the snapshot lacks
    /// can still have a base.
    pub texts: BTreeMap<TextKey, TextBase>,
}

impl Base {
    /// The one state the two files have in common that nothing else they share is
    /// after, when the records prove it the only one: what one changed since and what
    /// the other did are then apart. It is [`Self::newest_common`]: where both came to
    /// one content on their own since they parted, that later state.
    pub fn only_common(&self) -> Option<&Ancestor> {
        if self.latest.len() != 1 || !self.latest_is_whole {
            return None;
        }
        self.newest_common.as_ref()
    }
}

/// Whether `other` holds no state of a writer's that `mine` has not been through:
/// `other`'s present state is one `mine` absorbed, or was made by a merge of two
/// states `mine` absorbed (the state `other` was in before it, and the head of the
/// file it took in), with nothing saved over it since. A merge writes no words of its
/// own, so what `other` holds of a writer's work, `mine` holds as well.
///
/// A state `mine` absorbed is one on its own line ([`Record::own_occurrences`]), or the
/// head a merge on its own line took in: of the states that merge took in, the latest.
/// The states taken in beside that head (the other file's earlier states, which its
/// head may have taken words out of) are not: `mine` was never in them.
///
/// Two files holding the same content hold nothing new of each other. Otherwise
/// `false` whenever the records do not say so: a file with no record, a present state
/// a save made, a parent `mine` did not absorb (or whose mention its capped lists
/// dropped). `mine_fp` and `other_fp` are their [`state_fingerprint`]s.
pub fn only_merged_since(
    mine: &WorkBundle,
    mine_fp: &str,
    other: &WorkBundle,
    other_fp: &str,
) -> bool {
    // The same content: nothing in one the other lacks, whatever the records say (a
    // merge that changed nothing moves a line on to the state it was in).
    if mine_fp == other_fp {
        return true;
    }
    if mine.lineage.record.is_none() || other.lineage.record.is_none() {
        return false;
    }
    let (m, o) = lines(&Copy::of(mine, mine_fp), &Copy::of(other, other_fp));
    let mut absorbed: BTreeSet<(&str, u64)> = m.own_occurrences().collect();
    let own: BTreeSet<u64> = absorbed.iter().map(|(_, generation)| *generation).collect();
    for into in own {
        if let Some(head) = taken_head(&m, into) {
            absorbed.insert((head.fp.as_str(), head.generation));
        }
    }
    let held = |fp: &str, generation: u64| absorbed.contains(&(fp, generation));
    if held(&o.head.fp, o.head.generation) {
        return true;
    }
    let made = o.head.generation;
    let Some(taken) = taken_head(&o, made) else {
        return false;
    };
    let Some(before) = o.ancestry.last().filter(|a| a.generation < made) else {
        return false;
    };
    held(&before.fp, before.generation) && held(&taken.fp, taken.generation)
}

/// The head of the file `record`'s line took in by the merge that made its state of
/// generation `into`: of the states that merge took in, the latest (a head is one
/// generation past everything its record knew). `None` when no merge made it, or when
/// the head may be gone: once a merge's states start to go ([`Record::hold_to`]), one a
/// mark names is kept past them, and may be an earlier state than the head.
fn taken_head(record: &Record, into: u64) -> Option<&Merged> {
    let marked = |m: &Merged| {
        record
            .shared
            .iter()
            .any(|s| s.fp == m.fp && s.generation == m.generation)
    };
    record
        .merged
        .iter()
        .filter(|s| s.into == into)
        .max_by_key(|s| s.generation)
        .filter(|head| into > record.forgotten.into || !marked(head))
}

/// What `mine` and `other`, two bundles as read, can be compared against.
///
/// `mine_fp` and `other_fp` are their [`state_fingerprint`]s.
pub fn base(mine: &WorkBundle, mine_fp: &str, other: &WorkBundle, other_fp: &str) -> Base {
    let (m, o) = lines(&Copy::of(mine, mine_fp), &Copy::of(other, other_fp));
    let same_project = !mine.manifest.work.unique_id.is_empty()
        && mine.manifest.work.unique_id == other.manifest.work.unique_id;
    let common = if same_project {
        common_states(&m, &o)
    } else {
        Vec::new()
    };
    let snapshot_of = |state: &Ancestor| -> Option<BaseSnapshot> {
        let (from, snapshot) = mine
            .lineage
            .snapshot(&state.fp)
            .map(|s| (Side::Mine, s))
            .or_else(|| other.lineage.snapshot(&state.fp).map(|s| (Side::Other, s)))?;
        let mut texts = BTreeMap::new();
        for hash in snapshot.text_hashes() {
            // A text is what its name says or it is not the base: a blob is
            // found by its file's name, and a file can hold anything.
            let found = [mine, other]
                .into_iter()
                .flat_map(|b| [b.lineage.texts.get(&hash), b.history.blobs.get(&hash)])
                .flatten()
                .find(|text| text_hash(text) == hash);
            if let Some(text) = found {
                texts.insert(hash, text.clone());
            }
        }
        Some(BaseSnapshot {
            state: state.clone(),
            from,
            snapshot,
            texts,
        })
    };
    let latest = if same_project {
        latest_common(&m, &o)
    } else {
        Vec::new()
    };
    let whole_latest = latest_is_whole(&m, &o, &latest);
    // The snapshots of the states both files name, for when none is a base.
    let earlier = || -> Vec<BaseSnapshot> {
        if !same_project {
            return Vec::new();
        }
        let theirs: BTreeSet<(&str, u64)> = o.occurrences().collect();
        let mut states: Vec<Ancestor> = m
            .occurrences()
            .filter(|moment| theirs.contains(moment))
            .map(|(fp, generation)| Ancestor {
                fp: fp.to_string(),
                generation,
                at: String::new(),
            })
            .collect();
        states.sort_by(|a, b| {
            b.generation
                .cmp(&a.generation)
                .then_with(|| a.fp.cmp(&b.fp))
        });
        let mut seen = BTreeSet::new();
        states.retain(|state| seen.insert(state.fp.clone()));
        states.iter().filter_map(&snapshot_of).collect()
    };
    let lines_since = [&m, &o].map(|record| LineSince::of(record, &latest));
    if latest.len() > 1 {
        // Each file went through every one of these. All of them are the
        // base, or there is none: one alone would take one merge's answers
        // for changes.
        let mut all: Vec<BaseSnapshot> = latest.iter().filter_map(&snapshot_of).collect();
        // A state both came to since, with no snapshot, is after them all.
        let whole = all.len() == latest.len()
            && common
                .first()
                .is_none_or(|newest| all.iter().any(|s| s.state.fp == newest.fp));
        let (snapshot, also, before) = if whole {
            let first = all.remove(0);
            (Some(first), all, Vec::new())
        } else {
            (None, Vec::new(), earlier())
        };
        return Base {
            kind: if whole {
                BaseKind::Snapshot
            } else {
                BaseKind::None
            },
            newest_common: latest.first().cloned(),
            latest,
            latest_is_whole: whole_latest,
            since: lines_since,
            snapshot,
            also,
            before,
            texts: BTreeMap::new(),
        };
    }
    let newest = common.first();
    let snapshot = newest.and_then(&snapshot_of);
    let before = if snapshot.is_none() {
        earlier()
    } else {
        Vec::new()
    };
    let texts = if same_project {
        let fork = fork(&m, &o);
        // The newest state in common, at the generation `line` has it at.
        let on = |line: &Record| -> Option<Ancestor> {
            let (newest, fork) = (newest?, fork.as_ref()?);
            let generation = *since(line, fork).get(newest.fp.as_str())?;
            Some(Ancestor {
                generation,
                ..newest.clone()
            })
        };
        let sides = [(&m, &mine.history), (&o, &other.history)];
        let [after_mine, after_other] = sides.map(|(line, _)| -> BTreeSet<String> {
            on(line)
                .iter()
                .flat_map(|state| line.moments_after(state))
                .map(str::to_string)
                .collect()
        });
        let mut texts = text_bases(&mine.history, &other.history, &after_mine, &after_other);
        // The two may have come to that state apart, by saves of their own: what either
        // log says the text was in it is then its base. The state's name covers every
        // text, so of two logs that disagree one is wrong, and nothing says which.
        if !before.is_empty() {
            let [held_mine, held_other] = sides.map(|(line, log)| {
                on(line).map_or_else(BTreeMap::new, |state| texts_held_at(line, log, &state))
            });
            let agreed = |(key, text): &(&TextKey, &TextBase)| {
                [&held_mine, &held_other]
                    .iter()
                    .all(|held| held.get(*key).is_none_or(|there| there.hash == text.hash))
            };
            for (key, text) in held_mine.iter().chain(&held_other).filter(agreed) {
                texts.entry(key.clone()).or_insert_with(|| text.clone());
            }
        }
        texts
    } else {
        BTreeMap::new()
    };
    let kind = if snapshot.is_some() {
        BaseKind::Snapshot
    } else if !texts.is_empty() {
        BaseKind::TextHistory
    } else {
        BaseKind::None
    };
    Base {
        kind,
        newest_common: common.into_iter().next(),
        latest,
        latest_is_whole: whole_latest,
        since: lines_since,
        snapshot,
        also: Vec::new(),
        before,
        texts,
    }
}

/// What each text of `log`, the log of `record`'s own file, was in the state `state` of
/// that file's line: the version its last save up to `state` recorded, when nothing can
/// have come between. That is when every later version is one a save made after
/// `state`; when the log, in the order of its moments, holds too few of those for
/// thinning to have taken one away ([`text_bases`]); and when no save went unrecorded
/// since. Not a text one save recorded two versions of, as a merge does of one it
/// leaves out, nor one whose moment a later state of the line has too: that save may be
/// the one that recorded it.
///
/// Nothing at all for a state a merge took in: this file was never in it, and its own
/// saves of a lower generation are on another branch.
fn texts_held_at(
    record: &Record,
    log: &HistoryLog,
    state: &Ancestor,
) -> BTreeMap<TextKey, TextBase> {
    if !matches!(record.follows_from(state), Some((_, true))) {
        return BTreeMap::new();
    }
    let after = record.moments_after(state);
    // The moments of this line's saves, with their generations: those up to `state`,
    // and those since.
    let (until, since): (BTreeMap<&str, u64>, BTreeMap<&str, u64>) = record
        .ancestry
        .iter()
        .map(|a| (a.at.as_str(), a.generation))
        .chain([(record.head.at.as_str(), record.head.generation)])
        .filter(|(at, _)| !at.is_empty())
        .partition(|(_, generation)| *generation <= state.generation);
    let mut out = BTreeMap::new();
    for (key, versions) in own_versions(log) {
        let later = versions
            .iter()
            .rev()
            .take_while(|e| after.contains(e.at.as_str()))
            .count();
        let (held, _) = versions.split_at(versions.len() - later);
        let Some(e) = held.last() else {
            continue;
        };
        let recorded = until
            .get(e.at.as_str())
            .is_some_and(|generation| record.forgotten.unrecorded <= *generation);
        let one_of_two = held.iter().any(|v| v.at == e.at && v.hash != e.hash);
        if !recorded
            || since.contains_key(e.at.as_str())
            || one_of_two
            || later >= crate::history::DEFAULT_MIN_KEEP as usize
            || !in_order(&versions)
        {
            continue;
        }
        if let Some(text) = log.blobs.get(&e.hash).filter(|t| text_hash(t) == e.hash) {
            out.insert(
                key,
                TextBase {
                    at: e.at.clone(),
                    hash: e.hash.clone(),
                    text: text.clone(),
                },
            );
        }
    }
    out
}

/// The versions of each text a file recorded itself, in the order of its log. One
/// recorded on another line was never held by the file whose log keeps it.
fn own_versions(log: &HistoryLog) -> BTreeMap<TextKey, Vec<crate::history::HistoryEntry>> {
    let mut out: BTreeMap<TextKey, Vec<crate::history::HistoryEntry>> = BTreeMap::new();
    for e in log.entries.iter().filter(|e| !e.another_line) {
        if let Some(kind) = crate::slug::prose_kind(&e.role) {
            out.entry((e.item_uid, kind.to_string()))
                .or_default()
                .push(e.clone());
        }
    }
    out
}

/// Whether `versions`, one text's in one log, are in the order of their moments: the
/// order thinning counts the newest in.
fn in_order(versions: &[crate::history::HistoryEntry]) -> bool {
    let mut last = None;
    versions.iter().all(|e| {
        let Some(at) = instant(&e.at) else {
            return false;
        };
        let ordered = last.is_none_or(|last| last <= at);
        last = Some(at);
        ordered
    })
}

fn instant(at: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(at)
        .ok()
        .map(|t| t.with_timezone(&chrono::Utc))
}

/// For each text, the version it had when the two lines parted, when the two
/// logs still show which it was.
///
/// The candidate is the newest version both logs recorded with the same moment
/// and the same hash. That moment is compared as written, never read as a time:
/// it is a name two logs share because one was copied from the other, and a
/// clock that was wrong when it was written is wrong in both.
///
/// A shared version is not by that alone the version at the parting. Each log
/// is thinned on its own, so the last version before the parting may have gone
/// from one of them, and the newest the two still share is then an older one.
/// Taken as the base, it would bring back as a change of one side what both
/// had before they parted: the rule [`common_states`] keeps for states, a
/// state from before the fork is no base, holds for a text too. So the
/// candidate stands only when one log shows that nothing came between it and
/// the parting:
///
/// - a log in which it is the text's newest version has not changed the text
///   since, and thinning never removes the newest version of a text;
/// - otherwise every later version, in either log, has to be one a save made
///   after the parting, and one log, in which the text's versions are in the
///   order of their moments, must hold fewer than
///   [`crate::history::DEFAULT_MIN_KEEP`] of them: thinning keeps that many of
///   the newest versions of a text whatever their age, so that log cannot have
///   lost a version from before the parting.
///
/// A version is one a save made after the parting when its moment is, letter
/// for letter, the moment of a state that came to its line after the fork
/// (`mine_after`, `other_after`: [`Record::moments_after`]). A save stamps the
/// state it writes and the versions it records with one moment, so the moment
/// is there a name the record and the log share, and which side of the fork a
/// state is on is a matter of generations. No moment is compared with another
/// as a time to accept a base. A version whose moment no state has (a record
/// from before states had moments, a save that recorded no history) is not
/// known to be from after the parting.
///
/// A text that passes neither test is left out: it has no base, which costs a
/// comparison its third side and never invents a change. Moments are read as
/// times in one place, to see that a log is in the order thinning counts in,
/// and a clock that was wrong can there only make the test refuse. What a
/// wrong clock could still do is give a save before the parting the very
/// moment, to the nanosecond, of a state after it.
pub fn text_bases(
    mine: &HistoryLog,
    other: &HistoryLog,
    mine_after: &BTreeSet<String>,
    other_after: &BTreeSet<String>,
) -> BTreeMap<TextKey, TextBase> {
    type Entry = crate::history::HistoryEntry;
    let kept_whatever_their_age = crate::history::DEFAULT_MIN_KEEP as usize;
    let theirs = own_versions(other);
    let mut out: BTreeMap<TextKey, TextBase> = BTreeMap::new();
    for (key, versions) in own_versions(mine) {
        let Some(their_versions) = theirs.get(&key) else {
            continue;
        };
        // The newest version both logs name, and where it stands in each.
        let same = |a: &Entry, b: &Entry| a.at == b.at && a.hash == b.hash;
        let Some((at_mine, at_theirs)) = versions.iter().enumerate().rev().find_map(|(i, e)| {
            let j = their_versions.iter().rposition(|theirs| same(e, theirs))?;
            Some((i, j))
        }) else {
            continue;
        };
        let (later_mine, later_theirs) =
            (&versions[at_mine + 1..], &their_versions[at_theirs + 1..]);
        let untouched_on_one_side = later_mine.is_empty() || later_theirs.is_empty();
        let nothing_lost_before_the_parting = later_mine.iter().all(|e| mine_after.contains(&e.at))
            && later_theirs.iter().all(|e| other_after.contains(&e.at))
            && ((later_mine.len() < kept_whatever_their_age && in_order(&versions))
                || (later_theirs.len() < kept_whatever_their_age && in_order(their_versions)));
        if !(untouched_on_one_side || nothing_lost_before_the_parting) {
            continue;
        }
        let e = &versions[at_mine];
        // A text is what its name says or it is not the base.
        let Some(text) = [mine, other]
            .into_iter()
            .filter_map(|log| log.blobs.get(&e.hash))
            .find(|text| text_hash(text) == e.hash)
        else {
            continue;
        };
        out.insert(
            key,
            TextBase {
                at: e.at.clone(),
                hash: e.hash.clone(),
                text: text.clone(),
            },
        );
    }
    out
}

// ─────────────────────────────────────────────────────────────────────────────
// How much differs
// ─────────────────────────────────────────────────────────────────────────────

/// What a state holds, keyed by what survives a save and a load: each text's
/// hash by item and kind, each item's own fields as one digest by its uid.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Outline {
    pub texts: BTreeMap<TextKey, String>,
    pub items: BTreeMap<uuid::Uuid, String>,
}

/// How much of one [`Outline`] is not as in another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Differences {
    /// Texts added, removed or reading differently.
    pub texts: u64,
    /// Items added, removed, or with a field of their own changed (a title, a
    /// status, a tag, the binder they are in, being in the trash).
    pub items: u64,
}

impl Outline {
    /// The outline of the state `bundle` holds.
    pub fn of(bundle: &WorkBundle) -> Self {
        Self::of_snapshot(&Snapshot::of(bundle))
    }

    /// The outline of a past state.
    pub fn of_snapshot(s: &Snapshot) -> Self {
        let by_id = |pairs: Vec<(u64, String)>| -> BTreeMap<u64, String> {
            let mut map = BTreeMap::new();
            for (id, name) in pairs {
                map.entry(id).or_insert(name);
            }
            map
        };
        let tags = by_id(
            s.tags
                .iter()
                .map(|t| (t.file_id, t.uid.to_string()))
                .collect(),
        );
        let statuses = by_id(
            s.statuses
                .iter()
                .map(|t| (t.file_id, t.uid.to_string()))
                .collect(),
        );
        let assets = by_id(
            s.assets
                .iter()
                .map(|a| (a.file_id, a.content_hash.clone()))
                .collect(),
        );
        let resources = by_id(
            s.resources
                .iter()
                .map(|r| (r.file_id, r.uid.to_string()))
                .collect(),
        );
        let items = by_id(
            s.binders
                .iter()
                .flat_map(|b| &b.items)
                .map(|i| (i.item.file_id, i.item.uid.to_string()))
                .collect(),
        );
        let named = |ids: &[u64], names: &BTreeMap<u64, String>, sorted: bool| -> Vec<String> {
            let mut out: Vec<String> = ids.iter().filter_map(|id| names.get(id).cloned()).collect();
            if sorted {
                out.sort();
            }
            out
        };
        let one = |id: Option<u64>, names: &BTreeMap<u64, String>| -> Option<String> {
            id.and_then(|id| names.get(&id).cloned())
        };

        let mut out = Outline::default();
        for b in &s.binders {
            for i in &b.items {
                let it = &i.item;
                for pr in &it.prose_refs {
                    let (Some(kind), Some(hash)) =
                        (crate::slug::prose_kind(&pr.role), i.prose.get(&pr.file_id))
                    else {
                        continue;
                    };
                    out.texts.insert((it.uid, kind.to_string()), hash.clone());
                }
                // The item's own fields, with every reference restated as what it
                // names: a `file_id` is another number after each load.
                let mut own = it.clone();
                own.file_id = 0;
                own.created_at.clear();
                own.updated_at.clear();
                own.status_id = None;
                own.cover_id = None;
                own.resource_ids.clear();
                own.reference_ids.clear();
                own.point_of_view_ids.clear();
                own.book_ids.clear();
                own.tag_ids.clear();
                own.prose_refs.clear();
                for c in &mut own.inline_contents {
                    c.file_id = 0;
                    c.uid = uuid::Uuid::nil();
                    c.created_at.clear();
                    c.updated_at.clear();
                }
                let card = (
                    &own,
                    b.binder.uid,
                    one(it.status_id, &statuses),
                    one(it.cover_id, &assets),
                    named(&it.resource_ids, &resources, true),
                    named(&it.reference_ids, &items, true),
                    named(&it.point_of_view_ids, &items, true),
                    named(&it.book_ids, &items, true),
                    named(&it.tag_ids, &tags, true),
                );
                let repr = ron::ser::to_string(&card).unwrap_or_else(|_| format!("{card:?}"));
                out.items.insert(it.uid, text_hash(&repr));
            }
        }
        out
    }

    /// How much of `self` is not as in `base`.
    pub fn differences(&self, base: &Outline) -> Differences {
        fn count<K: Ord, V: PartialEq>(a: &BTreeMap<K, V>, b: &BTreeMap<K, V>) -> u64 {
            let changed = a.iter().filter(|(k, v)| b.get(*k) != Some(*v)).count();
            let gone = b.keys().filter(|k| !a.contains_key(*k)).count();
            (changed + gone) as u64
        }
        Differences {
            texts: count(&self.texts, &base.texts),
            items: count(&self.items, &base.items),
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Reading it off a file
// ─────────────────────────────────────────────────────────────────────────────

/// What `lineage.ron`'s text is.
enum Parsed {
    Record(Record),
    /// Of a later layout, or named by a later scheme: carried as found.
    Later(String),
    /// Named by an earlier scheme: its names mean nothing now, and neither do
    /// its snapshots'.
    Earlier,
    /// Nothing this build can use.
    Damaged,
}

fn parse_record(text: &str) -> Parsed {
    let header = || match ron::from_str::<RecordHeader>(text) {
        Ok(h) if h.version > VERSION || h.scheme > NAMING_SCHEME => Parsed::Later(text.to_string()),
        _ => Parsed::Damaged,
    };
    match ron::from_str::<Record>(text) {
        Ok(record) if record.version > VERSION || record.scheme > NAMING_SCHEME => header(),
        Ok(record) if record.scheme < NAMING_SCHEME => Parsed::Earlier,
        Ok(record) if is_fp(&record.head.fp) => Parsed::Record(record),
        Ok(_) => Parsed::Damaged,
        Err(_) => header(),
    }
}

/// Put together what was read: `record` is `lineage.ron`'s text, `snapshot`
/// reads one snapshot file by its state, `pins` the list of texts beside it,
/// `text` one history blob by its hash.
fn assemble(
    record: Option<String>,
    listed: Vec<String>,
    mut snapshot: impl FnMut(&str) -> Option<String>,
    mut pins: impl FnMut(&str) -> Option<String>,
    mut text: impl FnMut(&str) -> Option<String>,
) -> Lineage {
    // A record names its snapshots. With none this build reads (a later one, a
    // damaged one, none at all) every snapshot file found is kept, since
    // nothing says which are wanted: a later build still wants its own, and a
    // record lost is no reason to lose the states that were kept with it.
    let had_one = record.is_some();
    let (record, unread_record, wanted) = match record.as_deref().map(parse_record) {
        Some(Parsed::Record(r)) => {
            let wanted = r.snapshots.iter().map(|s| s.fp.clone()).collect();
            (Some(r), None, wanted)
        }
        Some(Parsed::Later(text)) => (None, Some(text), listed),
        Some(Parsed::Earlier) => (None, None, Vec::new()),
        Some(Parsed::Damaged) | None => (None, None, listed),
    };
    let mut lineage = Lineage {
        lost: had_one && record.is_none() && unread_record.is_none(),
        record,
        unread_record,
        ..Default::default()
    };
    for fp in wanted.into_iter().filter(|fp| is_fp(fp)) {
        let Some(file) = snapshot(&fp) else {
            continue;
        };
        let named: BTreeSet<String> = match pins(&fp) {
            Some(list) => list
                .lines()
                .map(str::trim)
                .filter(|h| is_text_hash(h))
                .map(str::to_string)
                .collect(),
            None => snapshot_texts(&file).into_iter().collect(),
        };
        lineage.pins.insert(fp.clone(), named);
        lineage.snapshots.insert(fp, file);
    }
    for hash in lineage.named_texts() {
        // Only a text that hashes to its name: the name is the file's, and a
        // file can hold anything. Then admitted as the history's own reader
        // admits it: these are the same blobs, and a reader of the base parses
        // them.
        if let Some(t) = text(&hash)
            && text_hash(&t) == hash
            && let Ok(t) = crate::djot_depth::admit(t)
        {
            lineage.texts.insert(hash, t);
        }
    }
    if let Some(record) = &mut lineage.record {
        record
            .snapshots
            .retain(|s| lineage.snapshots.contains_key(&s.fp));
    }
    lineage
}

/// A snapshot file larger than this is not one of ours.
const MAX_SNAPSHOT_LEN: u64 = 64 * 1024 * 1024;

/// The lineage of the folder project at `root`. A file reached through a
/// symbolic link is left out, as the history's reader leaves it out.
pub(crate) fn load_folder(root: &std::path::Path) -> Lineage {
    let own = |path: &std::path::Path| -> Option<String> {
        if crate::media::passes_through_link(root, path) {
            eprintln!(
                "skrib: ignoring {}: it is a link, not a file of the project",
                path.display()
            );
            return None;
        }
        let len = std::fs::symlink_metadata(path).ok()?.len();
        if len > MAX_SNAPSHOT_LEN {
            return None;
        }
        std::fs::read_to_string(path).ok()
    };
    let listed: Vec<String> = std::fs::read_dir(root.join(LINEAGE_DIR))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            Some(name.strip_suffix(".ron")?.to_string())
        })
        .collect();
    assemble(
        own(&root.join(LINEAGE_FILE)),
        listed,
        |fp| own(&root.join(snapshot_relpath(fp))),
        |fp| own(&root.join(pins_relpath(fp))),
        |hash| own(&root.join(blob_relpath(hash))),
    )
}

fn load_zip(path: &std::path::Path) -> Lineage {
    let Ok(file) = std::fs::File::open(path) else {
        return Lineage::default();
    };
    // Members of an untrusted archive, read under the same guard as the rest.
    let Ok((archive, guard)) = crate::zip_guard::ZipGuard::open(crate::zip_io::LIMITS, file) else {
        return Lineage::default();
    };
    let prefix = format!("{LINEAGE_DIR}/");
    let listed: Vec<String> = archive
        .file_names()
        .filter_map(Result::ok)
        .filter_map(|n| {
            let name = n.strip_prefix(&prefix)?.strip_suffix(".ron")?;
            (!name.contains('/')).then(|| name.to_string())
        })
        .collect();
    let archive = std::cell::RefCell::new(archive);
    let guard = std::cell::RefCell::new(guard);
    let read = |name: &str| -> Option<String> {
        let bytes = guard
            .borrow_mut()
            .read_named(&mut archive.borrow_mut(), name)
            .ok()??;
        String::from_utf8(bytes).ok()
    };
    assemble(
        read(LINEAGE_FILE),
        listed,
        |fp| read(&snapshot_relpath(fp)),
        |fp| read(&pins_relpath(fp)),
        |hash| read(&blob_relpath(hash)),
    )
}

/// Read a project's lineage, without parsing the rest of it.
///
/// What a save carries forward, as [`crate::history::load`] is for the history
/// log: the lineage lives in the file, not in the store, so each save reads it
/// off the project it writes over. A missing, unreadable or legacy project
/// yields an empty lineage: the save then starts one.
pub fn load(path: &str) -> Lineage {
    use crate::shape::{SkribShape, detect_shape, folder_root};
    match detect_shape(path) {
        Ok(SkribShape::ExplodedFolder) => load_folder(&folder_root(path)),
        Ok(SkribShape::ZipFile) => load_zip(std::path::Path::new(path)),
        Ok(SkribShape::LegacySqlite) | Err(_) => Lineage::default(),
    }
}

/// Read a project's record alone: `lineage.ron`, and nothing it names. `None`
/// when the file has none this build reads.
pub fn load_record(path: &str) -> Option<Record> {
    use crate::shape::{SkribShape, detect_shape, folder_root};
    let text = match detect_shape(path).ok()? {
        SkribShape::ExplodedFolder => {
            let root = folder_root(path);
            let file = root.join(LINEAGE_FILE);
            if crate::media::passes_through_link(&root, &file) {
                return None;
            }
            std::fs::read_to_string(file).ok()?
        }
        SkribShape::ZipFile => {
            let file = std::fs::File::open(path).ok()?;
            let (mut archive, mut guard) =
                crate::zip_guard::ZipGuard::open(crate::zip_io::LIMITS, file).ok()?;
            String::from_utf8(guard.read_named(&mut archive, LINEAGE_FILE).ok()??).ok()?
        }
        SkribShape::LegacySqlite => return None,
    };
    match parse_record(&text) {
        Parsed::Record(record) => Some(record),
        _ => None,
    }
}

#[cfg(test)]
#[path = "lineage_tests.rs"]
mod tests;
