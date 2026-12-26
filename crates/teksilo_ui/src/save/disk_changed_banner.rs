// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `DiskChangedBanner`: the strip shown while saving is stopped because the
//! project on disk is not the one this session knows.
//!
//! A project kept in a folder a sync service copies between two computers can
//! change under an open session. The save checks first and writes nothing
//! (`work_management::disk_baseline`); this is where the writer learns it and
//! answers. A banner and not a dialog: the first stop usually comes from an
//! autosave, in the middle of a sentence, and a dialog there takes the next
//! Enter for an answer. The banner stays until it is answered, in every window
//! on the Work, and nothing is written into the project meanwhile.
//!
//! The answers:
//!
//! - **Keep my version**: the version on disk is first copied, byte for byte,
//!   beside the backups, then this session's is saved over it, and only over
//!   that exact file ([`SaveStateViewModel::keep_mine`]).
//! - **Use the version on disk**: this session's version goes into a rescue
//!   copy, then the project is reopened as it is on disk (`app::reopen_from_disk`).
//!   Not offered while a rescue copy could not be written: it is the one answer
//!   that gives this session's text up.
//! - **Open the other version**: the version on disk is copied beside the
//!   backups and opened in a window of its own, to be read beside this one.
//!   Nothing is decided by it and the banner stays.
//! - **Bring the two together…**: "Keep my version", then the version that
//!   was on disk, now beside the backups, is compared with the project as
//!   Work ▸ Bring in a copy… compares one: what each changed is read and merged
//!   only once the writer agrees. This session's version is in the project's
//!   file before anything is compared; if that save is stopped again, the
//!   banner is back and nothing is compared. What would refuse the comparison
//!   (an editor that cannot hand over its text, Save As running) is asked
//!   first, so a refusal always means nothing was done. Not offered for a
//!   project kept as a folder, which has no one version to keep over the
//!   other.
//! - **Save mine as a copy**: Save As. The window follows the copy, and the
//!   project is left on disk as it was found, to be opened like any other.
//! - **Save it here again**, when the project is gone from its path.
//! - **Try again**, when it could not be read or is not on this computer.
//!
//! A project kept as a **folder** is many files, which a sync service carries
//! one by one, so there is no single "version on disk" to set aside or to write
//! over. When some of its files changed, the first answer is **Save mine as a
//! single file** and "Keep my version" is not offered. And when the folder was
//! not whole as it was opened (a save from another computer still arriving, a
//! file left in the cloud, copies a sync service made), the project is **open
//! for reading**: the banner says why, looks again every few seconds
//! (`sync::SyncWatchViewModel::folder_now`), and offers to open it for writing
//! once it is whole, or as it is.
//!
//! Not a view-model: the state is [`SaveStateViewModel::held`].

use std::rc::Rc;

use teksilo::core::BindingLevel;
use teksilo::i18n::LocalizedString;
use teksilo::prelude::*;
use teksilo::widgets::*;

use crate::save::{Held, SaveAsViewModel, SaveStateViewModel, SetAsideError, StopReason};
use crate::singles::SingleWork;
use crate::sync::FolderNow;
use crate::toast_scope::ToastWorkExt;
use frontend::work_management::disk_baseline::FolderDecision;

/// Dedup id (Work-scoped) of the toast saying where the other version was kept.
const SET_ASIDE_TOAST_ID: &str = "save.set_aside";

/// What happened, in one line: the banner's title, and the reason a parked
/// close, switch or quit gives in its question.
pub fn title(reason: StopReason) -> LocalizedString {
    match reason {
        StopReason::ChangedOnDisk => tr!(disk_changed_title()),
        StopReason::MissingOnDisk => tr!(disk_missing_title()),
        StopReason::NotDownloaded => tr!(disk_not_downloaded_title()),
        StopReason::UnreadableOnDisk => tr!(disk_unreadable_title()),
        StopReason::HistoryUnreadable => tr!(disk_history_title()),
    }
}

/// What it means and what the writer can do, under the title.
pub fn description(reason: StopReason) -> LocalizedString {
    match reason {
        StopReason::ChangedOnDisk => tr!(disk_changed_description()),
        StopReason::MissingOnDisk => tr!(disk_missing_description()),
        StopReason::NotDownloaded => tr!(disk_not_downloaded_description()),
        StopReason::UnreadableOnDisk => tr!(disk_unreadable_description()),
        StopReason::HistoryUnreadable => tr!(disk_history_description()),
    }
}

/// [`title`] for the stop as it stands: a folder open for reading has its own.
pub fn title_for(save_state: &SaveStateViewModel, reason: StopReason) -> LocalizedString {
    match save_state.held().get() {
        Some(held) => title_of(&held, &FolderNow::NotLooked),
        None => title(reason),
    }
}

/// The banner's title for `held`, given what the last look at a folder open
/// for reading found.
pub fn title_of(held: &Held, now: &FolderNow) -> LocalizedString {
    match (held.reading(), now) {
        (Some(_), FolderNow::Whole) => tr!(folder_reading_title_whole()),
        (Some(_), _) => tr!(folder_reading_title()),
        (None, _) if held.is_folder() && held.reason == StopReason::ChangedOnDisk => {
            tr!(disk_folder_changed_title())
        }
        (None, _) => title(held.reason),
    }
}

fn joined(names: &[String]) -> String {
    names.join(", ")
}

