// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Which computer this is, for the presence file a project open here leaves
//! beside itself (`skrib_format::presence`).
//!
//! The id is minted once and kept in the **data** directory, under `sync/`:
//! not in the config directory, which an edition's first run copies from the
//! community installation (`first_run`, which skips `sync/` in the data
//! directory for the same reason). Two installations on one computer are two
//! devices: each holds its own windows and writes its own presence.
//!
//! Not a view-model: a file read once per process.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use skrib_format::presence::{DEVICE_LEN, is_device_id};

/// The folder this installation keeps its sync state in: `<data dir>/sync`.
/// `None` when the platform offers no data directory.
pub fn sync_dir() -> Option<PathBuf> {
    crate::identity::app_paths().map(|paths| paths.data_dir().join("sync"))
}

/// The name of the file holding the id, in [`sync_dir`].
const DEVICE_FILE: &str = "device";

/// This installation's device id: eight lowercase hex digits. `None` when it
/// can be neither read nor written, in which case no presence is announced.
///
/// Read once per process: the id of a running application does not change.
pub fn device_id() -> Option<String> {
    static ID: OnceLock<Option<String>> = OnceLock::new();
    ID.get_or_init(|| sync_dir().and_then(|dir| device_id_in(&dir)))
        .clone()
}

/// The id kept in `dir`, minted there when there is none (or when what is there
/// is not an id).
pub fn device_id_in(dir: &Path) -> Option<String> {
    let file = dir.join(DEVICE_FILE);
    if let Ok(text) = std::fs::read_to_string(&file) {
        let id = text.trim();
        if is_device_id(id) {
            return Some(id.to_string());
        }
    }
    let id = mint();
    std::fs::create_dir_all(dir).ok()?;
    // Written whole through a temporary file: two windows starting together
    // must not read half an id. Whichever rename lands last wins, and both
    // processes then keep what they minted for their own lifetime only if they
    // lost the race, which the re-read below settles.
    let tmp = dir.join(format!("{DEVICE_FILE}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, &id).ok()?;
    if std::fs::rename(&tmp, &file).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    let kept = std::fs::read_to_string(&file).ok()?;
    let kept = kept.trim();
    is_device_id(kept).then(|| kept.to_string())
}

/// A new id: random, so two computers set up from one disk image and then
/// reset still differ.
fn mint() -> String {
    let random = uuid::Uuid::new_v4().simple().to_string();
    random[..DEVICE_LEN].to_string()
}

/// The computer's network name, as the presence file states it. Empty when the
/// system gives none that is text.
pub fn host_name() -> String {
    gethostname::gethostname()
        .to_string_lossy()
        .trim()
        .to_string()
}

/// The name this computer is shown under on the others: what the writer typed
/// in Settings, else its network name.
pub fn label(setting: &str, host: &str) -> String {
    let typed = setting.trim();
    if typed.is_empty() {
        host.to_string()
    } else {
        typed.to_string()
    }
}

/// Tell the saves who this installation is, for the seal of a project kept as
/// a folder (`work_management::disk_baseline::set_identity`): its id, the
/// computer's name, and the name the writer gave it in Settings.
///
/// Called as the application starts, before any project is opened, and again
/// when the writer renames the computer. Never from a test: the id is minted
/// in the installation's own data directory.
pub fn announce_identity(label_setting: &str) {
    if cfg!(test) {
        return;
    }
    let host = host_name();
    frontend::work_management::disk_baseline::set_identity(skrib_format::seal::Own {
        device: device_id().unwrap_or_default(),
        label: label(label_setting, &host),
        host,
    });
}

/// Which computer this is and where it keeps its memory of copies: everything
/// [`SyncWatchViewModel`](super::SyncWatchViewModel) takes from the
/// installation, in one value, so that a test gives it a folder of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncEnv {
    /// [`device_id`]. `None`: no presence is announced.
    pub device: Option<String>,
    /// [`host_name`].
    pub host: String,
    /// [`sync_dir`]. `None`: nothing is remembered.
    pub state_dir: Option<PathBuf>,
}

impl SyncEnv {
    /// This installation's.
    pub fn installation() -> Self {
        Self {
            device: device_id(),
            host: host_name(),
            state_dir: sync_dir(),
        }
    }

    /// No device and no memory: nothing is announced and nothing remembered.
    pub fn none() -> Self {
        Self {
            device: None,
            host: String::new(),
            state_dir: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_minted_once_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let sync = dir.path().join("sync");
        let first = device_id_in(&sync).expect("an id is minted");
        assert!(is_device_id(&first), "{first}");
        assert_eq!(device_id_in(&sync).as_deref(), Some(first.as_str()));
    }

    #[test]
    fn what_is_not_an_id_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(DEVICE_FILE), "not an id\n").unwrap();
        let id = device_id_in(dir.path()).expect("an id is minted");
        assert!(is_device_id(&id), "{id}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join(DEVICE_FILE))
                .unwrap()
                .trim(),
            id
        );
    }

    #[test]
    fn a_folder_that_cannot_be_made_gives_no_id() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("plain");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(device_id_in(&file.join("sync")), None);
    }

    #[test]
    fn the_label_falls_back_to_the_network_name() {
        assert_eq!(label("  Atelier ", "pc-17"), "Atelier");
        assert_eq!(label("   ", "pc-17"), "pc-17");
    }
}
