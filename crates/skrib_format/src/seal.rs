// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Is this folder whole? The seal of a project in the folder shape.
//!
//! A sync service delivers a folder project one file at a time. Between the
//! first file of another computer's save and its last, the folder on this
//! computer mixes two saves, and nothing in the files says so: each is a good
//! file. Opened for writing then, the next save here would write that mixture
//! back as the project, and prune what the lists do not name yet.
//!
//! So a save into a folder project writes `seal.ron` at its root twice: as
//! [`SealState::Saving`] after its check has passed and before its first file,
//! and as [`SealState::Complete`], with the content of the folder as the save
//! leaves it ([`crate::folder_state::Listing`]), after its last deletion. At
//! open, the listing of the folder is compared with the seal, both ways, before
//! any content is trusted ([`judge`]).
//!
//! The seal only ever refuses an open for writing. No save trusts it: a save
//! compares the folder with what its own session read or wrote. It has one
//! writer per computer, so a sync service can keep the wrong one, and then the
//! folder does not match it and opens for reading until it does.
//!
//! An earlier build knows nothing of the seal: it carries the file along
//! unchanged while changing the files beside it. Such a save stamps the
//! manifest with its own, lower, format version, so a seal beside a manifest
//! below [`SEALED_FROM`] is void. Void is not trusted either: the folder then
//! falls under the rule for a folder with no seal.
//!
//! The seal is a modelled path: never carried, never copied into a backup or a
//! single-file project.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::folder_state::{Entry, Listing};

/// The seal's file name, at the root of a folder project.
pub const SEAL_NAME: &str = "seal.ron";
/// The version of the seal's own layout.
pub const SEAL_VERSION: u32 = 1;
/// The project format from which a save writes a seal: a seal beside a
/// manifest stamped lower was left behind by a save that did not know it.
pub const SEALED_FROM: u32 = 19;
/// A seal larger than this is not one of ours.
const MAX_LEN: u64 = 64 * 1024 * 1024;

/// Where a save is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SealState {
    /// A save has started and has not finished: the folder may mix two saves.
    Saving,
    /// The folder is as `files` says.
    Complete,
}

/// `seal.ron`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seal {
    pub version: u32,
    pub state: SealState,
    /// The installation that wrote it (see `presence`), and its computer's
    /// name: a disk cloned onto another machine keeps the first.
    pub device: String,
    #[serde(default)]
    pub host: String,
    /// What the writer calls that computer.
    #[serde(default)]
    pub label: String,
    /// When, RFC 3339, UTC.
    pub at: String,
    /// The content of the folder when the save finished. While `Saving`, the
    /// content before it started.
    pub files: BTreeMap<String, Entry>,
    #[serde(default)]
    pub stored: BTreeSet<String>,
    /// Stored-file folders (`resources/<uid>`) whose row the writer removed in
    /// the session that wrote this. Their bytes stay, so that Undo can bring
    /// the row back with its file; the first save of a later session removes
    /// them. Nothing is removed at open: on a synced folder that could delete
    /// an attachment that is only arriving.
    #[serde(default)]
    pub removed: Vec<String>,
    /// Files no list of the project names, which the writer chose to keep: no
    /// save removes them, in this session or a later one. Without it a kept
    /// file is in `files` like any other, and the next session's first save
    /// would prune it as one no list names.
    #[serde(default)]
    pub kept: BTreeSet<String>,
    /// Whether the save this seal opened writes every row under the number the folder
    /// already gives it (see `row_numbers`), so that the numbers of a folder found
    /// `Saving` can be believed. Builds up to 3.7.1 wrote the store's numbers of the
    /// day, and leave this out: the folder a save of theirs left half written is read
    /// by its places instead (see `binder_lists`).
    #[serde(default)]
    pub keeps_numbers: bool,
    /// While `Saving` over a folder whose manifest says an older format: the files in
    /// `files` that are written as this build writes them already, by an earlier save cut
    /// short before the manifest. What an older format means otherwise, and has to be
    /// turned once, is not turned again in these.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub ahead: BTreeSet<String>,
    /// While a save sets right a folder an earlier build left half written: how the
    /// numbers in the files it has not come to yet are to be read (see `two_numberings`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<crate::two_numberings::Translation>,
}