/// What the banner calls one kind of attachment that may be wrong
/// (`skrib_format::Links`, as its reason carries it). `None` for a kind this
/// version has no word for.
fn doubtful_link(link: &str) -> Option<LocalizedString> {
    Some(match link {
        "tags" => tr!(folder_reading_doubtful_tags()),
        "statuses" => tr!(folder_reading_doubtful_statuses()),
        "covers" => tr!(folder_reading_doubtful_covers()),
        "resources" => tr!(folder_reading_doubtful_resources()),
        "references" => tr!(folder_reading_doubtful_references()),
        "trash" => tr!(folder_reading_doubtful_trash()),
        "goals" => tr!(folder_reading_doubtful_goals()),
        "progress" => tr!(folder_reading_doubtful_progress()),
        _ => return None,
    })
}

/// One sentence per reason a folder is open for reading, from the JSON of the
/// reasons (`skrib_format::seal::Reason`, plus `interrupted_here` and
/// `unreadable`). Never empty: reasons nobody here can word are said as a
/// folder that could not be read.
pub fn reading_sentences(reasons: &str) -> Vec<LocalizedString> {
    let parsed: Vec<serde_json::Value> = serde_json::from_str(reasons).unwrap_or_default();
    let count = |v: &serde_json::Value, key: &str| v.get(key).and_then(|n| n.as_u64()).unwrap_or(0);
    let names = |v: &serde_json::Value| -> String {
        let list: Vec<String> = v
            .get("names")
            .and_then(|n| n.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|s| s.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        joined(&list)
    };
    let mut sentences: Vec<LocalizedString> = parsed
        .iter()
        .filter_map(|v| {
            Some(match v.get("kind")?.as_str()? {
                "not_downloaded" => tr!(folder_reading_not_downloaded(count = count(v, "count"))),
                "saving_elsewhere" => {
                    let label = v.get("label").and_then(|l| l.as_str()).unwrap_or("").trim();
                    if label.is_empty() {
                        tr!(folder_reading_saving_elsewhere_unnamed())
                    } else {
                        tr!(folder_reading_saving_elsewhere(name = label.to_string()))
                    }
                }
                "differs_from_seal" => tr!(folder_reading_differs(
                    differ = count(v, "differ"),
                    total = count(v, "total"),
                    names = names(v)
                )),
                "unnamed" => tr!(folder_reading_unnamed(
                    count = count(v, "count"),
                    names = names(v)
                )),
                "sync_marks" => tr!(folder_reading_sync_marks(
                    count = count(v, "count"),
                    names = names(v)
                )),
                "interrupted_here" => tr!(folder_reading_interrupted_here()),
                "doubtful" => {
                    let links: Vec<String> = v
                        .get("links")
                        .and_then(|l| l.as_array())
                        .into_iter()
                        .flatten()
                        .filter_map(|link| link.as_str())
                        .filter_map(doubtful_link)
                        .map(|link| link.resolve_now())
                        .collect();
                    tr!(folder_reading_doubtful(names = joined(&links)))
                }
                "unreadable" => tr!(folder_reading_unreadable()),
                _ => return None,
            })
        })
        .collect();
    if sentences.is_empty() {
        sentences.push(tr!(folder_reading_unreadable()));
    }
    sentences
}

/// What "Open for writing as it is" tells the next open of a folder that is
/// open for reading for `reasons`. `None` when it is not offered: files that
/// are not on this computer, or that do not read, cannot be written beside.
///
/// A save this computer left unfinished, attachments that may be wrong
/// because of one, and files the work does not name are taken as they stand,
/// and the folder is still judged for the rest ([`FolderDecision::Accept`]).
/// Anything else the writer was told and chose to pass over: the folder is not
/// judged ([`FolderDecision::Trust`]).
pub fn as_it_is(reasons: &str) -> Option<FolderDecision> {
    as_it_is_of(reasons)
}

/// What the writer answered about a folder open for reading, for the reopen
/// that follows (`app::reopen_from_disk::ReopenFromDisk::ask_with`).
///
/// An answer, not yet a decision: it is told to the open only when the open
/// runs. Recorded at the press of the button, it would wait for whatever open
/// of that folder came next when this one could not start.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FolderAnswer {
    /// Open it and judge it: "Open for writing", "Use the version on disk".
    #[default]
    Judged,
    /// "Open for writing as it is": `decision`, for the folder in the state
    /// the banner showed (`seen`, the reasons as the session holds them).
    AsItIs {
        decision: FolderDecision,
        seen: String,
        /// The mark of the folder those reasons were worked out from, taken
        /// when the writer answered (`disk_baseline::shown_mark`). The open
        /// applies the answer only to that folder, file for file.
        mark: Option<String>,
    },
    /// "Never check this folder": not judged at this open, and remembered
    /// once the open has happened.
    NeverCheck,
}

/// The answer "Open for writing as it is" gives for the folder project at
/// `path`, open for reading for `reasons`, when it is offered. To be called
/// **when the writer answers**: it takes the mark of the folder as the last
/// look found it, which is what the notice on screen stands for then.
pub fn as_it_is_answer(path: &std::path::Path, reasons: &str) -> Option<FolderAnswer> {
    as_it_is_of(reasons).map(|decision| FolderAnswer::AsItIs {
        decision,
        seen: reasons.to_string(),
        mark: frontend::work_management::disk_baseline::shown_mark(path, reasons),
    })
}

