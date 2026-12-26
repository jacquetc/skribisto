// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What each open project was on disk when this session last read or wrote it,
//! and the check a save makes against that before it writes.
//!
//! # Why
//!
//! A project kept in a folder a sync service copies between two computers
//! changes on disk without this process writing it. A save that does not look
//! first replaces the other computer's version, and nobody is told. So every
//! write over a single-file project is a compare-and-swap: it goes ahead only
//! when the file on disk is still the one the session knows.
//!
//! # The rule for moving the baseline
//!
//! The baseline is what **this session** last read from the path or put there. It
//! moves when a project is opened or created, when a write of ours lands, and
//! when the writer decides (a save told which file it may replace). It never
//! moves because a change was merely seen: a baseline refreshed on sight is how
//! the second save after a foreign change goes through unchallenged.
//!
//! # Which file is the project's own
//!
//! A Save As makes its copy the project the moment it lands ([`becomes`]), here,
//! before the window has written the new path in the project's `WorkInfo`: a save
//! told only "the project's own file" must not go back to the file left behind in the
//! meantime. So whoever reads that path first notes where the project stands
//! ([`stand_at`]), puts the path right by it ([`Stand::lead`]), and asks again where
//! the project is as it writes ([`Stand::now`]).
//!
//! # Several writes of one project at once
//!
//! Two saves can be under way together, or a save and a Save As, and the one that read
//! the project first can reach the disk last. Every reading is numbered as it is made,
//! and the project's place keeps the number of the reading its file holds. A save that
//! finds a later one there writes nothing: the file already holds all it was given and
//! more ([`Stand::overtaken`]). A Save As that finds one reads the project again.
//!
//! A close takes the project out of the open ones ([`forget`]), and the writes still
//! under way go on sharing its place among themselves, each checked against what the
//! one before it left there, until the last is done. Opened again meanwhile, the project
//! would be read without their text, and the first save of it refused for their writes: so
//! the open waits for those of its place first
//! ([`wait_for_the_writes_of_a_closed_project`]).
//!
//! # One write at a time per path
//!
//! [`lock`] hands out one mutex per project path. Whoever checks and writes holds
//! it across both, so two writes into one path cannot interleave whatever the
//! caller's own queue believes. It covers this process only: another instance, or
//! another computer, is caught by the check itself.
//!
//! # The two shapes
//!
//! A single-file project is one file, told by its blake3. A project in the
//! folder shape is many files, and a sync service moves each one separately:
//! its baseline is the content of the whole folder ([`FolderKnown`], a listing
//! of the disk), compared both ways before a save writes its first byte and
//! file by file as it writes (`skrib_format::write_folder_checked`). A folder
//! is never written over as a whole: a folder that is not what the session
//! knows is not written at all, until it is again or the writer leaves with a
//! single file.
//!
//! A folder may also be open **for reading**: it was not whole when it was
//! opened (see `skrib_format::seal`), and no save writes into it.
//!
//! Keyed by [`OpenWork`], like every other state held in memory for an open
//! project: two copies of one project, open together, share a `unique_id` and
//! must not share a baseline.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};

use common::entities::{WorkInfo, WorkShape};
use common::open_work::OpenWork;
pub use skrib_format::Links;
use skrib_format::disk_state::{self, DiskState};
use skrib_format::folder_state::Listing;
use skrib_format::seal;

/// What the session expects to find at a project's path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expect {
    /// Nothing: the project has not been written there yet.
    Nothing,
    /// The file with this blake3 (hex).
    File(String),
    /// The folder holding exactly this.
    Folder(Arc<FolderKnown>),
}

/// What a session knows of a project in the folder shape.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderKnown {
    /// The content of the folder as the session last read or wrote it.
    pub listing: Listing,
    /// Files no list of the project names, which the writer chose to keep: no
    /// save removes them.
    pub unnamed: std::collections::BTreeSet<String>,
    /// Stored-file folders an earlier session marked as removed: the first
    /// save of this session removes them.
    pub remove_stored: Vec<String>,
    /// Why the folder is open for reading only, as the JSON of the reasons
    /// (`skrib_format::seal::Reason`); `None` when it is open for writing.
    pub reading: Option<String>,
}

/// How many paths a refusal names.
const NAMES_SHOWN: usize = seal::NAMES_SHOWN;

/// How a folder differs from what the session knows: what a refusal carries
/// for the writer to be told.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FolderDetail {
    /// How many files differ, of how many.
    pub differ: usize,
    pub total: usize,
    /// The first few, as paths under the project folder.
    pub names: Vec<String>,
    /// Whether any file there bears a sync service's mark.
    pub sync_marked: bool,
    /// Files whose data is still in the cloud.
    pub not_downloaded: usize,
    /// Whether the save had written part of the project when it stopped.
    pub partly_written: bool,
    /// The folder is open for reading: the reasons, as JSON.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reading: String,
}

impl FolderDetail {
    /// From a save the folder writer stopped.
    pub fn from_changed(changed: &skrib_format::FolderChanged) -> Self {
        FolderDetail {
            differ: changed.diff.count(),
            total: changed.total,
            names: changed
                .diff
                .paths()
                .into_iter()
                .take(NAMES_SHOWN)
                .map(str::to_string)
                .collect(),
            sync_marked: changed.sync_marked,
            not_downloaded: changed.not_downloaded,
            partly_written: changed.partly_written,
            reading: String::new(),
        }
    }
}

impl Expect {
    /// What to expect from now on of a path that is in `state` and that the
    /// session has just read, or been told it may replace.
    ///
    /// A folder is listed here, which reads every text in it: `path` is where.
    /// One that cannot be listed is recorded as nothing a save can match.
    pub fn from_state(path: &Path, state: &DiskState) -> Self {
        match state {
            DiskState::Missing => Expect::Nothing,
            DiskState::File { digest, .. } => Expect::File(digest.clone()),
            // Never read, so never a baseline a save could match: the save that
            // follows is stopped until the file is on this computer.
            DiskState::NotDownloaded => Expect::File(String::new()),
            DiskState::Folder => match Listing::scan(&folder_root(path)) {
                Ok(listing) => Expect::Folder(Arc::new(FolderKnown {
                    listing,
                    ..FolderKnown::default()
                })),
                Err(_) => Expect::File(String::new()),
            },
        }
    }

    /// What a session knows of the folder, for a project in that shape.
    pub fn folder(&self) -> Option<&FolderKnown> {
        match self {
            Expect::Folder(known) => Some(known),
            _ => None,
        }
    }
}

/// The folder of the folder project named by `path`: `path` itself, or the
/// folder holding it when it names the manifest inside.
pub fn folder_root(path: &Path) -> PathBuf {
    path.to_str()
        .map(skrib_format::folder_root)
        .unwrap_or_else(|| path.to_path_buf())
}

fn identity_cell() -> &'static Mutex<seal::Own> {
    static OWN: OnceLock<Mutex<seal::Own>> = OnceLock::new();
    OWN.get_or_init(Default::default)
}

/// Say who this installation is: the id, the computer's name and what the
/// writer calls it. Written into the seal of every folder save, and what tells
/// a save this computer left unfinished from another computer's. Set once as
/// the application starts, and again when the writer renames the computer.
pub fn set_identity(own: seal::Own) {
    *held(identity_cell()) = own;
}

/// See [`set_identity`]. Empty until it is called.
pub fn identity() -> seal::Own {
    held(identity_cell()).clone()
}

/// What the writer decided about a folder that would open for reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderDecision {
    /// Open it for writing as it is: the save this computer did not finish is
    /// taken as it stands, and the files no list names are kept, apart.
    Accept,
    /// Do not judge this folder: the writer keeps it under version control,
    /// which changes files without sealing.
    Trust,
}

/// How long a decision waits for the open it was made for. The open follows
/// the answer at once, or after the few seconds a rescue copy takes; one that
/// never came (the window could not be replaced) must not be applied to an
/// open the writer asks for an hour later, of a folder in another state.
pub const DECISION_HOLDS: std::time::Duration = std::time::Duration::from_secs(60);

/// A decision waiting for its open: what was decided, when, and for
/// [`accept_folder`] the reasons the writer was shown.
#[derive(Debug, Clone)]
struct Decided {
    decision: FolderDecision,
    at: std::time::Instant,
    seen: Option<Seen>,
}

/// The state of a folder a decision was made about: the reasons as the
/// writer was shown them, and the mark of the whole folder they were worked
/// out from. The reasons name only the first few files, so two folders can
/// read the same and not be the same.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    reasons: String,
    mark: Option<String>,
}

type Decisions = HashMap<PathBuf, Decided>;

/// The marks of the folders whose reasons were last worked out, by folder and
/// by the reasons' JSON: what [`answer_folder`] ties an answer to.
type Shown = HashMap<PathBuf, Vec<(String, String)>>;

/// How many states of one folder are remembered: what the open said, and the
/// last looks since.
const SHOWN_KEPT: usize = 4;

fn shown() -> &'static Mutex<Shown> {
    static S: OnceLock<Mutex<Shown>> = OnceLock::new();
    S.get_or_init(Default::default)
}

/// One mark for everything a judgement of a folder rests on: every file with
/// its length and content, every stored-file folder, and every file a save
/// would remove.
fn folder_mark(listing: &Listing, orphans: &[String]) -> String {
    let mut hasher = blake3::Hasher::new();
    for (rel, entry) in &listing.files {
        hasher.update(rel.as_bytes());
        hasher.update(&[0]);
        hasher.update(&entry.len.to_le_bytes());
        hasher.update(entry.digest.as_bytes());
        hasher.update(&[0]);
    }
    hasher.update(&[1]);
    for rel in &listing.stored {
        hasher.update(rel.as_bytes());
        hasher.update(&[0]);
    }
    hasher.update(&[1]);
    for rel in orphans {
        hasher.update(rel.as_bytes());
        hasher.update(&[0]);
    }
    hasher.finalize().to_hex().to_string()
}

fn note_shown(root: &Path, reasons: &str, mark: String) {
    let mut shown = held(shown());
    let states = shown.entry(key(root)).or_default();
    states.retain(|(r, _)| r != reasons);
    states.push((reasons.to_string(), mark));
    if states.len() > SHOWN_KEPT {
        states.remove(0);
    }
}

fn decisions() -> &'static Mutex<Decisions> {
    static D: OnceLock<Mutex<Decisions>> = OnceLock::new();
    D.get_or_init(Default::default)
}

/// Record the writer's decision for the next open of the folder project at
/// `path`. Taken by that open, once, if it comes within [`DECISION_HOLDS`].
///
/// Call it when the open is about to run, not when the writer answers: an
/// open that did not start (another window holds the project, a save is still
/// running) would leave the decision for whatever open of that folder comes
/// next. [`forget_folder_decision`] takes one back.
pub fn decide_folder(path: &Path, decision: FolderDecision) {
    decide_folder_at(path, decision, None, std::time::Instant::now());
}

/// [`decide_folder`] for a folder the writer was told is not whole for the
/// reasons `seen` (the JSON the session holds): the answer "open it as it
/// is", whichever decision that maps to.
///
/// The open applies it only to a folder still in the state those reasons
/// were worked out from, file for file: one that changed since, because more
/// of another computer's save arrived while a rescue copy was written, is
/// judged again and the writer asked again.
///
/// `mark` is [`shown_mark`] for those reasons, **taken when the writer
/// answered**. The looks go on while a rescue copy is written, and each
/// records the folder it found: a mark looked up when the open runs would be
/// the mark of that later folder, compared with itself. An answer with no
/// mark is never applied.
pub fn answer_folder(path: &Path, decision: FolderDecision, seen: &str, mark: Option<&str>) {
    decide_folder_at(
        path,
        decision,
        Some(Seen {
            reasons: seen.to_string(),
            mark: mark.map(str::to_string),
        }),
        std::time::Instant::now(),
    );
}

/// The mark of the folder at `path` as it was when the reasons `seen` were
/// last worked out for it: what the notice on screen stands for at this
/// moment. `None` when those reasons were never worked out here.
pub fn shown_mark(path: &Path, seen: &str) -> Option<String> {
    held(shown())
        .get(&key(&folder_root(path)))
        .and_then(|states| states.iter().rev().find(|(r, _)| r == seen))
        .map(|(_, mark)| mark.clone())
}

