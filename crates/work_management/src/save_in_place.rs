// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The save of a project into its own file, once its content is gathered.
//!
//! `save_work` is this and nothing else. It lives here so that the one other
//! caller, the writing of a copy for another computer, saves the project exactly
//! as a save does (the same look at the disk before and at the last moment, the
//! same history, the same baseline afterwards) before it writes the copy.

use crate::SaveResultDto;
use crate::disk_baseline::{self, Expect, Stand};
use crate::work_io::{self, Gathered};
use anyhow::Result;
use std::path::Path;

/// What a save in place is told.
pub struct Terms<'a> {
    /// Where to write; empty for the project's own path.
    pub file_name: &'a str,
    /// The root the project's pictures and stored files are resolved from.
    pub media_root: &'a str,
    /// The digest of the one file on disk the save may replace although it is
    /// not the one the session knows; empty for none.
    pub replace: &'a str,
    /// Leave behind a history that cannot be read instead of stopping.
    pub without_history: bool,
    /// The name of a copy about to be written for another computer: the state
    /// this save puts down is marked, in the project's own record, as existing
    /// elsewhere under that name.
    pub copied_out: Option<&'a str>,
    /// What the session must still expect at the project's path for this save
    /// to go ahead: what an earlier write of this session left there
    /// ([`run_leaving`]). `None` for no such condition. A save of the project
    /// that came in between moved what the session expects, and is not written
    /// over by this one, which holds what was gathered before it.
    pub over: Option<&'a Expect>,
    /// Where the project stood before `g` was gathered
    /// ([`disk_baseline::stand_at`]), its information in `g` put right by it
    /// ([`Stand::lead`]).
    pub since: Option<&'a Stand>,
}

/// Save the gathered project `g`, open as `work`, as `terms` say.
///
/// A save the look at the disk stopped is not an error: the result says which
/// refusal, and nothing was written.
///
/// When a Save As has made another file the project since `g` was gathered, that file is
/// where this goes, and `g` is told so. When something read later has already been saved
/// there, it holds all that `g` does, and nothing is written.
pub fn run(
    g: &mut Gathered,
    work: common::open_work::OpenWork,
    terms: &Terms<'_>,
) -> Result<SaveResultDto> {
    run_leaving(g, work, terms).map(|(saved, _)| saved)
}

/// [`run`], also returning what the session expects at the project's path once
/// the save is done: what it left there, for [`Terms::over`]. `None` when the
/// save was refused, or did not write the project's own file.
pub fn run_leaving(
    g: &mut Gathered,
    work: common::open_work::OpenWork,
    terms: &Terms<'_>,
) -> Result<(SaveResultDto, Option<Expect>)> {
    // A save that names no path is into the project's own, and so is one that names the
    // place the project had as it was gathered.
    let own_path = terms.file_name.is_empty()
        || terms
            .since
            .is_some_and(|since| since.path() == disk_baseline::key(Path::new(terms.file_name)));
    // Noted by the caller, or by nobody for a store filled by hand.
    let since = terms
        .since
        .cloned()
        .or_else(|| own_path.then(|| disk_baseline::stand(work)).flatten());
    loop {
        let now = since.as_ref().map(Stand::now);
        let mut file_name = terms.file_name;
        if own_path
            && let (Some(since), Some(now)) = (&since, &now)
            && since.path() != now.path()
        {
            now.lead(&mut g.work_info);
            file_name = now.named().unwrap_or(file_name);
        }
        let (target, shape, tag) = work_io::resolve_target(file_name, g.work_info.as_ref(), None)?;
        // One write at a time into this path, held across the check and the write.
        let lock = disk_baseline::lock(Path::new(&target));
        let _writing = disk_baseline::guard(&lock);
        // While this waited, a Save As may have taken the project elsewhere: this goes
        // there. Once for each Save As that lands, no more.
        let moved = |now: &Stand| now.path() != now.now().path();
        if own_path && now.as_ref().is_some_and(moved) {
            continue;
        }
        let now = now.map(|now| now.now());
        return write_here(g, work, terms, target, shape, tag, own_path, now.as_ref());
    }
}