fn as_it_is_of(reasons: &str) -> Option<FolderDecision> {
    let parsed: Vec<serde_json::Value> = serde_json::from_str(reasons).ok()?;
    let kinds: Vec<&str> = parsed
        .iter()
        .map(|v| v.get("kind").and_then(|k| k.as_str()).unwrap_or(""))
        .collect();
    if kinds.is_empty() {
        return None;
    }
    let known = [
        "saving_elsewhere",
        "differs_from_seal",
        "unnamed",
        "sync_marks",
        "interrupted_here",
        "doubtful",
    ];
    if kinds.iter().any(|k| !known.contains(k)) {
        return None;
    }
    if kinds
        .iter()
        .all(|k| matches!(*k, "interrupted_here" | "doubtful" | "unnamed"))
    {
        Some(FolderDecision::Accept)
    } else {
        Some(FolderDecision::Trust)
    }
}

/// The reasons a folder open for reading is still not whole: what the last
/// look found, else what opening it found. `None` once it is whole.
pub fn reading_now<'a>(held: &'a Held, now: &'a FolderNow) -> Option<&'a str> {
    match now {
        FolderNow::Whole => None,
        FolderNow::Reasons(reasons) => Some(reasons),
        FolderNow::NotLooked => held.reading(),
    }
}

fn sentences_text(sentences: Vec<LocalizedString>) -> String {
    sentences
        .iter()
        .map(|s| s.resolve_now())
        .collect::<Vec<_>>()
        .join(" ")
}

/// What the banner says under its title for `held`.
pub fn description_of(held: &Held, now: &FolderNow) -> LocalizedString {
    if held.reading().is_some() {
        return match reading_now(held, now) {
            None => tr!(folder_reading_closing_whole()),
            Some(reasons) => {
                let mut sentences = reading_sentences(reasons);
                sentences.push(tr!(folder_reading_closing()));
                lit!(sentences_text(sentences))
            }
        };
    }
    let Some(folder) = &held.folder else {
        return description(held.reason);
    };
    match held.reason {
        StopReason::ChangedOnDisk => {
            let mut sentences = vec![tr!(disk_folder_changed_description(
                differ = folder.differ as u64,
                total = folder.total as u64,
                names = joined(&folder.names)
            ))];
            if folder.partly_written {
                sentences.push(tr!(disk_folder_partly_written()));
            }
            if folder.sync_marked {
                sentences.push(tr!(disk_folder_sync_marks()));
            }
            sentences.push(tr!(disk_folder_changed_closing()));
            lit!(sentences_text(sentences))
        }
        StopReason::NotDownloaded if folder.not_downloaded > 0 => tr!(
            disk_folder_not_downloaded_description(count = folder.not_downloaded as u64)
        ),
        reason => description(reason),
    }
}

/// Whether the answers of a single file are replaced by a folder's: "Save mine
/// as a single file" first, and no "Keep my version".
pub fn answers_as_folder(held: &Held) -> bool {
    held.is_folder() && held.reason == StopReason::ChangedOnDisk
}

/// What it means while this session's changes could not be put in safety in
/// `folder`: that comes before everything else the banner has to say.
pub fn rescue_failed_description(folder: &std::path::Path) -> LocalizedString {
    tr!(disk_rescue_failed_description(
        folder = folder.display().to_string()
    ))
}

/// Whether "Use the version on disk" is offered: the project changed there (and
/// is not gone or unreadable), and no rescue copy has just failed.
pub fn offers_disk_version(held: &Held, rescue_failed: bool) -> bool {
    held.reason == StopReason::ChangedOnDisk && !rescue_failed
}

/// Whether "Open the other version" is offered: there is a file on disk whose
/// content is known, to copy and open.
pub fn offers_compare(held: &Held) -> bool {
    held.reason == StopReason::ChangedOnDisk && held.disk_digest.is_some()
}

/// The label of the first answer.
pub fn primary_label(reason: StopReason) -> LocalizedString {
    match reason {
        StopReason::ChangedOnDisk => tr!(disk_changed_keep_mine()),
        StopReason::MissingOnDisk => tr!(disk_missing_save_here()),
        StopReason::NotDownloaded
        | StopReason::UnreadableOnDisk
        | StopReason::HistoryUnreadable => tr!(disk_try_again()),
    }
}

/// Give this session's version up for the one on disk, with what the writer
/// said of a folder open for reading.
pub type UseDiskVersion = Rc<dyn Fn(&mut EventContext, FolderAnswer)>;

/// Bring the version found on disk together with this window's project:
/// `copies::bring_together_action`.
pub type BringTogether = crate::copies::BringTogether;

pub struct DiskChangedBanner {
    save_state: SaveStateViewModel,
    /// Flush the editors and ask for a save: `EditorsViewModel::request_save`.
    request_save: Rc<dyn Fn()>,
    /// Give this session's version up for the one on disk:
    /// `app::reopen_from_disk::ReopenFromDisk::ask_with`.
    use_disk_version: UseDiskVersion,
    /// Bring the version set aside together with the project.
    bring_together: BringTogether,
    save_as: SaveAsViewModel,
    single_work: SingleWork,
    work_id: Signal<Option<u64>>,
    /// For a folder open for reading: what the last look found it to be
    /// (`sync::SyncWatchViewModel::folder_now`).
    folder_now: Signal<FolderNow>,
    /// Where a version is set aside: the app's folder of versions set aside
    /// (`backup_paths::set_aside_dir`). `None` when the platform offers none.
    set_aside_dir: Option<std::path::PathBuf>,
    root_child: Option<WidgetId>,
}