fn decide_folder_at(
    path: &Path,
    decision: FolderDecision,
    seen: Option<Seen>,
    at: std::time::Instant,
) {
    // By the folder: an open names it by the folder or by the manifest in it.
    held(decisions()).insert(key(&folder_root(path)), Decided { decision, at, seen });
}

/// Take back the decision recorded for `path`: the open it was made for did
/// not start, or the writer asked for a judged open.
pub fn forget_folder_decision(path: &Path) {
    held(decisions()).remove(&key(&folder_root(path)));
}

/// Take back every decision waiting for an open.
pub fn forget_folder_decisions() {
    held(decisions()).clear();
}

/// The decision recorded for `path`, taken. `None` for one made too long ago.
pub fn take_folder_decision(path: &Path) -> Option<FolderDecision> {
    take_decided(path, std::time::Instant::now()).map(|d| d.decision)
}

fn take_decided(path: &Path, now: std::time::Instant) -> Option<Decided> {
    let decided = held(decisions()).remove(&key(&folder_root(path)))?;
    (now.saturating_duration_since(decided.at) <= DECISION_HOLDS).then_some(decided)
}

#[cfg(test)]
fn take_folder_decision_at(path: &Path, now: std::time::Instant) -> Option<FolderDecision> {
    take_decided(path, now).map(|d| d.decision)
}

/// The reasons of `health` as the JSON a session holds, `None` for a folder
/// that may be written.
fn reasons_json(health: &seal::Health) -> Option<String> {
    match health {
        seal::Health::Whole => None,
        seal::Health::Reading(reasons) => {
            Some(serde_json::to_string(reasons).unwrap_or_else(|_| "[]".to_string()))
        }
    }
}

/// `health`, and what may be attached wrongly in the folder, said right after what
/// stopped a save there. A folder with anything `doubtful` is never whole.
fn with_doubts(health: seal::Health, doubtful: &[Links]) -> seal::Health {
    if doubtful.is_empty() {
        return health;
    }
    let mut reasons = match health {
        seal::Health::Whole => Vec::new(),
        seal::Health::Reading(reasons) => reasons,
    };
    let cut = |r: &seal::Reason| {
        matches!(
            r,
            seal::Reason::InterruptedHere | seal::Reason::SavingElsewhere { .. }
        )
    };
    let at = reasons.iter().position(cut).map_or(0, |at| at + 1);
    let links = doubtful.to_vec();
    reasons.insert(at, seal::Reason::Doubtful { links });
    seal::Health::Reading(reasons)
}

/// What opening the folder project at `path` found, for the session to know
/// and the writer to be told.
///
/// `listing` is the folder as it was **before** it was read, `format_version`
/// the stamp of its manifest as written, and `orphans` what a save of the
/// project as read would remove (`skrib_format::plan_removals`).
pub fn open_folder(
    path: &Path,
    listing: Listing,
    format_version: u32,
    orphans: Vec<String>,
) -> FolderKnown {
    let root = folder_root(path);
    let decided = take_decided(path, std::time::Instant::now());
    let sealed = seal::read(&root);
    let believed = seal::believed(sealed.as_ref(), format_version);
    let own = identity();
    let doubtful = skrib_format::doubtful_links(&root, sealed.as_ref());
    let judge = |kept: &std::collections::BTreeSet<String>| {
        let health = seal::judge(
            &listing,
            sealed.as_ref(),
            format_version,
            &own,
            &orphans,
            kept,
        );
        with_doubts(health, &doubtful)
    };
    // The folder judged on its own, as a session with no decision is told.
    let plain = judge(&Default::default());
    let plain_reasons = reasons_json(&plain);
    let mark = folder_mark(&listing, &orphans);
    if let Some(reasons) = &plain_reasons {
        note_shown(&root, reasons, mark.clone());
    }
    // An answer is to what the writer was shown, and nothing else: the same
    // reasons, worked out from the same folder.
    let told = decided.as_ref().is_some_and(|d| d.seen.is_some());
    let decision = decided
        .filter(|d| match &d.seen {
            Some(seen) => {
                plain_reasons.as_ref() == Some(&seen.reasons) && seen.mark.as_ref() == Some(&mark)
            }
            None => true,
        })
        .map(|d| d.decision);

    // Kept: what the writer keeps by this decision, and what an earlier
    // session's writer kept, on the word of a seal that is believed.
    let mut kept: std::collections::BTreeSet<String> = match decision {
        Some(_) => orphans.iter().cloned().collect(),
        None => Default::default(),
    };
    if let Some(seal) = believed {
        kept.extend(
            seal.kept
                .iter()
                .filter(|rel| listing.files.contains_key(*rel))
                .cloned(),
        );
    }
    let reading = match decision {
        // Files still in the cloud are not a matter of trust: they cannot be
        // compared, so no save could go through anyway.
        //
        // Nor is a folder an earlier build left half written, whose tags or trash may
        // be wrong: not judging a folder at every open is not having been told of that.
        Some(FolderDecision::Trust) if !told && !doubtful.is_empty() => plain_reasons,
        Some(FolderDecision::Trust) => {
            let cloud = listing.not_downloaded().len();
            (cloud > 0).then(|| {
                reasons_json(&seal::Health::Reading(vec![seal::Reason::NotDownloaded {
                    count: cloud,
                }]))
                .unwrap_or_default()
            })
        }
        // The save this computer did not finish is taken as it stands, and
        // the files no list names are kept. Anything else still holds.
        Some(FolderDecision::Accept) => match judge(&kept) {
            seal::Health::Whole => None,
            seal::Health::Reading(mut reasons) => {
                reasons.retain(|r| {
                    !matches!(
                        r,
                        seal::Reason::InterruptedHere | seal::Reason::Doubtful { .. }
                    )
                });
                (!reasons.is_empty())
                    .then(|| reasons_json(&seal::Health::Reading(reasons)).unwrap_or_default())
            }
        },
        None => plain_reasons,
    };
    // What an earlier session's writer removed, on the word of a seal that is
    // believed **and is this folder's**: one beside an older manifest is void,
    // and one the folder does not match (another computer's, arrived ahead of
    // its files, or behind them) speaks of a folder this is not. Under
    // `Trust` too: not judging a folder is not taking its seal's word.
    let remove_stored = believed
        .filter(|s| s.state == seal::SealState::Complete && s.listing().diff(&listing).is_empty())
        .map(|s| s.removed.clone())
        .unwrap_or_default();
    FolderKnown {
        listing,
        unnamed: kept,
        remove_stored,
        reading,
    }
}

/// Why `work`'s folder is open for reading, as JSON, if it is.
pub fn reading(work: OpenWork) -> Option<String> {
    let (_, expect) = baseline_of(work)?;
    expect.folder()?.reading.clone()
}

/// Whether the folder project at `path`, open for reading, could be opened
/// for writing now: `None` when it could, else the reasons as JSON. Reads the
/// folder; for a look every few seconds from a worker.
pub fn folder_reasons_now(path: &Path) -> Option<String> {
    let root = folder_root(path);
    let listing = match Listing::scan(&root) {
        Ok(listing) => listing,
        Err(_) => return Some(r#"[{"kind":"unreadable"}]"#.to_string()),
    };
    let file_name = path.to_string_lossy();
    let format_version = skrib_format::peek_manifest(&file_name)
        .map(|m| m.format_version)
        .unwrap_or(0);
    let orphans = match skrib_format::read_bundle(&file_name) {
        Ok(bundle) => skrib_format::plan_removals(&root, &bundle).unwrap_or_default(),
        // Does not read: not whole, whatever the seal says.
        Err(_) => return Some(r#"[{"kind":"unreadable"}]"#.to_string()),
    };
    let sealed = seal::read(&root);
    let health = seal::judge(
        &listing,
        sealed.as_ref(),
        format_version,
        &identity(),
        &orphans,
        &Default::default(),
    );
    let reasons = reasons_json(&with_doubts(
        health,
        &skrib_format::doubtful_links(&root, sealed.as_ref()),
    ));
    if let Some(reasons) = &reasons {
        note_shown(&root, reasons, folder_mark(&listing, &orphans));
    }
    reasons
}

/// Why a save did not write. Each is a state the writer can be told about and
/// answer; none is a failure of the save itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The project on disk is not the one this session last read or wrote.
    ChangedOnDisk,
    /// The project is no longer at its path.
    MissingOnDisk,
    /// The project's data is not on this computer (a cloud placeholder).
    NotDownloaded,
    /// The project is there and cannot be read.
    UnreadableOnDisk,
    /// The project is as expected, and its version history cannot be read: a save
    /// would write the project back without it.
    HistoryUnreadable,
}

impl Refusal {
    /// The code a `SaveResultDto.outcome` carries.
    pub fn code(self) -> &'static str {
        match self {
            Refusal::ChangedOnDisk => OUTCOME_CHANGED_ON_DISK,
            Refusal::MissingOnDisk => OUTCOME_MISSING_ON_DISK,
            Refusal::NotDownloaded => OUTCOME_NOT_DOWNLOADED,
            Refusal::UnreadableOnDisk => OUTCOME_UNREADABLE_ON_DISK,
            Refusal::HistoryUnreadable => OUTCOME_HISTORY_UNREADABLE,
        }
    }
}

/// `SaveResultDto.outcome`: the project was written.
pub const OUTCOME_SAVED: &str = "saved";
/// `SaveResultDto.outcome`: see [`Refusal::ChangedOnDisk`].
pub const OUTCOME_CHANGED_ON_DISK: &str = "changed_on_disk";
/// `SaveResultDto.outcome`: see [`Refusal::MissingOnDisk`].
pub const OUTCOME_MISSING_ON_DISK: &str = "missing_on_disk";
/// `SaveResultDto.outcome`: see [`Refusal::NotDownloaded`].
pub const OUTCOME_NOT_DOWNLOADED: &str = "not_downloaded";
/// `SaveResultDto.outcome`: see [`Refusal::UnreadableOnDisk`].
pub const OUTCOME_UNREADABLE_ON_DISK: &str = "unreadable_on_disk";
/// `SaveResultDto.outcome`: see [`Refusal::HistoryUnreadable`].
pub const OUTCOME_HISTORY_UNREADABLE: &str = "history_unreadable";

/// `SaveWorkDto.replace`: write even though nothing is at the path any more.
pub const REPLACE_NOTHING: &str = "-";

/// A save that was stopped by the check, carried through `anyhow` so the use
/// case can turn it into an outcome instead of an error string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub refusal: Refusal,
    /// The blake3 of the file found on disk, when one could be read: what a
    /// later save names in `replace` to say "this is the file I may write over".
    pub disk_digest: Option<String>,
    /// For a project in the folder shape: how the folder differs.
    pub folder: Option<FolderDetail>,
}

impl Refused {
    /// A refusal with nothing more to say.
    pub fn bare(refusal: Refusal) -> Self {
        Refused {
            refusal,
            disk_digest: None,
            folder: None,
        }
    }

    /// From a save the folder writer stopped.
    pub fn from_changed(changed: &skrib_format::FolderChanged) -> Self {
        Refused {
            refusal: if changed.not_downloaded > 0 {
                Refusal::NotDownloaded
            } else {
                Refusal::ChangedOnDisk
            },
            disk_digest: None,
            folder: Some(FolderDetail::from_changed(changed)),
        }
    }

    /// The `SaveResultDto.detail` of this refusal: JSON, or empty.
    pub fn detail_json(&self) -> String {
        match (&self.disk_digest, &self.folder) {
            (Some(digest), _) => serde_json::json!({ "disk_digest": digest }).to_string(),
            (None, Some(folder)) => serde_json::json!({ "folder": folder }).to_string(),
            (None, None) => String::new(),
        }
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the project on disk is not as expected ({})",
            self.refusal.code()
        )
    }
}

impl std::error::Error for Refused {}

