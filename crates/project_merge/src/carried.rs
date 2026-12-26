// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The files a project carries for another part of the application.
//!
//! A project file can hold files this crate does not read: it carries them
//! from one save to the next, byte for byte, by their path. When two files of
//! one project both changed such a file, only whoever owns it knows how its
//! two versions go together. That owner registers a [`CarriedMerger`] for the
//! path, or for a folder of paths, and the merge asks it.
//!
//! In this order, for a path at which the two files differ:
//!
//! 1. A change by one side alone is followed, a removal included: the common
//!    state says which side it was.
//! 2. Files each side brings, whose paths cannot stand side by side, are one
//!    question about both, whatever the common state: the project's are kept,
//!    or the copy's, and nothing is written until the writer says which
//!    (`clashes`).
//! 3. When nothing says what the two had in common, a file only one of them
//!    has is kept. When both have it and one is exactly the beginning of the
//!    other, the longer is kept (`settled`), and holds all that the two
//!    versions held. When the common state had the file too, that takes one
//!    thing more: the shorter version must be shown to hold all of the common
//!    one, or it may have been cut. Two common states that do not say the same
//!    of the file say nothing of it.
//! 4. The merger of the path is asked, if it has one.
//! 5. Otherwise it is a conflict the writer sees, named by the path, in which
//!    the project's file stays unless they say otherwise. The copy's file is
//!    then still whole in the copy, which is set aside before anything is
//!    written.

use crate::Side;
use skrib_format::nfd;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock, RwLock};

/// What is known of the version both files started from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarriedBase<'a> {
    /// Nothing says what the two had in common.
    Unknown,
    /// The common state did not have the file.
    Absent,
    /// The common state had a version neither file still has: its blake3, in
    /// hex. A common state keeps each carried file's digest and not its bytes.
    Digest(&'a str),
}

/// The versions of one carried file a merger is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarriedVersions<'a> {
    /// The file's path in the project.
    pub path: &'a str,
    pub base: CarriedBase<'a>,
    /// The project's bytes; `None` when it does not have the file.
    pub mine: Option<&'a [u8]>,
    /// The copy's bytes; `None` when it does not have the file.
    pub other: Option<&'a [u8]>,
}

/// What a merger answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CarriedOutcome {
    /// The two versions go together as these bytes; `None`: the merged
    /// project does not have the file.
    Merged(Option<Vec<u8>>),
    /// They do not: the writer is asked which to keep.
    Conflict,
}

/// A three-way merge of one kind of carried file, supplied by its owner.
///
/// It is asked only when the two files differ at the path in a way the first
/// three rules of this module do not settle, so that a computer that has the
/// merger and one that does not give those files the same answer. It must be
/// pure: the same versions give the same answer, since a merge is computed once
/// to be shown and again to be written.
pub trait CarriedMerger: Send + Sync {
    /// Bring the versions together, or say that they do not go together.
    fn merge(&self, versions: &CarriedVersions<'_>) -> CarriedOutcome;
}

/// Whose version is kept without a question, of a file neither side is known to
/// have left as it was; `None` when it takes a merger or the writer.
///
/// - Nothing is known of the common state and one side alone has the file: that
///   side's. Whether the other never had it or removed it cannot be told, and
///   keeping a file loses nothing.
/// - Both have it and one is exactly the beginning of the other: the longer, a
///   file that only grows having been copied before it was finished. When their
///   common version is known, only if both are shown to have added to it
///   ([`both_grew`]).
///
/// A file one side no longer has, when the common state had it, was removed
/// there and changed on the other side: that stays a question.
pub(crate) fn settled(
    base: CarriedBase<'_>,
    mine: Option<&[u8]>,
    other: Option<&[u8]>,
) -> Option<Side> {
    match (mine, other) {
        (Some(mine), Some(other)) => {
            let (short, long, side) = if mine.len() < other.len() {
                (mine, other, Side::Other)
            } else {
                (other, mine, Side::Mine)
            };
            (long.starts_with(short) && both_grew(base, short)).then_some(side)
        }
        (Some(_), None) if base == CarriedBase::Unknown => Some(Side::Mine),
        (None, Some(_)) if base == CarriedBase::Unknown => Some(Side::Other),
        _ => None,
    }
}

/// Files of the two sides that cannot all be in one project: the project's, and
/// the copy's.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Clash<'a> {
    pub(crate) mine: BTreeSet<&'a str>,
    pub(crate) other: BTreeSet<&'a str>,
}