impl DiskChangedBanner {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        save_state: SaveStateViewModel,
        request_save: Rc<dyn Fn()>,
        use_disk_version: UseDiskVersion,
        bring_together: BringTogether,
        save_as: SaveAsViewModel,
        single_work: SingleWork,
        work_id: Signal<Option<u64>>,
        folder_now: Signal<FolderNow>,
    ) -> Self {
        Self {
            save_state,
            request_save,
            use_disk_version,
            bring_together,
            save_as,
            single_work,
            work_id,
            folder_now,
            set_aside_dir: crate::backup_paths::set_aside_dir(),
            root_child: None,
        }
    }

    /// The banner, setting versions aside in `dir` rather than in the app's
    /// own folder: for a test, which must not write into the writer's data.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn setting_aside_in(mut self, dir: &std::path::Path) -> Self {
        self.set_aside_dir = Some(dir.to_path_buf());
        self
    }

    /// The strip for a folder open for reading.
    fn reading_strip(&self, held: &Held, rescue_failed: Option<&std::path::Path>) -> Banner {
        let now = self.folder_now.get();
        let reasons = reading_now(held, &now).map(str::to_string);
        // Opening again gives up what was typed here, which must be in a
        // rescue copy first: not offered while one could not be written.
        let may_reopen = rescue_failed.is_none();

        let reopen = |label: LocalizedString, variant: ButtonVariant, answer: FolderAnswer| {
            let use_disk_version = self.use_disk_version.clone();
            Button::new(label)
                .variant(variant)
                .on_activate_fn(move |c| use_disk_version(c, answer.clone()))
        };

        let as_it_is = reasons
            .as_deref()
            .filter(|reasons| may_reopen && as_it_is(reasons).is_some())
            .map(str::to_string);
        let open = (may_reopen && reasons.is_none()).then(|| {
            reopen(
                tr!(folder_reading_open_for_writing()),
                ButtonVariant::Filled,
                FolderAnswer::Judged,
            )
        });
        let never_check = as_it_is.is_some().then(|| {
            reopen(
                tr!(folder_reading_trust()),
                ButtonVariant::Plain,
                FolderAnswer::NeverCheck,
            )
            .tooltip(tr!(folder_reading_trust_hint()))
        });
        let open_as_it_is = as_it_is.map(|reasons| {
            let use_disk_version = self.use_disk_version.clone();
            let path = std::path::PathBuf::from(&held.path);
            Button::new(tr!(folder_reading_open_as_it_is()))
                .variant(ButtonVariant::Plain)
                // The answer is made at the press, not when the strip is
                // built: it carries the mark of the folder as last looked at.
                .on_activate_fn(move |c| {
                    if let Some(answer) = as_it_is_answer(&path, &reasons) {
                        use_disk_version(c, answer);
                    }
                })
        });
        let save_as_vm = self.save_as.clone();
        let single_work = self.single_work.clone();
        let save_single = Button::new(tr!(disk_folder_save_single()))
            .variant(if open.is_some() {
                ButtonVariant::Plain
            } else {
                ButtonVariant::Filled
            })
            .on_activate_fn(move |c| {
                crate::backup::banner::save_as_from_banner(c, &save_as_vm, &single_work)
            });

        let actions = HStack::new()
            .spacing(8.0)
            .children(open)
            .child(save_single)
            .children(open_as_it_is)
            .children(never_check);
        Banner::warning(title_of(held, &now))
            .description(match rescue_failed {
                Some(folder) => rescue_failed_description(folder),
                None => description_of(held, &now),
            })
            .action(actions)
    }
}

impl std::fmt::Debug for DiskChangedBanner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DiskChangedBanner").finish()
    }
}

/// Carry out the first answer for `held`.
///
/// `Ok(Some(path))` when the version on disk was set aside at `path` first.
/// Either way a save has then been asked for; if the disk changed yet again it
/// is stopped again and the banner stays.
pub fn answer_primary(
    save_state: &SaveStateViewModel,
    held: &Held,
    request_save: &dyn Fn(),
    set_aside_dir: Option<&std::path::Path>,
) -> Result<Option<std::path::PathBuf>, SetAsideError> {
    match (held.reason, set_aside_dir) {
        (StopReason::ChangedOnDisk, None) => Err(SetAsideError::NoFolder),
        (_, dir) => answer_primary_into(
            save_state,
            held,
            request_save,
            dir.unwrap_or(std::path::Path::new("")),
        ),
    }
}

/// [`answer_primary`], with the folder the version on disk is set aside in.
pub fn answer_primary_into(
    save_state: &SaveStateViewModel,
    held: &Held,
    request_save: &dyn Fn(),
    set_aside_dir: &std::path::Path,
) -> Result<Option<std::path::PathBuf>, SetAsideError> {
    let kept = match held.reason {
        StopReason::ChangedOnDisk => Some(save_state.keep_mine(set_aside_dir)?),
        StopReason::MissingOnDisk => {
            save_state.save_here_again();
            None
        }
        StopReason::NotDownloaded
        | StopReason::UnreadableOnDisk
        | StopReason::HistoryUnreadable => None,
    };
    request_save();
    Ok(kept)
}

