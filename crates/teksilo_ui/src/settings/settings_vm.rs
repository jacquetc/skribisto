// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `SettingsViewModel` — a facade over the persisted UI settings.
//!
//! Store-backed: holds only cached settings `Signal`s, so every instance is a
//! view over the same live state. Rebuild it anywhere via
//! `SettingsViewModel::new(ctx.settings())`. Ambient app mutations (theme/locale)
//! reach the live app through an `EventContext`; pure-state ops (column width,
//! editor typography) do not.
//!
//! The full-preferences window (`settings.rs`'s `SettingsPanel`) binds these signals
//! into its category panes. Theme and interface language are driven there by the
//! framework's drop-in `ThemeSwitcher` / `LanguageSwitcher` (which apply live via
//! `EventContext`); this VM still owns the persisted `dark` / `locale` mirrors so
//! `App` can keep `DARK_KEY` / `LOCALE_KEY` in sync for the startup restore.

use teksilo::prelude::*;
use teksilo::widgets::SegmentId;

use crate::tabs::shared::segments as seg; // EventContext, Signal, intui
use teksilo::settings::SettingsStore;

use frontend::common::entities::{BinderItemRole, BinderItemSubRole};
use skribisto_model::counting::CountingMethodSetting;

use frontend::common::entities::QuoteStyle;

use crate::shared::{
    DimScope, DimStrength, HighlightScope, SynopsisInk, SynopsisPlacement, TabLimit,
    TypewriterAnchor,
};
use crate::stream::StreamIndent;
use teksilo::prelude::{
    GLYPH_RENDERING_KEY, GlyphRenderingPreference, TEXT_CONTRAST_KEY, TextContrastLevel,
};

use crate::{
    AUTOSAVE_KEY, CHECK_FOR_UPDATES_DEFAULT, CHECK_FOR_UPDATES_KEY, COMMENTS_VISIBLE_DEFAULT,
    COMMENTS_VISIBLE_KEY, CORKBOARD_CARD_SIZE_DEFAULT, CORKBOARD_CARD_SIZE_KEY,
    CORKBOARD_FIRST_LINE_INDENT_DEFAULT, CORKBOARD_FIRST_LINE_INDENT_KEY,
    CORKBOARD_FONT_FAMILY_DEFAULT, CORKBOARD_FONT_FAMILY_KEY, CORKBOARD_LINE_HEIGHT_DEFAULT,
    CORKBOARD_LINE_HEIGHT_KEY, CORKBOARD_MODAL_SIZE_DEFAULT, CORKBOARD_MODAL_SIZE_KEY,
    CORKBOARD_NESTED_DEFAULT, CORKBOARD_NESTED_KEY, CORKBOARD_PARA_SPACING_AFTER_DEFAULT,
    CORKBOARD_PARA_SPACING_AFTER_KEY, CORKBOARD_PARA_SPACING_BEFORE_DEFAULT,
    CORKBOARD_PARA_SPACING_BEFORE_KEY, CORKBOARD_SHOW_CARD_NUMBERS_DEFAULT,
    CORKBOARD_SHOW_CARD_NUMBERS_KEY, CORKBOARD_SHOW_WORD_COUNT_DEFAULT,
    CORKBOARD_SHOW_WORD_COUNT_KEY, CORKBOARD_SIZE_DEFAULT, CORKBOARD_SIZE_KEY, DARK_KEY,
    DEFAULT_VIEW_BOOK_KEY, DEFAULT_VIEW_CHAPTER_KEY, DEFAULT_VIEW_FOLDER_KEY, DEFAULT_VIEW_LAST,
    DEFAULT_VIEW_NOTE_KEY, DEFAULT_VIEW_PART_KEY, DIM_ENABLED_DEFAULT, DIM_ENABLED_KEY,
    DIM_SCOPE_KEY, DIM_STRENGTH_KEY, DISTRACTION_FREE_FIRST_LINE_INDENT_DEFAULT,
    DISTRACTION_FREE_FIRST_LINE_INDENT_KEY, DISTRACTION_FREE_FONT_FAMILY_DEFAULT,
    DISTRACTION_FREE_FONT_FAMILY_KEY, DISTRACTION_FREE_GO_DEFAULT, DISTRACTION_FREE_GO_KEY,
    DISTRACTION_FREE_GO_TO_DEFAULT, DISTRACTION_FREE_GO_TO_KEY,
    DISTRACTION_FREE_LINE_HEIGHT_DEFAULT, DISTRACTION_FREE_LINE_HEIGHT_KEY,
    DISTRACTION_FREE_PARA_SPACING_AFTER_DEFAULT, DISTRACTION_FREE_PARA_SPACING_AFTER_KEY,
    DISTRACTION_FREE_PARA_SPACING_BEFORE_DEFAULT, DISTRACTION_FREE_PARA_SPACING_BEFORE_KEY,
    DISTRACTION_FREE_SESSION_DEFAULT, DISTRACTION_FREE_SESSION_KEY, DISTRACTION_FREE_SIZE_DEFAULT,
    DISTRACTION_FREE_SIZE_KEY, DISTRACTION_FREE_THEME_DEFAULT, DISTRACTION_FREE_THEME_KEY,
    DISTRACTION_FREE_TITLE_DEFAULT, DISTRACTION_FREE_TITLE_KEY, DISTRACTION_FREE_WIDTH_DEFAULT,
    DISTRACTION_FREE_WIDTH_KEY, DISTRACTION_FREE_WORD_COUNT_DEFAULT,
    DISTRACTION_FREE_WORD_COUNT_KEY, EDITOR_WIDTH_DEFAULT, EDITOR_WIDTH_KEY,
    GAMES_FORWARD_PROSE_KEY, GAMES_FORWARD_SYNOPSIS_KEY, GOALS_COUNTING_METHOD_KEY,
    GOALS_SHOW_CHARACTERS_DEFAULT, GOALS_SHOW_CHARACTERS_KEY, HIGHLIGHT_SCOPE_KEY,
    IMAGE_SIZE_POLICY_DEFAULT, IMAGE_SIZE_POLICY_KEY, LOCALE_KEY, MARGIN_LANE_ENABLED_DEFAULT,
    MARGIN_LANE_ENABLED_KEY, MARGIN_LANE_TEXTURE_DEFAULT, MARGIN_LANE_TEXTURE_KEY,
    NOTES_FIRST_LINE_INDENT_DEFAULT, NOTES_FIRST_LINE_INDENT_KEY, NOTES_FONT_FAMILY_DEFAULT,
    NOTES_FONT_FAMILY_KEY, NOTES_LINE_HEIGHT_DEFAULT, NOTES_LINE_HEIGHT_KEY,
    NOTES_PARA_SPACING_AFTER_DEFAULT, NOTES_PARA_SPACING_AFTER_KEY,
    NOTES_PARA_SPACING_BEFORE_DEFAULT, NOTES_PARA_SPACING_BEFORE_KEY, NOTES_SIZE_DEFAULT,
    NOTES_SIZE_KEY, PACE_SUMMARY_ON_OPEN_KEY, PREVIEW_WIDTH_DEFAULT, PREVIEW_WIDTH_KEY,
    PUNCT_AUTO_LISTS_DEFAULT, PUNCT_AUTO_LISTS_KEY, PUNCT_DASHES_DEFAULT, PUNCT_DASHES_KEY,
    PUNCT_DIALOGUE_DEFAULT, PUNCT_DIALOGUE_KEY, PUNCT_ELLIPSIS_DEFAULT, PUNCT_ELLIPSIS_KEY,
    PUNCT_QUOTE_STYLE_KEY, PUNCT_QUOTES_DEFAULT, PUNCT_QUOTES_KEY, PUNCT_SPACING_DEFAULT,
    PUNCT_SPACING_KEY, REMEMBER_VIEW_DEFAULT, REMEMBER_VIEW_KEY, SCENE_FIRST_LINE_INDENT_DEFAULT,
    SCENE_FIRST_LINE_INDENT_KEY, SCENE_FONT_FAMILY_DEFAULT, SCENE_FONT_FAMILY_KEY,
    SCENE_LINE_HEIGHT_DEFAULT, SCENE_LINE_HEIGHT_KEY, SCENE_PARA_SPACING_AFTER_DEFAULT,
    SCENE_PARA_SPACING_AFTER_KEY, SCENE_PARA_SPACING_BEFORE_DEFAULT, SCENE_PARA_SPACING_BEFORE_KEY,
    SCENE_SIZE_DEFAULT, SCENE_SIZE_KEY, SCRATCHPAD_FIRST_LINE_INDENT_DEFAULT,
    SCRATCHPAD_FIRST_LINE_INDENT_KEY, SCRATCHPAD_FONT_FAMILY_DEFAULT, SCRATCHPAD_FONT_FAMILY_KEY,
    SCRATCHPAD_LINE_HEIGHT_DEFAULT, SCRATCHPAD_LINE_HEIGHT_KEY,
    SCRATCHPAD_PARA_SPACING_AFTER_DEFAULT, SCRATCHPAD_PARA_SPACING_AFTER_KEY,
    SCRATCHPAD_PARA_SPACING_BEFORE_DEFAULT, SCRATCHPAD_PARA_SPACING_BEFORE_KEY,
    SCRATCHPAD_SIZE_DEFAULT, SCRATCHPAD_SIZE_KEY, SHOW_EPIGRAPHS_DEFAULT, SHOW_EPIGRAPHS_KEY,
    SHOW_WELCOME_KEY, SPELLCHECK_ENABLED_DEFAULT, SPELLCHECK_ENABLED_KEY, STREAM_INDENT_KEY,
    SUGGEST_NAMES_DEFAULT, SUGGEST_NAMES_KEY, SYNOPSIS_FIRST_LINE_INDENT_DEFAULT,
    SYNOPSIS_FIRST_LINE_INDENT_KEY, SYNOPSIS_FOLDED_DEFAULT, SYNOPSIS_FOLDED_KEY,
    SYNOPSIS_FONT_FAMILY_DEFAULT, SYNOPSIS_FONT_FAMILY_KEY, SYNOPSIS_LINE_HEIGHT_DEFAULT,
    SYNOPSIS_LINE_HEIGHT_KEY, SYNOPSIS_PANE_DEFAULT, SYNOPSIS_PANE_KEY,
    SYNOPSIS_PARA_SPACING_AFTER_DEFAULT, SYNOPSIS_PARA_SPACING_AFTER_KEY,
    SYNOPSIS_PARA_SPACING_BEFORE_DEFAULT, SYNOPSIS_PARA_SPACING_BEFORE_KEY, SYNOPSIS_PLACEMENT_KEY,
    SYNOPSIS_SIDE_WIDTH_DEFAULT, SYNOPSIS_SIDE_WIDTH_KEY, SYNOPSIS_SIZE_DEFAULT, SYNOPSIS_SIZE_KEY,
    TAB_LIMIT_KEY, THEME_MODE_DARK, THEME_MODE_DEFAULT, THEME_MODE_KEY, THEME_MODE_SYSTEM,
    TYPEWRITER_ANCHOR_KEY, TYPEWRITER_DEFAULT, TYPEWRITER_KEY, USER_INITIALS_KEY, USER_NAME_KEY,
};

/// Which of the writing surfaces a typography bundle dresses.
///
/// The `Signal`s below cannot say this about themselves, and two callers
/// need it: Ctrl+0 (what does "default" mean for *this* editor?) and the
/// size gesture's toast (which of them did the writer just change?).
/// Deliberately finer-grained than `format::EditorKind`, which only separates
/// prose from synopsis — a `Prose` editor may be dressed by Scene, Notes *or*
/// Distraction-free, and a `Synopsis` one by three different bundles again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TypographyKind {
    #[default]
    Scene,
    Synopsis,
    Notes,
    Corkboard,
    /// The corkboard's **expanded** card editor, which has its own size signal
    /// and its own wider range — see [`TypographySizeRange`].
    CorkboardExpanded,
    DistractionFree,
    /// The scratchpad dock's editor, dressed by its own bundle (defaults those of
    /// Notes) so that resizing it never touches a note, and the reverse.
    Scratchpad,
}

/// The legal span of a bundle's `size`, and what it resets to.
///
/// A plain `Copy` value rather than `Signal`s: no bundle changes its own range
/// at runtime. Carried on the bundle so the Settings slider, Ctrl+Wheel and
/// Ctrl+= / Ctrl+− / Ctrl+0 all read one source and cannot offer each other
/// values the others reject.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TypographySizeRange {
    pub min: f32,
    pub max: f32,
    pub step: f32,
    /// The compile-time default this bundle's size resets to.
    pub default: f32,
    pub kind: TypographyKind,
}

impl TypographySizeRange {
    /// The range every bundle shares but the corkboard's expanded editor.
    pub const fn standard(kind: TypographyKind, default: f32) -> Self {
        Self {
            min: crate::EDITOR_TYPO_SIZE_MIN,
            max: crate::EDITOR_TYPO_SIZE_MAX,
            step: crate::EDITOR_TYPO_SIZE_STEP,
            default,
            kind,
        }
    }

    /// Clamp `value` into the range **and** snap it onto the step grid, so a
    /// value set by the wheel or the keyboard is always one the slider can
    /// also produce. Without the snap, `1.0 + 0.05 × 3` lands on
    /// `1.1500001` and the slider and the gesture quietly stop agreeing.
    pub fn snap(&self, value: f32) -> f32 {
        let clamped = value.clamp(self.min, self.max);
        let steps = ((clamped - self.min) / self.step).round();
        (self.min + steps * self.step).clamp(self.min, self.max)
    }
}

impl Default for TypographySizeRange {
    /// Only for the widget tests, which build bundles with no settings store
    /// behind them and never exercise the range.
    fn default() -> Self {
        Self::standard(TypographyKind::Scene, crate::SCENE_SIZE_DEFAULT)
    }
}

