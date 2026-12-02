// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `tips.toml`: which tips this installation has already shown, oldest first.
//!
//! App-global, like `updates.toml`: which tips a writer has met is a fact about
//! the person at this installation, not about a manuscript.
//!
//! ## Why a file of its own rather than a key in `general.toml`
//!
//! Because it is a record, not a preference. A key in `general.toml` is a
//! setting: it can be pinned with `--config`, it is listed by `--dump-config`,
//! and Settings' Reset puts it back. None of those should reach "the tip shown
//! last Tuesday". The switch that turns startup tips off *is* a preference and
//! lives in `general.toml` (`crate::SHOW_TIPS_KEY`); this file holds only what
//! the rotation needs to avoid repeating itself.
//!
//! ## Why the list is ordered, and capped rather than pruned
//!
//! The order is the whole point: when every tip has been seen, the next one is
//! the one shown longest ago, which is the front of the list.
//!
//! A key that is no longer in the catalogue is left where it is. Pruning looks
//! tidy and is a trap: a tip contributed from outside this workspace is absent
//! from the catalogue on any launch its contributor is not loaded, and pruning
//! then would erase its history and show it again as though new. A cap on the
//! length bounds the file instead, and is far above any catalogue this
//! application will ship.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use teksilo::settings::{AppPaths, Migrator, SettingsFile, SettingsFileError, Versioned};

/// Accepted for call-site stability only; `SettingsFile`'s writes are a
/// synchronous locked read-modify-write with no debounce (see the siblings this
/// mirrors).
const SETTINGS_DEBOUNCE: Duration = Duration::from_millis(500);

/// The most keys the file keeps. The oldest are dropped past it.
pub const MAX_SEEN: usize = 512;

/// The tips already shown.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct TipsFile {
    #[serde(default = "default_version")]
    pub version: u32,
    /// Tip keys in the order they were last shown: the first is the one shown
    /// longest ago, the last is the most recent.
    #[serde(default)]
    pub seen: Vec<String>,
}

fn default_version() -> u32 {
    TipsFile::CURRENT_VERSION
}

impl Default for TipsFile {
    fn default() -> Self {
        Self {
            version: Self::CURRENT_VERSION,
            seen: Vec::new(),
        }
    }
}

impl Versioned for TipsFile {
    const CURRENT_VERSION: u32 = 1;
    fn version(&self) -> u32 {
        self.version
    }
    fn set_version(&mut self, v: u32) {
        self.version = v;
    }
}

/// Handle on `tips.toml`. `SettingsFile` is `Clone` and shares live state, so
/// cloning hands out views over the same file.
#[derive(Clone)]
pub struct TipsService {
    file: SettingsFile<TipsFile>,
}

impl TipsService {
    /// Open `tips.toml` under `paths` (cross-process safe).
    pub fn open(paths: &AppPaths) -> Result<Self, SettingsFileError> {
        Self::open_with_delay(paths, SETTINGS_DEBOUNCE)
    }

    pub fn open_with_delay(paths: &AppPaths, _delay: Duration) -> Result<Self, SettingsFileError> {
        let file = SettingsFile::load(paths.config_file("tips"), Migrator::new())?;
        Ok(Self { file })
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn open_at(path: std::path::PathBuf) -> Result<Self, SettingsFileError> {
        let file = SettingsFile::load(path, Migrator::new())?;
        Ok(Self { file })
    }

    /// An in-memory stand-in for a launch with no usable config directory. The
    /// feature still works for the session; it simply starts the rotation again
    /// at the next launch, so the first tip of the catalogue comes back.
    pub fn in_memory_default() -> Self {
        Self {
            file: super::backup_settings_file::in_memory_settings_file("tips", Migrator::new()),
        }
    }

    /// The keys already shown, oldest first.
    pub fn seen(&self) -> Vec<String> {
        self.file.snapshot().seen
    }

    /// Record that `key` was shown just now: it becomes the most recent entry,
    /// wherever it stood before.
    pub fn mark_seen(&self, key: &str) {
        let key = key.to_string();
        let _ = self.file.mutate(|f| {
            f.seen.retain(|k| k != &key);
            f.seen.push(key.clone());
            if f.seen.len() > MAX_SEEN {
                let excess = f.seen.len() - MAX_SEEN;
                f.seen.drain(..excess);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service() -> (TipsService, tempfile::TempDir) {
        let dir = tempfile::tempdir().expect("temp dir");
        let svc = TipsService::open_at(dir.path().join("tips.toml")).expect("open");
        (svc, dir)
    }

    #[test]
    fn a_fresh_install_has_seen_nothing() {
        let (svc, _d) = service();
        assert!(svc.seen().is_empty());
    }

    #[test]
    fn a_tip_shown_again_moves_to_the_end_rather_than_appearing_twice() {
        let (svc, _d) = service();
        svc.mark_seen("a");
        svc.mark_seen("b");
        svc.mark_seen("a");
        assert_eq!(svc.seen(), vec!["b".to_string(), "a".to_string()]);
    }

    #[test]
    fn what_was_seen_survives_a_restart() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("tips.toml");
        {
            let svc = TipsService::open_at(path.clone()).expect("open");
            svc.mark_seen("a");
            svc.mark_seen("b");
        }
        let reopened = TipsService::open_at(path).expect("reopen");
        assert_eq!(reopened.seen(), vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn the_list_is_capped_by_dropping_the_oldest() {
        let (svc, _d) = service();
        for i in 0..(MAX_SEEN + 3) {
            svc.mark_seen(&format!("tip-{i}"));
        }
        let seen = svc.seen();
        assert_eq!(seen.len(), MAX_SEEN);
        assert_eq!(seen.first().map(String::as_str), Some("tip-3"));
        assert_eq!(
            seen.last().map(String::as_str),
            Some(format!("tip-{}", MAX_SEEN + 2).as_str())
        );
    }

    #[test]
    fn the_in_memory_fallback_works_without_a_config_directory() {
        let svc = TipsService::in_memory_default();
        svc.mark_seen("a");
        assert_eq!(svc.seen(), vec!["a".to_string()]);
    }
}