/// Who is asking: this installation's id and its computer's name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Own {
    pub device: String,
    pub host: String,
    pub label: String,
}

impl Seal {
    /// A seal for `listing`, written by `own` now.
    ///
    /// `kept` is what the writer chose to keep though no list names it; only
    /// the names `listing` still holds are written.
    pub fn new(
        state: SealState,
        own: &Own,
        listing: &Listing,
        removed: Vec<String>,
        kept: &BTreeSet<String>,
    ) -> Seal {
        Seal {
            version: SEAL_VERSION,
            state,
            device: own.device.clone(),
            host: own.host.clone(),
            label: own.label.clone(),
            at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            files: listing.files.clone(),
            stored: listing.stored.clone(),
            removed,
            kept: kept
                .iter()
                .filter(|rel| listing.files.contains_key(*rel))
                .cloned()
                .collect(),
            keeps_numbers: true,
            ahead: BTreeSet::new(),
            translation: None,
        }
    }

    /// What the seal says the folder holds.
    pub fn listing(&self) -> Listing {
        Listing {
            files: self.files.clone(),
            stored: self.stored.clone(),
        }
    }

    /// Whether `own` wrote it. An installation that could not mint an id has
    /// an empty one, and takes a seal with none for its own: the writer is then
    /// asked, which is the safe answer of the two.
    pub fn is_by(&self, own: &Own) -> bool {
        self.device == own.device && self.host == own.host
    }
}

/// The seal of the project folder `root`. `None` for none, one reached through
/// a link, one too large, or one that does not read: each is a folder without
/// a seal.
pub fn read(root: &Path) -> Option<Seal> {
    let path = root.join(SEAL_NAME);
    let md = std::fs::symlink_metadata(&path).ok()?;
    if !md.is_file() || md.len() > MAX_LEN || crate::disk_state::is_dataless(&md) {
        return None;
    }
    let text = std::fs::read_to_string(&path).ok()?;
    let seal: Seal = ron::from_str(&text).ok()?;
    (seal.version == SEAL_VERSION).then_some(seal)
}

/// Write `seal` into the project folder `root`, by a temporary file and a
/// rename, never through a link.
pub fn write(root: &Path, seal: &Seal) -> anyhow::Result<()> {
    use anyhow::Context;
    let path = root.join(SEAL_NAME);
    if std::fs::symlink_metadata(&path).is_ok_and(|md| md.file_type().is_symlink()) {
        std::fs::remove_file(&path)
            .with_context(|| format!("removing the link {}", path.display()))?;
    }
    let text = ron::ser::to_string_pretty(seal, crate::folder_io::ron_layout())
        .context("writing the seal")?;
    crate::folder_io::step()?;
    let mut tmp = crate::writer::temp_file_in(root)
        .with_context(|| format!("temp file in {}", root.display()))?;
    if let Err(e) = tmp.write_all(text.as_bytes()) {
        crate::writer::discard(tmp);
        return Err(e).with_context(|| format!("writing {}", path.display()));
    }
    crate::writer::persist_durably(tmp, &path)
}

/// `seal` if it is to be believed beside a manifest stamped `format_version`:
/// one beside an older manifest was left by a save that did not know it.
pub fn believed(seal: Option<&Seal>, format_version: u32) -> Option<&Seal> {
    seal.filter(|_| format_version >= SEALED_FROM)
}

/// Remove the seal of `root`, if any.
pub fn remove(root: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(root.join(SEAL_NAME)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// How many names a reason carries: enough to recognise, not a report.
pub const NAMES_SHOWN: usize = 5;

/// Why a folder is not opened for writing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reason {
    /// Files whose data is still in the cloud.
    NotDownloaded { count: usize },
    /// A save by another computer has started and its end has not arrived.
    SavingElsewhere { label: String },
    /// The folder is not as its seal says.
    DiffersFromSeal {
        differ: usize,
        total: usize,
        names: Vec<String>,
    },
    /// Files here belong to no part of the project, and the writer has not
    /// said to keep them: a save would remove them.
    Unnamed { count: usize, names: Vec<String> },
    /// The last save by this computer did not finish. The writer decides:
    /// this is what a crash during a save always left, now said.
    InterruptedHere,
    /// The folder was left half written by an earlier build, and these are attached by
    /// numbers that had to be guessed ([`crate::doubtful_links`]). [`judge`] never gives
    /// it: it looks at files, not into them.
    Doubtful { links: Vec<crate::Links> },
    /// Files bearing a sync service's mark: the project was changed on two
    /// computers at once.
    SyncMarks { count: usize, names: Vec<String> },
}

/// Whether a folder may be opened for writing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Health {
    /// Yes.
    Whole,
    /// No, and why. Never empty.
    Reading(Vec<Reason>),
}

