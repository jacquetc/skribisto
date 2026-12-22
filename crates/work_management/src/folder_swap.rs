// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A project kept as a folder, replaced as a whole.
//!
//! A save writes into a project folder file by file. Bringing in a copy, or
//! the merge of two, replaces everything at once, and a folder half replaced
//! is a project nobody wrote. So the new project is written whole as a folder
//! beside the one in place, read back, and only then put there by two
//! renames: the folder in place moves aside, the new one takes its name.
//! Both are in the same parent folder, so neither rename copies a byte.
//!
//! # What the folder holds besides the project
//!
//! A project folder can hold what no list of the project names: a `.git`
//! folder, a sync service's own files, a hidden note, an editor's backup, a
//! link, an empty folder. All of it is the writer's, and all of it is carried
//! into the new folder before the renames, then compared with the folder in
//! place (see [`Unlisted`]). What a stored file's folder (`resources/<uid>/`)
//! holds is the project's own, written from the project; it is compared too,
//! so that a file edited there in place between the read and the renames
//! stops the replacement rather than going aside unseen. Every such file is
//! read whole to compare it, so a large `.git` costs its size in reading (a
//! 200 MB one added about a second and a half to a merge, measured by
//! `measure_bringing_together_a_folder_with_a_large_git_folder` in
//! `copy_management`'s tests), and a change made in it while the merge runs
//! (a commit made meanwhile) stops the merge with nothing replaced: it is
//! brought in again once that is done. The folder and its
//! files keep their permissions, and on Unix their owner where this process
//! may set it.
//!
//! # What an interruption leaves
//!
//! A note written beside the project before the first rename, and removed
//! after the last step, says a swap is under way, of which folder, from which
//! state to which, and where the folder that was in place is to be kept.
//! [`recover`] reads it, and is called before a project is opened, compared,
//! replaced or merged:
//!
//! | found beside the note                       | then                          |
//! |---------------------------------------------|-------------------------------|
//! | the project, no folder moved aside          | the swap never began, or is done: what is left of it is removed |
//! | no project, the old one aside, the new one reads as the note says | the swap is finished |
//! | no project, the old one aside, no new one that reads so | the old one is put back |
//! | the project, which reads, and the old one aside | the old one is kept where versions are kept |
//! | the project, which does not read, and the old one aside | the old one is put back, the one that does not read kept beside it |
//! | the project, the old one aside and the new one | the swap is finished only when what is at the name reads as the project from before and the new one as the note says, that copy being kept beside the project; otherwise nothing is done ([`Recovered::InDoubt`]) |
//! | neither the project nor the old one         | nothing is done ([`Recovered::InDoubt`]) |
//!
//! With no note at all, the project absent and the old one aside (a note
//! removed by hand or by a sync service), the old one is put back when it
//! reads, and a new one is kept beside the project: neither is deleted.
//!
//! The note is believed only about the folder it names, and the place it
//! names for the old folder only on the computer that wrote it: a note that
//! came with the folder from another computer names a place on that one, and
//! the old folder is then kept beside the project. Whatever the note says,
//! nothing is put at the project's name unless the folder moved aside is
//! there too, and nothing is deleted that is not this swap's own copy.
//!
//! Nothing here deletes the folder that was in place. It is moved where
//! versions are set aside when that is on the same file system. Otherwise it
//! is first kept beside the project, by a rename, and only then copied where
//! versions are set aside; it goes from beside the project only once that copy
//! holds every file, folder and link it held, byte for byte.
//!
//! # One swap at a time
//!
//! A swap, and a recovery, hold a lock other processes see: a file beside the
//! project, locked by the operating system, which releases it when the
//! process holding it ends however it ends. A second window or a second
//! process waits for it, so it never finds the folders half moved. On a file
//! system that does not lock files, a folder is not replaced. Two spellings of
//! one folder on a file system that does not tell case apart name one lock
//! file, and so wait for each other too.
//!
//! The lock file is never removed. A swap holds the file it opened; should
//! something else remove or replace the file at that name meanwhile (a sync
//! service tidying the folder above the project), another program could lock
//! the new one as its own. So before each of its two renames a swap checks
//! that the file at the name is still the one it holds: before the first, it
//! stops with nothing replaced; before the second, it stops with its note in
//! place and leaves the rest to [`recover`], which takes a lock of its own.
//! Recovery checks the same before it moves anything.
//!
//! A file system whose locks do not keep out other computers or programs
//! (some network shares lock only for the computer that asks) is not
//! protected by this. What then limits the damage is the rest: the note
//! written before anything moves, the look at the folder in place under this
//! process's own lock just before the first rename, and a recovery that
//! deletes nothing but the new folder it can prove is its own, and finishes
//! nothing it cannot read as the note says.
//!
//! # The seal
//!
//! The new folder is written as a save writes one (`write_folder_checked`),
//! so it carries the seal of a finished save by this computer. Files the
//! writer chose to keep though no list of the project names them are copied
//! into it first and stay kept. A project folder that is not whole (files
//! still in the cloud, a save from elsewhere half arrived, files nobody
//! named) is not replaced: [`whole`] says why.
//!
//! # Windows
//!
//! A folder cannot be renamed there while a file in it is open in a program
//! that did not allow it. Each rename is tried a few times over about two
//! seconds, as an indexer or a scanner lets go; then the first one is a
//! refusal that replaced nothing. A folder's own entry cannot be flushed to
//! disk there the way it is on Unix: the renames are as durable as the file
//! system's journal makes them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use skrib_format::folder_state::Listing;
use skrib_format::{WorkBundle, seal};

use crate::disk_baseline::{self, Expect, FolderKnown, Refusal, Refused, folder_root};

/// How the names a swap uses beside the project start. Hidden, and spelt as
/// the temporary files of a save are, which sync services leave alone.
const PREFIX: &str = ".~skrib-swap-";
const MARKER_VERSION: u32 = 2;
/// A new folder with no note beside it, this old, belongs to no swap still
/// running.
const LEFTOVER_AGE: Duration = Duration::from_secs(15 * 60);
/// How long a swap or a recovery waits for another one of the same project.
const LOCK_WAIT: Duration = Duration::from_secs(60);

/// The note beside a project while its folder is swapped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Marker {
    version: u32,
    /// The name of the project folder the swap is of, as the swap was asked.
    name: String,
    /// The state the new folder was read back as.
    fp: String,
    /// The state the folder in place held when the swap began.
    was: String,
    /// Where the folder that was in place is to be kept, on the computer that
    /// wrote the note.
    aside_dir: String,
    /// The computer that wrote the note (`seal::Own::device`).
    by: String,
    /// RFC 3339, UTC.
    at: String,
}

/// The names of one project's swap.
struct Names {
    root: PathBuf,
    /// The project folder's own name.
    name: String,
    parent: PathBuf,
    new: PathBuf,
    old: PathBuf,
    marker: PathBuf,
    lock: PathBuf,
}

fn names(target: &Path) -> Result<Names> {
    let root = folder_root(target);
    let (Some(parent), Some(name)) = (root.parent(), root.file_name().and_then(|n| n.to_str()))
    else {
        bail!(
            "the folder '{}' has no folder above it to write a new one in",
            root.display()
        );
    };
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    Ok(Names {
        new: parent.join(format!("{PREFIX}{name}.new")),
        old: parent.join(format!("{PREFIX}{name}.old")),
        marker: parent.join(format!("{PREFIX}{name}.json")),
        lock: parent.join(format!("{PREFIX}{name}.lock")),
        name: name.to_string(),
        parent: parent.to_path_buf(),
        root,
    })
}

/// A point a swap can stop at, for tests.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The new folder is written and read back; nothing else has happened.
    NewWritten,
    /// The note is written; the project is still in place.
    Noted,
    /// The project has moved aside; nothing is at its place.
    OldAside,
    /// The new folder is in place; the old one is still beside it.
    NewInPlace,
    /// The old folder is where versions are kept; the note is still there.
    OldKept,
}