#[derive(Debug, Clone)]
struct Baseline {
    path: PathBuf,
    expect: Expect,
    /// The number of the reading of the project that is at `path` ([`next_reading`]).
    holds: u64,
    /// The Save As that made this place the project's, if one did.
    save_as: Option<Relocation>,
}

/// Where a Save As took a project.
#[derive(Debug, Clone)]
struct Relocation {
    /// What the project's `WorkInfo` may still name although the project has left
    /// it: what it named when the Save As ran, and every place Save As took the
    /// project through before this one.
    left: Vec<Option<String>>,
    /// Where the project is, as the Save As returned it to its caller.
    to: String,
    shape: WorkShape,
}

/// A number later than that of every reading made before, in this process.
fn next_reading() -> u64 {
    static READING: AtomicU64 = AtomicU64::new(0);
    READING.fetch_add(1, Ordering::Relaxed)
}

/// The place of one open project, shared by the session and by every write of it that is
/// under way. The session lets go of it at the close, and what was remembered for the
/// project's writes is dropped once the last of them has let go too.
#[derive(Debug)]
struct Seat {
    work: OpenWork,
    baseline: Mutex<Baseline>,
    closed: AtomicBool,
}

impl Drop for Seat {
    fn drop(&mut self) {
        if !*self.closed.get_mut() {
            return;
        }
        let baseline = held(&self.baseline).clone();
        // Opened again while a backup of it still ran, the place is that session's by now,
        // with what it put there.
        let open = held(baselines());
        let opened_again = open
            .values()
            .any(|seat| held(&seat.baseline).path == baseline.path);
        if baseline.expect.folder().is_some() && !opened_again {
            skrib_format::folder_state::forget_own_writes(&folder_root(&baseline.path));
        }
        drop(open);
        crate::work_io::forget_opened(self.work);
    }
}

/// The writes under way of projects' own places, each by where its project stands
/// ([`OwnWrite`]).
static OWN_WRITES: (Mutex<Vec<Arc<Seat>>>, Condvar) = (Mutex::new(Vec::new()), Condvar::new());

/// A write under way of the place of an open project: a save, or a Save As onto it. Held
/// from before the project is read until the write is done.
/// [`wait_for_the_writes_of_a_closed_project`] waits for these, and for no other write: a
/// backup, a copy or a Save As elsewhere leaves the project's place as it is, however long
/// it takes.
#[must_use]
pub(crate) struct OwnWrite(Option<Arc<Seat>>);

impl OwnWrite {
    /// For the save of `work` that is told to go to `file_name`, empty for the project's
    /// own place.
    pub(crate) fn begin(work: OpenWork, file_name: &str) -> OwnWrite {
        let seat = held(baselines()).get(&work).cloned();
        let seat = seat.filter(|seat| {
            file_name.is_empty() || held(&seat.baseline).path == key(Path::new(file_name))
        });
        held(&OWN_WRITES.0).extend(seat.clone());
        OwnWrite(seat)
    }
}

impl Drop for OwnWrite {
    fn drop(&mut self) {
        let Some(own) = self.0.take() else { return };
        let done = {
            let mut under_way = held(&OWN_WRITES.0);
            let at = under_way.iter().position(|seat| Arc::ptr_eq(seat, &own));
            at.map(|at| under_way.swap_remove(at))
        };
        // The last to let go forgets the project's own writes, before anybody waiting
        // reads it.
        drop((done, own));
        OWN_WRITES.1.notify_all();
    }
}

/// How long an open waits for the last writes of the project it opens. The window opens a
/// project on the thread it draws with, so this is also the longest it stands still for
/// them. A save takes a fraction of it but on a slow disk. Past it, the project is read as
/// it is, and its first save, checked as any other, is refused if the late write landed.
const LAST_WRITES_END_WITHIN: std::time::Duration = std::time::Duration::from_secs(5);

/// Wait for the writes still under way of the project at `path`, closed in the store
/// `within` belongs to. To be called before anything of the project is read. None of these
/// writes needs the thread that waits here: what they say goes into queues without end.
pub fn wait_for_the_writes_of_a_closed_project(within: OpenWork, path: &Path) {
    let place = key(path);
    let going_on = |under_way: &mut Vec<Arc<Seat>>| {
        under_way.iter().any(|seat| {
            seat.closed.load(Ordering::Relaxed)
                && seat.work.same_store(within)
                && held(&seat.baseline).path == place
        })
    };
    let _ = OWN_WRITES
        .1
        .wait_timeout_while(held(&OWN_WRITES.0), LAST_WRITES_END_WITHIN, going_on);
}

/// Where an open project stood as it was read, and the number of that reading.
#[derive(Debug, Clone)]
pub struct Stand {
    then: Baseline,
    reading: u64,
    seat: Arc<Seat>,
}

impl Stand {
    /// Where the project stands now, for the same reading of it: a Save As may have
    /// taken it elsewhere, and other writes may have landed. Closed or not.
    pub fn now(&self) -> Stand {
        Stand {
            then: held(&self.seat.baseline).clone(),
            ..self.clone()
        }
    }

    /// The place itself.
    pub fn path(&self) -> &Path {
        &self.then.path
    }

    /// Whether what is at the project's place was read later than this was: it holds
    /// everything this does.
    pub fn overtaken(&self) -> bool {
        self.then.holds > self.reading
    }

    /// Make `info`, the project's information read after this was noted, name the
    /// project's own place: a Save As already made the project a copy whose path
    /// nobody has written in there yet. Any other path it names is left as it is.
    pub fn lead(&self, info: &mut Option<WorkInfo>) {
        if let (Some(info), Some(save_as)) = (info.as_mut(), &self.then.save_as)
            && save_as.left.contains(&info.file_name)
        {
            info.file_name = Some(save_as.to.clone());
            info.shape = save_as.shape.clone();
        }
    }

    /// The path a Save As returned for the project's place, when one took it there.
    pub(crate) fn named(&self) -> Option<&str> {
        self.then.save_as.as_ref().map(|s| s.to.as_str())
    }

    /// The places Save As took the project away from, whose folders may still hold a
    /// picture or a stored file put there just before.
    pub(crate) fn places_left(&self) -> impl Iterator<Item = &str> {
        let left = self.then.save_as.iter().flat_map(|s| &s.left);
        left.filter_map(|place| place.as_deref())
    }

    /// What a write into `path` must find there. See [`expectation`].
    pub fn expectation(&self, path: &Path, own_path: bool) -> Expect {
        if own_path || self.then.path == key(path) {
            self.then.expect.clone()
        } else {
            Expect::Nothing
        }
    }

    /// The project's place is what a write of it left at `path`, to be found there by
    /// the next one. `whole` when the write went to its end, and the place holds this
    /// reading. The project may be closed: nothing is brought back for a session, and
    /// the writes still under way find what they must.
    pub fn moved(&self, path: &Path, expect: Expect, whole: bool) {
        let mut baseline = held(&self.seat.baseline);
        baseline.path = key(path);
        baseline.expect = expect;
        if whole {
            baseline.holds = self.reading;
        }
    }
}

impl Stand {
    /// The record alone of the project was written anew at its place
    /// (`skrib_format::rewrite_record_checked`).
    pub(crate) fn record_rewritten(&self, written: skrib_format::RecordWritten) {
        let mut baseline = held(&self.seat.baseline);
        match (&mut baseline.expect, written) {
            (Expect::Folder(known), skrib_format::RecordWritten::InFolder(entry)) => {
                let files = &mut Arc::make_mut(known).listing.files;
                files.insert(skrib_format::lineage::LINEAGE_FILE.to_string(), entry);
            }
            (expect, skrib_format::RecordWritten::File(digest)) => {
                *expect = Expect::File(digest);
            }
            _ => {}
        }
    }
}

/// Where `work`'s project stands now. `None` for a `work` this module was never told
/// about, or whose project is closed.
pub fn stand(work: OpenWork) -> Option<Stand> {
    let seat = held(baselines()).get(&work).cloned()?;
    let then = held(&seat.baseline).clone();
    Some(Stand {
        then,
        reading: next_reading(),
        seat,
    })
}

/// [`stand`], noted as `freeze` fixes what is about to be read of the store. One at a
/// time: of two readings, the one with the later number is the later one.
pub fn stand_at<E>(
    work: OpenWork,
    freeze: impl FnOnce() -> Result<(), E>,
) -> Result<Option<Stand>, E> {
    static FREEZING: Mutex<()> = Mutex::new(());
    let _one = held(&FREEZING);
    let stand = stand(work);
    freeze()?;
    Ok(stand)
}

fn baselines() -> &'static Mutex<HashMap<OpenWork, Arc<Seat>>> {
    static MAP: OnceLock<Mutex<HashMap<OpenWork, Arc<Seat>>>> = OnceLock::new();
    MAP.get_or_init(Default::default)
}

fn locks() -> &'static Mutex<HashMap<PathBuf, Arc<Mutex<()>>>> {
    static MAP: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    MAP.get_or_init(Default::default)
}

/// A poisoned lock here guards plain data that is whole after every statement,
/// so the value is taken as it stands.
fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// One spelling per place: the folder holding the project resolved through its
/// links, and the project's own name kept as given (it may not exist yet).
pub fn key(path: &Path) -> PathBuf {
    let name = path.file_name();
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
    match (parent.and_then(|p| p.canonicalize().ok()), name) {
        (Some(dir), Some(name)) => dir.join(name),
        _ => std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()),
    }
}

/// The mutex for writes into the project at `path`. Hold its guard across the
/// check and the write.
pub fn lock(path: &Path) -> Arc<Mutex<()>> {
    held(locks()).entry(key(path)).or_default().clone()
}

/// Take `m`, whatever a panicking holder left behind: the lock guards no data.
pub fn guard(m: &Mutex<()>) -> MutexGuard<'_, ()> {
    held(m)
}

/// The mutexes for a write into `target` by the project standing at `stand`, whose own
/// place no other write may touch meanwhile: both, or one when they are the same. Taken
/// in one order whoever asks, so that two projects each saved over the other's place do
/// not wait for each other for ever.
pub(crate) fn locks_with_own(stand: Option<&Stand>, target: &Path) -> Vec<Arc<Mutex<()>>> {
    let mut places = vec![key(target)];
    places.extend(stand.map(|stand| stand.then.path.clone()));
    places.sort();
    places.dedup();
    places.iter().map(|place| lock(place)).collect()
}

/// Record what `work` expects at `path` from now on.
pub fn set(work: OpenWork, path: &Path, expect: Expect) {
    let seat = Arc::new(Seat {
        work,
        baseline: Mutex::new(Baseline {
            path: key(path),
            expect,
            holds: next_reading(),
            save_as: None,
        }),
        closed: AtomicBool::new(false),
    });
    let _before = held(baselines()).insert(work, seat);
}

/// A Save As put the project `work` down at `path`, in `shape`: the project is there
/// from now on, and `expect` is what the session left there. `named` is what the
/// project's `WorkInfo` named when the Save As read it. `None` when it had none. `since`
/// is where the project stood as the Save As read it.
///
/// A project closed meanwhile is not brought back: only the writes of it still under way
/// go to its new place.
pub(crate) fn becomes(
    work: OpenWork,
    path: &str,
    shape: WorkShape,
    expect: Expect,
    named: Option<&WorkInfo>,
    since: Option<&Stand>,
) {
    let place = Path::new(path);
    let now = match since {
        Some(since) => since.clone(),
        None => {
            set(work, place, expect.clone());
            match stand(work) {
                Some(now) => now,
                None => return,
            }
        }
    };
    let mut baseline = held(&now.seat.baseline);
    let mut left: Vec<Option<String>> = named
        .map(|info| info.file_name.clone())
        .into_iter()
        .collect();
    if let Some(before) = &baseline.save_as {
        left.extend(before.left.iter().cloned());
        left.push(Some(before.to.clone()));
    }
    left.retain(|name| name.as_deref() != Some(path));
    left.sort();
    left.dedup();
    *baseline = Baseline {
        path: key(place),
        expect,
        holds: now.reading,
        save_as: Some(Relocation {
            left,
            to: path.to_string(),
            shape,
        }),
    };
}

