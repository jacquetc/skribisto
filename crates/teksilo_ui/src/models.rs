// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Layer A — reactive list/tree models that adapt the Qleany backend to
//! `teksilo::data` models.
//!
//! Each model lives in its own self-contained file holding BOTH a real and a
//! mock definition, selected by the `mocks` feature — no `#[cfg]` gate ever
//! leaks into consuming code. This index (module declarations + re-exports) and
//! the per-model files are the reference shape for a future Qleany generator.
//!
//! **Convention.** The default real/mock shape is two `#[cfg]`-gated `mod imp`
//! blocks of the same-named type (see `singles/`). A model whose real/mock
//! difference is confined to a small *data seam* — like the tree model, whose
//! ~400-line `TreeDataSource` algorithm is identical for both — instead writes
//! that algorithm once and gates only the seam (`mod rows`), to avoid
//! duplicating (and drifting) the shared logic.

mod backup_settings_file;
mod binder_binder_items_tree_model;
mod binder_list_model;
/// `pub`: `ordered_binder_items` + `BinderItemRef` are how anything outside this
/// crate reads the work's flat item stream — and the `(id, uid, title)` triple is
/// the only correct way to key extension data to a row, since `EntityId` is
/// re-minted on every load.
pub mod binder_stream;
/// `pub(crate)`, widened from a `models`-only `mod` so `tabs::note_in_prose` can
/// reload its own row list on the same coalesced "once per frame, however many events
/// arrived" terms every model in this file already gets. See the module's own doc
/// for what a `subscribe_event` loop without it costs. `reload_on_events` was already
/// `pub(crate) fn`; only the module wrapping it was narrower than that.
pub(crate) mod coalesced_reload;
mod comments_list_model;
mod corkboard_cards_model;
mod dict_word_list_model;
mod dictionary_settings_file;
mod examples_list_model;
mod exchange_file;
mod export_styles_file;
mod folder_memory_file;
mod footnote_numbering;
mod footnotes_list_model;
pub(crate) mod import_merge_source;
pub(crate) mod import_plan_source;
mod import_prefs_file;
mod installed_dictionaries_model;
mod manuscript_digest;
mod note_book_choice_file;
mod note_capture_file;
mod note_prose_rows;
mod numbering;
mod open_docs;
mod overview_rows_model;
mod pace_model;
mod paratext_presets;
mod recent_work_list_model;
mod resources_list_model;
mod row_search;
pub(crate) mod scrivener_import_run;
pub(crate) mod scrivener_inspection;
mod search_results_model;
mod search_settings_file;
mod search_tree_model;
mod stats_model;
mod story_bible_entries;
mod stream_rows_model;
mod text_replacement_rule_list_model;
mod themes_file;
pub mod tips_file;
mod trash_tree_model;
mod tree_expansion_file;
pub mod updates_file;
mod work_note_templates_list_model;
mod work_statuses_list_model;
mod work_tags_list_model;
mod workspace_layout_file;

