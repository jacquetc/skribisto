// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! This program's private state: its key pair, and the devices it has exchanged
//! with.
//!
//! Both live in a folder the caller gives (a private folder of this program's
//! configuration); nothing here guesses one. Two files:
//!
//! - `device-key`: the static X25519 key pair the handshake proves this device
//!   with, made on first use. Text: `skribisto-device-key 1`, then `private <hex>`,
//!   `public <hex>` and `check <hex>`, the first 16 bytes of the blake3 of the two
//!   keys, which tells a damaged file from a good one. A damaged file is refused
//!   ([`LinkError::StateUnreadable`]), never replaced: a new key would make every
//!   remembered device see this one as new.
//! - `paired-devices.json`: by public key, the label each device last gave, when
//!   it was first and last seen. A file that does not read is set aside beside
//!   itself (`.damaged-<time>`), said on standard error, and the list starts empty:
//!   it only decides whether a device is named as known.
//!
//! On Unix the folder is made `0700` when it is created here, and each file is
//! written `0600` (a key file found readable by others is made `0600` again).
//!
//! **Elsewhere (Windows) nothing here protects the files**: they are made with the
//! permissions the folder the caller gives passes on to new files, and no access
//! list is set. What keeps the key private there is that folder: one under the
//! user's own profile is readable by that user, by the system and by
//! administrators. A caller that gives a folder others can read gives them the key.
//!
//! Each file is written whole beside itself and moved into place. A process-wide
//! lock keeps two writes of this process from crossing. Two processes making the
//! key at once cannot both win: the key is put in place only where no key file is
//! (a hard link, which fails on one that exists), and the process that loses reads
//! the winner's key. On a file system with no hard links it is written in place
//! with an exclusive create, which also fails on a file that exists: no path lets
//! two processes each keep a different key, and none replaces a key on disk (a
//! write stopped half way leaves a file that is refused, not replaced). A
//! remembered device's `last_seen_at` may still be lost to a crossing write of the
//! list.

use crate::{LinkError, hex, unhex};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use zeroize::Zeroizing;

/// The key file's name in the state folder.
pub const KEY_FILE: &str = "device-key";

/// The remembered devices' file name in the state folder.
pub const PAIRED_FILE: &str = "paired-devices.json";

/// The most devices remembered; past it, the one seen longest ago is forgotten.
pub const MAX_PAIRED: usize = 256;

const KEY_HEADER: &str = "skribisto-device-key 1";

/// One write of the state at a time in this process.
static STATE_LOCK: Mutex<()> = Mutex::new(());

fn locked() -> std::sync::MutexGuard<'static, ()> {
    STATE_LOCK.lock().unwrap_or_else(|p| p.into_inner())
}

/// This device's static key pair. The private key is wiped when dropped, and its
/// debug text shows only the public key.
pub struct DeviceKeys {
    private: Zeroizing<[u8; 32]>,
    public: [u8; 32],
}

impl std::fmt::Debug for DeviceKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceKeys")
            .field("public", &hex(&self.public))
            .finish_non_exhaustive()
    }
}

impl DeviceKeys {
    /// A new key pair, kept nowhere.
    pub fn generate() -> Result<Self, LinkError> {
        let builder = snow::Builder::new(crate::handshake::params()?);
        let pair = builder.generate_keypair()?;
        let mut raw_private = Zeroizing::new(pair.private);
        let private: [u8; 32] = raw_private
            .as_slice()
            .try_into()
            .map_err(|_| LinkError::Noise("a private key that is not 32 bytes".into()))?;
        let public: [u8; 32] = pair
            .public
            .as_slice()
            .try_into()
            .map_err(|_| LinkError::Noise("a public key that is not 32 bytes".into()))?;
        raw_private.fill(0);
        Ok(DeviceKeys {
            private: Zeroizing::new(private),
            public,
        })
    }

    /// The key pair kept in `state_dir`, made and kept there on first use.
    pub fn load_or_create(state_dir: &Path) -> Result<Self, LinkError> {
        let _held = locked();
        let path = state_dir.join(KEY_FILE);
        match Self::read(&path) {
            Err(e) if is_not_found(&e) => {
                let keys = Self::generate()?;
                if write_private_new(state_dir, KEY_FILE, keys.to_text().as_bytes())? {
                    return Ok(keys);
                }
                // Another process made the key meanwhile: its key is this device's.
                Self::read(&path)
            }
            other => other,
        }
    }

