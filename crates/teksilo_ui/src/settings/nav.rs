// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The category tree: what pages exist, how they nest, and how to reach one.
//!
//! [`tree_spec`] is the single declaration of order, nesting and membership.
//! Everything else in this module reads it — the `TreeView`'s own model, the
//! "reveal the page we opened at" expansion, each parent page's list of what is
//! under it — so a page cannot be in the tree and missing from its parent's
//! list, which is exactly what happened while three readers each held their own
//! copy of the shape.
//!
//! Split out of `settings.rs` because it is the settings window's *model* and
//! the rest of that file is its view: this half is a pure function of `has_work`
//! and the registered extension pages, testable without building a widget.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use teksilo::canvas::svg::SvgIcon;
use teksilo::data::{KeyedSelectionModel, NodeId, TreeSliceHandle};
use teksilo::i18n::LocalizedString;
use teksilo::prelude::*;
use teksilo::res;
use teksilo::widgets::{IconWidget, TreeViewHandle};

use super::anchor::Anchor;

// ── Category tree model ──────────────────────────────────────────────────────

/// A selectable settings page — a tree *leaf*, or a *parent's own* landing page.
///
/// Identity is [`Pane::id`], a stable string — **not** the discriminant. The
/// discriminant used to be the page's `Switcher` slot, which made "append, never
/// insert" a real rule with a real cost: getting it wrong shifted every later page's
/// content by one, silently, and it shipped that way once. The `Switcher` index is now
/// derived from the pane list itself (see `build`), so declaration order in the enum
/// carries no meaning at all and a variant may be inserted anywhere.
///
/// The string id is what an extension-contributed page would carry, since it cannot be
/// given a variant here; giving the built-ins one now means the two kinds are already
/// addressed the same way.
///
/// A parent is a variant here rather than a separate concept so that it *is* a page
/// everywhere — the tree, the `Switcher`, the search index and the selection signal
/// all take it without a second code path, exactly as [`Pane::Extension`] does.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Pane {
    /// A top-level section's own page: its title and a link to each page under
    /// it (a nested group counts as one entry, linking to its own page).
    Section(Sec),
    /// A nested group's own page — same shape as a section's, one level in.
    Group(GroupKind),
    /// Who is using this installation — the name and initials comments are
    /// signed with. A root page of its own, like [`Pane::Keymap`]: it is one
    /// page's worth of content, so a section wrapping it would be a section with
    /// a single child, and it is about the *person*, which no existing section
    /// is. Deliberately **not** a "Skribisto" parent over the whole tree the way
    /// LibreOffice has one — that shape exists to separate app-wide settings from
    /// per-module ones (Writer, Calc, …), and this app has no modules.
    User,
    Appearance,
    Notifications,
    SceneTypography,
    SynopsisTypography,
    NotesTypography,
    ScratchpadTypography,
    /// Editor ▸ Page layout: the writing column's width, the full views' indent, and
    /// the synopsis and epigraphs around the text. With [`Pane::Focus`],
    /// [`Pane::ImagesFiles`] and [`Pane::TabsViews`] it replaced the one Editor
    /// Behavior page, whose "Writing view" heading had come to hold the focus aids and
    /// an image-insert policy beside the synopsis position.
    PageLayout,
    /// Editor ▸ Focus: typewriter scrolling, the highlight around the caret, and the
    /// fade over the rest of the text.
    Focus,
    /// Editor ▸ Images & files: the answers behind the image-insert prompt's and the
    /// Resources dock's "Don't ask again", and the way to change them.
    ImagesFiles,
    /// Appearance & Behavior ▸ Tabs & views: the tab limit and the container-view
    /// memory. About how the window manages what is open, not about the writing
    /// surface, hence not under Editor.
    TabsViews,
    Goals,
    /// Editor ▸ Writing games — the self-imposed drafting constraints
    /// ("Always forward"). Its own page rather than a corner of the page-layout
    /// or focus pages: the switch at the top of it is per-session state, not a
    /// setting, which is a distinction that needs room to be explained.
    Games,
    MarginLane,
    Corkboard,
    Dictionaries,
    Autosave,
    /// Backup & Sync ▸ Sync: a project kept in a folder shared between computers.
    Sync,
    ExportFormats,
    /// Compile & Export ▸ Paratext structures — the front/back matter catalogue.
    Paratext,
    Keymap,
    /// Per-project "Work: `<name>` ▸ Structure" — chapter mode (folder vs flat).
    WorkStructure,
    /// Per-project "Work: `<name>` ▸ Punctuation" — the house style this
    /// project's prose follows. ("Smart punctuation" is the *group heading*
    /// inside the page, not the page's own label.)
    ///
    /// ⚠ Its label is deliberately **not** `settings-page-punctuation`: that key
    /// names the application-level [`Pane::Punctuation`] below, and while the two
    /// shared it the rail carried two rows reading the same word one section
    /// apart — Scrivener's Preferences-vs-Project-Settings confusion reproduced
    /// inside a single tree, and the one place the single-tree decision leaked.
    /// The distinguishing descriptions existed but render only on a parent's
    /// landing page, never on the row itself.
    WorkPunctuation,
    /// Application-level "Editor ▸ Punctuation defaults" — the tier every project
    /// follows unless it takes an override of its own.
    Punctuation,
    /// General backup ("Copies de secours") policy (under Backup & Sync).
    Backup,
    /// Per-project backup override (under the open Work's section).
    WorkBackup,
    /// Per-project spell-check language(s) (under the open Work's section).
    WorkLanguage,
    /// Per-project personal dictionary (under the open Work's section).
    WorkDictionary,
    /// The app-wide master spell-check switch (under Spelling, above Dictionaries).
    Spellcheck,
    /// Per-project tag palette (under the open Work's section).
    WorkTags,
    /// Per-project workflow ladder — the status vocabulary and its order
    /// (under the open Work's section, beside Tags).
    WorkStatuses,
    /// Per-project author name (under the open Work's section).
    WorkAuthor,
    /// Per-project custom replacement lexicon (under the open Work's section).
    WorkTextReplacements,
    /// Distraction-free mode's own typography bundle (nested under Editor ▸
    /// Typography, alongside Scene/Synopsis/Notes/Corkboard).
    DistractionFree,
    /// The **theme library** (the shipped themes and the writer's own), for the
    /// interface and for distraction-free mode alike.
    Themes,
    /// Per-project note templates (under the open Work's section, beside Tags).
    WorkTemplates,
    /// Per-project resources attached to nothing (under the open Work's section, after
    /// Templates): attach them, delete them, export copies.
    WorkResources,
    /// A page an extension contributed, carrying its registered id.
    ///
    /// A variant rather than a separate parallel concept, so a contributed page
    /// *is* a page everywhere: the tree, the switcher, the search index and the
    /// selection signal all take it without a second code path. `&'static str`
    /// keeps `Pane` `Copy`, which the `HashMap<Pane, NodeId>` and `Signal<Pane>`
    /// below both rely on — and an extension's id is a literal anyway.
    Extension(&'static str),
}