/// One editor type's typography knobs. Cheap to clone — every `Signal` field is
/// `SettingsStore`-cached, so all clones observe / drive the same live value.
/// `size` is a relative font-size scale (`1.0` = 100 %), composed with the
/// interface a11y text scale; `line_height` is a multiple of the font size;
/// `first_line_indent` is in px.
#[derive(Clone)]
pub struct EditorTypography {
    pub font_family: Signal<String>,
    pub size: Signal<f32>,
    pub line_height: Signal<f32>,
    pub first_line_indent: Signal<f32>,
    /// Space (px) above each body paragraph.
    pub para_spacing_before: Signal<f32>,
    /// Space (px) below each body paragraph.
    pub para_spacing_after: Signal<f32>,
    /// Justify the paragraph the writer begins an empty text with.
    ///
    /// Unlike every field above, this one writes into the document: the first
    /// keystroke into an empty text sets its paragraph to `Alignment::Justify`,
    /// and Enter carries that on to each paragraph after it. The rest only dress
    /// the editor. So it follows the *text*, not the surface: the corkboard's
    /// bundle carries the Synopsis switch and distraction-free mode the switch of
    /// the Scene or the Note it shows (see `ContentTab::main_typography`). Only the
    /// Scene, Synopsis and Notes pages have a key of their own.
    pub justify_new_text: Signal<bool>,
    /// The colour a synopsis set in this bundle is written in: the Synopsis page's
    /// "Text color" choice, and so `Some` on the Synopsis bundle alone.
    ///
    /// `None` everywhere else, which the synopsis editor reads as
    /// [`SynopsisInk::Normal`]. That is what keeps the choice off the two other
    /// texts built by that editor: an epigraph, set in Scene typography because it
    /// is finished-book matter, and a synopsis printed in a reading, which the
    /// export sets as prose. The corkboard bundle is `None` too, and the card
    /// editor (on the card and in a card opened to write in) never reads the field:
    /// the corkboard is always in the normal colour.
    pub ink: Option<Signal<SynopsisInk>>,
    /// Which bundle this is, how far its `size` may travel, and where it
    /// resets to. Not a `Signal` — see [`TypographySizeRange`].
    pub size_range: TypographySizeRange,
}

/// The per-editor-type typography bundles (Scene / Synopsis / Notes / Corkboard /
/// Distraction-free / Scratchpad),
/// created once and threaded through `EditorsViewModel` into every `ContentTab`.
#[derive(Clone)]
pub struct EditorTypographySet {
    pub scene: EditorTypography,
    pub synopsis: EditorTypography,
    pub notes: EditorTypography,
    /// The corkboard card's synopsis editor — its own bundle so cards can read
    /// distinctly from the Full-Synopsis pane.
    pub corkboard: EditorTypography,
    /// Distraction-free mode's own bundle — selected by
    /// `ContentTab::main_typography` in place of Scene/Notes whenever the tab's
    /// window is in distraction-free mode. Independent, compile-time defaults
    /// like every bundle here (never seeded from Scene).
    pub distraction_free: EditorTypography,
    /// The scratchpad editor's own bundle. Independent of `notes`: the same defaults,
    /// separate keys, so the two never follow each other.
    pub scratchpad: EditorTypography,
}

/// The container types whose view memory Settings lets the writer shape: the five bars
/// of Book, Part, Chapter, notes folder and plain folder. A single note's bar
/// (`item_note`) is not one of them: it always reopens on the last view used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewSlot {
    Book,
    Part,
    Chapter,
    Note,
    Folder,
}

impl ViewSlot {
    /// In the order Settings lists them.
    pub const ALL: [ViewSlot; 5] = [
        ViewSlot::Book,
        ViewSlot::Part,
        ViewSlot::Chapter,
        ViewSlot::Note,
        ViewSlot::Folder,
    ];

    /// The `editor.default_view.*` key of this type.
    pub const fn default_key(self) -> &'static str {
        match self {
            ViewSlot::Book => DEFAULT_VIEW_BOOK_KEY,
            ViewSlot::Part => DEFAULT_VIEW_PART_KEY,
            ViewSlot::Chapter => DEFAULT_VIEW_CHAPTER_KEY,
            ViewSlot::Note => DEFAULT_VIEW_NOTE_KEY,
            ViewSlot::Folder => DEFAULT_VIEW_FOLDER_KEY,
        }
    }

    /// The `(role, sub_role)` a tab of this type carries.
    pub fn role_and_sub_role(self) -> (BinderItemRole, BinderItemSubRole) {
        match self {
            ViewSlot::Book => (BinderItemRole::Folder, BinderItemSubRole::Book),
            ViewSlot::Part => (BinderItemRole::Folder, BinderItemSubRole::Part),
            ViewSlot::Chapter => (BinderItemRole::Folder, BinderItemSubRole::ChapterScene),
            ViewSlot::Note => (BinderItemRole::Folder, BinderItemSubRole::Note),
            ViewSlot::Folder => (BinderItemRole::Folder, BinderItemSubRole::None),
        }
    }

    /// Every view this type's bar can show, from the list the bars are built from.
    pub fn views(self) -> Vec<seg::BarView> {
        let (role, sub_role) = self.role_and_sub_role();
        seg::bar_views(&role, &sub_role)
    }
}

/// What a tab's memory slot is: one of the five [`ViewSlot`]s, or a single note's own bar.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Choosable(ViewSlot),
    ItemNote,
}

/// Per-container-type view memory: the `SegmentedControl` view a freshly opened Book /
/// Part / Chapter / folder tab starts on, when the item has no view of its own yet.
///
/// Two layers per type. `editor.last_view.*` records the view the writer last left a tab
/// of the type on, on every switch. `editor.default_view.*` is the writer's choice in
/// Settings: the sentinel `"last"` (the default) opens on that recorded view; a segment
/// id opens on that view every time. Store-backed (one cached signal per key), so it is
/// created wherever a [`SettingsStore`] is in hand and every clone drives the same live
/// state. Threaded through `EditorsViewModel` into every `ContentTab`, like
/// [`EditorTypographySet`].
///
/// Only the folders and a single note carry a `SegmentedControl` (a Scene or a
/// heading tab has no views to remember); [`Self::slot`] returns `None` for
/// everything else, so `initial`/`remember` are inert there.
#[derive(Clone)]
pub struct EditorViewMemory {
    // Segment **ids**, not indices. A position stopped naming a segment stably the moment
    // `container.segments` let one be contributed; see `tabs::shared::segments`. Stored as
    // the string rather than the derived `SegmentId` because the derivation is one-way —
    // and because a human-legible `general.toml` is the point of the settings schema.
    book: Signal<String>,
    part: Signal<String>,
    chapter: Signal<String>,
    note: Signal<String>,
    /// A plain grouping folder (`Folder/None`): its own page, then its Resources.
    folder: Signal<String>,
    /// A **single note**, not a notes folder.
    ///
    /// Its own slot because `stored` used to key on `sub_role` alone, and both
    /// `Folder/Note` and `Item/Note` answer to `Note`. They now carry different bars
    /// (a folder has Notes / Story bible / Overview; a note has its own prose, Details
    /// and In prose), so one shared slot would have each writing an id the other cannot
    /// resolve: every visit to a note's In prose segment would reset the notes folder to
    /// its first segment, silently and permanently, with no error anywhere.
    item_note: Signal<String>,
    /// The writer's choice per type, in [`ViewSlot::ALL`] order. `Option` because that is
    /// the shape a `ComboBox` selection takes; `None` reads as "last view used".
    defaults: [Signal<Option<String>>; 5],
}

impl EditorViewMemory {
    pub fn new(store: &SettingsStore) -> Self {
        convert_legacy_remember_view(store);
        Self {
            book: store.signal("editor.last_view.book", seg::SEG_OWN.to_string()),
            part: store.signal("editor.last_view.part", seg::SEG_OWN.to_string()),
            chapter: store.signal("editor.last_view.chapter", seg::SEG_OWN.to_string()),
            note: store.signal("editor.last_view.note", seg::SEG_NOTES.to_string()),
            folder: store.signal("editor.last_view.folder", seg::SEG_OWN.to_string()),
            item_note: store.signal("editor.last_view.item_note", seg::SEG_NOTE_OWN.to_string()),
            defaults: ViewSlot::ALL
                .map(|slot| store.signal(slot.default_key(), Some(DEFAULT_VIEW_LAST.to_string()))),
        }
    }

    /// A store-less handle over fresh signals — for tests and any tab built without
    /// a `SettingsStore` in hand. Every type opens on its last view used.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn detached() -> Self {
        Self {
            book: Signal::new(seg::SEG_OWN.to_string()),
            part: Signal::new(seg::SEG_OWN.to_string()),
            chapter: Signal::new(seg::SEG_OWN.to_string()),
            note: Signal::new(seg::SEG_NOTES.to_string()),
            folder: Signal::new(seg::SEG_OWN.to_string()),
            item_note: Signal::new(seg::SEG_NOTE_OWN.to_string()),
            defaults: ViewSlot::ALL.map(|_| Signal::new(Some(DEFAULT_VIEW_LAST.to_string()))),
        }
    }

    /// The writer's `editor.default_view.*` choice for a type (bound by the Settings
    /// panel): `"last"`, or a segment id.
    pub fn default_view(&self, slot: ViewSlot) -> Signal<Option<String>> {
        let at = ViewSlot::ALL.iter().position(|s| *s == slot).unwrap_or(0);
        self.defaults[at].clone()
    }

    /// Which memory a `(role, sub_role)` tab uses, or `None` for a type with no
    /// `SegmentedControl`.
    ///
    /// **Keyed on the pair, never on `sub_role` alone.** `Folder/Note` and `Item/Note`
    /// share a sub-role and carry entirely different bars; keying on the sub-role gave
    /// them one slot, so each would store an id the other resolves to nothing and falls
    /// back from. See [`Self::item_note`].
    fn slot(role: &BinderItemRole, sub_role: &BinderItemSubRole) -> Option<Slot> {
        use BinderItemSubRole::*;
        // A single note's own bar, distinct from the notes *folder* that shares its
        // sub-role.
        if *role == BinderItemRole::Item && matches!(sub_role, Note) {
            return Some(Slot::ItemNote);
        }
        match sub_role {
            Book => Some(Slot::Choosable(ViewSlot::Book)),
            Part => Some(Slot::Choosable(ViewSlot::Part)),
            // The *folder* chapter (`Folder/ChapterScene`) is the only `ChapterScene`
            // container with a `SegmentedControl`; the flat chapter is a prose tab and
            // never asks for this.
            ChapterScene => Some(Slot::Choosable(ViewSlot::Chapter)),
            // A notes folder has a bar of its own (Notes, Story bible, Gallery, Resources,
            // Overview), and it was wrapped in `RememberSegment` like the others while this
            // arm was missing — so its remembered view was a silent permanent no-op.
            //
            // `Paratext` shares that arm, not a key of its own: `folder_paratext::render`
            // delegates to the very same `folder_synopsis_with_overview`, which drops the
            // Story bible and Gallery segments for `Paratext`. They still share one
            // remembered setting: giving Paratext its own key would split one setting
            // into two for one function's worth of bar.
            Note | Paratext => Some(Slot::Choosable(ViewSlot::Note)),
            // A plain folder had no bar until it gained a Resources page; its own slot,
            // because its bar (own page, Resources) is no other container's. Under the
            // glob import `None` here is `BinderItemSubRole::None`.
            None if *role == BinderItemRole::Folder => Some(Slot::Choosable(ViewSlot::Folder)),
            _ => Option::None,
        }
    }

    /// The persisted last-view signal of a slot.
    fn stored(&self, slot: Slot) -> Signal<String> {
        match slot {
            Slot::Choosable(ViewSlot::Book) => self.book.clone(),
            Slot::Choosable(ViewSlot::Part) => self.part.clone(),
            Slot::Choosable(ViewSlot::Chapter) => self.chapter.clone(),
            Slot::Choosable(ViewSlot::Note) => self.note.clone(),
            Slot::Choosable(ViewSlot::Folder) => self.folder.clone(),
            Slot::ItemNote => self.item_note.clone(),
        }
    }

    /// The segment a freshly-opened tab of this type should start on, when the item has
    /// no view of its own: the writer's chosen view for the type, or the last one used
    /// (the default). `None` for a type with no bar, which the bar resolves to its first
    /// segment.
    ///
    /// Deriving the `SegmentId` here rather than storing it is what makes the stored
    /// string authoritative: the number is recomputed every launch, so it cannot drift.
    /// An id whose segment this bar lacks (a chosen extension view that is gone, or a
    /// story-bible choice on a paratext folder) is settled by
    /// `RememberSegment::wrap`, which opens the first segment instead.
    pub fn initial(
        &self,
        role: &BinderItemRole,
        sub_role: &BinderItemSubRole,
    ) -> Option<SegmentId> {
        let slot = Self::slot(role, sub_role)?;
        let chosen = match slot {
            Slot::Choosable(slot) => self.default_view(slot).get(),
            Slot::ItemNote => Option::None,
        };
        let id = match chosen {
            Some(id) if !id.is_empty() && id != DEFAULT_VIEW_LAST => id,
            _ => self.stored(slot).get(),
        };
        (!id.is_empty()).then(|| seg::segment_id(&id))
    }

    /// Record `segment` as the last view for the type (no-op for a non-segmented type,
    /// or when already equal). Recorded whatever the type's default is, so choosing "Last
    /// view used" again later finds the view the writer was really on.
    pub fn remember(&self, role: &BinderItemRole, sub_role: &BinderItemSubRole, segment: &str) {
        if let Some(slot) = Self::slot(role, sub_role) {
            let s = self.stored(slot);
            if s.get() != segment {
                s.set(segment.to_string());
            }
        }
    }
}

