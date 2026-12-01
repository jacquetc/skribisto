// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The writer's own themes on disk: a `SettingsFile<ThemesFile>` at
//! `<config_dir>/themes.toml`.
//!
//! App configuration, not backend data, so one implementation and no real/mock
//! seam. Shipped themes are not stored here; they are values in
//! [`crate::themes::builtins`].
//!
//! ## One JSON line per theme
//!
//! The envelope is TOML (a version, a flag, a list of strings); each string is
//! one theme as [`crate::themes::format::entry`] writes it. That is the shape
//! `export_styles.toml` already has, for the same two reasons: TOML's
//! "values before tables" rule makes a record with a map awkward to grow, and
//! a string contains its own damage.
//!
//! **A line that cannot be read is kept, not dropped.** Every write replaces or
//! appends single lines and leaves the others byte for byte as they were, so a
//! theme this build cannot parse (a typo from a hand edit, a line written by a
//! later version) is still there after the next save, for the writer to mend or
//! the later version to read. [`ThemesService::damaged`] counts them so the
//! Themes page can say so. The file this replaces rewrote the whole list from
//! what it had managed to parse, and so deleted a mistyped theme on the next
//! unrelated edit.
//!
//! ## The one-time copy
//!
//! Before this library, distraction-free mode kept its own themes in
//! `distraction_free_themes.toml`. On the first open, each of them is copied
//! here once and [`ThemesFile::imported_distraction_free`] is set. The old
//! file is read and never written: an older build still finds its themes
//! there. A theme made in an older build *afterwards* is not picked up; the
//! Themes page imports the file that build exports.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use teksilo::settings::{
    AppPaths, Migrator, Reloadable, SettingsFile, SettingsFileError, Versioned,
};

use crate::themes::ThemeSpec;
use crate::themes::builtins::{builtin_themes, is_builtin};
use crate::themes::format::{entry, read_entry, read_legacy_entry};

/// The file name, without its extension, of the library.
const FILE: &str = "themes";
/// The file distraction-free mode kept its themes in.
const LEGACY_FILE: &str = "distraction_free_themes";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ThemesFile {
    #[serde(default = "default_version")]
    pub version: u32,
    /// Whether `distraction_free_themes.toml` has been copied in. Set once,
    /// whether or not there was anything to copy.
    #[serde(default)]
    pub imported_distraction_free: bool,
    #[serde(default)]
    pub themes: Vec<String>,
}

fn default_version() -> u32 {
    ThemesFile::CURRENT_VERSION
}

impl Default for ThemesFile {
    fn default() -> Self {
        Self {
            version: Self::CURRENT_VERSION,
            imported_distraction_free: false,
            themes: Vec::new(),
        }
    }
}

impl Versioned for ThemesFile {
    const CURRENT_VERSION: u32 = 1;
    fn version(&self) -> u32 {
        self.version
    }
    fn set_version(&mut self, v: u32) {
        self.version = v;
    }
}

/// v1 is the first version: no steps.
fn migrator() -> Migrator<ThemesFile> {
    Migrator::new()
}

/// The old file's envelope: all this needs of it.
#[derive(Deserialize, Default)]
struct LegacyFile {
    #[serde(default)]
    themes: Vec<String>,
}

/// The writer's themes. `Clone` shares the one live file.
#[derive(Clone)]
pub struct ThemesService {
    file: SettingsFile<ThemesFile>,
}

impl ThemesService {
    /// Open the library of this installation, copying the old
    /// distraction-free themes in if that has not been done.
    pub fn open(paths: &AppPaths) -> Result<Self, SettingsFileError> {
        Self::open_at(
            paths.config_file(FILE),
            Some(paths.config_file(LEGACY_FILE)),
        )
    }

    /// Open at an explicit path. `legacy` is the old distraction-free file to
    /// copy from on the first open, if any.
    pub fn open_at(path: PathBuf, legacy: Option<PathBuf>) -> Result<Self, SettingsFileError> {
        let service = Self {
            file: SettingsFile::load(path, migrator())?,
        };
        // A copy that cannot be written (a read-only config directory) must
        // not cost the writer the library that just loaded: it is tried again
        // at the next launch.
        if let Err(e) = service.copy_distraction_free_themes(legacy.as_deref()) {
            eprintln!("themes: the old distraction-free themes were not copied: {e}");
        }
        Ok(service)
    }

    /// When the config directory cannot be used: a throwaway file, so the app
    /// runs with the shipped themes and forgets the writer's on exit.
    pub fn in_memory_default() -> Self {
        Self {
            file: super::backup_settings_file::in_memory_settings_file("themes", migrator()),
        }
    }

