// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Save-side helpers for the open Work tree.
//!
//! The ordered *read* — [`TreeReader`] / [`Gathered`] / [`gather`] — now lives in
//! `skrib_format::tree_read` so `export_management` can share it without a
//! feature-to-feature dependency; it is re-exported here so `save_work` / `save_as` /
//! `backup_now` are unchanged. The *write* half ([`resolve_target`],
//! [`serialize_and_write`]) and the store-clearing [`WorkCloser`] / [`close_current_work`]
//! (used by load / new / close) stay here — they are `.skrib`-specific and save-only.

use std::path::Path;

use anyhow::{Context, Result, anyhow};
use common::entities::{WorkInfo, WorkShape};
use common::types::EntityId;
use skrib_format::{self as skrib, ShapeTag, SkribShape};

// Relocated to `skrib_format::tree_read`; re-exported so existing callers are unchanged.
pub use skrib_format::tree_read::{Gathered, TreeReader, gather};

/// What a session knows of the state its project was read at.
#[derive(Debug, Clone)]
struct Opened {
    /// The project's `unique_id`.
    unique_id: String,
    /// The state (`skrib::lineage::state_fingerprint`) the file held.
    state: String,
    /// Whether a write of this session has put the project's file past that
    /// state, with the state on its record. From then on the record needs no
    /// help: asked again a thousand saves later, when the ancestry has forgotten
    /// the state, the answer must not be to put it on record a second time as
    /// the state before the present one.
    on_record: bool,
}

/// The line of states a session's work stands on. See [`own_line`].
#[derive(Debug, Clone, Default)]
struct OwnLine {
    /// The project's `unique_id`.
    unique_id: String,
    /// The lineage of the project's file as this session last read or wrote
    /// it, whole: the record, the snapshots, the texts they pin.
    lineage: Option<skrib::lineage::Lineage>,
    /// The lineages the last writes of this session put down, each with the
    /// place it went to, the latest last. One becomes [`Self::lineage`] when
    /// its write turns out to have been of the project's own file
    /// ([`opened_is_on_record`]). More than one, because two writes of a project
    /// can cross: a Save As lands while a save is between its write and its end.
    written: Vec<(String, skrib::lineage::Lineage)>,
    /// The records of this session's writes since the last one known to have
    /// put down the project's own file, as each was about to be written. A
    /// folder save stopped half way may already have put its record and its
    /// history down: what the next write finds there is this session's own.
    attempts: Vec<skrib::lineage::Record>,
    /// The moment of every write of this session that recorded versions in a
    /// history. A save whose content is the state its record already names
    /// records versions without moving the head (a history left behind and
    /// started again), so the record alone does not hold every moment of this
    /// session's own versions.
    recorded: std::collections::BTreeSet<String>,
}

/// How many [`OwnLine::attempts`] are remembered: writes that each stopped
/// before the next one landed.
const ATTEMPTS_KEPT: usize = 16;

/// How many [`OwnLine::written`] are remembered: writes of one project under way at
/// once, a copy elsewhere (a rescue copy) included.
const WRITTEN_KEPT: usize = 4;

/// The line each open project stands on. Kept apart from [`opened_states`]: a
/// project just created was opened on no state, and has a line from its first
/// save on.
fn own_lines()
-> &'static std::sync::Mutex<std::collections::HashMap<common::open_work::OpenWork, OwnLine>> {
    static LINES: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<common::open_work::OpenWork, OwnLine>>,
    > = std::sync::OnceLock::new();
    LINES.get_or_init(Default::default)
}

/// The state each open project was read at.
fn opened_states()
-> &'static std::sync::Mutex<std::collections::HashMap<common::open_work::OpenWork, Opened>> {
    static OPENED: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<common::open_work::OpenWork, Opened>>,
    > = std::sync::OnceLock::new();
    OPENED.get_or_init(Default::default)
}

/// Note the state (`skrib::lineage::state_fingerprint`) the project `work` was
/// read at, when it was opened.
///
/// A file last written by a build that keeps no record holds a state its record
/// does not name, or has no record at all. The session that opens it is the only
/// one that ever sees that state: its first write would otherwise record the
/// state it writes as following whatever the record stopped at, and a copy taken
/// of the file as it was would compare as changed on both sides when it is simply
/// an earlier state. [`stamp_lineage`] puts it on record first.
pub(crate) fn opened_on(work: common::open_work::OpenWork, unique_id: &str, state: String) {
    opened_states()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(
            work,
            Opened {
                unique_id: unique_id.to_string(),
                state,
                on_record: false,
            },
        );
}

/// Note the lineage the project `work` was read with.
pub(crate) fn opened_with_lineage(
    work: common::open_work::OpenWork,
    unique_id: &str,
    lineage: skrib::lineage::Lineage,
) {
    own_lines()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(
            work,
            OwnLine {
                unique_id: unique_id.to_string(),
                lineage: Some(lineage),
                written: Vec::new(),
                attempts: Vec::new(),
                recorded: Default::default(),
            },
        );
}

/// Forget the state `work` was opened on: the project is closed, or was read
/// from a file that names no state (a project of the first Skribisto).
pub(crate) fn forget_opened(work: common::open_work::OpenWork) {
    pending_marks()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&work);
    opened_states()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&work);
    own_lines()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&work);
}

/// A copy written of a state of a project whose own file does not say so yet:
/// the mark its next save puts down ([`mark_when_saved`]).
#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingMark {
    unique_id: String,
    fp: String,
    label: String,
    at: String,
}

/// The marks each open project's next save puts down.
fn pending_marks() -> &'static std::sync::Mutex<
    std::collections::HashMap<common::open_work::OpenWork, Vec<PendingMark>>,
> {
    static PENDING: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<common::open_work::OpenWork, Vec<PendingMark>>>,
    > = std::sync::OnceLock::new();
    PENDING.get_or_init(Default::default)
}

/// A copy was written, for another computer, of the state `fp` of the project
/// `unique_id`, open as `work`, as `label`, at `at`, and the project's own file
/// could not be marked then (a save of it came in between). Every write of the
/// project's file from now on puts the mark down
/// (`skrib::lineage::Lineage::mark_copied_out_of`), whichever save it is, until
/// one that wrote the project's own file has it on record.
///
/// Kept in this process, for this session of the project: one that ends before
/// any later save of the project loses it (closing saves what is unsaved, and a
/// project with nothing unsaved is not written again).
pub fn mark_when_saved(
    work: common::open_work::OpenWork,
    unique_id: &str,
    fp: &str,
    label: &str,
    at: &str,
) {
    let mut pending = pending_marks().lock().unwrap_or_else(|e| e.into_inner());
    let marks = pending.entry(work).or_default();
    let mark = PendingMark {
        unique_id: unique_id.to_string(),
        fp: fp.to_string(),
        label: label.to_string(),
        at: at.to_string(),
    };
    if !marks.contains(&mark) {
        marks.push(mark);
    }
}

/// The project open as `work` is closing: every mark still waiting for its next
/// save ([`mark_when_saved`]) is put down now, in its file's record alone
/// (`skrib::rewrite_record_checked`), under the project's lock and only over the
/// very file or folder this session left there. A session closing with nothing
/// unsaved writes nothing else, and its key is not the one the project gets when
/// it opens again: without this the mark would be lost with the session.
///
/// Call before the session's baseline is forgotten. What cannot be put down (the
/// project changed outside, the record no longer names the state) is said in
/// the log, never dropped in silence.
pub(crate) fn put_down_pending_marks_at_close(work: common::open_work::OpenWork) {
    let marks = pending_marks()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&work)
        .unwrap_or_default();
    if marks.is_empty() {
        return;
    }
    let labels = || {
        marks
            .iter()
            .map(|m| m.label.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let Some(stand) = crate::disk_baseline::stand(work) else {
        eprintln!(
            "skrib: the copies {} of a project closing could not be marked: the session knows no file",
            labels()
        );
        return;
    };
    let path = stand.path().to_path_buf();
    let lock = crate::disk_baseline::lock(&path);
    let _writing = crate::disk_baseline::guard(&lock);
    // What a save that had this lock before left there.
    let expect = stand.now().expectation(&path, false);
    let look =
        || crate::disk_baseline::check_against(&expect, &path, "").map_err(anyhow::Error::new);
    let written = look().and_then(|()| {
        skrib::rewrite_record_checked(
            &path,
            &mut |record| {
                let mut changed = false;
                for mark in &marks {
                    let had = record.shared_mark(&mark.fp).is_some();
                    if record.mark_copied_out_of(&mark.fp, &mark.label, &mark.at) {
                        changed |= !had;
                    } else {
                        eprintln!(
                            "skrib: the copy '{}' could not be marked: the record no longer names its state",
                            mark.label
                        );
                    }
                }
                changed
            },
            &mut look.clone(),
        )
    });
    match written {
        // A save still under way finds the record as this left it.
        Ok(Some(written)) => stand.record_rewritten(written),
        Ok(None) => {}
        Err(e) => eprintln!(
            "skrib: the copies {} could not be marked in '{}' as the project closed: {e:#}",
            labels(),
            path.display()
        ),
    }
}

/// The marks still waiting for the project open as `work`, for tests.
#[doc(hidden)]
pub fn pending_marks_of(work: common::open_work::OpenWork) -> usize {
    pending_marks()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&work)
        .map_or(0, Vec::len)
}