impl Pane {
    /// Stable identity, not shown to the writer.
    ///
    /// Deliberately not derived from the discriminant: the point is that reordering or
    /// inserting a variant must not change what a page *is*. An extension page would
    /// namespace its own (`"ext.style"`).
    ///
    /// ⚠ Persisted: `crate::SETTINGS_LAST_PAGE_KEY` stores the id of the page shown
    /// last. Renaming one only sends the window to its default page once, but keep
    /// them stable all the same.
    pub(crate) fn id(self) -> &'static str {
        match self {
            // Prefixed, because a parent and one of its pages may well share a
            // word: Backup & Sync already holds a page called Backups, and
            // "backup" can only mean one of them.
            Pane::Section(s) => s.id(),
            Pane::Group(g) => g.id(),
            Pane::User => "user",
            Pane::Appearance => "appearance",
            Pane::Notifications => "notifications",
            Pane::SceneTypography => "scene-typography",
            Pane::SynopsisTypography => "synopsis-typography",
            Pane::NotesTypography => "notes-typography",
            Pane::ScratchpadTypography => "scratchpad-typography",
            Pane::PageLayout => "page-layout",
            Pane::Focus => "focus",
            Pane::ImagesFiles => "images-files",
            Pane::TabsViews => "tabs-views",
            Pane::Goals => "goals",
            Pane::Games => "games",
            Pane::MarginLane => "margin_lane",
            Pane::Corkboard => "corkboard",
            Pane::Dictionaries => "dictionaries",
            Pane::Autosave => "autosave",
            Pane::Sync => "sync",
            Pane::ExportFormats => "export-formats",
            Pane::Paratext => "paratext",
            Pane::Keymap => "keymap",
            Pane::WorkStructure => "work-structure",
            Pane::WorkPunctuation => "work-punctuation",
            Pane::Punctuation => "punctuation",
            Pane::Backup => "backup",
            Pane::WorkBackup => "work-backup",
            Pane::WorkLanguage => "work-language",
            Pane::WorkDictionary => "work-dictionary",
            Pane::Spellcheck => "spellcheck",
            Pane::WorkTags => "work-tags",
            Pane::WorkStatuses => "work-statuses",
            Pane::WorkAuthor => "work-author",
            Pane::WorkTextReplacements => "work-text-replacements",
            Pane::DistractionFree => "distraction-free",
            Pane::Themes => "themes",
            Pane::WorkTemplates => "work-templates",
            Pane::WorkResources => "work-resources",
            // Already namespaced by `settings_ext::register_page`, which refuses
            // an id without a dot.
            Pane::Extension(id) => id,
        }
    }

    pub(crate) fn label(self) -> LocalizedString {
        match self {
            // The Work section's row and page read "Work: `<title>`"; the title
            // is not the enum's to know, so the two places that show it compose
            // it themselves (`build_tree`'s row closure, `section_title`).
            Pane::Section(s) => s.label(),
            Pane::Group(g) => g.label(),
            Pane::User => tr!(settings_page_user()),
            Pane::Appearance => tr!(settings_page_appearance()),
            Pane::Notifications => tr!(settings_page_notifications()),
            Pane::SceneTypography => tr!(settings_page_scene()),
            Pane::SynopsisTypography => tr!(settings_page_synopsis()),
            Pane::NotesTypography => tr!(settings_page_notes()),
            Pane::ScratchpadTypography => tr!(settings_page_scratchpad()),
            Pane::PageLayout => tr!(settings_page_page_layout()),
            Pane::Focus => tr!(settings_page_focus()),
            Pane::ImagesFiles => tr!(settings_page_images_files()),
            Pane::TabsViews => tr!(settings_page_tabs_views()),
            Pane::Goals => tr!(settings_page_goals()),
            Pane::Games => tr!(settings_page_games()),
            Pane::MarginLane => tr!(settings_page_margin_lane()),
            Pane::Corkboard => tr!(settings_page_corkboard()),
            Pane::Dictionaries => tr!(settings_page_dictionaries()),
            Pane::Autosave => tr!(settings_page_autosave()),
            Pane::Sync => tr!(settings_page_sync()),
            Pane::ExportFormats => tr!(settings_page_export()),
            Pane::Paratext => tr!(settings_page_paratext()),
            Pane::Keymap => tr!(settings_page_keymap()),
            Pane::WorkStructure => tr!(settings_page_structure()),
            // Not `settings-page-punctuation` — that is the app-level page's
            // ("Punctuation defaults") — and not `settings-group-punctuation`
            // either, which is the *group* heading inside this very page
            // ("Smart punctuation") and read as a second app-level page in the
            // rail. This page has a label of its own. See this variant's own
            // doc comment.
            Pane::WorkPunctuation => tr!(settings_page_work_punctuation()),
            Pane::Punctuation => tr!(settings_page_punctuation()),
            Pane::Backup => tr!(settings_page_backup()),
            Pane::WorkBackup => tr!(settings_page_work_backup()),
            Pane::WorkLanguage => tr!(settings_page_language()),
            Pane::WorkDictionary => tr!(settings_page_personal_dictionary()),
            Pane::WorkTags => tr!(settings_page_tags()),
            Pane::WorkStatuses => tr!(settings_page_statuses()),
            Pane::WorkTemplates => tr!(settings_page_templates()),
            Pane::WorkResources => tr!(settings_page_resources()),
            // Resolved through the registry rather than stored, so a runtime
            // locale switch reaches a contributed page's label too. A page that
            // has since been unregistered falls back to its id — visible, and
            // better than an empty row.
            Pane::Extension(id) => crate::settings_ext::registered_pages()
                .iter()
                .find(|p| p.id == id)
                .map(|p| (p.label)())
                .unwrap_or_else(|| lit!(id.to_string())),
            Pane::WorkAuthor => tr!(settings_page_author()),
            Pane::WorkTextReplacements => tr!(settings_page_text_replacements()),
            Pane::Spellcheck => tr!(settings_page_spellcheck()),
            Pane::DistractionFree => tr!(settings_page_distraction_free()),
            Pane::Themes => tr!(settings_page_themes()),
        }
    }

    /// The one line that says what is on this page — the gloss under its link on
    /// its parent's page, and (for a parent) the lead under its own title.
    ///
    /// `None` only for an extension's page: [`crate::settings_ext::SettingsPage`]
    /// carries a label and no description, and giving it one would break every
    /// downstream construction of that struct for a line the app cannot write
    /// itself. A link with nothing under it is the honest rendering.
    pub(crate) fn description(self) -> Option<LocalizedString> {
        Some(match self {
            Pane::Section(s) => s.description(),
            Pane::Group(g) => g.description(),
            Pane::User => tr!(settings_desc_user()),
            Pane::Appearance => tr!(settings_desc_appearance()),
            Pane::Notifications => tr!(settings_desc_notifications()),
            Pane::SceneTypography => tr!(settings_desc_scene()),
            Pane::SynopsisTypography => tr!(settings_desc_synopsis()),
            Pane::NotesTypography => tr!(settings_desc_notes()),
            Pane::ScratchpadTypography => tr!(settings_desc_scratchpad()),
            Pane::PageLayout => tr!(settings_desc_page_layout()),
            Pane::Focus => tr!(settings_desc_focus()),
            Pane::ImagesFiles => tr!(settings_desc_images_files()),
            Pane::TabsViews => tr!(settings_desc_tabs_views()),
            Pane::Goals => tr!(settings_desc_goals()),
            Pane::Games => tr!(settings_desc_games()),
            Pane::MarginLane => tr!(settings_desc_margin_lane()),
            Pane::Corkboard => tr!(settings_desc_corkboard()),
            Pane::Dictionaries => tr!(settings_desc_dictionaries()),
            Pane::Autosave => tr!(settings_desc_autosave()),
            Pane::Sync => tr!(settings_desc_sync()),
            Pane::ExportFormats => tr!(settings_desc_export()),
            Pane::Paratext => tr!(settings_desc_paratext()),
            Pane::Keymap => tr!(settings_desc_keymap()),
            Pane::WorkStructure => tr!(settings_desc_structure()),
            Pane::WorkPunctuation => tr!(settings_desc_work_punctuation()),
            Pane::Punctuation => tr!(settings_desc_punctuation()),
            Pane::Backup => tr!(settings_desc_backup()),
            Pane::WorkBackup => tr!(settings_desc_work_backup()),
            Pane::WorkLanguage => tr!(settings_desc_language()),
            Pane::WorkDictionary => tr!(settings_desc_personal_dictionary()),
            Pane::WorkTags => tr!(settings_desc_tags()),
            Pane::WorkStatuses => tr!(settings_desc_statuses()),
            Pane::WorkTemplates => tr!(settings_desc_templates()),
            Pane::WorkResources => tr!(settings_desc_resources()),
            Pane::WorkAuthor => tr!(settings_desc_author()),
            Pane::WorkTextReplacements => tr!(settings_desc_text_replacements()),
            Pane::Spellcheck => tr!(settings_desc_spellcheck()),
            Pane::DistractionFree => tr!(settings_desc_distraction_free()),
            Pane::Themes => tr!(settings_desc_themes()),
            Pane::Extension(_) => return None,
        })
    }

    /// Words that lead to this page in the settings search though the page
    /// shows none of them: what a writer calls the thing ("hotkeys" for the
    /// Keymap, "dark mode" for the themes). Never displayed. Each locale gives
    /// its own, in one message, separated by commas.
    pub(crate) fn search_words(self) -> Option<LocalizedString> {
        Some(match self {
            Pane::User => tr!(settings_also_user()),
            Pane::Appearance => tr!(settings_also_appearance()),
            Pane::Themes => tr!(settings_also_themes()),
            Pane::Notifications => tr!(settings_also_notifications()),
            Pane::TabsViews => tr!(settings_also_tabs_views()),
            Pane::SceneTypography => tr!(settings_also_typography()),
            Pane::PageLayout => tr!(settings_also_page_layout()),
            Pane::Focus => tr!(settings_also_focus()),
            Pane::ImagesFiles => tr!(settings_also_images_files()),
            Pane::MarginLane => tr!(settings_also_margin_lane()),
            Pane::Goals => tr!(settings_also_goals()),
            Pane::Games => tr!(settings_also_games()),
            Pane::Corkboard => tr!(settings_also_corkboard()),
            Pane::DistractionFree => tr!(settings_also_distraction_free()),
            Pane::Spellcheck => tr!(settings_also_spellcheck()),
            Pane::Dictionaries => tr!(settings_also_dictionaries()),
            Pane::Punctuation => tr!(settings_also_punctuation()),
            Pane::Autosave => tr!(settings_also_autosave()),
            Pane::Sync => tr!(settings_also_sync()),
            Pane::Backup => tr!(settings_also_backup()),
            Pane::ExportFormats => tr!(settings_also_export()),
            Pane::Paratext => tr!(settings_also_paratext()),
            Pane::Keymap => tr!(settings_also_keymap()),
            Pane::WorkStructure => tr!(settings_also_structure()),
            Pane::WorkAuthor => tr!(settings_also_author()),
            Pane::WorkStatuses => tr!(settings_also_statuses()),
            Pane::WorkTags => tr!(settings_also_tags()),
            Pane::WorkTemplates => tr!(settings_also_templates()),
            Pane::WorkResources => tr!(settings_also_resources()),
            Pane::WorkLanguage => tr!(settings_also_language()),
            Pane::WorkDictionary => tr!(settings_also_personal_dictionary()),
            Pane::WorkTextReplacements => tr!(settings_also_text_replacements()),
            Pane::SynopsisTypography => tr!(settings_also_typography()),
            Pane::NotesTypography => tr!(settings_also_typography()),
            Pane::ScratchpadTypography => tr!(settings_also_typography()),
            Pane::WorkPunctuation => tr!(settings_also_punctuation()),
            Pane::WorkBackup => tr!(settings_also_backup()),
            Pane::Section(_) | Pane::Group(_) | Pane::Extension(_) => return None,
        })
    }

    /// Leading icon in the tree: every section, plus the two top-level leaves
    /// (design shows no icons on the indented sub-pages, groups included).
    pub(crate) fn icon(self) -> Option<IconWidget> {
        let svg = match self {
            Pane::Section(s) => s.icon_svg(),
            Pane::User => res!("assets/icons/settings/user.svg"),
            Pane::Keymap => res!("assets/icons/settings/keymap.svg"),
            _ => return None,
        };
        Some(IconWidget::from_svg_icon(svg).icon_size(16.0))
    }
}