    /// The key pair in the file at `path`.
    fn read(path: &Path) -> Result<Self, LinkError> {
        // Read in one allocation the size of the file, so no buffer that grew is
        // left behind holding part of the key.
        let bytes = Zeroizing::new(std::fs::read(path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                LinkError::io("reading the key", e)
            } else {
                LinkError::StateUnreadable {
                    path: path.to_path_buf(),
                    why: e.to_string(),
                }
            }
        })?);
        tighten(&path.to_path_buf())?;
        let text = std::str::from_utf8(&bytes).map_err(|_| LinkError::StateUnreadable {
            path: path.to_path_buf(),
            why: "not text".into(),
        })?;
        Self::from_text(text).map_err(|why| LinkError::StateUnreadable {
            path: path.to_path_buf(),
            why: why.to_string(),
        })
    }

    pub fn public(&self) -> &[u8; 32] {
        &self.public
    }

    pub fn public_hex(&self) -> String {
        hex(&self.public)
    }

    pub(crate) fn private(&self) -> &[u8; 32] {
        &self.private
    }

    fn check(private: &[u8], public: &[u8]) -> String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(private);
        hasher.update(public);
        hex(&hasher.finalize().as_bytes()[..16])
    }

    /// The key file's text, written into one buffer made large enough at once: no
    /// copy of the private key is left behind by a buffer that grew.
    fn to_text(&self) -> Zeroizing<String> {
        let mut text = Zeroizing::new(String::with_capacity(256));
        text.push_str(KEY_HEADER);
        text.push_str("\nprivate ");
        crate::hex_into(&mut text, &self.private[..]);
        text.push_str("\npublic ");
        crate::hex_into(&mut text, &self.public);
        text.push_str("\ncheck ");
        text.push_str(&Self::check(&self.private[..], &self.public));
        text.push('\n');
        text
    }

    fn from_text(text: &str) -> Result<Self, &'static str> {
        let mut lines = text.lines();
        if lines.next() != Some(KEY_HEADER) {
            return Err("not a key file of this program");
        }
        let mut field = |name: &str| -> Result<Zeroizing<Vec<u8>>, &'static str> {
            let line = lines.next().ok_or("the file stops short")?;
            let value = line
                .strip_prefix(name)
                .and_then(|rest| rest.strip_prefix(' '))
                .ok_or("a line is not the one expected")?;
            Ok(Zeroizing::new(unhex(value).ok_or("a value is not hex")?))
        };
        let private = field("private")?;
        let public = field("public")?;
        let check = field("check")?;
        let private: [u8; 32] = private
            .as_slice()
            .try_into()
            .map_err(|_| "the private key is not 32 bytes")?;
        let private = Zeroizing::new(private);
        let public: [u8; 32] = public
            .as_slice()
            .try_into()
            .map_err(|_| "the public key is not 32 bytes")?;
        if hex(&check) != Self::check(&private[..], &public) {
            return Err("the keys do not match their check");
        }
        Ok(DeviceKeys { private, public })
    }
}

/// A device this program has exchanged with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedDevice {
    /// Its public key, lower-case hex.
    pub key: String,
    /// The label it last gave.
    pub label: String,
    /// RFC 3339.
    pub first_paired_at: String,
    /// RFC 3339.
    pub last_seen_at: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PairedFile {
    version: u32,
    devices: Vec<PairedDevice>,
}

/// The devices remembered in `state_dir`, the most recently seen first.
pub fn paired_devices(state_dir: &Path) -> Result<Vec<PairedDevice>, LinkError> {
    let _held = locked();
    let mut devices = read_paired(state_dir)?;
    devices.sort_by(|a, b| b.last_seen_at.cmp(&a.last_seen_at).then(a.key.cmp(&b.key)));
    Ok(devices)
}