/// Put down, in `lineage` about to be written for the project `unique_id` open
/// as `work`, every mark still waiting for it ([`mark_when_saved`]).
fn put_down_pending_marks(
    lineage: &mut skrib::lineage::Lineage,
    work: common::open_work::OpenWork,
    unique_id: &str,
) {
    let pending = pending_marks().lock().unwrap_or_else(|e| e.into_inner());
    for mark in pending.get(&work).into_iter().flatten() {
        if mark.unique_id == unique_id
            && !lineage.mark_copied_out_of(&mark.fp, &mark.label, &mark.at)
        {
            eprintln!(
                "skrib: the copy '{}' of a state of this project could not be marked: the record no longer names that state",
                mark.label
            );
        }
    }
}

/// The marks waiting for the project open as `work` that its own file, whose
/// lineage is now `lineage`, has on record: they wait no more.
fn pending_marks_on_record(
    work: common::open_work::OpenWork,
    lineage: Option<&skrib::lineage::Lineage>,
) {
    let mut pending = pending_marks().lock().unwrap_or_else(|e| e.into_inner());
    let Some(marks) = pending.get_mut(&work) else {
        return;
    };
    let record = lineage.and_then(|l| l.record.as_ref());
    marks.retain(|mark| {
        record.is_none_or(|r| r.shared_mark(&mark.fp).is_none())
            // A state the record no longer names can never be marked.
            && record.is_none_or(|r| r.generation_of(&mark.fp).is_some())
    });
    if marks.is_empty() {
        pending.remove(&work);
    }
}

/// Held while a write is recorded as the project's own, which takes two steps: where
/// the project stands ([`crate::disk_baseline`]) and which line it is on
/// ([`opened_is_on_record`]). Without it a save and a Save As ending together could
/// leave the place of one with the line of the other.
fn landing() -> std::sync::MutexGuard<'static, ()> {
    static LANDING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LANDING.lock().unwrap_or_else(|e| e.into_inner())
}

/// A save of `work`, read where the project stood at `stand`, put the project's own file
/// down at `target`: from now on the session expects `after` there.
pub(crate) fn landed(
    work: common::open_work::OpenWork,
    target: &str,
    stand: &crate::disk_baseline::Stand,
    after: crate::disk_baseline::Expect,
) {
    let _landing = landing();
    stand.moved(Path::new(target), after, true);
    opened_is_on_record(work, target);
}

/// A Save As of `work` put the project down at `target`: it is the project's own file
/// from now on. See [`crate::disk_baseline::becomes`], whose arguments these are.
pub(crate) fn became(
    work: common::open_work::OpenWork,
    target: &str,
    shape: WorkShape,
    expect: crate::disk_baseline::Expect,
    named: Option<&WorkInfo>,
    since: Option<&crate::disk_baseline::Stand>,
) {
    let _landing = landing();
    crate::disk_baseline::becomes(work, target, shape, expect, named, since);
    opened_is_on_record(work, target);
}

/// A write of `work` put down the file the project lives in, `target`: the state the
/// session was opened on is on its record now, or was the state written.
fn opened_is_on_record(work: common::open_work::OpenWork, target: &str) {
    if let Some(opened) = opened_states()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_mut(&work)
    {
        opened.on_record = true;
    }
    if let Some(line) = own_lines()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_mut(&work)
        && let Some(at) = line.written.iter().position(|(to, _)| to == target)
    {
        let (_, written) = line.written.remove(at);
        pending_marks_on_record(work, Some(&written));
        line.lineage = Some(written);
        line.attempts.clear();
    }
}

/// The line of the project `unique_id`, open as `work`, as a write of it is
/// about to touch it: a line of another project open earlier under this key
/// is not this one's.
fn line_of<'a>(
    lines: &'a mut std::collections::HashMap<common::open_work::OpenWork, OwnLine>,
    work: common::open_work::OpenWork,
    unique_id: &str,
) -> &'a mut OwnLine {
    let line = lines.entry(work).or_default();
    if line.unique_id != unique_id {
        *line = OwnLine {
            unique_id: unique_id.to_string(),
            ..Default::default()
        };
    }
    line
}

/// A write of the project `unique_id`, open as `work`, is about to put
/// `record` down, in the project's file or in a copy, with the versions it
/// recorded at `recorded`, if it recorded any.
fn attempting(
    work: common::open_work::OpenWork,
    unique_id: &str,
    record: Option<&skrib::lineage::Record>,
    recorded: Option<&str>,
) {
    let mut lines = own_lines().lock().unwrap_or_else(|e| e.into_inner());
    let line = line_of(&mut lines, work, unique_id);
    if let Some(at) = recorded {
        line.recorded.insert(at.to_string());
    }
    let Some(record) = record else {
        return;
    };
    line.attempts.push(record.clone());
    if line.attempts.len() > ATTEMPTS_KEPT {
        let over = line.attempts.len() - ATTEMPTS_KEPT;
        line.attempts.drain(..over);
    }
}

/// A write of the project `unique_id`, open as `work`, put `lineage` down at `target`,
/// the project's file or a copy.
fn wrote_lineage(
    work: common::open_work::OpenWork,
    unique_id: &str,
    target: &str,
    lineage: &skrib::lineage::Lineage,
) {
    let mut lines = own_lines().lock().unwrap_or_else(|e| e.into_inner());
    let written = &mut line_of(&mut lines, work, unique_id).written;
    written.retain(|(to, _)| to != target);
    if written.len() == WRITTEN_KEPT {
        written.remove(0);
    }
    written.push((target.to_string(), lineage.clone()));
}

/// Which versions of a history are this project's own, and which another
/// line's ([`skrib::history::HistoryEntry::another_line`]), as [`own_line`]
/// finds them. Nothing is ever taken out of a history: a version is only
/// marked, or its mark taken off.
#[derive(Debug, Default)]
pub(crate) struct Marks {
    /// The moments of the saves of this session's own line: their versions
    /// are this project's, whoever marked them.
    ours: std::collections::BTreeSet<String>,
    /// The moments of the saves of states this session never held.
    theirs: std::collections::BTreeSet<String>,
    /// The first moment this session's own line still names. Every version of
    /// this line from then on is one of [`Self::ours`]: a save stamps its
    /// state and its versions with one moment, and the record forgets only its
    /// oldest states. So a version from later than it that is not one of them
    /// was recorded by another line, whether or not that line's record still
    /// names its save: a record forgets a state after
    /// [`skrib::lineage::ANCESTRY_CAP`] later ones, another computer can come
    /// back to a state this one knows, and a file can have lost its record.
    /// Versions from before it are the past this line had before its record
    /// began, and are left as they are. Read as a time only to mark, never to
    /// unmark: a clock that was wrong can at most leave a version unmarked.
    after: Option<chrono::DateTime<chrono::Utc>>,
}

impl Marks {
    /// Mark the versions of `log` as these marks say.
    pub(crate) fn apply(&self, log: &mut skrib::history::HistoryLog) {
        for entry in &mut log.entries {
            if self.ours.contains(&entry.at) {
                entry.another_line = false;
            } else if self.theirs.contains(&entry.at)
                || self
                    .after
                    .is_some_and(|after| instant(&entry.at).is_some_and(|at| at > after))
            {
                entry.another_line = true;
            }
        }
    }
}

fn instant(at: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(at)
        .ok()
        .map(|t| t.with_timezone(&chrono::Utc))
}

/// The moments a record names: of its own states and of those it took in.
fn moments_of(record: &skrib::lineage::Record) -> impl Iterator<Item = (&str, &str)> {
    std::iter::once((record.head.fp.as_str(), record.head.at.as_str()))
        .chain(
            record
                .ancestry
                .iter()
                .map(|a| (a.fp.as_str(), a.at.as_str())),
        )
        .chain(record.merged.iter().map(|m| (m.fp.as_str(), m.at.as_str())))
        .filter(|(_, at)| !at.is_empty())
}

