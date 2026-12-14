// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Zip read/write. The zip is a single binary file, so it is always rewritten
//! whole (diff-minimal only matters for the exploded folder under git). Open
//! extracts to a tempdir and reuses the folder reader; save writes the folder
//! form into a tempdir, packs it deterministically, and atomically renames the
//! finished archive over the target.

use anyhow::{Context, Result};
use std::fs::File;
use std::path::Path;
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;

use super::bundle::WorkBundle;
use super::folder_io::{read_folder_kept, write_folder_staged};
use super::writer::discard;
use crate::scratch::{ScratchFailed, ScratchStep};

pub fn write_zip(
    target: &Path,
    bundle: &WorkBundle,
    before_replace: &mut dyn FnMut() -> Result<()>,
) -> Result<String> {
    write_zip_in(target, bundle, before_replace, true)
}

/// [`write_zip`] into the folder `target` names, which must be there: it is never
/// made, and a folder that is gone is an error.
pub fn write_zip_in_existing_folder(
    target: &Path,
    bundle: &WorkBundle,
    before_replace: &mut dyn FnMut() -> Result<()>,
) -> Result<String> {
    write_zip_in(target, bundle, before_replace, false)
}

fn write_zip_in(
    target: &Path,
    bundle: &WorkBundle,
    before_replace: &mut dyn FnMut() -> Result<()>,
    make_folder: bool,
) -> Result<String> {
    // Under the scratch root, which the app keeps on the same disk as the media
    // directory: the pictures and files are hard-linked into the staging rather
    // than copied, and none of them lands in a RAM-backed temporary folder.
    let staging = crate::scratch::tempdir().context("creating staging dir for zip save")?;
    write_folder_staged(staging.path(), bundle)?;
    // Write and open share one ceiling: a zip this build would refuse to open is not
    // written. Without this, attaching a long recording let an autosave succeed and
    // the next open refuse the whole project.
    check_fits(staging.path(), MAX_TOTAL_BYTES)?;

    let parent = target.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(p) = parent.filter(|_| make_folder) {
        std::fs::create_dir_all(p).with_context(|| format!("creating {}", p.display()))?;
    }
    // Beside the target, also for a bare file name: the rename cannot cross a file
    // system, and the system's temporary folder is often another one.
    let beside = parent.unwrap_or(Path::new("."));
    let mut tmp = super::writer::temp_file_in(beside).context("temp file for zip")?;

    // Write through the `NamedTempFile`'s own fd (not a second, independent
    // `File::create` on the same path) so the bytes we fsync in
    // `persist_durably` are demonstrably the bytes we just wrote.
    if let Err(e) = zip_dir(staging.path(), tmp.as_file_mut()) {
        discard(tmp);
        return Err(e);
    }
    // The digest of what is about to become the project, read back from the
    // file itself: it is what the next save compares the disk with.
    let digest = match digest_of(tmp.as_file_mut()) {
        Ok(d) => d,
        Err(e) => {
            discard(tmp);
            return Err(e);
        }
    };
    // Synced **before** the last look at the target, not after it: flushing a large
    // project takes seconds on a slow disk, and a sync client can put the other
    // computer's version in place during them. After the check below, what is left
    // is the rename.
    if let Err(e) = super::writer::sync_file(tmp.as_file()) {
        discard(tmp);
        anyhow::bail!("fsyncing temp file for {}: {e}", target.display());
    }
    // The last moment the write can be called off with the target untouched.
    if let Err(e) = before_replace() {
        discard(tmp);
        return Err(e);
    }
    // A rename that has to be tried again (Windows, a sync client holding the
    // target) is preceded by the same look each time: what is there after the wait
    // may be another file than the one just checked.
    super::writer::persist_synced_rechecked(tmp, target, before_replace)?;
    super::writer::sweep_beside_single_file(beside);
    Ok(digest)
}