    /// The hook for the shared `SettingsRegistry`, so a hand edit or another
    /// instance's write is read in place. Keep the handle alive.
    pub fn as_reloadable(&self) -> Rc<dyn Reloadable> {
        Rc::new(self.file.clone())
    }

    /// The one-time copy. See the module docs.
    fn copy_distraction_free_themes(&self, legacy: Option<&Path>) -> Result<(), SettingsFileError> {
        if self.file.borrow().imported_distraction_free {
            return Ok(());
        }
        // Three answers, and only two of them close the matter. No old file:
        // there is nothing to copy, now or later. A file that was read: its
        // themes are copied. A file that is there and cannot be read or
        // understood (a sync client holding it, a damaged envelope): nothing
        // is recorded, so the next launch tries again. Recording the copy as
        // done there lost the writer's themes for good over one bad launch.
        let old: Vec<ThemeSpec> = match legacy.filter(|path| path.exists()) {
            None => Vec::new(),
            Some(path) => {
                let file = std::fs::read_to_string(path)
                    .map_err(|e| e.to_string())
                    .and_then(|text| {
                        toml::from_str::<LegacyFile>(&text).map_err(|e| e.to_string())
                    });
                match file {
                    Ok(file) => {
                        let read: Vec<ThemeSpec> = file
                            .themes
                            .iter()
                            .filter_map(|line| read_legacy_entry(line))
                            .collect();
                        let lost = file.themes.len() - read.len();
                        if lost > 0 {
                            eprintln!(
                                "themes: {lost} old distraction-free theme(s) in {} could not be \
                                 read and were not copied",
                                path.display()
                            );
                        }
                        read
                    }
                    Err(e) => {
                        eprintln!(
                            "themes: {} could not be read, the copy of the old \
                             distraction-free themes is put off to the next launch: {e}",
                            path.display()
                        );
                        return Ok(());
                    }
                }
            }
        };
        self.file.mutate(|f| {
            // Asked of the file as `mutate` reads it, not of the copy in
            // memory: another instance may have done the copy since.
            if f.imported_distraction_free {
                return;
            }
            let mut taken = taken_in(f);
            for mut theme in old {
                // The id is kept wherever it can be: the setting that names
                // the theme distraction-free mode uses holds it.
                theme.id = unique_id(&theme.id, &taken);
                taken.insert(theme.id.clone());
                f.themes.push(entry(&theme));
            }
            f.imported_distraction_free = true;
        })
    }

    /// The writer's themes, in the order they were made. A line that cannot
    /// be read is left out (see [`damaged`](Self::damaged)), and so is one
    /// claiming a shipped theme's id, which would otherwise hide it.
    pub fn user_themes(&self) -> Vec<ThemeSpec> {
        let mut seen = HashSet::new();
        self.file
            .borrow()
            .themes
            .iter()
            .filter_map(|line| read_entry(line))
            .filter(|t| !is_builtin(&t.id) && seen.insert(t.id.clone()))
            .collect()
    }

    /// One of the writer's themes.
    pub fn user_theme(&self, id: &str) -> Option<ThemeSpec> {
        self.user_themes().into_iter().find(|t| t.id == id)
    }

    /// How many lines of the file are not themes this build can read.
    pub fn damaged(&self) -> usize {
        self.file
            .borrow()
            .themes
            .iter()
            .filter(|line| read_entry(line).is_none())
            .count()
    }

    /// Every id in use: the shipped themes' and the writer's.
    pub fn taken_ids(&self) -> HashSet<String> {
        builtin_themes()
            .into_iter()
            .map(|t| t.id)
            .chain(self.user_themes().into_iter().map(|t| t.id))
            .collect()
    }

    /// Store `theme` over the line holding its id, or after the last line.
    /// Nothing else in the file is touched. A shipped theme's id is refused
    /// silently: there is no line for it to replace and it must not gain one.
    pub fn upsert(&self, theme: &ThemeSpec) -> Result<(), SettingsFileError> {
        if is_builtin(&theme.id) || theme.id.trim().is_empty() {
            return Ok(());
        }
        let line = entry(theme);
        self.file.mutate(|f| {
            let at = f
                .themes
                .iter()
                .position(|l| read_entry(l).is_some_and(|t| t.id == theme.id));
            match at {
                Some(i) => f.themes[i] = line,
                None => f.themes.push(line),
            }
        })
    }

