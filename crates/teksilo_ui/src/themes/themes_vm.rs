// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `ThemesViewModel`: the theme library, what the interface is painted with,
//! and the way a change reaches every open window.
//!
//! **Process-wide** (Tier 1). A theme outlives any project, the Settings page
//! and distraction-free mode's own picker must read one library, and the
//! launch code needs it before any window exists. Created once in `run()`,
//! shared by `.clone()`, registered as `app_state`.
//!
//! ## It holds the choice, but does not persist it
//!
//! Which theme fills the light slot, which the dark one, and whether the
//! desktop decides between them are three ordinary settings
//! (`ui.theme_mode`, `ui.light_theme`, `ui.dark_theme`), written through
//! `SettingsViewModel` like every other. This view-model keeps a **copy** of
//! the three ([`Choice`]), seeded from the file at launch and updated by the
//! same calls that write the settings, because two of its callers cannot ask
//! the settings store: the launch code runs before the store's live handle
//! exists, and teksilo's native-theme factory is a plain closure called
//! whenever the desktop turns light or dark. A second store handle opened
//! here would have signals of its own that the Settings page never sees.
//!
//! ## How a change reaches the screen
//!
//! Setting a theme takes an `EventContext`, and the moments a theme changes
//! mostly have none: a colour picker's `on_close` is a bare `Fn()`, and a file
//! reload has no widget at all. So nothing here applies a theme directly.
//! [`request_apply`](ThemesViewModel::request_apply) posts [`ApplyThemes`]
//! to the event loop, and the app's one `on_external_with_ctx` handler calls
//! [`apply`](ThemesViewModel::apply) with a context. One route, whoever asked.
//!
//! Distraction-free mode is not applied from here. Its palette is a theme
//! override on the surface's subtree, which reads
//! [`distraction_free_colors`](ThemesViewModel::distraction_free_colors) at
//! paint time and is marked dirty by [`changed_signal`](ThemesViewModel::changed_signal).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use teksilo::app::AppEventProxy;
use teksilo::prelude::*;
use teksilo::settings::{Reloadable, SettingsFileError, SettingsRegistry};
use teksilo::tokens::{Color, ColorTokens};

use super::builtins::{self, builtin_themes, default_for};
use super::format::{self, Notice, ReadError};
use super::paint::{self, Painted};
use super::spec::{Appearance, Seed, ThemeSpec};
use crate::models::ThemesService;
use crate::style::AppStyle;
use crate::{THEME_MODE_DARK, THEME_MODE_LIGHT, THEME_MODE_SYSTEM};

/// Posted to the event loop to say "paint the interface again from the
/// library and the choice". Carries nothing: the handler reads both.
#[derive(Debug, Clone, Copy)]
pub struct ApplyThemes;

/// The three answers that decide the interface's theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// `"light"`, `"dark"` or `"system"`.
    pub mode: String,
    /// The id of the theme used when the interface is light.
    pub light: String,
    /// The id of the theme used when the interface is dark.
    pub dark: String,
}

impl Default for Choice {
    fn default() -> Self {
        Choice {
            mode: crate::THEME_MODE_DEFAULT.to_string(),
            light: builtins::LIGHT_ID.to_string(),
            dark: builtins::DARK_ID.to_string(),
        }
    }
}

impl Choice {
    pub fn slot(&self, appearance: Appearance) -> &str {
        match appearance {
            Appearance::Light => &self.light,
            Appearance::Dark => &self.dark,
        }
    }
}

/// Why one file gave nothing on import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportFailure {
    /// The file could not be read from disk.
    Unreadable,
    /// It was read and is not a theme file this build can use.
    Format(ReadError),
}

/// What an import did, for the page to say.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImportSummary {
    /// The themes now in the library, as stored.
    pub added: Vec<ThemeSpec>,
    /// Names that were taken: `(as in the file, as stored)`.
    pub renamed: Vec<(String, String)>,
    /// What the files said that was not taken as written.
    pub notices: Vec<Notice>,
    /// The files that gave nothing, each with its reason.
    pub failed: Vec<(PathBuf, ImportFailure)>,
    /// The library could not be written. Nothing was added.
    pub not_saved: bool,
}

/// Why an export wrote nothing, or stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportFailure {
    /// No theme has that id any more.
    NoSuchTheme,
    /// There is no theme of the writer's to export.
    NothingToExport,
    /// The file could not be written.
    NotWritten(PathBuf),
}

#[derive(Clone)]
pub struct ThemesViewModel {
    inner: Rc<Inner>,
}

struct Inner {
    service: ThemesService,
    /// The design language of this run. Fixed for the life of the process.
    style: AppStyle,
    /// Bumped on every change to the library.
    changed: Signal<u64>,
    /// Bumped when the mode or a slot changes.
    choice_changed: Signal<u64>,
    choice: RefCell<Choice>,
    /// Painted themes by id, emptied on every change to the library. The
    /// native-theme factory and the distraction-free override both ask on
    /// every window and every paint.
    painted: RefCell<HashMap<String, Rc<Painted>>>,
    distraction_free: RefCell<HashMap<String, Rc<ColorTokens>>>,
    /// The way to the event loop. `None` in tests and before the loop runs.
    proxy: RefCell<Option<AppEventProxy>>,
    /// Keeps the registration with the settings watcher alive (it holds only
    /// a `Weak`). `None` until [`ThemesViewModel::watch_file`].
    reload: RefCell<Option<Rc<dyn Reloadable>>>,
}

