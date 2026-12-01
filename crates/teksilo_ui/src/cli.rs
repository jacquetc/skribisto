// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The debug-build startup flags, and the prefs read before the app is built.
//!
//! `--dump-config` prints every settable key with its effective value, in
//! exactly the syntax a pins file wants; `--config <file>` pins a set of them
//! for one run. Both run **ahead of the election** — pins must reach the process
//! that will actually hold them, and a dump must not depend on winning.
//!
//! The whole point of the pair is that an unknown or mistyped key is a hard
//! startup error naming the offender and its nearest legal neighbour. See
//! [`crate::settings_keys`] for the schema that makes that possible, and for the
//! wrong diagnosis that silence once cost.

use teksilo::prelude::*;

// `self` is only reached from the `debug_assertions` halves below (`dump`,
// `load_pins`, `merge_into`), which a release build compiles out — so in release it
// is genuinely unused and the lint is right. Said here rather than dropped, because
// the module IS used in every build a person runs these flags from.
#[cfg_attr(not(debug_assertions), allow(unused_imports))]
use crate::settings_keys::{
    self, AUTOSAVE_KEY, DARK_KEY, LOCALE_KEY, SHOW_WELCOME_KEY, SPELLCHECK_ENABLED_DEFAULT,
    SPELLCHECK_ENABLED_KEY, THEME_MODE_KEY, THEME_MODES,
};

/// The settings store's own file, resolved exactly as `read_prefs` and the app
/// builder's `SettingsBundle` resolve it (`AppPaths` → `config_file("general")`,
/// which appends `.toml`). `--config` merges into this file and `--dump-config`
/// reads it, so all four agree on one path by construction.
/// Dead in a release build for the same reason the import above is: both callers
/// live in `debug_assertions` halves. Kept rather than gated, because gating the
/// function would mean gating its doc comment and its one honest definition of where
/// the file is.
#[cfg_attr(not(debug_assertions), allow(dead_code))]
pub(crate) fn general_settings_path() -> Option<std::path::PathBuf> {
    crate::identity::app_paths().map(|paths| paths.config_file("general"))
}

/// `--dump-config`: print every settable key with its effective value, then exit.
///
/// Exits rather than launching. It is a question about configuration, asked most
/// often before any app is running, and answering it *and* opening a window would
/// make it useless in a shell pipeline.
pub(crate) fn run_dump_config() {
    #[cfg(not(debug_assertions))]
    {
        eprintln!(
            "skribisto: {} is available in debug builds only",
            crate::shell::instance::DUMP_CONFIG_FLAG
        );
        std::process::exit(2);
    }
    #[cfg(debug_assertions)]
    {
        let Some(path) = general_settings_path() else {
            eprintln!("skribisto: cannot resolve the configuration directory");
            std::process::exit(2);
        };
        print!("{}", settings_keys::dump(&path));
    }
}

/// `--config <file>`: validate a pins file and merge it into the settings store.
///
/// Debug-only, and deliberately fatal on any problem. The whole point of the flag
/// is that a probe knows what state it is in; a run that was asked to pin settings
/// and silently pinned none would assert against a state it never reached, which
/// is the failure mode the schema exists to remove — see `settings_keys`' module
/// docs for the one that cost a wrong diagnosis of teksilo's i18n layer.
///
/// Prints the file it writes to. That path is the flag's one sharp edge: pins land
/// in whatever configuration directory this process resolves, so a run against the
/// operator's own `XDG_CONFIG_HOME` changes their real settings. Isolation is the
/// caller's to arrange (`automation_fixture.isolated_config` does it), so the least
/// this can do is say out loud which directory it just wrote into.
#[cfg_attr(not(debug_assertions), allow(unused_variables))]
pub(crate) fn apply_config_pins(path: &str) {
    #[cfg(not(debug_assertions))]
    {
        eprintln!(
            "skribisto: {} is available in debug builds only",
            crate::shell::instance::CONFIG_FLAG
        );
        std::process::exit(2);
    }
    #[cfg(debug_assertions)]
    {
        let Some(general) = general_settings_path() else {
            eprintln!("skribisto: cannot resolve the configuration directory");
            std::process::exit(2);
        };

        let pins = match settings_keys::load_pins(std::path::Path::new(path)) {
            Ok(pins) => pins,
            Err(e) => {
                eprintln!("skribisto: {e}");
                std::process::exit(2);
            }
        };
        if let Err(e) = settings_keys::merge_into(&general, &pins) {
            eprintln!("skribisto: {e}");
            std::process::exit(2);
        }

        eprintln!(
            "skribisto: pinned {} setting{} from {path} into {}",
            pins.len(),
            if pins.len() == 1 { "" } else { "s" },
            general.display()
        );
    }
}