    /// Change one of the writer's themes where it is stored.
    ///
    /// `change` is handed the theme as the file holds it **when the write
    /// happens**, not as this process last read it. Two instances editing one
    /// theme each change their own field: a whole line built beforehand and
    /// stored over the other's would put back the colour the other had just
    /// changed. Returns the theme as stored, or `None` when there is no such
    /// theme or `change` left it as it was (nothing is written then).
    pub fn edit(
        &self,
        id: &str,
        change: impl FnOnce(&mut ThemeSpec),
    ) -> Result<Option<ThemeSpec>, SettingsFileError> {
        if is_builtin(id) {
            return Ok(None);
        }
        let mut stored = None;
        let mut change = Some(change);
        self.file.mutate(|f| {
            let found = f
                .themes
                .iter()
                .enumerate()
                .find_map(|(i, l)| read_entry(l).filter(|t| t.id == id).map(|t| (i, t)));
            let (Some((at, before)), Some(change)) = (found, change.take()) else {
                return;
            };
            let mut after = before.clone();
            change(&mut after);
            // The id and the origin are not a field's to change.
            after.id = before.id.clone();
            after.builtin = false;
            if after != before {
                f.themes[at] = entry(&after);
                stored = Some(after);
            }
        })?;
        Ok(stored)
    }

    /// Drop the writer's theme with `id`. Nothing else is touched.
    pub fn remove(&self, id: &str) -> Result<(), SettingsFileError> {
        self.file.mutate(|f| {
            f.themes
                .retain(|l| read_entry(l).is_none_or(|t| t.id != id));
        })
    }

    /// Store `themes` as **new** themes of the writer's, each under an id
    /// nothing else has, derived from the id it came with. One write for the
    /// lot. Returns them as stored.
    pub fn add_fresh(&self, themes: Vec<ThemeSpec>) -> Result<Vec<ThemeSpec>, SettingsFileError> {
        let mut stored = Vec::with_capacity(themes.len());
        self.file.mutate(|f| {
            // The ids in the file as `mutate` reads it: a line another
            // instance wrote since this one last looked must not be shadowed
            // by a second line under its id.
            let mut taken = taken_in(f);
            for mut theme in themes {
                theme.builtin = false;
                theme.id = unique_id(&theme.id, &taken);
                taken.insert(theme.id.clone());
                f.themes.push(entry(&theme));
                stored.push(theme);
            }
        })?;
        Ok(stored)
    }
}

/// Every id `file` and the shipped themes hold.
fn taken_in(file: &ThemesFile) -> HashSet<String> {
    builtin_themes()
        .into_iter()
        .map(|t| t.id)
        .chain(
            file.themes
                .iter()
                .filter_map(|line| read_entry(line))
                .map(|t| t.id),
        )
        .collect()
}