/// What the settings watcher calls when `themes.toml` changes on disk: read
/// the file again, and if it really changed, repaint from it.
///
/// A wrapper because the file's own `Reloadable` only refreshes the file's
/// in-memory copy, and nothing here is bound to that copy: what was painted
/// from it is cached, and the interface has to be asked to repaint.
struct LibraryReload {
    file: Rc<dyn Reloadable>,
    /// `Weak`: the view-model holds this handle.
    library: std::rc::Weak<Inner>,
}

impl Reloadable for LibraryReload {
    fn path(&self) -> &Path {
        self.file.path()
    }

    fn reload_from_disk(&self) -> Result<bool, SettingsFileError> {
        let changed = self.file.reload_from_disk()?;
        if changed && let Some(inner) = self.library.upgrade() {
            ThemesViewModel { inner }.stored();
        }
        Ok(changed)
    }
}

impl ThemesViewModel {
    pub fn new(service: ThemesService, style: AppStyle, choice: Choice) -> Self {
        Self {
            inner: Rc::new(Inner {
                service,
                style,
                changed: Signal::new(0),
                choice_changed: Signal::new(0),
                choice: RefCell::new(choice),
                painted: RefCell::new(HashMap::new()),
                distraction_free: RefCell::new(HashMap::new()),
                proxy: RefCell::new(None),
                reload: RefCell::new(None),
            }),
        }
    }

    /// A library holding only the shipped themes, written nowhere: what a
    /// window gets when the process registered none (a headless test, a tree
    /// built outside `run`).
    pub fn detached() -> Self {
        Self::new(
            ThemesService::in_memory_default(),
            crate::style::active(),
            Choice::default(),
        )
    }

    /// Hand over the way to the event loop, once it runs.
    pub fn set_proxy(&self, proxy: AppEventProxy) {
        *self.inner.proxy.borrow_mut() = Some(proxy);
    }

    /// Have the settings watcher tell this library when `themes.toml` changes
    /// on disk (a hand edit, another instance), so an edit made in a text
    /// editor is on screen as it is saved. Registers once however many
    /// windows ask.
    pub fn watch_file(&self, registry: &SettingsRegistry) {
        if self.inner.reload.borrow().is_some() {
            return;
        }
        let handle: Rc<dyn Reloadable> = Rc::new(LibraryReload {
            file: self.inner.service.as_reloadable(),
            library: Rc::downgrade(&self.inner),
        });
        *self.inner.reload.borrow_mut() = Some(registry.register(handle));
    }

    /// Bumped whenever the library changes: a list, a preview or the
    /// distraction-free surface binds it to follow.
    pub fn changed_signal(&self) -> Signal<u64> {
        self.inner.changed.clone()
    }

    /// Forget what was painted and tell whoever follows the library. Also
    /// what a reload of the file from outside calls.
    pub fn library_changed(&self) {
        self.inner.painted.borrow_mut().clear();
        self.inner.distraction_free.borrow_mut().clear();
        let c = &self.inner.changed;
        c.set(c.get().wrapping_add(1));
    }

    // ── the library ─────────────────────────────────────────────────────

    pub fn builtin_themes(&self) -> Vec<ThemeSpec> {
        builtin_themes()
    }

    pub fn user_themes(&self) -> Vec<ThemeSpec> {
        self.inner.service.user_themes()
    }

    /// The shipped themes, then the writer's: the order of every list.
    pub fn all_themes(&self) -> Vec<ThemeSpec> {
        let mut all = builtin_themes();
        all.extend(self.inner.service.user_themes());
        all
    }

    /// The themes an interface slot can hold.
    pub fn themes_for(&self, appearance: Appearance) -> Vec<ThemeSpec> {
        self.all_themes()
            .into_iter()
            .filter(|t| t.appearance == appearance)
            .collect()
    }

    pub fn theme(&self, id: &str) -> Option<ThemeSpec> {
        builtins::builtin(id).or_else(|| self.inner.service.user_theme(id))
    }

    /// How many lines of the library file could not be read.
    pub fn damaged(&self) -> usize {
        self.inner.service.damaged()
    }

    // ── the choice ──────────────────────────────────────────────────────

    pub fn choice(&self) -> Choice {
        self.inner.choice.borrow().clone()
    }

    /// Record the mode. Persisting it is `SettingsViewModel`'s part; putting
    /// it on screen is [`request_apply`](Self::request_apply)'s.
    pub fn set_mode(&self, mode: &str) {
        if !crate::THEME_MODES.contains(&mode) || self.inner.choice.borrow().mode == mode {
            return;
        }
        self.inner.choice.borrow_mut().mode = mode.to_string();
        self.choice_moved();
    }

    /// Bumped whenever the mode or a slot changes: what the pickers follow.
    ///
    /// The pickers read the choice from here and not from the settings store,
    /// whose `signal()` writes a key that was absent: an install that never
    /// recorded a mode would be handed "System" by merely opening Settings.
    pub fn choice_signal(&self) -> Signal<u64> {
        self.inner.choice_changed.clone()
    }

    fn choice_moved(&self) {
        let c = &self.inner.choice_changed;
        c.set(c.get().wrapping_add(1));
    }

    /// Record which theme fills a slot.
    pub fn set_slot(&self, appearance: Appearance, id: &str) {
        {
            let mut choice = self.inner.choice.borrow_mut();
            let slot = match appearance {
                Appearance::Light => &mut choice.light,
                Appearance::Dark => &mut choice.dark,
            };
            if slot == id {
                return;
            }
            *slot = id.to_string();
        }
        self.choice_moved();
    }