/// What a test returns at a [`Step`] to stop the swap there as a power cut
/// would: nothing is tidied.
#[doc(hidden)]
#[derive(Debug)]
pub struct Interrupted;

impl std::fmt::Display for Interrupted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("interrupted")
    }
}

impl std::error::Error for Interrupted {}

/// Another swap or recovery of the same project held its lock for longer than
/// a swap waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Busy {
    pub project: PathBuf,
}

impl std::fmt::Display for Busy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "another replacement of the project folder '{}' is under way",
            self.project.display()
        )
    }
}

impl std::error::Error for Busy {}

/// A swap of this project was interrupted, and what it left could not be put
/// right without guessing (see [`Recovered::InDoubt`]): nothing was done, and
/// no new swap is begun over it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InDoubt {
    /// The note the interrupted swap left.
    pub note: PathBuf,
}

impl std::fmt::Display for InDoubt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "an earlier replacement of this project folder was interrupted and could not be put right; nothing was done (its note is '{}')",
            self.note.display()
        )
    }
}

impl std::error::Error for InDoubt {}

/// The new folder could not be put at the project's name and the folder that
/// was there could not be put back: the project is not as it was. The note
/// stays, and the next [`recover`] finishes the swap (the new folder reads as
/// the note says) or puts the old one back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unfinished {
    /// Where the folder that was in place is now.
    pub old: PathBuf,
}

impl std::fmt::Display for Unfinished {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the replacement stopped half way: the folder that was in place is at '{}', and the next look at the project finishes or undoes it",
            self.old.display()
        )
    }
}

impl std::error::Error for Unfinished {}

// ── What no list of the project names ───────────────────────────────────────

/// What a path in a folder is, as far as carrying and comparing it go.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    Dir,
    File {
        len: u64,
        digest: String,
    },
    Link(PathBuf),
    /// A pipe, a socket, a device: nothing that can be carried.
    Other,
}

fn node_of(path: &Path, md: &std::fs::Metadata) -> std::io::Result<Node> {
    let kind = md.file_type();
    Ok(if kind.is_symlink() {
        Node::Link(std::fs::read_link(path)?)
    } else if kind.is_dir() {
        Node::Dir
    } else if kind.is_file() {
        let (digest, len) = skrib_format::disk_state::digest_reader(std::fs::File::open(path)?)?;
        Node::File { len, digest }
    } else {
        Node::Other
    })
}

/// What `path` is now, links not followed; `None` when nothing is there.
fn node_at(path: &Path) -> std::io::Result<Option<Node>> {
    match std::fs::symlink_metadata(path) {
        Ok(md) => node_of(path, &md).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Everything in a project folder that no listing of it names
/// (`skrib_format::folder_state`): what a replacement carries over, and what
/// it compares before it replaces anything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unlisted {
    /// What is carried into the new folder: hidden entries and all they hold,
    /// litter, an editor's backups, links, and the folders that are empty. By
    /// path under the project folder, `/`-separated.
    carried: BTreeMap<String, Node>,
    /// What the stored files' folders (`resources/<uid>/`) hold. Written into
    /// the new folder from the project, never carried; compared all the same.
    stored: BTreeMap<String, Node>,
}

impl Unlisted {
    /// The paths carried over, in the order they are made.
    pub fn carried(&self) -> impl Iterator<Item = &str> {
        self.carried.keys().map(String::as_str)
    }
}

/// A temporary file or a set-aside list of a save of ours: the format's own,
/// never the writer's, and never carried.
fn is_own_leftover(name: &str) -> bool {
    name.starts_with(".~skrib-") || name.starts_with(".set-aside-")
}

/// Read what the project folder `root` holds that no listing of it names.
pub fn unlisted(root: &Path) -> std::io::Result<Unlisted> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Within {
        /// A folder a listing walks.
        Listed,
        /// Inside a hidden folder, or another one no listing enters.
        Unlisted,
        /// Inside a stored file's folder.
        Stored,
    }
    let mut out = Unlisted::default();
    let mut pending = vec![(root.to_path_buf(), String::new(), Within::Listed)];
    while let Some((dir, prefix, within)) = pending.pop() {
        let entries: Vec<std::fs::DirEntry> =
            std::fs::read_dir(&dir)?.collect::<std::io::Result<_>>()?;
        if entries.is_empty() && within == Within::Listed && !prefix.is_empty() {
            out.carried.insert(prefix.clone(), Node::Dir);
        }
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let at_root = prefix.is_empty();
            let rel = if at_root {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            // Not followed: a link is what it is.
            let md = std::fs::symlink_metadata(entry.path())?;
            let here = match within {
                Within::Listed => {
                    if (at_root && name == seal::SEAL_NAME) || is_own_leftover(&name) {
                        continue;
                    }
                    if md.file_type().is_symlink()
                        || skrib_format::folder_state::is_left_out(&name, at_root)
                    {
                        Within::Unlisted
                    } else if md.is_dir() && prefix == skrib_format::slug::RESOURCES_DIR {
                        // The stored file's folder itself is in the listing.
                        pending.push((entry.path(), rel, Within::Stored));
                        continue;
                    } else {
                        if md.is_dir() {
                            pending.push((entry.path(), rel, Within::Listed));
                        }
                        continue;
                    }
                }
                other => other,
            };
            let node = node_of(&entry.path(), &md)?;
            let is_dir = node == Node::Dir;
            match here {
                Within::Stored => out.stored.insert(rel.clone(), node),
                _ => out.carried.insert(rel.clone(), node),
            };
            if is_dir {
                pending.push((entry.path(), rel, here));
            }
        }
    }
    Ok(out)
}

/// Write `from`'s bytes to `to`, a new file, flush them to disk, and give it
/// `from`'s permissions.
fn copy_synced(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut source = std::fs::File::open(from)?;
    let mut dest = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    std::io::copy(&mut source, &mut dest)?;
    skrib_format::sync_file(&dest)?;
    drop(dest);
    std::fs::set_permissions(to, std::fs::metadata(from)?.permissions())
}

/// Make at `to` a link to `target`, as the link at `from` is.
fn make_link(target: &Path, to: &Path, from: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let _ = from;
        std::os::unix::fs::symlink(target, to)
    }
    #[cfg(windows)]
    {
        if std::fs::metadata(from).is_ok_and(|md| md.is_dir()) {
            std::os::windows::fs::symlink_dir(target, to)
        } else {
            std::os::windows::fs::symlink_file(target, to)
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, to, from);
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "links cannot be made here",
        ))
    }
}

