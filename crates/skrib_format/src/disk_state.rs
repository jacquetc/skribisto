// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What a single-file project is on disk right now, for the check a save makes
//! before it writes over it.
//!
//! A project in a folder a sync service copies between two computers can change
//! without this process writing it. A save that does not look first replaces the
//! other computer's version, silently. So a save asks [`probe`] what is there and
//! compares the answer with what the session last read or wrote.
//!
//! # The content decides, never the time
//!
//! [`DiskState::File`] carries the file's blake3. Length and modification time are
//! not enough for a save: a one-letter edit often leaves a zip's length unchanged,
//! some file systems keep time to two seconds, and a network mount may answer
//! `stat` from a cache. Hashing costs less than the packing a save does anyway.
//!
//! # A placeholder is never read
//!
//! Reading a file whose data is in the cloud makes the operating system download
//! it: a blocking read nothing can cancel, which fails offline. The flags that mark
//! one are read from the metadata first, and [`DiskState::NotDownloaded`] is the
//! answer without a byte being asked for.

use std::io::{self, Read};
use std::path::Path;

/// `SF_DATALESS`: the file or folder's data lives in the cloud. A file
/// provider's placeholder on Apple systems (macOS 14 and later): the flag is set
/// by the file provider framework the cloud services go through, on the files
/// it lists and has not brought onto this computer.
#[cfg(target_vendor = "apple")]
const SF_DATALESS: u32 = 0x4000_0000;
/// `FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS`: not fully present locally.
#[cfg(windows)]
const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
/// `FILE_ATTRIBUTE_RECALL_ON_OPEN`: a folder whose listing is not local.
#[cfg(windows)]
const RECALL_ON_OPEN: u32 = 0x0004_0000;
/// `FILE_ATTRIBUTE_OFFLINE`.
#[cfg(windows)]
const OFFLINE: u32 = 0x0000_1000;

/// Whether `md` describes a cloud placeholder: listed, but its data is not on
/// this computer. Read from metadata alone.
///
/// A file provider's placeholder on Apple systems: the flag belongs to Apple's
/// file provider framework, so it is told by the vendor, not by one system's
/// name.
#[cfg(target_vendor = "apple")]
pub fn is_placeholder(md: &std::fs::Metadata) -> bool {
    use std::os::darwin::fs::MetadataExt;
    md.st_flags() & SF_DATALESS != 0
}

/// Whether `md` describes a cloud placeholder: listed, but its data is not on
/// this computer. Read from metadata alone.
#[cfg(windows)]
pub fn is_placeholder(md: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    md.file_attributes() & (RECALL_ON_DATA_ACCESS | RECALL_ON_OPEN | OFFLINE) != 0
}

/// Whether `md` describes a cloud placeholder. Never, here: Linux has no
/// placeholder flag. Nextcloud's virtual files there are separate `name.nextcloud`
/// files, so the project's own name is simply absent, and FUSE mounts are
/// transparent.
#[cfg(not(any(target_vendor = "apple", windows)))]
pub fn is_placeholder(_md: &std::fs::Metadata) -> bool {
    false
}

/// [`is_placeholder`] for a file that is about to be **written over**, where a wrong
/// "yes" stops every save: on Windows, without `FILE_ATTRIBUTE_OFFLINE`.
///
/// That attribute alone is also what Windows' Offline Files puts on a network file
/// whose data is cached here and reads normally. An importer that takes such a file
/// for a placeholder skips it with a notice; a save that did would refuse the
/// project for good. The two recall attributes are the ones a cloud provider sets on
/// a file whose data it has to fetch.
#[cfg(windows)]
pub fn is_dataless(md: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    md.file_attributes() & (RECALL_ON_DATA_ACCESS | RECALL_ON_OPEN) != 0
}

/// [`is_placeholder`] for a file that is about to be written over. The same test
/// off Windows.
#[cfg(not(windows))]
pub fn is_dataless(md: &std::fs::Metadata) -> bool {
    is_placeholder(md)
}

/// What is at a project's path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskState {
    /// Nothing is there.
    Missing,
    /// A file, with the blake3 of its bytes in hex.
    File { digest: String, len: u64 },
    /// A file whose data is not on this computer. Not read.
    NotDownloaded,
    /// A folder: a project in the folder shape, which this check does not cover.
    Folder,
}

impl DiskState {
    /// The digest of the file there, if a readable file is there.
    pub fn digest(&self) -> Option<&str> {
        match self {
            DiskState::File { digest, .. } => Some(digest),
            _ => None,
        }
    }
}

/// What is at `path`. An error is a file that is there and cannot be read, which a
/// caller must treat as "do not write over this".
pub fn probe(path: &Path) -> io::Result<DiskState> {
    let md = match std::fs::metadata(path) {
        Ok(md) => md,
        // A path running through something that is no folder names nothing
        // either: the same answer as no file.
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(DiskState::Missing);
        }
        Err(e) => return Err(e),
    };
    if md.is_dir() {
        return Ok(DiskState::Folder);
    }
    if is_dataless(&md) {
        return Ok(DiskState::NotDownloaded);
    }
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        // Gone between the two calls: the same answer as never there.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(DiskState::Missing),
        Err(e) => return Err(e),
    };
    let (digest, len) = digest_reader(file)?;
    Ok(DiskState::File { digest, len })
}

/// The blake3 of everything `reader` yields, in hex, and how many bytes that was.
pub fn digest_reader(mut reader: impl Read) -> io::Result<(String, u64)> {
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut len: u64 = 0;
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        hasher.update(&buf[..n]);
        len += n as u64;
    }
    Ok((hasher.finalize().to_hex().to_string(), len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_through_a_plain_file_names_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("not-a-folder");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(
            probe(&file.join("Novel.skrib")).unwrap(),
            DiskState::Missing
        );
    }

    #[test]
    fn nothing_there_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            probe(&dir.path().join("Novel.skrib")).unwrap(),
            DiskState::Missing
        );
    }

    #[test]
    fn a_folder_is_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(probe(dir.path()).unwrap(), DiskState::Folder);
    }

    #[test]
    fn a_file_is_told_by_its_content() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        std::fs::write(&path, b"one").unwrap();
        let first = probe(&path).unwrap();
        assert_eq!(
            first,
            DiskState::File {
                digest: blake3::hash(b"one").to_hex().to_string(),
                len: 3
            }
        );
        // Same length, and written within the same clock tick as far as any
        // file system is concerned: only the content tells them apart.
        std::fs::write(&path, b"two").unwrap();
        let second = probe(&path).unwrap();
        assert_ne!(first, second);
        assert_eq!(second.digest().map(str::len), Some(64));
    }

    #[test]
    fn the_same_bytes_give_the_same_answer() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.skrib");
        let b = dir.path().join("b.skrib");
        std::fs::write(&a, vec![7u8; 200_000]).unwrap();
        std::fs::write(&b, vec![7u8; 200_000]).unwrap();
        assert_eq!(probe(&a).unwrap(), probe(&b).unwrap());
    }
}