/// The device of public key `key` (hex), if remembered.
pub fn known(state_dir: &Path, key: &str) -> Result<Option<PairedDevice>, LinkError> {
    let key = key.to_ascii_lowercase();
    let _held = locked();
    Ok(read_paired(state_dir)?.into_iter().find(|d| d.key == key))
}

/// Remember the device of public key `key` under `label`, seen at `now` (RFC 3339):
/// a new one, or one already known, whose label and last sight are brought up to
/// date. Returns how it was remembered before, if it was.
pub fn remember(
    state_dir: &Path,
    key: &str,
    label: &str,
    now: &str,
) -> Result<Option<PairedDevice>, LinkError> {
    let key = key.to_ascii_lowercase();
    let _held = locked();
    let mut devices = read_paired(state_dir)?;
    let before = devices.iter().position(|d| d.key == key);
    let previous = before.map(|i| devices[i].clone());
    match before {
        Some(i) => {
            devices[i].label = label.to_string();
            devices[i].last_seen_at = now.to_string();
        }
        None => devices.push(PairedDevice {
            key,
            label: label.to_string(),
            first_paired_at: now.to_string(),
            last_seen_at: now.to_string(),
        }),
    }
    if devices.len() > MAX_PAIRED {
        devices.sort_by(|a, b| b.last_seen_at.cmp(&a.last_seen_at));
        devices.truncate(MAX_PAIRED);
    }
    write_paired(state_dir, devices)?;
    Ok(previous)
}

/// Forget the device of public key `key`; `false` when it was not remembered.
pub fn forget(state_dir: &Path, key: &str) -> Result<bool, LinkError> {
    let key = key.to_ascii_lowercase();
    let _held = locked();
    let mut devices = read_paired(state_dir)?;
    let before = devices.len();
    devices.retain(|d| d.key != key);
    if devices.len() == before {
        return Ok(false);
    }
    write_paired(state_dir, devices)?;
    Ok(true)
}

/// The list in `state_dir`; empty when there is none. A file that does not read is
/// set aside (see the module note). The caller holds the lock.
fn read_paired(state_dir: &Path) -> Result<Vec<PairedDevice>, LinkError> {
    let path = state_dir.join(PAIRED_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(LinkError::StateUnreadable {
                path,
                why: e.to_string(),
            });
        }
    };
    let parsed = serde_json::from_str::<PairedFile>(&text)
        .map_err(|e| e.to_string())
        .and_then(|file| {
            let good = file.version == 1
                && file.devices.iter().all(|d| {
                    d.key.len() == 64 && unhex(&d.key).is_some() && d.key == d.key.to_lowercase()
                });
            if good {
                Ok(file.devices)
            } else {
                Err("a version or a key this program does not write".to_string())
            }
        });
    match parsed {
        Ok(devices) => Ok(devices),
        Err(why) => {
            let aside = state_dir.join(format!(
                "{PAIRED_FILE}.damaged-{}",
                chrono::Utc::now().format("%Y%m%dT%H%M%S%.f")
            ));
            std::fs::rename(&path, &aside).map_err(|e| {
                LinkError::io(
                    format!(
                        "setting aside the damaged list of devices '{}'",
                        path.display()
                    ),
                    e,
                )
            })?;
            eprintln!(
                "skrib: the list of devices at '{}' does not read ({why}); it is kept at '{}', and the list starts empty",
                path.display(),
                aside.display()
            );
            Ok(Vec::new())
        }
    }
}

fn write_paired(state_dir: &Path, devices: Vec<PairedDevice>) -> Result<(), LinkError> {
    let file = PairedFile {
        version: 1,
        devices,
    };
    let text = serde_json::to_string_pretty(&file)
        .map_err(|e| LinkError::Noise(format!("writing the list of devices: {e}")))?;
    write_private(state_dir, PAIRED_FILE, text.as_bytes())
}