/// Put `lineage`, read off the file a write of `work` goes on from, on this
/// session's own line. Returns which versions of the history read off that
/// file are this project's own and which another line's.
///
/// A write reads the record and the history off the project's file, because
/// that is where they live. A project kept where a sync service puts another
/// computer's saves can hold, by then, a file this session never read: saving
/// is stopped on it, and what the writer then has written (their version over
/// it, a copy of theirs beside it, a rescue copy, a backup) is their work,
/// which does not come after the states that file went through. Recorded as
/// following them, it would read as a later state of the other computer's
/// file, and bringing that file in afterwards would find nothing to bring: its
/// changes would pass for ones already taken.
///
/// So the write goes on from the lineage this session last read or wrote,
/// whole (record, snapshots, the texts they pin), taking from the file only
/// what is of states that lineage knows. It does so whenever the file is not
/// exactly what this session left: a file naming states this session never
/// held, a file that lost its record, an earlier state put back (whose record
/// would step the generation back and drop the marks of copies written
/// since). A file whose record is the one this session last wrote, or one a
/// write of this session stopped half way left, is gone on from as it is.
///
/// The versions of texts the other line's saves recorded are kept in the
/// history and marked as that line's ([`Marks`]): they are text a writer
/// wrote, and can be put back, but in this project's history they must not
/// say it once held those texts and left them. This session's own versions,
/// which the other computer's write marked the same way, are this project's
/// again.
///
/// A session opened on a file with no record stands on the state it was opened
/// on: a file found naming any other state is of another line.
///
/// Nothing is done for a file whose record this build does not read.
pub(crate) fn own_line(
    lineage: &mut skrib::lineage::Lineage,
    work: common::open_work::OpenWork,
    unique_id: &str,
) -> Marks {
    if lineage.unread_record.is_some() || unique_id.is_empty() {
        return Marks::default();
    }
    let Some(line) = own_lines()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&work)
        .filter(|o| o.unique_id == unique_id)
        .cloned()
    else {
        return Marks::default();
    };
    let opened = opened_states()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&work)
        .filter(|o| o.unique_id == unique_id)
        .map(|o| o.state.clone());
    let read = line.lineage.as_ref().filter(|l| l.record.is_some());
    let own = match (read, opened) {
        (Some(read), _) => read.clone(),
        // Read from a file with no record: the line starts at the state it was
        // opened on, at the generation the file found gives it if it knows it.
        (None, Some(state)) => {
            let mut begun = line.lineage.clone().unwrap_or_default();
            begun.record = None;
            begun.stamp(&state, "");
            // Never below the generation the file's own snapshots gave it.
            if let (Some(record), Some(generation)) = (
                begun.record.as_mut(),
                lineage
                    .record
                    .as_ref()
                    .and_then(|found| found.generation_of(&state)),
            ) {
                record.stand_at(record.head.generation.max(generation));
            }
            begun
        }
        (None, None) => return Marks::default(),
    };
    let Some(own_record) = own.record.as_ref() else {
        return Marks::default();
    };
    let known: std::collections::BTreeSet<&str> = own_record
        .occurrences()
        .map(|(fp, _)| fp)
        .chain(
            line.attempts
                .iter()
                .flat_map(|r| r.occurrences().map(|(fp, _)| fp)),
        )
        .collect();
    let ours: std::collections::BTreeSet<String> = moments_of(own_record)
        .chain(line.attempts.iter().flat_map(moments_of))
        .map(|(_, at)| at.to_string())
        .chain(line.recorded.iter().cloned())
        .collect();
    let first_own = std::iter::once(own_record.head.at.as_str())
        .chain(own_record.ancestry.iter().map(|a| a.at.as_str()))
        .chain(line.attempts.iter().map(|r| r.head.at.as_str()))
        .chain(line.recorded.iter().map(String::as_str))
        .filter_map(instant)
        .min();
    let Some(found) = lineage.record.as_ref() else {
        // The file has lost its record: this session's is the one it had, and
        // a version that is not one of this line's is another's.
        *lineage = skrib::lineage::Lineage::on_own_line(&own, lineage);
        return Marks {
            ours,
            theirs: Default::default(),
            after: first_own,
        };
    };
    let strange: std::collections::BTreeSet<&str> = found
        .occurrences()
        .map(|(fp, _)| fp)
        .filter(|fp| !known.contains(fp))
        .collect();
    if strange.is_empty() {
        let as_left = read.is_some_and(|read| read.record.as_ref() == Some(found))
            || line.attempts.iter().any(|attempt| attempt == found);
        if as_left {
            return Marks {
                ours,
                theirs: Default::default(),
                after: None,
            };
        }
        // Every state the file names is one this session knows, and yet the
        // file is not what it left: an earlier state put back, or another
        // computer's saves that came back to a state known here and whose
        // own states its record has since forgotten. Their versions are
        // another line's all the same.
        *lineage = skrib::lineage::Lineage::on_own_line(&own, lineage);
        return Marks {
            ours,
            theirs: Default::default(),
            after: first_own,
        };
    }
    let theirs = moments_of(found)
        .filter(|(fp, _)| strange.contains(fp))
        .map(|(_, at)| at.to_string())
        .collect();
    *lineage = skrib::lineage::Lineage::on_own_line(&own, lineage);
    Marks {
        ours,
        theirs,
        after: first_own,
    }
}

/// Name, in `lineage`, the state `state` a write of the project `work` is about
/// to put down: the head moves to it when it is another state than the head's.
///
/// Before that, the state the session was opened on is put on record when the
/// record does not know it (see [`opened_on`]), until a write of the project's
/// own file has done so. Its moment is left empty: nobody knows when a build
/// that kept no record wrote it, nor how many states it wrote before that one, and
/// the record says so ([`skrib::lineage::Forgotten`]). So even when what is written
/// is that very state: a save that changes nothing does not know it any better.
pub(crate) fn stamp_lineage(
    lineage: &mut skrib::lineage::Lineage,
    work: common::open_work::OpenWork,
    unique_id: &str,
    state: &str,
    at: &str,
) {
    let opened = opened_states()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&work)
        .filter(|o| !o.on_record && !o.unique_id.is_empty() && o.unique_id == unique_id)
        .map(|o| o.state.clone());
    if let Some(opened) = opened
        && lineage
            .record
            .as_ref()
            .is_none_or(|record| record.generation_of(&opened).is_none())
    {
        lineage.stamp(&opened, "");
    }
    lineage.stamp(state, at);
}

/// The write surface needed to clear ONE work from the store. Implemented per use
/// case's `dyn …UnitOfWorkTrait` (the generated method names are identical), so
/// [`close_current_work`] lives **once** and is reused by `close_work` AND inline
/// at the top of `load_work`/`new_work` — opening a work closes the current one
/// without one use case calling another.
///
/// Only 3 methods, not the store-wide `get_all_<Entity>()` sweep this trait used
/// to be (see git history): the generated per-entity repositories ALREADY
/// cascade-delete correctly through every STRONG relationship a `Work` owns
/// (`Work::remove_multi` → Binders → BinderItems → Contents, Tags, DictWords,
/// TextReplacementRules, NoteTemplates, SmartPunctuation, TrashInfos,
/// Paces → Holidays/Milestones, Comments → CommentReplies — confirmed by direct
/// read of
/// `common/src/direct_access/{work,binder,binder_item,pace,comment}/*_repository.rs`)
/// AND reconcile the external owner (`Root.works`) on removal — there is nothing
/// left for this trait to re-derive by hand. The ONE relationship `Work` does NOT
/// own is `WorkInfo` (`WorkInfo.work` is a WEAK `many_to_one` FROM `WorkInfo`, not
/// a strong relationship owned BY `Work` — qleany.yaml's `WorkInfo` entity), so a
/// closing Work's `WorkInfo` (and, through IT, `Search`/`ProgressSnapshot`, and
/// `System.work_infos`) has to be found and removed explicitly.
pub trait WorkCloser {
    /// Every `WorkInfo` whose `.work` back-pointer is `work_id` — a reverse
    /// relationship lookup (`WorkInfo → Work` is one-way), NOT a store-wide scan:
    /// implemented via `get_work_info_relationships_from_right_ids(&Work, &[work_id])`,
    /// which only returns `WorkInfo`s that actually reference this Work.
    fn work_info_ids_for_work(&self, work_id: EntityId) -> Result<Vec<EntityId>>;
    /// Cascades to `Search` + `ProgressSnapshot`s and reconciles `System.work_infos`.
    fn remove_work_infos(&self, ids: &[EntityId]) -> Result<()>;
    /// Cascades to Binders/Tags/DictWords/TextReplacementRules/SmartPunctuation/
    /// TrashInfos/Paces/Comments (and, transitively, their own children) and
    /// reconciles `Root.works`.
    fn remove_works(&self, ids: &[EntityId]) -> Result<()>;
}

/// Remove exactly `work_id`'s subtree from the in-memory store — its `WorkInfo`
/// (and everything hanging off it) first, then the `Work` itself (which cascades
/// through every entity it strongly owns) — leaving every OTHER open Work, plus
/// `Root`, `System` and the `RecentWork` list, untouched. `WorkInfo` must come
/// first: it is a weak, one-way referrer of `Work`, so removing the `Work` first
/// would leave an orphaned `WorkInfo` pointing at a now-gone id. A no-op when
/// `work_id` is not present (e.g. the very first load, or a redundant close).
pub fn close_current_work<C: WorkCloser + ?Sized>(c: &C, work_id: EntityId) -> Result<()> {
    c.remove_work_infos(&c.work_info_ids_for_work(work_id)?)?;
    c.remove_works(&[work_id])?;
    Ok(())
}