/// The blake3 of the whole of `file`, read from its start.
fn digest_of(file: &mut std::fs::File) -> Result<String> {
    use std::io::{Seek, SeekFrom};
    file.seek(SeekFrom::Start(0))
        .context("rewinding the new project file")?;
    let (digest, _) =
        crate::disk_state::digest_reader(&mut *file).context("reading the new project file")?;
    Ok(digest)
}

/// Refuse a staged project larger than a zip read accepts (see [`MAX_TOTAL_BYTES`]).
fn check_fits(staged: &Path, limit: u64) -> Result<()> {
    let mut total: u64 = 0;
    for entry in WalkDir::new(staged) {
        let entry = entry.context("measuring the project")?;
        if entry.file_type().is_file() {
            total += entry.metadata().context("measuring the project")?.len();
        }
    }
    if total > limit {
        anyhow::bail!(
            "{FITS_TAG}{total}: the project holds {} MiB, more than the {} MiB a single-file \
             project may; save it as a folder project instead",
            total >> 20,
            limit >> 20
        );
    }
    Ok(())
}

/// The tag a "too large for a single file" refusal starts with, so the UI can word it.
pub const FITS_TAG: &str = "zip-too-large:";

/// Most entries a real project has: prose, sidecars, assets, history blobs.
///
/// A 300-scene novel with a decade of history and a few hundred images lands in
/// the low thousands, so this is roughly two orders of magnitude of headroom —
/// large enough that no writer meets it, small enough that a file claiming a
/// million entries is refused before any of them is created.
const MAX_ENTRIES: usize = 200_000;

/// Ceiling on the total *uncompressed* bytes an extract will write, and on any one
/// member of it.
///
/// Generous on purpose: an illustrated project is legitimately hundreds of
/// megabytes, and refusing to open a real book is a worse failure than a slow
/// one. The ratio guard in [`zip_guard`](crate::zip_guard) is what actually stops a
/// bomb; this is the backstop for the shape the ratio guard cannot see — a merely
/// enormous file. One member (a single embedded image) may be as large as the whole,
/// so the two ceilings are one number.
pub const MAX_TOTAL_BYTES: u64 = 8 << 30;

/// Above the guard's floor, the most times over its compressed size a `.skrib`, or
/// one member of it, may unpack to.
///
/// A project has a shape this crate knows, so it gets far less room than the
/// shared [`MAX_RATIO`](crate::zip_guard::MAX_RATIO), which is set for documents
/// holding anything. Measured on the bundled examples: a whole project unpacks to
/// about 2.5 times its archive, and its most compressible members, the binders'
/// `items.ron`, to 11 to 13 times theirs. Pictures are stored, not deflated, so they
/// unpack to their own size. Thirty-two leaves more than twice the most compressible
/// member's room and still refuses what the shared ratio let through: a crafted
/// project of about 40 MB unpacking to the 8 GiB ceiling, all of which a load reads
/// into memory, prose, history and pictures alike.
pub(crate) const MAX_RATIO: u64 = 32;

/// What a `.skrib` archive may hold: the shared guard's limits, set here with the
/// numbers a project justifies.
pub(crate) const LIMITS: crate::zip_guard::ZipLimits = crate::zip_guard::ZipLimits {
    max_entries: MAX_ENTRIES,
    max_member_bytes: MAX_TOTAL_BYTES,
    max_total_bytes: MAX_TOTAL_BYTES,
    max_ratio: MAX_RATIO,
};