    /// Whether a slot names `id`, whether or not the theme can fill it.
    fn names_slot(&self, id: &str) -> bool {
        let choice = self.inner.choice.borrow();
        choice.light == id || choice.dark == id
    }

    /// The theme the interface uses when it is light, or dark: the slot's
    /// own, or the shipped default when the slot names a theme that is gone,
    /// or one of the other appearance (a hand-edited setting; a dark theme in
    /// the light slot would defeat following the desktop).
    pub fn interface_spec(&self, appearance: Appearance) -> ThemeSpec {
        let id = self.inner.choice.borrow().slot(appearance).to_string();
        self.theme(&id)
            .filter(|t| t.appearance == appearance)
            .unwrap_or_else(|| default_for(appearance))
    }

    /// `spec`, painted for the interface. Cached by id until the library
    /// changes.
    pub fn painted(&self, spec: &ThemeSpec) -> Rc<Painted> {
        if let Some(hit) = self.inner.painted.borrow().get(&spec.id) {
            return hit.clone();
        }
        let painted = Rc::new(paint::paint(spec, self.inner.style));
        self.inner
            .painted
            .borrow_mut()
            .insert(spec.id.clone(), painted.clone());
        painted
    }

    /// The teksilo theme of the interface when it is dark, or light.
    pub fn interface_theme(&self, dark: bool) -> Theme {
        let appearance = if dark {
            Appearance::Dark
        } else {
            Appearance::Light
        };
        self.painted(&self.interface_spec(appearance)).theme.clone()
    }

    /// The theme a launch starts in, given what the desktop prefers and the
    /// light or dark state last on screen (the fallback of an installation
    /// that has never recorded a mode).
    pub fn launch_theme(&self, mode: Option<&str>, last_dark: bool, system_dark: bool) -> Theme {
        match mode {
            Some(THEME_MODE_LIGHT) => self.interface_theme(false),
            Some(THEME_MODE_DARK) => self.interface_theme(true),
            // Stamped as teksilo stamps a theme it resolved from the desktop,
            // so the live theme says by itself that the desktop decides.
            Some(THEME_MODE_SYSTEM) => self
                .interface_theme(system_dark)
                .with_id(crate::SYSTEM_THEME_ID),
            _ => self.interface_theme(last_dark),
        }
    }

    /// Whether `id` fills the light slot, the dark slot (as the interface
    /// would really use it, see [`interface_spec`](Self::interface_spec)).
    pub fn fills(&self, id: &str) -> (bool, bool) {
        (
            self.interface_spec(Appearance::Light).id == id,
            self.interface_spec(Appearance::Dark).id == id,
        )
    }

    // ── distraction-free ────────────────────────────────────────────────

    /// The theme distraction-free mode paints with for the stored `id`:
    /// always something, so a theme that was deleted, or one a synced
    /// configuration names and this machine never had, leaves a painted
    /// surface.
    pub fn distraction_free_spec(&self, id: &str) -> ThemeSpec {
        self.theme(id)
            .or_else(|| builtins::builtin(builtins::DISTRACTION_FREE_DEFAULT_ID))
            .unwrap_or_else(|| default_for(Appearance::Light))
    }

    /// The palette of the distraction-free surface for the stored `id`, and
    /// whether it is a dark one. Cached until the library changes: the
    /// surface's theme override asks on every paint.
    pub fn distraction_free_colors(&self, id: &str) -> (bool, Rc<ColorTokens>) {
        let spec = self.distraction_free_spec(id);
        let dark = spec.appearance.is_dark();
        if let Some(hit) = self.inner.distraction_free.borrow().get(&spec.id) {
            return (dark, hit.clone());
        }
        let colors = Rc::new(paint::distraction_free_colors(&spec, self.inner.style));
        self.inner
            .distraction_free
            .borrow_mut()
            .insert(spec.id.clone(), colors.clone());
        (dark, colors)
    }

    // ── putting it on screen ────────────────────────────────────────────

    /// Ask for the interface to be painted again from the library and the
    /// choice. Safe from anywhere on the UI thread; a no-op with no event
    /// loop (tests).
    pub fn request_apply(&self) {
        if let Some(proxy) = self.inner.proxy.borrow().as_ref() {
            proxy.send_external(ApplyThemes);
        }
    }

    /// Paint the interface from the library and the choice. Called by the
    /// app's external-event handler in answer to [`ApplyThemes`].
    ///
    /// Under *System*, the theme is set and the desktop is then asked again in
    /// the same turn. Teksilo 0.30.0 does nothing when asked to follow a
    /// desktop that reads as it did last time, so asking alone would leave an
    /// edited theme off the screen; setting a theme first makes it forget
    /// what it had applied. Both requests are served before the next paint,
    /// theme then follow, so the theme set here is never seen. The teksilo
    /// that follows 0.30.0 resolves again when asked, and the first call can
    /// then go (see the project guide's list for the next teksilo release).
    pub fn apply(&self, ctx: &mut EventContext) {
        let mode = self.inner.choice.borrow().mode.clone();
        match mode.as_str() {
            THEME_MODE_LIGHT => ctx.set_theme(self.interface_theme(false)),
            THEME_MODE_DARK => ctx.set_theme(self.interface_theme(true)),
            _ => {
                // Stamped as teksilo stamps what it resolves from the desktop,
                // so the effect that mirrors the live theme into the settings
                // never reads this passing theme as a choice of Light.
                ctx.set_theme(self.interface_theme(false).with_id(crate::SYSTEM_THEME_ID));
                ctx.follow_system_theme();
            }
        }
    }