/// Flush a folder's own entries (the names in it) to disk, where the system
/// allows it (see the module docs on Windows).
fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(handle) = std::fs::File::open(dir) {
        let _ = handle.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

fn sync_parent(path: &Path) {
    if let Some(parent) = path.parent() {
        sync_dir(parent);
    }
}

/// Carry into the new folder `to` what `unlisted`, read from the project
/// folder `from`, says no list names, and check that each is there as it was.
///
/// An entry whose folder the new project does not have (a hidden file in the
/// folder of an item the merge removed) is not carried: it stays in the folder
/// that was in place, which is kept whole.
fn carry_unlisted(from: &Path, to: &Path, unlisted: &Unlisted) -> Result<()> {
    use skrib_format::folder_state::path_of;
    let mut carried = Vec::new();
    for (rel, node) in &unlisted.carried {
        let (source, dest) = (path_of(from, rel), path_of(to, rel));
        let parent_there = dest
            .parent()
            .and_then(|p| std::fs::symlink_metadata(p).ok())
            .is_some_and(|md| md.is_dir());
        if !parent_there {
            continue;
        }
        match std::fs::symlink_metadata(&dest) {
            Ok(md) if *node == Node::Dir && md.is_dir() => {
                carried.push(rel);
                continue;
            }
            // Already written with the project, as it is (a file the format
            // carries without modelling it).
            Ok(_) if node_at(&dest)?.as_ref() == Some(node) => {
                carried.push(rel);
                continue;
            }
            Ok(_) => bail!(
                "'{rel}', which the project folder holds and no list of the project names, has the name of something the new project holds"
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("looking at {}", dest.display())),
        }
        let made = match node {
            Node::Dir => std::fs::create_dir(&dest),
            Node::File { .. } => copy_synced(&source, &dest),
            Node::Link(target) => make_link(target, &dest, &source),
            Node::Other => bail!(
                "'{rel}' in the project folder is neither a file, a folder nor a link, and cannot be carried into the new one"
            ),
        };
        made.with_context(|| format!("carrying '{rel}' into the new project"))?;
        carried.push(rel);
    }
    for rel in carried {
        let now = node_at(&path_of(to, rel))?;
        if now.as_ref() != unlisted.carried.get(rel) {
            // The source changed since it was read, or the copy is not whole.
            if node_at(&path_of(from, rel))?.as_ref() != unlisted.carried.get(rel) {
                return Err(anyhow::Error::new(Refused::bare(Refusal::ChangedOnDisk)));
            }
            bail!("'{rel}' was not carried into the new project as it is");
        }
    }
    Ok(())
}

/// Give every folder and file of the new folder `to` the permissions of the
/// one of the same name in `from`, and on Unix its owner and group where this
/// process may. The deepest first, the folder itself last: a folder made
/// read-only does not stop the one inside it from being set.
fn keep_modes(from: &Path, to: &Path) {
    let mut paths: Vec<String> = Vec::new();
    let mut pending = vec![(to.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            let Ok(md) = std::fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if md.file_type().is_symlink() {
                continue;
            }
            if md.is_dir() {
                pending.push((entry.path(), rel.clone()));
            }
            paths.push(rel);
        }
    }
    paths.sort_by(|a, b| b.cmp(a));
    paths.push(String::new());
    for rel in paths {
        let (old, new) = if rel.is_empty() {
            (from.to_path_buf(), to.to_path_buf())
        } else {
            (
                skrib_format::folder_state::path_of(from, &rel),
                skrib_format::folder_state::path_of(to, &rel),
            )
        };
        let (Ok(was), Ok(now)) = (
            std::fs::symlink_metadata(&old),
            std::fs::symlink_metadata(&new),
        ) else {
            continue;
        };
        if was.file_type().is_symlink() || was.is_dir() != now.is_dir() {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if (was.uid(), was.gid()) != (now.uid(), now.gid()) {
                // Only a process allowed to may give a file away.
                let _ = std::os::unix::fs::chown(&new, Some(was.uid()), Some(was.gid()));
            }
        }
        if was.permissions() != now.permissions()
            && let Err(e) = std::fs::set_permissions(&new, was.permissions())
        {
            eprintln!(
                "skrib: the permissions of '{}' could not be kept: {e}",
                new.display()
            );
        }
    }
}

/// Everything under `root`, links not followed, each with what it is.
fn tree(root: &Path) -> std::io::Result<BTreeMap<String, Node>> {
    let mut out = BTreeMap::new();
    let mut pending = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = pending.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            let md = std::fs::symlink_metadata(entry.path())?;
            let node = node_of(&entry.path(), &md)?;
            if node == Node::Dir {
                pending.push((entry.path(), rel.clone()));
            }
            out.insert(rel, node);
        }
    }
    Ok(out)
}

/// Copy the folder `from` into `to`, an empty folder: every folder, file and
/// link, files flushed to disk, permissions kept.
fn copy_whole(from: &Path, to: &Path) -> std::io::Result<()> {
    if other_file_system(to) == Some(OtherFileSystem::CopyFails) {
        return Err(std::io::Error::other("the copy was made to fail"));
    }
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (source, dest) = (entry.path(), to.join(entry.file_name()));
        let md = std::fs::symlink_metadata(&source)?;
        let kind = md.file_type();
        if kind.is_symlink() {
            make_link(&std::fs::read_link(&source)?, &dest, &source)?;
        } else if kind.is_dir() {
            std::fs::create_dir(&dest)?;
            copy_whole(&source, &dest)?;
            std::fs::set_permissions(&dest, md.permissions())?;
        } else if kind.is_file() {
            copy_synced(&source, &dest)?;
        } else {
            return Err(std::io::Error::other(format!(
                "'{}' is neither a file, a folder nor a link",
                source.display()
            )));
        }
    }
    sync_dir(to);
    Ok(())
}

/// Keep a whole copy of the project folder `from` in `dir`: every folder,
/// file and link it holds, what no list of the project names included, under
/// a name of its own ("<name> (set aside <moment>)"), with its note naming
/// `origin` as the project it is a version of. The copy is made under a hidden
/// name (`disk_baseline::partial_of`) and compared with the folder, file by
/// file; one that does not hold it all is removed (it is this call's own) and
/// the error says so. Only a whole copy is given its note and then its name
/// (`disk_baseline::finish_set_aside`), so a stop never leaves a partial copy,
/// or one with no note, under that name. The folder copied is not touched.
pub fn keep_copy(from: &Path, dir: &Path, origin: &Path) -> Result<PathBuf> {
    let root = disk_baseline::folder_root(from);
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "project".to_string());
    let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S");
    let (dest, partial, _hold) =
        disk_baseline::claim_set_aside(dir, &format!("{name} (set aside {stamp})"), None, true)
            .with_context(|| format!("no free name in {}", dir.display()))?;
    let copied = copy_whole(&root, &partial)
        .with_context(|| format!("copying {} into {}", root.display(), partial.display()))
        .and_then(|()| {
            let (a, b) = (tree(&root)?, tree(&partial)?);
            anyhow::ensure!(
                a == b,
                "the copy of {} does not hold everything the folder holds",
                root.display()
            );
            Ok(())
        })
        .and_then(|()| {
            keep_modes(&root, &partial);
            disk_baseline::finish_set_aside(&partial, &dest, origin)
        });
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(e);
    }
    Ok(dest)
}

// ── A second file system, for tests ─────────────────────────────────────────

/// How a test has the place versions are kept in behave as if it were on
/// another file system than the project.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtherFileSystem {
    /// The rename into it fails as across file systems; a copy works.
    Copies,
    /// The rename fails so, and so does the copy.
    CopyFails,
}

fn simulated() -> &'static Mutex<BTreeMap<PathBuf, OtherFileSystem>> {
    static ON: std::sync::OnceLock<Mutex<BTreeMap<PathBuf, OtherFileSystem>>> =
        std::sync::OnceLock::new();
    ON.get_or_init(Default::default)
}

/// Whether `path` lies in a place a test made another file system.
fn other_file_system(path: &Path) -> Option<OtherFileSystem> {
    simulated()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(dir, _)| path.starts_with(dir))
        .map(|(_, how)| *how)
}

/// While the returned guard lives, the folder `dir` behaves for every swap as
/// if it were on another file system than the projects (see
/// [`OtherFileSystem`]). For tests: a second file system is not always there
/// to try it on.
#[doc(hidden)]
pub fn as_if_on_another_file_system(dir: &Path, how: OtherFileSystem) -> SimulatedFileSystem {
    simulated()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(dir.to_path_buf(), how);
    SimulatedFileSystem(dir.to_path_buf())
}

/// See [`as_if_on_another_file_system`].
#[doc(hidden)]
#[must_use]
pub struct SimulatedFileSystem(PathBuf);

impl Drop for SimulatedFileSystem {
    fn drop(&mut self) {
        simulated()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.0);
    }
}

// ── The lock other processes see ────────────────────────────────────────────

/// The lock of one project's swaps, held until dropped.
#[derive(Debug)]
struct SwapLock {
    file: std::fs::File,
    path: PathBuf,
}