/// A top-level category — a tree *branch*, and (since it has children to list) a
/// page of its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Sec {
    AppearanceBehaviour,
    Editor,
    Spelling,
    BackupSync,
    CompileExport,
    /// The open project. Its displayed label is "Work: `<title>`" (the title is
    /// filled in at tree-build time — the enum stays data-free / `Copy`).
    Work,
    /// Pages contributed through `settings_ext`. Present only when something is
    /// registered, and last, so an install with no extensions is unchanged.
    ///
    /// One fixed section rather than a parent each registration names: letting a
    /// registration address the app's own tree would make that tree's shape a
    /// compatibility promise, and rearranging Settings is ordinary work.
    Extensions,
}

impl Sec {
    /// Stable identity of the section's own page — `section-`-prefixed, see
    /// [`Pane::id`].
    pub(crate) fn id(self) -> &'static str {
        match self {
            Sec::AppearanceBehaviour => "section-appearance-behaviour",
            Sec::Editor => "section-editor",
            Sec::Spelling => "section-spelling",
            Sec::BackupSync => "section-backup-sync",
            Sec::CompileExport => "section-compile-export",
            Sec::Work => "section-work",
            Sec::Extensions => "section-extensions",
        }
    }

    pub(crate) fn label(self) -> LocalizedString {
        match self {
            Sec::AppearanceBehaviour => tr!(settings_sec_appearance_behaviour()),
            Sec::Editor => tr!(settings_sec_editor()),
            Sec::Spelling => tr!(settings_sec_spelling()),
            Sec::BackupSync => tr!(settings_sec_backup()),
            Sec::CompileExport => tr!(settings_sec_compile()),
            Sec::Work => tr!(settings_sec_work()),
            Sec::Extensions => tr!(settings_sec_extensions()),
        }
    }

    /// The lead line under the section's title on its own page.
    pub(crate) fn description(self) -> LocalizedString {
        match self {
            Sec::AppearanceBehaviour => tr!(settings_desc_sec_appearance_behaviour()),
            Sec::Editor => tr!(settings_desc_sec_editor()),
            Sec::Spelling => tr!(settings_desc_sec_spelling()),
            Sec::BackupSync => tr!(settings_desc_sec_backup()),
            Sec::CompileExport => tr!(settings_desc_sec_compile()),
            Sec::Work => tr!(settings_desc_sec_work()),
            Sec::Extensions => tr!(settings_desc_sec_extensions()),
        }
    }

    pub(crate) fn icon_svg(self) -> &'static SvgIcon {
        match self {
            Sec::AppearanceBehaviour => res!("assets/icons/settings/appearance.svg"),
            Sec::Editor => res!("assets/icons/settings/editor.svg"),
            Sec::Spelling => res!("assets/icons/settings/spelling.svg"),
            Sec::BackupSync => res!("assets/icons/settings/backup.svg"),
            Sec::CompileExport => res!("assets/icons/settings/compile.svg"),
            Sec::Work => res!("assets/icons/binder/book.svg"),
            // No icon of its own to ship; the section reads by its label like the
            // nested groups do.
            Sec::Extensions => res!("assets/icons/settings/appearance.svg"),
        }
    }
}