/// Carry out "Save without the history": what holds the unreadable history is
/// kept beside the backups first, then a save that starts a new history is asked
/// for. Returns where the copy went.
pub fn answer_without_history(
    save_state: &SaveStateViewModel,
    request_save: &dyn Fn(),
    set_aside_dir: Option<&std::path::Path>,
) -> Result<std::path::PathBuf, SetAsideError> {
    let dir = set_aside_dir.ok_or(SetAsideError::NoFolder)?;
    let kept = save_state.save_without_history(dir)?;
    request_save();
    Ok(kept)
}

impl Widget for DiskChangedBanner {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let held_signal = self.save_state.held();
        held_signal.bind_to(ctx.self_id(), ctx.binding_registry(), BindingLevel::Rebuild);

        let Some(held) = held_signal.get() else {
            // Saving is not stopped: no banner, no height.
            self.root_child = None;
            return vec![];
        };
        let reason = held.reason;
        // A rescue copy that could not be written changes what the banner says
        // and offers, in every window on the Work.
        let rescue_failed_signal = self.save_state.rescue_failed();
        rescue_failed_signal.bind_to(ctx.self_id(), ctx.binding_registry(), BindingLevel::Rebuild);
        let rescue_failed = rescue_failed_signal.get();
        self.folder_now
            .bind_to(ctx.self_id(), ctx.binding_registry(), BindingLevel::Rebuild);

        if held.reading().is_some() {
            let banner = self.reading_strip(&held, rescue_failed.as_deref());
            let id = ctx.add(banner);
            self.root_child = Some(id);
            return vec![id];
        }
        let as_folder = answers_as_folder(&held);
        let description = description_of(&held, &FolderNow::NotLooked);
        let title = title_of(&held, &FolderNow::NotLooked);

        let use_disk = offers_disk_version(&held, rescue_failed.is_some()).then(|| {
            let use_disk_version = self.use_disk_version.clone();
            Button::new(tr!(disk_changed_use_disk()))
                .variant(ButtonVariant::Plain)
                .on_activate_fn(move |c| use_disk_version(c, FolderAnswer::Judged))
        });
        let compare = offers_compare(&held).then(|| {
            let save_state = self.save_state.clone();
            let set_aside_dir = self.set_aside_dir.clone();
            let work_id = self.work_id.clone();
            Button::new(tr!(disk_changed_compare()))
                .variant(ButtonVariant::Plain)
                .on_activate_fn(move |c| {
                    let work = work_id.get();
                    let kept = set_aside_dir
                        .as_deref()
                        .ok_or(SetAsideError::NoFolder)
                        .and_then(|dir| save_state.disk_version_to_compare(dir));
                    match kept {
                        Ok(kept) => {
                            crate::shell::windows::open_or_focus_project(
                                c,
                                &kept.to_string_lossy(),
                            );
                        }
                        Err(error) => {
                            c.show_toast(
                                Toast::error(error.said_of_version())
                                    .scoped_id(SET_ASIDE_TOAST_ID, work)
                                    .target_work(work),
                            );
                        }
                    }
                })
        });

        // Mine is kept as the project, the other version beside the backups,
        // and the two are then compared: offered where both are, for one file.
        let merge = (offers_compare(&held) && !as_folder).then(|| {
            let save_state = self.save_state.clone();
            let set_aside_dir = self.set_aside_dir.clone();
            let request_save = self.request_save.clone();
            let bring_together = self.bring_together.clone();
            let work_id = self.work_id.clone();
            let held = held.clone();
            Button::new(tr!(disk_changed_bring_together()))
                .variant(ButtonVariant::Plain)
                .tooltip(tr!(disk_changed_bring_together_hint()))
                .on_activate_fn(move |c| {
                    // "Keep my version" is carried out only once nothing would
                    // refuse the comparison: it is the fetch.
                    let fetch = |c: &mut EventContext| {
                        let work = work_id.get();
                        match answer_primary(
                            &save_state,
                            &held,
                            &*request_save,
                            set_aside_dir.as_deref(),
                        ) {
                            Ok(kept) => kept.map(|kept| kept.to_string_lossy().into_owned()),
                            Err(error) => {
                                c.show_toast(
                                    Toast::error(error.said_of_version())
                                        .scoped_id(SET_ASIDE_TOAST_ID, work)
                                        .target_work(work),
                                );
                                None
                            }
                        }
                    };
                    bring_together(c, true, &fetch)
                })
        });

        let save_state = self.save_state.clone();
        let set_aside_dir = self.set_aside_dir.clone();
        let request_save = self.request_save.clone();
        let work_id = self.work_id.clone();
        let save_as_vm = self.save_as.clone();
        let single_work = self.single_work.clone();

        let without_history = (reason == StopReason::HistoryUnreadable).then(|| {
            let save_state = self.save_state.clone();
            let set_aside_dir = self.set_aside_dir.clone();
            let request_save = self.request_save.clone();
            let work_id = self.work_id.clone();
            Button::new(tr!(disk_history_save_without()))
                .variant(ButtonVariant::Plain)
                .on_activate_fn(move |c| {
                    let work = work_id.get();
                    let toast = match answer_without_history(
                        &save_state,
                        &*request_save,
                        set_aside_dir.as_deref(),
                    ) {
                        Ok(kept) => Toast::info(tr!(disk_history_set_aside(
                            path = kept.display().to_string()
                        ))),
                        Err(error) => Toast::error(error.said_of_history()),
                    };
                    c.show_toast(toast.scoped_id(SET_ASIDE_TOAST_ID, work).target_work(work));
                })
        });