/// Whether `file`, open, is the file at `path` now.
///
/// By what the file system numbers the file with, not by its dates: Windows gives
/// a file made again under a name just freed the creation date of the one that had
/// it. Those dates are looked at only where the numbers cannot be had there: a drive
/// that gives none, a file that cannot be opened again.
fn same_file(file: &std::fs::File, path: &Path) -> bool {
    let Ok(named) = std::fs::symlink_metadata(path) else {
        return false;
    };
    // A link put at the name is not the file, wherever it leads, and a pipe is
    // not opened: that would wait for its other end.
    if !named.is_file() {
        return false;
    }
    let held = file.try_clone().and_then(same_file::Handle::from_file);
    match (held, same_file::Handle::from_path(path)) {
        (Ok(held), Ok(there)) => held == there,
        _ => same_dates(file, &named),
    }
}

#[cfg(windows)]
fn same_dates(file: &std::fs::File, named: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    file.metadata()
        .is_ok_and(|held| held.creation_time() == named.creation_time())
}

#[cfg(not(windows))]
fn same_dates(_: &std::fs::File, _: &std::fs::Metadata) -> bool {
    false
}

impl SwapLock {
    /// Whether the file held is still the one at the lock's name. The lock
    /// file is never removed by a swap; one that something else removed or
    /// put back in its place (a sync service tidying the folder above the
    /// project) is a lock another program can take as its own, so a swap that
    /// finds it so does not move a folder on the strength of it.
    fn still_held(&self) -> bool {
        same_file(&self.file, &self.path)
    }
}

/// What a swap returns when its lock file was taken away or replaced before
/// it moved the project: nothing was replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockLost {
    pub project: PathBuf,
}

impl std::fmt::Display for LockLost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the lock beside the project folder '{}' was removed or replaced by something else while it was held; nothing was replaced",
            self.project.display()
        )
    }
}

impl std::error::Error for LockLost {}

/// Take the lock of the swaps of the project `names` is of, waiting up to
/// `wait` for whoever holds it.
fn take_lock(names: &Names, wait: Duration) -> Result<SwapLock> {
    let deadline = std::time::Instant::now() + wait;
    let busy = || {
        anyhow::Error::new(Busy {
            project: names.root.clone(),
        })
    };
    loop {
        let file = match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&names.lock)
        {
            Ok(file) => file,
            // A lock file being removed or replaced by something else (on
            // Windows a file being deleted cannot be opened for a moment).
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                if std::time::Instant::now() >= deadline {
                    return Err(busy());
                }
                std::thread::sleep(Duration::from_millis(25));
                continue;
            }
            Err(e) => {
                return Err(e).with_context(|| format!("creating {}", names.lock.display()));
            }
        };
        match file.try_lock() {
            Ok(()) => {
                if same_file(&file, &names.lock) {
                    return Ok(SwapLock {
                        file,
                        path: names.lock.clone(),
                    });
                }
                // The one taken was removed or replaced meanwhile: take anew. Within
                // the wait too, for a name that never leads to the file taken (a
                // link at it).
                if std::time::Instant::now() >= deadline {
                    return Err(busy());
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                if std::time::Instant::now() >= deadline {
                    return Err(busy());
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(std::fs::TryLockError::Error(e)) => {
                return Err(anyhow::Error::new(e).context(format!(
                    "the folder holding '{}' cannot lock a file, which replacing a project folder needs",
                    names.root.display()
                )));
            }
        }
    }
}

// ── Whether, and what, may be replaced ──────────────────────────────────────

/// The folder project a swap may replace: what it held before it was read,
/// the files in it the writer keeps though no list names them, and what else
/// it holds that no list names.
#[derive(Debug, Clone)]
pub struct Baseline {
    pub listing: Listing,
    pub kept: BTreeSet<String>,
    pub unlisted: Unlisted,
}

/// Why a project folder is not replaced as it stands: the reasons, as the
/// JSON of `skrib_format::seal::Reason`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotWhole(pub String);

impl std::fmt::Display for NotWhole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the project folder is not whole: {}", self.0)
    }
}

impl std::error::Error for NotWhole {}

/// Whether the folder project at `target` may be replaced as a whole.
///
/// `listing` is the folder as it was **before** `mine` was read from it. The
/// folder is judged as an open judges it: by its seal, both ways, and by the
/// files a save would remove. What an earlier session's writer kept is kept.
pub fn whole(target: &Path, mine: &WorkBundle, listing: Listing) -> Result<Baseline> {
    let root = folder_root(target);
    let format_version = skrib_format::peek_manifest(&target.to_string_lossy())
        .map(|m| m.format_version)
        .unwrap_or(0);
    let orphans = skrib_format::plan_removals(&root, mine)
        .with_context(|| format!("inspecting the folder '{}'", root.display()))?;
    let sealed = seal::read(&root);
    let kept: BTreeSet<String> = seal::believed(sealed.as_ref(), format_version)
        .map(|s| {
            s.kept
                .iter()
                .filter(|rel| listing.files.contains_key(*rel))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    match seal::judge(
        &listing,
        sealed.as_ref(),
        format_version,
        &disk_baseline::identity(),
        &orphans,
        &kept,
    ) {
        seal::Health::Whole => {
            let unlisted = unlisted(&root)
                .with_context(|| format!("looking at the folder '{}'", root.display()))?;
            Ok(Baseline {
                listing,
                kept,
                unlisted,
            })
        }
        seal::Health::Reading(reasons) => Err(anyhow::Error::new(NotWhole(
            serde_json::to_string(&reasons).unwrap_or_else(|_| "[]".to_string()),
        ))),
    }
}

/// Whether `path` lies in the folder `root` (or is it), links resolved. A path
/// that does not exist yet is resolved from the nearest folder above it that
/// does: a place that would be made inside the folder lies inside it.
fn lies_within(path: &Path, root: &Path) -> bool {
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    let Ok(path) = std::path::absolute(path) else {
        return false;
    };
    // Resolved a part at a time: through what exists (links included), then
    // the rest as written, `..` stepping back up.
    let mut full = PathBuf::new();
    let mut resolving = true;
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                full.pop();
                resolving = full.exists();
            }
            std::path::Component::CurDir => {}
            other => {
                full.push(other.as_os_str());
                if resolving {
                    match full.canonicalize() {
                        Ok(found) => full = found,
                        Err(_) => resolving = false,
                    }
                }
            }
        }
    }
    full.starts_with(&root)
}

/// Why a folder cannot be swapped where it is, whatever it holds.
fn impossible(names: &Names, aside_dir: &Path) -> Option<String> {
    let md = match std::fs::symlink_metadata(&names.root) {
        Ok(md) => md,
        Err(e) => return Some(format!("it cannot be looked at ({e})")),
    };
    if md.file_type().is_symlink() {
        return Some(
            "it is a link to a folder elsewhere, and a new folder written beside the link would not be beside the project"
                .to_string(),
        );
    }
    if !md.is_dir() {
        return Some("it is not a folder".to_string());
    }
    if lies_within(aside_dir, &names.root) {
        return Some(
            "the folder versions are set aside in lies inside it, and would move with it"
                .to_string(),
        );
    }
    None
}

/// Why the project folder at `target` cannot be replaced as a whole with the
/// folder it holds kept in `aside_dir`, whatever it holds; `None` when it can.
/// Asked before anything is written for a replacement, so that nothing is made
/// inside a folder that will not be replaced.
pub fn cannot_swap(target: &Path, aside_dir: &Path) -> Option<String> {
    match names(target) {
        Ok(names) => impossible(&names, aside_dir),
        Err(e) => Some(format!("{e:#}")),
    }
}

fn write_marker(names: &Names, marker: &Marker) -> Result<()> {
    use std::io::Write;
    let text = serde_json::to_string_pretty(marker).context("writing the note of the swap")?;
    let tmp = names.marker.with_extension("json.tmp");
    let written = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(text.as_bytes())?;
        skrib_format::sync_file(&file)?;
        std::fs::rename(&tmp, &names.marker)
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("writing {}", names.marker.display()));
    }
    sync_parent(&names.marker);
    Ok(())
}

fn read_marker(names: &Names) -> Option<Marker> {
    let text = std::fs::read_to_string(&names.marker).ok()?;
    let marker: Marker = serde_json::from_str(&text).ok()?;
    (marker.version == MARKER_VERSION).then_some(marker)
}

