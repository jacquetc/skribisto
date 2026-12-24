// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! One number for the manuscript a project holds, the same on every computer but
//! for the two cases named below.
//!
//! [`fingerprint`](crate::manuscript::fingerprint) answers one question for
//! whoever keeps an answer from one day to the next: is this the manuscript I
//! saw then? The same function answers it for a project about to be saved, for
//! one just opened and for two copies brought together.
//!
//! It is computed the way two copies are compared
//! ([`crate::lineage::state_fingerprint`]): the same encoding, the same fields
//! left out, the same ids restated by position. So a release that adds a field
//! and leaves it empty changes no fingerprint, nor do the ids a load hands out,
//! the shape the project is stored in, or a moment something was saved at.
//!
//! Three things a state holds are no part of the manuscript, and are left out
//! as well:
//!
//! - the files the project carries for something else
//!   ([`WorkBundle::carried`]), and the list of the folders that hold them in
//!   the manifest;
//! - the rows of the progress history: opening a project on a new day may add
//!   one without a word being written.
//!
//! Everything else counts: the texts and their order, titles, notes, comments
//! and footnotes, pictures and stored files (by their digests), tags, statuses,
//! templates, writing plans, and the settings kept in the project.
//!
//! A linked file counts by the path the project stores for it, which is
//! relative to the folder the project is in. A project saved into another
//! folder has other paths, so another fingerprint, when it links files. So may
//! one opened on another computer, when a link climbs past the root of the disk
//! there: what is left of the path is not the same.
//!
//! A project last saved before its rows had ids of their own is given new ones
//! each time it is read. Its fingerprint is another one at each read, until the
//! project is first saved with them.
//!
//! ## The number of the method
//!
//! A fingerprint is worth something only beside another one made the same way,
//! so it never goes without the number of the way it was made
//! ([`METHOD`](crate::manuscript::METHOD)). Two that have different numbers
//! cannot be compared: neither "the same" nor "changed".

use crate::bundle::WorkBundle;

/// How [`fingerprint`] computes, as a number. Raised whenever the same
/// manuscript would be given another hash; a test over a fixed project pins it.
pub const METHOD: u32 = 1;

/// What [`fingerprint`] gives.
///
/// Compared with `==`, two of different methods are different, which does not
/// mean that the manuscript changed: see [`Self::same_manuscript`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct ManuscriptFingerprint {
    /// The [`METHOD`] it was made by; 0 when there is none.
    pub method: u32,
    /// 64 lowercase hex digits.
    pub hash: String,
}

impl ManuscriptFingerprint {
    /// Whether the two are of one manuscript; `None` when they were not made
    /// the same way, and nothing can be said.
    pub fn same_manuscript(&self, other: &Self) -> Option<bool> {
        (self.method == other.method).then(|| self.hash == other.hash)
    }
}

/// The fingerprint of the manuscript `bundle` holds: see the module's
/// documentation for what counts.
///
/// The same for a bundle about to be written and for that bundle read back.
/// It clones the bundle and reads every text, so it is not for every keystroke.
pub fn fingerprint(bundle: &WorkBundle) -> ManuscriptFingerprint {
    let hash = crate::lineage::content_digest(bundle, false, |b| {
        b.carried.clear();
        // Which folders hold carried files: filled in by the write, so a
        // project about to be written does not have it yet.
        b.manifest.legacy_resource_dirs.clear();
        b.progress_snapshots.clear();
    });
    ManuscriptFingerprint {
        method: METHOD,
        hash: hash.to_hex().to_string(),
    }
}

#[cfg(test)]
#[path = "manuscript_tests.rs"]
mod tests;
