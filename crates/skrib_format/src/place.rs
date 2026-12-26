// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A project file put in place of another one as it is, byte for byte.
//!
//! [`crate::write_bundle_checked`] writes a project this build has read: what
//! reaches the disk is the build's own reading of it. A file written by a later
//! build may hold more than this one reads, and putting it somewhere must not
//! cost it that. [`place_file_as_the_project_checked`] moves the bytes and,
//! for a copy put in place of its project, the record that says so, nothing
//! else, with the same care at the target: a temporary file beside it, synced,
//! the last look, one rename.

use crate::writer::{Written, discard, persist_synced_rechecked, sync_file, temp_file_in};
use anyhow::{Context, Result};
use std::io::{Seek, SeekFrom};
use std::path::Path;
use tempfile::NamedTempFile;

/// The file at `from` is not the one that was meant: the bytes read from it do
/// not have the digest the caller gave. Nothing was written at the target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceChanged;

impl std::fmt::Display for SourceChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the file to put in place is no longer the one that was read")
    }
}

impl std::error::Error for SourceChanged {}

/// Put a copy of the single file at `from` in place of `target`: byte for byte,
/// but for its record, which says it is the project
/// ([`crate::lineage::Record::settle_as_the_project`]) when it said it was the
/// copy.
///
/// The bytes are copied into a temporary file beside `target` and must have the
/// digest `expected` (as [`crate::disk_state::probe`] gives it): a source that
/// changed since the caller looked at it is refused with [`SourceChanged`]. One rename puts it there, so no moment exists, a stop included, at
/// which the file at `target` is the copy's bytes still saying they are the copy.
///
/// **Only `lineage.ron` is written anew**: every other entry of the archive is
/// copied as it is stored, compressed bytes and all, in the same order, and the
/// archive's comment with them; a file whose record does not say it is a copy,
/// or is not one this build reads, is put in place as it is. An archive holding
/// a name more than once (`lineage.ron` or any other) is refused: which of them
/// a reader takes is not this build's to choose, copying would drop the other,
/// and nothing is placed. `check` is handed the path of the file about to be
/// put in place, to read it as the next open will; `before_replace` is asked
/// last. Either refusing leaves `target` as it was.
pub fn place_file_as_the_project_checked(
    from: &Path,
    target: &Path,
    expected: &str,
    check: &mut dyn FnMut(&Path) -> Result<()>,
    before_replace: &mut dyn FnMut() -> Result<()>,
) -> Result<Written> {
    let (raw, digest) = copied_beside(from, target, expected)?;
    let settled = match settled_record_text(raw.path()) {
        Ok(Some(text)) => match with_record(raw.path(), &text, target) {
            Ok(rebuilt) => Some(rebuilt),
            Err(e) => {
                discard(raw);
                return Err(e);
            }
        },
        Ok(None) => None,
        Err(e) => {
            discard(raw);
            return Err(e);
        }
    };
    let (tmp, digest) = match settled {
        Some(rebuilt) => {
            discard(raw);
            rebuilt
        }
        None => (raw, digest),
    };
    put_in_place(tmp, digest, target, check, before_replace)
}

/// The bytes of the file at `from`, copied into a temporary file beside
/// `target` and synced, with their digest, which must be `expected`
/// ([`SourceChanged`] otherwise).
fn copied_beside(from: &Path, target: &Path, expected: &str) -> Result<(NamedTempFile, String)> {
    let mut source =
        std::fs::File::open(from).with_context(|| format!("opening {}", from.display()))?;
    let mut tmp = temp_file_in(parent_of(target))
        .with_context(|| format!("a temporary file beside {}", target.display()))?;
    // Hashed from the temporary file itself: the digest is of the bytes that
    // are about to become the project, not of what was read on the way.
    let copied = (|| -> Result<String> {
        std::io::copy(&mut source, tmp.as_file_mut())
            .with_context(|| format!("copying {}", from.display()))?;
        tmp.as_file_mut()
            .seek(SeekFrom::Start(0))
            .context("rewinding the copy")?;
        let (digest, _) =
            crate::disk_state::digest_reader(tmp.as_file_mut()).context("reading the copy back")?;
        if digest != expected {
            return Err(anyhow::Error::new(SourceChanged));
        }
        sync_file(tmp.as_file())
            .with_context(|| format!("syncing the copy for {}", target.display()))?;
        Ok(digest)
    })();
    match copied {
        Ok(digest) => Ok((tmp, digest)),
        Err(e) => {
            discard(tmp);
            Err(e)
        }
    }
}

