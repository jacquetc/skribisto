// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Presence files: how a computer says, to the others a sync service carries a
//! project to, that the project is open on it.
//!
//! One small file per computer, **beside** the project and never inside a folder
//! project (an older build would carry it into every backup):
//!
//! ```text
//! Novel.skrib.1a2b3c4d.presence
//! ```
//!
//! The eight hex digits are the installation's device id. The name is not
//! hidden and bears no mark a sync client skips (`~`, `.tmp`, `.part`,
//! `.lock`): the whole point is that it travels. The content is JSON:
//! [`Presence`].
//!
//! Nothing here is a lock. A presence file left by a computer that crashed, or
//! that went to sleep with the project open, cannot be told from a live one by
//! looking once, so no reader may refuse anything because of it. Whether the
//! other computer is still there is judged by whether [`Presence::seen_at`]
//! moves between two looks ([`liveness`]), which needs no agreement between two
//! clocks.
//!
//! The name pattern and the fields are on writers' disks for good.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The extension of a presence file.
pub const EXTENSION: &str = "presence";
/// The version of the content this build writes.
pub const VERSION: u32 = 1;
/// How many hex digits name the device.
pub const DEVICE_LEN: usize = 8;
/// A presence file larger than this is not one of ours and is not read.
pub const MAX_LEN: u64 = 16 * 1024;

/// What a presence file holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Presence {
    /// Content version ([`VERSION`]).
    #[serde(default)]
    pub v: u32,
    /// The installation's device id: [`DEVICE_LEN`] lowercase hex digits.
    pub device: String,
    /// The computer's network name. With `device`, what makes a file this
    /// installation's own: a cloned disk keeps the id and changes the name.
    #[serde(default)]
    pub host: String,
    /// How the writer named this computer (defaults to its network name).
    #[serde(default)]
    pub label: String,
    /// One value per opening of the project.
    #[serde(default)]
    pub session: String,
    /// The application version that wrote it.
    #[serde(default)]
    pub app: String,
    /// When the project was opened there, RFC 3339, UTC.
    #[serde(default)]
    pub opened_at: String,
    /// When that computer last said it was still there, RFC 3339, UTC.
    #[serde(default)]
    pub seen_at: String,
}

impl Presence {
    /// The name to show for the computer: its label, else its network name,
    /// else its device id.
    pub fn display_name(&self) -> &str {
        [&self.label, &self.host, &self.device]
            .into_iter()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .unwrap_or("")
    }

    /// `seen_at` as a moment, when it parses.
    pub fn seen(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        parse(&self.seen_at)
    }

    /// `opened_at` as a moment, when it parses.
    pub fn opened(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        parse(&self.opened_at)
    }
}

fn parse(text: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|t| t.with_timezone(&chrono::Utc))
}