impl<'a> Clash<'a> {
    /// The first of all its paths, which names it: the same whichever of the two
    /// files is the project.
    pub(crate) fn name(&self) -> &'a str {
        self.mine
            .iter()
            .chain(&self.other)
            .min()
            .expect("a clash has files")
    }
}

/// The files of `mine`, which the project alone has, and of `other`, which the
/// copy alone has, that cannot stand in one folder on every computer: one is a
/// file where another needs a folder, or two spell a name differently that a
/// disk may take for one (by case, or by how an accent is written).
///
/// Keeping both of such a pair would make a project that cannot be written, or
/// that is read back as another one. Files in the way of the same one are in one
/// clash, so that keeping one side's files of it leaves nothing in the way.
///
/// A pair one of the two files holds already is none of this: it was read here
/// with both.
pub(crate) fn clashes<'a>(mine: &[&'a str], other: &[&'a str]) -> Vec<Clash<'a>> {
    /// `path` and each folder above it, and whether it is the file itself.
    fn places(path: &str) -> impl Iterator<Item = (&str, bool)> {
        path.match_indices('/')
            .map(|(at, _)| (&path[..at], false))
            .chain([(path, true)])
    }
    fn folded(name: &str) -> String {
        nfd(&nfd(name).to_lowercase())
    }
    // At each place, by its folded name: the ways it is spelled and used, each
    // with the files of either side that do.
    let mut seen: BTreeMap<String, BTreeMap<(&str, bool), Clash<'a>>> = BTreeMap::new();
    for (paths, side) in [(mine, Side::Mine), (other, Side::Other)] {
        for path in paths {
            for place in places(path) {
                let users = seen
                    .entry(folded(place.0))
                    .or_default()
                    .entry(place)
                    .or_default();
                match side {
                    Side::Mine => users.mine.insert(path),
                    Side::Other => users.other.insert(path),
                };
            }
        }
    }
    let mut found: Vec<Clash<'a>> = Vec::new();
    for ways in seen.into_values() {
        for (way, here) in &ways {
            for (_, there) in ways.iter().filter(|(w, _)| *w != way) {
                if here.mine.is_empty() || there.other.is_empty() {
                    continue;
                }
                let mut clash = Clash {
                    mine: here.mine.clone(),
                    other: there.other.clone(),
                };
                found.retain(|known| {
                    let apart = known.mine.is_disjoint(&clash.mine)
                        && known.other.is_disjoint(&clash.other);
                    if !apart {
                        clash.mine.extend(&known.mine);
                        clash.other.extend(&known.other);
                    }
                    apart
                });
                found.push(clash);
            }
        }
    }
    found.sort_by_key(Clash::name);
    found
}

/// How many of its last line ends the shorter version is looked at by
/// [`both_grew`]: each costs a hash, and a file can be nothing but line ends.
const LINE_ENDS: usize = 64 * 1024;

/// Whether `short`, the beginning of the other version, is known to hold all of
/// the common version, so that both sides only added to it.
///
/// Only the digest of the common version is known. It is shown to be in `short`
/// when it is the digest of nothing at all, or of a beginning of `short` that
/// stops at the end of a line. Whatever cannot be shown may be a cut one side
/// made, which keeping the longer version would silently undo: it is not
/// claimed, and the writer is asked.
///
/// Without a common version there is nothing that could have been cut.
fn both_grew(base: CarriedBase<'_>, short: &[u8]) -> bool {
    let digest = match base {
        CarriedBase::Unknown | CarriedBase::Absent => return true,
        CarriedBase::Digest(digest) => digest,
    };
    let Ok(was) = blake3::Hash::from_hex(digest) else {
        return false;
    };
    if blake3::hash(b"") == was {
        return true;
    }
    let ends = short.iter().filter(|b| **b == b'\n').count();
    let mut hasher = blake3::Hasher::new();
    let mut hashed = 0;
    short
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'\n')
        .skip(ends.saturating_sub(LINE_ENDS))
        .any(|(at, _)| {
            hasher.update(&short[hashed..=at]);
            hashed = at + 1;
            hasher.finalize() == was
        })
}