/// One-time conversion of the retired `editor.remember_view` toggle.
///
/// An install that had turned it OFF meant "always open on the first view": every
/// `editor.default_view.*` still at its default becomes that type's first view, and the
/// legacy key is put back to its default (`true`) so this never runs twice. Decided on
/// the **value**: the default is `true`, so a stored `false` can only be there because the
/// writer wrote it. `SettingsStore::has` cannot be the test, since it only says whether
/// the key was read during this run, and `signal` seeds a missing key with its default.
fn convert_legacy_remember_view(store: &SettingsStore) {
    let legacy = store.signal(REMEMBER_VIEW_KEY, REMEMBER_VIEW_DEFAULT);
    if legacy.get() {
        return;
    }
    for slot in ViewSlot::ALL {
        let choice = store.signal(slot.default_key(), Some(DEFAULT_VIEW_LAST.to_string()));
        let still_default = choice
            .get()
            .is_none_or(|v| v.is_empty() || v == DEFAULT_VIEW_LAST);
        if still_default && let Some(first) = slot.views().into_iter().next() {
            choice.set(Some(first.id));
        }
    }
    legacy.set(REMEMBER_VIEW_DEFAULT);
}

/// The corkboard's default presentation, shared live into every container tab's
/// [`CorkboardViewModel`](crate::corkboard::CorkboardViewModel). Every field is a
/// store-backed signal, so editing it in Settings fans out to open boards at once.
#[derive(Clone)]
pub struct CorkboardDefaults {
    pub nested: Signal<bool>,
    pub card_size: Signal<f32>,
    pub show_word_count: Signal<bool>,
    pub show_card_numbers: Signal<bool>,
    /// The expanded-synopsis editor's own font-size scale.
    pub modal_size: Signal<f32>,
    pub counting_method: Signal<CountingMethodSetting>,
}

impl CorkboardDefaults {
    /// Fresh, unshared signals at the built-in defaults — for a standalone tab
    /// (tests) that has no `SettingsStore` to bind against.
    pub fn detached() -> Self {
        Self {
            nested: Signal::new(CORKBOARD_NESTED_DEFAULT),
            card_size: Signal::new(CORKBOARD_CARD_SIZE_DEFAULT),
            show_word_count: Signal::new(CORKBOARD_SHOW_WORD_COUNT_DEFAULT),
            show_card_numbers: Signal::new(CORKBOARD_SHOW_CARD_NUMBERS_DEFAULT),
            modal_size: Signal::new(CORKBOARD_MODAL_SIZE_DEFAULT),
            counting_method: Signal::new(CountingMethodSetting::default()),
        }
    }
}

/// How the fields around a writing page's prose are shown: whether the epigraph
/// field is there at all, and whether a synopsis above the text starts folded.
///
/// Both are store-backed signals shared live into every `ContentTab`, so a change in
/// Settings reaches every open tab at once, like [`CorkboardDefaults`].
#[derive(Clone)]
pub struct PageFieldsDisplay {
    /// Whether the synopsis above the manuscript starts folded. Only the default:
    /// an item the writer folded or unfolded themselves keeps its own fold, which
    /// `workspace.toml` remembers per item.
    pub synopsis_folded: Signal<bool>,
    /// Whether the epigraph field shows on the pages that can carry one. Off hides
    /// the field and nothing else: the epigraph stays in the project and exports.
    pub show_epigraphs: Signal<bool>,
}

impl PageFieldsDisplay {
    /// Fresh, unshared signals at the built-in defaults, for a standalone tab
    /// (tests) that has no `SettingsStore` to bind against.
    pub fn detached() -> Self {
        Self {
            synopsis_folded: Signal::new(SYNOPSIS_FOLDED_DEFAULT),
            show_epigraphs: Signal::new(SHOW_EPIGRAPHS_DEFAULT),
        }
    }
}

#[derive(Clone)]
pub struct SettingsViewModel {
    /// The store every signal above is cached in, kept so the handful of keys
    /// that are *synthesised* at runtime — one per margin-lane surface, one per
    /// registered lane provider — can be reached the same way. A field rather
    /// than a re-open: `SettingsStore` is `Rc`-backed, so this is the very same
    /// store, and a second `open` of the same path would be a second live copy
    /// of one file.
    store: SettingsStore,
    dark: Signal<bool>,
    locale: Signal<String>,
    /// Who is using this installation — see [`crate::USER_NAME_KEY`]. App-level
    /// on purpose: the per-project author name is the *book's* byline, and an
    /// editor opening someone else's `.skrib` must not sign their remarks with it.
    user_name: Signal<String>,
    /// Explicit initials, overriding the derivation — see [`crate::USER_INITIALS_KEY`].
    user_initials: Signal<String>,
    column_width: Signal<f32>,
    preview_width: Signal<f32>,
    autosave: Signal<bool>,
    /// See [`crate::SYNC_ANNOUNCE_KEY`].
    sync_announce_presence: Signal<bool>,
    /// See [`crate::SYNC_DEVICE_LABEL_KEY`].
    sync_device_label: Signal<String>,
    /// See [`crate::SYNC_CATCH_UP_KEY`].
    sync_catch_up_when_clean: Signal<bool>,
    spellcheck_enabled: Signal<bool>,
    comments_visible: Signal<bool>,
    show_welcome: Signal<bool>,
    show_tips: Signal<bool>,
    text_contrast: Signal<TextContrastLevel>,
    glyph_rendering: Signal<GlyphRenderingPreference>,
    check_for_updates: Signal<bool>,
    // ── Editor typography (per type) ──
    scene_typo: EditorTypography,
    synopsis_typo: EditorTypography,
    notes_typo: EditorTypography,
    corkboard_typo: EditorTypography,
    distraction_free_typo: EditorTypography,
    scratchpad_typo: EditorTypography,
    /// Max width (px) of the writing column while distraction-free mode is
    /// active — independent from [`Self::column_width`].
    distraction_free_width: Signal<f32>,
    /// Which items the distraction-free control strip keeps. Exit is
    /// The id of the distraction-free theme in force. An ordinary setting so
    /// there is one live handle behind it. It names a theme of the one library
    /// (`crate::themes`); an id that names nothing falls back to the default.
    distraction_free_theme: Signal<String>,
    distraction_free_title: Signal<bool>,
    distraction_free_word_count: Signal<bool>,
    distraction_free_session: Signal<bool>,
    distraction_free_go: Signal<bool>,
    distraction_free_go_to: Signal<bool>,
    // ── Editor behaviour ──
    synopsis_pane: Signal<bool>,
    synopsis_placement: Signal<SynopsisPlacement>,
    synopsis_side_width: Signal<f32>,
    synopsis_folded: Signal<bool>,
    show_epigraphs: Signal<bool>,
    /// Application-level smart punctuation — the tier a project follows when
    /// its own `SmartPunctuation` row leaves `override_app_default` off.
    punct_dashes: Signal<bool>,
    punct_ellipsis: Signal<bool>,
    punct_quotes: Signal<bool>,
    punct_quote_style: Signal<QuoteStyle>,
    punct_spacing: Signal<bool>,
    punct_dialogue: Signal<bool>,
    punct_auto_lists: Signal<bool>,
    suggest_names: Signal<bool>,
    typewriter: Signal<bool>,
    typewriter_anchor: Signal<Option<TypewriterAnchor>>,
    highlight_scope: Signal<HighlightScope>,
    dim_enabled: Signal<bool>,
    dim_scope: Signal<DimScope>,
    dim_strength: Signal<DimStrength>,
    stream_indent: Signal<StreamIndent>,
    tab_limit: Signal<TabLimit>,
    default_views: [Signal<Option<String>>; 5],
    // ── Goals & word count ──
    counting_method: Signal<CountingMethodSetting>,
    show_characters: Signal<bool>,
    // ── Writing games ──
    // Which surfaces "Always forward" covers. Whether it is being *played* is
    // per-`Work` session state and lives on `WritingGamesViewModel`, not here.
    games_forward_prose: Signal<bool>,
    games_forward_synopsis: Signal<bool>,
    // ── Corkboard ──
    corkboard_nested: Signal<bool>,
    corkboard_card_size: Signal<f32>,
    corkboard_show_word_count: Signal<bool>,
    corkboard_show_card_numbers: Signal<bool>,
    corkboard_modal_size: Signal<f32>,
}

