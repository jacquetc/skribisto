// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What the tips are: a list, in the order a writer should meet them.
//!
//! ## One tip, one idea, one sentence
//!
//! A tip is read at a glance in a bar one line high. Its sentence lives in
//! `locales/<locale>/tips.ftl` under `tip-<key>`, and wherever it names a
//! settings page or a control it does so with a Fluent reference to that
//! control's own message (`{ settings-page-focus }`), not by retyping the
//! label. A page renamed in one catalogue is renamed in the tip too, in every
//! language, which retyped labels never manage. The exception is a label that
//! carries a `&` mnemonic (menu rows): a reference would print the ampersand,
//! so those are written out, and `tips::tests` pins each one against the
//! message it quotes.
//!
//! ## Keys are asked for, never written down
//!
//! A sentence that names a chord takes it as an argument. [`Keys::of`] answers
//! with what the command is bound to in this window right now, rendered the
//! way the menus render it, and with nothing when the command has no key, in
//! which case the tip has nothing true to say and is not shown.
//!
//! ## The order is the editorial part
//!
//! [`rotation`](super::rotation) shows the list from the top. The first dozen
//! are what a new writer most needs and is least likely to find: where this
//! work's settings are, that autosave is off, how the story bible starts, how
//! to get back something lost. Later entries are refinements. A new tip goes
//! where it belongs in that reading, not at the end out of habit: a writer who
//! has seen every tip meets a new one first wherever it stands.
//!
//! ## Keys are forever
//!
//! [`TipSpec::key`] is written to `tips.toml`. Renaming one shows that tip
//! again to everyone who had seen it, so a key is only ever added or removed.

use std::collections::HashMap;

use teksilo::core::event::{Key, Modifiers};
use teksilo::core::shortcut::KeyStroke;
use teksilo::i18n::LocalizedString;
use teksilo::prelude::*;
use teksilo::widgets::keystroke_format::format_keystroke;

use crate::settings::Pane;

/// The chords a tip may name, as this window has them bound.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Keys {
    bound: HashMap<&'static str, KeyStroke>,
}

impl Keys {
    /// From `(command id, its current primary chord)` pairs. A command with no
    /// chord is simply left out.
    pub fn from_bindings(bindings: impl IntoIterator<Item = (&'static str, KeyStroke)>) -> Self {
        Self {
            bound: bindings.into_iter().collect(),
        }
    }

    /// How the chord of `command` reads here (`Ctrl+G`, `⌘G`), or `None` when
    /// the command has no chord.
    pub fn of(&self, command: &str) -> Option<String> {
        self.bound.get(command).copied().map(format_keystroke)
    }

    /// How a chord that is not a command reads here.
    ///
    /// For the few keys that belong to a control rather than to the
    /// application's own commands, and so cannot be rebound: Shift+Enter in a
    /// text, Alt+Up in the binder.
    pub fn fixed(chord: KeyStroke) -> String {
        format_keystroke(chord)
    }
}

/// What is true of this installation right now, for the tips whose advice
/// depends on it.
///
/// A tip that says "autosave is off" must not be shown to a writer who turned
/// it on. Kept to the few facts a tip actually asks about: this is not a
/// general window onto the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TipFacts {
    /// Settings ▸ Backup & Sync ▸ Autosave is on.
    pub autosave: bool,
    /// Settings ▸ User has a name in it.
    pub user_name_set: bool,
    /// Names from the story bible are suggested while typing.
    pub suggest_names: bool,
    /// The interface is in French.
    pub french: bool,
    /// The French spacing before `; : ! ?` is on.
    pub french_spacing: bool,
}