/// `--translation-dev <locale>=<dir>`: turn the parsed flags into the
/// `(locale, directory)` pairs [`crate::startup::build_ui_config`] hands to
/// `I18nConfig::runtime_override`, or exit describing what is wrong.
///
/// Debug-only, and fatal on any problem, for the same reason `--config` is: a
/// translator who asked to watch a directory and silently got no watcher would
/// conclude the *strings* are wrong when it is the path that is.
///
/// Three rejections, each a mistake that otherwise fails silently:
///
/// * **A path that does not exist.** Teksilo's watcher logs and carries on, so
///   a typo becomes one line of stderr under a running app and an afternoon of
///   saving a file nothing reads.
/// * **A single `.ftl` file.** A locale's bundle here is the merge of all of
///   [`crate::startup::LOCALE_FILES`], and reloading one file *replaces* that
///   bundle, so every key the other four define falls back to `en-US`. It looks
///   exactly like the translation being deleted. Point the flag at the
///   directory instead, which is the form that rebuilds from all five.
/// * **A directory holding none of the expected files.** Almost always
///   `locales/` where `locales/fr-FR/` was meant.
///
/// A directory missing *some* of [`crate::startup::LOCALE_FILES`] is only
/// warned about: it is a legitimate half-finished state for a locale being
/// added, and the missing topics simply fall back to `en-US`.
#[cfg_attr(not(debug_assertions), allow(unused_variables))]
pub(crate) fn resolve_translation_dev(
    entries: &[crate::shell::instance::TranslationOverride],
) -> Vec<(LanguageIdentifier, std::path::PathBuf)> {
    #[cfg(not(debug_assertions))]
    {
        if !entries.is_empty() {
            eprintln!(
                "skribisto: {} is available in debug builds only",
                crate::shell::instance::TRANSLATION_DEV_FLAG
            );
            std::process::exit(2);
        }
        Vec::new()
    }
    #[cfg(debug_assertions)]
    {
        let flag = crate::shell::instance::TRANSLATION_DEV_FLAG;
        let mut resolved = Vec::with_capacity(entries.len());
        for entry in entries {
            let path = std::path::Path::new(&entry.path);
            let Ok(canonical) = path.canonicalize() else {
                eprintln!(
                    "skribisto: {flag}: cannot read `{}` for {}",
                    path.display(),
                    entry.locale
                );
                std::process::exit(2);
            };

            if canonical.is_file() {
                // The directory *containing* the file is virtually always what
                // was meant, so name it rather than only refusing.
                let suggestion = canonical
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| String::from("the locale directory"));
                eprintln!(
                    "skribisto: {flag}: `{}` is one file, but a locale's strings are the merge of {}. \
                     Reloading one of them replaces the whole bundle and the rest fall back to en-US. \
                     Point the flag at `{suggestion}` instead.",
                    canonical.display(),
                    crate::startup::LOCALE_FILES.join(", ")
                );
                std::process::exit(2);
            }

            let present: Vec<&&str> = crate::startup::LOCALE_FILES
                .iter()
                .filter(|name| canonical.join(name).is_file())
                .collect();
            if present.is_empty() {
                eprintln!(
                    "skribisto: {flag}: `{}` holds none of {}. Did you mean one of its locale subdirectories?",
                    canonical.display(),
                    crate::startup::LOCALE_FILES.join(", ")
                );
                std::process::exit(2);
            }

            let Ok(locale) = entry.locale.parse::<LanguageIdentifier>() else {
                // `parse_args` only admits tags from `SUPPORTED_LOCALES`, every
                // one of which parses, so this is unreachable unless that list
                // grows a malformed entry, and saying so beats a silent skip.
                eprintln!(
                    "skribisto: {flag}: `{}` is not a language tag",
                    entry.locale
                );
                std::process::exit(2);
            };

            if present.len() < crate::startup::LOCALE_FILES.len() {
                let missing: Vec<&&str> = crate::startup::LOCALE_FILES
                    .iter()
                    .filter(|name| !canonical.join(name).is_file())
                    .collect();
                eprintln!(
                    "skribisto: {flag}: `{}` is missing {missing:?}; those strings will fall back to en-US",
                    canonical.display()
                );
            }

            eprintln!(
                "skribisto: {flag}: watching {} for {locale}. Save any .ftl in it to reload.",
                canonical.display()
            );
            resolved.push((locale, canonical));
        }
        resolved
    }
}