/// Decide the output path + shape. `forced` pins the shape (the migrate cases);
/// otherwise an existing new-format target wins, then the recorded WorkInfo
/// shape (a legacy target falls through → migration-on-save), default Zip.
pub fn resolve_target(
    dto_path: &str,
    work_info: Option<&WorkInfo>,
    forced: Option<SkribShape>,
) -> Result<(String, SkribShape, ShapeTag)> {
    let target = if !dto_path.is_empty() {
        dto_path.to_string()
    } else {
        work_info
            .and_then(|wi| wi.file_name.clone())
            .ok_or_else(|| anyhow!("no target path to write to"))?
    };

    let shape = match forced {
        Some(s) => s,
        None => {
            let existing = if Path::new(&target).exists() {
                skrib::detect_shape(&target).ok()
            } else {
                None
            };
            match existing {
                Some(SkribShape::ExplodedFolder) => SkribShape::ExplodedFolder,
                Some(SkribShape::ZipFile) => SkribShape::ZipFile,
                _ => match work_info.map(|wi| wi.shape.clone()) {
                    Some(WorkShape::Folder) => SkribShape::ExplodedFolder,
                    _ => SkribShape::ZipFile,
                },
            }
        }
    };
    let tag = match shape {
        SkribShape::ExplodedFolder => ShapeTag::Folder,
        _ => ShapeTag::Zip,
    };
    Ok((target, shape, tag))
}

/// Serialise `g` and write it to `target` in `shape`. Returns `target`.
/// Where an open project's binary files are on disk: its pictures (the media directory)
/// and its stored resources. Both resolved by `skrib_format::media` from the project's
/// path and `unique_id`, under the app's media root: inside an exploded folder, or a
/// working folder under the app's data for a zip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectDirs {
    pub media: std::path::PathBuf,
    pub resources: std::path::PathBuf,
    /// The folder a symbolic link is judged from (see
    /// `skrib_format::media::passes_through_link`): an exploded folder's own folder, so
    /// that its `assets/` or `resources/` made a link counts as one, and for a zip the
    /// app's data root, whose working folders are the app's own.
    pub base: std::path::PathBuf,
}

impl ProjectDirs {
    /// The directories of the project at `project_path`.
    pub fn of(
        project_path: &std::path::Path,
        unique_id: &str,
        media_root: &std::path::Path,
    ) -> Self {
        Self {
            media: skrib::media::media_dir(project_path, unique_id, media_root, unique_id),
            resources: skrib::media::resources_dir(project_path, unique_id, media_root, unique_id),
            base: skrib::media::folder_project_root(project_path)
                .unwrap_or_else(|| media_root.to_path_buf()),
        }
    }
}

/// Point at the file of every stored resource in the project's resources directory,
/// keyed by the resource's `uid` as `WorkBundle::resource_blobs` is.
///
/// A missing file is skipped, as a missing picture is, but its resource is not:
/// `from_entities` still writes the row, so the card survives and shows its file as
/// missing rather than vanishing with it. So is one reached through a symbolic link, and
/// said on stderr: its bytes are wherever the link points, not the project's, and the
/// archive or backup this feeds would carry them on (see
/// `skrib_format::media::passes_through_link`).
pub fn read_resource_blobs(
    resources: &[common::entities::Resource],
    dirs: &ProjectDirs,
) -> std::collections::BTreeMap<String, skrib::Blob> {
    let mut out = std::collections::BTreeMap::new();
    for r in resources {
        if r.kind != common::entities::ResourceKind::StoredFile {
            continue;
        }
        let path = skrib::media::resource_file(&dirs.resources, r.uid, &r.file_name);
        if own_file(&dirs.base, &path) {
            out.insert(r.uid.hyphenated().to_string(), skrib::Blob::file(path));
        }
    }
    out
}

/// Whether `path`, under `dir` (a [`ProjectDirs::base`]), is a file of the project's
/// own: there, and not reached through a symbolic link. A linked one is reported.
fn own_file(dir: &std::path::Path, path: &std::path::Path) -> bool {
    if skrib::media::passes_through_link(dir, path) {
        eprintln!(
            "skrib: leaving out {}: it is a link, not a file of the project",
            path.display()
        );
        return false;
    }
    path.is_file()
}

/// Place a loaded bundle's stored resources into the project's resources directory,
/// and remove what no resource names any more (see `media::prune_resources_dir`).
///
/// For an exploded folder every blob already is the file it would be placed on, so
/// only the prune does anything, except for a resource whose uid the load gave anew
/// (`WorkBundle::heal_resource_uids`): its blob is the file in the folder of its old
/// uid, copied here into the folder of its new one. A resource whose file the bundle
/// lacks is left as it is: missing, shown so, never a reason to refuse the project.
///
/// Every file is placed before the prune runs. The prune keeps only the folders of
/// today's uids, so run first it would delete the old uid's folder, and with it the
/// only copy of the file the copy below reads.
///
/// Rows that shared one file each get a file of their own, never two names for one
/// file (a hard link), so an application editing one does not change the other.
///
/// `at_open` says what happens to what no row names: see [`StoredAtOpen`].
pub fn write_resource_blobs(
    bundle: &skrib::WorkBundle,
    resources_dir: &std::path::Path,
    at_open: StoredAtOpen,
) -> Result<()> {
    // The files already placed from, in this pass.
    let mut placed_from: std::collections::BTreeSet<std::path::PathBuf> = Default::default();
    for r in &bundle.resources {
        let Some(blob) = bundle.resource_blobs.get(&r.uid.hyphenated().to_string()) else {
            continue;
        };
        let path = skrib::media::resource_file(resources_dir, r.uid, &r.file_name);
        // A folder project's blob already is the file in this folder, and nothing is
        // written: it may be under the name an earlier build gave it, which the prune
        // below renames to today's (see `media::prune_resources_dir`).
        if blob.path().is_some_and(|src| src.parent() == path.parent()) {
            continue;
        }
        let from_this_project = blob
            .path()
            .is_some_and(|src| src.starts_with(resources_dir));
        // From another uid's folder of this project: a row whose uid the load gave anew.
        // The uid is derived from the row, the same at every open until a save writes it
        // (see `heal_resource_uids`), so a file already in its folder is the copy an
        // earlier open made, perhaps edited since: it is the row's own, and kept.
        if from_this_project && path.is_file() {
            continue;
        }
        // From a zip's extraction, thrown away after the load: a link is safe, for the
        // first row placed from that file. From another uid's folder of this project,
        // or from a file an earlier row of this pass was placed from: a copy.
        let first_from_extraction = !from_this_project
            && blob
                .path()
                .is_none_or(|src| placed_from.insert(src.to_path_buf()));
        let placed = if first_from_extraction {
            blob.link_or_place_at(&path)
        } else {
            blob.place_at(&path)
        };
        placed.with_context(|| format!("writing resource file {}", path.display()))?;
    }
    let keep: Vec<(uuid::Uuid, String)> = bundle
        .resources
        .iter()
        .filter(|r| r.kind == common::entities::ResourceKind::StoredFile)
        .map(|r| (r.uid, r.file_name.clone()))
        .collect();
    match at_open {
        StoredAtOpen::Prune => skrib::media::prune_resources_except(
            resources_dir,
            &keep,
            &bundle.manifest.legacy_resource_dirs,
        ),
        StoredAtOpen::RenameOnly => {
            skrib::media::rename_resources_to_current_names(resources_dir, &keep)
        }
    }
    Ok(())
}

/// What an open does with the stored files no row of the project names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredAtOpen {
    /// Remove them: the folder is this installation's working copy of a
    /// single-file project, and what is left there was kept for an Undo that
    /// can no longer come.
    Prune,
    /// Remove nothing: the folder is the project itself (the folder shape),
    /// and may be half arrived from another computer. A later save removes
    /// what an earlier session's writer removed (`skrib::seal::Seal::removed`).
    RenameOnly,
}

/// Copy the open project's pictures and stored resources from `from` to `to`, for a
/// Save As that moves the project somewhere its files are not.
///
/// After a Save As the window is the new file, and every later save reads its files
/// from the new file's directories. A folder project saved as a single file keeps them
/// in the folder it came from, so without this the first save of the copy found none
/// and wrote it without its pictures. Linked when the two share a disk, copied
/// otherwise; nothing done when the directories are the same.
pub fn carry_project_files(g: &Gathered, from: &ProjectDirs, to: &ProjectDirs) -> Result<()> {
    if from.media != to.media {
        for (hash, blob) in read_asset_blobs(&g.assets, from) {
            let Some(a) = g.assets.iter().find(|a| a.content_hash == hash) else {
                continue;
            };
            let ext = skrib::media::extension_for(&a.mime_type);
            let dest = to.media.join(format!("{hash}.{ext}"));
            blob.place_at(&dest)
                .with_context(|| format!("copying media file to {}", dest.display()))?;
        }
    }
    if from.resources != to.resources {
        for r in &g.resources {
            let src = skrib::media::resource_file(&from.resources, r.uid, &r.file_name);
            if r.kind != common::entities::ResourceKind::StoredFile || !own_file(&from.base, &src) {
                continue;
            }
            let dest = skrib::media::resource_file(&to.resources, r.uid, &r.file_name);
            skrib::Blob::file(src)
                .place_at(&dest)
                .with_context(|| format!("copying resource file to {}", dest.display()))?;
        }
    }
    Ok(())
}