/// Whether `device` is a well-formed device id.
pub fn is_device_id(device: &str) -> bool {
    device.len() == DEVICE_LEN
        && device
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The project a presence file stands beside, as a path whose last component is
/// the project's own name: the file of a single-file project, the root folder of
/// a folder project (whatever inside it `project` names).
///
/// A path named like a folder project's manifest (`project.skrib`) names the
/// folder it is in, whatever is at it, as everywhere else in the program
/// (`crate::canonical_project_path`): a single file a writer called
/// `project.skrib` is that folder's manifest, one that does not read. Nothing
/// at the path is read, so the place is the same whether anything is there yet
/// or not, and finding it never waits on a file a provider holds back.
pub fn anchor(project: &Path) -> PathBuf {
    if project.is_dir() {
        return project.to_path_buf();
    }
    if project.file_name().and_then(|n| n.to_str()) == Some(crate::shape::MANIFEST_NAME) {
        crate::folder_root(&project.to_string_lossy())
    } else {
        project.to_path_buf()
    }
}

/// Where the presence file of `device` for the project at `project` lies.
/// `None` when the project has no name to stand beside, or `device` is not a
/// device id.
pub fn path_for(project: &Path, device: &str) -> Option<PathBuf> {
    if !is_device_id(device) {
        return None;
    }
    let anchor = anchor(project);
    let mut name = anchor.file_name()?.to_os_string();
    name.push(format!(".{device}.{EXTENSION}"));
    Some(anchor.with_file_name(name))
}

/// If `file_name` is a presence file of the project named `project_name`, the
/// device it belongs to.
///
/// The two names are compared in one Unicode normalisation: a folder that
/// crossed a sync client or an HFS+ volume spells an accented project name
/// decomposed, and the presence files beside it either way.
pub fn device_of(file_name: &str, project_name: &str) -> Option<String> {
    let file_name = crate::locate::nfc(file_name);
    let project_name = crate::locate::nfc(project_name);
    let rest = file_name.strip_prefix(&project_name)?.strip_prefix('.')?;
    let device = rest.strip_suffix(EXTENSION)?.strip_suffix('.')?;
    is_device_id(device).then(|| device.to_string())
}

/// Write `presence` as the presence file of its device for `project`.
///
/// Through a temp file of the family sync clients skip, then a rename: another
/// computer never receives half a file.
pub fn write(project: &Path, presence: &Presence) -> std::io::Result<PathBuf> {
    use std::io::Write;

    let path = path_for(project, &presence.device).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "no place for a presence file",
        )
    })?;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let json = serde_json::to_vec_pretty(presence).map_err(std::io::Error::other)?;
    let mut tmp = crate::temp_file_in(dir)?;
    tmp.write_all(&json)?;
    tmp.write_all(b"\n")?;
    tmp.flush()?;
    tmp.persist(&path).map_err(|e| e.error)?;
    Ok(path)
}

/// [`write`], unless a file stands at that place that is not known to be this
/// computer's own: another computer's (one set up from a copy of this one's
/// disk has the same device id, so the same file name, and is told apart by
/// its network name alone, [`is_own`]), or one that cannot be read as a
/// presence at all, which may be another computer's still arriving. It is left
/// as it is, and `Ok(false)` says nothing was written.
pub fn write_own(project: &Path, presence: &Presence) -> std::io::Result<bool> {
    match standing(project, &presence.device) {
        Standing::Nothing => {}
        Standing::Presence(there) if is_own(&there, &presence.device, &presence.host) => {}
        Standing::Presence(_) | Standing::Unreadable => return Ok(false),
    }
    write(project, presence).map(|_| true)
}

/// Remove the presence file of `device` for `project` only if it is the one
/// this computer wrote in the session `session`: it reads as a presence, is
/// `host`'s, and bears that session. Anything else stays: another computer's
/// under the same id, a file that does not read (perhaps one still arriving),
/// and the file a later session of this computer wrote at the same place.
pub fn remove_own(project: &Path, device: &str, host: &str, session: &str) -> std::io::Result<()> {
    match standing(project, device) {
        Standing::Presence(there) if is_own(&there, device, host) && there.session == session => {
            remove(project, device)
        }
        _ => Ok(()),
    }
}

/// What stands at the presence path of `device` for `project`.
enum Standing {
    Nothing,
    Presence(Box<Presence>),
    /// A file is there and is not a presence this build reads.
    Unreadable,
}

fn standing(project: &Path, device: &str) -> Standing {
    let Some(path) = path_for(project, device) else {
        return Standing::Nothing;
    };
    if std::fs::symlink_metadata(&path).is_err() {
        return Standing::Nothing;
    }
    match read(&path) {
        Some(there) => Standing::Presence(Box::new(there)),
        None => Standing::Unreadable,
    }
}

