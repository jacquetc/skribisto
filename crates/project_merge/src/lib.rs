// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Two project files that both changed since they were one, brought together.
//!
//! Pure logic: bundles in, a plan and a bundle out. Nothing here touches a disk
//! or a store.

mod adopt;
mod bare_rows;
pub mod carried;
mod fields;
mod ids;
pub mod log;
pub mod merge;
mod notes;
pub mod order;
pub mod plan;
pub mod prose;

pub use carried::{
    CarriedBase, CarriedMerger, CarriedOutcome, CarriedVersions, MergerHandle, Mergers,
    register_carried_merger,
};
pub use merge::{Inputs, LeftOut, Merged, TextVersions, merge};
pub use plan::{BaseKind, Choice, Conflict, ConflictKind, Notice, Plan, Row, RowClass, RowKind};

/// Which of the two files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// The project the merge is made into.
    Mine,
    /// The copy brought in.
    Other,
}

impl Side {
    /// The other one.
    pub fn opposite(self) -> Self {
        match self {
            Side::Mine => Side::Other,
            Side::Other => Side::Mine,
        }
    }
}

/// Give the merged bundle its past: the two histories as one, the versions the
/// writer did not keep, the merged texts as the versions of `now`, and a
/// lineage in which both files are behind it.
///
/// `now` is the one moment of the write: the history's new versions and the
/// state the record names carry it, which is what later tells a version from
/// after this merge from one before it.
pub fn seal(
    merged: &mut Merged,
    mine: &skrib_format::WorkBundle,
    other: &skrib_format::WorkBundle,
    now: chrono::DateTime<chrono::Utc>,
) {
    let at = now.to_rfc3339();
    let mut history = log::unite(&mine.history, &other.history);
    for left in &merged.left_out {
        let hash = skrib_format::lineage::text_hash(&left.text);
        let kind = skrib_format::prose_kind(&left.role);
        let held = history.entries.iter().any(|e| {
            e.item_uid == left.item_uid
                && skrib_format::prose_kind(&e.role) == kind
                && e.hash == hash
        });
        if held {
            continue;
        }
        history.entries.push(skrib_format::history::HistoryEntry {
            at: at.clone(),
            item_uid: left.item_uid,
            role: left.role.clone(),
            hash: hash.clone(),
            bytes: left.text.len() as u64,
            thinned_away: 0,
            another_line: false,
        });
        history.blobs.insert(hash, left.text.clone());
    }
    merged.bundle.history = history;
    skrib_format::history::record(&mut merged.bundle, now);
    let state = skrib_format::lineage::state_fingerprint(&merged.bundle);
    let mut lineage = mine.lineage.clone();
    let recorded = lineage.merge_in(
        mine,
        &merged.mine_state,
        other,
        &merged.other_state,
        &state,
        &at,
    );
    if recorded && let Some(record) = &mut lineage.record {
        record.short_days = merged.short_days.clone();
    }
    merged.bundle.lineage = lineage;
}