/// Read what is at `path` now and record it as what `work` expects there. For
/// the moments the session takes the disk as it is: just after opening a project,
/// and when a new one is created over a place the writer has just agreed to.
///
/// A file that cannot be read is recorded as one no save can match, so the next
/// save is stopped instead of writing over it.
pub fn set_from_disk(work: OpenWork, path: &Path) {
    let expect = match disk_state::probe(path) {
        Ok(state) => Expect::from_state(path, &state),
        Err(_) => Expect::File(String::new()),
    };
    set(work, path, expect);
}

/// What `work` expects at `path`, if it holds a baseline for that very path.
pub fn get(work: OpenWork, path: &Path) -> Option<Expect> {
    let key = key(path);
    baseline_of(work)
        .filter(|(place, _)| *place == key)
        .map(|(_, expect)| expect)
}

/// Where `work`'s project is, and what the session expects there.
pub fn baseline_of(work: OpenWork) -> Option<(PathBuf, Expect)> {
    let seat = held(baselines()).get(&work).cloned()?;
    let baseline = held(&seat.baseline);
    Some((baseline.path.clone(), baseline.expect.clone()))
}

/// Drop `work`'s baseline: the project is closed. The writes of it still under way keep
/// its place among themselves (see the module's documentation).
pub fn forget(work: OpenWork) {
    let gone = held(baselines()).remove(&work);
    match gone {
        Some(seat) => seat.closed.store(true, Ordering::Relaxed),
        None => crate::work_io::forget_opened(work),
    }
}

/// What a write of `work` into `path` must find there, or `None` for a `work` this
/// module was never told about (a store filled by hand, in a test), whose writes go
/// ahead as they always did.
///
/// `own_path` is the caller knowing that `path` is the project's own (a plain save,
/// which names no path). It is not worked out from `path` alone: the same place can
/// be spelt two ways (a link in the way, a network folder that stopped answering
/// while the path was resolved), and a save that took its own project for another
/// place would then find no baseline and write unchecked.
///
/// Anywhere else, a write of an open project **creates**: it expects nothing at the
/// path. A copy of the session's text (a rescue copy) never lands on a file that is
/// already there.
pub fn expectation(work: OpenWork, path: &Path, own_path: bool) -> Option<Expect> {
    Some(stand(work)?.expectation(path, own_path))
}

/// Whether the project at `path` may be written over by `work`: [`expectation`]
/// for a path not known to be the project's own, then [`check_against`].
///
/// A caller that checks twice (before reading, and again right before replacing)
/// takes the expectation once and uses [`check_against`] both times, so that a
/// close in between cannot turn the second check into no check.
pub fn check(work: OpenWork, path: &Path, replace: &str) -> Result<(), Refused> {
    match expectation(work, path, false) {
        Some(expect) => check_against(&expect, path, replace),
        None => Ok(()),
    }
}

/// Whether what is at `path` now is what `expect` says, or what the writer agreed
/// to write over.
///
/// `replace` is the writer's decision carried by the save: the digest of the one
/// file it may write over whatever the baseline says, [`REPLACE_NOTHING`] to
/// write where the project has gone missing, or empty for none.
pub fn check_against(expect: &Expect, path: &Path, replace: &str) -> Result<(), Refused> {
    let state = match disk_state::probe(path) {
        Ok(state) => state,
        Err(_) => return Err(Refused::bare(Refusal::UnreadableOnDisk)),
    };
    if let Expect::Folder(known) = expect {
        return check_folder(known, path, &state, replace);
    }
    match state {
        // A folder where a single file was expected is another project shape put
        // there by something else.
        DiskState::Folder => Err(Refused::bare(Refusal::ChangedOnDisk)),
        DiskState::NotDownloaded => Err(Refused::bare(Refusal::NotDownloaded)),
        DiskState::Missing => {
            if *expect == Expect::Nothing || replace == REPLACE_NOTHING {
                Ok(())
            } else {
                Err(Refused::bare(Refusal::MissingOnDisk))
            }
        }
        DiskState::File { digest, .. } => {
            let known = matches!(expect, Expect::File(d) if !d.is_empty() && *d == digest);
            let allowed = !replace.is_empty() && replace == digest;
            if known || allowed {
                Ok(())
            } else {
                Err(Refused {
                    refusal: Refusal::ChangedOnDisk,
                    disk_digest: Some(digest),
                    folder: None,
                })
            }
        }
    }
}

/// [`check_against`] for a project in the folder shape: the whole folder, both
/// ways. There is no file a writer could name to be written over: `replace`
/// only says, with [`REPLACE_NOTHING`], that the project may be written again
/// where its folder has gone.
fn check_folder(
    known: &FolderKnown,
    path: &Path,
    state: &DiskState,
    replace: &str,
) -> Result<(), Refused> {
    if let Some(reading) = &known.reading {
        return Err(Refused {
            refusal: Refusal::ChangedOnDisk,
            disk_digest: None,
            folder: Some(FolderDetail {
                reading: reading.clone(),
                ..FolderDetail::default()
            }),
        });
    }
    match state {
        DiskState::Folder => {}
        DiskState::Missing if replace == REPLACE_NOTHING || known.listing.is_empty() => {
            return Ok(());
        }
        DiskState::Missing => return Err(Refused::bare(Refusal::MissingOnDisk)),
        // A file where the folder was.
        _ => return Err(Refused::bare(Refusal::ChangedOnDisk)),
    }
    let root = folder_root(path);
    let disk = match Listing::scan(&root) {
        Ok(disk) => disk,
        Err(_) => return Err(Refused::bare(Refusal::UnreadableOnDisk)),
    };
    let own = skrib_format::folder_state::own_writes_under(&root);
    let mut diff = known.listing.diff(&disk);
    diff.added
        .retain(|rel| !skrib_format::folder_state::is_own_write(&root, &own, &disk, rel));
    if diff.is_empty() {
        return Ok(());
    }
    let cloud = disk.not_downloaded().len();
    Err(Refused {
        refusal: if cloud > 0 {
            Refusal::NotDownloaded
        } else {
            Refusal::ChangedOnDisk
        },
        disk_digest: None,
        folder: Some(FolderDetail {
            differ: diff.count(),
            total: disk.len().max(known.listing.len()),
            names: diff
                .paths()
                .into_iter()
                .take(NAMES_SHOWN)
                .map(str::to_string)
                .collect(),
            sync_marked: !disk.sync_marked().is_empty(),
            not_downloaded: cloud,
            partly_written: false,
            reading: String::new(),
        }),
    })
}

/// What a save of `work` into its folder at `path` must find and may do, from
/// the baseline `expect` (see `skrib_format::FolderTerms`). With
/// [`REPLACE_NOTHING`] and the folder gone, the project is written anew.
pub fn folder_terms(expect: &Expect, path: &Path, replace: &str) -> skrib_format::FolderTerms {
    let root = folder_root(path);
    let known = expect.folder().cloned().unwrap_or_default();
    let gone = replace == REPLACE_NOTHING && !root.exists();
    skrib_format::FolderTerms {
        known: if gone {
            Listing::default()
        } else {
            known.listing
        },
        unnamed: known.unnamed,
        own_writes: skrib_format::folder_state::own_writes_under(&root),
        remove_stored: known.remove_stored,
        own: identity(),
    }
}

/// The baseline after a save into a folder ran under `terms`, finished or
/// stopped half way: the folder as the save left it.
pub fn folder_after(terms: skrib_format::FolderTerms) -> Expect {
    Expect::Folder(Arc::new(FolderKnown {
        listing: terms.known,
        unnamed: terms.unnamed,
        remove_stored: terms.remove_stored,
        reading: None,
    }))
}

/// What a file looked like from the outside when it was last found to be the
/// one a session knows: enough to say, without reading it, that it has not been
/// touched since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Glance {
    len: u64,
    modified: Option<std::time::SystemTime>,
    /// For a project in the folder shape: every file's size and date.
    folder: Option<skrib_format::folder_state::Glance>,
}

/// What [`look`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Looked {
    /// A write of this process into the project is in progress: no news.
    Writing,
    /// Nothing to compare with: the project is not open, or it is of a shape no
    /// baseline is kept for.
    NotTracked,
    /// The project on disk is the one the session knows. The glance lets the
    /// next look skip reading the file while it stays as it is.
    Same(Option<Glance>),
    /// It is not: the same answer a save would get now.
    Differs(Refused),
}

/// Look at the project at `path` without writing: is it still the one `work`
/// knows?
///
/// For the probe that tells the writer a project changed on disk **before**
/// they type into the old version; the guarantee stays the check every save
/// makes. So it is cheap where it can be: `unchanged_since` is the [`Glance`]
/// an earlier look returned with [`Looked::Same`], and a file whose size and
/// date are still those is not read again. A file that changed keeps neither
/// through a sync client's download, and the save's own check reads it whatever
/// this says.
///
/// Never waits: while a save of this process holds the path, the answer is
/// [`Looked::Writing`], so that a session's own write is never news to it.
pub fn look(work: OpenWork, path: &Path, unchanged_since: Option<&Glance>) -> Looked {
    let lock = lock(path);
    let _not_writing = match lock.try_lock() {
        Ok(guard) => guard,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return Looked::Writing,
    };
    let Some(expect) = get(work, path) else {
        return Looked::NotTracked;
    };
    // A folder open for reading is watched by its own look, for the moment it
    // becomes whole ([`folder_reasons_now`]).
    if expect.folder().is_some_and(|k| k.reading.is_some()) {
        return Looked::NotTracked;
    }
    let glance = glance(path);
    if glance.is_some()
        && glance.as_ref() == unchanged_since
        && matches!(expect, Expect::File(_) | Expect::Folder(_))
    {
        return Looked::Same(glance);
    }
    match check_against(&expect, path, "") {
        // The glance was taken before the file was read: if the file changed in
        // between, the glance is the older one and the next look reads again.
        Ok(()) => Looked::Same(glance),
        Err(refused) => Looked::Differs(refused),
    }
}

/// The size and date of the regular file at `path`, when it is one.
fn glance(path: &Path) -> Option<Glance> {
    let md = std::fs::metadata(path).ok()?;
    if md.is_dir() {
        // Every file's, without reading one. The files of this process's own
        // writing are in it too, so a picture pasted moves it and the look
        // that follows reads, and finds nothing foreign.
        let folder = skrib_format::folder_state::Glance::take(&folder_root(path)).ok()?;
        return Some(Glance {
            len: 0,
            modified: None,
            folder: Some(folder),
        });
    }
    md.is_file().then(|| Glance {
        len: md.len(),
        modified: md.modified().ok(),
        folder: None,
    })
}

/// When the project at `path` was last written: the file's date, or that of
/// the file of the folder touched last. `None` for nothing there, or a file
/// system that keeps no date.
pub fn last_touched(path: &Path) -> Option<std::time::SystemTime> {
    let glance = glance(path)?;
    match &glance.folder {
        Some(folder) => folder.latest(),
        None => glance.modified,
    }
}

/// Copy the project file at `project` into `dir`, byte for byte, under a name
/// that says when, and return where it went.
///
/// For the version found on disk when the writer decides to keep their own: it
/// must survive the save that follows. The copy is **raw**: not read as a
/// project, not rewritten, so a file this build cannot even open is kept as it
/// is. `expected_digest` is the file the writer was told about; if the file at
/// `project` is no longer that one, nothing is kept and the error says so (the
/// save that would have followed is stopped by the check anyway).
///
/// Never writes over anything: the name is taken exclusively, and a clash gets
/// a number. Its note ([`origin_sidecar`]) names `project`.
pub fn set_aside(project: &Path, dir: &Path, expected_digest: &str) -> anyhow::Result<PathBuf> {
    set_aside_noted(project, dir, expected_digest, project)
}