fn remove_new(names: &Names) {
    if names.new.exists() {
        skrib_format::folder_state::forget_own_writes(&names.new);
        let _ = std::fs::remove_dir_all(&names.new);
    }
}

/// Rename `from` to `to`. On Windows a folder holding a file another program
/// has open cannot be renamed until it lets go: tried again for about two
/// seconds there.
///
/// A folder is not put in the place of a file at `to`. Elsewhere the system refuses
/// it; Windows would replace the file, so it is looked at just before each try there
/// (a file that comes between the look and the rename is still replaced).
pub fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = if cfg!(windows) { 8u32 } else { 1 };
    loop {
        #[cfg(windows)]
        if std::fs::symlink_metadata(to).is_ok_and(|there| !there.is_dir())
            && std::fs::symlink_metadata(from).is_ok_and(|moved| moved.is_dir())
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "a file is in the way",
            ));
        }
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if tries > 1 && e.kind() == std::io::ErrorKind::PermissionDenied => {
                tries -= 1;
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(e) => return Err(e),
        }
    }
}

/// Take a free name `base`, `base 1`, … in `dir` as an empty folder: no other
/// keep, in this process or another, can take it after, nor while it is taken.
///
/// One mechanism with every other keep (`disk_baseline::claim_set_aside`): a
/// name is taken only through its hidden name, held exclusively, and turned
/// into the name itself by one rename, only while nothing is there. Taking the
/// name directly let a keep that held the hidden name find it taken, and a
/// keep writing under the hidden name take one already given out.
fn claim(dir: &Path, base: &str) -> Option<PathBuf> {
    let (kept, partial, _hold) = disk_baseline::claim_set_aside(dir, base, None, true).ok()?;
    if std::fs::symlink_metadata(&kept).is_ok() || std::fs::rename(&partial, &kept).is_err() {
        let _ = std::fs::remove_dir(&partial);
        return None;
    }
    Some(kept)
}

/// Move the folder `from` to `claimed`, an empty folder taken by [`claim`].
/// Unix renames a folder over an empty one; where that fails, the empty one
/// goes first (only while empty) and the rename is tried again.
fn move_into(from: &Path, claimed: &Path) -> std::io::Result<()> {
    match rename(from, claimed) {
        Ok(()) => Ok(()),
        Err(first) => {
            if std::fs::remove_dir(claimed).is_err() {
                return Err(first);
            }
            rename(from, claimed).inspect_err(|_| {
                // Taken again, so the name stays this swap's to give back.
                let _ = std::fs::create_dir(claimed);
            })
        }
    }
}

/// Where the folder that was in place is to be kept.
enum Place {
    /// Where versions are set aside.
    Aside(PathBuf),
    /// Beside the project.
    Beside,
}

/// Put the folder that was in place, now at `names.old`, where versions are
/// kept, and say where it is.
///
/// Moved there by a rename when that is on the project's file system.
/// Otherwise it is first kept beside the project by a rename, under a name
/// that says what it is, then copied where versions are kept; only a copy that
/// holds every file, folder and link it holds, as they are, lets it go from
/// beside the project. When nothing can be done it stays where it is.
fn keep_old(names: &Names, place: &Place) -> PathBuf {
    let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S");
    let base = format!("{} (set aside {stamp})", names.name);
    let noted = |kept: PathBuf| {
        let _ = disk_baseline::write_origin(&kept, &names.root);
        sync_parent(&kept);
        kept
    };
    let aside = match place {
        Place::Aside(dir) if std::fs::create_dir_all(dir).is_ok() => Some(dir.as_path()),
        _ => None,
    };
    if let Some(dir) = aside
        && other_file_system(dir).is_none()
        && let Some(dest) = claim(dir, &base)
    {
        if move_into(&names.old, &dest).is_ok() {
            return noted(dest);
        }
        let _ = std::fs::remove_dir(&dest);
    }
    let Some(beside) = claim(&names.parent, &base) else {
        return names.old.clone();
    };
    if move_into(&names.old, &beside).is_err() {
        let _ = std::fs::remove_dir(&beside);
        return names.old.clone();
    }
    sync_parent(&beside);
    // Copied under a hidden name, and given its note and its name only once
    // whole (`disk_baseline::finish_set_aside`): a stop leaves no partial copy
    // under the name of a version kept.
    if let Some(dir) = aside
        && let Ok((dest, partial, _hold)) = disk_baseline::claim_set_aside(dir, &base, None, true)
    {
        let whole = copy_whole(&beside, &partial).is_ok()
            && matches!((tree(&beside), tree(&partial)), (Ok(a), Ok(b)) if a == b)
            && disk_baseline::finish_set_aside(&partial, &dest, &names.root).is_ok();
        if whole {
            let _ = std::fs::remove_dir_all(&beside);
            sync_parent(&beside);
            return dest;
        }
        // This swap's own copy, in the name it took: never anybody's folder.
        let _ = std::fs::remove_dir_all(&partial);
    }
    beside
}

// ── The swap ────────────────────────────────────────────────────────────────

/// What replacing a project folder asks for.
pub struct Swap<'a> {
    /// The project: its folder, or the manifest in it.
    pub target: &'a Path,
    /// What is to be in place afterwards.
    pub bundle: &'a WorkBundle,
    /// The state `bundle` holds: what the new folder must read back as.
    pub state: &'a str,
    /// The state the folder in place holds, as it was read.
    pub was: &'a str,
    /// The folder as it was when the project was read ([`whole`]).
    pub baseline: &'a Baseline,
    /// Where the folder that was in place is kept.
    pub aside_dir: &'a Path,
}

/// The folder that was in place, kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Swapped {
    pub kept_old: PathBuf,
}

/// Replace the project folder at `swap.target` by `swap.bundle`.
///
/// 1. The new project is written as a folder beside the one in place, sealed
///    as a save seals it, with what no list names carried over and the
///    permissions of the folder in place, and read back: it must hold
///    `swap.state` and be a folder an open would take for whole.
/// 2. Under the path's lock, the folder in place is compared with
///    `swap.baseline`, both ways, what no list names included. Anything else
///    there: nothing is replaced (`disk_baseline::Refused`).
/// 3. The note is written, the folder in place moves aside, the new one takes
///    its name.
/// 4. The folder that was in place goes to `swap.aside_dir`, and the note is
///    removed.
///
/// All of it under the lock other processes see (module docs). An error
/// leaves the project as it was, except [`Unfinished`], which says where it
/// is. A power cut leaves what [`recover`] finishes or undoes.
pub fn swap(swap: &Swap<'_>) -> Result<Swapped> {
    swap_through(swap, &mut |_| Ok(()))
}