/// Read the project archive at `path`, looking at `stop` before each member it
/// extracts and every [`crate::disk_state::READ_STEP`] bytes it writes: once
/// `stop` says so, it ends with an error whose cause
/// [`crate::disk_state::is_stopped`] tells, and what it extracted goes with its
/// scratch folder.
pub fn read_zip_until(path: &Path, stop: &dyn Fn() -> bool) -> Result<WorkBundle> {
    // Its failure is this computer's, said as such (`scratch::ScratchFailed`), so a
    // caller does not take it for an archive that does not read.
    let dir = crate::scratch::tempdir_or_scratch_failed().context("creating extract dir")?;
    #[cfg(any(test, feature = "test-scratch-faults"))]
    let fault = crate::scratch::fault_for(path, dir.path());
    #[cfg(not(any(test, feature = "test-scratch-faults")))]
    let fault = None;
    let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let (mut archive, mut guard) = crate::zip_guard::ZipGuard::open(LIMITS, file)
        .with_context(|| format!("reading zip {}", path.display()))?;
    extract_guarded(&mut archive, &mut guard, dir.path(), stop, fault)
        .with_context(|| format!("extracting zip {}", path.display()))?;
    if stop() {
        return Err(crate::disk_state::stopped().into());
    }
    // The pictures and files stay in the extraction: the bundle's blobs point at
    // them, and the folder is removed once the last of those is dropped.
    let dir = std::sync::Arc::new(dir);
    read_folder_kept(dir.path(), Some(std::sync::Arc::clone(&dir)))
}

/// Extract every entry of `archive` under `dest`, refusing anything a `.skrib`
/// has no business containing.
///
/// This replaces `ZipArchive::extract`, which is written for archives in general
/// and therefore does two things a project bundle must not inherit. It **creates
/// symlinks with unvalidated targets** — containment is only checked when some
/// *later* entry traverses one, so an archive can plant a link and a subsequent
/// read through it escapes; and it has **no ceiling of any kind**, so a
/// decompression bomb is bounded only by the disk.
///
/// Size is [`zip_guard`](crate::zip_guard)'s job: every member is inflated through
/// the shared `guard`, which stops it one byte past its budget and holds the archive
/// to the same ratio. What stays here is what only an *extraction* has to refuse —
/// an escaping name, a name this crate spells differently, a symbolic link — none of
/// which the size guard can see.
///
/// A `.skrib` is written by [`zip_dir`], which emits directories and regular
/// files and nothing else, so refusing every other entry kind costs no
/// legitimate bundle anything — including one written by the Plume or Manuskript
/// importers, which build a `WorkBundle` and hand it to the same writer.
///
/// `dest` is a scratch folder of this computer's. A failure to make a folder or a
/// file in it, or to write one, is said as [`ScratchFailed`]: the folder's, not the
/// archive's. Each is told exactly:
/// - a folder or a file that cannot be made is the archive's only when its own
///   entries collide there (a file where another entry needs a folder, or the
///   reverse), which the folder then shows; otherwise it is the scratch folder's;
/// - in the copy of a member, a failure is the scratch folder's only when the
///   write itself failed ([`Stopping`] records it); one reading or inflating the
///   member, and a refusal of the guard, are the archive's.
///
/// Reading back what was extracted (`read_folder_kept`) is not told apart: a member
/// the archive lacks and a file that cannot be read both meet that read, and only
/// the first is known to happen, so its failures stay the archive's.
fn extract_guarded<R: std::io::Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    guard: &mut crate::zip_guard::ZipGuard,
    dest: &Path,
    stop: &dyn Fn() -> bool,
    fault: Option<crate::scratch::Fault>,
) -> Result<()> {
    // Bytes written so far, for a test's fault that fails a write past a count.
    let mut written: u64 = 0;
    // Refuse the entry count and any member declaring more than it may before a byte
    // is inflated. Every member is extracted, so every one is weighed.
    guard.check_directory(archive, |_| true)?;

    for i in 0..archive.len() {
        if stop() {
            return Err(crate::disk_state::stopped().into());
        }
        let mut entry = archive.by_index(i)?;

        // `enclosed_name` is the zip crate's own "is this name safe to join"
        // predicate; `bundle_relative` is this crate's, and is stricter (it also
        // refuses backslashes, which matter for a bundle that must mean the same
        // tree on Windows and Unix; a colon it allows, see its module docs).
        // Requiring both is deliberate: they disagree only on names no writer
        // here produces.
        let raw = entry
            .name()
            .with_context(|| format!("reading the name of entry {i}"))?
            .into_owned();
        let is_dir = entry.is_dir();
        let name = raw.strip_suffix('/').unwrap_or(&raw);

        if entry.enclosed_name().is_none() {
            anyhow::bail!("entry '{}' escapes the archive root", raw.escape_debug());
        }
        let rel = crate::safe_path::bundle_relative(name)?;
        let target = dest.join(&rel);

        if is_dir {
            make_folder(dest, &target)?;
            continue;
        }

        // A symlink entry carries its target as the entry's *contents*, so it is
        // indistinguishable from a regular file except by mode bits. Refuse it
        // outright rather than resolving it: nothing here writes one, and a link
        // is the one entry kind whose meaning depends on the filesystem it lands
        // on rather than on the archive.
        if let Some(mode) = entry.unix_mode()
            && mode & 0xF000 == 0xA000
        {
            anyhow::bail!("entry '{}' is a symbolic link", raw.escape_debug());
        }

        if let Some(parent) = target.parent() {
            make_folder(dest, parent)?;
        }

        // The guard is what bounds the write: it stops one byte past this member's
        // budget (its own compressed size times the ratio, above the floor) and past
        // what is left of the archive's ceiling, so a single ~8 MB deflate stream
        // expanding to 8 GiB is refused mid-write rather than filling `$TMPDIR`
        // (commonly tmpfs, i.e. RAM) first.
        let created = match File::create(&target) {
            Ok(file) => file,
            Err(e) if collides(dest, &target, false) => {
                return Err(anyhow::Error::new(e).context(format!(
                    "entry '{}' is a file where another entry made a folder",
                    raw.escape_debug()
                )));
            }
            Err(e) => {
                return Err(anyhow::Error::new(ScratchFailed {
                    step: ScratchStep::File,
                    path: target,
                    source: e,
                }));
            }
        };
        let mut out = Stopping {
            inner: created,
            stop,
            failed: None,
            fault,
            written: &mut written,
        };
        if let Err(e) = guard.copy(&mut entry, &mut out) {
            let failed = out.failed.take();
            // Remove the partial file rather than leaving it for `read_folder`
            // to meet as a truncated manifest.
            drop(out);
            let _ = std::fs::remove_file(&target);
            return Err(match failed {
                // The write itself failed: the scratch folder's. Its error is the
                // one the copy carried, kept by the writer as it went by.
                Some(source) => anyhow::Error::new(ScratchFailed {
                    step: ScratchStep::Write,
                    path: target,
                    source,
                }),
                None => e,
            });
        }
    }

    Ok(())
}