/// [`set_aside`], the note naming `origin` as the project the copy is a version
/// of: the copy of a file that is not the project's own (the copy brought into a
/// merge) is still a version of that project.
///
/// The copy is written under a hidden name of its own ([`partial_of`]), synced,
/// checked against `expected_digest`, given its note, and only then renamed to
/// the name it is kept under ([`finish_set_aside`]). Whenever it stops, nothing
/// under that name is a partial copy or one with no note; what a stop leaves
/// under the hidden name is removed later ([`clean_set_aside_leftovers`]).
pub fn set_aside_noted(
    project: &Path,
    dir: &Path,
    expected_digest: &str,
    origin: &Path,
) -> anyhow::Result<PathBuf> {
    use anyhow::Context;
    use std::io::Write;

    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let stem = project
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("project");
    let ext = project
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("skrib");
    let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S");

    let mut source =
        std::fs::File::open(project).with_context(|| format!("opening {}", project.display()))?;
    let (target, partial, _hold) = claim_set_aside(
        dir,
        &format!("{stem} (set aside {stamp})"),
        Some(ext),
        false,
    )
    .with_context(|| format!("creating a copy in {}", dir.display()))?;
    let forget = || {
        let _ = std::fs::remove_file(&partial);
    };

    // Hashed as it is copied: the digest is of the bytes that reached the copy.
    let copied = (|| -> anyhow::Result<String> {
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&partial)
            .context("opening the copy")?;
        let mut hasher = HashingWriter {
            inner: &mut out,
            hasher: Default::default(),
        };
        std::io::copy(&mut source, &mut hasher).context("copying the version on disk")?;
        hasher.flush().context("copying the version on disk")?;
        let digest = hasher.hasher.finalize().to_hex().to_string();
        skrib_format::sync_file(&out).context("syncing the copy")?;
        Ok(digest)
    })();
    match copied {
        Ok(digest) if digest == expected_digest => {
            // Which project it is a version of: the copy is raw and says nothing
            // of where it came from. Without the note the copy would be kept and
            // never shown, so a note that cannot be written is a copy not taken.
            // The copy's name must survive a power cut as surely as the save
            // that is about to replace what it copies: `finish_set_aside` syncs
            // the folder.
            if let Err(e) = finish_set_aside(&partial, &target, origin) {
                forget();
                return Err(e).with_context(|| {
                    format!("keeping {} as {}", project.display(), target.display())
                });
            }
            Ok(target)
        }
        Ok(_) => {
            // Best effort: a copy of a file nobody asked about is not left behind.
            forget();
            anyhow::bail!(
                "{} changed again before it could be set aside",
                project.display()
            )
        }
        Err(e) => {
            forget();
            Err(e)
        }
    }
}

/// How the hidden name a version is written under, before it is kept, starts
/// and ends: [`partial_of`]. Spelt as the temporary files of a save are, which
/// sync services leave alone.
pub const PARTIAL_PREFIX: &str = ".~skrib-set-aside-";
/// See [`PARTIAL_PREFIX`].
pub const PARTIAL_SUFFIX: &str = ".part";

/// How long a version being written under its hidden name may go without a
/// write before it is taken for one a stop left behind: no copy still running
/// leaves its file this long untouched.
pub const PARTIAL_LEFTOVER_AGE: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// The hidden name, beside it, that the version to be kept at `kept` is written
/// under until it is whole and noted: `.~skrib-set-aside-<its name>.part`.
pub fn partial_of(kept: &Path) -> PathBuf {
    let name = kept
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    kept.with_file_name(format!("{PARTIAL_PREFIX}{name}{PARTIAL_SUFFIX}"))
}

/// The name of the version a hidden name of [`partial_of`] is written for, or
/// `None` for a name that is not one.
pub fn partial_for(name: &str) -> Option<&str> {
    name.strip_prefix(PARTIAL_PREFIX)?
        .strip_suffix(PARTIAL_SUFFIX)
        .filter(|kept| !kept.is_empty())
}

/// The lock file beside a hidden name ([`partial_of`]): `<hidden name>.lock`. Held
/// locked by the keep writing under that name for as long as it writes, so the
/// operating system says whether that keep is alive.
fn partial_lock(partial: &Path) -> PathBuf {
    let mut name = partial
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".lock");
    partial.with_file_name(name)
}

/// The hidden names this process is writing under, whatever its locks say.
fn keeping_here() -> &'static Mutex<std::collections::HashSet<PathBuf>> {
    static HERE: std::sync::OnceLock<Mutex<std::collections::HashSet<PathBuf>>> =
        std::sync::OnceLock::new();
    HERE.get_or_init(Default::default)
}

/// What says a name taken by [`claim_set_aside`] is being kept: the lock held on
/// its lock file, and its hidden name registered in this process. Hold it until
/// the version is named ([`finish_set_aside`]) or given up; dropping it lets go
/// of both and removes the lock file.
#[derive(Debug)]
pub struct KeepHold {
    partial: PathBuf,
    lock: Option<(std::fs::File, PathBuf)>,
}

impl Drop for KeepHold {
    fn drop(&mut self) {
        if let Some((file, path)) = self.lock.take() {
            let _ = file.unlock();
            drop(file);
            let _ = std::fs::remove_file(path);
        }
        held(keeping_here()).remove(&self.partial);
    }
}

/// Take a name in `dir` for a version to keep, `base` then `base 1`, `base 2`…,
/// with `ext` after it when given: one under which nothing is kept, with no note,
/// and whose hidden name ([`partial_of`]) this call creates, empty, as a file or
/// as a folder (`folder`). Returns the name it is to be kept under, the hidden
/// one, and the [`KeepHold`] that says it is being kept. Taking the hidden name
/// exclusively is what keeps two processes off one name. What stops left behind
/// in `dir` is removed first ([`clean_set_aside_leftovers`]).
pub fn claim_set_aside(
    dir: &Path,
    base: &str,
    ext: Option<&str>,
    folder: bool,
) -> std::io::Result<(PathBuf, PathBuf, KeepHold)> {
    clean_set_aside_leftovers(dir);
    for n in 0u32..1000 {
        let stem = if n == 0 {
            base.to_string()
        } else {
            format!("{base} {n}")
        };
        let kept = dir.join(match ext {
            Some(ext) => format!("{stem}.{ext}"),
            None => stem,
        });
        if std::fs::symlink_metadata(&kept).is_ok() || origin_sidecar(&kept).exists() {
            continue;
        }
        let partial = partial_of(&kept);
        // Registered before it exists: no look of this process at the folder
        // ever finds it unclaimed.
        if !held(keeping_here()).insert(partial.clone()) {
            continue;
        }
        let made = if folder {
            std::fs::create_dir(&partial)
        } else {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&partial)
                .map(drop)
        };
        let mut hold = KeepHold {
            partial: partial.clone(),
            lock: None,
        };
        match made {
            Ok(()) => {
                // Locked for the whole keep. A file system that locks no file
                // keeps no lock: the cleaner then removes nothing there. A lock
                // another holds (a cleaner about to remove this name's old lock
                // file, or a keep of another process) is no such file system:
                // the name is given up and another taken.
                let lock = partial_lock(&partial);
                let file = std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .open(&lock);
                match file.as_ref().map(|f| f.try_lock()) {
                    Ok(Ok(())) => {
                        hold.lock = file.ok().map(|f| (f, lock));
                    }
                    Ok(Err(std::fs::TryLockError::WouldBlock)) => {
                        drop(hold);
                        let _ = if folder {
                            std::fs::remove_dir(&partial)
                        } else {
                            std::fs::remove_file(&partial)
                        };
                        continue;
                    }
                    // Locks are not kept here, or the lock file cannot be made.
                    Ok(Err(std::fs::TryLockError::Error(_))) | Err(_) => {}
                }
                return Ok((kept, partial, hold));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("no free name"))
}

/// Keep the version written, whole, under its hidden name `partial` as `kept`:
/// its note ([`origin_sidecar`]) naming `origin` is written first and the folder
/// synced, then the one rename, then the folder synced again. A failure leaves
/// nothing of this run under `kept` and no note of its own; a name or a note
/// another keep put there is never touched. `partial` is the caller's to remove.
pub fn finish_set_aside(partial: &Path, kept: &Path, origin: &Path) -> anyhow::Result<()> {
    use anyhow::Context;
    let dir = kept.parent().unwrap_or(Path::new("."));
    // Whether this run wrote the note: only a note of its own is ever removed.
    let mut wrote = false;
    let mut noted = || -> anyhow::Result<()> {
        // Taken exclusively: a note already there is another keep's.
        let mut note = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(origin_sidecar(kept))
            .with_context(|| format!("noting where {} came from", kept.display()))?;
        wrote = true;
        std::io::Write::write_all(&mut note, origin.to_string_lossy().as_bytes())
            .and_then(|()| skrib_format::sync_file(&note))
            .with_context(|| format!("noting where {} came from", kept.display()))?;
        sync_folder(dir).with_context(|| format!("syncing {}", dir.display()))?;
        // Nothing takes a name whose hidden one is held: anything there now is
        // nobody's of this, and is never written over.
        anyhow::ensure!(
            std::fs::symlink_metadata(kept).is_err(),
            "{} appeared while it was being kept",
            kept.display()
        );
        std::fs::rename(partial, kept).with_context(|| format!("naming {}", kept.display()))?;
        Ok(())
    };
    if let Err(e) = noted() {
        if wrote {
            let _ = std::fs::remove_file(origin_sidecar(kept));
        }
        return Err(e);
    }
    sync_folder(dir).with_context(|| format!("syncing {}", dir.display()))
}

/// Remove from `dir` what a version being kept left when it was stopped before
/// it was named ([`set_aside_noted`], [`finish_set_aside`]): a file or a folder
/// under a hidden name of [`partial_of`], with the note written for its version
/// and its lock file. Best effort.
///
/// Only what is provably a leftover: of that exact shape, whose version is not
/// kept (nothing under its name), that no keep of this process is writing, whose
/// lock this call can take (the keep that held it has ended, however it ended:
/// the operating system lets go of a lock with its process), and in which
/// nothing was written for [`PARTIAL_LEFTOVER_AGE`]. A file system that cannot
/// say whether a file is locked, or a lock that cannot be tried, leaves
/// everything as it is: nothing is removed there. Not protected: a keep by a
/// program that takes no such lock (none of this one's), or a file system whose
/// locks do not reach other computers sharing it, where only the age protects a
/// keep under way.
pub fn clean_set_aside_leftovers(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    let old = |path: &Path| {
        latest_write(path)
            .and_then(|at| now.duration_since(at).ok())
            .is_some_and(|age| age > PARTIAL_LEFTOVER_AGE)
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        // A lock file whose hidden name is gone: the keep ended after naming
        // its version, before removing its lock file.
        if let Some(partial_name) = name.strip_suffix(".lock")
            && partial_for(partial_name).is_some()
        {
            let partial = dir.join(partial_name);
            let lock = entry.path();
            if std::fs::symlink_metadata(&partial).is_err()
                && !held(keeping_here()).contains(&partial)
                && old(&lock)
                && let Some(taken) = take_lock_of(&partial)
            {
                // A keep that took this name meanwhile found its lock held and
                // gave the name up: nothing of it is here to keep.
                taken.done();
            }
            continue;
        }
        let Some(kept) = partial_for(name) else {
            continue;
        };
        let kept = dir.join(kept);
        let partial = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink()
            || std::fs::symlink_metadata(&kept).is_ok()
            || held(keeping_here()).contains(&partial)
            || !old(&partial)
        {
            continue;
        }
        let Some(taken) = take_lock_of(&partial) else {
            continue;
        };
        // Looked at again under the lock: nothing named it meanwhile.
        if std::fs::symlink_metadata(&kept).is_ok() || !old(&partial) {
            taken.back_off();
            continue;
        }
        // The note first: a stop between the two leaves the hidden file, which
        // the next look removes, never a note with no copy being made.
        let _ = std::fs::remove_file(origin_sidecar(&kept));
        let _ = if kind.is_dir() {
            std::fs::remove_dir_all(&partial)
        } else {
            std::fs::remove_file(&partial)
        };
        taken.done();
    }
}

/// The lock of the hidden name `partial`, taken: `None` when another holds it,
/// or when the lock cannot be tried at all (a file system that locks nothing).
fn take_lock_of(partial: &Path) -> Option<TakenLock> {
    let path = partial_lock(partial);
    let made = std::fs::symlink_metadata(&path).is_err();
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .ok()?;
    if file.try_lock().is_err() {
        drop(file);
        if made {
            let _ = std::fs::remove_file(&path);
        }
        return None;
    }
    Some(TakenLock { file, path, made })
}

/// A lock the cleaner took. Let go of as it backs off, it removes the lock file
/// it made itself; one that was there stays as it was found.
struct TakenLock {
    file: std::fs::File,
    path: PathBuf,
    made: bool,
}

impl TakenLock {
    /// Let go, removing the lock file whatever made it: what it guarded is gone.
    fn done(self) {
        let TakenLock { file, path, .. } = self;
        drop(file);
        let _ = std::fs::remove_file(path);
    }

    /// Let go, leaving the lock file only when it was there before.
    fn back_off(self) {
        let TakenLock { file, path, made } = self;
        drop(file);
        if made {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// When anything under `path` was last written: the file's own time, or the
/// latest of a folder's and everything in it. Links are not followed.
fn latest_write(path: &Path) -> Option<std::time::SystemTime> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    let own = meta.modified().ok();
    if !meta.is_dir() {
        return own;
    }
    std::fs::read_dir(path)
        .ok()?
        .flatten()
        .filter_map(|e| latest_write(&e.path()))
        .chain(own)
        .max()
}

/// Run `replace`, which puts a finished project in place at `path`, only if what
/// is at `path` is still what `expect` says, holding the path's lock across the
/// look and the replacement.
///
/// For a write that does not go through a save: a restore, which writes the
/// restored project beside the target and then swaps it in. The swap comes long
/// after the writer was asked and the previous version was put in safety, and a
/// sync service can have brought another version meanwhile; that one was never
/// copied anywhere.
pub fn replace_checked(
    path: &Path,
    expect: &Expect,
    replace: impl FnOnce() -> std::io::Result<()>,
) -> anyhow::Result<()> {
    let lock = lock(path);
    let _writing = guard(&lock);
    check_against(expect, path, "").map_err(anyhow::Error::new)?;
    replace().map_err(anyhow::Error::new)
}

/// The note kept beside a copy of a project (a version set aside, a rescue copy),
/// naming the project it is a copy of: `<copy's name>.origin`, holding that
/// project's path.
///
/// The copy itself is never marked: a version set aside is kept byte for byte, and
/// may be a file this build cannot read. The note is what lets the Backups list
/// show a copy under its project, and a window opened on one offer to put it back.
pub fn origin_sidecar(copy: &Path) -> PathBuf {
    let mut name = copy
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".origin");
    copy.with_file_name(name)
}

/// Write the [`origin_sidecar`] of `copy`: it is a copy of the project at `project`.
pub fn write_origin(copy: &Path, project: &Path) -> std::io::Result<()> {
    std::fs::write(origin_sidecar(copy), project.to_string_lossy().as_bytes())
}

/// The project `copy` is a copy of, from its [`origin_sidecar`].
pub fn read_origin(copy: &Path) -> Option<String> {
    let text = std::fs::read_to_string(origin_sidecar(copy)).ok()?;
    let text = text.trim_end_matches(['\r', '\n']);
    (!text.is_empty()).then(|| text.to_string())
}

/// Where an unreadable version history was kept, and what the save that follows
/// may replace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryAside {
    /// The copy: a file for a single-file project, a folder for a folder project.
    pub path: PathBuf,
    /// For a single-file project, the digest of the file that was copied: the one
    /// file the save that follows may write over.
    pub replaces: Option<String>,
}

/// Keep, in `dir`, what holds the version history of the project at `project`,
/// as it is on disk now, before a save that starts a new history writes over it.
///
/// A single-file project is copied whole, raw, like [`set_aside`]: its history is
/// inside the file and cannot be taken out of something that does not read. A
/// folder project has its `history` folder copied, file by file; a file in it that
/// cannot be read is left out and the rest still kept, since what can be read is
/// exactly what is being saved here.
pub fn set_history_aside(project: &Path, dir: &Path) -> anyhow::Result<HistoryAside> {
    use anyhow::Context;

    let root = skrib_format::folder_root(&project.to_string_lossy());
    if !root.is_dir() {
        let digest = match disk_state::probe(project)
            .with_context(|| format!("reading {}", project.display()))?
        {
            DiskState::File { digest, .. } => digest,
            _ => anyhow::bail!("{} is not a file that can be copied", project.display()),
        };
        let path = set_aside(project, dir, &digest)?;
        return Ok(HistoryAside {
            path,
            replaces: Some(digest),
        });
    }

    let history = root.join(skrib_format::history::HISTORY_DIR);
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let stem = root
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("project");
    let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S");
    // Copied under a hidden name, and named once whole and noted
    // (`finish_set_aside`): a stop never leaves half of it under its name.
    let (target, partial, _hold) = claim_set_aside(
        dir,
        &format!("{stem} history (set aside {stamp})"),
        None,
        true,
    )
    .with_context(|| format!("creating a folder in {}", dir.display()))?;
    // One level: the history folder holds an index and one file per version.
    let entries = match std::fs::read_dir(&history) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Err(e) = finish_set_aside(&partial, &target, &root) {
                let _ = std::fs::remove_dir_all(&partial);
                return Err(e);
            }
            return Ok(HistoryAside {
                path: target,
                replaces: None,
            });
        }
        Err(e) => {
            let _ = std::fs::remove_dir(&partial);
            return Err(e).with_context(|| format!("listing {}", history.display()));
        }
    };
    // From here on a failure removes what was copied so far: half a copy called
    // "kept" would let the save that follows write over the only whole one.
    let copied = (|| -> anyhow::Result<()> {
        for entry in entries.flatten() {
            // `DirEntry::file_type` does not follow a link: a link is not copied.
            if !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            // A file that cannot be **read** is left out: it is the unreadable
            // part, and nothing can keep it. A copy that cannot be **written**
            // (a full disk, a folder gone read-only) is a failure of the keeping.
            let Ok(mut from) = std::fs::File::open(entry.path()) else {
                continue;
            };
            let to_path = partial.join(entry.file_name());
            let mut to = std::fs::File::create(&to_path)
                .with_context(|| format!("creating {}", to_path.display()))?;
            let mut buf = vec![0u8; 1 << 16];
            loop {
                let n = match std::io::Read::read(&mut from, &mut buf) {
                    // Synced through the handle that wrote it: Windows syncs no
                    // file opened only to be read.
                    Ok(0) => {
                        skrib_format::sync_file(&to)
                            .with_context(|| format!("syncing {}", to_path.display()))?;
                        break;
                    }
                    Ok(n) => n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    // Unreadable part-way: what was read of it is dropped.
                    Err(_) => {
                        drop(to);
                        let _ = std::fs::remove_file(&to_path);
                        break;
                    }
                };
                std::io::Write::write_all(&mut to, &buf[..n])
                    .with_context(|| format!("writing {}", to_path.display()))?;
            }
        }
        sync_folder(&partial).with_context(|| format!("syncing {}", partial.display()))?;
        finish_set_aside(&partial, &target, &root)
    })();
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(e);
    }
    Ok(HistoryAside {
        path: target,
        replaces: None,
    })
}