    // ── changing the library ────────────────────────────────────────────

    /// The whole library may have changed (a reload from disk): tell every
    /// list and repaint.
    fn stored(&self) {
        self.library_changed();
        self.request_apply();
    }

    /// The themes `ids` changed, arrived or went. Every list is told; the
    /// interface is repainted only when one of them is in a slot. Repainting
    /// marks every widget of every window, and a theme being edited is
    /// usually not the one being worn.
    fn stored_themes<'a>(&self, ids: impl IntoIterator<Item = &'a str>) {
        let worn = ids.into_iter().any(|id| self.names_slot(id));
        self.library_changed();
        if worn {
            self.request_apply();
        }
    }

    /// Copy any theme into a new one of the writer's, named after the one it
    /// came from (as shown, so a copy of a shipped theme starts out in the
    /// writer's language) with `copy_suffix` after it.
    pub fn duplicate(&self, original: &ThemeSpec, copy_suffix: &str) -> Option<ThemeSpec> {
        let mut copy = original.clone();
        copy.builtin = false;
        copy.source = Some(original.id.clone());
        let shown = original.display_name().resolve_now();
        copy.name = unique_name(&format!("{shown} {copy_suffix}"), &self.taken_names());
        // A shipped theme's id is namespaced; a copy's is the writer's own.
        let stem = original
            .id
            .strip_prefix("skribisto.")
            .unwrap_or(&original.id);
        copy.id = format!("{stem}-copy");
        let stored = self.inner.service.add_fresh(vec![copy]).ok()?.pop()?;
        self.stored_themes([stored.id.as_str()]);
        Some(stored)
    }

    /// Save an edit to one of the writer's themes. `false` when the library
    /// could not be written.
    pub fn update(&self, theme: &ThemeSpec) -> bool {
        if theme.builtin || builtins::is_builtin(&theme.id) {
            return false;
        }
        let saved = self.inner.service.upsert(theme).is_ok();
        if saved {
            self.stored_themes([theme.id.as_str()]);
        }
        saved
    }

    /// Set one colour of one of the writer's themes, or with `None` hand it
    /// back to be worked out from the others. `false` when nothing changed:
    /// the theme is shipped or gone, the colour is what it already was, or the
    /// library could not be written.
    pub fn set_seed(&self, id: &str, seed: Seed, color: Option<Color>) -> bool {
        let changed = self.edit(id, |theme| theme.seeds.set(seed, color));
        if changed {
            self.stored_themes([id]);
        }
        changed
    }

    /// Rename one of the writer's themes. An empty name is refused: a theme
    /// with no name is a blank row in every list it appears in.
    ///
    /// The lists are told and nothing is repainted: a name is no colour, and
    /// the name field calls this on every letter.
    pub fn rename(&self, id: &str, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let changed = self.edit(id, |theme| theme.name = name.to_string());
        if changed {
            self.library_changed();
        }
        changed
    }

    /// Say whether one of the writer's themes is a light or a dark one.
    pub fn set_appearance(&self, id: &str, appearance: Appearance) -> bool {
        let changed = self.edit(id, |theme| theme.appearance = appearance);
        if changed {
            self.stored_themes([id]);
        }
        changed
    }

    /// One field of one of the writer's themes, changed where it is stored
    /// (see `ThemesService::edit`). `false` when nothing changed or the
    /// library could not be written.
    fn edit(&self, id: &str, change: impl FnOnce(&mut ThemeSpec)) -> bool {
        matches!(self.inner.service.edit(id, change), Ok(Some(_)))
    }

    /// Delete one of the writer's themes.
    ///
    /// A slot or the distraction-free setting naming it is left as it is:
    /// each falls back to a shipped theme while the id names nothing, and a
    /// theme deleted by accident and imported again under its old id is in
    /// use again without the writer choosing it twice.
    pub fn remove(&self, id: &str) -> bool {
        let removed = self.inner.service.remove(id).is_ok();
        if removed {
            self.stored_themes([id]);
        }
        removed
    }

    fn taken_names(&self) -> HashSet<String> {
        self.all_themes()
            .into_iter()
            .flat_map(|t| {
                let shown = t.display_name().resolve_now();
                [t.name, shown]
            })
            .map(|n| n.to_lowercase())
            .collect()
    }

    /// Read `paths`, each a theme file holding one theme or several, and add
    /// every theme found as a new one of the writer's.
    ///
    /// A theme always arrives as a **new** theme: its id is never trusted to
    /// mean "replace mine", and a name already in the library gets a number
    /// after it. `untitled` names a theme whose file gave it no name.
    pub fn import_files(&self, paths: &[PathBuf], untitled: &str) -> ImportSummary {
        let mut summary = ImportSummary::default();
        let mut incoming: Vec<ThemeSpec> = Vec::new();
        for path in paths {
            let Ok(text) = std::fs::read_to_string(path) else {
                summary
                    .failed
                    .push((path.clone(), ImportFailure::Unreadable));
                continue;
            };
            match format::read_document(&text) {
                Ok(read) => {
                    incoming.extend(read.themes);
                    summary.notices.extend(read.notices);
                }
                Err(e) => summary
                    .failed
                    .push((path.clone(), ImportFailure::Format(e))),
            }
        }
        if incoming.is_empty() {
            return summary;
        }
        let mut names = self.taken_names();
        for theme in &mut incoming {
            let wanted = if theme.name.trim().is_empty() {
                untitled.to_string()
            } else {
                theme.name.clone()
            };
            let name = unique_name(&wanted, &names);
            if name != wanted {
                summary.renamed.push((wanted, name.clone()));
            }
            names.insert(name.to_lowercase());
            theme.name = name;
            // Where it came from is this machine's business, not the file's:
            // the id a file names as its source may be another theme here.
            theme.source = None;
            if theme.id.is_empty() {
                theme.id = skrib_format::slug::slugify(&theme.name);
            }
        }
        match self.inner.service.add_fresh(incoming) {
            Ok(stored) => {
                // An imported theme keeps its id where it is free, so one
                // deleted by accident and imported again is back in its slot.
                self.stored_themes(stored.iter().map(|t| t.id.as_str()));
                summary.added = stored;
            }
            Err(_) => summary.not_saved = true,
        }
        summary
    }

    /// Write the theme `id`, shipped or not, to `path`. `shown_name` is the
    /// name on screen, so a shipped theme is exported under the name the
    /// writer knows it by.
    pub fn export_one(&self, path: &Path, id: &str, shown_name: &str) -> Result<(), ExportFailure> {
        let mut theme = self.theme(id).ok_or(ExportFailure::NoSuchTheme)?;
        theme.name = shown_name.to_string();
        std::fs::write(path, format::write_document(&[theme]))
            .map_err(|_| ExportFailure::NotWritten(path.to_path_buf()))
    }

    /// Write every theme of the writer's into `dir`, one file each, named
    /// after the theme. Returns how many. One file per theme so the folder
    /// can be edited, pruned and imported back, like exported templates.
    pub fn export_all(&self, dir: &Path) -> Result<usize, ExportFailure> {
        let themes = self.user_themes();
        if themes.is_empty() {
            return Err(ExportFailure::NothingToExport);
        }
        // Nothing in the folder is written over: the writer chose a folder,
        // not which files to lose. Asked of the file system as each file is
        // made, not worked out from a listing: a listing can fail where a
        // write succeeds, and `Dusk.json` and `dusk.json` are one file on a
        // disk that does not tell the case of a name.
        let mut used = HashSet::new();
        for theme in &themes {
            let text = format::write_document(std::slice::from_ref(theme));
            let slug = skrib_format::slug::slugify(&theme.name);
            loop {
                let stem = unique_stem(&slug, &mut used);
                let path = dir.join(format!("{stem}.json"));
                let made = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path);
                match made {
                    Ok(mut file) => {
                        use std::io::Write as _;
                        file.write_all(text.as_bytes())
                            .map_err(|_| ExportFailure::NotWritten(path))?;
                        break;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(_) => return Err(ExportFailure::NotWritten(path)),
                }
            }
        }
        Ok(themes.len())
    }
}