/// Read the presence file at `path`. `None` for anything that is not one: too
/// large, not JSON, no device id, or a device id that is not the one its name
/// bears (a sync service's conflict copy of a presence file is nobody's). A
/// placeholder whose data is not on this computer is not read (reading it makes
/// the system fetch it), and is none either.
pub fn read(path: &Path) -> Option<Presence> {
    let md = std::fs::symlink_metadata(path).ok()?;
    if !md.is_file() || md.len() > MAX_LEN || crate::disk_state::is_dataless(&md) {
        return None;
    }
    let presence: Presence = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    is_device_id(&presence.device).then_some(presence)
}

/// Remove the presence file of `device` for `project`. A file that is not there
/// is no error.
pub fn remove(project: &Path, device: &str) -> std::io::Result<()> {
    let Some(path) = path_for(project, device) else {
        return Ok(());
    };
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Every presence file beside `project`, each read, whoever wrote it. A folder
/// that cannot be listed gives none.
pub fn list(project: &Path) -> Vec<Presence> {
    let anchor = anchor(project);
    let (Some(dir), Some(project_name)) = (
        anchor.parent().map(|p| {
            if p.as_os_str().is_empty() {
                Path::new(".")
            } else {
                p
            }
        }),
        anchor.file_name().and_then(|n| n.to_str()),
    ) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<Presence> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name();
            let device = device_of(name.to_str()?, project_name)?;
            let presence = read(&entry.path())?;
            // The name and the content must agree on whose it is.
            (presence.device == device).then_some(presence)
        })
        .collect();
    found.sort_by(|a, b| a.device.cmp(&b.device));
    found
}

/// Whether a presence is this installation's own: the device id **and** the
/// computer's name both match. A disk cloned onto another machine keeps the id,
/// and must not take the other machine's file for its own and remove it.
pub fn is_own(presence: &Presence, device: &str, host: &str) -> bool {
    presence.device == device && presence.host == host
}

/// How long a presence may go unrefreshed before a first look calls it left
/// behind.
pub const FRESH_FOR: chrono::Duration = chrono::Duration::minutes(15);

/// What a look at another computer's presence says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Liveness {
    /// Its `seen_at` moved since the previous look, or this is the first look
    /// and it is recent: the project is open there.
    Open,
    /// It has not moved and is old: the project was left open there, or that
    /// computer went away without closing it.
    LeftOpen,
}