/// The save into `target`, its lock held. `now` is where the project stands, and
/// `own_path` whether `target` is its place.
#[allow(clippy::too_many_arguments)]
fn write_here(
    g: &Gathered,
    work: common::open_work::OpenWork,
    terms: &Terms<'_>,
    target: String,
    shape: skrib_format::SkribShape,
    tag: skrib_format::ShapeTag,
    own_path: bool,
    now: Option<&Stand>,
) -> Result<(SaveResultDto, Option<Expect>)> {
    let path = Path::new(&target).to_path_buf();
    // Before anything is read from the project on disk (its history, the files
    // it carries): a project that is not the one this session knows is not read
    // as if it were, and a cloud placeholder is not pulled down by the read.
    let expect = now.map(|now| now.expectation(&path, own_path));
    let look = |replace: &str| match &expect {
        Some(expect) => disk_baseline::check_against(expect, &path, replace),
        None => Ok(()),
    };
    if let Some(over) = terms.over
        && expect.as_ref() != Some(over)
    {
        return Err(anyhow::Error::new(SavedSince(path)));
    }
    if let Err(refused) = look(terms.replace) {
        return Ok((refused_result(target, &refused), None));
    }
    let saved = |output_path| SaveResultDto {
        output_path,
        outcome: disk_baseline::OUTCOME_SAVED.to_string(),
        detail: String::new(),
    };
    if own_path && now.is_some_and(Stand::overtaken) {
        // What was read later holds all of it but the mark of the copy, which nobody but
        // this would put down: said, for the caller to leave it to the next save.
        if terms.copied_out.is_some() {
            return Err(anyhow::Error::new(SavedSince(path)));
        }
        // As long as what holds it all is there. The writer's word (`terms.replace`) was
        // about the file they saw: with another since, or none, they are asked again.
        return Ok(match look("") {
            Ok(()) => (saved(target), expect),
            Err(refused) => (refused_result(target, &refused), None),
        });
    }
    // The per-project media directory, resolved from the caller's root: at this
    // point the Work is in hand, so its `unique_id` is known and the fallback
    // key is never needed.
    let media_root = Path::new(terms.media_root);
    let dirs = work_io::ProjectDirs::of(&path, &g.work.unique_id, media_root);
    if own_path && let Some(now) = now {
        work_io::bring_left_behind(g, now, &dirs, media_root);
    }
    // A save overwrites the project in place, so the file we are about to replace
    // is also the file whose history we carry forward: read it, append this state,
    // thin, write. This is the *only* write path that records — see `HistoryAction`.
    let history = work_io::HistoryAction::Record {
        source: target.clone(),
        policy: skrib_format::history::DEFAULT_POLICY,
        min_keep: skrib_format::history::DEFAULT_MIN_KEEP,
        unreadable: if terms.without_history {
            work_io::UnreadablePast::LeaveBehind
        } else {
            work_io::UnreadablePast::Stop
        },
    };
    // A folder is written under what the session knows of it, file by file
    // (`skrib_format::write_folder_checked`). A project never written, or a
    // copy written elsewhere, expects nothing: it is created, never merged
    // into what is there.
    let mut folder = match (&expect, shape) {
        (Some(expect), skrib_format::SkribShape::ExplodedFolder) => {
            Some(disk_baseline::folder_terms(expect, &path, terms.replace))
        }
        _ => None,
    };
    // And once more with the new file ready beside the old one, immediately
    // before the rename: what is left between check and replacement is the
    // rename itself.
    let mut last_look = || look(terms.replace).map_err(anyhow::Error::new);
    let written = match terms.copied_out {
        None => work_io::serialize_and_write(
            g,
            work,
            target.clone(),
            shape,
            tag,
            &dirs,
            history,
            crate::lifecycle::SaveKind::Save,
            &mut last_look,
            folder.as_mut(),
        ),
        Some(label) => work_io::serialize_and_write_copied_out(
            g,
            work,
            target.clone(),
            shape,
            tag,
            &dirs,
            history,
            &mut last_look,
            folder.as_mut(),
            label,
        ),
    };
    // The baseline moves only for the project's own path: a save told to write
    // somewhere else (a rescue copy) leaves it where it is, or the next real save would
    // find no baseline for its path and go ahead unchecked.
    let own = now.filter(|_| own_path);
    let folder_after = folder.map(disk_baseline::folder_after);
    let (output_path, written) = match written {
        Ok(done) => done,
        Err(e) => {
            // A folder's baseline moves whether the save finished or not: it is the
            // folder as the save left it, and a save stopped half way has written
            // some of its files. Taken for unchanged, they would be this session's
            // own writes mistaken for another computer's at the next save.
            if let (Some(own), Some(after)) = (own, folder_after) {
                own.moved(&path, after, false);
            }
            return match e.downcast_ref::<disk_baseline::Refused>() {
                Some(refused) => Ok((refused_result(target, refused), None)),
                None => Err(e),
            };
        }
    };
    let Some(own) = own else {
        return Ok((saved(output_path), None));
    };
    // What this save put there, and only now.
    let after = match (written.digest, folder_after) {
        (Some(digest), _) => Expect::File(digest),
        // A single file's write always says what it put down, and a folder's is always
        // written under terms.
        (None, after) => after.unwrap_or_else(|| Expect::File(String::new())),
    };
    // The project's own file now names the state the session was opened on.
    work_io::landed(work, &output_path, own, after.clone());
    Ok((saved(output_path), Some(after)))
}

/// The project at this path was saved again since what a save holds was gathered
/// ([`Terms::over`]): nothing was written.
#[derive(Debug)]
pub struct SavedSince(pub std::path::PathBuf);

impl std::fmt::Display for SavedSince {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "'{}' was saved again since, and is not written over with what was gathered before",
            self.0.display()
        )
    }
}

impl std::error::Error for SavedSince {}

/// The result of a save the check stopped: nothing was written.
fn refused_result(target: String, refused: &disk_baseline::Refused) -> SaveResultDto {
    let detail = refused.detail_json();
    SaveResultDto {
        output_path: target,
        outcome: refused.refusal.code().to_string(),
        detail,
    }
}