// Accessors/setters are the feature's public API; bound to widgets incrementally.
#[allow(dead_code)]
impl SettingsViewModel {
    pub fn new(store: &SettingsStore) -> Self {
        Self {
            store: store.clone(),
            dark: store.signal(DARK_KEY, false),
            // Deliberately a flat "en-US" rather than `startup::os_default_locale()`,
            // unlike every other reading of this key. This signal is the *persisted*
            // language, and `App`'s locale effect writes the live locale into it
            // whenever the two differ — so seeding it with the value detection just
            // produced would make the two agree, nothing would be written, and the
            // detected language would stay unrecorded. A seed that cannot match a
            // detected non-English locale is what turns the first launch's detection
            // into a choice on disk.
            locale: store.signal(LOCALE_KEY, "en-US".to_string()),
            user_name: store.signal(USER_NAME_KEY, String::new()),
            user_initials: store.signal(USER_INITIALS_KEY, String::new()),
            column_width: store.signal(EDITOR_WIDTH_KEY, EDITOR_WIDTH_DEFAULT),
            preview_width: store.signal(PREVIEW_WIDTH_KEY, PREVIEW_WIDTH_DEFAULT),
            autosave: store.signal(AUTOSAVE_KEY, false),
            sync_announce_presence: store
                .signal(crate::SYNC_ANNOUNCE_KEY, crate::SYNC_ANNOUNCE_DEFAULT),
            sync_device_label: store.signal(crate::SYNC_DEVICE_LABEL_KEY, String::new()),
            sync_catch_up_when_clean: store
                .signal(crate::SYNC_CATCH_UP_KEY, crate::SYNC_CATCH_UP_DEFAULT),
            spellcheck_enabled: store.signal(SPELLCHECK_ENABLED_KEY, SPELLCHECK_ENABLED_DEFAULT),
            comments_visible: store.signal(COMMENTS_VISIBLE_KEY, COMMENTS_VISIBLE_DEFAULT),
            show_welcome: store.signal(SHOW_WELCOME_KEY, true),
            show_tips: store.signal(crate::SHOW_TIPS_KEY, crate::SHOW_TIPS_DEFAULT),
            text_contrast: store.signal_for(&TEXT_CONTRAST_KEY),
            glyph_rendering: store.signal_for(&GLYPH_RENDERING_KEY),
            check_for_updates: store.signal(CHECK_FOR_UPDATES_KEY, CHECK_FOR_UPDATES_DEFAULT),
            scene_typo: EditorTypography {
                font_family: store
                    .signal(SCENE_FONT_FAMILY_KEY, SCENE_FONT_FAMILY_DEFAULT.to_string()),
                size: store.signal(SCENE_SIZE_KEY, SCENE_SIZE_DEFAULT),
                line_height: store.signal(SCENE_LINE_HEIGHT_KEY, SCENE_LINE_HEIGHT_DEFAULT),
                first_line_indent: store
                    .signal(SCENE_FIRST_LINE_INDENT_KEY, SCENE_FIRST_LINE_INDENT_DEFAULT),
                para_spacing_before: store.signal(
                    SCENE_PARA_SPACING_BEFORE_KEY,
                    SCENE_PARA_SPACING_BEFORE_DEFAULT,
                ),
                para_spacing_after: store.signal(
                    SCENE_PARA_SPACING_AFTER_KEY,
                    SCENE_PARA_SPACING_AFTER_DEFAULT,
                ),
                justify_new_text: store.signal(
                    crate::SCENE_JUSTIFY_NEW_TEXT_KEY,
                    crate::SCENE_JUSTIFY_NEW_TEXT_DEFAULT,
                ),
                ink: None,
                size_range: TypographySizeRange::standard(
                    TypographyKind::Scene,
                    SCENE_SIZE_DEFAULT,
                ),
            },
            synopsis_typo: EditorTypography {
                font_family: store.signal(
                    SYNOPSIS_FONT_FAMILY_KEY,
                    SYNOPSIS_FONT_FAMILY_DEFAULT.to_string(),
                ),
                size: store.signal(SYNOPSIS_SIZE_KEY, SYNOPSIS_SIZE_DEFAULT),
                line_height: store.signal(SYNOPSIS_LINE_HEIGHT_KEY, SYNOPSIS_LINE_HEIGHT_DEFAULT),
                first_line_indent: store.signal(
                    SYNOPSIS_FIRST_LINE_INDENT_KEY,
                    SYNOPSIS_FIRST_LINE_INDENT_DEFAULT,
                ),
                para_spacing_before: store.signal(
                    SYNOPSIS_PARA_SPACING_BEFORE_KEY,
                    SYNOPSIS_PARA_SPACING_BEFORE_DEFAULT,
                ),
                para_spacing_after: store.signal(
                    SYNOPSIS_PARA_SPACING_AFTER_KEY,
                    SYNOPSIS_PARA_SPACING_AFTER_DEFAULT,
                ),
                justify_new_text: store.signal(
                    crate::SYNOPSIS_JUSTIFY_NEW_TEXT_KEY,
                    crate::SYNOPSIS_JUSTIFY_NEW_TEXT_DEFAULT,
                ),
                ink: Some(store.signal(crate::SYNOPSIS_TEXT_COLOR_KEY, SynopsisInk::default())),
                size_range: TypographySizeRange::standard(
                    TypographyKind::Synopsis,
                    SYNOPSIS_SIZE_DEFAULT,
                ),
            },
            notes_typo: EditorTypography {
                font_family: store
                    .signal(NOTES_FONT_FAMILY_KEY, NOTES_FONT_FAMILY_DEFAULT.to_string()),
                size: store.signal(NOTES_SIZE_KEY, NOTES_SIZE_DEFAULT),
                line_height: store.signal(NOTES_LINE_HEIGHT_KEY, NOTES_LINE_HEIGHT_DEFAULT),
                first_line_indent: store
                    .signal(NOTES_FIRST_LINE_INDENT_KEY, NOTES_FIRST_LINE_INDENT_DEFAULT),
                para_spacing_before: store.signal(
                    NOTES_PARA_SPACING_BEFORE_KEY,
                    NOTES_PARA_SPACING_BEFORE_DEFAULT,
                ),
                para_spacing_after: store.signal(
                    NOTES_PARA_SPACING_AFTER_KEY,
                    NOTES_PARA_SPACING_AFTER_DEFAULT,
                ),
                justify_new_text: store.signal(
                    crate::NOTES_JUSTIFY_NEW_TEXT_KEY,
                    crate::NOTES_JUSTIFY_NEW_TEXT_DEFAULT,
                ),
                ink: None,
                size_range: TypographySizeRange::standard(
                    TypographyKind::Notes,
                    NOTES_SIZE_DEFAULT,
                ),
            },
            corkboard_typo: EditorTypography {
                font_family: store.signal(
                    CORKBOARD_FONT_FAMILY_KEY,
                    CORKBOARD_FONT_FAMILY_DEFAULT.to_string(),
                ),
                size: store.signal(CORKBOARD_SIZE_KEY, CORKBOARD_SIZE_DEFAULT),
                line_height: store.signal(CORKBOARD_LINE_HEIGHT_KEY, CORKBOARD_LINE_HEIGHT_DEFAULT),
                first_line_indent: store.signal(
                    CORKBOARD_FIRST_LINE_INDENT_KEY,
                    CORKBOARD_FIRST_LINE_INDENT_DEFAULT,
                ),
                para_spacing_before: store.signal(
                    CORKBOARD_PARA_SPACING_BEFORE_KEY,
                    CORKBOARD_PARA_SPACING_BEFORE_DEFAULT,
                ),
                para_spacing_after: store.signal(
                    CORKBOARD_PARA_SPACING_AFTER_KEY,
                    CORKBOARD_PARA_SPACING_AFTER_DEFAULT,
                ),
                // The Synopsis page's switch, not one of its own: a card holds a
                // synopsis. The store caches one signal per key, so this is that one.
                justify_new_text: store.signal(
                    crate::SYNOPSIS_JUSTIFY_NEW_TEXT_KEY,
                    crate::SYNOPSIS_JUSTIFY_NEW_TEXT_DEFAULT,
                ),
                ink: None,
                size_range: TypographySizeRange::standard(
                    TypographyKind::Corkboard,
                    CORKBOARD_SIZE_DEFAULT,
                ),
            },
            distraction_free_typo: EditorTypography {
                font_family: store.signal(
                    DISTRACTION_FREE_FONT_FAMILY_KEY,
                    DISTRACTION_FREE_FONT_FAMILY_DEFAULT.to_string(),
                ),
                size: store.signal(DISTRACTION_FREE_SIZE_KEY, DISTRACTION_FREE_SIZE_DEFAULT),
                line_height: store.signal(
                    DISTRACTION_FREE_LINE_HEIGHT_KEY,
                    DISTRACTION_FREE_LINE_HEIGHT_DEFAULT,
                ),
                first_line_indent: store.signal(
                    DISTRACTION_FREE_FIRST_LINE_INDENT_KEY,
                    DISTRACTION_FREE_FIRST_LINE_INDENT_DEFAULT,
                ),
                para_spacing_before: store.signal(
                    DISTRACTION_FREE_PARA_SPACING_BEFORE_KEY,
                    DISTRACTION_FREE_PARA_SPACING_BEFORE_DEFAULT,
                ),
                para_spacing_after: store.signal(
                    DISTRACTION_FREE_PARA_SPACING_AFTER_KEY,
                    DISTRACTION_FREE_PARA_SPACING_AFTER_DEFAULT,
                ),
                // The Scene page's switch. A Note shown distraction-free gets the
                // Notes one instead, from `ContentTab::main_typography`.
                justify_new_text: store.signal(
                    crate::SCENE_JUSTIFY_NEW_TEXT_KEY,
                    crate::SCENE_JUSTIFY_NEW_TEXT_DEFAULT,
                ),
                ink: None,
                size_range: TypographySizeRange::standard(
                    TypographyKind::DistractionFree,
                    DISTRACTION_FREE_SIZE_DEFAULT,
                ),
            },
            scratchpad_typo: EditorTypography {
                font_family: store.signal(
                    SCRATCHPAD_FONT_FAMILY_KEY,
                    SCRATCHPAD_FONT_FAMILY_DEFAULT.to_string(),
                ),
                size: store.signal(SCRATCHPAD_SIZE_KEY, SCRATCHPAD_SIZE_DEFAULT),
                line_height: store
                    .signal(SCRATCHPAD_LINE_HEIGHT_KEY, SCRATCHPAD_LINE_HEIGHT_DEFAULT),
                first_line_indent: store.signal(
                    SCRATCHPAD_FIRST_LINE_INDENT_KEY,
                    SCRATCHPAD_FIRST_LINE_INDENT_DEFAULT,
                ),
                para_spacing_before: store.signal(
                    SCRATCHPAD_PARA_SPACING_BEFORE_KEY,
                    SCRATCHPAD_PARA_SPACING_BEFORE_DEFAULT,
                ),
                para_spacing_after: store.signal(
                    SCRATCHPAD_PARA_SPACING_AFTER_KEY,
                    SCRATCHPAD_PARA_SPACING_AFTER_DEFAULT,
                ),
                justify_new_text: store.signal(
                    crate::SCRATCHPAD_JUSTIFY_NEW_TEXT_KEY,
                    crate::SCRATCHPAD_JUSTIFY_NEW_TEXT_DEFAULT,
                ),
                ink: None,
                size_range: TypographySizeRange::standard(
                    TypographyKind::Scratchpad,
                    SCRATCHPAD_SIZE_DEFAULT,
                ),
            },
            distraction_free_width: store
                .signal(DISTRACTION_FREE_WIDTH_KEY, DISTRACTION_FREE_WIDTH_DEFAULT),
            distraction_free_theme: store.signal(
                DISTRACTION_FREE_THEME_KEY,
                DISTRACTION_FREE_THEME_DEFAULT.to_string(),
            ),
            distraction_free_title: store
                .signal(DISTRACTION_FREE_TITLE_KEY, DISTRACTION_FREE_TITLE_DEFAULT),
            distraction_free_word_count: store.signal(
                DISTRACTION_FREE_WORD_COUNT_KEY,
                DISTRACTION_FREE_WORD_COUNT_DEFAULT,
            ),
            distraction_free_session: store.signal(
                DISTRACTION_FREE_SESSION_KEY,
                DISTRACTION_FREE_SESSION_DEFAULT,
            ),
            distraction_free_go: store.signal(DISTRACTION_FREE_GO_KEY, DISTRACTION_FREE_GO_DEFAULT),
            distraction_free_go_to: store
                .signal(DISTRACTION_FREE_GO_TO_KEY, DISTRACTION_FREE_GO_TO_DEFAULT),
            synopsis_pane: store.signal(SYNOPSIS_PANE_KEY, SYNOPSIS_PANE_DEFAULT),
            synopsis_placement: store.signal(SYNOPSIS_PLACEMENT_KEY, SynopsisPlacement::default()),
            synopsis_side_width: store.signal(SYNOPSIS_SIDE_WIDTH_KEY, SYNOPSIS_SIDE_WIDTH_DEFAULT),
            synopsis_folded: store.signal(SYNOPSIS_FOLDED_KEY, SYNOPSIS_FOLDED_DEFAULT),
            show_epigraphs: store.signal(SHOW_EPIGRAPHS_KEY, SHOW_EPIGRAPHS_DEFAULT),
            punct_dashes: store.signal(PUNCT_DASHES_KEY, PUNCT_DASHES_DEFAULT),
            punct_ellipsis: store.signal(PUNCT_ELLIPSIS_KEY, PUNCT_ELLIPSIS_DEFAULT),
            punct_quotes: store.signal(PUNCT_QUOTES_KEY, PUNCT_QUOTES_DEFAULT),
            punct_quote_style: store.signal(PUNCT_QUOTE_STYLE_KEY, QuoteStyle::default()),
            punct_spacing: store.signal(PUNCT_SPACING_KEY, PUNCT_SPACING_DEFAULT),
            punct_dialogue: store.signal(PUNCT_DIALOGUE_KEY, PUNCT_DIALOGUE_DEFAULT),
            punct_auto_lists: store.signal(PUNCT_AUTO_LISTS_KEY, PUNCT_AUTO_LISTS_DEFAULT),
            suggest_names: Self::suggest_names_in(store),
            typewriter: store.signal(TYPEWRITER_KEY, TYPEWRITER_DEFAULT),
            typewriter_anchor: store
                .signal(TYPEWRITER_ANCHOR_KEY, Some(TypewriterAnchor::default())),
            highlight_scope: store.signal(HIGHLIGHT_SCOPE_KEY, HighlightScope::default()),
            dim_enabled: store.signal(DIM_ENABLED_KEY, DIM_ENABLED_DEFAULT),
            dim_scope: store.signal(DIM_SCOPE_KEY, DimScope::default()),
            dim_strength: store.signal(DIM_STRENGTH_KEY, DimStrength::default()),
            stream_indent: store.signal(STREAM_INDENT_KEY, StreamIndent::default()),
            tab_limit: store.signal(TAB_LIMIT_KEY, TabLimit::default()),
            default_views: ViewSlot::ALL
                .map(|slot| store.signal(slot.default_key(), Some(DEFAULT_VIEW_LAST.to_string()))),
            counting_method: store
                .signal(GOALS_COUNTING_METHOD_KEY, CountingMethodSetting::default()),
            show_characters: store.signal(GOALS_SHOW_CHARACTERS_KEY, GOALS_SHOW_CHARACTERS_DEFAULT),
            games_forward_prose: store.signal(
                GAMES_FORWARD_PROSE_KEY,
                crate::writing_session::FORWARD_PROSE_DEFAULT,
            ),
            games_forward_synopsis: store.signal(
                GAMES_FORWARD_SYNOPSIS_KEY,
                crate::writing_session::FORWARD_SYNOPSIS_DEFAULT,
            ),
            corkboard_nested: store.signal(CORKBOARD_NESTED_KEY, CORKBOARD_NESTED_DEFAULT),
            corkboard_card_size: store.signal(CORKBOARD_CARD_SIZE_KEY, CORKBOARD_CARD_SIZE_DEFAULT),
            corkboard_show_word_count: store.signal(
                CORKBOARD_SHOW_WORD_COUNT_KEY,
                CORKBOARD_SHOW_WORD_COUNT_DEFAULT,
            ),
            corkboard_show_card_numbers: store.signal(
                CORKBOARD_SHOW_CARD_NUMBERS_KEY,
                CORKBOARD_SHOW_CARD_NUMBERS_DEFAULT,
            ),
            corkboard_modal_size: store
                .signal(CORKBOARD_MODAL_SIZE_KEY, CORKBOARD_MODAL_SIZE_DEFAULT),
        }
    }

    /// Whether an open project says so in a small file beside itself, for the
    /// other computers a sync service carries it to.
    pub fn sync_announce_presence(&self) -> Signal<bool> {
        self.sync_announce_presence.clone()
    }

    /// The name this computer is shown under on the others. Empty: its network
    /// name.
    pub fn sync_device_label(&self) -> Signal<String> {
        self.sync_device_label.clone()
    }

    /// Whether a project that changed on disk while nothing here was unsaved is
    /// reopened without asking.
    pub fn sync_catch_up_when_clean(&self) -> Signal<bool> {
        self.sync_catch_up_when_clean.clone()
    }

    /// Whether to autosave to disk (hides the manual Save affordances when on).
    /// Store-backed, so toggling it persists.
    pub fn autosave(&self) -> Signal<bool> {
        self.autosave.clone()
    }

    /// The master spell-check switch (default **on**) — the one truth behind the title-bar
    /// toggle, View ▸ Check spelling, F7 and the Settings ▸ Spelling row. Store-backed, so
    /// every surface reads the same signal and toggling it persists.
    ///
    /// Distinct from the per-language pill mutes (session-only, one dictionary each): this is
    /// the "no squiggles at all" answer a writer actually looks for.
    pub fn spellcheck_enabled(&self) -> Signal<bool> {
        self.spellcheck_enabled.clone()
    }

    /// Whether anchored comments are drawn in the editor — Tools ▸ Comments.
    pub fn comments_visible(&self) -> Signal<bool> {
        self.comments_visible.clone()
    }

    /// Whether to show the Welcome modal at startup (default on). Same cached
    /// `SHOW_WELCOME_KEY` signal the Welcome dialog's inline checkbox binds.
    pub fn show_welcome(&self) -> Signal<bool> {
        self.show_welcome.clone()
    }

    /// Whether a tip appears in the status bar when a project opens (default
    /// on). See [`crate::SHOW_TIPS_KEY`].
    pub fn show_tips(&self) -> Signal<bool> {
        self.show_tips.clone()
    }

    /// How dark text edges are drawn: teksilo's own key, which `run()` binds and
    /// follows live in every window, so writing this signal is all a control does.
    pub fn text_contrast(&self) -> Signal<TextContrastLevel> {
        self.text_contrast.clone()
    }

    /// How glyphs are fitted to the pixel grid: teksilo's own key, followed live
    /// the same way as [`text_contrast`](Self::text_contrast).
    pub fn glyph_rendering(&self) -> Signal<GlyphRenderingPreference> {
        self.glyph_rendering.clone()
    }

    /// Whether the once-a-day update check may run. See
    /// [`crate::CHECK_FOR_UPDATES_KEY`] for why this is opt-out.
    ///
    /// The value is honoured only where the channel checks at all; a Flathub or
    /// distribution install stays silent regardless, and the Settings row is not
    /// rendered there rather than being shown with no effect.
    pub fn check_for_updates(&self) -> Signal<bool> {
        self.check_for_updates.clone()
    }