/// `preferred` if free, else `preferred-2`, `preferred-3`… An empty id
/// becomes `theme`.
pub fn unique_id(preferred: &str, taken: &HashSet<String>) -> String {
    let base = preferred.trim();
    let base = if base.is_empty() { "theme" } else { base };
    if !taken.contains(base) {
        return base.to_string();
    }
    let mut n = 2u32;
    loop {
        let candidate = format!("{base}-{n}");
        if !taken.contains(&candidate) {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes::{Appearance, Seed};
    use teksilo::tokens::Color;
    use tempfile::tempdir;

    fn svc(dir: &Path) -> ThemesService {
        ThemesService::open_at(dir.join("themes.toml"), None).unwrap()
    }

    fn mine(id: &str) -> ThemeSpec {
        let mut t = ThemeSpec::new(id, "Mine", Appearance::Dark);
        t.source = Some("skribisto.space-opera".into());
        t.seeds.set(Seed::Page, Some(Color::from_hex("#6e6e6e")));
        t
    }

    fn raw(dir: &Path) -> String {
        std::fs::read_to_string(dir.join("themes.toml")).unwrap()
    }

    #[test]
    fn a_theme_round_trips_through_disk() {
        let d = tempdir().unwrap();
        svc(d.path()).upsert(&mine("mine")).unwrap();
        let got = svc(d.path())
            .user_theme("mine")
            .expect("survived the reopen");
        assert_eq!(got, mine("mine"));
    }

    #[test]
    fn upsert_replaces_in_place_and_remove_drops_only_its_theme() {
        let d = tempdir().unwrap();
        let s = svc(d.path());
        for id in ["a", "b", "c"] {
            s.upsert(&mine(id)).unwrap();
        }
        let mut b = mine("b");
        b.name = "Renamed".into();
        s.upsert(&b).unwrap();
        let names: Vec<(String, String)> = s
            .user_themes()
            .into_iter()
            .map(|t| (t.id, t.name))
            .collect();
        assert_eq!(
            names,
            vec![
                ("a".into(), "Mine".into()),
                ("b".into(), "Renamed".into()),
                ("c".into(), "Mine".into())
            ]
        );
        s.remove("a").unwrap();
        let ids: Vec<String> = s.user_themes().into_iter().map(|t| t.id).collect();
        assert_eq!(ids, vec!["b".to_string(), "c".to_string()]);
    }

    /// The defect of the file this replaces: one unrelated edit, and a theme
    /// with a typo in it was gone from the disk.
    #[test]
    fn a_line_that_cannot_be_read_survives_every_kind_of_write() {
        let d = tempdir().unwrap();
        let path = d.path().join("themes.toml");
        let good = entry(&mine("good"));
        std::fs::write(
            &path,
            format!(
                "version = 1\nimported_distraction_free = true\nthemes = [\"{{ not json\", {}]\n",
                serde_json::to_string(&good).unwrap()
            ),
        )
        .unwrap();
        let s = ThemesService::open_at(path, None).unwrap();
        assert_eq!(s.damaged(), 1);
        assert_eq!(s.user_themes().len(), 1, "the readable theme is there");

        s.upsert(&mine("new")).unwrap();
        let mut good = mine("good");
        good.name = "Edited".into();
        s.upsert(&good).unwrap();
        s.add_fresh(vec![mine("new")]).unwrap();
        s.remove("new").unwrap();

        assert_eq!(s.damaged(), 1);
        assert!(raw(d.path()).contains("{ not json"), "{}", raw(d.path()));
        let ids: Vec<String> = s.user_themes().into_iter().map(|t| t.id).collect();
        assert_eq!(ids, vec!["good".to_string(), "new-2".to_string()]);
    }

    #[test]
    fn a_file_cannot_pass_a_theme_off_as_shipped_or_hide_one() {
        let d = tempdir().unwrap();
        let path = d.path().join("themes.toml");
        let mut impostor = mine("paper");
        impostor.name = "Not Paper".into();
        std::fs::write(
            &path,
            format!(
                "version = 1\nimported_distraction_free = true\nthemes = [{}]\n",
                serde_json::to_string(&entry(&impostor)).unwrap()
            ),
        )
        .unwrap();
        let s = ThemesService::open_at(path, None).unwrap();
        assert!(
            s.user_themes().is_empty(),
            "the shipped Paper is not shadowed"
        );
        // And the app never writes such a line itself.
        s.upsert(&impostor).unwrap();
        assert_eq!(s.file.borrow().themes.len(), 1);
    }

    #[test]
    fn new_themes_never_take_an_id_in_use() {
        let d = tempdir().unwrap();
        let s = svc(d.path());
        let stored = s
            .add_fresh(vec![mine("paper"), mine("paper"), mine(""), mine("")])
            .unwrap();
        let ids: Vec<&str> = stored.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["paper-2", "paper-3", "theme", "theme-2"]);
        assert_eq!(s.user_themes().len(), 4);
        assert!(stored.iter().all(|t| !t.builtin));
    }

    fn old_file(dir: &Path, lines: &[&str]) -> PathBuf {
        let path = dir.join("distraction_free_themes.toml");
        let list: Vec<String> = lines
            .iter()
            .map(|l| serde_json::to_string(l).unwrap())
            .collect();
        std::fs::write(
            &path,
            format!("version = 1\nthemes = [{}]\n", list.join(", ")),
        )
        .unwrap();
        path
    }

    const OLD_MINE: &str = r##"{"id":"sepia-copy","name":"My sepia","builtin":false,"source":"sepia","base":"Light","general_background":"#ddd0b8","editor_background":"#f5ead6","editor_text":"#3b3020","widget_text":"#5c4a30","caret_band":""}"##;
    const OLD_CLASH: &str = r##"{"id":"skribisto.dark","name":"Clash","base":"Dark","general_background":"#000000","editor_background":"#111111","editor_text":"#eeeeee","widget_text":"#aaaaaa","caret_band":"#222222"}"##;

    #[test]
    fn the_old_distraction_free_themes_are_copied_once_and_the_old_file_is_left_alone() {
        let d = tempdir().unwrap();
        let old = old_file(d.path(), &[OLD_MINE, "{ broken", OLD_CLASH]);
        let before = std::fs::read_to_string(&old).unwrap();

        let s = ThemesService::open_at(d.path().join("themes.toml"), Some(old.clone())).unwrap();
        let themes = s.user_themes();
        assert_eq!(themes.len(), 2, "the broken line is not a theme");
        // The id the setting holds is kept.
        assert_eq!(themes[0].id, "sepia-copy");
        assert_eq!(themes[0].name, "My sepia");
        assert_eq!(themes[0].appearance, Appearance::Light);
        assert_eq!(
            themes[0].seeds.get(Seed::Page),
            Some(Color::from_hex("#f5ead6"))
        );
        assert_eq!(themes[0].seeds.get(Seed::CaretBand), None);
        // One that would take a shipped theme's id gets its own.
        assert_eq!(themes[1].id, "skribisto.dark-2");
        assert_eq!(std::fs::read_to_string(&old).unwrap(), before);

        // Deleted here, it does not come back on the next launch.
        s.remove("sepia-copy").unwrap();
        let again = ThemesService::open_at(d.path().join("themes.toml"), Some(old)).unwrap();
        let ids: Vec<String> = again.user_themes().into_iter().map(|t| t.id).collect();
        assert_eq!(ids, vec!["skribisto.dark-2".to_string()]);
    }

    /// One launch where the old file cannot be understood must not cost the
    /// writer the themes in it: the copy is put off, not recorded as done.
    #[test]
    fn an_old_file_that_cannot_be_read_is_tried_again_at_the_next_launch() {
        let d = tempdir().unwrap();
        let old = d.path().join("distraction_free_themes.toml");
        std::fs::write(&old, "themes = [ this is not toml").unwrap();
        let s = ThemesService::open_at(d.path().join("themes.toml"), Some(old.clone())).unwrap();
        assert!(s.user_themes().is_empty());
        assert!(!s.file.borrow().imported_distraction_free);

        // The file is whole again (the sync finished, the typo was fixed).
        old_file(d.path(), &[OLD_MINE]);
        let again = ThemesService::open_at(d.path().join("themes.toml"), Some(old)).unwrap();
        let ids: Vec<String> = again.user_themes().into_iter().map(|t| t.id).collect();
        assert_eq!(ids, vec!["sepia-copy".to_string()]);
        assert!(again.file.borrow().imported_distraction_free);
    }

    /// An edit changes its own field of the theme as the file holds it, so
    /// what another instance stored since is kept.
    #[test]
    fn an_edit_changes_one_field_of_the_theme_as_stored() {
        let d = tempdir().unwrap();
        let a = svc(d.path());
        a.upsert(&mine("mine")).unwrap();
        // A second instance, which has the theme as it was.
        let b = svc(d.path());
        let ink = Color::from_hex("#f1f1f1");
        let page = Color::from_hex("#202020");
        a.edit("mine", |t| t.seeds.set(Seed::Ink, Some(ink)))
            .unwrap();
        let stored = b
            .edit("mine", |t| t.seeds.set(Seed::Page, Some(page)))
            .unwrap()
            .expect("a change");
        assert_eq!(
            stored.seeds.get(Seed::Ink),
            Some(ink),
            "the other's colour is kept"
        );
        assert_eq!(stored.seeds.get(Seed::Page), Some(page));

        // No change, no theme, a shipped theme: nothing is written.
        let before = raw(d.path());
        assert_eq!(b.edit("mine", |_| {}).unwrap(), None);
        assert_eq!(b.edit("nobody", |t| t.name = "x".into()).unwrap(), None);
        assert_eq!(
            b.edit("skribisto.dark", |t| t.name = "x".into()).unwrap(),
            None
        );
        // Nor can an edit move a theme to another id.
        let kept = b.edit("mine", |t| t.id = "skribisto.dark".into()).unwrap();
        assert_eq!(kept, None);
        assert_eq!(raw(d.path()), before);
    }

    #[test]
    fn with_no_old_file_the_copy_is_still_marked_done() {
        let d = tempdir().unwrap();
        let missing = d.path().join("distraction_free_themes.toml");
        let s =
            ThemesService::open_at(d.path().join("themes.toml"), Some(missing.clone())).unwrap();
        assert!(s.user_themes().is_empty());
        assert!(raw(d.path()).contains("imported_distraction_free = true"));
        // A file appearing later is not read: the copy happens once.
        old_file(d.path(), &[OLD_MINE]);
        let again = ThemesService::open_at(d.path().join("themes.toml"), Some(missing)).unwrap();
        assert!(again.user_themes().is_empty());
    }

    #[test]
    fn unique_id_counts_up_from_two() {
        let taken: HashSet<String> = ["a", "a-2"].into_iter().map(String::from).collect();
        assert_eq!(unique_id("b", &taken), "b");
        assert_eq!(unique_id("a", &taken), "a-3");
        assert_eq!(unique_id("  ", &taken), "theme");
    }
}
