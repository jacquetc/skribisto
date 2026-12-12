// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The histories of two files, as one.

use skrib_format::history::{HistoryEntry, HistoryLog};
use std::collections::{BTreeMap, BTreeSet};

type Key = (uuid::Uuid, String);

fn key(e: &HistoryEntry) -> Key {
    (
        e.item_uid,
        skrib_format::prose_kind(&e.role)
            .unwrap_or("other")
            .to_string(),
    )
}

fn moment(e: &HistoryEntry) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339(&e.at)
        .map(|t| t.with_timezone(&chrono::Utc))
        .unwrap_or(chrono::DateTime::UNIX_EPOCH)
}

/// Every version either log holds, once.
///
/// The two lists are run together by their moments, and neither is put out of
/// its own order: a version stays after every version its own log had before
/// it, whatever a clock said. A version both hold (the same text of the same
/// item at the same moment) is there once. What each log says thinning took
/// from a text is kept as the larger of the two, on the text's oldest
/// version, which is where one log keeps it.
///
/// A version one log keeps as recorded on another line
/// ([`HistoryEntry::another_line`]) is of the merged file's own past when the
/// other log holds it as its own: the merged file is made of both lines. It
/// stays marked only when both logs mark it, or when the one log holding it
/// does.
pub fn unite(mine: &HistoryLog, other: &HistoryLog) -> HistoryLog {
    let same = |e: &HistoryEntry| (e.at.clone(), key(e), e.hash.clone());
    let held: BTreeSet<_> = mine.entries.iter().map(same).collect();
    let theirs_own: BTreeSet<_> = other
        .entries
        .iter()
        .filter(|e| !e.another_line)
        .map(same)
        .collect();
    let theirs: Vec<&HistoryEntry> = other
        .entries
        .iter()
        .filter(|e| !held.contains(&same(e)))
        .collect();
    let mut entries: Vec<HistoryEntry> = Vec::with_capacity(mine.entries.len() + theirs.len());
    let (mut i, mut j) = (0, 0);
    while i < mine.entries.len() || j < theirs.len() {
        let take_mine = match (mine.entries.get(i), theirs.get(j)) {
            (Some(a), Some(b)) => moment(a) <= moment(b),
            (Some(_), None) => true,
            _ => false,
        };
        if take_mine {
            let mut entry = mine.entries[i].clone();
            if entry.another_line && theirs_own.contains(&same(&entry)) {
                entry.another_line = false;
            }
            entries.push(entry);
            i += 1;
        } else {
            entries.push(theirs[j].clone());
            j += 1;
        }
    }
    let mut lost: BTreeMap<Key, u32> = BTreeMap::new();
    for e in &entries {
        let slot = lost.entry(key(e)).or_insert(0);
        *slot = (*slot).max(e.thinned_away);
    }
    let mut seen: BTreeSet<Key> = BTreeSet::new();
    for e in &mut entries {
        let k = key(e);
        e.thinned_away = if seen.insert(k.clone()) {
            lost.get(&k).copied().unwrap_or(0)
        } else {
            0
        };
    }
    let mut blobs = mine.blobs.clone();
    for (hash, text) in &other.blobs {
        blobs.entry(hash.clone()).or_insert_with(|| text.clone());
    }
    entries.retain(|e| blobs.contains_key(&e.hash));
    let named: BTreeSet<&str> = entries.iter().map(|e| e.hash.as_str()).collect();
    blobs.retain(|hash, _| named.contains(hash.as_str()));
    HistoryLog { entries, blobs }
}