/// The mergers a merge asks, by path.
#[derive(Clone, Default)]
pub struct Mergers {
    by_prefix: Vec<(String, Arc<dyn CarriedMerger>)>,
}

impl std::fmt::Debug for Mergers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.by_prefix.iter().map(|(prefix, _)| prefix))
            .finish()
    }
}

impl Mergers {
    /// No merger: every path is handled the safe way.
    pub fn none() -> Self {
        Self::default()
    }

    /// Ask `merger` about every path that starts with `prefix` (a whole
    /// path, or a folder with its closing `/`). A later registration of the
    /// same prefix replaces the earlier one.
    pub fn register(&mut self, prefix: &str, merger: Arc<dyn CarriedMerger>) {
        self.by_prefix.retain(|(p, _)| p != prefix);
        self.by_prefix.push((prefix.to_string(), merger));
    }

    /// The merger for `path`: the one registered for the longest prefix of
    /// it.
    pub fn for_path(&self, path: &str) -> Option<&dyn CarriedMerger> {
        self.by_prefix
            .iter()
            .filter(|(prefix, _)| path.starts_with(prefix.as_str()))
            .max_by_key(|(prefix, _)| prefix.len())
            .map(|(_, merger)| merger.as_ref())
    }

    /// The mergers registered for the whole application
    /// ([`register_carried_merger`]), as they are now.
    pub fn registered() -> Self {
        registry().read().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

fn registry() -> &'static RwLock<Mergers> {
    static REGISTRY: OnceLock<RwLock<Mergers>> = OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(Mergers::default()))
}

/// Register `merger`, for the whole application, for every carried path that
/// starts with `prefix`. Called once at start-up by whoever owns those files.
///
/// The returned [`MergerHandle`] takes the merger back when it is dropped. Hold it
/// for as long as the merger should answer: for an application, that is the whole
/// process.
pub fn register_carried_merger(prefix: &str, merger: Arc<dyn CarriedMerger>) -> MergerHandle {
    let replaced = change(|mergers| {
        mergers.register(prefix, merger.clone());
    });
    drop(replaced);
    MergerHandle {
        prefix: prefix.to_string(),
        merger,
    }
}

/// Change the registry, and return what it held before for the caller to drop with
/// the registry no longer held: a merger is somebody else's code, and what it does as
/// it is dropped may come back here.
fn change(with: impl FnOnce(&mut Mergers)) -> Mergers {
    let mut registry = registry().write().unwrap_or_else(|e| e.into_inner());
    let before = registry.clone();
    with(&mut registry);
    before
}

/// Takes its merger back when dropped, and that one only: a merger registered later
/// for the same paths stays.
#[must_use = "the merger answers only as long as this is held"]
pub struct MergerHandle {
    prefix: String,
    merger: Arc<dyn CarriedMerger>,
}

impl Drop for MergerHandle {
    fn drop(&mut self) {
        drop(change(|mergers| {
            mergers
                .by_prefix
                .retain(|(p, m)| *p != self.prefix || !Arc::ptr_eq(m, &self.merger));
        }));
    }
}