/// Bring into `to`, the directories of the project standing at `now`, the pictures and
/// stored files of `g` that are not there and are where a Save As took the project from.
///
/// A picture is put in the project's folder before the save that names it. One put there
/// just before a Save As took the project elsewhere came too late for the Save As, and
/// the next save would write the project without it. What cannot be brought is left where
/// it is and said on stderr: the save goes on without it, as without any missing picture.
pub(crate) fn bring_left_behind(
    g: &Gathered,
    now: &crate::disk_baseline::Stand,
    to: &ProjectDirs,
    media_root: &Path,
) {
    let bring = |src: std::path::PathBuf, dest: &Path, noted: &Path| {
        match skrib::Blob::file(src).place_at(dest) {
            // In a folder project it is there before the save that names it.
            Ok(_) => skrib::folder_state::note_own_write(noted),
            Err(e) => eprintln!("skrib: '{}' was not brought along: {e}", dest.display()),
        }
    };
    for place in now.places_left() {
        let from = ProjectDirs::of(Path::new(place), &g.work.unique_id, media_root);
        for a in g.assets.iter().filter(|_| from.media != to.media) {
            let ext = skrib::media::extension_for(&a.mime_type);
            let name = format!("{}.{ext}", a.content_hash);
            let (src, dest) = (from.media.join(&name), to.media.join(&name));
            if std::fs::symlink_metadata(&dest).is_err() && own_file(&from.base, &src) {
                bring(src, &dest, &dest);
            }
        }
        let stored = g
            .resources
            .iter()
            .filter(|r| r.kind == common::entities::ResourceKind::StoredFile);
        for r in stored.filter(|_| from.resources != to.resources) {
            let src = skrib::media::resource_file(&from.resources, r.uid, &r.file_name);
            let dest = skrib::media::resource_file(&to.resources, r.uid, &r.file_name);
            let Some(folder) = dest.parent() else {
                continue;
            };
            // The folder is there: the project has had this file, and it is gone from it.
            if std::fs::symlink_metadata(folder).is_err() && own_file(&from.base, &src) {
                bring(src, &dest, folder);
            }
        }
    }
}

/// Point at the file of every gathered asset in the project's media directory.
///
/// Nothing is read: each [`skrib::Blob`] names the file, and the writer streams or
/// links it into place, so a save never holds the project's pictures in memory.
///
/// An asset whose file is missing is *skipped*, not an error. That is the whole
/// posture of this path: an image the writer can no longer see is a smaller
/// failure than a save that refuses to run, and `from_entities` drops the row to
/// match so the bundle never carries a dangling reference. The lost row is
/// recoverable — the prose still names the hash, so restoring the file restores
/// the picture. A file reached through a symbolic link is skipped the same way, and
/// said: a picture is the project's own bytes, never a door to a file elsewhere.
pub fn read_asset_blobs(
    assets: &[common::entities::Asset],
    dirs: &ProjectDirs,
) -> std::collections::BTreeMap<String, skrib::Blob> {
    let mut out = std::collections::BTreeMap::new();
    for a in assets {
        let ext = skrib::media::extension_for(&a.mime_type);
        let path = dirs.media.join(format!("{}.{ext}", a.content_hash));
        if own_file(&dirs.base, &path) {
            out.insert(a.content_hash.clone(), skrib::Blob::file(path));
        }
    }
    out
}

/// Place a loaded bundle's asset files into the project's media directory.
///
/// A no-op for an exploded-folder project, where the media directory *is* the
/// bundle's own `assets/`: each blob already points at the file it would be
/// placed on. Only a zip needs its images moved out of the extraction to
/// somewhere the editor can read them back, which is a hard link when the
/// extraction and the media directory share a disk.
///
/// Failing here fails the load: an image the writer can see but the next save
/// cannot find would be written out of the project silently, which is the one
/// outcome worth refusing to open over.
pub fn write_asset_blobs(bundle: &skrib::WorkBundle, media_dir: &std::path::Path) -> Result<()> {
    if bundle.assets.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(media_dir)
        .with_context(|| format!("creating media dir {}", media_dir.display()))?;
    for a in &bundle.assets {
        let ext = skrib::media::extension_for(&a.mime_type);
        let path = media_dir.join(format!("{}.{ext}", a.content_hash));
        // Content-addressed: a file already there under this name has these
        // bytes, so re-writing it would be pure cost.
        if path.exists() {
            continue;
        }
        let blob = bundle
            .asset_blobs
            .get(&a.content_hash)
            .ok_or_else(|| anyhow!("bundle lists asset {} with no bytes", a.file_name))?;
        // From a zip's extraction, thrown away after the load: a link is safe.
        blob.link_or_place_at(&path)
            .with_context(|| format!("writing media file {}", path.display()))?;
    }
    Ok(())
}

/// What a write does with the project's history log.
///
/// The log is the one part of a bundle that does not come from the store, so
/// `from_entities` cannot produce it and every write path has to say what it
/// wants — see [`skrib_format::history`].
pub enum HistoryAction {
    /// Carry the log at `source` through unchanged. For `save_as` (a copy of the
    /// same state, under a new name) and `backup_now` (a snapshot of it): neither
    /// is a new edit, so neither may stamp a new entry — but both must preserve
    /// what is there, or a restore would come back with the history erased.
    Carry { source: String },
    /// Carry the log at `source` forward **and record this save into it**, then
    /// thin. Only `save_work` does this: it is the only path that represents the
    /// writer having actually changed something.
    Record {
        source: String,
        policy: skrib::retention::RetentionPolicy,
        min_keep: u32,
        /// What to do when the log at `source` is there and cannot be read.
        unreadable: UnreadablePast,
    },
}

/// What a recording save does about a history it cannot read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnreadablePast {
    /// Write nothing and say so ([`crate::disk_baseline::Refusal::HistoryUnreadable`]).
    Stop,
    /// The writer has decided: save without it, starting a new log.
    LeaveBehind,
}