/// Make the folder `path` inside the scratch folder `dest` (and the folders above
/// it). A failure is the archive's when its entries collide there (a file stands
/// where a folder is needed), and the scratch folder's otherwise.
fn make_folder(dest: &Path, path: &Path) -> Result<()> {
    match std::fs::create_dir_all(path) {
        Ok(()) => Ok(()),
        Err(e) if collides(dest, path, true) => Err(anyhow::Error::new(e).context(format!(
            "a folder of the archive, '{}', is where another entry made a file",
            path.strip_prefix(dest).unwrap_or(path).display()
        ))),
        Err(e) => Err(anyhow::Error::new(ScratchFailed {
            step: ScratchStep::Folder,
            path: path.to_path_buf(),
            source: e,
        })),
    }
}

/// Whether the archive's own entries collide at `path` inside `dest`: something
/// already extracted stands there of the other kind (`want_folder` says which is
/// wanted), or a file stands where one of the folders above it should be. Seen on
/// the folder itself, so a name that differs only as the file system folds it is
/// seen as it collides there.
fn collides(dest: &Path, path: &Path, want_folder: bool) -> bool {
    if let Ok(md) = std::fs::symlink_metadata(path)
        && md.is_dir() != want_folder
    {
        return true;
    }
    let Ok(rel) = path.strip_prefix(dest) else {
        return false;
    };
    let mut above = dest.to_path_buf();
    let parts: Vec<_> = rel.components().collect();
    for part in parts.iter().take(parts.len().saturating_sub(1)) {
        above.push(part);
        if let Ok(md) = std::fs::symlink_metadata(&above)
            && !md.is_dir()
        {
            return true;
        }
    }
    false
}