/// Write `bytes` as `state_dir/name`, readable by this user only, in one rename.
fn write_private(state_dir: &Path, name: &str, bytes: &[u8]) -> Result<(), LinkError> {
    make_private_dir(state_dir)?;
    let suffix = hex(&crate::random_bytes::<6>()?);
    let temp = state_dir.join(format!(".{name}.{suffix}.part"));
    let target = state_dir.join(name);
    let written = (|| -> std::io::Result<()> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, &target)
    })();
    if let Err(e) = written {
        // The half-written file is this function's own; it may not exist.
        if let Err(removal) = std::fs::remove_file(&temp)
            && removal.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!(
                "skrib: '{}' could not be removed after a failed write: {removal}",
                temp.display()
            );
        }
        return Err(LinkError::io(format!("writing '{}'", target.display()), e));
    }
    Ok(())
}

/// Write `bytes` as `state_dir/name`, readable by this user only, only where no
/// file of that name is: `false` when one already is (another process made it
/// meanwhile), and nothing is changed.
fn write_private_new(state_dir: &Path, name: &str, bytes: &[u8]) -> Result<bool, LinkError> {
    make_private_dir(state_dir)?;
    let suffix = hex(&crate::random_bytes::<6>()?);
    let temp = state_dir.join(format!(".{name}.{suffix}.part"));
    let target = state_dir.join(name);
    let placed = (|| -> std::io::Result<bool> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        match std::fs::hard_link(&temp, &target) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            // No hard links here. A rename would replace a key another process put
            // in place meanwhile; the file is made where it goes instead, only if
            // none is there (`create_new`, exclusive). A stop half way leaves a
            // key file that does not read, which is refused at the next start,
            // never replaced.
            Err(_) => write_exclusive(&target, bytes),
        }
    })();
    if let Err(removal) = std::fs::remove_file(&temp)
        && removal.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!(
            "skrib: '{}' could not be removed: {removal}",
            temp.display()
        );
    }
    placed.map_err(|e| LinkError::io(format!("writing '{}'", target.display()), e))
}

/// Write `bytes` as a new file at `target`, readable by this user only, only if
/// nothing is there: `false` when something is.
fn write_exclusive(target: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = match options.open(target) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e),
    };
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(true)
}

fn is_not_found(e: &LinkError) -> bool {
    matches!(e, LinkError::Io { source, .. } if source.kind() == std::io::ErrorKind::NotFound)
}

fn make_private_dir(dir: &Path) -> Result<(), LinkError> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(dir)
        .map_err(|e| LinkError::io(format!("making the folder '{}'", dir.display()), e))
}