/// Best-effort read of persisted theme/locale/autosave/show-welcome; defaults
/// if anything is missing. `show_welcome` is read here (not just via
/// `ctx.settings()` inside `App::build`) because it decides whether a bare
/// launch's *initial window* is the Launcher or a project — a decision made
/// in `main`, before any widget tree (hence any `BuildContext`) exists.
///
/// The locale is the one member returned as an `Option`, and it has to be:
/// `None` means *nobody has ever chosen a language*, which is the only state in
/// which [`crate::startup::build_ui_config`] lets teksilo consult the OS. Every
/// other member has a defensible flat default; a language does not, because
/// "the writer wants English" and "the writer has not said" are different
/// facts, and collapsing them is what made a French Windows account launch in
/// English.
pub(crate) fn read_prefs() -> Prefs {
    let Some(paths) = crate::identity::app_paths() else {
        return Prefs::fallback(None, default_theme_slots(), None);
    };
    let general = paths.config_file("general");
    // Both read before the store below opens: see `persisted_locale`.
    let locale = persisted_locale(&general);
    let theme_mode = persisted_theme_mode(&general);
    let (light_theme, dark_theme) = persisted_theme_slots(&general);
    // `config_file` appends `.toml`, and the settings bundle opens its K/V
    // store under the name "general" (-> general.toml). Pass the bare name
    // here too, otherwise this reads `general.toml.toml` and never sees the
    // values the settings panel wrote, so prefs don't restore on restart.
    match SettingsStore::open(general) {
        Ok(store) => Prefs {
            dark: store.signal(DARK_KEY, false).get(),
            theme_mode,
            light_theme,
            dark_theme,
            locale,
            autosave: store.signal(AUTOSAVE_KEY, false).get(),
            spellcheck: store
                .signal(SPELLCHECK_ENABLED_KEY, SPELLCHECK_ENABLED_DEFAULT)
                .get(),
            dim_text: store
                .signal(crate::DIM_ENABLED_KEY, crate::DIM_ENABLED_DEFAULT)
                .get(),
            show_welcome: store.signal(SHOW_WELCOME_KEY, true).get(),
        },
        Err(_) => Prefs::fallback(theme_mode, (light_theme, dark_theme), locale),
    }
}

/// What [`read_prefs`] found on disk.
///
/// A struct rather than the tuple this used to be: two of its six members are
/// `Option`s meaning "nobody has ever said", and a positional `(bool,
/// Option<String>, Option<String>, bool, bool, bool)` at the one call site that
/// unpacks it is a swap waiting to happen between the two.
pub(crate) struct Prefs {
    /// The light/dark state last on screen — the legacy answer, and still the
    /// fallback for an install written before `theme_mode` existed.
    pub dark: bool,
    /// The writer's theme *choice* (`"light"` / `"dark"` / `"system"`), or
    /// `None` when the key is absent or holds something illegal.
    pub theme_mode: Option<String>,
    /// The ids of the themes the interface uses when light and when dark
    /// ([`crate::LIGHT_THEME_KEY`], [`crate::DARK_THEME_KEY`]), each the
    /// default when the key is absent.
    pub light_theme: String,
    pub dark_theme: String,
    /// The chosen interface language, or `None` when nobody has chosen — the
    /// only state in which the OS gets a say.
    pub locale: Option<String>,
    pub autosave: bool,
    pub spellcheck: bool,
    /// The fade around the caret, for the title-bar toggle's first frame.
    pub dim_text: bool,
    pub show_welcome: bool,
}