        // A folder has no one file to write over: its first answer is the copy.
        let primary = (!as_folder).then(|| {
            Button::new(primary_label(reason))
                .variant(ButtonVariant::Filled)
                .on_activate_fn(move |c| {
                    let work = work_id.get();
                    match answer_primary(
                        &save_state,
                        &held,
                        &*request_save,
                        set_aside_dir.as_deref(),
                    ) {
                        Ok(Some(kept)) => {
                            c.show_toast(
                                Toast::info(tr!(disk_changed_set_aside(
                                    path = kept.display().to_string()
                                )))
                                .scoped_id(SET_ASIDE_TOAST_ID, work)
                                .target_work(work),
                            );
                        }
                        Ok(None) => {}
                        Err(error) => {
                            c.show_toast(
                                Toast::error(error.said_of_version())
                                    .scoped_id(SET_ASIDE_TOAST_ID, work)
                                    .target_work(work),
                            );
                        }
                    }
                })
        });
        let save_copy = if as_folder {
            Button::new(tr!(disk_folder_save_single())).variant(ButtonVariant::Filled)
        } else {
            Button::new(tr!(disk_changed_save_copy())).variant(ButtonVariant::Plain)
        }
        .on_activate_fn(move |c| {
            crate::backup::banner::save_as_from_banner(c, &save_as_vm, &single_work)
        });
        let actions = if as_folder {
            HStack::new()
                .spacing(8.0)
                .child(save_copy)
                .children(use_disk)
        } else {
            HStack::new()
                .spacing(8.0)
                .children(primary)
                .children(without_history)
                .children(use_disk)
                .children(merge)
                .children(compare)
                .child(save_copy)
        };

        // No `.on_dismiss`: it stays until answered.
        let banner = Banner::warning(title)
            .description(match &rescue_failed {
                Some(folder) => rescue_failed_description(folder),
                None => description,
            })
            .action(actions);

        let id = ctx.add(banner);
        self.root_child = Some(id);
        vec![id]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root_child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }
}

#[cfg(all(test, not(feature = "mocks")))]
mod tests {
    use super::*;
    use crate::test_support::RealProject;
    use teksilo::core::widget_tree::WidgetTree;

    fn banner(project: &RealProject, save_state: &SaveStateViewModel) -> DiskChangedBanner {
        banner_seeing(project, save_state, FolderNow::NotLooked)
    }

    /// The banner of a session whose last look at its folder found `now`.
    fn banner_seeing(
        project: &RealProject,
        save_state: &SaveStateViewModel,
        now: FolderNow,
    ) -> DiskChangedBanner {
        let single_work = SingleWork::new(project.app_ctx.clone());
        DiskChangedBanner::new(
            save_state.clone(),
            Rc::new(|| {}),
            Rc::new(|_, _| {}),
            Rc::new(|_, _, _| {}),
            SaveAsViewModel::new(
                project.app_ctx.clone(),
                project.ids.clone(),
                single_work.clone(),
                Signal::new(false),
                Signal::new(None),
            ),
            single_work,
            project.ids.work_id.clone(),
            Signal::new(now),
        )
    }

    /// Stop a save the way a sync service does: the file changes under the session.
    fn held_project() -> (RealProject, SaveStateViewModel) {
        let project = RealProject::empty_novel();
        let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
        save_state.bump_dirty();
        assert!(save_state.save_before_exit(std::time::Duration::from_secs(60)));
        std::fs::write(&project.path, b"the other computer's version").unwrap();
        save_state.bump_dirty();
        assert!(!save_state.save_before_exit(std::time::Duration::from_secs(60)));
        assert!(save_state.is_held());
        (project, save_state)
    }

    #[test]
    fn it_shows_nothing_while_saving_is_not_stopped() {
        crate::test_support::with_real_messages(|| {
            let project = RealProject::empty_novel();
            let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
            let mut tree = WidgetTree::new();
            tree.add(banner(&project, &save_state));
            tree.layout(SizeProposal::exact(900.0, 600.0));
            assert!(tree.find_by_label("Keep my version").is_none());
            assert!(tree.find_by_label("Save mine as a copy…").is_none());
        });
    }

    #[test]
    fn it_says_what_happened_and_offers_both_answers() {
        crate::test_support::with_real_messages(|| {
            let (project, save_state) = held_project();
            let mut tree = WidgetTree::new();
            tree.add(banner(&project, &save_state));
            tree.layout(SizeProposal::exact(900.0, 600.0));
            for label in [
                "Keep my version",
                "Use the version on disk",
                "Bring the two together…",
                "Open the other version",
                "Save mine as a copy…",
            ] {
                assert!(tree.find_by_label(label).is_some(), "offers {label}");
            }
            assert_eq!(
                title(StopReason::ChangedOnDisk).resolve_now(),
                "This work changed on disk since you opened it here"
            );
        });
    }

    #[test]
    fn giving_up_this_version_is_not_offered_while_it_is_kept_nowhere() {
        crate::test_support::with_real_messages(|| {
            let (project, save_state) = held_project();
            save_state.note_rescue_failed(std::path::Path::new("/no/such/folder"));
            let mut tree = WidgetTree::new();
            tree.add(banner(&project, &save_state));
            tree.layout(SizeProposal::exact(900.0, 600.0));
            assert!(tree.find_by_label("Use the version on disk").is_none());
            // What keeps the text is still there.
            for label in ["Keep my version", "Save mine as a copy…"] {
                assert!(tree.find_by_label(label).is_some(), "offers {label}");
            }
            assert!(
                rescue_failed_description(std::path::Path::new("/no/such/folder"))
                    .resolve_now()
                    .contains("/no/such/folder")
            );
        });
    }