    // ── Reached through the store rather than held as fields ─────────────
    //
    // `store.signal(key, default)` *seeds* a missing key, and the store writes
    // its whole table back to disk — so a field here is a key written into
    // every install the moment a view-model is constructed, which `App::build`
    // does on every launch. For the keys below that is either pointless (they
    // already have owners that seed them where they are actually used) or
    // actively wrong (see [`Self::theme_mode`]). Reaching them on demand keeps
    // the footprint of merely *having* a view-model at zero and costs nothing:
    // the store caches one cell per key, so these hand back the same live
    // signal every other reader holds.

    /// The id of the Settings page the writer went to last
    /// ([`crate::SETTINGS_LAST_PAGE_KEY`]). Read when Settings opens in general and
    /// written each time the writer moves to another page.
    pub fn settings_last_page(&self) -> Signal<String> {
        self.store
            .signal(crate::SETTINGS_LAST_PAGE_KEY, String::new())
    }

    /// What to do with an over-large image on insert: `"ask"`, `"keep"` or
    /// `"downscale"`. The same cached [`crate::IMAGE_SIZE_POLICY_KEY`] signal the
    /// insert path reads, so a control bound here changes the next insert.
    pub fn image_size_policy(&self) -> Signal<String> {
        self.store
            .signal(IMAGE_SIZE_POLICY_KEY, IMAGE_SIZE_POLICY_DEFAULT.to_string())
    }

    /// What a file over 10 MB attached as a resource does: `"ask"`, `"store"` or
    /// `"link"`. The same cached [`crate::RESOURCES_LARGE_FILE_KEY`] signal the
    /// Resources dock's question reads and its "Don't ask again" box writes.
    pub fn resources_large_file(&self) -> Signal<String> {
        self.store.signal(
            crate::RESOURCES_LARGE_FILE_KEY,
            crate::RESOURCES_LARGE_FILE_DEFAULT.to_string(),
        )
    }

    /// Show where the book stands when a project with an active writing plan
    /// opens. Projects without a plan never show it, whatever this says.
    pub fn pace_summary_on_open(&self) -> Signal<bool> {
        self.store.signal(PACE_SUMMARY_ON_OPEN_KEY, true)
    }

    /// Offer the screen-reader guide when Skribisto starts with a screen reader
    /// running (see `shared::screen_reader_offer`).
    pub fn screen_reader_offer(&self) -> Signal<bool> {
        self.store.signal(crate::SCREEN_READER_OFFER_KEY, true)
    }

    /// The margin lane's master switch.
    pub fn margin_lane_enabled(&self) -> Signal<bool> {
        self.store
            .signal(MARGIN_LANE_ENABLED_KEY, MARGIN_LANE_ENABLED_DEFAULT)
    }

    /// The margin lane's texture column.
    pub fn margin_lane_texture(&self) -> Signal<bool> {
        self.store
            .signal(MARGIN_LANE_TEXTURE_KEY, MARGIN_LANE_TEXTURE_DEFAULT)
    }

    /// Whether the lane appears on one surface.
    ///
    /// Its key is synthesised from the surface (see
    /// [`crate::margin_lane_surface_key`]), so it cannot be a field — but it is
    /// the same cached signal every reader of that key holds, and the settings
    /// page writes it through the same door.
    pub fn margin_lane_surface(&self, surface: crate::margin_lane::LaneSurface) -> Signal<bool> {
        self.store.signal(
            &crate::margin_lane_surface_key(surface),
            crate::margin_lane_surface_default(surface),
        )
    }

    /// Whether one registered lane provider draws its marks.
    ///
    /// Synthesised from the registration's id, so — unlike every other setting
    /// here — the *set* of them is not known until every extension has
    /// registered. Read through the registry, never guessed.
    pub fn margin_lane_provider(
        &self,
        provider: &crate::margin_lane::LaneProviderSpec,
    ) -> Signal<bool> {
        self.store
            .signal(&provider.settings_key(), provider.default_on)
    }

    /// Which of the three answers the theme picker holds — `"light"`, `"dark"`
    /// or `"system"`. See [`crate::THEME_MODE_KEY`] for why [`Self::dark`]
    /// cannot stand in for it.
    ///
    /// ⚠ **Read this only where you are about to write it** — today that is
    /// [`Self::set_theme_mode`] and the effect in `App::build` that mirrors the
    /// live theme back into the store. Touching it *seeds* it, and a key seeded
    /// with `"system"` on an install that predates it is not a harmless
    /// default: the next launch would hand the desktop a vote the writer never
    /// gave it, and someone who had pinned Dark on a light desktop would come
    /// back to a light one. That is exactly why
    /// `ThemesViewModel::launch_theme` reads an absent key as "fall back to
    /// `ui.dark`", and why `cli::persisted_theme_mode` reads the file directly
    /// — an upgrade path that depends on a key staying absent cannot have a
    /// reader that creates it. The Reset gate deliberately reads the *live
    /// theme's* id instead ([`crate::settings_keys::theme_mode_of`]), so
    /// nothing has to be on disk for it to be right.
    pub fn theme_mode(&self) -> Signal<String> {
        self.store
            .signal(THEME_MODE_KEY, THEME_MODE_DEFAULT.to_string())
    }

    // ── reactive accessors for binding ──
    pub fn column_width(&self) -> Signal<f32> {
        self.column_width.clone()
    }
    /// Max width of the search preview editor (bottom band).
    pub fn preview_width(&self) -> Signal<f32> {
        self.preview_width.clone()
    }
    pub fn dark(&self) -> Signal<bool> {
        self.dark.clone()
    }
    pub fn locale(&self) -> Signal<String> {
        self.locale.clone()
    }

    /// The signing name for comments — empty when unset, which the resolver in
    /// [`crate::comments::signature`] reads as "fall back to the book's byline".
    pub fn user_name(&self) -> Signal<String> {
        self.user_name.clone()
    }

    /// Explicit initials — empty means "derive them from the name", never
    /// "show none".
    pub fn user_initials(&self) -> Signal<String> {
        self.user_initials.clone()
    }

    /// The per-editor-type typography bundles (Scene / Synopsis / Notes / Corkboard).
    /// Every call returns clones of the same live signals, so a settings edit
    /// fans out to every open editor tab that holds them.
    pub fn editor_typography(&self) -> EditorTypographySet {
        EditorTypographySet {
            scene: self.scene_typo.clone(),
            synopsis: self.synopsis_typo.clone(),
            notes: self.notes_typo.clone(),
            corkboard: self.corkboard_typo.clone(),
            distraction_free: self.distraction_free_typo.clone(),
            scratchpad: self.scratchpad_typo.clone(),
        }
    }

    /// The colour a synopsis is written in (Settings ▸ Editor ▸ Synopsis ▸ Text
    /// color): the same live signal as the Synopsis bundle's
    /// [`EditorTypography::ink`], since the store caches one signal per key.
    pub fn synopsis_ink(&self) -> Signal<SynopsisInk> {
        self.store
            .signal(crate::SYNOPSIS_TEXT_COLOR_KEY, SynopsisInk::default())
    }

    /// The corkboard card synopsis typography bundle — bound by the Corkboard
    /// settings pane, read by every open board's cards.
    pub fn corkboard_typo(&self) -> EditorTypography {
        self.corkboard_typo.clone()
    }

    /// Max width of the writing column while distraction-free mode is active
    /// (Settings ▸ Editor ▸ Typography ▸ Distraction-free) —
    /// independent from [`Self::column_width`].
    pub fn distraction_free_width(&self) -> Signal<f32> {
        self.distraction_free_width.clone()
    }

    // ── Which chrome distraction-free mode keeps ─────────────────────────
    //
    // Read by `App::build` (the tab strip) and `FocusStrip` (the other three).
    // Each gates a `VisibleWhen` *inside* the mode; none of them has any
    // effect while the mode is off.

    /// Keep the editor tab strip while distraction-free mode is active
    /// (default off).
    /// Keep the word count in the distraction-free strip (default on).
    pub fn distraction_free_theme(&self) -> Signal<String> {
        self.distraction_free_theme.clone()
    }

    pub fn distraction_free_title(&self) -> Signal<bool> {
        self.distraction_free_title.clone()
    }

    pub fn distraction_free_word_count(&self) -> Signal<bool> {
        self.distraction_free_word_count.clone()
    }
    /// Keep the writing-session readout in the distraction-free strip
    /// (default on).
    pub fn distraction_free_session(&self) -> Signal<bool> {
        self.distraction_free_session.clone()
    }
    /// Keep the Previous/Next pair in the distraction-free strip (default on).
    pub fn distraction_free_go(&self) -> Signal<bool> {
        self.distraction_free_go.clone()
    }
    /// Keep the "Go to…" jump button in the distraction-free strip (default on).
    pub fn distraction_free_go_to(&self) -> Signal<bool> {
        self.distraction_free_go_to.clone()
    }

    /// Show the synopsis pane above the manuscript. Consumed live by the writing
    /// editor (`tabs::shared::prose`).
    pub fn synopsis_pane(&self) -> Signal<bool> {
        self.synopsis_pane.clone()
    }

    /// Where that pane sits — above the manuscript or beside it. A preference,
    /// not a guarantee: a tab too narrow for two columns renders Top regardless.
    pub fn synopsis_placement(&self) -> Signal<SynopsisPlacement> {
        self.synopsis_placement.clone()
    }

    /// Width of the Side synopsis column. Written back when its divider is
    /// dragged, so the next tab opens at the width the writer settled on.
    pub fn synopsis_side_width(&self) -> Signal<f32> {
        self.synopsis_side_width.clone()
    }

    /// Whether the synopsis above the manuscript starts folded on an item whose
    /// fold the writer never set. See [`PageFieldsDisplay::synopsis_folded`].
    pub fn synopsis_folded(&self) -> Signal<bool> {
        self.synopsis_folded.clone()
    }

    /// Whether the epigraph field shows on part and chapter pages. See
    /// [`PageFieldsDisplay::show_epigraphs`].
    pub fn show_epigraphs(&self) -> Signal<bool> {
        self.show_epigraphs.clone()
    }

    /// The two settings above, as the bundle every `ContentTab` is built with.
    pub fn page_fields_display(&self) -> PageFieldsDisplay {
        PageFieldsDisplay {
            synopsis_folded: self.synopsis_folded.clone(),
            show_epigraphs: self.show_epigraphs.clone(),
        }
    }
    // ── Smart punctuation, application-level ─────────────────────────────
    pub fn punct_dashes(&self) -> Signal<bool> {
        self.punct_dashes.clone()
    }
    pub fn punct_ellipsis(&self) -> Signal<bool> {
        self.punct_ellipsis.clone()
    }
    pub fn punct_quotes(&self) -> Signal<bool> {
        self.punct_quotes.clone()
    }
    pub fn punct_quote_style(&self) -> Signal<QuoteStyle> {
        self.punct_quote_style.clone()
    }
    pub fn punct_spacing(&self) -> Signal<bool> {
        self.punct_spacing.clone()
    }
    pub fn punct_dialogue(&self) -> Signal<bool> {
        self.punct_dialogue.clone()
    }
    /// Make a list of a paragraph typed as `- `, `* ` or `1. `.
    pub fn punct_auto_lists(&self) -> Signal<bool> {
        self.punct_auto_lists.clone()
    }

    /// Suggest the rest of a story bible name after the caret while it is typed. Off by
    /// default.
    pub fn suggest_names(&self) -> Signal<bool> {
        self.suggest_names.clone()
    }

    /// [`Self::suggest_names`] straight from `store`, for a writing editor's wiring, which
    /// needs this one switch and not the whole view-model.
    pub fn suggest_names_in(store: &SettingsStore) -> Signal<bool> {
        store.signal(SUGGEST_NAMES_KEY, SUGGEST_NAMES_DEFAULT)
    }

    /// Typewriter scrolling (keep the caret line centred).
    pub fn typewriter(&self) -> Signal<bool> {
        self.typewriter.clone()
    }
    /// Which height the pinned line sits at. `Option` because it binds straight
    /// to a `ComboBox` selection; read it through
    /// [`TypewriterAnchor::resolve`] rather than unwrapping.
    pub fn typewriter_anchor(&self) -> Signal<Option<TypewriterAnchor>> {
        self.typewriter_anchor.clone()
    }
    /// How much text around the caret gets an ambient band while you write.
    pub fn highlight_scope(&self) -> Signal<HighlightScope> {
        self.highlight_scope.clone()
    }
    /// Whether everything but the text around the caret is drawn faded. The signal the
    /// Settings toggle, F8, the title-bar button and the View menu all move.
    pub fn dim_enabled(&self) -> Signal<bool> {
        self.dim_enabled.clone()
    }
    /// Which unit around the caret stays at full strength while the rest fades.
    pub fn dim_scope(&self) -> Signal<DimScope> {
        self.dim_scope.clone()
    }
    /// How far the rest of the text fades.
    pub fn dim_strength(&self) -> Signal<DimStrength> {
        self.dim_strength.clone()
    }
    /// How far each level of a stream is set in. Read live by every stream page.
    pub fn stream_indent(&self) -> Signal<StreamIndent> {
        self.stream_indent.clone()
    }
    /// How many unpinned tabs each editor pane keeps. The same store-backed signal
    /// every window's `EditorsViewModel` reads at each open.
    pub fn tab_limit(&self) -> Signal<TabLimit> {
        self.tab_limit.clone()
    }
    /// The view a container type opens on when it has none of its own: `"last"` or a
    /// segment id. Same cached `editor.default_view.*` signal [`EditorViewMemory`] reads.
    pub fn default_view(&self, slot: ViewSlot) -> Signal<Option<String>> {
        let at = ViewSlot::ALL.iter().position(|s| *s == slot).unwrap_or(0);
        self.default_views[at].clone()
    }