fn first(names: impl IntoIterator<Item = impl Into<String>>) -> Vec<String> {
    names
        .into_iter()
        .take(NAMES_SHOWN)
        .map(Into::into)
        .collect()
}

/// Judge the folder whose content is `listing`.
///
/// `seal` is the one beside it and `format_version` the manifest's stamp;
/// `orphans` the files a save of the project as read would remove, the files no
/// list names (`folder_io::plan_removals`), and `kept` those among them the
/// writer already agreed to keep.
pub fn judge(
    listing: &Listing,
    seal: Option<&Seal>,
    format_version: u32,
    own: &Own,
    orphans: &[String],
    kept: &BTreeSet<String>,
) -> Health {
    let mut reasons = Vec::new();
    let cloud = listing.not_downloaded();
    if !cloud.is_empty() {
        reasons.push(Reason::NotDownloaded { count: cloud.len() });
    }
    let marked = listing.sync_marked();
    let marks = || Reason::SyncMarks {
        count: marked.len(),
        names: first(marked.iter().copied()),
    };

    let unnamed = |seal_kept: Option<&BTreeSet<String>>| {
        let apart: Vec<&String> = orphans
            .iter()
            .filter(|o| !kept.contains(*o) && !seal_kept.is_some_and(|k| k.contains(*o)))
            .collect();
        (!apart.is_empty()).then(|| Reason::Unnamed {
            count: apart.len(),
            names: first(apart.into_iter().cloned()),
        })
    };

    match believed(seal, format_version) {
        Some(seal) if seal.state == SealState::Saving => {
            // Whoever started it, a file bearing a sync service's mark is
            // said too: a save of ours that stopped does not make the folder
            // one computer's.
            if seal.is_by(own) {
                reasons.push(Reason::InterruptedHere);
            } else {
                reasons.push(Reason::SavingElsewhere {
                    label: if seal.label.is_empty() {
                        seal.host.clone()
                    } else {
                        seal.label.clone()
                    },
                });
            }
            if !marked.is_empty() {
                reasons.push(marks());
            }
        }
        Some(seal) => {
            let diff = seal.listing().diff(listing);
            if !diff.is_empty() {
                reasons.push(Reason::DiffersFromSeal {
                    differ: diff.count(),
                    total: listing.len().max(seal.files.len() + seal.stored.len()),
                    names: first(diff.paths()),
                });
                if !marked.is_empty() {
                    reasons.push(marks());
                }
            } else {
                // As sealed, and still a save would remove what no list names
                // unless the seal says the writer kept it.
                reasons.extend(unnamed(Some(&seal.kept)));
            }
        }
        None => {
            reasons.extend(unnamed(None));
            if !marked.is_empty() {
                reasons.push(marks());
            }
        }
    }
    if reasons.is_empty() {
        Health::Whole
    } else {
        Health::Reading(reasons)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder_state::entry_of_bytes;

    fn listing(files: &[(&str, &[u8])]) -> Listing {
        Listing {
            files: files
                .iter()
                .map(|(rel, bytes)| (rel.to_string(), entry_of_bytes(rel, bytes)))
                .collect(),
            stored: BTreeSet::new(),
        }
    }

    fn own() -> Own {
        Own {
            device: "0a1b2c3d".into(),
            host: "bureau".into(),
            label: "Bureau".into(),
        }
    }

    fn other() -> Own {
        Own {
            device: "9f8e7d6c".into(),
            host: "portable".into(),
            label: "Portable".into(),
        }
    }

    fn none() -> BTreeSet<String> {
        BTreeSet::new()
    }

    #[test]
    fn a_seal_is_read_back_as_written() {
        let dir = tempfile::tempdir().unwrap();
        let l = listing(&[("project.skrib", b"m"), ("tags.ron", b"[]")]);
        let seal = Seal::new(
            SealState::Complete,
            &own(),
            &l,
            vec!["resources/x".into()],
            &none(),
        );
        write(dir.path(), &seal).unwrap();
        assert_eq!(read(dir.path()), Some(seal.clone()));
        assert_eq!(seal.listing(), l);
        remove(dir.path()).unwrap();
        assert_eq!(read(dir.path()), None);
        remove(dir.path()).unwrap();
    }

    #[test]
    fn what_does_not_read_is_no_seal() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(SEAL_NAME), b"not a seal").unwrap();
        assert_eq!(read(dir.path()), None);
        let mut seal = Seal::new(
            SealState::Complete,
            &own(),
            &Listing::default(),
            vec![],
            &none(),
        );
        seal.version = SEAL_VERSION + 1;
        write(dir.path(), &seal).unwrap();
        assert_eq!(read(dir.path()), None, "a layout this build does not know");
    }

    #[test]
    fn a_folder_matching_its_seal_is_whole() {
        let l = listing(&[("project.skrib", b"m"), ("tags.ron", b"[]")]);
        let seal = Seal::new(SealState::Complete, &other(), &l, vec![], &none());
        assert_eq!(
            judge(&l, Some(&seal), SEALED_FROM, &own(), &[], &none()),
            Health::Whole
        );
    }

    #[test]
    fn a_folder_that_differs_from_its_seal_is_for_reading() {
        let sealed = listing(&[("project.skrib", b"m"), ("a.djot", b"old")]);
        let seal = Seal::new(SealState::Complete, &other(), &sealed, vec![], &none());
        let disk = listing(&[
            ("project.skrib", b"m"),
            ("a.djot", b"new"),
            ("b.djot", b"added"),
        ]);
        assert_eq!(
            judge(&disk, Some(&seal), SEALED_FROM, &own(), &[], &none()),
            Health::Reading(vec![Reason::DiffersFromSeal {
                differ: 2,
                total: 3,
                names: vec!["a.djot".into(), "b.djot".into()],
            }])
        );
    }

    #[test]
    fn a_save_in_progress_elsewhere_is_for_reading_and_one_here_is_asked() {
        let l = listing(&[("project.skrib", b"m")]);
        let theirs = Seal::new(SealState::Saving, &other(), &l, vec![], &none());
        assert_eq!(
            judge(&l, Some(&theirs), SEALED_FROM, &own(), &[], &none()),
            Health::Reading(vec![Reason::SavingElsewhere {
                label: "Portable".into()
            }])
        );
        let ours = Seal::new(SealState::Saving, &own(), &l, vec![], &none());
        assert_eq!(
            judge(&l, Some(&ours), SEALED_FROM, &own(), &[], &none()),
            Health::Reading(vec![Reason::InterruptedHere])
        );
        // A save of ours that stopped does not hide what a sync service left.
        let marked = "a (conflicted copy 2026-12-07 140200).djot";
        let mixed = listing(&[("project.skrib", b"m"), (marked, b"theirs")]);
        assert_eq!(
            judge(&mixed, Some(&ours), SEALED_FROM, &own(), &[], &none()),
            Health::Reading(vec![
                Reason::InterruptedHere,
                Reason::SyncMarks {
                    count: 1,
                    names: vec![marked.into()],
                },
            ])
        );
        // A cloned disk: the same id on another computer is another computer.
        let mut clone = ours.clone();
        clone.host = "portable".into();
        assert!(matches!(
            judge(&l, Some(&clone), SEALED_FROM, &own(), &[], &none()),
            Health::Reading(_)
        ));
    }

    #[test]
    fn a_seal_beside_an_older_manifest_is_void_and_the_folder_judged_alone() {
        // An earlier build saved here: it changed files and carried the seal.
        let sealed = listing(&[("project.skrib", b"m"), ("a.djot", b"old")]);
        let seal = Seal::new(SealState::Complete, &other(), &sealed, vec![], &none());
        let disk = listing(&[("project.skrib", b"m18"), ("a.djot", b"new")]);
        assert_eq!(
            judge(&disk, Some(&seal), SEALED_FROM - 1, &own(), &[], &none()),
            Health::Whole
        );
        // Void is not trusted: a file no list names still stops it.
        let orphans = vec!["binders/00-book/text/9-late.djot".to_string()];
        assert_eq!(
            judge(
                &disk,
                Some(&seal),
                SEALED_FROM - 1,
                &own(),
                &orphans,
                &none()
            ),
            Health::Reading(vec![Reason::Unnamed {
                count: 1,
                names: orphans.clone(),
            }])
        );
    }

    #[test]
    fn a_folder_with_no_seal_opens_unless_files_belong_to_nothing() {
        let l = listing(&[("project.skrib", b"m")]);
        assert_eq!(judge(&l, None, 18, &own(), &[], &none()), Health::Whole);
        let orphans = vec!["a.djot".to_string(), "b.djot".to_string()];
        assert!(matches!(
            judge(&l, None, 18, &own(), &orphans, &none()),
            Health::Reading(_)
        ));
        // The writer said to keep them.
        let kept: BTreeSet<String> = orphans.iter().cloned().collect();
        assert_eq!(judge(&l, None, 18, &own(), &orphans, &kept), Health::Whole);
    }

    #[test]
    fn what_the_writer_kept_is_in_the_seal_and_anything_else_no_list_names_is_asked_about() {
        let late = "binders/00-book/text/9-late.djot".to_string();
        let l = listing(&[("project.skrib", b"m"), (late.as_str(), b"theirs")]);
        let orphans = vec![late.clone()];
        let kept: BTreeSet<String> = [late.clone(), "gone.djot".to_string()].into();
        let seal = Seal::new(SealState::Complete, &own(), &l, vec![], &kept);
        // Only what the folder still holds is written.
        assert_eq!(seal.kept, BTreeSet::from([late.clone()]));
        // A later session, with no decision of its own: the seal's word holds.
        assert_eq!(
            judge(&l, Some(&seal), SEALED_FROM, &own(), &orphans, &none()),
            Health::Whole
        );
        // The same folder sealed by a save that kept nothing: a save would
        // remove the file, so the writer is asked.
        let bare = Seal::new(SealState::Complete, &own(), &l, vec![], &none());
        assert_eq!(
            judge(&l, Some(&bare), SEALED_FROM, &own(), &orphans, &none()),
            Health::Reading(vec![Reason::Unnamed {
                count: 1,
                names: orphans.clone(),
            }])
        );
        // A seal written before the list existed reads with none kept.
        let old: Seal = ron::from_str(
            r#"(version:1,state:Complete,device:"d",at:"2026-12-07T00:00:00Z",files:{})"#,
        )
        .unwrap();
        assert!(old.kept.is_empty());
    }

    #[test]
    fn a_sync_service_s_copies_stop_a_folder_with_no_matching_seal() {
        let marked = "binders/00-book/text/1-one (conflicted copy 2026-12-07 140200).djot";
        let l = listing(&[("project.skrib", b"m"), (marked, b"theirs")]);
        assert_eq!(
            judge(&l, None, 18, &own(), &[], &none()),
            Health::Reading(vec![Reason::SyncMarks {
                count: 1,
                names: vec![marked.into()],
            }])
        );
    }

    #[test]
    fn files_still_in_the_cloud_stop_everything() {
        let mut l = listing(&[("project.skrib", b"m"), ("a.djot", b"a")]);
        l.files.get_mut("a.djot").unwrap().digest = crate::folder_state::NOT_DOWNLOADED.into();
        let Health::Reading(reasons) = judge(&l, None, 18, &own(), &[], &none()) else {
            panic!("for reading");
        };
        assert_eq!(reasons[0], Reason::NotDownloaded { count: 1 });
    }

    #[test]
    fn this_build_seals() {
        // Both are constants: read through a function so the comparison is
        // made when the test runs, and a bump of one without the other fails.
        let stamped = std::hint::black_box(crate::FORMAT_VERSION);
        assert!(
            stamped >= SEALED_FROM,
            "a seal this build writes would be void beside its own manifest"
        );
    }
}