pub use backup_settings_file::{BackupPolicy, BackupSettingsService, RetentionMode, uid_is_usable};
pub use binder_binder_items_tree_model::{
    BinderBinderItemsTreeModel, BinderTreeKey, CommitMove, TreeFilters, TreeNode,
};
pub use binder_list_model::{BinderListModel, BinderRow};
pub use binder_stream::{BinderItemRef, ordered_binder_items};
#[allow(unused_imports)]
pub use comments_list_model::{CommentRow, CommentsListModel, ReplyRow};
pub use corkboard_cards_model::{CorkboardCard, CorkboardCardsModel};
pub use dict_word_list_model::{DictWordListModel, DictWordRow};
pub use dictionary_settings_file::{DictionarySettingsService, UserDictionary, license_hash};
pub use examples_list_model::ExamplesListModel;
pub use exchange_file::{ExchangeService, PerProjectExchange, SentPackage, SentRow};
pub use export_styles_file::ExportStylesService;
pub use themes_file::ThemesService;
// `UNNUMBERED_MARKER` is used by the tests and by the dock's own reasoning about
// what an unnumbered reference draws; re-exported beside `marker_for` so the two
// are found together.
#[allow(unused_imports)]
pub use footnote_numbering::{NotePlacement, UNNUMBERED_MARKER, marker_for};
pub use footnotes_list_model::{FootnoteRow, FootnotesListModel};
pub use installed_dictionaries_model::{
    DictOrigin, DiscoveredDictionary, InstalledDictionariesModel, InstalledDictionaryRow,
};
pub use resources_list_model::{
    FileFacts, ResourceKind, ResourceRow, ResourcesListModel, StoreStart, StoredResourceFilesDto,
    WebLink,
};
// The `--features mocks` build fabricates its rows rather than numbering a real
// manuscript, so several of these have no consumer there.
pub use folder_memory_file::{
    FolderMemoryService, FolderPurpose, dialog_start_in, picker_starts_in, remember_dialog_dir,
    remember_dialog_file, remember_pick,
};
pub use import_prefs_file::ImportPrefsService;
pub use manuscript_digest::{
    LiveRow, counts_towards_row_digest, digest_of, digest_of_roles, live_manuscript, live_prose,
};
pub use note_book_choice_file::{NoteBookChoiceService, PerProjectNoteBookChoice};
pub use note_capture_file::{MAX_RECENT_TAGS, NoteCaptureService, PerProjectNoteCapture};
pub use note_prose_rows::{
    BookChoice, BookIndex, Declaration, NoteProseRow, book_index, books_in_work,
    declared_rows_in_book, resolve_book_choice, rows_to_show, suggested_in_book,
    viewpoint_filter_changes_something,
};
#[allow(unused_imports)]
pub use numbering::{
    NameContext, WorkNumbers, fallback_label_for, item_meta_of, label_and_badge, numbers_for_items,
    numbers_for_work, ordered_item_dtos, out_of_stream_name, say_generated_name, shown_name,
    work_language_tags,
};
pub use open_docs::{
    FlushFailure, OpenDoc, OpenDocsStore, ScratchpadViewerGuard, SynopsisViewerGuard,
    WeakOpenDocsStore,
};
pub use overview_rows_model::{
    COL_BOOKS, COL_GOAL, COL_LABEL, COL_OPEN_COMMENTS, COL_OWN_WORDS, COL_STATUS, COL_TAGS,
    COL_TITLE, COL_TOTAL_COMMENTS, COL_TOTAL_WORDS, COL_TYPE, OverviewFilters, OverviewRow,
    OverviewRowsModel,
};
pub(crate) use overview_rows_model::{shaped_subtree, subtree_items};
pub use pace_model::{DailyCount, HolidayRow, MilestoneKind, MilestoneRow, PaceModel};
pub use paratext_presets::{NEW_PRESET_TEMPLATE, ParatextPreset, ParatextPresetsService};
pub use recent_work_list_model::RecentWorkListModel;
#[cfg(all(test, not(feature = "mocks")))]
pub(crate) use recent_work_list_model::TestRecents;
pub(crate) use row_search::{needle as search_needle, row_matches};
pub use search_results_model::SearchResultsModel;
pub use search_settings_file::{SearchPrefs, SearchSettingsService};
pub use search_tree_model::{SearchNode, SearchTreeKey, SearchTreeModel};
pub use stats_model::StatsModel;
pub use story_bible_entries::{TAG_ORIGINS, discoverable_tag_ids_for_work};
pub use stream_rows_model::{ReadingRow, StreamLevel, StreamRow, StreamRowsModel, stream_has_row};
pub use text_replacement_rule_list_model::{
    TextReplacementRuleListModel, TextReplacementRuleRow, trigger_key,
};
pub use trash_tree_model::{TrashNode, TrashRootKind, TrashTreeKey, TrashTreeModel};
pub use tree_expansion_file::TreeExpansionService;
pub use work_note_templates_list_model::{
    TemplateRow, WorkNoteTemplatesListModel, moved_index, starred_first,
};
pub use work_statuses_list_model::{StatusRow as LadderRow, WorkStatusesListModel};
pub use work_tags_list_model::{TagFlags, TagRow, WorkTagsListModel, name_key, sort_rows};
pub use workspace_layout_file::{
    CorkboardTabState, PaneLayout, PerProjectLayout, TabViewState, WorkspaceLayoutService, prune,
    touch,
};
