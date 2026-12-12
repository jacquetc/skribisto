// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Code that belongs to no one feature.
//!
//! The bar for living here is **two or more independent callers**, per the house
//! rule: one call site does not qualify, however convenient. Everything below
//! arrived either as two or three byte-identical private copies in unrelated
//! files — the shape a codebase takes when there is nowhere obvious to put a
//! four-line helper, and the copies had already started to drift apart in their
//! doc comments if not yet in their behaviour — or as a view-model/support
//! module read by several features once the great `view_models/` → feature-dir
//! move reached it (`CaretHighlightSettings`, `FocusViewModel`,
//! `FullscreenViewModel`, `TypewriterSettings`, `SynopsisPlacement`, `SynopsisInk`,
//! `ViewState`, `ProgressRecorder`, `images`, `long_op`).
//!
//! This is deliberately *not* `widgets/`. That directory holds app-level shared
//! **widgets** (`Pill`, `DestinationPicker`, …) — named types a feature composes
//! into its own tree. Most of what was here originally is smaller than a
//! widget: formatting rules and one-expression builders that several features
//! happen to spell the same way; the view-model arrivals are bigger, but the
//! same multi-caller bar decided their home the same way.
//!
//! A feature-local `shared` module is still the right home for something two
//! submodules of *one* feature share; `tabs/shared/` is the standing example, and
//! nothing here supersedes it.

/// Shared binder plumbing for the item-editing view-models (outline, stream,
/// corkboard, overview) — crate-internal, not exposed past the extension seam.
pub(crate) mod binder_ops;

/// A field for an address or a path, left to right in every interface.
pub(crate) mod address_input;

mod caret_dim;
mod caret_highlight;
// A centred writing column set in from its leading edge, and where that puts it: the
// one geometry both widgets that centre a column apply. (A plain comment: an outer doc
// comment here would make rustdoc resolve the module's own intra-doc links in `shared`.)
pub mod column_inset;
pub mod editor_size;
/// Whether a command may write into an editor's text: the one question every
/// command that writes through an `EditorHandle` asks, so a trashed item's text
/// stays read-only for the menus and docks as well as for the keyboard.
pub(crate) mod editor_writes;
pub mod external_link;
mod focus_vm;
/// Numbers with a unit, written the interface language's way: file sizes,
/// percentages, pixel readouts.
pub mod units;
// Disk-touching field checks worked out once per edit, never per read: the
// import dialogs and New Work. (Plain comments on these three: an outer doc
// comment would make rustdoc resolve the modules' own intra-doc links here.)
pub(crate) mod form_checks;
mod fullscreen_vm;
pub mod images;
pub mod picture_cache;
// The destination folder and file name of the two project importers' forms,
// and their refusal to write over a project that is open.
pub(crate) mod import_destination;
/// What a project import's error toast says when the import fails: the shared
/// wording, and the seam each importer's own words plug into. `pub(crate)` for
/// the same reason as `long_op`, its callers living in their own feature
/// directories.
pub(crate) mod import_failure;
// The two project importers' warnings notice, and its replay from the
// notification log.
pub(crate) mod import_warnings;
mod item_view_states;
pub mod list_naming;
/// Shared `Origin::LongOperation` event-parsing + Work-capture helpers, used
/// by every long-operation view-model in the crate — `pub(crate)` (not just
/// `mod`) because those view-models live across many feature directories
/// rather than as descendants of this module.
pub(crate) mod long_op;
// The page and its ink: the one place that says which tokens the manuscript sits on.
pub mod page;
mod progress_recorder;
/// The progress toasts' `NN % · phase` body: the backend's phase codes
/// translated, everything else shown as data. `pub(crate)` for the same reason
/// as `long_op`.
pub(crate) mod progress_text;
// A long operation's loading notice and the notice that ends it, without leaving the
// spinner on: the export and the project importers.
pub(crate) mod progress_toast;
// The one project-import job every whole-project importer drives, and the quit
// sequence stops: single-flight, progress, completion, report, failure.
pub(crate) mod project_import;
pub mod project_links;
pub mod screen_reader_offer;
// The interface strings stored into projects as data, and the functions that store
// them: the binder, statuses, tags, note templates, New Work and the importers.
pub(crate) mod seeded_strings;
/// Which menu a keyboard shortcut is filed under, for Keymap, the shortcut sheet
/// and the command palette.
pub(crate) mod shortcut_group;
pub mod slug;
pub mod stamps;
pub(crate) mod storable;
mod synopsis_ink;
mod synopsis_placement;
mod tab_limit;
pub mod text;
/// A picture's thumbnail in a waterfall grid, laid out from its stored size before it
/// decodes: the Gallery's tiles and a folder's Resources grid.
pub mod thumbnail;
mod typewriter;
/// The interface's language as a plain tag.
pub(crate) mod ui_locale;
/// The **Undo** button a toast offers for one specific operation — shared by
/// the eight destructive-op toasts so they cannot drift apart again.
pub(crate) mod undo_toast;
mod view_state;
/// The one way to ask a window to wake at an instant: keeps the earlier deadline.
pub(crate) mod wake;

pub(crate) use binder_ops::{is_prose_bearing, is_synopsis_bearing};
pub use caret_dim::{CaretDimSettings, DimScope, DimStrength};
pub use caret_highlight::{CaretBand, CaretHighlightSettings, HighlightScope};
pub use focus_vm::FocusViewModel;
pub use fullscreen_vm::FullscreenViewModel;
pub use item_view_states::ItemViewStates;
pub use progress_recorder::ProgressRecorder;
pub use synopsis_ink::SynopsisInk;
pub use synopsis_placement::SynopsisPlacement;
pub use tab_limit::TabLimit;
pub use typewriter::{TypewriterAnchor, TypewriterSettings};
pub use view_state::{SynopsisFolds, ViewState, ViewStateBinding, ViewStatePorts};