/// The folder a file beside `target` is made in.
fn parent_of(target: &Path) -> &Path {
    target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// `check` the file at `tmp`, ask `before_replace`, and rename it over
/// `target`. Anything refused leaves `target` as it was and `tmp` removed.
fn put_in_place(
    tmp: NamedTempFile,
    digest: String,
    target: &Path,
    check: &mut dyn FnMut(&Path) -> Result<()>,
    before_replace: &mut dyn FnMut() -> Result<()>,
) -> Result<Written> {
    if let Err(e) = check(tmp.path()).and_then(|()| before_replace()) {
        discard(tmp);
        return Err(e);
    }
    persist_synced_rechecked(tmp, target, before_replace)?;
    Ok(Written {
        digest: Some(digest),
    })
}

/// The text of the record of the single-file project at `path` once it says
/// the file is the project; `None` when it already does, or when the file has
/// no record this build reads.
fn settled_record_text(path: &Path) -> Result<Option<String>> {
    let Some(mut record) = crate::lineage::load_record(&path.to_string_lossy()) else {
        return Ok(None);
    };
    if !record.settle_as_the_project() {
        return Ok(None);
    }
    record
        .to_file_text()
        .map(Some)
        .context("writing the record")
}

/// The single-file project at `source` with `lineage.ron` holding `text`, built
/// in a temporary file beside `target` and synced, with its digest. Every other
/// entry is copied as it is stored, compressed bytes and all, in the same order.
fn with_record(source: &Path, text: &str, target: &Path) -> Result<(NamedTempFile, String)> {
    use crate::lineage::LINEAGE_FILE;
    use std::io::Write;

    let file =
        std::fs::File::open(source).with_context(|| format!("opening {}", source.display()))?;
    let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file))
        .with_context(|| format!("reading {}", source.display()))?;
    let mut tmp = temp_file_in(parent_of(target))
        .with_context(|| format!("a temporary file beside {}", target.display()))?;
    let built = (|| -> Result<String> {
        // An archive that names an entry twice (its record, or anything else)
        // is read as one entry per name, and copying it entry by entry would
        // drop the other: which of them a reader takes is not this build's to
        // choose, and nothing of the file is to be lost.
        let names = listed_names(source)
            .ok_or_else(|| anyhow::anyhow!("the listing of {} cannot be read", source.display()))?;
        let distinct: std::collections::BTreeSet<&[u8]> = names.iter().map(Vec::as_slice).collect();
        anyhow::ensure!(
            distinct.len() == names.len() && names.len() == archive.len(),
            "{} lists {} entries under {} names: a name is given twice",
            source.display(),
            names.len(),
            distinct.len()
        );
        let mut written = false;
        {
            let mut out = zip::ZipWriter::new(tmp.as_file_mut());
            out.set_raw_comment(archive.comment().to_vec().into_boxed_slice())?;
            for index in 0..archive.len() {
                let entry = archive.by_index_raw(index)?;
                if entry.name().is_ok_and(|name| name == LINEAGE_FILE) {
                    drop(entry);
                    out.start_file(
                        LINEAGE_FILE,
                        zip::write::SimpleFileOptions::default()
                            .compression_method(zip::CompressionMethod::Deflated),
                    )?;
                    out.write_all(text.as_bytes())?;
                    written = true;
                } else {
                    out.raw_copy_file(entry)?;
                }
            }
            out.finish()?;
        }
        anyhow::ensure!(written, "{} holds no {LINEAGE_FILE}", source.display());
        tmp.as_file_mut()
            .seek(SeekFrom::Start(0))
            .context("rewinding the new file")?;
        let (digest, _) = crate::disk_state::digest_reader(tmp.as_file_mut())
            .context("reading the new file back")?;
        sync_file(tmp.as_file())
            .with_context(|| format!("syncing the new file for {}", target.display()))?;
        Ok(digest)
    })();
    match built {
        Ok(digest) => Ok((tmp, digest)),
        Err(e) => {
            discard(tmp);
            Err(e)
        }
    }
}