impl Prefs {
    /// What to use when the config directory or the store cannot be opened at
    /// all. The two `Option`s are still passed through: they are read straight
    /// from the file, so they can be known even when the store is not.
    fn fallback(
        theme_mode: Option<String>,
        (light_theme, dark_theme): (String, String),
        locale: Option<String>,
    ) -> Self {
        Self {
            dark: false,
            theme_mode,
            light_theme,
            dark_theme,
            locale,
            autosave: false,
            spellcheck: SPELLCHECK_ENABLED_DEFAULT,
            dim_text: crate::DIM_ENABLED_DEFAULT,
            show_welcome: true,
        }
    }
}

/// The interface language the writer has actually chosen, or `None` when the key
/// is absent — the only state in which the OS gets a say.
///
/// Read straight out of the TOML rather than through the [`SettingsStore`] its
/// four neighbours use, and that is not a stylistic preference. `store.signal(key,
/// default)` **seeds** a missing key, and the store writes its whole table back to
/// disk — so asking the store "has the writer chosen a language?" is itself the
/// act of choosing one. That is how the original bug outlived its own fix: the
/// first launch of every install wrote `ui.locale = "en-US"`, turning "nobody has
/// said" into "the writer chose English" before a single window had appeared, and
/// no amount of OS detection can reach a key that is already set. Nothing here
/// opens, seeds or writes anything.
///
/// An empty string is treated as absent: it is not a locale tag, only ever the
/// residue of a seed, and the alternative is a `--dump-config` that reports
/// `ui.locale = ""` as *set*.
fn persisted_locale(general: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(general).ok()?;
    let root = toml::from_str::<toml::Value>(&text).ok()?;
    settings_keys::lookup(&root, LOCALE_KEY)?
        .as_str()
        .map(str::to_owned)
        .filter(|l| !l.is_empty())
}

fn default_theme_slots() -> (String, String) {
    (
        crate::LIGHT_THEME_DEFAULT.to_string(),
        crate::DARK_THEME_DEFAULT.to_string(),
    )
}

/// The ids of the themes filling the interface's light and dark slots, each
/// the default when its key is absent, empty or not a string.
///
/// Read straight out of the TOML like its two neighbours, though for these two
/// keys seeding would do no harm: it keeps the launch's theme questions on one
/// reading of one file, taken before the store opens.
fn persisted_theme_slots(general: &std::path::Path) -> (String, String) {
    let (light, dark) = default_theme_slots();
    let Some(root) = std::fs::read_to_string(general)
        .ok()
        .and_then(|text| toml::from_str::<toml::Value>(&text).ok())
    else {
        return (light, dark);
    };
    let slot = |key: &str, default: String| {
        settings_keys::lookup(&root, key)
            .and_then(|v| v.as_str())
            .filter(|id| !id.trim().is_empty())
            .map_or(default, str::to_owned)
    };
    (
        slot(crate::LIGHT_THEME_KEY, light),
        slot(crate::DARK_THEME_KEY, dark),
    )
}