    /// The word-counting method for the live status-bar / focused count (a global
    /// USER preference). `Auto` resolves per scene language; the canonical progress
    /// snapshot ignores this and always counts with `Auto`.
    pub fn counting_method(&self) -> Signal<CountingMethodSetting> {
        self.counting_method.clone()
    }
    /// Show the character count beside the word count in the status bar.
    pub fn show_characters(&self) -> Signal<bool> {
        self.show_characters.clone()
    }

    // ── Writing games (which surfaces "Always forward" covers) ──
    /// Whether "Always forward" freezes manuscript prose while it is played.
    pub fn games_forward_prose(&self) -> Signal<bool> {
        self.games_forward_prose.clone()
    }
    /// Whether "Always forward" also freezes synopses while it is played.
    pub fn games_forward_synopsis(&self) -> Signal<bool> {
        self.games_forward_synopsis.clone()
    }

    // ── Corkboard (default mode + card presentation; shared live into every tab) ──
    /// Default corkboard mode: `true` = nested (direct children, drillable),
    /// `false` = flat (all descendant leaves).
    pub fn corkboard_nested(&self) -> Signal<bool> {
        self.corkboard_nested.clone()
    }
    /// Corkboard card size (minimum tile width, px) — the size slider drives it.
    pub fn corkboard_card_size(&self) -> Signal<f32> {
        self.corkboard_card_size.clone()
    }
    /// Show a card's word count in its footer.
    pub fn corkboard_show_word_count(&self) -> Signal<bool> {
        self.corkboard_show_word_count.clone()
    }
    /// Number the cards in board order.
    pub fn corkboard_show_card_numbers(&self) -> Signal<bool> {
        self.corkboard_show_card_numbers.clone()
    }
    /// The expanded-synopsis editor's own font-size scale.
    pub fn corkboard_modal_size(&self) -> Signal<f32> {
        self.corkboard_modal_size.clone()
    }

    /// The corkboard defaults bundle threaded into every container tab's
    /// [`CorkboardViewModel`](crate::corkboard::CorkboardViewModel). Bundled so a
    /// tab constructor takes one handle rather than five signals. `counting_method`
    /// is the same live setting the status-bar word count uses.
    pub fn corkboard_defaults(&self) -> CorkboardDefaults {
        CorkboardDefaults {
            nested: self.corkboard_nested.clone(),
            card_size: self.corkboard_card_size.clone(),
            show_word_count: self.corkboard_show_word_count.clone(),
            show_card_numbers: self.corkboard_show_card_numbers.clone(),
            modal_size: self.corkboard_modal_size.clone(),
            counting_method: self.counting_method.clone(),
        }
    }

    // ── business API ──

    /// Choose one of the three theme answers: record it, persist it, and ask
    /// for it to be put on screen.
    ///
    /// `"system"` hands the desktop the decision, and keeps handing it over as
    /// the desktop changes. The two others pin the theme of the library that
    /// fills the light or the dark slot.
    ///
    /// Written here, explicitly, and not left to the effect in `App::build`
    /// that mirrors the live theme into the store: that effect exists only
    /// where a project window does, so a mode chosen in Settings opened from
    /// the Launcher used to be forgotten on the next launch.
    ///
    /// An unrecognised mode is ignored rather than guessed at: the three
    /// answers are validated at every door the value can come through
    /// (`crate::settings_keys`' spec, `cli::persisted_theme_mode`), so reaching
    /// here with a fourth means a caller invented one.
    pub fn set_theme_mode(&self, themes: &crate::themes::ThemesViewModel, mode: &str) {
        if !crate::THEME_MODES.contains(&mode) {
            eprintln!("settings: ignoring unknown theme mode {mode:?}");
            return;
        }
        themes.set_mode(mode);
        let persisted = self.theme_mode();
        if persisted.get() != mode {
            persisted.set(mode.to_string());
        }
        // `dark` is the *resolved* state. Under the two manual answers it is
        // known here; under `"system"` only the desktop knows, and the mirror
        // in `App::build` records what it turned out to be.
        if mode != THEME_MODE_SYSTEM {
            let dark = mode == THEME_MODE_DARK;
            if self.dark.get() != dark {
                self.dark.set(dark);
            }
        }
        themes.request_apply();
    }

    /// The id of the theme filling the interface's light or dark slot
    /// ([`crate::LIGHT_THEME_KEY`], [`crate::DARK_THEME_KEY`]).
    ///
    /// Reached on demand like [`Self::theme_mode`], though seeding these two
    /// does no harm: an absent slot and a slot holding the default id are the
    /// same theme.
    pub fn theme_slot(&self, appearance: crate::themes::Appearance) -> Signal<String> {
        match appearance {
            crate::themes::Appearance::Light => self.store.signal(
                crate::LIGHT_THEME_KEY,
                crate::LIGHT_THEME_DEFAULT.to_string(),
            ),
            crate::themes::Appearance::Dark => self
                .store
                .signal(crate::DARK_THEME_KEY, crate::DARK_THEME_DEFAULT.to_string()),
        }
    }

    /// Fill the interface's light or dark slot with the theme `id`: record
    /// it, persist it, and ask for it to be put on screen.
    pub fn set_theme_slot(
        &self,
        themes: &crate::themes::ThemesViewModel,
        appearance: crate::themes::Appearance,
        id: &str,
    ) {
        themes.set_slot(appearance, id);
        let persisted = self.theme_slot(appearance);
        if persisted.get() != id {
            persisted.set(id.to_string());
        }
        themes.request_apply();
    }

    /// Switch locale live and persist the choice.
    pub fn set_locale(&self, ctx: &mut EventContext, locale: &str) {
        ctx.set_locale(locale);
        self.locale.set(locale.to_string());
    }

    /// Set the centered writing-column width (persisted; every open editor
    /// resizes live because they share this signal).
    pub fn set_column_width(&self, w: f32) {
        self.column_width.set(w);
    }

    /// Set the search preview editor's max width (persisted).
    pub fn set_preview_width(&self, w: f32) {
        self.preview_width.set(w);
    }

    /// Reset every setting this view-model owns to its default (the Settings
    /// window's *Reset to defaults*).
    ///
    /// One loop over [`super::defaults::reset_targets`], and that is the whole
    /// implementation on purpose. This used to be 64 hand-written `set` calls
    /// with a *separate* 42-comparison list deciding whether the button that
    /// calls it was even enabled, and the 25 in the gap could differ from
    /// factory while the button sat greyed out. The list is now the single
    /// source both readings come from, so:
    ///
    /// ⚠ **A new setting is a new row in `reset_targets`, never a `set` here.**
    /// A line added to this function would restore a knob the enable-gate
    /// cannot see, which is exactly the defect the list replaced.
    ///
    /// The theme, the interface language and the interface text scale are *not*
    /// here: they are ambient app state rather than settings this view-model
    /// holds, and are restored by [`reset_appearance`] and the footer's own
    /// scale reset.
    pub fn reset_editor_defaults(&self) {
        for target in super::defaults::reset_targets(self) {
            target.reset();
        }
    }
}

