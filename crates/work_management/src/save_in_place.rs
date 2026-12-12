// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The save of a project into its own file, once its content is gathered.
//!
//! `save_work` is this and nothing else. It lives here so that the one other
//! caller, the writing of a copy for another computer, saves the project exactly
//! as a save does (the same look at the disk before and at the last moment, the
//! same history, the same baseline afterwards) before it writes the copy.

use crate::SaveResultDto;
use crate::work_io::{self, Gathered};
use anyhow::Result;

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
    pub over: Option<&'a crate::disk_baseline::Expect>,
}

/// Save the gathered project `g`, open as `work`, as `terms` say.
///
/// A save the look at the disk stopped is not an error: the result says which
/// refusal, and nothing was written.
pub fn run(
    g: &Gathered,
    work: common::open_work::OpenWork,
    terms: &Terms<'_>,
) -> Result<SaveResultDto> {
    run_leaving(g, work, terms).map(|(saved, _)| saved)
}

/// [`run`], also returning what the session expects at the project's path once
/// the save is done: what it left there, for [`Terms::over`]. `None` when the
/// save was refused, or did not write the project's own file.
pub fn run_leaving(
    g: &Gathered,
    work: common::open_work::OpenWork,
    terms: &Terms<'_>,
) -> Result<(SaveResultDto, Option<crate::disk_baseline::Expect>)> {
    let (target, shape, tag) =
        work_io::resolve_target(terms.file_name, g.work_info.as_ref(), None)?;
    // The per-project media directory, resolved from the caller's root: at this
    // point the Work is in hand, so its `unique_id` is known and the fallback
    // key is never needed.
    let dirs = work_io::ProjectDirs::of(
        std::path::Path::new(&target),
        &g.work.unique_id,
        std::path::Path::new(terms.media_root),
    );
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
    // One write at a time into this path, held across the check and the write.
    let path = std::path::Path::new(&target).to_path_buf();
    let lock = crate::disk_baseline::lock(&path);
    let _writing = crate::disk_baseline::guard(&lock);
    // Before anything is read from the project on disk (its history, the files
    // it carries): a project that is not the one this session knows is not read
    // as if it were, and a cloud placeholder is not pulled down by the read.
    //
    // What must be there is decided once and used for both looks: a close that
    // forgets the baseline while this save runs does not turn the second look into
    // no look. A save that names no path is into the project's own.
    let own_path = terms.file_name.is_empty();
    let expect = crate::disk_baseline::expectation(work, &path, own_path);
    let look = |replace: &str| match &expect {
        Some(expect) => crate::disk_baseline::check_against(expect, &path, replace),
        None => Ok(()),
    };
    if let Some(over) = terms.over
        && expect.as_ref() != Some(over)
    {
        anyhow::bail!(
            "'{}' was saved again since, and is not written over with what was gathered before",
            path.display()
        );
    }
    if let Err(refused) = look(terms.replace) {
        return Ok((refused_result(target, &refused), None));
    }
    // A folder is written under what the session knows of it, file by file
    // (`skrib_format::write_folder_checked`). A project never written, or a
    // copy written elsewhere, expects nothing: it is created, never merged
    // into what is there.
    let mut folder = match (&expect, shape) {
        (Some(expect), skrib_format::SkribShape::ExplodedFolder) => Some(
            crate::disk_baseline::folder_terms(expect, &path, terms.replace),
        ),
        _ => None,
    };
    let tracked = own_path || crate::disk_baseline::get(work, &path).is_some();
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
    // A folder's baseline moves whether the save finished or not: it is the
    // folder as the save left it, and a save stopped half way has written
    // some of its files. Taken for unchanged, they would be this session's
    // own writes mistaken for another computer's at the next save.
    let folder_after = folder.map(crate::disk_baseline::folder_after);
    if tracked
        && written.is_err()
        && let Some(after) = folder_after.clone()
    {
        crate::disk_baseline::moved(work, &path, after);
    }
    let (output_path, written) = match written {
        Ok(done) => done,
        Err(e) => match e.downcast_ref::<crate::disk_baseline::Refused>() {
            Some(refused) => return Ok((refused_result(target, refused), None)),
            None => return Err(e),
        },
    };
    // The baseline moves to what this save put there, and only now. Only for
    // the project's own path: a save told to write somewhere else (a rescue
    // copy) leaves the project's baseline where it is, or the next real save
    // would find no baseline for its path and go ahead unchecked.
    let mut left = None;
    if tracked {
        // The project's own file now names the state the session was opened on.
        work_io::opened_is_on_record(work);
        let after = match (written.digest, folder_after) {
            (Some(digest), _) => Some(crate::disk_baseline::Expect::File(digest)),
            (None, Some(after)) => Some(after),
            // A folder written with no baseline to write it under (a store
            // filled by hand): taken as it now is.
            (None, None) => skrib_format::disk_state::probe(&path)
                .ok()
                .map(|state| crate::disk_baseline::Expect::from_state(&path, &state)),
        };
        if let Some(after) = after {
            crate::disk_baseline::moved(work, std::path::Path::new(&output_path), after.clone());
            left = Some(after);
        }
    }
    Ok((
        SaveResultDto {
            output_path,
            outcome: crate::disk_baseline::OUTCOME_SAVED.to_string(),
            detail: String::new(),
        },
        left,
    ))
}

/// The result of a save the check stopped: nothing was written.
fn refused_result(target: String, refused: &crate::disk_baseline::Refused) -> SaveResultDto {
    let detail = refused.detail_json();
    SaveResultDto {
        output_path: target,
        outcome: refused.refusal.code().to_string(),
        detail,
    }
}