/// The names the zip archive at `path` lists in its central directory, in their
/// order, read from its bytes: the end of central directory record is the one
/// that ends the file (its comment's length says where), a zip64 record is
/// followed when the record points to one, and every entry of the directory is
/// walked. `None` when the listing cannot be read so: a reader that sees an entry
/// per name could not say what it drops.
fn listed_names(path: &Path) -> Option<Vec<Vec<u8>>> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let read_at = |file: &mut std::fs::File, at: u64, n: u64| -> Option<Vec<u8>> {
        if at.checked_add(n)? > len {
            return None;
        }
        file.seek(SeekFrom::Start(at)).ok()?;
        let mut out = vec![0u8; usize::try_from(n).ok()?];
        file.read_exact(&mut out).ok()?;
        Some(out)
    };
    let u16_at =
        |b: &[u8], at: usize| Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?));
    let u32_at =
        |b: &[u8], at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let u64_at =
        |b: &[u8], at: usize| Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?));

    // The end of central directory: 22 bytes and a comment, ending the file.
    let tail_len = len.min(22 + 65_535);
    let tail_start = len - tail_len;
    let tail = read_at(&mut file, tail_start, tail_len)?;
    let eocd = (0..tail.len().saturating_sub(21)).rev().find(|&at| {
        tail[at..at + 4] == [0x50, 0x4b, 0x05, 0x06]
            && u16_at(&tail, at + 20)
                .is_some_and(|comment| at + 22 + comment as usize == tail.len())
    })?;
    let eocd_abs = tail_start + eocd as u64;
    let mut entries = u64::from(u16_at(&tail, eocd + 10)?);
    let mut cd_size = u64::from(u32_at(&tail, eocd + 12)?);
    let mut cd_off = u64::from(u32_at(&tail, eocd + 16)?);
    let mut cd_end = eocd_abs;
    if entries == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_off == 0xFFFF_FFFF {
        // The zip64 locator, just before the record, points to the zip64 one.
        let locator = read_at(&mut file, eocd_abs.checked_sub(20)?, 20)?;
        if locator[..4] != [0x50, 0x4b, 0x06, 0x07] {
            return None;
        }
        let at64 = u64_at(&locator, 8)?;
        let record = read_at(&mut file, at64, 56)?;
        if record[..4] != [0x50, 0x4b, 0x06, 0x06] {
            return None;
        }
        entries = u64_at(&record, 32)?;
        cd_size = u64_at(&record, 40)?;
        cd_off = u64_at(&record, 48)?;
        cd_end = at64;
    }
    if cd_off.checked_add(cd_size)? > cd_end {
        return None;
    }
    let cd = read_at(&mut file, cd_off, cd_size)?;
    let mut names = Vec::with_capacity(usize::try_from(entries.min(1 << 20)).ok()?);
    let mut at = 0usize;
    for _ in 0..entries {
        if cd.get(at..at + 4)? != [0x50, 0x4b, 0x01, 0x02] {
            return None;
        }
        let name = u16_at(&cd, at + 28)? as usize;
        let extra = u16_at(&cd, at + 30)? as usize;
        let comment = u16_at(&cd, at + 32)? as usize;
        names.push(cd.get(at + 46..at + 46 + name)?.to_vec());
        at += 46 + name + extra + comment;
    }
    Some(names)
}

/// What [`rewrite_record_checked`] put down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordWritten {
    /// A single file, with this digest.
    File(String),
    /// The record of a folder, as a listing holds it.
    InFolder(crate::folder_state::Entry),
}