/// A nested grouping node *inside* a section — one level deeper than [`Sec`],
/// for a cluster of pages that would otherwise crowd their section's flat
/// list. Currently only Editor ▸ Typography: Scene / Synopsis / Notes /
/// Corkboard / Distraction-free (the shared Typeface/Size/Line height/
/// First-line indent shape) plus the Distraction-free theme library. It has a
/// page of its own, like a section, and no icon (design shows icons only on
/// top-level sections plus the Keymap leaf — a nested group is indented like any
/// other sub-page).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum GroupKind {
    Typography,
}

impl GroupKind {
    /// Stable identity of the group's own page — `group-`-prefixed, see
    /// [`Pane::id`].
    pub(crate) fn id(self) -> &'static str {
        match self {
            GroupKind::Typography => "group-typography",
        }
    }

    pub(crate) fn label(self) -> LocalizedString {
        match self {
            GroupKind::Typography => tr!(settings_group_typography()),
        }
    }

    /// The lead line under the group's title on its own page.
    pub(crate) fn description(self) -> LocalizedString {
        match self {
            GroupKind::Typography => tr!(settings_desc_group_typography()),
        }
    }
}

// ── The category tree, as data ───────────────────────────────────────────────

/// One entry under a section: a page, or a nested group with pages of its own.
#[derive(Clone)]
pub(crate) enum Branch {
    Page(Pane),
    Group(GroupKind, Vec<Pane>),
}