/// [`swap`], telling `at` each [`Step`] as it is reached.
#[doc(hidden)]
pub fn swap_through(swap: &Swap<'_>, at: &mut dyn FnMut(Step) -> Result<()>) -> Result<Swapped> {
    let names = names(swap.target)?;
    if let Some(why) = impossible(&names, swap.aside_dir) {
        bail!(
            "the project folder '{}' cannot be replaced as a whole: {why}",
            names.root.display()
        );
    }
    let swapping = take_lock(&names, LOCK_WAIT)?;
    if let Recovered::InDoubt { note } = recover_locked(&names, &swapping)? {
        return Err(anyhow::Error::new(InDoubt { note }));
    }
    // A power cut is told from an error: it tidies nothing.
    let stopped = |e: &anyhow::Error| e.downcast_ref::<Interrupted>().is_some();

    // 1. Whatever is at the new folder's name is no swap's: `recover` has
    // just dealt with any that was.
    remove_new(&names);
    let written = (|| -> Result<()> {
        std::fs::create_dir_all(&names.new)
            .with_context(|| format!("creating {}", names.new.display()))?;
        for rel in &swap.baseline.kept {
            let (from, to) = (
                skrib_format::folder_state::path_of(&names.root, rel),
                skrib_format::folder_state::path_of(&names.new, rel),
            );
            if let Some(dir) = to.parent() {
                std::fs::create_dir_all(dir)?;
            }
            copy_synced(&from, &to).with_context(|| format!("carrying {} over", from.display()))?;
        }
        let mut terms = skrib_format::FolderTerms {
            known: Listing::scan(&names.new)?,
            unnamed: swap.baseline.kept.clone(),
            own: disk_baseline::identity(),
            ..Default::default()
        };
        let mut bundle = swap.bundle.clone();
        bundle.manifest.shape = skrib_format::ShapeTag::Folder;
        skrib_format::write_folder_checked(&names.new, &bundle, &mut terms)?;
        skrib_format::folder_state::forget_own_writes(&names.new);
        carry_unlisted(&names.root, &names.new, &swap.baseline.unlisted)?;
        keep_modes(&names.root, &names.new);
        sync_dir(&names.new);
        // Read as the next open will read it.
        let new = names.new.to_string_lossy().into_owned();
        let back = skrib_format::read_bundle(&new).map_err(|e| anyhow!("{e}"))?;
        anyhow::ensure!(
            skrib_format::lineage::state_fingerprint(&back) == swap.state,
            "the folder written does not read back as the project it was written from"
        );
        let listing = Listing::scan(&names.new)?;
        let kept: BTreeSet<String> = swap
            .baseline
            .kept
            .iter()
            .filter(|rel| listing.files.contains_key(*rel))
            .cloned()
            .collect();
        let orphans = skrib_format::plan_removals(&names.new, &back)?;
        let health = seal::judge(
            &listing,
            seal::read(&names.new).as_ref(),
            back.manifest.format_version,
            &disk_baseline::identity(),
            &orphans,
            &kept,
        );
        anyhow::ensure!(
            health == seal::Health::Whole,
            "the folder written is not one an open would take for whole ({health:?})"
        );
        Ok(())
    })();
    if let Err(e) = written {
        remove_new(&names);
        if e.downcast_ref::<Refused>().is_some() {
            return Err(e);
        }
        return Err(e.context(format!(
            "writing the new project beside '{}'",
            names.root.display()
        )));
    }
    if let Err(e) = at(Step::NewWritten) {
        if !stopped(&e) {
            remove_new(&names);
        }
        return Err(e);
    }

    // 2. and 3., with nothing else of this process writing at the path.
    let lock = disk_baseline::lock(&names.root);
    let writing = disk_baseline::guard(&lock);
    let expect = Expect::Folder(Arc::new(FolderKnown {
        listing: swap.baseline.listing.clone(),
        unnamed: swap.baseline.kept.clone(),
        ..Default::default()
    }));
    if let Err(refused) = disk_baseline::check_against(&expect, &names.root, "") {
        remove_new(&names);
        return Err(anyhow::Error::new(refused));
    }
    if !matches!(unlisted(&names.root), Ok(now) if now == swap.baseline.unlisted) {
        remove_new(&names);
        return Err(anyhow::Error::new(Refused::bare(Refusal::ChangedOnDisk)));
    }
    let undo_note = |names: &Names| {
        let _ = std::fs::remove_file(&names.marker);
        remove_new(names);
    };
    if let Err(e) = write_marker(
        &names,
        &Marker {
            version: MARKER_VERSION,
            name: names.name.clone(),
            fp: swap.state.to_string(),
            was: swap.was.to_string(),
            aside_dir: swap.aside_dir.to_string_lossy().into_owned(),
            by: disk_baseline::identity().device,
            at: chrono::Utc::now().to_rfc3339(),
        },
    ) {
        undo_note(&names);
        return Err(e);
    }
    if let Err(e) = at(Step::Noted) {
        if !stopped(&e) {
            undo_note(&names);
        }
        return Err(e);
    }
    // The lock file must still be the one held, or another program may be
    // swapping too: nothing has moved yet, so nothing is.
    if !swapping.still_held() {
        undo_note(&names);
        return Err(anyhow::Error::new(LockLost {
            project: names.root.clone(),
        }));
    }
    if let Err(e) = rename(&names.root, &names.old) {
        undo_note(&names);
        return Err(anyhow::Error::new(e).context(format!(
            "the project folder '{}' could not be moved aside (a file in it may be open in another program, or the folder above it may not be written in); nothing was replaced",
            names.root.display()
        )));
    }
    let put_back = |names: &Names| -> bool {
        let back = rename(&names.old, &names.root).is_ok();
        if back {
            undo_note(names);
            sync_parent(&names.root);
        }
        back
    };
    if let Err(e) = at(Step::OldAside) {
        if !stopped(&e) {
            put_back(&names);
        }
        return Err(e);
    }
    // The project is aside: with the lock no longer this swap's alone, the
    // note stays and the next look at the project, under a lock of its own,
    // finishes or undoes the swap.
    if !swapping.still_held() {
        return Err(anyhow::Error::new(Unfinished {
            old: names.old.clone(),
        })
        .context(format!(
            "the lock beside '{}' was removed or replaced by something else while the project was being replaced",
            names.root.display()
        )));
    }
    if let Err(e) = rename(&names.new, &names.root) {
        let e = anyhow::Error::new(e);
        return Err(if put_back(&names) {
            e.context(format!(
                "the new project could not be put at '{}'; the folder that was there is back",
                names.root.display()
            ))
        } else {
            // The note stays: the next look at the project puts it right, once what
            // is in the way has gone.
            anyhow::Error::new(Unfinished {
                old: names.old.clone(),
            })
            .context(format!(
                "the new project could not be put at '{}' ({e:#})",
                names.root.display()
            ))
        });
    }
    sync_parent(&names.root);
    drop(writing);
    // From here the new project is in place: nothing below undoes that.
    if let Err(e) = at(Step::NewInPlace)
        && stopped(&e)
    {
        return Err(e);
    }

    // 4.
    let kept_old = keep_old(&names, &Place::Aside(swap.aside_dir.to_path_buf()));
    if let Err(e) = at(Step::OldKept)
        && stopped(&e)
    {
        return Err(e);
    }
    let _ = std::fs::remove_file(&names.marker);
    sync_parent(&names.marker);
    Ok(Swapped { kept_old })
}

// ── After an interruption ───────────────────────────────────────────────────

/// What [`recover`] found and did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recovered {
    /// No swap was under way.
    Nothing,
    /// A swap that had not put the new project in place for good was undone:
    /// the project is the one it was.
    RolledBack,
    /// A swap that had moved the project aside was finished: the project is
    /// the new one, and the one that was there is kept at `kept_old` (`None`
    /// when it had already been put there).
    Finished { kept_old: Option<PathBuf> },
    /// A note says a swap was under way, and what is beside it does not let
    /// it be finished or undone without guessing: the project's folder is not
    /// there, or neither it nor the one moved aside reads. Nothing was done;
    /// the note, and anything the swap left, stay as they are.
    InDoubt { note: PathBuf },
}

/// Finish or undo a swap of the project folder at `target` that was
/// interrupted. See the table at the top of this module. Called before a
/// project is opened, compared, replaced or merged; with no note beside the
/// project it looks at one name and does nothing. Waits for a swap of the
/// same project that is running, in this process or another.
pub fn recover(target: &Path) -> Result<Recovered> {
    let Ok(names) = names(target) else {
        return Ok(Recovered::Nothing);
    };
    let there = |path: &Path| std::fs::symlink_metadata(path).is_ok();
    if !there(&names.marker) && !there(&names.root) && there(&names.old) {
        // The project moved aside by a swap whose note has gone: whatever
        // the age of anything here, it goes back.
        let lock = take_lock(&names, LOCK_WAIT)?;
        return put_back_without_note(&names, &lock);
    }
    if std::fs::symlink_metadata(&names.marker).is_err() {
        // A new folder with no note is a swap that stopped before it began.
        // Old enough, and with nobody holding the lock, no swap is writing it.
        let stale = std::fs::metadata(&names.new)
            .and_then(|md| md.modified())
            .ok()
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age >= LEFTOVER_AGE);
        if stale
            && let Ok(_lock) = take_lock(&names, Duration::ZERO)
            && std::fs::symlink_metadata(&names.marker).is_err()
        {
            remove_new(&names);
        }
        return Ok(Recovered::Nothing);
    }
    let lock = take_lock(&names, LOCK_WAIT)?;
    recover_locked(&names, &lock)
}