/// Restore the application's *appearance* to factory state: follow the
/// desktop's light/dark preference again, and speak the language a fresh
/// install on this machine would have picked.
///
/// A free function rather than a method because neither half is state this
/// view-model owns — both are ambient app state that only an `EventContext` can
/// reach. It sits here so the answer to "what is the factory appearance?" is
/// beside the answer to "what are the factory settings?".
///
/// ⚠ It replaces `ctx.set_theme(crate::style::light())`, which was wrong twice
/// over. Light is not the factory theme — the factory answer is *follow the
/// desktop*, which on a dark desktop is dark. And setting a theme explicitly
/// puts teksilo into `ThemeMode::Manual`, so the OS could never move it again:
/// a "reset" that took a choice away from the writer instead of giving one
/// back, and then left the Reset button lit on every dark desktop, because the
/// enable-gate could see the mismatch the reset had just created.
///
/// The two theme slots go back to the shipped Light and Dark with it. Their
/// stored ids are reset rows like any other setting
/// ([`super::defaults::reset_targets`]); what happens here is the half a
/// stored id cannot do, telling the library and putting the result on screen.
///
/// The mode and the locale are not written to the store here. Both are
/// mirrored out of the live theme and locale by `App`'s own effects, so
/// persisting them a second time here would be a second writer for one fact.
pub(crate) fn reset_appearance(ctx: &mut EventContext) {
    match ctx.app_state::<crate::themes::ThemesViewModel>().cloned() {
        Some(themes) => {
            themes.set_mode(THEME_MODE_SYSTEM);
            themes.set_slot(crate::themes::Appearance::Light, crate::LIGHT_THEME_DEFAULT);
            themes.set_slot(crate::themes::Appearance::Dark, crate::DARK_THEME_DEFAULT);
            themes.apply(ctx);
            // Written here and not left to the effect in `App::build` that
            // mirrors the live theme: that effect exists only where a project
            // window does, and a reset from the Launcher's Settings would be
            // forgotten at the next launch.
            if let Some(store) = ctx.app_state::<SettingsStore>().cloned() {
                let mode = store.signal(THEME_MODE_KEY, THEME_MODE_DEFAULT.to_string());
                if mode.get() != THEME_MODE_SYSTEM {
                    mode.set(THEME_MODE_SYSTEM.to_string());
                }
            }
        }
        // No library registered (a headless tree): the mode alone.
        None => ctx.follow_system_theme(),
    }
    // The factory language is "whatever a fresh install on this machine would
    // have picked", not a flat en-US — resetting a French account to English
    // would be restoring somebody else's default.
    ctx.set_locale(crate::startup::os_default_locale());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CORKBOARD_SIZE_DEFAULT, DISTRACTION_FREE_SIZE_DEFAULT, DISTRACTION_FREE_WIDTH_DEFAULT,
        NOTES_FONT_FAMILY_DEFAULT, SCENE_FIRST_LINE_INDENT_DEFAULT, SCENE_FONT_FAMILY_DEFAULT,
        SCENE_LINE_HEIGHT_DEFAULT, SCENE_SIZE_DEFAULT, SYNOPSIS_SIZE_DEFAULT,
    };
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_store() -> SettingsStore {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "skribisto_settings_test_{}_{n}.toml",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        SettingsStore::open(path).expect("open temp settings store")
    }

    /// Merely *having* a view-model must not decide the writer's theme for
    /// them.
    ///
    /// `store.signal(key, default)` seeds a missing key, and `App::build`
    /// constructs one of these on every launch — so a `theme_mode` field would
    /// write `ui.theme_mode = "system"` into every install that predates the
    /// key. The launch after that would hand the desktop a vote nobody gave
    /// it, and a writer who had pinned Dark on a light desktop would come back
    /// to a light one. The upgrade path in `ThemesViewModel::launch_theme` depends on the
    /// key staying absent until something deliberately writes it, and this is
    /// what keeps it absent.
    #[test]
    fn constructing_the_view_model_does_not_choose_a_theme_mode() {
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);
        assert!(
            !store.has(THEME_MODE_KEY),
            "constructing a SettingsViewModel must not create {THEME_MODE_KEY}"
        );

        // Resetting the editor settings must not create it either: the theme is
        // `reset_appearance`'s to restore, live, and the mirror records what
        // that produced.
        vm.reset_editor_defaults();
        assert!(
            !store.has(THEME_MODE_KEY),
            "Reset to defaults must not write a theme mode"
        );

        // Reaching for it is the act of writing it, and that is the only route
        // by which it ever appears.
        assert_eq!(vm.theme_mode().get(), THEME_MODE_DEFAULT);
        assert!(store.has(THEME_MODE_KEY));
    }

    /// Reset restores every per-type typography signal (the biggest, most
    /// error-prone part of the VM) to its `_DEFAULT` constant — all four bundles.
    #[test]
    fn reset_editor_defaults_restores_all_typography_bundles() {
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);
        let t = vm.editor_typography();
        for b in [
            &t.scene,
            &t.synopsis,
            &t.notes,
            &t.corkboard,
            &t.distraction_free,
        ] {
            b.font_family.set("EB Garamond".into());
            b.size.set(1.3);
            b.line_height.set(2.1);
            b.first_line_indent.set(40.0);
        }
        vm.distraction_free_width().set(999.0);

        vm.reset_editor_defaults();

        let t = vm.editor_typography();
        assert_eq!(t.scene.font_family.get(), SCENE_FONT_FAMILY_DEFAULT);
        assert_eq!(t.scene.size.get(), SCENE_SIZE_DEFAULT);
        assert_eq!(t.scene.line_height.get(), SCENE_LINE_HEIGHT_DEFAULT);
        assert_eq!(
            t.scene.first_line_indent.get(),
            SCENE_FIRST_LINE_INDENT_DEFAULT
        );
        assert_eq!(t.synopsis.size.get(), SYNOPSIS_SIZE_DEFAULT);
        assert_eq!(t.notes.font_family.get(), NOTES_FONT_FAMILY_DEFAULT);
        assert_eq!(t.corkboard.size.get(), CORKBOARD_SIZE_DEFAULT);
        assert_eq!(t.distraction_free.size.get(), DISTRACTION_FREE_SIZE_DEFAULT);
        assert_eq!(
            vm.distraction_free_width().get(),
            DISTRACTION_FREE_WIDTH_DEFAULT
        );
        // None of the five still holds the mutated value.
        for b in [
            &t.scene,
            &t.synopsis,
            &t.notes,
            &t.corkboard,
            &t.distraction_free,
        ] {
            assert_ne!(b.font_family.get(), "EB Garamond");
            assert_ne!(b.first_line_indent.get(), 40.0);
        }
    }

    /// "Start justified" has a key on the Scene, Synopsis and Notes pages only. The
    /// corkboard's cards hold synopses and distraction-free mode shows a Scene (or a
    /// Note, see `ContentTab::main_typography`), so their bundles carry those switches
    /// rather than switches of their own nobody could reach.
    /// The scratchpad's bundle starts as the Notes bundle and then goes its own way:
    /// resizing one never moves the other, in either direction, and neither does a
    /// reset of the other.
    #[test]
    fn the_scratchpad_bundle_is_independent_of_notes() {
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);
        let t = vm.editor_typography();
        assert_eq!(t.scratchpad.font_family.get(), NOTES_FONT_FAMILY_DEFAULT);
        assert_eq!(t.scratchpad.size.get(), NOTES_SIZE_DEFAULT);
        assert_eq!(t.scratchpad.line_height.get(), NOTES_LINE_HEIGHT_DEFAULT);
        assert_eq!(
            t.scratchpad.first_line_indent.get(),
            NOTES_FIRST_LINE_INDENT_DEFAULT
        );
        assert_eq!(
            t.scratchpad.para_spacing_before.get(),
            NOTES_PARA_SPACING_BEFORE_DEFAULT
        );
        assert_eq!(
            t.scratchpad.para_spacing_after.get(),
            NOTES_PARA_SPACING_AFTER_DEFAULT
        );
        assert_eq!(t.scratchpad.size_range.kind, TypographyKind::Scratchpad);
        assert_eq!(t.notes.size_range.kind, TypographyKind::Notes);

        t.notes.size.set(1.4);
        t.notes.font_family.set("EB Garamond".into());
        assert_eq!(t.scratchpad.size.get(), SCRATCHPAD_SIZE_DEFAULT);
        assert_eq!(
            t.scratchpad.font_family.get(),
            SCRATCHPAD_FONT_FAMILY_DEFAULT
        );

        t.scratchpad.size.set(0.8);
        t.scratchpad.justify_new_text.set(true);
        assert_eq!(t.notes.size.get(), 1.4, "the scratchpad moved Notes");
        assert!(!t.notes.justify_new_text.get());

        // Their own keys: a second view-model over the same store sees both.
        let again = SettingsViewModel::new(&store).editor_typography();
        assert_eq!(again.scratchpad.size.get(), 0.8);
        assert_eq!(again.notes.size.get(), 1.4);
        assert_ne!(SCRATCHPAD_SIZE_KEY, NOTES_SIZE_KEY);

        vm.reset_editor_defaults();
        let t = vm.editor_typography();
        assert_eq!(t.scratchpad.size.get(), SCRATCHPAD_SIZE_DEFAULT);
        assert_eq!(
            t.scratchpad.font_family.get(),
            SCRATCHPAD_FONT_FAMILY_DEFAULT
        );
        assert!(!t.scratchpad.justify_new_text.get());
    }

    #[test]
    fn the_corkboard_and_distraction_free_share_the_start_justified_switches() {
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);
        let t = vm.editor_typography();
        t.synopsis.justify_new_text.set(true);
        assert!(t.corkboard.justify_new_text.get());
        assert!(!t.scene.justify_new_text.get());
        assert!(!t.notes.justify_new_text.get());
        t.scene.justify_new_text.set(true);
        assert!(t.distraction_free.justify_new_text.get());
        assert!(!t.notes.justify_new_text.get());

        // Persisted under its own key, and put back off by Reset.
        store.flush_now().expect("flush");
        let reopened = SettingsStore::open(store.path().to_path_buf()).expect("reopen");
        assert!(
            reopened
                .signal(crate::SCENE_JUSTIFY_NEW_TEXT_KEY, false)
                .get()
        );
        vm.reset_editor_defaults();
        assert!(!t.scene.justify_new_text.get());
        assert!(!t.synopsis.justify_new_text.get());
    }

    /// The four distraction-free chrome toggles round-trip through the store
    /// and are restored by Reset. Easy to add a setting and forget the reset
    /// arm — the typography test above only covers the bundles.
    /// The caret band's scope is an enum in a store that speaks TOML scalars, so each variant
    /// has to survive the round trip — and Reset has to reach it like every other editor
    /// preference.
    #[test]
    fn the_highlight_scope_persists_every_variant_and_resets() {
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);
        assert_eq!(
            vm.highlight_scope().get(),
            HighlightScope::None,
            "a writing app looks plain until asked otherwise"
        );

        for scope in [
            HighlightScope::Sentence,
            HighlightScope::Paragraph,
            HighlightScope::None,
        ] {
            vm.highlight_scope().set(scope);
            let reopened = SettingsViewModel::new(&store);
            assert_eq!(
                reopened.highlight_scope().get(),
                scope,
                "{scope:?} must survive a fresh view-model over the same store"
            );
        }

        vm.highlight_scope().set(HighlightScope::Paragraph);
        vm.reset_editor_defaults();
        assert_eq!(vm.highlight_scope().get(), HighlightScope::default());
    }

    /// The fade around the caret is three keys: the switch and two enums in a store that speaks
    /// TOML scalars. Each value has to survive the trip through `general.toml` and back, and
    /// Reset has to reach all three like every other editor preference.
    ///
    /// Read back through a **second store** opened on the same file: a second view-model over
    /// the same store would hand back the very signal it was given, the store's cache, and so
    /// prove nothing about what was written.
    #[test]
    fn the_caret_fade_persists_every_value_and_resets() {
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);
        assert!(!vm.dim_enabled().get(), "off until asked for");
        assert_eq!(vm.dim_scope().get(), DimScope::Paragraph);
        assert_eq!(vm.dim_strength().get(), DimStrength::Medium);

        let reread = || {
            store.flush_now().expect("write the settings file");
            let fresh = SettingsStore::open(store.path().to_path_buf()).expect("reopen it");
            let vm = SettingsViewModel::new(&fresh);
            (
                vm.dim_enabled().get(),
                vm.dim_scope().get(),
                vm.dim_strength().get(),
            )
        };

        vm.dim_enabled().set(true);
        for scope in DimScope::all() {
            vm.dim_scope().set(scope);
            let (enabled, read, _) = reread();
            assert!(enabled);
            assert_eq!(read, scope, "{scope:?} must survive the file");
        }
        for strength in DimStrength::all() {
            vm.dim_strength().set(strength);
            let (_, _, read) = reread();
            assert_eq!(read, strength, "{strength:?} must survive the file");
        }

        vm.dim_scope().set(DimScope::Sentence);
        vm.dim_strength().set(DimStrength::Strong);
        vm.reset_editor_defaults();
        assert_eq!(
            reread(),
            (false, DimScope::default(), DimStrength::default()),
            "Reset reaches the file too"
        );
    }

    /// The stream indent is an enum in a store that speaks TOML scalars: each setting has to
    /// survive the file, and Reset has to bring back the default, Medium.
    #[test]
    fn the_stream_indent_persists_every_setting_and_resets() {
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);
        assert_eq!(vm.stream_indent().get(), StreamIndent::Medium);
        let reread = || {
            store.flush_now().expect("write the settings file");
            let fresh = SettingsStore::open(store.path().to_path_buf()).expect("reopen it");
            SettingsViewModel::new(&fresh).stream_indent().get()
        };
        for indent in StreamIndent::all() {
            vm.stream_indent().set(indent);
            assert_eq!(reread(), indent, "{indent:?} must survive the file");
        }
        vm.stream_indent().set(StreamIndent::None);
        vm.reset_editor_defaults();
        assert_eq!(
            reread(),
            StreamIndent::default(),
            "Reset reaches the file too"
        );
    }

    /// Name suggestions are off until the writer turns them on, survive the file, are what
    /// a writing editor's wiring reads, and Reset turns them off again.
    #[test]
    fn name_suggestions_start_off_persist_and_reset() {
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);
        assert!(!vm.suggest_names().get(), "off by default");
        let reread = || {
            store.flush_now().expect("write the settings file");
            let fresh = SettingsStore::open(store.path().to_path_buf()).expect("reopen it");
            SettingsViewModel::new(&fresh).suggest_names().get()
        };
        vm.suggest_names().set(true);
        assert!(reread(), "turned on, it stays on");
        assert!(
            SettingsViewModel::suggest_names_in(&store).get(),
            "the editors' signal is the same setting"
        );
        vm.reset_editor_defaults();
        assert!(!reread(), "Reset turns it off, in the file too");
    }

    /// The tab limit is an enum in a store that speaks TOML scalars, so each variant has
    /// to survive the round trip, and Reset has to bring back "Last five", the limit a
    /// fresh installation starts on.
    #[test]
    fn the_tab_limit_persists_every_variant_and_resets() {
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);
        assert_eq!(vm.tab_limit().get(), TabLimit::Five);

        for limit in [TabLimit::One, TabLimit::Five, TabLimit::All] {
            vm.tab_limit().set(limit);
            let reopened = SettingsViewModel::new(&store);
            assert_eq!(
                reopened.tab_limit().get(),
                limit,
                "{limit:?} must survive a fresh view-model over the same store"
            );
        }

        vm.tab_limit().set(TabLimit::One);
        vm.reset_editor_defaults();
        assert_eq!(vm.tab_limit().get(), TabLimit::Five);
    }

    /// The two text-drawing signals are teksilo's own keys, the ones `run()` follows:
    /// a value set through the view-model is what the framework reads back. Bound to
    /// a key of the app's own instead, the controls would save a choice nothing draws.
    #[test]
    fn the_text_drawing_choices_are_teksilos_keys() {
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);
        assert_eq!(vm.text_contrast().get(), TextContrastLevel::Standard);
        assert_eq!(
            vm.glyph_rendering().get(),
            GlyphRenderingPreference::FollowDesktop
        );
        vm.text_contrast().set(TextContrastLevel::Strongest);
        vm.glyph_rendering().set(GlyphRenderingPreference::Crisp);
        assert_eq!(
            store.signal_for(&TEXT_CONTRAST_KEY).get(),
            TextContrastLevel::Strongest
        );
        assert_eq!(
            store.signal_for(&GLYPH_RENDERING_KEY).get(),
            GlyphRenderingPreference::Crisp
        );
        let reopened = SettingsViewModel::new(&store);
        assert_eq!(reopened.text_contrast().get(), TextContrastLevel::Strongest);
    }

    /// **The synopsis's text color lives on the Synopsis bundle alone, survives a
    /// restart, and comes back from Reset.**
    ///
    /// Every other bundle must have none: the synopsis editor reads `None` as the
    /// normal colour, and that is the only thing keeping an epigraph (set in Scene
    /// typography) and the scratchpad from being dimmed with the synopsis.
    #[test]
    fn the_synopsis_ink_is_the_synopsis_bundles_alone_persists_and_resets() {
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);
        let t = vm.editor_typography();
        assert!(
            [
                &t.scene,
                &t.notes,
                &t.corkboard,
                &t.distraction_free,
                &t.scratchpad
            ]
            .iter()
            .all(|b| b.ink.is_none()),
            "only the Synopsis bundle may carry a text color"
        );
        let Some(ink) = t.synopsis.ink.clone() else {
            panic!("the Synopsis bundle has no text color");
        };
        assert_eq!(
            ink.get(),
            SynopsisInk::Dimmed,
            "an existing synopsis must look exactly as it did"
        );

        // The bundle's signal and the view-model's are one: a choice made on the
        // Synopsis page reaches every editor already holding the bundle.
        vm.synopsis_ink().set(SynopsisInk::Normal);
        assert_eq!(ink.get(), SynopsisInk::Normal);

        store.flush_now().expect("flush the store");
        let restarted = SettingsStore::open(store.path().to_path_buf()).expect("reopen");
        let reopened = SettingsViewModel::new(&restarted);
        assert_eq!(reopened.synopsis_ink().get(), SynopsisInk::Normal);
        assert_eq!(
            reopened
                .editor_typography()
                .synopsis
                .ink
                .map(|ink| ink.get()),
            Some(SynopsisInk::Normal)
        );

        vm.reset_editor_defaults();
        assert_eq!(ink.get(), SynopsisInk::Dimmed);
    }

    /// The synopsis placement and its column width round-trip the store and come
    /// back from "Reset to defaults" — the latter being the step with no drift
    /// test behind it, so a new setting silently escapes the reset button unless
    /// something like this pins it.
    #[test]
    fn the_synopsis_placement_and_width_persist_and_reset() {
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);
        assert_eq!(
            vm.synopsis_placement().get(),
            SynopsisPlacement::Top,
            "existing projects must look exactly as they did"
        );
        assert_eq!(
            vm.synopsis_side_width().get(),
            crate::SYNOPSIS_SIDE_WIDTH_DEFAULT
        );

        for placement in SynopsisPlacement::all() {
            vm.synopsis_placement().set(placement);
            let reopened = SettingsViewModel::new(&store);
            assert_eq!(
                reopened.synopsis_placement().get(),
                placement,
                "{placement:?} must survive a fresh view-model over the same store"
            );
        }

        vm.synopsis_side_width().set(340.0);
        assert_eq!(
            SettingsViewModel::new(&store).synopsis_side_width().get(),
            340.0,
            "a dragged divider width is remembered for the next tab"
        );

        vm.synopsis_placement().set(SynopsisPlacement::Side);
        vm.reset_editor_defaults();
        assert_eq!(vm.synopsis_placement().get(), SynopsisPlacement::default());
        assert_eq!(
            vm.synopsis_side_width().get(),
            crate::SYNOPSIS_SIDE_WIDTH_DEFAULT
        );
    }

    #[test]
    fn distraction_free_chrome_toggles_persist_and_reset() {
        use crate::{
            DISTRACTION_FREE_GO_DEFAULT, DISTRACTION_FREE_GO_TO_DEFAULT,
            DISTRACTION_FREE_SESSION_DEFAULT, DISTRACTION_FREE_WORD_COUNT_DEFAULT,
        };
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);

        // Every strip item starts shown; the writer opts each one away.
        assert!(vm.distraction_free_word_count().get());
        assert!(vm.distraction_free_session().get());
        assert!(vm.distraction_free_go().get());
        assert!(vm.distraction_free_go_to().get());

        // Flip every one away from its default...
        vm.distraction_free_word_count().set(false);
        vm.distraction_free_session().set(false);
        vm.distraction_free_go().set(false);
        vm.distraction_free_go_to().set(false);

        // ...they survive a fresh view-model over the same store (persisted,
        // not merely cached in this instance)...
        let reopened = SettingsViewModel::new(&store);
        assert!(!reopened.distraction_free_word_count().get());
        assert!(!reopened.distraction_free_session().get());
        assert!(!reopened.distraction_free_go().get());
        assert!(!reopened.distraction_free_go_to().get());

        // ...and Reset puts all four back.
        vm.reset_editor_defaults();
        assert_eq!(
            vm.distraction_free_word_count().get(),
            DISTRACTION_FREE_WORD_COUNT_DEFAULT
        );
        assert_eq!(
            vm.distraction_free_session().get(),
            DISTRACTION_FREE_SESSION_DEFAULT
        );
        assert_eq!(vm.distraction_free_go().get(), DISTRACTION_FREE_GO_DEFAULT);
        assert_eq!(
            vm.distraction_free_go_to().get(),
            DISTRACTION_FREE_GO_TO_DEFAULT
        );
    }

    #[test]
    fn view_memory_round_trips_per_type() {
        use BinderItemSubRole::*;
        let m = EditorViewMemory::detached();
        let id = |s: &str| Some(seg::segment_id(s));
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Book),
            id(seg::SEG_OWN),
            "starts on the container's own page"
        );
        m.remember(&BinderItemRole::Folder, &Book, seg::SEG_ANALYSIS);
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Book),
            id(seg::SEG_ANALYSIS),
            "a new Book tab inherits the last view"
        );
        // Per-type isolation.
        m.remember(&BinderItemRole::Folder, &ChapterScene, seg::SEG_MANUSCRIPT);
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &ChapterScene),
            id(seg::SEG_MANUSCRIPT)
        );
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Book),
            id(seg::SEG_ANALYSIS),
            "types don't cross-contaminate"
        );
        // A non-segmented type (a plain Scene) has no view memory.
        m.remember(&BinderItemRole::Folder, &Scene, seg::SEG_MANUSCRIPT);
        assert_eq!(m.initial(&BinderItemRole::Folder, &Scene), Option::None);
    }

    /// **The two `Note` bars must not share one remembered view.** A `Folder/Note`
    /// carries Notes / Story bible / Overview; an `Item/Note` carries its own prose,
    /// Details and In prose. Keyed on the sub-role alone, as this was, they shared a
    /// single slot: every visit to a note's In prose segment wrote an id the folder
    /// cannot resolve, so the folder fell back to its first segment from then on,
    /// permanently, with no error anywhere. Neither bar existed when that key was
    /// written, which is why nothing caught it until the second one was built.
    #[test]
    fn a_note_and_a_notes_folder_remember_their_views_separately() {
        use BinderItemSubRole::*;
        let m = EditorViewMemory::detached();
        let id = |s: &str| Some(seg::segment_id(s));
        m.remember(&BinderItemRole::Folder, &Note, seg::SEG_OVERVIEW);
        m.remember(&BinderItemRole::Item, &Note, seg::SEG_NOTE_IN_PROSE);
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Note),
            id(seg::SEG_OVERVIEW),
            "the notes folder keeps the view the writer chose on it"
        );
        assert_eq!(
            m.initial(&BinderItemRole::Item, &Note),
            id(seg::SEG_NOTE_IN_PROSE),
            "and the single note keeps its own, which the folder can never resolve"
        );
    }

    /// A plain folder gained a bar (its own page, then Resources) and remembers which it
    /// was left on, in a slot of its own: no other container's bar has its two ids.
    #[test]
    fn a_plain_folder_remembers_its_view_apart_from_the_others() {
        use BinderItemSubRole::*;
        let m = EditorViewMemory::detached();
        let id = |s: &str| Some(seg::segment_id(s));
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &BinderItemSubRole::None),
            id(seg::SEG_OWN),
            "a plain folder starts on its own page"
        );
        m.remember(
            &BinderItemRole::Folder,
            &BinderItemSubRole::None,
            seg::SEG_RESOURCES,
        );
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &BinderItemSubRole::None),
            id(seg::SEG_RESOURCES)
        );
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Book),
            id(seg::SEG_OWN),
            "a Book is not told to open on its Resources by a plain folder"
        );
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Note),
            id(seg::SEG_NOTES),
            "nor is a notes folder"
        );
    }

    /// A notes folder remembers its view like every other segmented container.
    ///
    /// `stored()` had no `Note` arm, so this was a silent permanent no-op while the
    /// wrapper around `folder_synopsis_with_overview` claimed otherwise in a comment.
    #[test]
    fn a_notes_folder_remembers_its_view() {
        use BinderItemSubRole::*;
        let m = EditorViewMemory::detached();
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Note),
            Some(seg::segment_id(seg::SEG_NOTES)),
            "a notes folder starts on its own page"
        );
        m.remember(&BinderItemRole::Folder, &Note, seg::SEG_OVERVIEW);
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Note),
            Some(seg::segment_id(seg::SEG_OVERVIEW)),
            "and returns to the view it was left on"
        );
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Book),
            Some(seg::segment_id(seg::SEG_OWN)),
            "without touching another container type's memory"
        );
    }

    /// A front/back-matter folder shares the notes folder's memory.
    ///
    /// `folder_paratext::render` delegates to the same
    /// `shared::folder_synopsis_with_overview` as `folder_note`, so the two have the same
    /// two segments and the same choice to remember — one key, not two. Missed on the
    /// first pass of the `Note` fix, which left `Paratext` with the identical silent
    /// no-op the fix existed to remove.
    #[test]
    fn a_paratext_folder_shares_the_notes_view_memory() {
        use BinderItemSubRole::*;
        let m = EditorViewMemory::detached();
        m.remember(&BinderItemRole::Folder, &Paratext, seg::SEG_OVERVIEW);
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Paratext),
            Some(seg::segment_id(seg::SEG_OVERVIEW)),
            "a paratext folder must remember its view at all"
        );
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Note),
            Some(seg::segment_id(seg::SEG_OVERVIEW)),
            "…out of the same store as the notes folder, since it is the same bar"
        );
    }

    /// The default is the old behaviour with the toggle on: a type reopens on the view it
    /// was last left on.
    #[test]
    fn last_view_used_is_the_default_choice() {
        use BinderItemSubRole::*;
        let m = EditorViewMemory::detached();
        for slot in ViewSlot::ALL {
            assert_eq!(
                m.default_view(slot).get().as_deref(),
                Some(DEFAULT_VIEW_LAST),
                "{slot:?}"
            );
        }
        m.remember(&BinderItemRole::Folder, &Part, seg::SEG_SYNOPSIS);
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Part),
            Some(seg::segment_id(seg::SEG_SYNOPSIS))
        );
    }

    /// A fixed choice wins over the last view, for its own type only, and the last view
    /// keeps being recorded underneath it, so going back to "last" finds a real value.
    #[test]
    fn a_chosen_view_wins_over_the_last_one_and_the_last_is_still_recorded() {
        use BinderItemSubRole::*;
        let m = EditorViewMemory::detached();
        let id = |s: &str| Some(seg::segment_id(s));
        m.default_view(ViewSlot::Chapter)
            .set(Some(seg::SEG_MANUSCRIPT.to_string()));
        m.remember(&BinderItemRole::Folder, &ChapterScene, seg::SEG_OVERVIEW);
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &ChapterScene),
            id(seg::SEG_MANUSCRIPT),
            "the chosen view, not the one the last chapter was left on"
        );
        m.remember(&BinderItemRole::Folder, &Part, seg::SEG_OVERVIEW);
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Part),
            id(seg::SEG_OVERVIEW),
            "another type still follows its own last view"
        );
        m.default_view(ViewSlot::Chapter)
            .set(Some(DEFAULT_VIEW_LAST.to_string()));
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &ChapterScene),
            id(seg::SEG_OVERVIEW),
            "back on \"last\", the view recorded meanwhile"
        );
    }

    /// An id this type's bar no longer offers (an extension that was removed) is handed
    /// to the bar as it is: the bar, which knows its own segments, opens its first one.
    /// The memory neither invents a view nor rewrites the choice. And a single note's
    /// bar is not a choice at all.
    #[test]
    fn an_unknown_choice_is_passed_on_and_a_single_note_has_no_choice() {
        use BinderItemSubRole::*;
        let m = EditorViewMemory::detached();
        m.default_view(ViewSlot::Book)
            .set(Some("ext.gone".to_string()));
        assert_eq!(
            m.initial(&BinderItemRole::Folder, &Book),
            Some(seg::segment_id("ext.gone"))
        );
        assert_eq!(
            m.default_view(ViewSlot::Book).get().as_deref(),
            Some("ext.gone")
        );
        m.remember(&BinderItemRole::Item, &Note, seg::SEG_NOTE_DETAILS);
        assert_eq!(
            m.initial(&BinderItemRole::Item, &Note),
            Some(seg::segment_id(seg::SEG_NOTE_DETAILS)),
            "a single note reopens on the last view used"
        );
    }

    /// `None`, which a cleared `ComboBox` would write, and an empty string read as "last".
    #[test]
    fn an_empty_choice_reads_as_last_view_used() {
        use BinderItemSubRole::*;
        let m = EditorViewMemory::detached();
        m.remember(&BinderItemRole::Folder, &Book, seg::SEG_ANALYSIS);
        for blank in [Option::None, Some(String::new())] {
            m.default_view(ViewSlot::Book).set(blank);
            assert_eq!(
                m.initial(&BinderItemRole::Folder, &Book),
                Some(seg::segment_id(seg::SEG_ANALYSIS))
            );
        }
    }

    /// The Settings choice and the memory read the same cached signal.
    #[test]
    fn the_settings_choice_drives_the_memory_live() {
        let store = temp_store();
        let vm = SettingsViewModel::new(&store);
        let mem = EditorViewMemory::new(&store);
        vm.default_view(ViewSlot::Note)
            .set(Some(seg::SEG_OVERVIEW.to_string()));
        assert_eq!(
            mem.initial(&BinderItemRole::Folder, &BinderItemSubRole::Note),
            Some(seg::segment_id(seg::SEG_OVERVIEW))
        );
    }

    /// An install that had turned "remember the last view" off opens each type on its
    /// first view, as it did, and the legacy key is put back so the conversion never
    /// runs twice: a later choice of "last" is not turned back into the first view.
    #[test]
    fn a_legacy_remember_view_false_becomes_first_view_choices_once() {
        use BinderItemSubRole::*;
        let store = temp_store();
        store
            .signal(REMEMBER_VIEW_KEY, REMEMBER_VIEW_DEFAULT)
            .set(false);
        // One type already chosen by the writer: left alone.
        store
            .signal(DEFAULT_VIEW_PART_KEY, Some(DEFAULT_VIEW_LAST.to_string()))
            .set(Some(seg::SEG_SYNOPSIS.to_string()));
        let mem = EditorViewMemory::new(&store);
        let id = |s: &str| Some(seg::segment_id(s));
        assert_eq!(
            mem.initial(&BinderItemRole::Folder, &Book),
            id(seg::SEG_OWN)
        );
        assert_eq!(
            mem.initial(&BinderItemRole::Folder, &ChapterScene),
            id(seg::SEG_OWN)
        );
        assert_eq!(
            mem.initial(&BinderItemRole::Folder, &Note),
            id(seg::SEG_NOTES)
        );
        assert_eq!(
            mem.initial(&BinderItemRole::Folder, &BinderItemSubRole::None),
            id(seg::SEG_OWN)
        );
        assert_eq!(
            mem.initial(&BinderItemRole::Folder, &Part),
            id(seg::SEG_SYNOPSIS),
            "a choice the writer made is kept"
        );
        assert!(
            store.signal(REMEMBER_VIEW_KEY, false).get(),
            "the legacy key is back at its default"
        );
        // Written back to "last" by the writer, then the memory built again.
        mem.default_view(ViewSlot::Book)
            .set(Some(DEFAULT_VIEW_LAST.to_string()));
        mem.remember(&BinderItemRole::Folder, &Book, seg::SEG_ANALYSIS);
        let again = EditorViewMemory::new(&store);
        assert_eq!(
            again.initial(&BinderItemRole::Folder, &Book),
            id(seg::SEG_ANALYSIS),
            "the conversion did not run a second time"
        );
    }

    /// With the toggle at its default nothing is converted.
    #[test]
    fn a_default_install_converts_nothing() {
        let store = temp_store();
        let _mem = EditorViewMemory::new(&store);
        for slot in ViewSlot::ALL {
            assert_eq!(
                store
                    .signal(slot.default_key(), Some("x".to_string()))
                    .get()
                    .as_deref(),
                Some(DEFAULT_VIEW_LAST)
            );
        }
    }

    /// Every choice a type offers is a view of its bar, and its first is a built-in one
    /// (the conversion above depends on that).
    #[test]
    fn each_type_offers_its_own_views_with_labels() {
        for slot in ViewSlot::ALL {
            let views = slot.views();
            assert!(views.len() >= 2, "{slot:?}");
            assert!(
                matches!(views[0].id.as_str(), seg::SEG_OWN | seg::SEG_NOTES),
                "{slot:?} starts on its own page"
            );
        }
        let ids =
            |slot: ViewSlot| -> Vec<String> { slot.views().into_iter().map(|v| v.id).collect() };
        assert!(ids(ViewSlot::Book).contains(&seg::SEG_PACE.to_string()));
        assert!(!ids(ViewSlot::Chapter).contains(&seg::SEG_PACE.to_string()));
        assert!(ids(ViewSlot::Note).contains(&seg::SEG_STORY_BIBLE.to_string()));
        assert_eq!(
            ids(ViewSlot::Folder),
            vec![seg::SEG_OWN, seg::SEG_RESOURCES]
        );
    }
}