/// A writer that fails with [`crate::disk_state::stopped`] once `stop` says so,
/// looked at before every write: an inflating member is written in steps no
/// larger than the copy's buffer, so a stop is seen within one of them.
///
/// A failure of the file's own write is kept in `failed` as it goes by: the copy
/// that drives this writer also reads the member, and its error alone does not say
/// which of the two failed.
struct Stopping<'a, W> {
    inner: W,
    stop: &'a dyn Fn() -> bool,
    failed: Option<std::io::Error>,
    /// A test's fault ([`crate::scratch::Fault`]), and the bytes written so far.
    fault: Option<crate::scratch::Fault>,
    written: &'a mut u64,
}

impl<W: std::io::Write> std::io::Write for Stopping<'_, W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if (self.stop)() {
            return Err(crate::disk_state::stopped());
        }
        let wrote = match self.fault {
            Some(crate::scratch::Fault::FailWritesAfter(n))
                if *self.written + buf.len() as u64 > n =>
            {
                Err(std::io::Error::new(
                    std::io::ErrorKind::StorageFull,
                    "no space left on the device (a fault a test made)",
                ))
            }
            _ => self.inner.write(buf),
        };
        match wrote {
            Ok(n) => {
                *self.written += n as u64;
                Ok(n)
            }
            Err(e) => {
                self.failed = Some(std::io::Error::new(e.kind(), e.to_string()));
                Err(e)
            }
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush().inspect_err(|e| {
            self.failed = Some(std::io::Error::new(e.kind(), e.to_string()));
        })
    }
}

/// Pack `src_dir`'s tree into a fresh zip, written through `target` (an
/// already-open file — typically a [`NamedTempFile`]'s own fd, so the bytes
/// fsynced afterwards are demonstrably the bytes just written, rather than
/// through a second independent handle on the same path).
/// Whether a file with this extension is compressed already, so deflating it again
/// would spend autosave time for nothing: pictures, sound, video, archives and the
/// office formats that are zip files themselves. Compared without case.
fn is_already_compressed(extension: &str) -> bool {
    const COMPRESSED: &[&str] = &[
        // Pictures.
        "png", "jpg", "jpeg", "webp", "gif", "avif", "heic", "heif", "jxl", // Sound.
        "mp3", "m4a", "aac", "ogg", "oga", "opus", "flac", "wma", // Video.
        "mp4", "m4v", "mov", "webm", "mkv", "avi", "ogv", "wmv", // Archives.
        "zip", "gz", "tgz", "bz2", "xz", "7z", "rar", "zst",
        // Documents that are zip archives or compress their own streams.
        "pdf", "epub", "docx", "xlsx", "pptx", "odt", "ods", "odp", "odg",
    ];
    COMPRESSED.iter().any(|c| c.eq_ignore_ascii_case(extension))
}