/// Keep the folder at `from`, left by a swap that did not finish, beside the
/// project under a name that says so. `None` when it cannot be moved.
fn keep_unfinished(names: &Names, from: &Path) -> Option<PathBuf> {
    let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S");
    let claimed = claim(
        &names.parent,
        &format!("{} (not finished {stamp})", names.name),
    )?;
    if move_into(from, &claimed).is_err() {
        let _ = std::fs::remove_dir(&claimed);
        return None;
    }
    sync_parent(&claimed);
    Some(claimed)
}

/// The project was moved aside by a swap whose note has gone, and nothing is
/// at its name: it goes back when it reads, and the new folder, if any, is
/// kept beside it. Nothing is deleted.
fn put_back_without_note(names: &Names, held: &SwapLock) -> Result<Recovered> {
    let lock = disk_baseline::lock(&names.root);
    let _writing = disk_baseline::guard(&lock);
    let there = |path: &Path| std::fs::symlink_metadata(path).is_ok();
    if there(&names.marker) {
        return recover_locked_now(names, held);
    }
    let in_doubt = Ok(Recovered::InDoubt {
        note: names.old.clone(),
    });
    if !held.still_held()
        || there(&names.root)
        || !there(&names.old)
        || skrib_format::read_bundle(&names.old.to_string_lossy()).is_err()
    {
        return in_doubt;
    }
    if there(&names.new) && keep_unfinished(names, &names.new).is_none() {
        return in_doubt;
    }
    rename(&names.old, &names.root).with_context(|| {
        format!(
            "putting the project back at '{}' from '{}'",
            names.root.display(),
            names.old.display()
        )
    })?;
    sync_parent(&names.root);
    Ok(Recovered::RolledBack)
}

/// [`recover`], the lock held.
fn recover_locked(names: &Names, held: &SwapLock) -> Result<Recovered> {
    let lock = disk_baseline::lock(&names.root);
    let _writing = disk_baseline::guard(&lock);
    recover_locked_now(names, held)
}

/// [`recover_locked`], this process's own lock of the path held too.
fn recover_locked_now(names: &Names, held: &SwapLock) -> Result<Recovered> {
    if std::fs::symlink_metadata(&names.marker).is_err() {
        return Ok(Recovered::Nothing);
    }
    let in_doubt = || {
        Ok(Recovered::InDoubt {
            note: names.marker.clone(),
        })
    };
    // A lock file another program could take as its own: nothing is moved.
    if !held.still_held() {
        return in_doubt();
    }
    let marker = read_marker(names);
    // The note is about this folder, or about nothing here.
    let bound = marker
        .as_ref()
        .filter(|m| m.name.to_lowercase() == names.name.to_lowercase());
    // A place named by another computer is a place on that one.
    let place = match bound {
        Some(m) if !m.aside_dir.is_empty() && m.by == disk_baseline::identity().device => {
            Place::Aside(PathBuf::from(&m.aside_dir))
        }
        _ => Place::Beside,
    };
    let forget = |names: &Names| {
        let _ = std::fs::remove_file(&names.marker);
        sync_parent(&names.marker);
    };
    let reads_as = |path: &Path| -> Option<String> {
        skrib_format::read_bundle(&path.to_string_lossy())
            .ok()
            .map(|b| skrib_format::lineage::state_fingerprint(&b))
    };
    let there = |path: &Path| std::fs::symlink_metadata(path).is_ok();
    let (in_place, old, new) = (there(&names.root), there(&names.old), there(&names.new));
    match (in_place, old) {
        // The project never moved, or the swap was done to its last step.
        (true, false) => {
            if new {
                // The new folder never took the place: it is this swap's own,
                // and nothing else.
                remove_new(names);
                forget(names);
                return Ok(Recovered::RolledBack);
            }
            match reads_as(&names.root) {
                Some(fp) => {
                    forget(names);
                    Ok(if bound.is_some_and(|m| m.fp == fp) {
                        Recovered::Finished { kept_old: None }
                    } else {
                        Recovered::Nothing
                    })
                }
                // The folder in place does not read, and the one that was
                // there before it has gone where versions are kept.
                None => in_doubt(),
            }
        }
        // The project is in place and the old one beside it.
        (true, true) => {
            if new {
                // Something else put a folder at the name between the two
                // renames (a sync service bringing back what it saw go). The
                // new folder may be the only copy of the answers a merge was
                // given: it is never deleted here. When what is at the name is
                // the project as it was before the swap, and the new folder is
                // what the swap wrote, the swap is finished and that copy kept
                // beside the project; anything else is left as it is.
                let finishes = bound.is_some_and(|m| {
                    reads_as(&names.root).as_ref() == Some(&m.was)
                        && reads_as(&names.new).as_ref() == Some(&m.fp)
                });
                if !finishes {
                    return in_doubt();
                }
                let Some(_duplicate) = keep_unfinished(names, &names.root) else {
                    return in_doubt();
                };
                rename(&names.new, &names.root).with_context(|| {
                    format!(
                        "putting the new project at '{}' from '{}'",
                        names.root.display(),
                        names.new.display()
                    )
                })?;
                sync_parent(&names.root);
                let kept_old = keep_old(names, &place);
                forget(names);
                return Ok(Recovered::Finished {
                    kept_old: Some(kept_old),
                });
            }
            if reads_as(&names.root).is_some() {
                let kept_old = keep_old(names, &place);
                forget(names);
                return Ok(Recovered::Finished {
                    kept_old: Some(kept_old),
                });
            }
            // The folder in place does not read: the new one, torn by a power
            // cut before its files reached the disk. The one that was there
            // goes back, and the torn one is kept beside it.
            if reads_as(&names.old).is_none() {
                return in_doubt();
            }
            let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S");
            let Some(torn) = claim(
                &names.parent,
                &format!("{} (not finished {stamp})", names.name),
            ) else {
                return in_doubt();
            };
            if move_into(&names.root, &torn).is_err() {
                let _ = std::fs::remove_dir(&torn);
                return in_doubt();
            }
            rename(&names.old, &names.root).with_context(|| {
                format!(
                    "putting the project back at '{}' from '{}'",
                    names.root.display(),
                    names.old.display()
                )
            })?;
            sync_parent(&names.root);
            forget(names);
            Ok(Recovered::RolledBack)
        }
        // Between the two renames.
        (false, true) => {
            let reads = new && bound.is_some_and(|m| reads_as(&names.new).as_ref() == Some(&m.fp));
            if reads && rename(&names.new, &names.root).is_ok() {
                sync_parent(&names.root);
                let kept_old = keep_old(names, &place);
                forget(names);
                return Ok(Recovered::Finished {
                    kept_old: Some(kept_old),
                });
            }
            rename(&names.old, &names.root).with_context(|| {
                format!(
                    "putting the project back at '{}' from '{}'",
                    names.root.display(),
                    names.old.display()
                )
            })?;
            sync_parent(&names.root);
            remove_new(names);
            forget(names);
            Ok(Recovered::RolledBack)
        }
        // Neither the project nor the one moved aside: the folder was moved
        // or removed by someone else, and no swap of ours leaves this. What
        // the note names is not put at the project's name.
        (false, false) => in_doubt(),
    }
}