/// One top-level row of the tree: a section with its branches, or a page that is
/// a root in its own right (Keymap).
#[derive(Clone)]
pub(crate) enum Root {
    Section(Sec, Vec<Branch>),
    Page(Pane),
}

/// **The** shape of the category tree — order, nesting and membership, in one place.
///
/// Three readers derive everything they need from this: the `TreeView`'s model
/// ([`super::tree::build_tree`]), the "reveal the page we opened at" expansion
/// ([`ancestors_of`]), and each parent's own page, which lists what is under it
/// ([`children_of`]). They used to hold that knowledge separately — a `section_of`
/// match written out by hand beside the insert calls — which is how a page ends up
/// in the tree but missing from its parent's list, or reachable but never revealed.
///
/// `has_work` adds the open project's section; `extension_pages` are the ids
/// `settings_ext` has registered, in registration order (empty ⇒ no Extensions
/// section at all, so an install with no extensions gets exactly the tree it had).
pub(crate) fn tree_spec(has_work: bool, extension_pages: &[&'static str]) -> Vec<Root> {
    let mut roots = vec![
        // First, and a root in its own right. It is the one thing a new install
        // wants filled in once and then never again, and every section below it
        // is about the app's behaviour rather than about the person using it.
        Root::Page(Pane::User),
        Root::Section(
            Sec::AppearanceBehaviour,
            vec![
                Branch::Page(Pane::Appearance),
                // Beside Appearance, which picks among them. One library for
                // the interface and for distraction-free mode, so it is not
                // under Editor, where the mode's own page is.
                Branch::Page(Pane::Themes),
                Branch::Page(Pane::Notifications),
                // Here rather than under Editor: how many tabs stay open and which
                // view a container opens on are about how the window manages what is
                // open, and the Editor section is the writing surface.
                Branch::Page(Pane::TabsViews),
            ],
        ),
        Root::Section(
            Sec::Editor,
            vec![
                // The typography-shaped pages (Scene / Synopsis / Notes / Scratchpad /
                // Corkboard / Distraction-free — all four fields plus
                // font/size/line-height/indent) live under their own nested
                // group rather than as six more flat siblings in an
                // already-crowded Editor list.
                Branch::Group(
                    GroupKind::Typography,
                    vec![
                        Pane::SceneTypography,
                        Pane::SynopsisTypography,
                        Pane::NotesTypography,
                        Pane::ScratchpadTypography,
                        Pane::Corkboard,
                        Pane::DistractionFree,
                    ],
                ),
                Branch::Page(Pane::PageLayout),
                Branch::Page(Pane::Focus),
                // Beside Focus: both are about what the editor does around the
                // words, rather than about how the page looks.
                Branch::Page(Pane::MarginLane),
                Branch::Page(Pane::ImagesFiles),
                // The other set of switches that change what happens as the writer
                // types, rather than how the page looks.
                Branch::Page(Pane::Punctuation),
                Branch::Page(Pane::Goals),
                // Beside Goals: both are about what the writer is asking of
                // themselves while drafting, rather than about how the page looks.
                Branch::Page(Pane::Games),
            ],
        ),
        Root::Section(
            Sec::Spelling,
            vec![
                Branch::Page(Pane::Spellcheck),
                Branch::Page(Pane::Dictionaries),
            ],
        ),
        Root::Section(
            Sec::BackupSync,
            vec![
                Branch::Page(Pane::Autosave),
                Branch::Page(Pane::Backup),
                Branch::Page(Pane::Sync),
            ],
        ),
        Root::Section(
            Sec::CompileExport,
            vec![
                Branch::Page(Pane::ExportFormats),
                Branch::Page(Pane::Paratext),
            ],
        ),
        Root::Page(Pane::Keymap),
    ];

    // The open project's own section (multi-project-ready): shown only when a Work
    // is open, labelled "Work: `<title>`" by whoever renders it.
    if has_work {
        roots.push(Root::Section(
            Sec::Work,
            vec![
                // Author leads the section: it is the one field about the *book*
                // rather than about how the app handles it.
                Branch::Page(Pane::WorkAuthor),
                Branch::Page(Pane::WorkStructure),
                Branch::Page(Pane::WorkLanguage),
                Branch::Page(Pane::WorkBackup),
                Branch::Page(Pane::WorkDictionary),
                Branch::Page(Pane::WorkTags),
                // Beside the tag palette: the project's other per-item vocabulary,
                // and the one whose ORDER is data — which is why it is a page of its
                // own rather than a section of the Tags one.
                Branch::Page(Pane::WorkStatuses),
                // Beside the tag palette: the other per-project catalogue the
                // writer curates and that travels inside the `.skrib`.
                Branch::Page(Pane::WorkTemplates),
                // After Templates: the files and links the project carries, the ones
                // no item holds any more found and dealt with here.
                Branch::Page(Pane::WorkResources),
                // Beside the personal dictionary and the tag palette: the third
                // per-project vocabulary the writer curates.
                Branch::Page(Pane::WorkTextReplacements),
                // Next to the lexicon: the other thing that rewrites prose as it
                // is typed, and the other one that travels inside the `.skrib`.
                Branch::Page(Pane::WorkPunctuation),
            ],
        ));
    }

    // Anything an extension registered, last and only when there is something.
    if !extension_pages.is_empty() {
        roots.push(Root::Section(
            Sec::Extensions,
            extension_pages
                .iter()
                .map(|id| Branch::Page(Pane::Extension(id)))
                .collect(),
        ));
    }

    roots
}

/// Every page linked from `parent`'s own page, in tree order.
///
/// A section lists its pages, a nested group counted as **one** entry (linking to
/// the group's own page rather than flattening six pages into its parent's list);
/// a group lists its pages. Anything that is not a parent has no children.
pub(crate) fn children_of(spec: &[Root], parent: Pane) -> Vec<Pane> {
    for root in spec {
        let Root::Section(sec, branches) = root else {
            continue;
        };
        if parent == Pane::Section(*sec) {
            return branches
                .iter()
                .map(|b| match b {
                    Branch::Page(p) => *p,
                    Branch::Group(g, _) => Pane::Group(*g),
                })
                .collect();
        }
        for branch in branches {
            if let Branch::Group(g, pages) = branch
                && parent == Pane::Group(*g)
            {
                return pages.clone();
            }
        }
    }
    Vec::new()
}

/// The rows that must be expanded for `pane`'s own row to be visible — its
/// section, then its group if it sits in one. Empty for a root.
pub(crate) fn ancestors_of(spec: &[Root], pane: Pane) -> Vec<Pane> {
    for root in spec {
        let Root::Section(sec, branches) = root else {
            continue;
        };
        for branch in branches {
            match branch {
                Branch::Page(p) if *p == pane => return vec![Pane::Section(*sec)],
                Branch::Group(g, pages) => {
                    if pane == Pane::Group(*g) {
                        return vec![Pane::Section(*sec)];
                    }
                    if pages.contains(&pane) {
                        return vec![Pane::Section(*sec), Pane::Group(*g)];
                    }
                }
                Branch::Page(_) => {}
            }
        }
    }
    Vec::new()
}

/// Every pane the tree places, parents included — the `Switcher` must carry a
/// body for each, and nothing may appear twice.
pub(crate) fn all_panes(spec: &[Root]) -> Vec<Pane> {
    let mut out = Vec::new();
    for root in spec {
        match root {
            Root::Page(p) => out.push(*p),
            Root::Section(sec, branches) => {
                out.push(Pane::Section(*sec));
                for branch in branches {
                    match branch {
                        Branch::Page(p) => out.push(*p),
                        Branch::Group(g, pages) => {
                            out.push(Pane::Group(*g));
                            out.extend(pages.iter().copied());
                        }
                    }
                }
            }
        }
    }
    out
}

/// Whether this tree places `pane`. For the tests that hold a link to a page
/// (a tip's "Show me") to a page that is really there.
#[cfg(test)]
pub(crate) fn pane_is_placed(spec: &[Root], pane: Pane) -> bool {
    all_panes(spec).contains(&pane)
}

/// The page whose [`Pane::id`] is `id`, if this tree places one.
///
/// How the page shown last comes back (`crate::SETTINGS_LAST_PAGE_KEY`). Looked
/// up in the tree the window is about to show rather than in a table of every
/// variant, so a page that is not there this time resolves to `None` and the
/// window opens on its default instead: a Work page in the Launcher, which has
/// no Work section, or an extension page whose extension is gone.
///
/// The theme library was once Editor ▸ Typography ▸ Distraction-free themes;
/// a setting written then still names it by that page's id.
pub(crate) fn pane_by_id(spec: &[Root], id: &str) -> Option<Pane> {
    let id = match id {
        "distraction-free-themes" => Pane::Themes.id(),
        other => other,
    };
    all_panes(spec).into_iter().find(|pane| pane.id() == id)
}

/// Jumping to a page from somewhere other than its own tree row: a search
/// suggestion, or a link on a parent's page.
///
/// All three have to do the same three things — **reveal** the target's row,
/// move the tree's highlight onto it and switch the right-hand pane — and a
/// per-project page resolves to no tree node at all when nothing is open, in
/// which case the pane still switches, landing on that page's "no project"
/// placeholder. Correct either way.
#[derive(Clone)]
pub(crate) struct Navigator {
    pub(crate) selection: KeyedSelectionModel<NodeId>,
    pub(crate) nodes: Rc<HashMap<Pane, NodeId>>,
    pub(crate) selected_pane: Signal<Pane>,
    /// The rail's own expand/collapse set, so a jump can open the rows its
    /// target hides behind.
    ///
    /// A **handle onto the `TreeView`'s slice**, not a slice of its own: two
    /// slices over one `TreeModel` keep completely independent expand state, so
    /// a fresh one would fold and unfold a tree nobody is looking at. `None`
    /// only on `TreeView::from_source` (which owns its expand state elsewhere)
    /// — the rail is not built that way, and a `None` here costs the reveal
    /// rather than correctness.
    pub(crate) reveal: Option<TreeSliceHandle<Pane>>,
    /// The rail itself, to scroll it to the row gone to. `None` in a headless
    /// test that builds no rail.
    pub(crate) rail: Option<TreeViewHandle>,
    /// The shape the ancestors are read out of — the same `Rc` the rail, the
    /// breadcrumbs and the search index share.
    pub(crate) spec: Rc<Vec<Root>>,
    /// Where each page is, so [`Self::enter`] can take the reader into one.
    pub(crate) focus: PageFocus,
}

/// Which page widget shows which [`Pane`], so a jump can put the keyboard focus on
/// the page it lands on.
///
/// The pages sit in a `Switcher` that mounts each one the first time it is shown, and
/// shows a newly selected one only at the next layout pass. A focus request sent
/// into the `Switcher` at the moment of the jump therefore landed in the page being
/// left, which was then put away with the focus inside it: the reader lost the focus.
/// Instead, each page registers itself here as it is mounted (`content::PageRoot`),
/// and a jump asks for *its* page: teksilo enters a page that is mounted but not yet
/// shown as soon as the layout wakes it, and a page not mounted yet takes the focus
/// itself when it is.
#[derive(Clone, Default)]
pub(crate) struct PageFocus {
    pages: Rc<RefCell<HashMap<Pane, WidgetId>>>,
    pending: Rc<RefCell<Option<(Pane, Arrival)>>>,
}

/// Where in a page a jump is going.
#[derive(Clone, Debug)]
pub(crate) enum Arrival {
    /// The page's first Tab stop, which is its first setting (see `pane_frame`).
    Top,
    /// One setting of the page: a search hit.
    At(Anchor),
}

impl Arrival {
    /// Carry the jump out, on a page that is mounted.
    ///
    /// A hit whose setting has built no widget sits in a part of the page that
    /// is not there right now. The reader is put in the page first: the page
    /// is the right one. The arrival is still made, because the setting may
    /// say what shows its part (the other segment of an editor), or which
    /// sentence stands in its place (see [`Anchor::arrive`]).
    pub(crate) fn land(&self, page: WidgetId, ctx: &mut EventContext) {
        match self {
            Arrival::At(anchor) => {
                if !anchor.is_mounted() {
                    ctx.request_focus_into(page);
                }
                anchor.arrive(ctx);
            }
            Arrival::Top => ctx.request_focus_into(page),
        }
    }
}

impl std::fmt::Debug for PageFocus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PageFocus")
            .field("mounted", &self.pages.borrow().len())
            .field(
                "pending",
                &self.pending.borrow().as_ref().map(|(pane, _)| *pane),
            )
            .finish()
    }
}