pub fn zip_dir(src_dir: &Path, target: &mut File) -> Result<()> {
    let mut zw = zip::ZipWriter::new(target);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    // Already-compressed payloads are stored, not deflated again.
    //
    // A JPEG, PNG or WebP is entropy-coded already: running deflate over one
    // spends real CPU to gain a fraction of a percent, occasionally growing the
    // entry. That cost lands on the autosave path, which rebuilds the whole
    // archive every few seconds, so for a project with photographs in it this is
    // the difference between an autosave that is proportional to the prose and
    // one that is proportional to the pictures.
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

    for entry in WalkDir::new(src_dir).sort_by_file_name() {
        let entry = entry.context("walking staging dir")?;
        let path = entry.path();
        let rel = path
            .strip_prefix(src_dir)
            .context("stripping staging prefix")?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        let name = rel
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("non-UTF8 path {}", rel.display()))?
            .replace('\\', "/");
        if entry.file_type().is_dir() {
            zw.add_directory(format!("{name}/"), opts)?;
        } else {
            let already_compressed = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(is_already_compressed);
            let mut file =
                File::open(path).with_context(|| format!("reading {}", path.display()))?;
            let len = file
                .metadata()
                .with_context(|| format!("reading {}", path.display()))?
                .len();
            // Past 4 GiB a member needs the zip64 extension, and the writer has to
            // be told before it starts the entry, not discover it at the end.
            let large = len >= u64::from(u32::MAX);
            let entry_opts = if already_compressed { stored } else { opts }.large_file(large);
            zw.start_file(name, entry_opts)?;
            // Streamed, never read whole: an attached recording can be larger than
            // the memory the app may use.
            std::io::copy(&mut file, &mut zw)
                .with_context(|| format!("packing {}", path.display()))?;
        }
    }
    zw.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_past_the_open_ceiling_is_refused_at_write() {
        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("a.bin"), vec![0u8; 2048]).unwrap();
        assert!(check_fits(src.path(), 4096).is_ok());
        let err = check_fits(src.path(), 1024).unwrap_err().to_string();
        assert!(err.starts_with(FITS_TAG), "{err}");
    }

    #[test]
    fn compressed_files_are_stored_and_text_is_deflated() {
        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("items.ron"), "(items: [])\n".repeat(50)).unwrap();
        std::fs::create_dir(src.path().join("resources")).unwrap();
        std::fs::write(src.path().join("resources").join("Map.PDF"), b"%PDF-1.7").unwrap();
        std::fs::write(src.path().join("resources").join("talk.mp3"), b"ID3").unwrap();

        let mut out = tempfile::tempfile().unwrap();
        zip_dir(src.path(), &mut out).unwrap();
        let mut archive = zip::ZipArchive::new(out).unwrap();
        let mut method = |name: &str| archive.by_name(name).unwrap().compression();
        assert_eq!(method("items.ron"), zip::CompressionMethod::Deflated);
        assert_eq!(method("resources/Map.PDF"), zip::CompressionMethod::Stored);
        assert_eq!(method("resources/talk.mp3"), zip::CompressionMethod::Stored);
    }

    #[test]
    fn a_zip_read_keeps_its_pictures_on_disk_after_the_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        let mut bundle = crate::tests::build_bundle_with_bytes(
            crate::bundle::ShapeTag::Zip,
            std::collections::BTreeMap::new(),
            |_| {},
        );
        bundle.assets = vec![crate::bundle::AssetFile {
            file_id: 1,
            created_at: String::new(),
            updated_at: String::new(),
            content_hash: "h".into(),
            file_name: "a.png".into(),
            mime_type: "image/png".into(),
            width: 1,
            height: 1,
            byte_size: 4,
            alt: String::new(),
            path: crate::media::asset_relpath("h", "png"),
        }];
        bundle
            .asset_blobs
            .insert("h".into(), vec![0x89, b'P', b'N', b'G'].into());
        write_zip(&path, &bundle, &mut || Ok(())).unwrap();

        let back = read_zip_until(&path, &|| false).unwrap();
        let blob = back.asset_blobs.get("h").unwrap();
        // Not in memory: a file in the extraction, which the blob keeps alive.
        let file = blob.path().unwrap().to_path_buf();
        assert!(file.is_file());
        assert_eq!(blob.read().unwrap(), vec![0x89, b'P', b'N', b'G']);
        drop(back);
        assert!(!file.exists());
    }

    /// A read told to stop stops inside the extraction: within the member it is
    /// writing, a large picture included, never only at its end.
    #[test]
    fn a_zip_read_told_to_stop_stops_within_a_member() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        let picture = vec![7u8; 4 << 20];
        let mut bundle = crate::tests::build_bundle_with_bytes(
            crate::bundle::ShapeTag::Zip,
            std::collections::BTreeMap::new(),
            |_| {},
        );
        bundle.assets = vec![crate::bundle::AssetFile {
            file_id: 1,
            created_at: String::new(),
            updated_at: String::new(),
            content_hash: "h".into(),
            file_name: "a.png".into(),
            mime_type: "image/png".into(),
            width: 1,
            height: 1,
            byte_size: picture.len() as u64,
            alt: String::new(),
            path: crate::media::asset_relpath("h", "png"),
        }];
        bundle
            .asset_blobs
            .insert("h".into(), picture.clone().into());
        write_zip(&path, &bundle, &mut || Ok(())).unwrap();
        assert!(read_zip_until(&path, &|| false).is_ok());

        // Count the looks a whole read takes, then stop at each one of them:
        // every stop ends the read, said as stopped.
        let looks = std::cell::Cell::new(0usize);
        read_zip_until(&path, &|| {
            looks.set(looks.get() + 1);
            false
        })
        .unwrap();
        let total = looks.get();
        assert!(
            total > (4 << 20) / crate::disk_state::READ_STEP,
            "looked at within the picture, not once per member: {total}"
        );
        for at in [1, total / 2, total] {
            let seen = std::cell::Cell::new(0usize);
            let e = read_zip_until(&path, &|| {
                seen.set(seen.get() + 1);
                seen.get() >= at
            })
            .unwrap_err();
            assert!(
                e.chain().any(|c| c
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(crate::disk_state::is_stopped)
                    || c.is::<crate::disk_state::Stopped>()),
                "{e:#}"
            );
        }
    }

    /// A project written as a `.skrib`, with a picture of `picture` bytes.
    fn project_at(path: &Path, picture: usize) {
        let mut bundle = crate::tests::build_bundle_with_bytes(
            crate::bundle::ShapeTag::Zip,
            std::collections::BTreeMap::new(),
            |_| {},
        );
        bundle.assets = vec![crate::bundle::AssetFile {
            file_id: 1,
            created_at: String::new(),
            updated_at: String::new(),
            content_hash: "h".into(),
            file_name: "a.png".into(),
            mime_type: "image/png".into(),
            width: 1,
            height: 1,
            byte_size: picture as u64,
            alt: String::new(),
            path: crate::media::asset_relpath("h", "png"),
        }];
        bundle
            .asset_blobs
            .insert("h".into(), vec![7u8; picture].into());
        write_zip(path, &bundle, &mut || Ok(())).unwrap();
    }

    /// An archive holding `entries`, in that order: a name ending in `/` is a
    /// folder, any other a file of `body`.
    fn archive_at(path: &Path, entries: &[&str], body: &[u8]) {
        let mut zw = zip::ZipWriter::new(File::create(path).unwrap());
        let options = SimpleFileOptions::default();
        for name in entries {
            match name.strip_suffix('/') {
                Some(folder) => zw.add_directory(folder, options).unwrap(),
                None => {
                    zw.start_file(*name, options).unwrap();
                    std::io::Write::write_all(&mut zw, body).unwrap();
                }
            }
        }
        zw.finish().unwrap();
    }

    /// The step of the scratch folder's failure `e` says, or `None` when it is not
    /// one.
    fn scratch_step(e: &anyhow::Error) -> Option<ScratchStep> {
        e.chain()
            .find_map(|c| c.downcast_ref::<ScratchFailed>())
            .map(|f| f.step)
    }

    /// A write into the scratch folder that fails (a full disk) is the scratch
    /// folder's, said as a write, whichever member it met: never the archive's.
    #[test]
    fn a_full_disk_while_unpacking_is_the_scratch_folders_failure() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        project_at(&path, 1 << 20);
        assert!(read_zip_until(&path, &|| false).is_ok());
        for after in [0, 100, 512 << 10] {
            let _fault = crate::scratch::fault_reads_in(
                dir.path(),
                crate::scratch::Fault::FailWritesAfter(after),
            );
            let e = read_zip_until(&path, &|| false).unwrap_err();
            assert_eq!(
                scratch_step(&e),
                Some(ScratchStep::Write),
                "after {after}: {e:#}"
            );
            assert!(format!("{e:#}").contains("a scratch folder"), "{e:#}");
        }
    }

    /// A scratch folder that loses its write permission once made: a folder or a
    /// file that cannot be made in it is the scratch folder's, said as which.
    #[cfg(unix)]
    #[test]
    fn a_scratch_folder_that_cannot_be_written_in_is_its_own_failure() {
        let dir = tempfile::tempdir().unwrap();
        let cases: [(&[&str], ScratchStep); 3] = [
            (&["manifest.json"], ScratchStep::File),
            (&["texts/"], ScratchStep::Folder),
            (&["texts/one.md"], ScratchStep::Folder),
        ];
        for (i, (entries, step)) in cases.into_iter().enumerate() {
            let path = dir.path().join(format!("{i}.skrib"));
            archive_at(&path, entries, b"{}");
            let _fault =
                crate::scratch::fault_reads_in(&path, crate::scratch::Fault::LockAfterMake);
            let e = read_zip_until(&path, &|| false).unwrap_err();
            assert_eq!(scratch_step(&e), Some(step), "{entries:?}: {e:#}");
            let denied = e
                .chain()
                .filter_map(|c| c.downcast_ref::<std::io::Error>())
                .any(|io| io.kind() == std::io::ErrorKind::PermissionDenied);
            assert!(denied, "the system's own refusal: {e:#}");
        }
    }

    /// What the archive's own bytes or names cause stays the archive's, even with a
    /// scratch folder that would fail a write: a truncated archive, a damaged
    /// member, and two entries that collide (a file where a folder is needed, and
    /// the reverse).
    #[test]
    fn an_archive_that_does_not_read_is_never_the_scratch_folders_failure() {
        let dir = tempfile::tempdir().unwrap();
        let whole = dir.path().join("whole.skrib");
        project_at(&whole, 64 << 10);
        let bytes = std::fs::read(&whole).unwrap();

        let truncated = dir.path().join("truncated.skrib");
        std::fs::write(&truncated, &bytes[..bytes.len() / 2]).unwrap();

        // A member's compressed bytes changed: its data no longer inflates or
        // no longer matches its check.
        let damaged = dir.path().join("damaged.skrib");
        let mut changed = bytes.clone();
        let at = changed.windows(4).position(|w| w == b"PK\x03\x04").unwrap();
        for b in &mut changed[at + 60..at + 90] {
            *b ^= 0x5a;
        }
        std::fs::write(&damaged, &changed).unwrap();

        let file_then_folder = dir.path().join("file-then-folder.skrib");
        archive_at(&file_then_folder, &["texts", "texts/one.md"], b"x");
        let folder_then_file = dir.path().join("folder-then-file.skrib");
        archive_at(&folder_then_file, &["texts/", "texts"], b"x");

        for path in [&truncated, &damaged, &file_then_folder, &folder_then_file] {
            // A fault that would fail any write past the first megabyte: it is
            // never reached, and must not be what the error says.
            let _fault = crate::scratch::fault_reads_in(
                path,
                crate::scratch::Fault::FailWritesAfter(1 << 20),
            );
            let e = read_zip_until(path, &|| false).unwrap_err();
            assert_eq!(scratch_step(&e), None, "{}: {e:#}", path.display());
        }
    }
}
