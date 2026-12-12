// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Dispatch a read by detected shape, then run the format migration chain.

use anyhow::{Context, Result};
use std::fs::File;
use std::path::Path;

use super::bundle::{ProjectManifest, WorkBundle};
use super::errors::SkribFormatError;
use super::migration::migrate_bundle;
use super::shape::{MANIFEST_NAME, SkribShape, detect_shape, folder_root};
use super::version_gate;
use super::{folder_io, zip_io};

/// Read a new-format bundle (zip or exploded folder). Legacy SQLite is handled
/// by the dedicated legacy reader, not here.
///
/// The version gate runs **first**, on the manifest alone. That ordering is the whole
/// point: a bundle from a future format usually fails at `ron::from_str` on `items.ron`
/// — a raw `Unexpected variant named "…"` several frames deep — long before any
/// version number is compared, and for the zip shape only *after* the entire archive
/// has been extracted to a tempdir. Gating up front replaces both with one specific,
/// actionable [`SkribFormatError::TooNew`], at the cost of reading one small file twice.
pub fn read_bundle(path: &str) -> Result<WorkBundle, SkribFormatError> {
    read_bundle_until(path, &|| false)
}

/// [`read_bundle`], looking at `stop` while it reads: before each member of an
/// archive it extracts and every [`crate::disk_state::READ_STEP`] bytes it writes,
/// and before and after reading a folder, whose reading reads its text and
/// points at its pictures and stored files without reading them. Once `stop`
/// says so it ends with an error whose cause [`crate::disk_state::is_stopped`]
/// tells.
pub fn read_bundle_until(
    path: &str,
    stop: &dyn Fn() -> bool,
) -> Result<WorkBundle, SkribFormatError> {
    let stopped = || SkribFormatError::Unreadable(crate::disk_state::stopped().into());
    if stop() {
        return Err(stopped());
    }
    let shape = detect_shape(path).map_err(SkribFormatError::Unreadable)?;

    let mut bundle = match shape {
        SkribShape::ExplodedFolder => {
            version_gate::check_version_gate(path, shape)?;
            folder_io::read_folder(&folder_root(path)).map_err(SkribFormatError::Unreadable)?
        }
        SkribShape::ZipFile => {
            version_gate::check_version_gate(path, shape)?;
            zip_io::read_zip_until(Path::new(path), stop).map_err(SkribFormatError::Unreadable)?
        }
        SkribShape::LegacySqlite => {
            return Err(SkribFormatError::Unreadable(anyhow::anyhow!(
                "'{path}' is a legacy SQLite file; use the legacy reader"
            )));
        }
    };

    if stop() {
        return Err(stopped());
    }
    migrate_bundle(&mut bundle).map_err(SkribFormatError::Unreadable)?;
    Ok(bundle)
}

/// Whether the file at `path` is an archive of something else: its directory
/// reads, within the limits every project archive is read under (the number
/// of entries above all), and names no `project.skrib`. One whose directory
/// does not read, or is over those limits, is not (an archive cut short, or one
/// refused). `stop` is looked at first: once it says so, the answer is `false`
/// and nothing is read.
///
/// Only the directory is read, as a project archive's read reads it first.
pub fn is_archive_of_something_else(path: &str, stop: &dyn Fn() -> bool) -> bool {
    archive_without_manifest(Path::new(path), zip_io::LIMITS, stop)
}

fn archive_without_manifest(
    path: &Path,
    limits: crate::zip_guard::ZipLimits,
    stop: &dyn Fn() -> bool,
) -> bool {
    if stop() {
        return false;
    }
    let Ok(file) = File::open(path) else {
        return false;
    };
    let Ok((mut archive, guard)) = crate::zip_guard::ZipGuard::open(limits, file) else {
        return false;
    };
    guard
        .check_directory(&mut archive, |name| name == MANIFEST_NAME)
        .is_ok()
        && archive.index_for_name(MANIFEST_NAME).is_none()
}

/// Read **only** the `project.skrib` manifest from a bundle, without extracting
/// the whole archive.
///
/// The open-flow backup sniff and the retention scan classify potentially many
/// `.skrib` files; a full [`read_bundle`] (which extracts the entire zip to a
/// tempdir) would be far too costly for that. This reads just the one manifest
/// entry. Legacy SQLite has no manifest, so it errors (a legacy file is never a
/// backup). Note: no migration is run, so only fields present on disk are
/// populated — fine for classification (`kind`/`backup_of`/`unique_id`).
pub fn peek_manifest(path: &str) -> Result<ProjectManifest> {
    match detect_shape(path)? {
        SkribShape::ExplodedFolder => {
            let root = folder_root(path);
            let manifest_path = root.join(MANIFEST_NAME);
            crate::media::refuse_link(&root, &manifest_path, "the manifest")?;
            let text = std::fs::read_to_string(&manifest_path)
                .with_context(|| format!("reading {}", manifest_path.display()))?;
            ron::from_str(&text).with_context(|| format!("parsing {}", manifest_path.display()))
        }
        SkribShape::ZipFile => {
            let file = File::open(path).with_context(|| format!("opening '{path}'"))?;
            // The manifest entry is a member of an untrusted bundle like any other, so
            // it inflates under the shared guard rather than straight to a string.
            let (mut archive, mut guard) = crate::zip_guard::ZipGuard::open(zip_io::LIMITS, file)
                .with_context(|| format!("reading zip '{path}'"))?;
            let bytes = guard
                .read_named(&mut archive, MANIFEST_NAME)?
                .with_context(|| format!("no {MANIFEST_NAME} entry in '{path}'"))?;
            let text = String::from_utf8_lossy(&bytes).into_owned();
            ron::from_str(&text).with_context(|| format!("parsing {MANIFEST_NAME} from '{path}'"))
        }
        SkribShape::LegacySqlite => {
            anyhow::bail!("'{path}' is a legacy SQLite file; it has no manifest")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(path: &Path, names: &[&str]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for name in names {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut zip, b"x").unwrap();
        }
        zip.finish().unwrap();
    }

    /// An archive of something else is one whose directory reads within the
    /// limits and names no manifest; one over the limits, or cut short, or
    /// holding a manifest, is not; a stop reads nothing.
    #[test]
    fn an_archive_of_something_else_is_told_within_the_limits() {
        let dir = tempfile::tempdir().unwrap();
        let photos = dir.path().join("photos.skrib");
        archive(&photos, &["a.txt", "b.txt", "c.txt"]);
        let limits = |max_entries| crate::zip_guard::ZipLimits {
            max_entries,
            ..zip_io::LIMITS
        };
        assert!(archive_without_manifest(&photos, limits(3), &|| false));
        assert!(
            !archive_without_manifest(&photos, limits(2), &|| false),
            "over the entry cap: refused, as the read refuses it"
        );
        assert!(!archive_without_manifest(&photos, limits(3), &|| true));
        assert!(is_archive_of_something_else(
            &photos.to_string_lossy(),
            &|| false
        ));

        let project = dir.path().join("Novel.skrib");
        archive(&project, &[MANIFEST_NAME, "tags.ron"]);
        assert!(!is_archive_of_something_else(
            &project.to_string_lossy(),
            &|| false
        ));

        let bytes = std::fs::read(&photos).unwrap();
        std::fs::write(&photos, &bytes[..bytes.len() / 2]).unwrap();
        assert!(!is_archive_of_something_else(
            &photos.to_string_lossy(),
            &|| false
        ));
    }
}