/// Ask for `dir`'s entries to reach its storage. A folder that cannot be opened or
/// a file system with no such request is not a failure: nothing more can be asked.
#[cfg(unix)]
fn sync_folder(dir: &Path) -> std::io::Result<()> {
    let Ok(handle) = std::fs::File::open(dir) else {
        return Ok(());
    };
    match handle.sync_all() {
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::Unsupported | std::io::ErrorKind::InvalidInput
            ) || e.raw_os_error() == Some(25) =>
        {
            Ok(())
        }
        other => other,
    }
}

/// Windows has no directory handle to sync.
#[cfg(not(unix))]
fn sync_folder(_dir: &Path) -> std::io::Result<()> {
    Ok(())
}

/// A writer that hashes what goes through it.
struct HashingWriter<'a, W: std::io::Write> {
    inner: &'a mut W,
    hasher: blake3::Hasher,
}

impl<W: std::io::Write> std::io::Write for HashingWriter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest(bytes: &[u8]) -> String {
        skrib_format::disk_state::digest_reader(bytes).unwrap().0
    }

    #[test]
    fn an_untouched_file_may_be_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        std::fs::write(&path, b"mine").unwrap();
        let work = OpenWork::detached();
        set_from_disk(work, &path);
        assert_eq!(check(work, &path, ""), Ok(()));
    }

    #[test]
    fn a_file_changed_by_something_else_stops_the_save_and_names_itself() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        std::fs::write(&path, b"mine").unwrap();
        let work = OpenWork::detached();
        set_from_disk(work, &path);
        std::fs::write(&path, b"hers").unwrap();
        assert_eq!(
            check(work, &path, ""),
            Err(Refused {
                refusal: Refusal::ChangedOnDisk,
                disk_digest: Some(digest(b"hers")),
                folder: None,
            })
        );
    }

    #[test]
    fn a_look_says_what_a_save_would_find_and_reads_only_what_changed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        std::fs::write(&path, b"mine").unwrap();
        let work = OpenWork::detached();
        assert_eq!(look(work, &path, None), Looked::NotTracked);
        set_from_disk(work, &path);
        let Looked::Same(Some(seen)) = look(work, &path, None) else {
            panic!("an untouched file is the same");
        };
        // Untouched since: the same answer, by its size and date alone. Proved
        // by making the file unreadable as a baseline would see it: the look
        // does not get that far.
        set(work, &path, Expect::File("not what is there".to_string()));
        assert_eq!(
            look(work, &path, Some(&seen)),
            Looked::Same(Some(seen.clone()))
        );
        // Without the glance it is read, and found different.
        assert!(matches!(look(work, &path, None), Looked::Differs(_)));

        // Another version arrives: another size, so it is read.
        set_from_disk(work, &path);
        std::fs::write(&path, b"hers, longer").unwrap();
        assert_eq!(
            look(work, &path, Some(&seen)),
            Looked::Differs(Refused {
                refusal: Refusal::ChangedOnDisk,
                disk_digest: Some(digest(b"hers, longer")),
                folder: None,
            })
        );
        // Gone.
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            look(work, &path, Some(&seen)),
            Looked::Differs(Refused {
                refusal: Refusal::MissingOnDisk,
                disk_digest: None,
                folder: None,
            })
        );
        forget(work);
    }

    #[test]
    fn a_look_during_a_write_of_our_own_is_no_news() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        std::fs::write(&path, b"mine").unwrap();
        let work = OpenWork::detached();
        set_from_disk(work, &path);
        let lock = lock(&path);
        let writing = guard(&lock);
        // Mid-write the file is neither the old one nor the new one.
        std::fs::write(&path, b"half").unwrap();
        assert_eq!(look(work, &path, None), Looked::Writing);
        drop(writing);
        assert!(matches!(look(work, &path, None), Looked::Differs(_)));
        forget(work);
    }

    /// A folder project of three files, and its path.
    fn a_folder() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Novel");
        std::fs::create_dir_all(root.join("binders/00-book/text")).unwrap();
        std::fs::write(root.join("project.skrib"), b"manifest").unwrap();
        std::fs::write(root.join("binders/00-book/items.ron"), b"items").unwrap();
        std::fs::write(root.join("binders/00-book/text/1-one.djot"), b"one").unwrap();
        (dir, root)
    }

    #[test]
    fn a_folder_project_is_looked_at_file_by_file() {
        let (_dir, root) = a_folder();
        let work = OpenWork::detached();
        set_from_disk(work, &root);
        let Looked::Same(seen) = look(work, &root, None) else {
            panic!("as the session knows it");
        };
        assert!(seen.is_some());
        assert_eq!(look(work, &root, seen.as_ref()), Looked::Same(seen.clone()));
        assert!(last_touched(&root).is_some());

        std::fs::write(root.join("binders/00-book/text/1-one.djot"), b"one, hers").unwrap();
        let Looked::Differs(refused) = look(work, &root, seen.as_ref()) else {
            panic!("a text changed");
        };
        assert_eq!(refused.refusal, Refusal::ChangedOnDisk);
        let detail = refused.folder.clone().expect("how the folder differs");
        assert_eq!(detail.differ, 1);
        assert_eq!(detail.total, 3);
        assert_eq!(detail.names, ["binders/00-book/text/1-one.djot"]);
        assert!(refused.detail_json().contains("1-one.djot"));
        forget(work);
    }

    #[test]
    fn a_folder_open_for_reading_takes_no_save_and_is_not_looked_at() {
        let (_dir, root) = a_folder();
        let work = OpenWork::detached();
        let listing = Listing::scan(&root).unwrap();
        set(
            work,
            &root,
            Expect::Folder(Arc::new(FolderKnown {
                listing,
                reading: Some("[]".into()),
                ..FolderKnown::default()
            })),
        );
        assert_eq!(reading(work).as_deref(), Some("[]"));
        let refused = check(work, &root, "").expect_err("no save into it");
        assert_eq!(refused.refusal, Refusal::ChangedOnDisk);
        assert_eq!(refused.folder.unwrap().reading, "[]");
        assert_eq!(look(work, &root, None), Looked::NotTracked);
        forget(work);
        assert_eq!(reading(work), None);
    }

    #[test]
    fn what_this_process_put_in_the_folder_is_not_a_change() {
        let (_dir, root) = a_folder();
        let work = OpenWork::detached();
        set_from_disk(work, &root);
        std::fs::create_dir_all(root.join("assets")).unwrap();
        let picture = root.join("assets/0a0b.png");
        std::fs::write(&picture, b"png").unwrap();
        assert!(check(work, &root, "").is_err(), "unknown: someone else's");
        skrib_format::folder_state::note_own_write(&picture);
        assert_eq!(check(work, &root, ""), Ok(()));
        let expect = get(work, &root).unwrap();
        let terms = folder_terms(&expect, &root, "");
        assert_eq!(
            terms
                .own_writes
                .get("assets/0a0b.png")
                .and_then(|w| w.as_ref())
                .map(|w| w.len),
            Some(3)
        );
        forget(work);
        assert!(
            skrib_format::folder_state::own_writes_under(&root).is_empty(),
            "forgotten with the project"
        );
    }

    #[test]
    fn a_folder_gone_from_its_path_is_missing_until_the_writer_says() {
        let (_dir, root) = a_folder();
        let work = OpenWork::detached();
        set_from_disk(work, &root);
        let expect = get(work, &root).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            check(work, &root, "").unwrap_err().refusal,
            Refusal::MissingOnDisk
        );
        assert_eq!(check(work, &root, REPLACE_NOTHING), Ok(()));
        // Written again there, it is a new folder: nothing is expected in it.
        assert!(
            folder_terms(&expect, &root, REPLACE_NOTHING)
                .known
                .is_empty()
        );
        assert!(!folder_terms(&expect, &root, "").known.is_empty());
        forget(work);
    }

    #[test]
    fn the_writer_s_decision_is_for_one_open() {
        let (_dir, root) = a_folder();
        let orphan = "binders/00-book/text/9-late.djot".to_string();
        let listing = Listing::scan(&root).unwrap();
        let judged = open_folder(&root, listing.clone(), 18, vec![orphan.clone()]);
        assert!(
            judged
                .reading
                .as_deref()
                .is_some_and(|r| r.contains("unnamed"))
        );
        assert!(judged.unnamed.is_empty());

        decide_folder(&root, FolderDecision::Accept);
        let accepted = open_folder(&root, listing.clone(), 18, vec![orphan.clone()]);
        assert_eq!(accepted.reading, None);
        assert!(accepted.unnamed.contains(&orphan), "kept, apart");

        let again = open_folder(&root, listing, 18, vec![orphan]);
        assert!(again.reading.is_some(), "the decision was for that open");
    }

    #[test]
    fn a_save_this_computer_did_not_finish_is_asked_about() {
        let (_dir, root) = a_folder();
        let listing = Listing::scan(&root).unwrap();
        seal::write(
            &root,
            &seal::Seal::new(
                seal::SealState::Saving,
                &identity(),
                &listing,
                vec![],
                &Default::default(),
            ),
        )
        .unwrap();
        let judged = open_folder(&root, listing.clone(), seal::SEALED_FROM, vec![]);
        assert_eq!(
            judged.reading.as_deref(),
            Some(r#"[{"kind":"interrupted_here"}]"#)
        );
        decide_folder(&root, FolderDecision::Accept);
        assert_eq!(
            open_folder(&root, listing, seal::SEALED_FROM, vec![]).reading,
            None
        );
    }

    #[test]
    fn an_acceptance_answers_the_folder_the_writer_was_shown() {
        let (_dir, root) = a_folder();
        let listing = Listing::scan(&root).unwrap();
        let one = vec!["binders/00-book/text/9-late.djot".to_string()];
        let shown = open_folder(&root, listing.clone(), 18, one.clone())
            .reading
            .expect("asked");

        // More of the other computer's save arrived before the open ran: the
        // answer was to another folder, and the writer is asked again.
        let two = vec![one[0].clone(), "binders/00-book/text/9-later.djot".into()];
        answer_folder(
            &root,
            FolderDecision::Accept,
            &shown,
            shown_mark(&root, &shown).as_deref(),
        );
        let changed = open_folder(&root, listing.clone(), 18, two);
        assert!(changed.reading.is_some());
        assert!(changed.unnamed.is_empty(), "nothing kept on an old answer");

        // The folder as shown: taken as it is.
        answer_folder(
            &root,
            FolderDecision::Accept,
            &shown,
            shown_mark(&root, &shown).as_deref(),
        );
        let accepted = open_folder(&root, listing.clone(), 18, one.clone());
        assert_eq!(accepted.reading, None);
        assert_eq!(accepted.unnamed.len(), 1);

        // The same reasons to the letter, from another folder: the notice
        // names the first few files only, and a file it did not name changed.
        answer_folder(
            &root,
            FolderDecision::Accept,
            &shown,
            shown_mark(&root, &shown).as_deref(),
        );
        let mut other = listing.clone();
        other.files.insert(
            "tags.ron".into(),
            skrib_format::folder_state::entry_of_bytes("tags.ron", b"arrived since"),
        );
        let again = open_folder(&root, other.clone(), 18, one.clone());
        assert_eq!(again.reading.as_deref(), Some(shown.as_str()));
        assert!(again.unnamed.is_empty(), "not the folder that was shown");
        // Passing it over is an answer to what was shown too. The mark is
        // the one taken at the answer: the last look was at the other folder.
        let mark = shown_mark(&root, &shown);
        answer_folder(&root, FolderDecision::Trust, &shown, mark.as_deref());
        assert!(
            open_folder(&root, listing.clone(), 18, one.clone())
                .reading
                .is_some()
        );
        // An answer with no mark is never applied.
        answer_folder(&root, FolderDecision::Trust, &shown, None);
        assert!(
            open_folder(&root, listing.clone(), 18, one.clone())
                .reading
                .is_some()
        );
        // A look made after the answer does not move the answer onto the
        // folder that look found.
        let mark = shown_mark(&root, &shown);
        note_shown(&root, &shown, folder_mark(&other, &one));
        answer_folder(&root, FolderDecision::Trust, &shown, mark.as_deref());
        assert_eq!(
            open_folder(&root, listing.clone(), 18, one.clone()).reading,
            None,
            "the folder that was shown"
        );

        // A decision taken back is no decision.
        answer_folder(
            &root,
            FolderDecision::Accept,
            &shown,
            shown_mark(&root, &shown).as_deref(),
        );
        forget_folder_decision(&root.join("project.skrib"));
        assert!(open_folder(&root, listing, 18, one).reading.is_some());
    }

    #[test]
    fn what_an_earlier_session_kept_is_kept_by_this_one() {
        let (_dir, root) = a_folder();
        let late = "binders/00-book/text/9-late.djot".to_string();
        std::fs::create_dir_all(root.join("binders/00-book/text")).unwrap();
        std::fs::write(root.join(&late), b"arrived early").unwrap();
        let listing = Listing::scan(&root).unwrap();
        let orphans = vec![late.clone()];
        let seal_with = |kept: &[&String]| {
            seal::write(
                &root,
                &seal::Seal::new(
                    seal::SealState::Complete,
                    &identity(),
                    &listing,
                    vec![],
                    &kept.iter().map(|k| k.to_string()).collect(),
                ),
            )
            .unwrap();
        };
        // Sealed by the save that kept it: open for writing, and still kept.
        seal_with(&[&late]);
        let opened = open_folder(&root, listing.clone(), seal::SEALED_FROM, orphans.clone());
        assert_eq!(opened.reading, None);
        assert!(
            opened.unnamed.contains(&late),
            "no save of this session removes it"
        );
        // Sealed with nothing kept: a save would remove it, so the writer is
        // asked, whatever the seal says of the folder.
        seal_with(&[]);
        let asked = open_folder(&root, listing, seal::SEALED_FROM, orphans);
        assert!(
            asked
                .reading
                .as_deref()
                .is_some_and(|r| r.contains("unnamed"))
        );
        assert!(asked.unnamed.is_empty());
    }

    #[test]
    fn a_seal_s_removal_list_is_taken_only_for_the_folder_it_describes() {
        let (_dir, root) = a_folder();
        let listing = Listing::scan(&root).unwrap();
        let gone = "resources/11111111-1111-4111-8111-111111111111".to_string();
        let seal_of = |sealed: &Listing| {
            seal::write(
                &root,
                &seal::Seal::new(
                    seal::SealState::Complete,
                    &identity(),
                    sealed,
                    vec![gone.clone()],
                    &Default::default(),
                ),
            )
            .unwrap();
        };
        seal_of(&listing);
        assert_eq!(
            open_folder(&root, listing.clone(), seal::SEALED_FROM, vec![]).remove_stored,
            std::slice::from_ref(&gone)
        );
        // Another computer's seal, arrived ahead of its files: it speaks of a
        // folder this one is not, even when the writer said not to check.
        let mut theirs = listing.clone();
        theirs.files.insert(
            "tags.ron".into(),
            skrib_format::folder_state::entry_of_bytes("tags.ron", b"theirs"),
        );
        seal_of(&theirs);
        let read = open_folder(&root, listing.clone(), seal::SEALED_FROM, vec![]);
        assert!(read.reading.is_some());
        assert!(read.remove_stored.is_empty());
        decide_folder(&root, FolderDecision::Trust);
        let trusted = open_folder(&root, listing.clone(), seal::SEALED_FROM, vec![]);
        assert_eq!(trusted.reading, None);
        assert!(trusted.remove_stored.is_empty());
        // And one beside an older manifest is void.
        seal_of(&listing);
        assert!(
            open_folder(&root, listing, seal::SEALED_FROM - 1, vec![])
                .remove_stored
                .is_empty()
        );
    }

    #[test]
    fn seeing_a_change_does_not_move_the_baseline() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        std::fs::write(&path, b"mine").unwrap();
        let work = OpenWork::detached();
        set_from_disk(work, &path);
        std::fs::write(&path, b"hers").unwrap();
        assert!(check(work, &path, "").is_err());
        // The second save is stopped exactly like the first.
        assert!(check(work, &path, "").is_err());
    }

    #[test]
    fn the_writer_may_name_the_one_file_to_replace() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        std::fs::write(&path, b"mine").unwrap();
        let work = OpenWork::detached();
        set_from_disk(work, &path);
        std::fs::write(&path, b"hers").unwrap();
        assert_eq!(check(work, &path, &digest(b"hers")), Ok(()));
        // And only that one: a third version arriving in between is not covered
        // by a decision taken about the second.
        std::fs::write(&path, b"a third").unwrap();
        assert_eq!(
            check(work, &path, &digest(b"hers")).map_err(|r| r.refusal),
            Err(Refusal::ChangedOnDisk)
        );
    }

    #[test]
    fn a_project_gone_from_its_path_stops_the_save_until_the_writer_says() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        std::fs::write(&path, b"mine").unwrap();
        let work = OpenWork::detached();
        set_from_disk(work, &path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            check(work, &path, "").map_err(|r| r.refusal),
            Err(Refusal::MissingOnDisk)
        );
        assert_eq!(check(work, &path, REPLACE_NOTHING), Ok(()));
    }

    #[test]
    fn a_new_project_expects_nothing_and_is_stopped_by_a_file_that_appeared() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        let work = OpenWork::detached();
        set_from_disk(work, &path);
        assert_eq!(check(work, &path, ""), Ok(()));
        std::fs::write(&path, b"hers").unwrap();
        assert_eq!(
            check(work, &path, "").map_err(|r| r.refusal),
            Err(Refusal::ChangedOnDisk)
        );
    }

    #[test]
    fn a_baseline_is_for_one_path_and_one_open_project() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        let other = dir.path().join("Copy.skrib");
        std::fs::write(&path, b"mine").unwrap();
        std::fs::write(&other, b"copy").unwrap();
        let work = OpenWork::detached();
        set_from_disk(work, &path);
        // Another path: nothing is known of it.
        assert_eq!(get(work, &other), None);
        // Another open project on the same file holds its own baseline.
        let second = OpenWork::detached();
        assert_eq!(get(second, &path), None);
        forget(work);
        assert_eq!(get(work, &path), None);
    }

    #[test]
    fn two_spellings_of_one_place_share_a_lock() {
        let dir = tempfile::tempdir().unwrap();
        let direct = dir.path().join("Novel.skrib");
        let roundabout = dir.path().join("sub").join("..").join("Novel.skrib");
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        assert!(Arc::ptr_eq(&lock(&direct), &lock(&roundabout)));
    }

    #[test]
    fn the_version_on_disk_is_set_aside_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        // Not a project at all: it is kept all the same, exactly as it is.
        std::fs::write(&path, b"not even a zip").unwrap();
        let aside = dir.path().join("aside");
        let kept = set_aside(&path, &aside, &digest(b"not even a zip")).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), b"not even a zip");
        assert!(kept.starts_with(&aside));
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"not even a zip",
            "untouched"
        );
        // A second one the same second does not replace the first.
        let again = set_aside(&path, &aside, &digest(b"not even a zip")).unwrap();
        assert_ne!(kept, again);
        assert!(kept.exists());
    }

    /// A version kept is named only once whole and noted: nothing is left under
    /// its hidden name, and its note names the project it was kept for.
    #[test]
    fn a_version_is_named_only_once_whole_and_noted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("copy.skrib");
        std::fs::write(&path, b"the copy brought in").unwrap();
        let project = dir.path().join("Novel.skrib");
        let aside = dir.path().join("aside");
        let kept =
            set_aside_noted(&path, &aside, &digest(b"the copy brought in"), &project).unwrap();
        assert_eq!(
            read_origin(&kept),
            Some(project.to_string_lossy().into_owned())
        );
        let mut names: Vec<String> = std::fs::read_dir(&aside)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        let name = kept.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(names, vec![name.clone(), format!("{name}.origin")]);
        assert_eq!(
            partial_for(&format!(".~skrib-set-aside-{name}.part")),
            Some(name.as_str())
        );
        assert_eq!(partial_for(".~skrib-set-aside-.part"), None);
        assert_eq!(partial_for("Novel (set aside x).skrib"), None);
    }

    /// A keep still under way is never removed, however old its files look (a
    /// long stretch with nothing written, a clock set forward): the lock it
    /// holds says it is alive, and a keep of this very process is known as
    /// such. Once it has ended, its leftovers go.
    #[test]
    fn a_keep_under_way_is_never_taken_for_a_leftover() {
        let dir = tempfile::tempdir().unwrap();
        let aside = dir.path();
        let old = std::time::SystemTime::now() - PARTIAL_LEFTOVER_AGE * 4;
        let age = |path: &Path| {
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(old)
                .unwrap();
        };

        // A keep of another process: its lock held, its file old.
        let other = partial_of(&aside.join("Novel (set aside a).skrib"));
        std::fs::write(&other, b"being written").unwrap();
        age(&other);
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(partial_lock(&other))
            .unwrap();
        if lock.try_lock().is_err() {
            // A file system that locks nothing: no look at it is made here.
            return;
        }
        // A keep of this process, its file old too.
        let (_, own, hold) =
            claim_set_aside(aside, "Novel (set aside b)", Some("skrib"), false).unwrap();
        std::fs::write(&own, b"being written here").unwrap();
        age(&own);

        clean_set_aside_leftovers(aside);
        assert!(other.exists(), "its keep holds its lock");
        assert!(own.exists(), "a keep of this process");

        // Both end without naming their version, as a stop would.
        drop(lock);
        drop(hold);
        clean_set_aside_leftovers(aside);
        assert!(!other.exists());
        assert!(!partial_lock(&other).exists());
        assert!(!own.exists(), "its keep let go of it unnamed");
    }

    /// Another process holds the lock of a hidden name (its cleaner, about to
    /// remove that name's leftover lock file): a keep never takes that name
    /// without its lock, it takes another, locked. Only a file system that locks
    /// nothing lets a keep go on unlocked.
    #[test]
    fn a_name_whose_lock_another_holds_is_not_taken_unlocked() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("Novel (set aside x).skrib");
        // The other process: its handle on the lock file of that name, locked.
        let other = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(partial_lock(&partial_of(&first)))
            .unwrap();
        if other.try_lock().is_err() {
            return; // A file system that locks nothing.
        }
        let (kept, partial, hold) =
            claim_set_aside(dir.path(), "Novel (set aside x)", Some("skrib"), false).unwrap();
        assert_ne!(kept, first, "the name whose lock is held is not taken");
        assert!(hold.lock.is_some(), "the name taken is locked");
        let probe = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(partial_lock(&partial))
            .unwrap();
        assert!(probe.try_lock().is_err(), "held by the keep");
        assert!(
            !partial_of(&first).exists(),
            "nothing is left under the other name"
        );
        drop(other);
    }

    /// The cleaner leaves no lock file of its own beside a hidden name it does
    /// not remove.
    #[test]
    fn a_cleaner_that_backs_off_leaves_no_lock_file_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join("Novel (set aside a).skrib");
        let partial = partial_of(&kept);
        std::fs::write(&partial, b"half").unwrap();
        // Old by its time, but its version is there: no leftover.
        std::fs::File::options()
            .write(true)
            .open(&partial)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - PARTIAL_LEFTOVER_AGE * 2)
            .unwrap();
        std::fs::write(&kept, b"named").unwrap();
        clean_set_aside_leftovers(dir.path());
        assert!(partial.exists());
        assert!(!partial_lock(&partial).exists());
    }

    /// A keep that finds its name, or that name's note, taken by another keep
    /// fails, and leaves the other's note and version as they are.
    #[test]
    fn a_keep_never_removes_a_note_it_did_not_write() {
        let dir = tempfile::tempdir().unwrap();
        let project = Path::new("/books/Novel");
        let (kept, partial, _hold) =
            claim_set_aside(dir.path(), "Novel (set aside x)", None, true).unwrap();
        // Another program put a version and its note under that name meanwhile.
        std::fs::create_dir(&kept).unwrap();
        std::fs::write(kept.join("a"), b"theirs").unwrap();
        write_origin(&kept, Path::new("/books/Other")).unwrap();
        assert!(finish_set_aside(&partial, &kept, project).is_err());
        assert_eq!(read_origin(&kept).as_deref(), Some("/books/Other"));
        assert_eq!(std::fs::read(kept.join("a")).unwrap(), b"theirs");

        // Only the note there: the same.
        let (kept, partial, _hold) =
            claim_set_aside(dir.path(), "Novel (set aside y)", None, true).unwrap();
        write_origin(&kept, Path::new("/books/Other")).unwrap();
        assert!(finish_set_aside(&partial, &kept, project).is_err());
        assert_eq!(read_origin(&kept).as_deref(), Some("/books/Other"));
        assert!(!kept.exists());
    }

    /// What a stop leaves under a hidden name (a file or a folder, and the note
    /// written for its version) is removed once nothing was written in it for a
    /// while and its version is not there; nothing else is.
    #[test]
    fn only_what_a_stopped_keeping_left_is_cleaned_and_only_once_it_is_stale() {
        let dir = tempfile::tempdir().unwrap();
        let aside = dir.path();
        let old = std::time::SystemTime::now() - PARTIAL_LEFTOVER_AGE * 2;
        let age = |path: &Path| {
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(old)
                .unwrap();
        };
        let project = Path::new("/books/Novel.skrib");
        // Stopped after its note, before its rename: half a copy, and a note.
        let stopped = aside.join("Novel (set aside a).skrib");
        let stopped_partial = partial_of(&stopped);
        std::fs::write(&stopped_partial, b"half a cop").unwrap();
        write_origin(&stopped, project).unwrap();
        age(&stopped_partial);
        // A folder stopped while it was copied.
        let folder = aside.join("Novel (set aside b)");
        let folder_partial = partial_of(&folder);
        std::fs::create_dir_all(folder_partial.join("texts")).unwrap();
        std::fs::write(folder_partial.join("texts").join("1.txt"), b"a").unwrap();
        age(&folder_partial.join("texts").join("1.txt"));
        for folder in [folder_partial.join("texts"), folder_partial.clone()] {
            let mut options = std::fs::OpenOptions::new();
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                // FILE_FLAG_BACKUP_SEMANTICS: Windows opens no folder without it,
                // and sets its times only through a handle that may write.
                options.write(true).custom_flags(0x0200_0000);
            }
            #[cfg(not(windows))]
            options.read(true);
            options.open(folder).unwrap().set_modified(old).unwrap();
        }
        // One still being written.
        let running = partial_of(&aside.join("Novel (set aside c).skrib"));
        std::fs::write(&running, b"being written").unwrap();
        // One whose version is there: not provably a leftover.
        let there = aside.join("Novel (set aside d).skrib");
        std::fs::write(&there, b"kept").unwrap();
        std::fs::write(partial_of(&there), b"?").unwrap();
        age(&partial_of(&there));
        // Names of another shape, however old.
        let other = aside.join(".~skrib-something-else.part");
        std::fs::write(&other, b"x").unwrap();
        age(&other);

        clean_set_aside_leftovers(aside);
        assert!(!stopped_partial.exists());
        assert!(!origin_sidecar(&stopped).exists(), "its note goes with it");
        assert!(!folder_partial.exists(), "a folder stopped half copied");
        assert!(running.exists(), "still being written");
        assert!(partial_of(&there).exists() && there.exists());
        assert!(other.exists());
    }

    #[test]
    fn a_file_that_changed_again_is_not_set_aside_under_the_old_answer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        std::fs::write(&path, b"a third version").unwrap();
        let aside = dir.path().join("aside");
        assert!(set_aside(&path, &aside, &digest(b"the second")).is_err());
        assert_eq!(
            std::fs::read_dir(&aside).unwrap().count(),
            0,
            "nothing left behind"
        );
    }

    #[test]
    fn a_decision_is_taken_once_and_not_after_it_went_stale() {
        let dir = tempfile::tempdir().unwrap();
        let fresh = dir.path().join("fresh");
        let stale = dir.path().join("stale");
        let t0 = std::time::Instant::now();
        decide_folder_at(&fresh, FolderDecision::Accept, None, t0);
        assert_eq!(
            take_folder_decision_at(&fresh, t0 + DECISION_HOLDS),
            Some(FolderDecision::Accept)
        );
        assert_eq!(take_folder_decision_at(&fresh, t0), None, "taken once");
        // Named by the manifest inside or by the folder: the same project.
        decide_folder_at(
            &fresh.join("project.skrib"),
            FolderDecision::Trust,
            None,
            t0,
        );
        assert_eq!(
            take_folder_decision_at(&fresh, t0),
            Some(FolderDecision::Trust)
        );
        decide_folder_at(&stale, FolderDecision::Trust, None, t0);
        assert_eq!(
            take_folder_decision_at(
                &stale,
                t0 + DECISION_HOLDS + std::time::Duration::from_secs(1)
            ),
            None
        );
        // And it is gone, not waiting for a clock that goes back.
        assert_eq!(take_folder_decision_at(&stale, t0), None);
    }
}
