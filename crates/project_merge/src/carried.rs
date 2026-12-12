// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The files a project carries for another part of the application.
//!
//! A project file can hold files this crate does not read: it carries them
//! from one save to the next, byte for byte, by their path. When two files of
//! one project both changed such a file, only whoever owns it knows how its
//! two versions go together. That owner registers a [`CarriedMerger`] for the
//! path, or for a folder of paths, and the merge asks it. A path with no
//! merger is handled the safe way: a change by one side is followed, and two
//! different changes are a conflict the writer sees, named by the path, in
//! which the project's file stays unless they say otherwise. The copy's file
//! is then still whole in the copy, which is set aside before anything is
//! written.

use std::sync::{Arc, OnceLock, RwLock};

/// What is known of the version both files started from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarriedBase<'a> {
    /// Nothing says what the two had in common.
    Unknown,
    /// The common state did not have the file.
    Absent,
    /// The common state had these bytes. A common state keeps each carried
    /// file's digest and not its bytes, so the bytes are known when one of
    /// the two files still has that version.
    Bytes(&'a [u8]),
    /// The common state had a version neither file still has: its blake3,
    /// in hex.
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
/// It is asked only when the two files differ at the path. It must be pure:
/// the same versions give the same answer, since a merge is computed once to
/// be shown and again to be written.
pub trait CarriedMerger: Send + Sync {
    /// Bring the versions together, or say that they do not go together.
    fn merge(&self, versions: &CarriedVersions<'_>) -> CarriedOutcome;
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
pub fn register_carried_merger(prefix: &str, merger: Arc<dyn CarriedMerger>) {
    registry()
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .register(prefix, merger);
}