/// [`recover`] where nothing can be done about a failure but say it: before a
/// project is opened or read.
pub fn recover_quietly(target: &Path) {
    match recover(target) {
        Err(e) => eprintln!(
            "skrib: the replacement of '{}' that was interrupted could not be put right: {e:#}",
            target.display()
        ),
        Ok(Recovered::InDoubt { note }) => eprintln!(
            "skrib: the replacement of '{}' that was interrupted was left as it is: see '{}'",
            target.display(),
            note.display()
        ),
        Ok(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names_in(dir: &Path) -> Names {
        std::fs::create_dir_all(dir.join("Novel")).unwrap();
        names(&dir.join("Novel")).unwrap()
    }

    #[test]
    fn the_lock_is_held_against_another_holder_and_freed_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let names = names_in(dir.path());
        let held = take_lock(&names, Duration::ZERO).unwrap();
        // Another handle on the same file stands for another process.
        let again = take_lock(&names, Duration::from_millis(100)).unwrap_err();
        assert!(again.downcast_ref::<Busy>().is_some(), "{again:#}");
        drop(held);
        // The file stays: removing it while held is what would let a second
        // program lock a file of its own under the same name.
        assert!(names.lock.exists());
        let taken = take_lock(&names, Duration::ZERO).unwrap();
        drop(taken);
    }

    /// A lock file removed and made again while held is no longer the lock
    /// held: another program can take that one, so the holder must not act
    /// on its own.
    /// Recovery under a lock whose file something else removed and made
    /// again moves nothing: another program may hold the new file as its own
    /// lock. Under a lock of its own, it puts the project back.
    #[test]
    fn a_recovery_whose_lock_file_was_replaced_moves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Novel");
        let mut first = crate::save_load_test::sample_bundle();
        first.manifest.shape = skrib_format::ShapeTag::Folder;
        let at = target.to_string_lossy().into_owned();
        skrib_format::write_bundle(&at, skrib_format::SkribShape::ExplodedFolder, &first).unwrap();
        let mine = skrib_format::read_bundle(&at).unwrap();
        let was = skrib_format::lineage::state_fingerprint(&mine);
        let baseline = whole(&target, &mine, Listing::scan(&target).unwrap()).unwrap();
        let mut other = mine.clone();
        other.manifest.work.title = "Changed elsewhere".into();
        let state = skrib_format::lineage::state_fingerprint(&other);
        let aside = dir.path().join("set-aside");
        let cut = swap_through(
            &Swap {
                target: &target,
                bundle: &other,
                state: &state,
                was: &was,
                baseline: &baseline,
                aside_dir: &aside,
            },
            &mut |step| {
                if step == Step::OldAside {
                    Err(anyhow::Error::new(Interrupted))
                } else {
                    Ok(())
                }
            },
        );
        assert!(cut.is_err());
        let names = names(&target).unwrap();
        assert!(!names.root.exists() && names.old.exists());

        let held = take_lock(&names, Duration::ZERO).unwrap();
        std::fs::remove_file(&names.lock).unwrap();
        std::fs::write(&names.lock, b"").unwrap();
        assert!(matches!(
            recover_locked_now(&names, &held).unwrap(),
            Recovered::InDoubt { .. }
        ));
        assert!(
            !names.root.exists(),
            "something was put at the project's name"
        );
        assert!(
            names.old.exists(),
            "the project moved aside was moved again"
        );
        drop(held);

        assert_ne!(recover(&target).unwrap(), Recovered::Nothing);
        assert!(names.root.exists());
        assert!(skrib_format::read_bundle(&at).is_ok());
    }

    #[test]
    fn a_lock_file_replaced_while_held_is_no_longer_held() {
        let dir = tempfile::tempdir().unwrap();
        let names = names_in(dir.path());
        let held = take_lock(&names, Duration::ZERO).unwrap();
        assert!(held.still_held());
        std::fs::remove_file(&names.lock).unwrap();
        std::fs::write(&names.lock, b"").unwrap();
        assert!(!held.still_held());
        // Another program now takes the new file as its own.
        let other = take_lock(&names, Duration::ZERO).unwrap();
        assert!(other.still_held());
    }

    /// A link at the lock's name never leads to the file taken: the wait ends.
    #[cfg(unix)]
    #[test]
    fn a_link_at_the_locks_name_ends_the_wait() {
        let dir = tempfile::tempdir().unwrap();
        let names = names_in(dir.path());
        let elsewhere = dir.path().join("elsewhere");
        std::fs::write(&elsewhere, b"").unwrap();
        std::os::unix::fs::symlink(&elsewhere, &names.lock).unwrap();
        let e = take_lock(&names, Duration::from_millis(100)).unwrap_err();
        assert!(e.downcast_ref::<Busy>().is_some(), "{e:#}");
    }

    #[test]
    fn a_waiting_holder_takes_the_lock_once_it_is_freed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Novel");
        std::fs::create_dir_all(&root).unwrap();
        let held = take_lock(&names(&root).unwrap(), Duration::ZERO).unwrap();
        let waiting = {
            let root = root.clone();
            std::thread::spawn(move || {
                take_lock(&names(&root).unwrap(), Duration::from_secs(10)).map(|_| ())
            })
        };
        std::thread::sleep(Duration::from_millis(200));
        drop(held);
        waiting.join().unwrap().unwrap();
    }

    /// A name whose hidden name another keep holds is not given out: the keep
    /// writing under it gets its name when it is done, and this one another.
    #[test]
    fn a_name_held_by_a_keep_under_way_is_not_claimed() {
        let dir = tempfile::tempdir().unwrap();
        let (held, partial, _hold) =
            disk_baseline::claim_set_aside(dir.path(), "Novel (set aside x)", None, true).unwrap();
        let other = claim(dir.path(), "Novel (set aside x)").unwrap();
        assert_ne!(other, held);
        disk_baseline::finish_set_aside(&partial, &held, Path::new("/books/Novel")).unwrap();
        assert!(held.is_dir() && other.is_dir());
    }

    #[test]
    fn two_claims_of_one_name_never_share_it() {
        let dir = tempfile::tempdir().unwrap();
        let a = claim(dir.path(), "Novel (set aside x)").unwrap();
        std::fs::write(a.join("kept"), "first").unwrap();
        let b = claim(dir.path(), "Novel (set aside x)").unwrap();
        assert_ne!(a, b);
        // Giving back a claim never touches the other one.
        let _ = std::fs::remove_dir_all(&b);
        assert_eq!(std::fs::read_to_string(a.join("kept")).unwrap(), "first");
    }

    #[test]
    fn a_place_that_does_not_exist_yet_lies_where_it_would_be_made() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Novel");
        std::fs::create_dir_all(&root).unwrap();
        assert!(lies_within(&root.join("kept").join("versions"), &root));
        assert!(lies_within(&root, &root));
        assert!(lies_within(
            &dir.path()
                .join("elsewhere")
                .join("..")
                .join("Novel")
                .join("x"),
            &root
        ));
        assert!(!lies_within(&dir.path().join("set-aside"), &root));
        assert!(!lies_within(&dir.path().join("Novel-two"), &root));
    }

    #[test]
    fn what_no_listing_names_is_read_and_the_project_s_files_are_not() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Novel");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join(".git").join("HEAD"), "ref").unwrap();
        std::fs::write(root.join("project.skrib"), "listed").unwrap();
        std::fs::write(root.join(seal::SEAL_NAME), "the seal").unwrap();
        std::fs::write(root.join(".~skrib-Ab12Cd.tmp"), "a save's").unwrap();
        std::fs::create_dir_all(root.join("binders").join("empty")).unwrap();
        let stored = root.join(skrib_format::slug::RESOURCES_DIR).join("u1");
        std::fs::create_dir_all(&stored).unwrap();
        std::fs::write(stored.join("map.pdf"), "pdf").unwrap();
        let found = unlisted(&root).unwrap();
        assert_eq!(
            found.carried().collect::<Vec<_>>(),
            vec![".git", ".git/HEAD", "binders/empty"]
        );
        assert_eq!(
            found.stored.keys().map(String::as_str).collect::<Vec<_>>(),
            vec!["resources/u1/map.pdf"]
        );
        // A stored file edited in place is a change.
        std::fs::write(stored.join("map.pdf"), "pdf, edited").unwrap();
        assert_ne!(unlisted(&root).unwrap(), found);
    }
}