/// The writer's theme choice, or `None` when the key is absent — the state that
/// means "an install written before this key existed", which
/// `ThemesViewModel::launch_theme` answers by falling back to `ui.dark`.
///
/// Read straight out of the TOML rather than through the [`SettingsStore`], for
/// the same reason as [`persisted_locale`]: `store.signal(key, default)` *seeds*
/// a missing key, so asking the store "has the writer chosen a theme?" would
/// write `"system"` into every existing install — and an existing install on a
/// dark desktop would then follow the OS on its next launch instead of keeping
/// the dark theme it was actually set to. The upgrade path depends on this key
/// staying absent until something deliberately writes it.
///
/// A value that is not one of the three legal answers reads as absent rather
/// than as an error: this runs before any window exists, so there is nowhere to
/// report to, and falling back to `ui.dark` is the same thing a fresh upgrade
/// does. `--config` still rejects the same value loudly, which is where a typo
/// is meant to be caught.
fn persisted_theme_mode(general: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(general).ok()?;
    let root = toml::from_str::<toml::Value>(&text).ok()?;
    settings_keys::lookup(&root, THEME_MODE_KEY)?
        .as_str()
        .filter(|m| THEME_MODES.contains(m))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &std::path::Path, body: &str) -> std::path::PathBuf {
        let p = dir.join("general.toml");
        std::fs::write(&p, body).unwrap();
        p
    }

    /// The distinction the whole `Option` exists for, and the one the original
    /// bug erased: a file with no `ui.locale` line has to read back as "nobody
    /// has chosen", not as "English".
    #[test]
    fn an_absent_key_reads_back_as_no_choice() {
        let dir = tempfile::tempdir().unwrap();
        let general = write(dir.path(), "ui.dark = false\n");
        assert_eq!(persisted_locale(&general), None);
    }

    /// …as does a file that does not exist at all — the true first launch.
    #[test]
    fn a_missing_file_reads_back_as_no_choice() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(persisted_locale(&dir.path().join("general.toml")), None);
    }

    /// A choice the writer made wins, and must keep winning on a machine whose
    /// OS says otherwise — the regression that turning OS detection on risks.
    #[test]
    fn a_chosen_language_reads_back_verbatim() {
        let dir = tempfile::tempdir().unwrap();
        let general = write(dir.path(), "[ui]\nlocale = \"en-US\"\n");
        assert_eq!(persisted_locale(&general), Some("en-US".to_string()));
        let general = write(dir.path(), "[ui]\nlocale = \"fr-FR\"\n");
        assert_eq!(persisted_locale(&general), Some("fr-FR".to_string()));
    }

    /// Dotted and nested spellings are the same key — `--config` writes the
    /// nested form, a hand-written pins file the dotted one.
    #[test]
    fn the_dotted_spelling_is_the_same_key() {
        let dir = tempfile::tempdir().unwrap();
        let general = write(dir.path(), "ui.locale = \"fr-FR\"\n");
        assert_eq!(persisted_locale(&general), Some("fr-FR".to_string()));
    }

    /// An empty string is residue, not a choice. No locale tag is empty, and
    /// reporting one as *set* would be a `--dump-config` that lies twice over.
    #[test]
    fn an_empty_value_is_not_a_choice() {
        let dir = tempfile::tempdir().unwrap();
        let general = write(dir.path(), "[ui]\nlocale = \"\"\n");
        assert_eq!(persisted_locale(&general), None);
    }

    /// Nothing here may create or touch the file: reading the setting must not
    /// be the act of writing it, which is the defect this function replaced.
    #[test]
    fn reading_never_creates_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let general = dir.path().join("general.toml");
        assert_eq!(persisted_locale(&general), None);
        assert!(
            !general.exists(),
            "reading a missing file must not create it"
        );

        std::fs::write(&general, "ui.dark = false\n").unwrap();
        let before = std::fs::read_to_string(&general).unwrap();
        assert_eq!(persisted_locale(&general), None);
        assert_eq!(
            std::fs::read_to_string(&general).unwrap(),
            before,
            "reading must leave the file byte-identical"
        );
    }

    /// A corrupt file is not a reason to refuse to launch; the writer simply has
    /// no recorded choice, and the OS gets its say.
    #[test]
    fn an_unparseable_file_reads_back_as_no_choice() {
        let dir = tempfile::tempdir().unwrap();
        let general = write(dir.path(), "this is not = = toml\n");
        assert_eq!(persisted_locale(&general), None);
    }

    /// A non-string sitting at the key (an older schema, a hand-edit) is not a
    /// language either.
    #[test]
    fn a_non_string_value_is_not_a_choice() {
        let dir = tempfile::tempdir().unwrap();
        let general = write(dir.path(), "[ui]\nlocale = 42\n");
        assert_eq!(persisted_locale(&general), None);
    }

    // ── ui.light_theme / ui.dark_theme ───────────────────────────────────

    #[test]
    fn the_theme_slots_read_back_and_default_one_by_one() {
        let dir = tempfile::tempdir().unwrap();
        let defaults = default_theme_slots();
        assert_eq!(defaults.0, crate::themes::builtins::LIGHT_ID);
        assert_eq!(defaults.1, crate::themes::builtins::DARK_ID);
        assert_eq!(
            persisted_theme_slots(&dir.path().join("absent.toml")),
            defaults
        );

        let general = write(dir.path(), "ui.dark = true\n");
        assert_eq!(persisted_theme_slots(&general), defaults);

        let general = write(dir.path(), "[ui]\ndark_theme = \"skribisto.space-opera\"\n");
        assert_eq!(
            persisted_theme_slots(&general),
            (defaults.0.clone(), "skribisto.space-opera".to_string())
        );
        let general = write(
            dir.path(),
            "ui.light_theme = \"paper\"\nui.dark_theme = \"my-night\"\n",
        );
        assert_eq!(
            persisted_theme_slots(&general),
            ("paper".to_string(), "my-night".to_string())
        );
        // Not an id: the default, never an empty slot.
        let general = write(dir.path(), "ui.light_theme = \"  \"\nui.dark_theme = 3\n");
        assert_eq!(persisted_theme_slots(&general), defaults);
        let general = write(dir.path(), "not toml at all [");
        assert_eq!(persisted_theme_slots(&general), defaults);
    }

    // ── ui.theme_mode ────────────────────────────────────────────────────

    /// The upgrade path. Every install written before this key existed has no
    /// `ui.theme_mode` line, and that has to read as "nobody has said" so the
    /// startup seed falls back to `ui.dark` and the writer's theme survives the
    /// upgrade untouched.
    #[test]
    fn an_absent_theme_mode_reads_back_as_no_choice() {
        let dir = tempfile::tempdir().unwrap();
        let general = write(dir.path(), "ui.dark = true\n");
        assert_eq!(persisted_theme_mode(&general), None);
        assert_eq!(
            persisted_theme_mode(&dir.path().join("absent.toml")),
            None,
            "a file that does not exist is the same answer"
        );
    }

    /// All three answers round-trip, in both spellings of the key.
    #[test]
    fn every_theme_mode_reads_back_verbatim() {
        let dir = tempfile::tempdir().unwrap();
        for mode in THEME_MODES {
            let general = write(dir.path(), &format!("[ui]\ntheme_mode = \"{mode}\"\n"));
            assert_eq!(persisted_theme_mode(&general), Some(mode.to_string()));
            let general = write(dir.path(), &format!("ui.theme_mode = \"{mode}\"\n"));
            assert_eq!(persisted_theme_mode(&general), Some(mode.to_string()));
        }
    }

    /// A value outside the three is not a fourth mode — it reads as absent, so
    /// the launch falls back to `ui.dark` rather than to an unhandled arm.
    #[test]
    fn an_illegal_theme_mode_reads_back_as_no_choice() {
        let dir = tempfile::tempdir().unwrap();
        for body in [
            "[ui]\ntheme_mode = \"System\"\n",
            "[ui]\ntheme_mode = \"\"\n",
            "[ui]\ntheme_mode = true\n",
        ] {
            let general = write(dir.path(), body);
            assert_eq!(persisted_theme_mode(&general), None, "for {body:?}");
        }
    }

    /// Reading the mode must not be the act of choosing one — the same trap
    /// `persisted_locale` exists to avoid, and a worse one here: seeding
    /// `"system"` into an existing install would move a manually-dark writer
    /// onto their desktop's preference on the next launch.
    #[test]
    fn reading_the_theme_mode_never_creates_or_touches_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let general = dir.path().join("general.toml");
        assert_eq!(persisted_theme_mode(&general), None);
        assert!(
            !general.exists(),
            "reading a missing file must not create it"
        );

        std::fs::write(&general, "ui.dark = true\n").unwrap();
        let before = std::fs::read_to_string(&general).unwrap();
        assert_eq!(persisted_theme_mode(&general), None);
        assert_eq!(std::fs::read_to_string(&general).unwrap(), before);
    }
}