/// Write anew only the record of the project at `target`, a single file or a
/// folder, as `edit` changes it. Returns what was written: `None` when the
/// project has no record this build reads, or `edit` changed nothing.
///
/// Nothing else of the project is touched. A single file is rebuilt beside it
/// with only `lineage.ron` new (every other entry as it is stored), read back,
/// and renamed over it. A folder has its `lineage.ron` written beside and renamed
/// over the old one, and its seal, when it has one, made to say so: the folder is
/// what the last save left, with that record. `before_replace` is asked last
/// before the rename: an error leaves the project as it was.
pub fn rewrite_record_checked(
    target: &Path,
    edit: &mut dyn FnMut(&mut crate::lineage::Record) -> bool,
    before_replace: &mut dyn FnMut() -> Result<()>,
) -> Result<Option<RecordWritten>> {
    use crate::lineage::LINEAGE_FILE;
    let Some(mut record) = crate::lineage::load_record(&target.to_string_lossy()) else {
        return Ok(None);
    };
    if !edit(&mut record) {
        return Ok(None);
    }
    let text = record.to_file_text().context("writing the record")?;
    let expected = record.clone();
    let mut check = |path: &Path| {
        anyhow::ensure!(
            crate::lineage::load_record(&path.to_string_lossy()).as_ref() == Some(&expected),
            "the record written does not read back"
        );
        Ok(())
    };
    match crate::shape::detect_shape(&target.to_string_lossy())? {
        crate::SkribShape::ZipFile => {
            let (tmp, digest) = with_record(target, &text, target)?;
            put_in_place(tmp, digest.clone(), target, &mut check, before_replace)?;
            Ok(Some(RecordWritten::File(digest)))
        }
        crate::SkribShape::ExplodedFolder => {
            use std::io::Write;
            let root = crate::shape::folder_root(&target.to_string_lossy());
            let file = root.join(LINEAGE_FILE);
            anyhow::ensure!(
                !crate::media::passes_through_link(&root, &file),
                "{} is reached through a link",
                file.display()
            );
            let mut tmp = temp_file_in(&root)
                .with_context(|| format!("a temporary file in {}", root.display()))?;
            let written = (|| -> Result<()> {
                tmp.as_file_mut().write_all(text.as_bytes())?;
                sync_file(tmp.as_file())?;
                before_replace()
            })();
            if let Err(e) = written {
                discard(tmp);
                return Err(e);
            }
            persist_synced_rechecked(tmp, &file, before_replace)?;
            check(target)?;
            let entry = crate::folder_state::entry_of_bytes(LINEAGE_FILE, text.as_bytes());
            if let Some(mut seal) = crate::seal::read(&root) {
                seal.files.insert(LINEAGE_FILE.to_string(), entry.clone());
                crate::seal::write(&root, &seal)?;
            }
            Ok(Some(RecordWritten::InFolder(entry)))
        }
        crate::SkribShape::LegacySqlite => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk_state::{DiskState, probe};

    fn digest(path: &Path) -> String {
        match probe(path).unwrap() {
            DiskState::File { digest, .. } => digest,
            other => panic!("{other:?}"),
        }
    }

    fn beside(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_bytes_are_put_in_place_as_they_are() {
        let dir = tempfile::tempdir().unwrap();
        let (from, target) = (dir.path().join("from.skrib"), dir.path().join("to.skrib"));
        std::fs::write(&from, b"bytes no build of ours wrote").unwrap();
        std::fs::write(&target, b"what was there").unwrap();
        let written = place_file_as_the_project_checked(
            &from,
            &target,
            &digest(&from),
            &mut |_| Ok(()),
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(
            std::fs::read(&target).unwrap(),
            b"bytes no build of ours wrote"
        );
        assert_eq!(written.digest, Some(digest(&from)));
        assert_eq!(beside(dir.path()), ["from.skrib", "to.skrib"]);
    }

    #[test]
    fn a_source_that_changed_is_not_put_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let (from, target) = (dir.path().join("from.skrib"), dir.path().join("to.skrib"));
        std::fs::write(&from, b"first").unwrap();
        let seen = digest(&from);
        std::fs::write(&from, b"second").unwrap();
        std::fs::write(&target, b"what was there").unwrap();
        let mut asked = false;
        let refused =
            place_file_as_the_project_checked(&from, &target, &seen, &mut |_| Ok(()), &mut || {
                asked = true;
                Ok(())
            })
            .unwrap_err();
        assert!(refused.downcast_ref::<SourceChanged>().is_some());
        assert!(!asked, "the target is not even looked at");
        assert_eq!(std::fs::read(&target).unwrap(), b"what was there");
        assert_eq!(beside(dir.path()), ["from.skrib", "to.skrib"]);
    }

    #[test]
    fn the_last_look_calls_it_off_with_the_target_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let (from, target) = (dir.path().join("from.skrib"), dir.path().join("to.skrib"));
        std::fs::write(&from, b"incoming").unwrap();
        std::fs::write(&target, b"what was there").unwrap();
        let refused = place_file_as_the_project_checked(
            &from,
            &target,
            &digest(&from),
            &mut |_| Ok(()),
            &mut || anyhow::bail!("not the file that was agreed"),
        )
        .unwrap_err();
        assert!(refused.to_string().contains("agreed"));
        assert_eq!(std::fs::read(&target).unwrap(), b"what was there");
        assert_eq!(beside(dir.path()), ["from.skrib", "to.skrib"]);
    }
}

#[cfg(test)]
mod settle_tests {
    use super::*;
    use crate::lineage::state_fingerprint;
    use crate::{SkribShape, read_bundle, write_bundle};
    use std::io::Read;

    /// Every entry of the archive at `path`, as stored: name and raw bytes.
    fn stored(path: &Path) -> Vec<(String, Vec<u8>)> {
        let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        (0..archive.len())
            .map(|i| {
                let mut entry = archive.by_index_raw(i).unwrap();
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes).unwrap();
                (entry.name().unwrap().into_owned(), bytes)
            })
            .collect()
    }

    /// A file written as a copy, at `path`.
    fn a_copy_at(path: &Path) -> String {
        let mut bundle = crate::tests::build_bundle(crate::bundle::ShapeTag::Zip);
        let state = state_fingerprint(&bundle);
        bundle.lineage.stamp(&state, "2026-08-07T12:00:00+00:00");
        let held = bundle.clone();
        bundle
            .lineage
            .share(&held, "the laptop", "2026-08-07T12:00:00+00:00");
        write_bundle(&path.to_string_lossy(), SkribShape::ZipFile, &bundle).unwrap();
        state
    }

    /// A copy put in place of its project reaches the target in one rename,
    /// with its record already saying it is the project and every other entry
    /// as it was stored; a file that is not a copy reaches it byte for byte.
    #[test]
    fn a_copy_is_put_in_place_with_its_record_already_settled() {
        let dir = tempfile::tempdir().unwrap();
        let (from, target) = (
            dir.path().join("copy.skrib"),
            dir.path().join("Novel.skrib"),
        );
        let state = a_copy_at(&from);
        std::fs::write(&target, b"what was there").unwrap();
        let from_digest = crate::disk_state::probe(&from)
            .unwrap()
            .digest()
            .unwrap()
            .to_string();

        let mut checked = None;
        let written = place_file_as_the_project_checked(
            &from,
            &target,
            &from_digest,
            &mut |new| {
                let record = crate::lineage::load_record(&new.to_string_lossy()).unwrap();
                checked = Some(record.is_copy());
                Ok(())
            },
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(checked, Some(false), "what is checked is what is placed");
        assert_eq!(
            written.digest,
            crate::disk_state::probe(&target)
                .unwrap()
                .digest()
                .map(str::to_string)
        );
        let (was, is) = (stored(&from), stored(&target));
        assert_eq!(was.len(), is.len());
        for ((name, a), (other, b)) in was.iter().zip(&is) {
            assert_eq!(name, other);
            if name != crate::lineage::LINEAGE_FILE {
                assert_eq!(a, b, "{name}");
            }
        }
        let bundle = read_bundle(&target.to_string_lossy()).unwrap();
        assert_eq!(state_fingerprint(&bundle), state);
        assert!(!bundle.lineage.record.unwrap().is_copy());
        assert!(
            crate::lineage::load_record(&from.to_string_lossy())
                .unwrap()
                .is_copy(),
            "the copy itself is not touched"
        );
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(left.len(), 2, "no temporary file is left");

        // A file that is the project already goes as it is.
        let again = dir.path().join("again.skrib");
        let digest = crate::disk_state::probe(&target)
            .unwrap()
            .digest()
            .unwrap()
            .to_string();
        place_file_as_the_project_checked(
            &target,
            &again,
            &digest,
            &mut |_| Ok(()),
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(
            std::fs::read(&again).unwrap(),
            std::fs::read(&target).unwrap()
        );

        // A check that refuses replaces nothing.
        let held = std::fs::read(&again).unwrap();
        assert!(
            place_file_as_the_project_checked(
                &from,
                &again,
                &from_digest,
                &mut |_| anyhow::bail!("does not read"),
                &mut || Ok(()),
            )
            .is_err()
        );
        assert_eq!(std::fs::read(&again).unwrap(), held);
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(left.len(), 3, "no temporary file is left");
    }

    /// An archive listing `lineage.ron` twice (read as one entry, so copying it
    /// would drop the other) is refused with the project as it was, and the
    /// archive's comment goes with the rest: nothing of the file is lost or
    /// guessed at.
    #[test]
    fn a_record_given_twice_is_refused_and_a_comment_is_kept() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let (from, target) = (
            dir.path().join("copy.skrib"),
            dir.path().join("Novel.skrib"),
        );
        a_copy_at(&from);
        std::fs::write(&target, b"what was there").unwrap();

        // The same copy with its archive given a comment.
        let commented = dir.path().join("commented.skrib");
        {
            let mut archive = zip::ZipArchive::new(std::fs::File::open(&from).unwrap()).unwrap();
            let mut out = zip::ZipWriter::new(std::fs::File::create(&commented).unwrap());
            out.set_comment("written on the laptop").unwrap();
            for i in 0..archive.len() {
                out.raw_copy_file(archive.by_index_raw(i).unwrap()).unwrap();
            }
            out.finish().unwrap();
        }
        let d = crate::disk_state::probe(&commented)
            .unwrap()
            .digest()
            .unwrap()
            .to_string();
        place_file_as_the_project_checked(&commented, &target, &d, &mut |_| Ok(()), &mut || Ok(()))
            .unwrap();
        let placed = zip::ZipArchive::new(std::fs::File::open(&target).unwrap()).unwrap();
        assert_eq!(placed.comment(), b"written on the laptop");

        // The same copy with a second record: written under another name of the
        // same length, then renamed in the archive's bytes, as a zip writer
        // refuses to write one name twice.
        let twice = dir.path().join("twice.skrib");
        {
            let mut archive = zip::ZipArchive::new(std::fs::File::open(&from).unwrap()).unwrap();
            let mut out = zip::ZipWriter::new(std::fs::File::create(&twice).unwrap());
            for i in 0..archive.len() {
                out.raw_copy_file(archive.by_index_raw(i).unwrap()).unwrap();
            }
            out.start_file("lineage.rox", zip::write::SimpleFileOptions::default())
                .unwrap();
            // The record again, as it is: both say the file is a copy.
            let mut record = String::new();
            std::io::Read::read_to_string(
                &mut archive.by_name(crate::lineage::LINEAGE_FILE).unwrap(),
                &mut record,
            )
            .unwrap();
            out.write_all(record.as_bytes()).unwrap();
            out.finish().unwrap();
        }
        let bytes = std::fs::read(&twice).unwrap();
        let mut renamed = Vec::with_capacity(bytes.len());
        let mut rest = &bytes[..];
        while let Some(at) = rest.windows(11).position(|w| w == b"lineage.rox") {
            renamed.extend_from_slice(&rest[..at]);
            renamed.extend_from_slice(b"lineage.ron");
            rest = &rest[at + 11..];
        }
        renamed.extend_from_slice(rest);
        std::fs::write(&twice, renamed).unwrap();
        let names = super::listed_names(&twice).unwrap();
        assert_eq!(
            names
                .iter()
                .filter(|n| n.as_slice() == crate::lineage::LINEAGE_FILE.as_bytes())
                .count(),
            2,
            "the archive lists its record twice"
        );
        let before = std::fs::read(&target).unwrap();
        let d = crate::disk_state::probe(&twice)
            .unwrap()
            .digest()
            .unwrap()
            .to_string();
        assert!(
            place_file_as_the_project_checked(&twice, &target, &d, &mut |_| Ok(()), &mut || Ok(()))
                .is_err()
        );
        assert_eq!(
            std::fs::read(&target).unwrap(),
            before,
            "the project is as it was"
        );
        let left = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(left, 4, "no temporary file is left");
    }

    #[test]
    fn a_new_file_that_fails_its_check_or_the_last_look_replaces_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (from, target) = (
            dir.path().join("copy.skrib"),
            dir.path().join("Novel.skrib"),
        );
        a_copy_at(&from);
        std::fs::write(&target, b"what was there").unwrap();
        let d = crate::disk_state::probe(&from)
            .unwrap()
            .digest()
            .unwrap()
            .to_string();
        let refused = place_file_as_the_project_checked(
            &from,
            &target,
            &d,
            &mut |_| anyhow::bail!("does not read as the copy"),
            &mut || Ok(()),
        );
        assert!(refused.is_err());
        let refused =
            place_file_as_the_project_checked(&from, &target, &d, &mut |_| Ok(()), &mut || {
                anyhow::bail!("another file is there")
            });
        assert!(refused.is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"what was there");
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(left.len(), 2, "no temporary file is left");
    }

    /// `from`'s entries, then `extra` more, under `comment`, into `to`; when
    /// `twice`, one more record entry, renamed in the bytes so that the archive
    /// lists `lineage.ron` twice.
    fn rebuilt(from: &Path, to: &Path, extra: usize, comment: &[u8], twice: bool) {
        use std::io::Write;
        let mut archive = zip::ZipArchive::new(std::fs::File::open(from).unwrap()).unwrap();
        let mut out = zip::ZipWriter::new(std::fs::File::create(to).unwrap());
        out.set_raw_comment(comment.to_vec().into_boxed_slice())
            .unwrap();
        for i in 0..archive.len() {
            out.raw_copy_file(archive.by_index_raw(i).unwrap()).unwrap();
        }
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for n in 0..extra {
            out.start_file(format!("carried/{n}.txt"), stored).unwrap();
        }
        if twice {
            let mut record = String::new();
            std::io::Read::read_to_string(
                &mut archive.by_name(crate::lineage::LINEAGE_FILE).unwrap(),
                &mut record,
            )
            .unwrap();
            out.start_file("lineage.rox", stored).unwrap();
            out.write_all(record.as_bytes()).unwrap();
        }
        out.finish().unwrap();
        if twice {
            let bytes = std::fs::read(to).unwrap();
            let mut renamed = Vec::with_capacity(bytes.len());
            let mut rest = &bytes[..];
            while let Some(at) = rest.windows(11).position(|w| w == b"lineage.rox") {
                renamed.extend_from_slice(&rest[..at]);
                renamed.extend_from_slice(b"lineage.ron");
                rest = &rest[at + 11..];
            }
            renamed.extend_from_slice(rest);
            std::fs::write(to, renamed).unwrap();
        }
    }

    fn place(from: &Path, target: &Path) -> Result<Written> {
        let d = crate::disk_state::probe(from)
            .unwrap()
            .digest()
            .unwrap()
            .to_string();
        place_file_as_the_project_checked(from, target, &d, &mut |_| Ok(()), &mut || Ok(()))
    }

    /// A comment that spells the end-of-directory signature is no listing: the
    /// archive is read by the record that ends the file, and placed, settled.
    #[test]
    fn a_comment_spelling_the_signature_is_not_taken_for_the_listing() {
        let dir = tempfile::tempdir().unwrap();
        let (from, odd, target) = (
            dir.path().join("copy.skrib"),
            dir.path().join("odd.skrib"),
            dir.path().join("Novel.skrib"),
        );
        a_copy_at(&from);
        rebuilt(&from, &odd, 0, b"PK\x05\x06\x01\x00\x01\x00 laptop", false);
        std::fs::write(&target, b"what was there").unwrap();
        place(&odd, &target).expect("a sound archive is placed");
        let record = crate::lineage::load_record(&target.to_string_lossy()).unwrap();
        assert!(!record.is_copy());
    }

    /// An archive with more entries than its 16-bit count holds keeps its count
    /// in a zip64 record: read there, a sound one is placed, settled, every
    /// entry with it; one that lists its record twice is refused, the project as
    /// it was.
    #[test]
    fn a_zip64_listing_is_read_and_a_name_given_twice_in_it_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (from, large, twice, target) = (
            dir.path().join("copy.skrib"),
            dir.path().join("large.skrib"),
            dir.path().join("twice.skrib"),
            dir.path().join("Novel.skrib"),
        );
        a_copy_at(&from);
        rebuilt(&from, &large, 70_000, b"", false);
        let bytes = std::fs::read(&large).unwrap();
        assert!(
            bytes.windows(4).any(|w| w == [0x50, 0x4b, 0x06, 0x06]),
            "the archive has a zip64 record"
        );
        std::fs::write(&target, b"what was there").unwrap();
        place(&large, &target).expect("a sound large archive is placed");
        let placed = zip::ZipArchive::new(std::fs::File::open(&target).unwrap()).unwrap();
        assert_eq!(
            placed.len(),
            zip::ZipArchive::new(std::fs::File::open(&large).unwrap())
                .unwrap()
                .len()
        );
        assert!(
            !crate::lineage::load_record(&target.to_string_lossy())
                .unwrap()
                .is_copy()
        );

        rebuilt(&from, &twice, 70_000, b"", true);
        let before = std::fs::read(&target).unwrap();
        assert!(place(&twice, &target).is_err());
        assert_eq!(
            std::fs::read(&target).unwrap(),
            before,
            "the project is as it was"
        );
    }
}