/// Where a tip's "Show me" button leads.
///
/// Only ever a way to *look*: a help page, a settings page, a panel or a
/// dialog the writer can close again. Never something that changes the
/// project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowUp {
    /// A page of the Help window, by topic key.
    Help(&'static str),
    /// A page of the Settings window.
    Settings(Pane),
    /// A command of the application, by its id.
    Command(&'static str),
}

/// One tip.
#[derive(Clone, Copy)]
pub struct TipSpec {
    /// Stable, and persisted. See the module docs.
    pub key: &'static str,
    /// The sentence, or `None` when a chord it needs is not bound.
    ///
    /// Resolved on every use rather than stored, so a language switch or a
    /// rebound key reaches a tip that is already on screen.
    pub text: fn(&Keys) -> Option<LocalizedString>,
    /// The commands whose chords [`Self::text`] asks for. The view reads these
    /// from its window's shortcut registry and nothing else.
    pub shortcuts: &'static [&'static str],
    /// Whether the tip's advice still applies.
    pub shown_when: fn(&TipFacts) -> bool,
    /// Where "Show me" leads, if anywhere.
    pub follow_up: Option<FollowUp>,
}

impl std::fmt::Debug for TipSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TipSpec").field("key", &self.key).finish()
    }
}

fn always(_: &TipFacts) -> bool {
    true
}

/// Every command a tip names a chord of, each once.
pub fn shortcut_commands() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for tip in builtin_tips() {
        for id in tip.shortcuts {
            if !out.contains(id) {
                out.push(id);
            }
        }
    }
    out
}

/// The tip with this key, if the catalogue has one.
pub fn tip(key: &str) -> Option<TipSpec> {
    builtin_tips().into_iter().find(|t| t.key == key)
}