impl PageFocus {
    /// Put the focus on `pane`'s page: its first Tab stop, which is its first setting
    /// (see `pane_frame`).
    pub(crate) fn enter(&self, pane: Pane, ctx: &mut EventContext) {
        self.arrive(pane, Arrival::Top, ctx);
    }

    /// Take the reader into `pane`'s page, at `arrival`: now if the page is mounted,
    /// when it is otherwise.
    pub(crate) fn arrive(&self, pane: Pane, arrival: Arrival, ctx: &mut EventContext) {
        let mounted = self.pages.borrow().get(&pane).copied();
        match mounted {
            Some(page) => {
                *self.pending.borrow_mut() = None;
                arrival.land(page, ctx);
            }
            None => *self.pending.borrow_mut() = Some((pane, arrival)),
        }
    }

    /// Record a page as it is mounted. `Some` when a jump is waiting for this page,
    /// which then carries it out itself.
    pub(crate) fn mounted(&self, pane: Pane, page: WidgetId) -> Option<Arrival> {
        self.pages.borrow_mut().insert(pane, page);
        let mut pending = self.pending.borrow_mut();
        match pending.take() {
            Some((waiting, arrival)) if waiting == pane => Some(arrival),
            other => {
                *pending = other;
                None
            }
        }
    }
}