impl HistoryAction {
    /// The bundle this write derives from. Both variants have one, and the
    /// carry-through read needs it without caring which variant it is.
    pub fn source(&self) -> &str {
        match self {
            Self::Carry { source } | Self::Record { source, .. } => source,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// "Every `BinderItem` uid this project holds" — the prune list a
// [`crate::lifecycle`] listener works from, since no cascade ever reaches one.
//
// **Both forms live here, side by side, on purpose.** A project's item tree is
// reachable through two different types — `Gathered` on the way out and
// `LoadedWork` on the way in — so one function cannot serve both without a trait
// neither shape otherwise needs. Co-locating them is what stops the pair
// drifting: changing what "live" means (excluding trashed items, say, or adding
// a new child collection) has to be done twice, and a reader who finds one
// cannot miss the other.
//
// There is a third answer, deliberately not here: `new_work_uc` collects uids as
// it *creates* the items, because a brand-new project has no tree to walk yet.
// ─────────────────────────────────────────────────────────────────────────────

/// From the ordered read a save is built from.
pub(crate) fn live_binder_item_uids(g: &Gathered) -> Vec<uuid::Uuid> {
    g.binders
        .iter()
        .flat_map(|b| b.items.iter().map(|i| i.item.uid))
        .collect()
}

/// From the neutral graph a load materialises. These are the uids the bundle
/// carries, which the materialiser preserves verbatim.
pub(crate) fn loaded_binder_item_uids(loaded: &skrib_format::LoadedWork) -> Vec<uuid::Uuid> {
    loaded
        .binders
        .iter()
        .flat_map(|b| b.items.iter().map(|i| i.item.uid))
        .collect()
}

/// Whether the bundle at `source` is another project than the one being written,
/// whose `unique_id` is `unique_id`.
///
/// A save reads the history log and the files the format does not model from its
/// source, which for an ordinary save is the project's own file. When a New Work
/// the writer agreed to let replace a project is first saved, that file is the
/// project it replaces, and carrying its log forward would put every version of the
/// replaced manuscript inside the new one, to travel with it wherever it is sent.
/// Only a readable manifest naming another project counts: a source with no manifest
/// (none yet, or a legacy file) has nothing of another project's to carry.
pub(crate) fn holds_another_project(source: &str, unique_id: &str) -> bool {
    if unique_id.is_empty() {
        return false;
    }
    match skrib::peek_manifest(source) {
        Ok(manifest) => {
            let theirs = &manifest.work.unique_id;
            !theirs.is_empty() && theirs != unique_id
        }
        Err(_) => false,
    }
}

// Nine, two over clippy's line: `work` and `kind` both answer the seam's "which
// write is this, for which open project", and are passed straight through to
// `bundle_contributors::collect` and `LifecycleEvent::Saved`; `before_replace` is
// the caller's last look at the disk, asked when the write can still be called off.
#[allow(clippy::too_many_arguments)]
pub fn serialize_and_write(
    g: &Gathered,
    work: common::open_work::OpenWork,
    target: String,
    shape: SkribShape,
    shape_tag: ShapeTag,
    dirs: &ProjectDirs,
    history: HistoryAction,
    kind: crate::lifecycle::SaveKind,
    before_replace: &mut dyn FnMut() -> Result<()>,
    folder: Option<&mut skrib::FolderTerms>,
) -> Result<(String, skrib::Written)> {
    write_project(
        g,
        work,
        target,
        shape,
        shape_tag,
        dirs,
        history,
        kind,
        before_replace,
        folder,
        Mark::Nothing,
    )
    .map(|(target, written, _)| (target, written))
}

/// [`serialize_and_write`] of a version being put back in the project's place, as
/// the project (a version kept aside, restored): the same write, its record saying
/// the file is the project. A version kept of a copy brought in says it was written
/// as the copy; at the project's place it is the project. A Save As that is not
/// this (a copy saved under another name) still says what the file is.
#[allow(clippy::too_many_arguments)]
pub fn serialize_and_write_putting_back(
    g: &Gathered,
    work: common::open_work::OpenWork,
    target: String,
    shape: SkribShape,
    shape_tag: ShapeTag,
    dirs: &ProjectDirs,
    history: HistoryAction,
    kind: crate::lifecycle::SaveKind,
    before_replace: &mut dyn FnMut() -> Result<()>,
    folder: Option<&mut skrib::FolderTerms>,
) -> Result<(String, skrib::Written)> {
    write_project(
        g,
        work,
        target,
        shape,
        shape_tag,
        dirs,
        history,
        kind,
        before_replace,
        folder,
        Mark::PutBack,
    )
    .map(|(target, written, _)| (target, written))
}

/// [`serialize_and_write`] of the project's own file when a copy of it is about
/// to be written for another computer: the same save, with the state it puts
/// down marked, in the project's own record, as existing elsewhere under
/// `copied_out`.
///
/// The copy holds the same mark and the snapshot. This one is what lets the
/// project still say, after its ancestry has moved on, that the copy brought
/// back started from one of its states.
#[allow(clippy::too_many_arguments)]
pub fn serialize_and_write_copied_out(
    g: &Gathered,
    work: common::open_work::OpenWork,
    target: String,
    shape: SkribShape,
    shape_tag: ShapeTag,
    dirs: &ProjectDirs,
    history: HistoryAction,
    before_replace: &mut dyn FnMut() -> Result<()>,
    folder: Option<&mut skrib::FolderTerms>,
    copied_out: &str,
) -> Result<(String, skrib::Written)> {
    write_project(
        g,
        work,
        target,
        shape,
        shape_tag,
        dirs,
        history,
        crate::lifecycle::SaveKind::Save,
        before_replace,
        folder,
        Mark::CopiedOut(copied_out),
    )
    .map(|(target, written, _)| (target, written))
}

/// What a write adds to the record beside the state it names.
#[derive(Clone, Copy)]
enum Mark<'a> {
    Nothing,
    /// A version written back in the project's place, as the project: its
    /// record stops saying it was written as a copy
    /// (`skrib::lineage::Record::settle_as_the_project`).
    PutBack,
    /// The project's own file, a copy of which is about to be written.
    CopiedOut(&'a str),
    /// The copy.
    Copy(&'a SharedCopy),
}

/// What a copy written for another computer adds to an ordinary write.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SharedCopy {
    /// What the writer calls the copy, kept in its lineage. May be empty.
    pub label: String,
    /// The folder the project's linked files are stored relative to: the project's
    /// own, not the copy's. The copy then holds the very content the project does,
    /// so the two compare as identical until one of them changes, and a copy brought
    /// back to where the project lives finds its linked files again. `None` (a
    /// project never saved) takes the folder the copy goes to.
    pub link_base: Option<std::path::PathBuf>,
}

/// [`serialize_and_write`] for a copy meant for another computer: the same write,
/// with the copy's state marked as existing elsewhere and kept as a snapshot in
/// the copy (`skrib_format::lineage::Lineage::share`). Also returns the name of
/// the state the copy holds.
#[allow(clippy::too_many_arguments)]
pub fn serialize_and_write_shared(
    g: &Gathered,
    work: common::open_work::OpenWork,
    target: String,
    shape: SkribShape,
    shape_tag: ShapeTag,
    dirs: &ProjectDirs,
    history: HistoryAction,
    before_replace: &mut dyn FnMut() -> Result<()>,
    shared: &SharedCopy,
) -> Result<(String, skrib::Written, String)> {
    write_project(
        g,
        work,
        target,
        shape,
        shape_tag,
        dirs,
        history,
        crate::lifecycle::SaveKind::Copy,
        before_replace,
        None,
        Mark::Copy(shared),
    )
}

#[allow(clippy::too_many_arguments)]
fn write_project(
    g: &Gathered,
    work: common::open_work::OpenWork,
    target: String,
    shape: SkribShape,
    shape_tag: ShapeTag,
    dirs: &ProjectDirs,
    history: HistoryAction,
    kind: crate::lifecycle::SaveKind,
    before_replace: &mut dyn FnMut() -> Result<()>,
    folder: Option<&mut skrib::FolderTerms>,
    mark: Mark<'_>,
) -> Result<(String, skrib::Written, String)> {
    // A single file is replaced whole; a folder is written file by file, and what no
    // list names stays in it. So a project never goes into the folder of another one,
    // whose files it would then carry as its own. Every caller refuses such a folder
    // before this; no route may write into one because a caller forgot to.
    if shape == SkribShape::ExplodedFolder && holds_another_project(&target, &g.work.unique_id) {
        return Err(anyhow!(
            "'{target}' already holds another project; nothing was written"
        ));
    }
    // And one file never goes by the name of a folder project's list: it could be
    // neither saved again nor opened. A project that opened can always be saved: one
    // called `Project.skrib` is written back there, whatever became of the file since.
    let place = Path::new(&target);
    let opened = || {
        g.work_info.as_ref().and_then(|wi| wi.file_name.as_deref()) == Some(target.as_str())
            || skrib::is_whole_project(place)
    };
    if shape != SkribShape::ExplodedFolder
        && (place.is_dir()
            || place.file_name().is_some_and(|n| n == skrib::MANIFEST_NAME)
            || (skrib::is_folder_or_its_manifest(place) && !opened()))
    {
        return Err(anyhow!(
            "one file cannot be written at '{target}': a folder is there, or it is the name of the list of a project kept as a folder; nothing was written"
        ));
    }
    let mut bundle = skrib::from_entities(
        &g.work,
        &g.tags,
        &g.dict_words,
        &g.text_replacement_rules,
        &g.note_templates,
        &g.statuses,
        &g.assets,
        read_asset_blobs(&g.assets, dirs),
        &g.resources,
        read_resource_blobs(&g.resources, dirs),
        g.smart_punctuation.as_ref(),
        &g.trash_infos,
        &g.paces,
        &g.progress_snapshots,
        &g.comments,
        &g.footnotes,
        &g.binders,
        shape_tag,
    );
    // A linked file's path is stored relative to the folder holding the project, so the
    // link moves with the project and its research. Made relative to where THIS bundle
    // goes: a Save As elsewhere stores the paths as seen from there.
    let link_base = match mark {
        Mark::Copy(shared) => shared.link_base.clone(),
        _ => None,
    }
    .or_else(|| skrib::media::link_base(std::path::Path::new(&target)));
    skrib::media::relativise_links(&mut bundle, link_base.as_deref());
    // Asked here, merged below. The gap is only an economy: `collect` clones the
    // bundle to fingerprint it, and doing that before `carry::load` means not
    // copying a project's unmodelled files for nothing. Correctness does not
    // rest on it — `manuscript_fingerprint` drops `carried` wherever it is asked,
    // which is what stops an extension's own bytes from looking like an edit to
    // the book.
    let contributed = crate::bundle_contributors::collect(&bundle, work, &g.work.unique_id, kind);

    // A source holding another project is one this write replaces, not one it goes
    // on from: its history and the files it carries are that project's own.
    let foreign = holds_another_project(history.source(), &g.work.unique_id);

    // Files the format does not model travel with the project, on every write
    // path. Read from the *source* bundle, never the target: `save_as` and
    // `backup_now` must bring the original's unmodelled files with them, and
    // reading the target would carry a backup's own stale contents instead.
    //
    // Both `HistoryAction` variants name the same source for the same reason,
    // so this is lifted out of the match rather than repeated inside it — one
    // write path forgetting the call is how a writer loses data silently.
    bundle.carried = if foreign {
        Default::default()
    } else {
        skrib::carry::load_for_save(history.source(), &bundle.resources)?
    };

    // The contributors' files then land **over** the on-disk read. That
    // direction is the whole point of the hook and is the only correct one:
    // what a contributor holds in memory is current, what `carry::load` found
    // on disk is whatever the last save left there. Merging disk second would
    // write the stale copy back over every live change, which is the exact bug
    // this hook exists to prevent.
    for (path, bytes) in contributed {
        bundle.carried.insert(path, skrib::CarriedFile::new(bytes));
    }

    // A history that is there and cannot be read stops the write, as a state the
    // writer answers (try again, or save without it): carrying an empty log in its
    // place would erase the project's past without a word.
    //
    // A copy (Save As, a rescue copy) is different: the project it derives from is
    // left as it is, unreadable history included, so nothing is erased by carrying
    // what can be read, and refusing would close the writer's way out.
    let strict = |source: &str| -> Result<skrib::history::HistoryLog> {
        skrib::history::try_load(source).map_err(|e| {
            eprintln!("skrib: {e}");
            anyhow::Error::new(crate::disk_baseline::Refused::bare(
                crate::disk_baseline::Refusal::HistoryUnreadable,
            ))
        })
    };
    // The lineage is read off the same source, for the same reason the history is:
    // it lives in the file. It cannot stop a write: one that cannot be read is
    // one this write starts again.
    let mut lineage = if foreign {
        skrib::lineage::Lineage::default()
    } else {
        skrib::lineage::load(history.source())
    };
    // The file may be one this session never held: see `own_line`.
    let marks = if foreign {
        Marks::default()
    } else {
        own_line(&mut lineage, work, &g.work.unique_id)
    };
    // One moment for the whole write: the versions the history records and the
    // state the record names are of the same save, and a comparison later tells
    // a version from before a copy was written from one after it by this moment
    // (`skrib::lineage::text_bases`).
    let now = chrono::Utc::now();
    let stamped_at = now.to_rfc3339();
    let records = matches!(history, HistoryAction::Record { .. });
    match history {
        HistoryAction::Carry { source } => {
            bundle.history = if foreign {
                Default::default()
            } else {
                skrib::history::load(&source)
            };
            marks.apply(&mut bundle.history);
        }
        HistoryAction::Record {
            source,
            policy,
            min_keep,
            unreadable,
        } => {
            bundle.history = if foreign || unreadable == UnreadablePast::LeaveBehind {
                Default::default()
            } else {
                strict(&source)?
            };
            marks.apply(&mut bundle.history);
            skrib::history::record(&mut bundle, now);
            skrib::history::thin(&mut bundle.history, &policy, min_keep, now);
        }
    }
    // Every write names the state it puts down, and moves the head to it when it
    // is another one. Named last, with the carried and contributed files in place:
    // they are part of the content. A copy of the state the source already holds (a
    // Save As, a backup of a saved project) names the same state and changes nothing.
    let state = skrib::lineage::state_fingerprint(&bundle);
    // A source holding another project gave no record, and the session of a
    // project just created was opened on no state: nothing of the file replaced
    // is put on record.
    stamp_lineage(&mut lineage, work, &g.work.unique_id, &state, &stamped_at);
    // A version put back in the project's place is the project.
    if matches!(mark, Mark::PutBack)
        && let Some(record) = &mut lineage.record
    {
        record.settle_as_the_project();
    }
    // A copy written earlier whose mark is still waiting: a write of the
    // project, not of a copy of it, puts it down.
    if !foreign && !matches!(mark, Mark::Copy(_)) {
        put_down_pending_marks(&mut lineage, work, &g.work.unique_id);
    }
    match mark {
        Mark::Nothing | Mark::PutBack => {}
        Mark::CopiedOut(label) => {
            lineage.mark_copied_out(label, &stamped_at);
        }
        Mark::Copy(shared) => lineage.share(&bundle, &shared.label, &stamped_at),
    }
    bundle.lineage = lineage;
    // A write stopped half way may have put this record down already: the next
    // one finds it this session's own (`own_line`).
    attempting(
        work,
        &g.work.unique_id,
        bundle.lineage.record.as_ref(),
        records.then_some(stamped_at.as_str()),
    );
    // A copy goes into the folder the writer chose, or nowhere: its folder is never
    // made, even one removed since it was looked at (`write_shared_copy`).
    let write = match (&mark, shape) {
        (Mark::Copy(_), SkribShape::ZipFile) => {
            skrib::write_zip_in_existing_folder(&target, &bundle, before_replace)
        }
        _ => skrib::write_bundle_guarded(&target, shape, &bundle, before_replace, folder),
    };
    let written = write.map_err(|e| {
        // Neither is a failure to word: the caller turns it into an outcome.
        if let Some(refused) = e.downcast_ref::<crate::disk_baseline::Refused>() {
            return anyhow::Error::new(refused.clone());
        }
        if let Some(changed) = e.downcast_ref::<skrib::FolderChanged>() {
            return anyhow::Error::new(crate::disk_baseline::Refused::from_changed(changed));
        }
        anyhow!("writing '{target}': {e:#}")
    })?;
    // Whether this was the project's own file is the caller's to say (`landed`,
    // `became`), once it knows. A copy for another computer never is.
    if !matches!(mark, Mark::Copy(_)) {
        wrote_lineage(work, &g.work.unique_id, &target, &bundle.lineage);
    }
    // The backend seam's "a write landed" hook, beside the contributor call it
    // mirrors: same function, same `unique_id`, same once-per-write cardinality
    // that both get here for free.
    if crate::lifecycle::has_listeners() {
        crate::lifecycle::notify(crate::lifecycle::LifecycleEvent::Saved {
            work,
            unique_id: g.work.unique_id.clone(),
            path: target.clone(),
            kind,
            live_binder_item_uids: live_binder_item_uids(g),
        });
    }
    Ok((target, written, state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::entities::{Asset, Resource, ResourceKind};

    fn stored(uid: u128, file_name: &str) -> Resource {
        Resource {
            uid: uuid::Uuid::from_u128(uid),
            kind: ResourceKind::StoredFile,
            file_name: file_name.into(),
            ..Default::default()
        }
    }

    /// A stored row of a bundle, with `uid`, as a folder project lists it.
    fn stored_row(file_id: u64, uid: uuid::Uuid, file_name: &str) -> skrib::ResourceFile {
        skrib::ResourceFile {
            file_id,
            uid,
            created_at: String::new(),
            updated_at: String::new(),
            title: file_name.into(),
            description: String::new(),
            kind: ResourceKind::StoredFile,
            location: String::new(),
            file_name: file_name.into(),
            mime_type: "application/pdf".into(),
            byte_size: 8,
            content_hash: String::new(),
            width: 0,
            height: 0,
            path: skrib::slug::resource_relpath(uid, file_name),
        }
    }

    /// A folder project whose rows name the stored file in the folder of `uid`, with
    /// that file on disk, healed the way a load heals it. Returns the bundle and the
    /// file's path.
    fn healed_folder_project(
        resources_dir: &std::path::Path,
        uid: uuid::Uuid,
        rows: usize,
    ) -> (skrib::WorkBundle, std::path::PathBuf) {
        let name = "Village map.pdf";
        let file = skrib::media::resource_file(resources_dir, uid, name);
        std::fs::create_dir_all(file.parent().expect("parent")).expect("folder");
        std::fs::write(&file, b"%PDF-1.7").expect("write");
        let mut bundle = crate::save_load_test::sample_bundle();
        bundle.resources = (0..rows)
            .map(|i| stored_row(800 + i as u64, uid, name))
            .collect();
        bundle.resource_blobs = std::collections::BTreeMap::from([(
            uid.hyphenated().to_string(),
            skrib::Blob::file(file.clone()),
        )]);
        bundle.heal_resource_uids();
        (bundle, file)
    }

    /// A stored resource with no uid gets one as the project opens, and its file moves
    /// to the new uid's folder.
    ///
    /// The prune used to run first: it kept only today's uids, so it deleted the old
    /// folder, and the copy then read the file it had just deleted. The open failed and
    /// the only copy of the file was gone.
    #[test]
    fn a_resource_given_a_new_uid_on_open_keeps_its_file() {
        let dir = tempfile::tempdir().expect("tmp");
        let resources_dir = dir.path().join("resources");
        let (bundle, old) = healed_folder_project(&resources_dir, uuid::Uuid::nil(), 1);
        let r = &bundle.resources[0];
        assert!(!r.uid.is_nil());

        write_resource_blobs(&bundle, &resources_dir, StoredAtOpen::Prune)
            .expect("the open places the file");

        let new = skrib::media::resource_file(&resources_dir, r.uid, &r.file_name);
        assert_eq!(std::fs::read(&new).ok().as_deref(), Some(&b"%PDF-1.7"[..]));
        assert!(
            !old.exists(),
            "the nil folder, which no row names now, is pruned"
        );
    }

    /// Two rows that shared one uid each keep a copy of the file, not two names for one
    /// file: an application editing one must not change the other.
    #[test]
    fn rows_that_shared_a_uid_each_keep_their_own_copy() {
        let dir = tempfile::tempdir().expect("tmp");
        let resources_dir = dir.path().join("resources");
        let shared = uuid::Uuid::from_u128(7);
        let (bundle, kept) = healed_folder_project(&resources_dir, shared, 2);
        let other = bundle
            .resources
            .iter()
            .find(|r| r.uid != shared)
            .expect("the second row got a uid of its own");

        write_resource_blobs(&bundle, &resources_dir, StoredAtOpen::Prune)
            .expect("the open places the file");

        let copy = skrib::media::resource_file(&resources_dir, other.uid, &other.file_name);
        assert_eq!(std::fs::read(&copy).ok().as_deref(), Some(&b"%PDF-1.7"[..]));
        // Rewritten in place, as an editor saving over the file does.
        std::fs::write(&kept, b"%PDF-2.0 edited").expect("edit");
        assert_eq!(
            std::fs::read(&copy).ok().as_deref(),
            Some(&b"%PDF-1.7"[..]),
            "editing one row's file changed the other's"
        );
    }

    /// A folder project whose `resources.ron` gives a stored file no uid, opened again and
    /// again with nothing saved in between: the file is there after every open.
    ///
    /// An open gives the row a uid and copies the file into that uid's folder, but marks
    /// nothing unsaved, so `resources.ron` keeps no uid. Each open used to give another
    /// one: the second open pruned the folder the first had copied the file into, and the
    /// nil folder was already gone, so the file was lost.
    #[test]
    fn a_healed_resource_keeps_its_file_through_opens_without_a_save() {
        let dir = tempfile::tempdir().expect("tmp");
        let project = dir.path().join("Novel");
        let path = project.to_str().expect("utf-8").to_string();
        let name = "Village map.pdf";
        let nil = uuid::Uuid::nil();
        let mut bundle = crate::save_load_test::sample_bundle();
        bundle.resources = vec![stored_row(800, nil, name)];
        bundle.resource_blobs = std::collections::BTreeMap::from([(
            nil.hyphenated().to_string(),
            skrib::Blob::from(b"%PDF-1.7".to_vec()),
        )]);
        skrib::write_bundle(&path, SkribShape::ExplodedFolder, &bundle).expect("write");
        let resources_dir = project.join(skrib::slug::RESOURCES_DIR);

        let mut uids = Vec::new();
        for open in 1..=3 {
            let mut loaded = skrib::read_bundle(&path).expect("open");
            assert_eq!(loaded.resources[0].uid, nil, "nothing saved the healed uid");
            loaded.heal_resource_uids();
            write_resource_blobs(&loaded, &resources_dir, StoredAtOpen::Prune)
                .expect("the open places the file");
            let r = &loaded.resources[0];
            let file = skrib::media::resource_file(&resources_dir, r.uid, &r.file_name);
            assert_eq!(
                std::fs::read(&file).ok().as_deref(),
                Some(&b"%PDF-1.7"[..]),
                "the file is gone after open {open}"
            );
            uids.push(r.uid);
        }
        assert!(uids.windows(2).all(|w| w[0] == w[1]), "{uids:?}");
    }

    /// Two rows of a single-file project that shared one uid: placed from the one file
    /// the archive was extracted to, each gets a file of its own, not a second name for
    /// the first one's, so editing one does not change the other.
    #[test]
    fn rows_that_shared_a_uid_in_a_zip_each_get_their_own_file() {
        let dir = tempfile::tempdir().expect("tmp");
        let extraction = dir.path().join("extraction");
        let shared = uuid::Uuid::from_u128(7);
        let name = "Village map.pdf";
        let src = skrib::media::resource_file(&extraction, shared, name);
        std::fs::create_dir_all(src.parent().expect("parent")).expect("folder");
        std::fs::write(&src, b"%PDF-1.7").expect("write");
        let mut bundle = crate::save_load_test::sample_bundle();
        bundle.resources = vec![stored_row(800, shared, name), stored_row(801, shared, name)];
        bundle.resource_blobs = std::collections::BTreeMap::from([(
            shared.hyphenated().to_string(),
            skrib::Blob::file(src),
        )]);
        bundle.heal_resource_uids();
        let resources_dir = dir.path().join("media").join("resources");

        write_resource_blobs(&bundle, &resources_dir, StoredAtOpen::Prune)
            .expect("the open places the files");

        let files: Vec<std::path::PathBuf> = bundle
            .resources
            .iter()
            .map(|r| skrib::media::resource_file(&resources_dir, r.uid, &r.file_name))
            .collect();
        // Rewritten in place, as an application saving over the file does.
        std::fs::write(&files[0], b"%PDF-2.0 edited").expect("edit");
        assert_eq!(
            std::fs::read(&files[1]).ok().as_deref(),
            Some(&b"%PDF-1.7"[..]),
            "editing one row's file changed the other's"
        );
    }

    /// A save, a backup and a Save As read the project's stored files and pictures
    /// through these, and a link among them points at bytes that are not the project's:
    /// a folder project from elsewhere could otherwise carry `~/.ssh/id_rsa` into the
    /// archive or backup the writer makes of it.
    #[cfg(unix)]
    #[test]
    fn a_stored_file_or_picture_that_is_a_link_is_not_read() {
        let dir = tempfile::tempdir().expect("tmp");
        let secret = dir.path().join("id_rsa");
        std::fs::write(&secret, b"PRIVATE KEY").expect("write");
        let resources_dir = dir.path().join("resources");
        let dirs = ProjectDirs {
            media: dir.path().join("assets"),
            resources: resources_dir.clone(),
            base: dir.path().to_path_buf(),
        };
        let own = stored(1, "Village map.pdf");
        let linked = stored(2, "Tide tables.pdf");
        for r in [&own, &linked] {
            let folder = resources_dir.join(r.uid.hyphenated().to_string());
            std::fs::create_dir_all(&folder).expect("folder");
        }
        std::fs::write(
            skrib::media::resource_file(&resources_dir, own.uid, &own.file_name),
            b"%PDF",
        )
        .expect("write");
        std::os::unix::fs::symlink(
            &secret,
            skrib::media::resource_file(&resources_dir, linked.uid, &linked.file_name),
        )
        .expect("link");

        let blobs = read_resource_blobs(&[own.clone(), linked.clone()], &dirs);
        assert_eq!(
            blobs.keys().cloned().collect::<Vec<_>>(),
            vec![own.uid.hyphenated().to_string()]
        );

        let media_dir = dir.path().join("assets");
        std::fs::create_dir_all(&media_dir).expect("folder");
        let picture = Asset {
            content_hash: "hash-of-map".into(),
            mime_type: "image/png".into(),
            ..Default::default()
        };
        std::os::unix::fs::symlink(&secret, media_dir.join("hash-of-map.png")).expect("link");
        assert!(read_asset_blobs(&[picture], &dirs).is_empty());
    }

    /// A Save As that moves the project's files copies only its own, never a linked one.
    #[cfg(unix)]
    #[test]
    fn a_save_as_does_not_copy_a_linked_stored_file() {
        let dir = tempfile::tempdir().expect("tmp");
        let secret = dir.path().join("id_rsa");
        std::fs::write(&secret, b"PRIVATE KEY").expect("write");
        let from = ProjectDirs {
            media: dir.path().join("from-media"),
            resources: dir.path().join("from"),
            base: dir.path().to_path_buf(),
        };
        let to = ProjectDirs {
            media: dir.path().join("to-media"),
            resources: dir.path().join("to"),
            base: dir.path().to_path_buf(),
        };
        let linked = stored(2, "Tide tables.pdf");
        let src = skrib::media::resource_file(&from.resources, linked.uid, &linked.file_name);
        std::fs::create_dir_all(src.parent().expect("parent")).expect("folder");
        std::os::unix::fs::symlink(&secret, &src).expect("link");
        let g = Gathered {
            work: Default::default(),
            tags: Vec::new(),
            dict_words: Vec::new(),
            text_replacement_rules: Vec::new(),
            note_templates: Vec::new(),
            statuses: Vec::new(),
            assets: Vec::new(),
            resources: vec![linked.clone()],
            smart_punctuation: None,
            trash_infos: Vec::new(),
            paces: Vec::new(),
            progress_snapshots: Vec::new(),
            comments: Vec::new(),
            footnotes: Vec::new(),
            binders: Vec::new(),
            work_info: None,
        };
        carry_project_files(&g, &from, &to).expect("carried");
        assert!(
            !skrib::media::resource_file(&to.resources, linked.uid, &linked.file_name).exists()
        );
    }

    /// A folder project whose whole `resources/` or `assets/` folder is a link: the
    /// link is judged from the project folder, not from the folder it replaces, so a
    /// save or a backup reads none of what it points at.
    #[cfg(unix)]
    #[test]
    fn a_folder_projects_linked_resources_or_assets_folder_is_not_read() {
        let dir = tempfile::tempdir().expect("tmp");
        let elsewhere = dir.path().join("elsewhere");
        let r = stored(3, "Thesis.odt");
        let uid_folder = elsewhere.join(r.uid.hyphenated().to_string());
        std::fs::create_dir_all(&uid_folder).expect("folder");
        std::fs::write(uid_folder.join("Thesis.odt"), b"outside").expect("write");
        std::fs::write(elsewhere.join("hash-of-map.png"), b"outside").expect("write");
        let project = dir.path().join("Novel");
        std::fs::create_dir_all(&project).expect("folder");
        std::fs::write(project.join("project.skrib"), b"").expect("manifest");
        std::os::unix::fs::symlink(&elsewhere, project.join("resources")).expect("link");
        std::os::unix::fs::symlink(&elsewhere, project.join("assets")).expect("link");

        let dirs = ProjectDirs::of(&project, "uid", &dir.path().join("data"));
        assert_eq!(dirs.base, project);
        assert!(read_resource_blobs(std::slice::from_ref(&r), &dirs).is_empty());
        let picture = Asset {
            content_hash: "hash-of-map".into(),
            mime_type: "image/png".into(),
            ..Default::default()
        };
        assert!(read_asset_blobs(&[picture], &dirs).is_empty());
    }
}