/// The tips, in the order they are shown.
pub fn builtin_tips() -> Vec<TipSpec> {
    vec![
        TipSpec {
            key: "work-settings",
            text: |_| Some(tr!(tip_work_settings())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Command("app.settings")),
        },
        TipSpec {
            key: "command-palette",
            text: |k| {
                Some(tr!(tip_command_palette(
                    keys = k.of("app.command_palette")?
                )))
            },
            shortcuts: &["app.command_palette"],
            shown_when: always,
            follow_up: Some(FollowUp::Command("app.command_palette")),
        },
        TipSpec {
            key: "autosave-off",
            text: |_| Some(tr!(tip_autosave_off())),
            shortcuts: &[],
            shown_when: |f| !f.autosave,
            follow_up: Some(FollowUp::Settings(Pane::Autosave)),
        },
        TipSpec {
            key: "story-bible-entry",
            text: |_| Some(tr!(tip_story_bible_entry())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::WorkTags)),
        },
        TipSpec {
            key: "go-to",
            text: |k| Some(tr!(tip_go_to(keys = k.of("go.to")?))),
            shortcuts: &["go.to"],
            shown_when: always,
            follow_up: Some(FollowUp::Command("go.to")),
        },
        TipSpec {
            key: "backup-folder",
            text: |_| Some(tr!(tip_backup_folder())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::Backup)),
        },
        TipSpec {
            key: "scratchpad",
            text: |k| Some(tr!(tip_scratchpad(keys = k.of("scratchpad.show")?))),
            shortcuts: &["scratchpad.show"],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-scratchpad")),
        },
        TipSpec {
            key: "convert-to",
            text: |_| Some(tr!(tip_convert_to())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-writing-model")),
        },
        TipSpec {
            key: "versions",
            text: |k| Some(tr!(tip_versions(keys = k.of("versions.show")?))),
            shortcuts: &["versions.show"],
            shown_when: always,
            follow_up: Some(FollowUp::Command("versions.show")),
        },
        TipSpec {
            key: "fade",
            text: |k| Some(tr!(tip_fade(keys = k.of("view.dim_text")?))),
            shortcuts: &["view.dim_text"],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::Focus)),
        },
        TipSpec {
            key: "add-as-note",
            text: |_| Some(tr!(tip_add_as_note())),
            shortcuts: &[],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "next-scene",
            text: |k| {
                Some(tr!(tip_next_scene(
                    next = k.of("go.next")?,
                    previous = k.of("go.prev")?
                )))
            },
            shortcuts: &["go.next", "go.prev"],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "tips-off",
            text: |_| Some(tr!(tip_tips_off())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::Appearance)),
        },
        TipSpec {
            key: "backup-now",
            text: |_| Some(tr!(tip_backup_now())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-backups-and-versions")),
        },
        TipSpec {
            key: "open-beside",
            text: |_| Some(tr!(tip_open_beside())),
            shortcuts: &[],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "scene-break",
            text: |k| {
                Some(tr!(tip_scene_break(
                    scene = k.of("format.scene_break")?,
                    major = k.of("format.major_scene_break")?
                )))
            },
            shortcuts: &["format.scene_break", "format.major_scene_break"],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "tabs-kept",
            text: |_| Some(tr!(tip_tabs_kept())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::TabsViews)),
        },
        TipSpec {
            key: "names-italics",
            text: |_| Some(tr!(tip_names_italics())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-names-in-italics")),
        },
        TipSpec {
            key: "deleted-back",
            text: |k| Some(tr!(tip_deleted_back(keys = k.of("timeline.show")?))),
            shortcuts: &["timeline.show"],
            shown_when: always,
            follow_up: Some(FollowUp::Command("timeline.show")),
        },
        TipSpec {
            key: "comment",
            text: |k| Some(tr!(tip_comment(keys = k.of("comments.add")?))),
            shortcuts: &["comments.add"],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-comments")),
        },
        TipSpec {
            key: "picture-external",
            text: |_| Some(tr!(tip_picture_external())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-pictures")),
        },
        TipSpec {
            key: "unnumber",
            text: |_| Some(tr!(tip_unnumber())),
            shortcuts: &[],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "text-replacements",
            text: |_| Some(tr!(tip_text_replacements())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::WorkTextReplacements)),
        },
        TipSpec {
            key: "keymap",
            text: |_| Some(tr!(tip_keymap())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::Keymap)),
        },
        TipSpec {
            key: "insert-name",
            text: |_| Some(tr!(tip_insert_name())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-names-in-italics")),
        },
        TipSpec {
            key: "distribute",
            text: |_| Some(tr!(tip_distribute())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-goals-and-pace")),
        },
        TipSpec {
            key: "typewriter",
            text: |_| Some(tr!(tip_typewriter())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::Focus)),
        },
        TipSpec {
            key: "pin-tab",
            text: |k| Some(tr!(tip_pin_tab(keys = k.of("editor.tab.pin")?))),
            shortcuts: &["editor.tab.pin"],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "bell",
            text: |_| Some(tr!(tip_bell())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::Notifications)),
        },
        TipSpec {
            key: "always-forward",
            text: |_| Some(tr!(tip_always_forward())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Command("games.show")),
        },
        TipSpec {
            key: "import-here",
            text: |_| Some(tr!(tip_import_here())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-import-documents")),
        },
        TipSpec {
            key: "suggest-names",
            text: |_| Some(tr!(tip_suggest_names())),
            shortcuts: &[],
            shown_when: |f| !f.suggest_names,
            follow_up: Some(FollowUp::Settings(Pane::Punctuation)),
        },
        TipSpec {
            key: "search-settings",
            text: |_| Some(tr!(tip_search_settings())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Command("app.settings")),
        },
        TipSpec {
            key: "no-break-space",
            text: |k| Some(tr!(tip_no_break_space(keys = k.of("format.mark.nbsp")?))),
            shortcuts: &["format.mark.nbsp"],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "target",
            text: |_| Some(tr!(tip_target())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-goals-and-pace")),
        },
        TipSpec {
            key: "picture-drop",
            text: |_| Some(tr!(tip_picture_drop())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-pictures")),
        },
        TipSpec {
            key: "new-window",
            text: |k| Some(tr!(tip_new_window(keys = k.of("window.new")?))),
            shortcuts: &["window.new"],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "export-comments",
            text: |_| Some(tr!(tip_export_comments())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-export")),
        },
        TipSpec {
            key: "other-names",
            text: |_| Some(tr!(tip_other_names())),
            shortcuts: &[],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "highlight-caret",
            text: |_| Some(tr!(tip_highlight_caret())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::Focus)),
        },
        TipSpec {
            key: "multi-select",
            text: |_| Some(tr!(tip_multi_select())),
            shortcuts: &[],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "replace",
            text: |k| Some(tr!(tip_replace(keys = k.of("search.replace")?))),
            shortcuts: &["search.replace"],
            shown_when: always,
            follow_up: Some(FollowUp::Command("search.replace")),
        },
        TipSpec {
            key: "user-name",
            text: |_| Some(tr!(tip_user_name())),
            shortcuts: &[],
            shown_when: |f| !f.user_name_set,
            follow_up: Some(FollowUp::Settings(Pane::User)),
        },
        TipSpec {
            key: "statuses",
            text: |_| Some(tr!(tip_statuses())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::WorkStatuses)),
        },
        TipSpec {
            key: "footnote",
            text: |k| Some(tr!(tip_footnote(keys = k.of("editor.insert_footnote")?))),
            shortcuts: &["editor.insert_footnote"],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "distraction-free-gear",
            text: |_| Some(tr!(tip_distraction_free_gear())),
            shortcuts: &[],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "french-spacing",
            text: |_| Some(tr!(tip_french_spacing())),
            shortcuts: &[],
            shown_when: |f| f.french && !f.french_spacing,
            follow_up: Some(FollowUp::Settings(Pane::Punctuation)),
        },
        TipSpec {
            key: "scene-language",
            text: |_| Some(tr!(tip_scene_language())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Command("inspector.show")),
        },
        TipSpec {
            key: "save-as-template",
            text: |_| Some(tr!(tip_save_as_template())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::WorkTemplates)),
        },
        TipSpec {
            key: "parts-only",
            text: |_| Some(tr!(tip_parts_only())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-writing-model")),
        },
        TipSpec {
            key: "read-as-exported",
            text: |_| Some(tr!(tip_read_as_exported())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-export")),
        },
        TipSpec {
            key: "corkboard-drop",
            text: |_| Some(tr!(tip_corkboard_drop())),
            shortcuts: &[],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "book-stands",
            text: |_| Some(tr!(tip_book_stands())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Command("statuses.completion")),
        },
        TipSpec {
            key: "resource-drag",
            text: |_| Some(tr!(tip_resource_drag())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-resources")),
        },
        TipSpec {
            key: "text-scale",
            text: |_| Some(tr!(tip_text_scale())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::Appearance)),
        },
        TipSpec {
            key: "theme-duplicate",
            text: |_| Some(tr!(tip_theme_duplicate())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Settings(Pane::Themes)),
        },
        TipSpec {
            key: "show-a-tip",
            text: |_| Some(tr!(tip_show_a_tip())),
            shortcuts: &[],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "trash",
            text: |k| Some(tr!(tip_trash(keys = k.of("trash.show")?))),
            shortcuts: &["trash.show"],
            shown_when: always,
            follow_up: Some(FollowUp::Command("trash.show")),
        },
        TipSpec {
            key: "panels",
            text: |k| Some(tr!(tip_panels(keys = k.of("outline.toggle")?))),
            shortcuts: &["outline.toggle"],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "import-read-only",
            text: |_| Some(tr!(tip_import_read_only())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Help("help-import-projects")),
        },
        TipSpec {
            key: "move-tab-window",
            text: |_| Some(tr!(tip_move_tab_window())),
            shortcuts: &[],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "point-of-view",
            text: |_| Some(tr!(tip_point_of_view())),
            shortcuts: &[],
            shown_when: always,
            follow_up: Some(FollowUp::Command("inspector.show")),
        },
        TipSpec {
            key: "line-break",
            text: |_| {
                Some(tr!(tip_line_break(
                    keys = Keys::fixed(KeyStroke::new(Key::Enter, Modifiers::SHIFT))
                )))
            },
            shortcuts: &[],
            shown_when: always,
            follow_up: None,
        },
        TipSpec {
            key: "binder-move",
            text: |_| {
                Some(tr!(tip_binder_move(
                    up = Keys::fixed(KeyStroke::new(Key::ArrowUp, Modifiers::ALT)),
                    down = Keys::fixed(KeyStroke::new(Key::ArrowDown, Modifiers::ALT))
                )))
            },
            shortcuts: &[],
            shown_when: always,
            follow_up: None,
        },
    ]
}