/// `name` if no theme is called that (whatever the case), else `name (2)`,
/// `name (3)`… as imported templates are numbered.
pub fn unique_name(name: &str, taken_lowercase: &HashSet<String>) -> String {
    let name = name.trim();
    if !taken_lowercase.contains(&name.to_lowercase()) {
        return name.to_string();
    }
    let mut n = 2u32;
    loop {
        let candidate = format!("{name} ({n})");
        if !taken_lowercase.contains(&candidate.to_lowercase()) {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

/// The first free `base`, `base-2`, `base-3`… for a file stem. A name of
/// nothing but punctuation slugs to nothing, which would write a hidden
/// `.json`; `theme` stands in.
fn unique_stem(base: &str, used: &mut HashSet<String>) -> String {
    let base = if base.is_empty() { "theme" } else { base };
    if used.insert(base.to_string()) {
        return base.to_string();
    }
    let mut n = 2u32;
    loop {
        let candidate = format!("{base}-{n}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes::builtins::{DARK_ID, LIGHT_ID, SPACE_OPERA_ID};
    use tempfile::tempdir;

    fn vm(dir: &Path) -> ThemesViewModel {
        ThemesViewModel::new(
            ThemesService::open_at(dir.join("themes.toml"), None).unwrap(),
            AppStyle::IntUi,
            Choice::default(),
        )
    }

    fn shipped(id: &str) -> ThemeSpec {
        builtins::builtin(id).unwrap_or_else(|| panic!("{id} is shipped"))
    }

    #[test]
    fn a_colour_is_set_and_handed_back() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let copy = vm.duplicate(&shipped(DARK_ID), "copy").unwrap();
        let before = vm.changed_signal().get();
        let red = Color::from_hex("#aa0000");
        assert!(vm.set_seed(&copy.id, Seed::Accent, Some(red)));
        assert_eq!(
            vm.theme(&copy.id).unwrap().seeds.get(Seed::Accent),
            Some(red)
        );
        assert!(
            !vm.set_seed(&copy.id, Seed::Accent, Some(red)),
            "the same colour again is no change"
        );
        assert!(vm.set_seed(&copy.id, Seed::Accent, None));
        assert!(vm.theme(&copy.id).unwrap().seeds.is_empty());
        assert_eq!(vm.changed_signal().get(), before + 2);
        assert!(
            !vm.set_seed(DARK_ID, Seed::Accent, Some(red)),
            "a shipped theme is not edited"
        );
    }

    #[test]
    fn the_choice_signal_moves_only_on_a_real_change() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let at = vm.choice_signal().get();
        let mode = vm.choice().mode;
        vm.set_mode(&mode);
        vm.set_mode("sepia");
        vm.set_slot(Appearance::Dark, &vm.choice().dark);
        assert_eq!(vm.choice_signal().get(), at, "nothing changed");
        vm.set_mode(if mode == THEME_MODE_DARK {
            THEME_MODE_LIGHT
        } else {
            THEME_MODE_DARK
        });
        vm.set_slot(Appearance::Dark, SPACE_OPERA_ID);
        assert_eq!(vm.choice_signal().get(), at + 2);
    }

    #[test]
    fn only_a_theme_in_a_slot_is_worn() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let copy = vm.duplicate(&shipped(DARK_ID), "copy").unwrap();
        assert!(!vm.names_slot(&copy.id), "a fresh copy is in no slot");
        vm.set_slot(Appearance::Dark, &copy.id);
        assert!(vm.names_slot(&copy.id));
        assert!(vm.names_slot(&vm.choice().light));
    }

    #[test]
    fn a_theme_is_renamed_but_never_to_nothing() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let copy = vm.duplicate(&shipped(DARK_ID), "copy").unwrap();
        assert!(!vm.rename(&copy.id, "   "));
        assert!(vm.rename(&copy.id, "  Dusk "));
        assert_eq!(vm.theme(&copy.id).unwrap().name, "Dusk");
        assert!(vm.set_appearance(&copy.id, Appearance::Light));
        assert!(!vm.set_appearance(&copy.id, Appearance::Light));
        assert_eq!(vm.theme(&copy.id).unwrap().appearance, Appearance::Light);
    }

    #[test]
    fn the_library_lists_the_shipped_themes_first() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let copy = vm.duplicate(&shipped("paper"), "copy").unwrap();
        let all = vm.all_themes();
        assert_eq!(all.len(), builtin_themes().len() + 1);
        assert!(all[0].builtin && !all[all.len() - 1].builtin);
        assert_eq!(vm.theme(&copy.id), Some(copy));
        assert_eq!(vm.theme("paper"), Some(shipped("paper")));
        assert!(
            vm.themes_for(Appearance::Dark)
                .iter()
                .all(|t| t.appearance == Appearance::Dark)
        );
    }

    #[test]
    fn a_duplicate_is_the_writers_and_remembers_where_it_came_from() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let original = shipped(SPACE_OPERA_ID);
        let copy = vm.duplicate(&original, "copy").expect("stored");
        assert!(!copy.builtin);
        assert_eq!(copy.source.as_deref(), Some(SPACE_OPERA_ID));
        assert_eq!(copy.id, "space-opera-copy");
        assert_eq!(copy.name, "Space Opera copy");
        assert_eq!(copy.seeds, original.seeds);
        assert_eq!(copy.appearance, original.appearance);
        // Again: neither the id nor the name is taken twice.
        let second = vm.duplicate(&original, "copy").expect("stored");
        assert_eq!(second.id, "space-opera-copy-2");
        assert_eq!(second.name, "Space Opera copy (2)");
        // A copy of a copy records the copy.
        let third = vm.duplicate(&copy, "copy").expect("stored");
        assert_eq!(third.source.as_deref(), Some("space-opera-copy"));
    }

    #[test]
    fn a_shipped_theme_cannot_be_edited_or_deleted() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let mut paper = shipped("paper");
        paper.seeds.set(Seed::Page, Some(Color::BLACK));
        assert!(!vm.update(&paper));
        paper.builtin = false; // a caller lying about it changes nothing
        assert!(!vm.update(&paper));
        vm.remove("paper");
        assert_eq!(vm.theme("paper"), Some(shipped("paper")));
    }

    #[test]
    fn every_change_bumps_the_signal_and_repaints_from_scratch() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let mut copy = vm.duplicate(&shipped(DARK_ID), "copy").unwrap();
        vm.set_slot(Appearance::Dark, &copy.id);
        let before = vm.changed_signal().get();
        let stock_bg = vm.interface_theme(true).colors.surface_main;

        copy.seeds
            .set(Seed::Background, Some(Color::from_hex("#313131")));
        assert!(vm.update(&copy));
        assert_ne!(vm.changed_signal().get(), before);
        // Not the cached theme of before the edit.
        let now = vm.interface_theme(true).colors.surface_main;
        assert_ne!(now, stock_bg);
        assert_eq!(now, Color::from_hex("#313131"));

        let mid = vm.changed_signal().get();
        assert!(vm.remove(&copy.id));
        assert_ne!(vm.changed_signal().get(), mid);
        assert_eq!(vm.interface_theme(true).colors.surface_main, stock_bg);
    }

    #[test]
    fn a_slot_always_gives_a_theme_of_its_own_appearance() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        assert_eq!(vm.interface_spec(Appearance::Light).id, LIGHT_ID);
        assert_eq!(vm.interface_spec(Appearance::Dark).id, DARK_ID);

        vm.set_slot(Appearance::Dark, SPACE_OPERA_ID);
        assert_eq!(vm.interface_spec(Appearance::Dark).id, SPACE_OPERA_ID);
        assert!(vm.interface_theme(true).is_dark());
        assert_eq!(vm.fills(SPACE_OPERA_ID), (false, true));

        // A dark theme named in the light slot, or a theme that is gone.
        vm.set_slot(Appearance::Light, SPACE_OPERA_ID);
        assert_eq!(vm.interface_spec(Appearance::Light).id, LIGHT_ID);
        assert!(!vm.interface_theme(false).is_dark());
        vm.set_slot(Appearance::Dark, "deleted-long-ago");
        assert_eq!(vm.interface_spec(Appearance::Dark).id, DARK_ID);
        assert_eq!(vm.fills(SPACE_OPERA_ID), (false, false));
    }

    #[test]
    fn the_launch_theme_follows_the_mode_and_says_when_the_desktop_decides() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        vm.set_slot(Appearance::Dark, SPACE_OPERA_ID);
        let bg = |t: &Theme| t.colors.surface_main;
        let space = Color::from_hex("#313131");

        assert!(!vm.launch_theme(Some("light"), true, true).is_dark());
        assert_eq!(bg(&vm.launch_theme(Some("dark"), false, false)), space);
        let system = vm.launch_theme(Some("system"), false, true);
        assert_eq!(bg(&system), space);
        assert_eq!(system.id.as_str(), crate::SYSTEM_THEME_ID);
        assert_eq!(crate::settings_keys::theme_mode_of(&system), "system");
        assert!(!vm.launch_theme(Some("system"), true, false).is_dark());
        // No mode on record: what was on screen last.
        assert_eq!(bg(&vm.launch_theme(None, true, false)), space);
        assert!(!vm.launch_theme(None, false, true).is_dark());
        assert!(!vm.launch_theme(Some("sepia"), false, true).is_dark());
    }

    #[test]
    fn the_mode_takes_only_its_three_answers() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        vm.set_mode("dark");
        assert_eq!(vm.choice().mode, "dark");
        vm.set_mode("sepia");
        assert_eq!(vm.choice().mode, "dark");
    }

    #[test]
    fn distraction_free_always_has_something_to_paint_with() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        assert_eq!(vm.distraction_free_spec("night").id, "night");
        assert_eq!(vm.distraction_free_spec("gone").id, "paper");
        let (dark, colors) = vm.distraction_free_colors("night");
        assert!(dark);
        assert_eq!(colors.surface_content, Color::from_hex("#1e2126"));
        assert_eq!(colors.text_primary, Color::from_hex("#dfe3e8"));
        assert_eq!(colors.surface_main, Color::from_hex("#14161a"));
        // Any theme of the library will do, an interface one included.
        let (dark, colors) = vm.distraction_free_colors(SPACE_OPERA_ID);
        assert!(dark);
        assert_eq!(colors.surface_content, Color::from_hex("#5f5f5f"));
        let (dark, _) = vm.distraction_free_colors("gone");
        assert!(!dark);
    }

    #[test]
    fn an_edit_reaches_distraction_free_too() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let mut copy = vm.duplicate(&shipped("night"), "copy").unwrap();
        let (_, before) = vm.distraction_free_colors(&copy.id);
        copy.seeds.set(Seed::Page, Some(Color::from_hex("#202830")));
        vm.update(&copy);
        let (_, after) = vm.distraction_free_colors(&copy.id);
        assert_ne!(before.surface_content, after.surface_content);
        assert_eq!(after.surface_content, Color::from_hex("#202830"));
    }

    /// Export, then import: the round trip the page's buttons drive, on disk
    /// because a native file dialog is the one part no probe can press.
    #[test]
    fn a_theme_exports_and_comes_back_as_a_new_one() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let path = d.path().join("space.json");
        vm.export_one(&path, SPACE_OPERA_ID, "Space Opera")
            .expect("export");

        let summary = vm.import_files(&[path], "Untitled");
        assert!(summary.failed.is_empty() && summary.notices.is_empty() && !summary.not_saved);
        let back = &summary.added[0];
        assert!(!back.builtin);
        assert_ne!(
            back.id, SPACE_OPERA_ID,
            "it must not stand in for the shipped one"
        );
        assert_eq!(back.seeds, shipped(SPACE_OPERA_ID).seeds);
        assert_eq!(back.appearance, Appearance::Dark);
        // The shipped theme holds the name.
        assert_eq!(back.name, "Space Opera (2)");
        assert_eq!(
            summary.renamed,
            vec![("Space Opera".to_string(), "Space Opera (2)".to_string())]
        );
        assert_eq!(back.source, None);
    }

    /// The folder the writer chose may hold files already, a theme of that
    /// name among them. None of them is written over.
    #[test]
    fn exporting_everything_never_writes_over_a_file() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let copy = vm.duplicate(&shipped("paper"), "copy").unwrap();
        let out = d.path().join("out");
        std::fs::create_dir(&out).unwrap();
        let stem = skrib_format::slug::slugify(&copy.name);
        let mine = out.join(format!("{stem}.json"));
        std::fs::write(&mine, "mine").unwrap();
        assert_eq!(vm.export_all(&out), Ok(1));
        assert_eq!(std::fs::read_to_string(&mine).unwrap(), "mine");
        assert!(out.join(format!("{stem}-2.json")).exists());
    }

    /// A name is no colour: the lists hear of it, the interface is not
    /// repainted, and the theme keeps every colour it had.
    #[test]
    fn a_rename_keeps_the_colours_and_tells_the_lists() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let copy = vm.duplicate(&shipped(SPACE_OPERA_ID), "copy").unwrap();
        let before = vm.changed_signal().get();
        assert!(vm.rename(&copy.id, "Dusk"));
        assert!(
            !vm.rename(&copy.id, "Dusk"),
            "the same name again is no change"
        );
        assert_eq!(vm.changed_signal().get(), before + 1);
        let now = vm.theme(&copy.id).unwrap();
        assert_eq!(now.name, "Dusk");
        assert_eq!(now.seeds, copy.seeds);
    }

    #[test]
    fn exporting_everything_writes_one_file_per_theme_and_imports_back() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        assert_eq!(vm.export_all(d.path()), Err(ExportFailure::NothingToExport));
        let a = vm.duplicate(&shipped("paper"), "copy").unwrap();
        let mut b = vm.duplicate(&shipped("night"), "copy").unwrap();
        b.name = a.name.clone(); // two themes, one name: two files all the same
        vm.update(&b);
        let mut c = vm.duplicate(&shipped("sepia"), "copy").unwrap();
        c.name = "?!".into(); // slugs to nothing
        vm.update(&c);

        let out = d.path().join("out");
        std::fs::create_dir(&out).unwrap();
        assert_eq!(vm.export_all(&out), Ok(3));
        let mut files: Vec<PathBuf> = std::fs::read_dir(&out)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        files.sort();
        assert_eq!(files.len(), 3);
        assert!(
            files
                .iter()
                .all(|f| f.extension().is_some_and(|e| e == "json"))
        );
        assert!(
            files
                .iter()
                .all(|f| f.file_stem().is_some_and(|s| !s.is_empty()))
        );

        let other = tempdir().unwrap();
        let fresh = super::tests::vm(other.path());
        let summary = fresh.import_files(&files, "Untitled");
        assert_eq!(summary.added.len(), 3);
        assert!(summary.failed.is_empty());
        assert_eq!(fresh.user_themes().len(), 3);
    }

    #[test]
    fn an_import_tells_each_file_that_gave_nothing_and_keeps_the_rest() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let good = d.path().join("good.json");
        vm.export_one(&good, "night", "Night").unwrap();
        let junk = d.path().join("junk.json");
        std::fs::write(&junk, "{\"hello\": 1}").unwrap();
        let newer = d.path().join("newer.json");
        std::fs::write(
            &newer,
            r#"{"format":"skribisto-theme","version":9,"themes":[{}]}"#,
        )
        .unwrap();
        let missing = d.path().join("missing.json");
        let nameless = d.path().join("nameless.json");
        std::fs::write(
            &nameless,
            r##"{"format":"skribisto-theme","version":1,"themes":[{"colors":{"page":"#102030","zzz":"#000000"}}]}"##,
        )
        .unwrap();

        let summary = vm.import_files(
            &[good, junk.clone(), newer.clone(), missing.clone(), nameless],
            "Untitled",
        );
        assert_eq!(summary.added.len(), 2);
        assert_eq!(
            summary.failed,
            vec![
                (junk, ImportFailure::Format(ReadError::NotAThemeFile)),
                (
                    newer,
                    ImportFailure::Format(ReadError::NewerVersion { version: 9 })
                ),
                (missing, ImportFailure::Unreadable),
            ]
        );
        assert_eq!(summary.added[1].name, "Untitled");
        assert_eq!(summary.added[1].id, "untitled");
        assert_eq!(summary.notices.len(), 1);
        assert_eq!(vm.user_themes().len(), 2);
    }

    #[test]
    fn an_import_of_nothing_readable_leaves_the_library_alone() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let before = vm.changed_signal().get();
        let summary = vm.import_files(&[d.path().join("nope.json")], "Untitled");
        assert!(summary.added.is_empty());
        assert_eq!(summary.failed.len(), 1);
        assert_eq!(vm.changed_signal().get(), before);
    }

    #[test]
    fn exporting_a_theme_that_is_gone_says_so() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let path = d.path().join("x.json");
        assert_eq!(
            vm.export_one(&path, "gone", "Gone"),
            Err(ExportFailure::NoSuchTheme)
        );
        assert!(!path.exists());
        let nowhere = d.path().join("no-such-dir").join("x.json");
        assert_eq!(
            vm.export_one(&nowhere, "paper", "Paper"),
            Err(ExportFailure::NotWritten(nowhere))
        );
    }

    /// A theme edited in a text editor while the app runs.
    #[test]
    fn a_change_to_the_file_from_outside_repaints_from_it() {
        let d = tempdir().unwrap();
        let vm = vm(d.path());
        let mut copy = vm.duplicate(&shipped(DARK_ID), "copy").unwrap();
        vm.set_slot(Appearance::Dark, &copy.id);
        let stock_bg = vm.interface_theme(true).colors.surface_main;
        let registry = SettingsRegistry::new();
        vm.watch_file(&registry);
        vm.watch_file(&registry); // a second window asking changes nothing
        assert_eq!(registry.live_count(), 1);

        // Another handle on the same file stands in for the text editor.
        let outside = ThemesService::open_at(d.path().join("themes.toml"), None).unwrap();
        copy.seeds
            .set(Seed::Background, Some(Color::from_hex("#402010")));
        outside.upsert(&copy).unwrap();

        let before = vm.changed_signal().get();
        assert_eq!(
            registry.dispatch(&d.path().join("themes.toml")).ok(),
            Some(true)
        );
        assert_ne!(vm.changed_signal().get(), before);
        let now = vm.interface_theme(true).colors.surface_main;
        assert_ne!(now, stock_bg);
        assert_eq!(now, Color::from_hex("#402010"));
        // Nothing new on disk: nothing is touched.
        let quiet = vm.changed_signal().get();
        assert_eq!(
            registry.dispatch(&d.path().join("themes.toml")).ok(),
            Some(false)
        );
        assert_eq!(vm.changed_signal().get(), quiet);
    }

    #[test]
    fn names_are_numbered_whatever_the_case() {
        let taken: HashSet<String> = ["night", "night (2)"]
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(unique_name("Dusk", &taken), "Dusk");
        assert_eq!(unique_name("NIGHT", &taken), "NIGHT (3)");
        assert_eq!(unique_name("  Night ", &taken), "Night (3)");
    }
}