    #[test]
    fn the_other_version_is_set_aside_once_and_kept_when_mine_is() {
        let (project, save_state) = held_project();
        let aside = tempfile::tempdir().unwrap();
        let first = save_state.disk_version_to_compare(aside.path()).unwrap();
        assert_eq!(
            std::fs::read(&first).unwrap(),
            b"the other computer's version"
        );
        // Looked at again: the same copy, not another.
        assert_eq!(
            save_state.disk_version_to_compare(aside.path()).unwrap(),
            first
        );
        // Nothing was decided: saving is still stopped and the project untouched.
        assert!(save_state.is_held());
        assert_eq!(
            std::fs::read(&project.path).unwrap(),
            b"the other computer's version"
        );
        // Keeping mine afterwards keeps that copy, and makes no second one.
        assert_eq!(save_state.keep_mine(aside.path()).unwrap(), first);
        let copies = std::fs::read_dir(aside.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "skrib"))
            .count();
        assert_eq!(copies, 1);
    }

    #[test]
    fn each_reason_has_its_own_first_answer() {
        crate::test_support::with_real_messages(|| {
            assert_eq!(
                primary_label(StopReason::MissingOnDisk).resolve_now(),
                "Save it here again"
            );
            for reason in [StopReason::NotDownloaded, StopReason::UnreadableOnDisk] {
                assert_eq!(primary_label(reason).resolve_now(), "Try again");
            }
        });
    }

    fn folder_held(detail: crate::save::FolderDetail) -> Held {
        Held {
            reason: StopReason::ChangedOnDisk,
            path: "/sync/Novel/project.skrib".to_string(),
            disk_digest: None,
            folder: Some(detail),
        }
    }

    fn reading_held(reasons: &str) -> Held {
        folder_held(crate::save::FolderDetail {
            reading: reasons.to_string(),
            ..Default::default()
        })
    }

    const ELSEWHERE: &str = r#"[{"kind":"saving_elsewhere","label":"Laptop"}]"#;
    const INTERRUPTED: &str = r#"[{"kind":"interrupted_here"}]"#;
    const CLOUD: &str = r#"[{"kind":"not_downloaded","count":3},{"kind":"sync_marks","count":1,"names":["a (conflicted copy).dj"]}]"#;

    #[test]
    fn a_changed_folder_names_its_files_and_offers_the_single_file_first() {
        crate::test_support::with_real_messages(|| {
            let project = RealProject::empty_novel();
            let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
            let held = folder_held(crate::save::FolderDetail {
                differ: 2,
                total: 14,
                names: vec!["work.ron".to_string(), "binders/b/s.dj".to_string()],
                sync_marked: true,
                partly_written: true,
                ..Default::default()
            });
            let said = description_of(&held, &FolderNow::NotLooked).resolve_now();
            for part in [
                "2",
                "14",
                "work.ron, binders/b/s.dj",
                "part way",
                "sync service",
            ] {
                assert!(said.contains(part), "says {part}: {said}");
            }
            assert!(save_state.hold_from_look(held));
            let mut tree = WidgetTree::new();
            tree.add(banner(&project, &save_state));
            tree.layout(SizeProposal::exact(900.0, 600.0));
            for label in ["Save mine as a single file…", "Use the version on disk"] {
                assert!(tree.find_by_label(label).is_some(), "offers {label}");
            }
            // There is no one file to write over, or to open beside this one.
            for label in [
                "Keep my version",
                "Bring the two together…",
                "Open the other version",
                "Save mine as a copy…",
            ] {
                assert!(
                    tree.find_by_label(label).is_none(),
                    "does not offer {label}"
                );
            }
        });
    }

    #[test]
    fn a_folder_open_for_reading_says_why_and_what_can_be_done() {
        crate::test_support::with_real_messages(|| {
            let project = RealProject::empty_novel();
            let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
            let held = reading_held(ELSEWHERE);
            assert_eq!(
                title_of(&held, &FolderNow::NotLooked).resolve_now(),
                "This work is open for reading: its folder was not whole"
            );
            let said = description_of(&held, &FolderNow::NotLooked).resolve_now();
            assert!(said.contains("«Laptop» was saving this work"), "{said}");
            assert!(said.contains("rescue copy"), "{said}");
            assert!(save_state.hold_from_look(held));
            let mut tree = WidgetTree::new();
            tree.add(banner(&project, &save_state));
            tree.layout(SizeProposal::exact(1200.0, 600.0));
            for label in [
                "Save mine as a single file…",
                "Open for writing as it is",
                "Never check this folder",
            ] {
                assert!(tree.find_by_label(label).is_some(), "offers {label}");
            }
            for label in [
                "Open for writing",
                "Keep my version",
                "Use the version on disk",
            ] {
                assert!(
                    tree.find_by_label(label).is_none(),
                    "does not offer {label}"
                );
            }
        });
    }

    #[test]
    fn once_the_folder_is_whole_opening_it_is_the_first_answer() {
        crate::test_support::with_real_messages(|| {
            let project = RealProject::empty_novel();
            let save_state = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
            let held = reading_held(ELSEWHERE);
            assert_eq!(
                title_of(&held, &FolderNow::Whole).resolve_now(),
                "The folder of this work is whole again"
            );
            assert!(save_state.hold_from_look(held));
            let whole = banner_seeing(&project, &save_state, FolderNow::Whole);
            let mut tree = WidgetTree::new();
            tree.add(whole);
            tree.layout(SizeProposal::exact(1200.0, 600.0));
            assert!(tree.find_by_label("Open for writing").is_some());
            assert!(tree.find_by_label("Save mine as a single file…").is_some());
            // Nothing is left to pass over.
            for label in ["Open for writing as it is", "Never check this folder"] {
                assert!(
                    tree.find_by_label(label).is_none(),
                    "does not offer {label}"
                );
            }
            // What was typed must be kept before the project is opened again:
            // the same whole folder, with a rescue copy that could not be
            // written, no longer offers to open it.
            save_state.note_rescue_failed(std::path::Path::new("/no/such/folder"));
            let mut tree = WidgetTree::new();
            tree.add(banner_seeing(&project, &save_state, FolderNow::Whole));
            tree.layout(SizeProposal::exact(1200.0, 600.0));
            for label in [
                "Open for writing",
                "Open for writing as it is",
                "Never check this folder",
            ] {
                assert!(
                    tree.find_by_label(label).is_none(),
                    "does not offer {label}"
                );
            }
            assert!(tree.find_by_label("Save mine as a single file…").is_some());
        });
    }

    #[test]
    fn what_cannot_be_written_beside_is_never_passed_over() {
        use frontend::work_management::disk_baseline::FolderDecision;
        // This computer's own unfinished save, and files the work does not
        // name, are taken as they stand; the folder is still judged.
        assert_eq!(as_it_is(INTERRUPTED), Some(FolderDecision::Accept));
        assert_eq!(
            as_it_is(r#"[{"kind":"unnamed","count":1,"names":["notes.txt"]}]"#),
            Some(FolderDecision::Accept)
        );
        // What another computer left is passed over on the writer's word.
        assert_eq!(as_it_is(ELSEWHERE), Some(FolderDecision::Trust));
        // Files in the cloud, files that do not read, a reason this build does
        // not know, or no reason at all: not offered.
        assert_eq!(as_it_is(CLOUD), None);
        assert_eq!(as_it_is(r#"[{"kind":"unreadable"}]"#), None);
        assert_eq!(as_it_is(r#"[{"kind":"something_new"}]"#), None);
        assert_eq!(as_it_is("[]"), None);
        // The answer carries what the writer was shown: the open takes this
        // computer's unfinished save as it stands only for a folder still in
        // that state.
        // The mark is taken at the answer; reasons never worked out for this
        // folder have none, and the open then applies nothing.
        let nowhere = std::path::Path::new("/no/such/folder");
        assert_eq!(
            as_it_is_answer(nowhere, INTERRUPTED),
            Some(FolderAnswer::AsItIs {
                decision: FolderDecision::Accept,
                seen: INTERRUPTED.to_string(),
                mark: None,
            })
        );
        assert_eq!(as_it_is_answer(nowhere, CLOUD), None);
        // A save of this computer's that stopped, in a folder a sync service
        // also left its copies in: not taken as it stands, passed over.
        assert_eq!(
            as_it_is(
                r#"[{"kind":"interrupted_here"},{"kind":"sync_marks","count":1,"names":["a"]}]"#
            ),
            Some(FolderDecision::Trust)
        );
        assert_eq!(as_it_is("not json"), None);
    }

    /// Every kind the format can name has its word, in the list the writer reads
    /// before accepting the folder.
    #[test]
    fn what_may_be_wrong_is_named_before_the_folder_is_accepted() {
        use frontend::work_management::disk_baseline::Links;
        crate::test_support::with_real_messages(|| {
            for link in Links::ALL {
                let name = serde_json::to_value(link).expect("json");
                let name = name.as_str().expect("a word");
                assert!(doubtful_link(name).is_some(), "{name} has no word");
            }
            let doubts =
                r#"[{"kind":"interrupted_here"},{"kind":"doubtful","links":["tags","trash"]}]"#;
            let said = reading_sentences(doubts);
            assert_eq!(said.len(), 2);
            assert_eq!(
                said[1].resolve_now(),
                "May be wrong or missing on some items, so check them: \
                 tags, what is in the trash."
            );
            assert_eq!(as_it_is(doubts), Some(FolderDecision::Accept));
        });
    }

    #[test]
    fn every_reason_is_a_sentence_and_an_unknown_one_is_not_silence() {
        crate::test_support::with_real_messages(|| {
            let said: Vec<String> = reading_sentences(CLOUD)
                .iter()
                .map(|s| s.resolve_now())
                .collect();
            assert_eq!(said.len(), 2);
            assert!(said[0].contains('3'), "{said:?}");
            assert!(said[1].contains("a (conflicted copy).dj"), "{said:?}");
            for odd in [r#"[{"kind":"something_new"}]"#, "[]", "not json"] {
                let said = reading_sentences(odd);
                assert_eq!(said.len(), 1, "{odd}");
                assert_eq!(
                    said[0].resolve_now(),
                    "Some of its files could not be read."
                );
            }
            assert_eq!(
                reading_sentences(r#"[{"kind":"saving_elsewhere","label":" "}]"#)[0].resolve_now(),
                "Another computer was saving this work, and its save has not arrived whole."
            );
        });
    }
}