/// Make the file at `path` readable by this user only, if it is not already.
fn tighten(path: &PathBuf) -> Result<(), LinkError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = std::fs::metadata(path)
            .map_err(|e| LinkError::io(format!("looking at '{}'", path.display()), e))?;
        if meta.permissions().mode() & 0o077 != 0 {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| LinkError::io(format!("making '{}' private", path.display()), e))?;
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_made_once_and_read_back_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        let made = DeviceKeys::load_or_create(&state).unwrap();
        let again = DeviceKeys::load_or_create(&state).unwrap();
        assert_eq!(made.public(), again.public());
        assert_eq!(*made.private(), *again.private());
        assert!(!format!("{made:?}").contains(&hex(&made.private()[..])));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&state.join(KEY_FILE)), 0o600);
            assert_eq!(mode(&state), 0o700);
            std::fs::set_permissions(state.join(KEY_FILE), std::fs::Permissions::from_mode(0o644))
                .unwrap();
            DeviceKeys::load_or_create(&state).unwrap();
            assert_eq!(mode(&state.join(KEY_FILE)), 0o600);
        }
    }

    #[test]
    fn a_damaged_key_file_is_refused_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let made = DeviceKeys::load_or_create(dir.path()).unwrap();
        let path = dir.path().join(KEY_FILE);
        let text = std::fs::read_to_string(&path).unwrap();
        let flipped = text.replacen(&made.public_hex()[..2], "zz", 1);
        for damaged in [
            flipped,
            text.replace("check", "chock"),
            "nothing".to_string(),
        ] {
            std::fs::write(&path, &damaged).unwrap();
            let e = DeviceKeys::load_or_create(dir.path()).unwrap_err();
            assert!(matches!(e, LinkError::StateUnreadable { .. }), "{e}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), damaged);
        }
        // One hex digit changed in the public key: the check tells.
        let public = made.public_hex();
        let other = if public.starts_with('0') { "1" } else { "0" };
        std::fs::write(
            &path,
            text.replacen(&public, &format!("{other}{}", &public[1..]), 1),
        )
        .unwrap();
        assert!(DeviceKeys::load_or_create(dir.path()).is_err());
    }

    #[test]
    fn a_device_is_remembered_brought_up_to_date_and_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let key = "ab".repeat(32);
        assert_eq!(known(dir.path(), &key).unwrap(), None);
        assert_eq!(
            remember(dir.path(), &key, "the laptop", "2026-12-01T10:00:00Z").unwrap(),
            None
        );
        let before = remember(
            dir.path(),
            &key.to_uppercase(),
            "the other computer",
            "2026-12-02T10:00:00Z",
        )
        .unwrap()
        .unwrap();
        assert_eq!(before.label, "the laptop");
        let now = known(dir.path(), &key).unwrap().unwrap();
        assert_eq!(now.label, "the other computer");
        assert_eq!(now.first_paired_at, "2026-12-01T10:00:00Z");
        assert_eq!(now.last_seen_at, "2026-12-02T10:00:00Z");
        let other = "cd".repeat(32);
        remember(dir.path(), &other, "the desk", "2026-12-03T10:00:00Z").unwrap();
        let listed: Vec<_> = paired_devices(dir.path())
            .unwrap()
            .into_iter()
            .map(|d| d.key)
            .collect();
        assert_eq!(listed, vec![other.clone(), key.clone()]);
        assert!(forget(dir.path(), &key).unwrap());
        assert!(!forget(dir.path(), &key).unwrap());
        assert_eq!(known(dir.path(), &key).unwrap(), None);
        assert!(known(dir.path(), &other).unwrap().is_some());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.path().join(PAIRED_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn a_damaged_list_is_set_aside_and_starts_empty() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(PAIRED_FILE), "{ not json").unwrap();
        assert!(paired_devices(dir.path()).unwrap().is_empty());
        let aside: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(&format!("{PAIRED_FILE}.damaged-")))
            .collect();
        assert_eq!(aside.len(), 1);
        assert!(!dir.path().join(PAIRED_FILE).exists());
    }

    #[test]
    fn the_list_keeps_the_devices_seen_last() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..(MAX_PAIRED + 3) {
            let key = format!("{i:064x}");
            remember(
                dir.path(),
                &key,
                "d",
                &format!("2026-01-01T00:00:00.{i:06}Z"),
            )
            .unwrap();
        }
        let listed = paired_devices(dir.path()).unwrap();
        assert_eq!(listed.len(), MAX_PAIRED);
        assert!(listed.iter().all(|d| d.key != format!("{:064x}", 0)));
        assert_eq!(listed[0].key, format!("{:064x}", MAX_PAIRED + 2));
    }

    /// Two processes making the key at once: the one that comes second finds a key
    /// in place, leaves it as it is, and reads it.
    #[test]
    fn a_key_made_meanwhile_by_another_process_is_the_one_kept() {
        let dir = tempfile::tempdir().unwrap();
        let theirs = DeviceKeys::generate().unwrap();
        assert!(write_private_new(dir.path(), KEY_FILE, theirs.to_text().as_bytes()).unwrap());
        let mine = DeviceKeys::generate().unwrap();
        assert!(!write_private_new(dir.path(), KEY_FILE, mine.to_text().as_bytes()).unwrap());
        let kept = DeviceKeys::load_or_create(dir.path()).unwrap();
        assert_eq!(kept.public(), theirs.public());
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".part"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    /// Where hard links cannot be made, the key is still made only where none is:
    /// the second maker finds it and keeps it.
    #[test]
    fn without_hard_links_the_key_is_still_made_exclusively() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join(KEY_FILE);
        let theirs = DeviceKeys::generate().unwrap();
        assert!(write_exclusive(&target, theirs.to_text().as_bytes()).unwrap());
        let mine = DeviceKeys::generate().unwrap();
        assert!(!write_exclusive(&target, mine.to_text().as_bytes()).unwrap());
        assert_eq!(
            DeviceKeys::load_or_create(dir.path()).unwrap().public(),
            theirs.public()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&target).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }
}