impl Navigator {
    /// [`Self::go`], then into the page: the reader who followed a link, a crumb or
    /// a search suggestion lands on the page's first setting. Focus used to stay on
    /// what was activated, which on a crumb or a link is a control of the page being
    /// left: it went away with that page, and the focus with it.
    pub(crate) fn enter(&self, pane: Pane, ctx: &mut EventContext) {
        self.go(pane);
        self.focus.enter(pane, ctx);
    }

    /// [`Self::go`], then to one setting of the page: where a search hit leads.
    /// With no anchor it is [`Self::enter`].
    pub(crate) fn enter_at(&self, pane: Pane, anchor: Option<Anchor>, ctx: &mut EventContext) {
        self.go(pane);
        let arrival = anchor.map_or(Arrival::Top, Arrival::At);
        self.focus.arrive(pane, arrival, ctx);
    }

    /// Reveal, highlight, switch — in that order.
    ///
    /// **The reveal is not a nicety.** Editor and its nested Typography group
    /// start collapsed (see `tree::DEFAULT_COLLAPSED`), and so do Spelling,
    /// Backup & Sync and Compile & Export. Selecting a node inside a collapsed
    /// branch used to leave the highlight on a row that is not rendered: the
    /// pane switched, the rail went on showing the section, and the window
    /// disagreed with its own tree — the exact failure the parents' landing
    /// pages were added to end. It reached every one of this type's callers:
    /// a search suggestion for "Scene", the `Typography` link on the Editor
    /// page, and the ancestor crumbs above a typography page.
    ///
    /// It became reachable on *every* window when the panel stopped opening at
    /// Editor ▸ Typography ▸ Scene — landing there had been expanding those two
    /// rows on open as a side effect, which hid the bug behind the one branch
    /// people navigate most.
    pub(crate) fn go(&self, pane: Pane) {
        if let Some(reveal) = &self.reveal {
            for ancestor in ancestors_of(&self.spec, pane) {
                if let Some(id) = self.nodes.get(&ancestor) {
                    reveal.expand(*id);
                }
            }
        }
        if let Some(id) = self.nodes.get(&pane) {
            self.selection.select(*id);
            self.scroll_rail_to(*id);
        }
        self.selected_pane.set(pane);
    }

    /// Bring the row of `node` into the rail's view, moving the rail no further
    /// than that takes.
    ///
    /// The tree scrolls to its selection only when it holds the focus, and a
    /// jump is made from somewhere else: a link on a page, a crumb, a search
    /// result chosen while the results stand where the tree was. Work ▸ Text
    /// replacements is the last of some thirty rows in a rail that shows about
    /// eighteen, so its page opened with the highlight below the fold. Asked
    /// after the ancestors are unfolded, so the row has a place to scroll to.
    fn scroll_rail_to(&self, node: NodeId) {
        let (Some(rail), Some(rows)) = (&self.rail, &self.reveal) else {
            return;
        };
        let row = (0..rows.visible_count()).find(|at| rows.visible_node_id(*at) == Some(node));
        if let Some(row) = row {
            rail.ensure_index_visible(row);
        }
    }
}