/// Judge a presence.
///
/// `previous` is the `seen_at` an earlier look at the same device read, when
/// there was one. Movement between two looks is proof whatever the two clocks
/// say. Without it only age is left, measured on this computer's clock against
/// the other's: a presence dated in the future is taken as recent.
pub fn liveness(
    presence: &Presence,
    previous: Option<&str>,
    now: chrono::DateTime<chrono::Utc>,
) -> Liveness {
    if previous.is_some_and(|p| p != presence.seen_at) {
        return Liveness::Open;
    }
    match presence.seen() {
        Some(seen) if now.signed_duration_since(seen) <= FRESH_FOR => Liveness::Open,
        _ => Liveness::LeftOpen,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn presence(device: &str, seen_at: &str) -> Presence {
        Presence {
            v: VERSION,
            device: device.to_string(),
            host: "atelier".to_string(),
            label: "Atelier".to_string(),
            session: "s1".to_string(),
            app: "3.7.0".to_string(),
            opened_at: "2026-12-07T13:02:00Z".to_string(),
            seen_at: seen_at.to_string(),
        }
    }

    #[test]
    fn the_name_stands_beside_the_project_and_reads_back() {
        let project = Path::new("/docs/Novel.skrib");
        let path = path_for(project, "1a2b3c4d").unwrap();
        assert_eq!(path, Path::new("/docs/Novel.skrib.1a2b3c4d.presence"));
        assert_eq!(
            device_of("Novel.skrib.1a2b3c4d.presence", "Novel.skrib").as_deref(),
            Some("1a2b3c4d")
        );
        // A name that crossed a normalisation boundary is the same name.
        assert_eq!(
            device_of("Re\u{301}cit.skrib.1a2b3c4d.presence", "R\u{e9}cit.skrib").as_deref(),
            Some("1a2b3c4d")
        );
        // Another project's, a malformed id, an upper-case id, a conflict copy.
        for name in [
            "Other.skrib.1a2b3c4d.presence",
            "Novel.skrib.1a2b3c4.presence",
            "Novel.skrib.1A2B3C4D.presence",
            "Novel.skrib.1a2b3c4d (conflicted copy).presence",
            "Novel.skrib.1a2b3c4d.presence.tmp",
            "Novel.skrib",
        ] {
            assert_eq!(device_of(name, "Novel.skrib"), None, "{name}");
        }
        assert_eq!(path_for(project, "not-hex!"), None);
    }

    #[test]
    fn another_computer_s_file_under_the_same_id_is_neither_replaced_nor_removed() {
        // A disk cloned onto another machine: same device id, another name.
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Novel.skrib");
        std::fs::write(&project, b"PK\x03\x04").unwrap();
        let theirs = presence("1a2b3c4d", "2026-12-07T13:02:00Z");
        write(&project, &theirs).unwrap();

        let mut ours = theirs.clone();
        ours.host = "bureau".to_string();
        assert!(!write_own(&project, &ours).unwrap(), "left as it is");
        let path = path_for(&project, "1a2b3c4d").unwrap();
        assert_eq!(read(&path), Some(theirs.clone()));
        remove_own(&project, "1a2b3c4d", "bureau", &theirs.session).unwrap();
        assert_eq!(read(&path), Some(theirs));

        // Its own computer replaces it, and removes it in the session that
        // wrote it and no other.
        let mut later = presence("1a2b3c4d", "2026-12-07T13:07:00Z");
        later.host = "atelier".to_string();
        assert!(write_own(&project, &later).unwrap());
        assert_eq!(read(&path), Some(later.clone()));
        remove_own(&project, "1a2b3c4d", "atelier", "an earlier session").unwrap();
        assert!(
            path.exists(),
            "a later session's file is not an earlier one's"
        );
        remove_own(&project, "1a2b3c4d", "atelier", &later.session).unwrap();
        assert!(!path.exists());

        // What stands there unreadable may be another computer's, still
        // arriving: neither replaced nor removed.
        std::fs::write(&path, b"not json").unwrap();
        assert!(!write_own(&project, &ours).unwrap());
        remove_own(&project, "1a2b3c4d", "bureau", &ours.session).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"not json");
    }

    #[test]
    fn written_listed_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Novel.skrib");
        std::fs::write(&project, b"zip").unwrap();
        let mine = presence("1a2b3c4d", "2026-12-07T13:05:00Z");
        let theirs = presence("99999999", "2026-12-07T13:06:00Z");
        write(&project, &mine).unwrap();
        write(&project, &theirs).unwrap();
        // One whose content names another device than its name: nobody's.
        std::fs::write(
            dir.path().join("Novel.skrib.aaaaaaaa.presence"),
            serde_json::to_vec(&theirs).unwrap(),
        )
        .unwrap();
        // Not JSON.
        std::fs::write(dir.path().join("Novel.skrib.bbbbbbbb.presence"), b"x").unwrap();

        assert_eq!(list(&project), vec![mine.clone(), theirs.clone()]);
        // No temp file is left for a sync client to carry.
        let stray: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert!(stray.is_empty(), "{stray:?}");

        remove(&project, "1a2b3c4d").unwrap();
        remove(&project, "1a2b3c4d").unwrap();
        assert_eq!(list(&project), vec![theirs]);
        assert!(is_own(&mine, "1a2b3c4d", "atelier"));
        assert!(!is_own(&mine, "1a2b3c4d", "a-clone"));
    }

    #[test]
    fn a_folder_project_keeps_its_presence_outside_itself() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Novel.skrib");
        std::fs::create_dir(&root).unwrap();
        let manifest = root.join(crate::shape::MANIFEST_NAME);
        std::fs::write(&manifest, b"()").unwrap();
        let expected = dir.path().join("Novel.skrib.1a2b3c4d.presence");
        assert_eq!(path_for(&root, "1a2b3c4d").unwrap(), expected);
        assert_eq!(path_for(&manifest, "1a2b3c4d").unwrap(), expected);
        write(&manifest, &presence("1a2b3c4d", "2026-12-07T13:05:00Z")).unwrap();
        assert!(expected.is_file());
        assert_eq!(list(&root).len(), 1);
        assert_eq!(
            std::fs::read_dir(&root).unwrap().count(),
            1,
            "nothing inside"
        );
    }

    #[test]
    fn movement_proves_it_is_open_and_age_only_suggests() {
        let now = parse("2026-12-07T14:00:00Z").unwrap();
        let fresh = presence("99999999", "2026-12-07T13:50:00Z");
        let old = presence("99999999", "2026-12-07T09:00:00Z");
        assert_eq!(liveness(&fresh, None, now), Liveness::Open);
        assert_eq!(liveness(&old, None, now), Liveness::LeftOpen);
        // The same old stamp seen twice: still left open.
        assert_eq!(liveness(&old, Some(&old.seen_at), now), Liveness::LeftOpen);
        // It moved between two looks: open, however old the other clock says.
        assert_eq!(
            liveness(&old, Some("2026-12-07T08:55:00Z"), now),
            Liveness::Open
        );
        // A clock ahead of ours, and one that cannot be read.
        let ahead = presence("99999999", "2026-12-07T16:00:00Z");
        assert_eq!(liveness(&ahead, None, now), Liveness::Open);
        let unread = presence("99999999", "yesterday");
        assert_eq!(liveness(&unread, None, now), Liveness::LeftOpen);
        assert_eq!(fresh.display_name(), "Atelier");
    }

    /// A project named like a folder's manifest names the folder, whatever is
    /// at it: nothing yet, a manifest, or an archive a writer named so.
    #[test]
    fn a_manifest_name_always_names_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(crate::shape::MANIFEST_NAME);
        let beside = dir.path().with_file_name(format!(
            "{}.1a2b3c4d.presence",
            dir.path().file_name().unwrap().to_string_lossy()
        ));
        assert_eq!(anchor(&path), dir.path(), "nothing there");
        assert_eq!(path_for(&path, "1a2b3c4d").unwrap(), beside);
        let bundle = crate::tests::build_bundle_with_bytes(
            crate::bundle::ShapeTag::Zip,
            std::collections::BTreeMap::new(),
            |_| {},
        );
        crate::zip_io::write_zip(&path, &bundle, &mut || Ok(())).unwrap();
        assert_eq!(anchor(&path), dir.path(), "an archive named so");
        assert_eq!(path_for(&path, "1a2b3c4d").unwrap(), beside);
    }

    /// A presence file whose data is not on this computer is not read, and so
    /// is nobody's; one named like a manifest is not read to place one.
    #[cfg(all(unix, feature = "test-placeholders"))]
    #[test]
    fn a_placeholder_is_never_read() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Novel.skrib");
        let theirs = presence("99999999", "2026-12-07T13:06:00Z");
        let path = write(&project, &theirs).unwrap();
        assert_eq!(list(&project), vec![theirs]);
        let _placeholder = crate::disk_state::pretend_placeholder(&path).unwrap();
        assert_eq!(read(&path), None);
        assert_eq!(list(&project), Vec::new());

        let manifest = dir.path().join("Kept").join(crate::shape::MANIFEST_NAME);
        std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        let made = std::process::Command::new("mkfifo")
            .arg(&manifest)
            .status()
            .unwrap();
        assert!(made.success());
        let _manifest_placeholder = crate::disk_state::pretend_placeholder(&manifest).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let looked = manifest.clone();
        std::thread::spawn(move || {
            let _ = tx.send((anchor(&looked), list(&looked)));
        });
        let (at, listed) = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the placeholder was read");
        assert_eq!(at, dir.path().join("Kept"));
        assert!(listed.is_empty());
    }
}
