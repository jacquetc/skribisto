// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `WelcomeViewModel` — the Launcher's Welcome content.
//!
//! The business actions (open a recent/example work, pick a file, create a new
//! work) live here, not in the view's `build()` — and so does the recents
//! **search**: the query signal the `SearchField` writes into, the projection
//! that filters the list through it, and the cursor that follows.
//!
//! **Single-instance live state**, not a store-backed facade like
//! `SettingsViewModel`: it owns the search query and the projection wired to
//! it, so a second instance would be a *second* query — the field would write
//! into one and the list would read the other. So `WelcomePanel` creates it
//! once (`Option` + `get_or_insert_with`, since `SettingsStore` only exists at
//! build time) and shares it by `.clone()`, the same shape `App` uses for
//! `EditorsViewModel`. The `show_welcome` signal is still store-cached, so it
//! stays shared per key across instances regardless.
//!
//! **Launcher-window model**: none of these methods touch the backend
//! directly any more. Loading/creating a work here — in the Launcher window,
//! before any project window's `App` exists — would race that window's
//! `LoadWork`/`NewWork` subscription and silently skip the seed flow
//! (`AppIds::seed`, `SingleWork::set_id`, the tree reload, …). Instead every
//! action here opens a **project window** carrying the action as a
//! [`crate::app::PendingAction`], performed on that window's own first build once its
//! subscriptions are live (mirrors the pre-existing argv-launch mechanism),
//! then closes the Launcher — opening the new window *before* closing this
//! one, per the ordering rule in `main.rs`'s module docs.

use std::rc::Rc;

use teksilo::core::ObserverHandle;
use teksilo::core::modal::{ModalCloseBehavior, ModalPresentation, ModalRequest};
use teksilo::data::{
    ListDataSource, ListModel, SelectionMode, SelectionModel, SortFilterListModel,
};
use teksilo::prelude::*; // EventContext, Signal, tr!, FileDialogRequest/Result
use teksilo::settings::SettingsStore;
use teksilo::widgets::Toast;

use frontend::AppContext;
use frontend::direct_access::RecentWorkDto;

use crate::models::RecentWorkListModel;
use crate::new_work::panel::NewWorkPanel;
use crate::shell::windows::ProjectWindowFactory;
use crate::{CHECK_FOR_UPDATES_DEFAULT, CHECK_FOR_UPDATES_KEY, SHOW_WELCOME_KEY};

/// The recents projection's one filter column. `SortFilterListModel` keys
/// predicates by column id (it is built for `TableView` headers); the recents
/// list has a single query over the whole row, so the id never leaves this file.
const RECENTS_QUERY: &str = "query";

/// Pages of the recents region, in the order [`crate::welcome::panel::WelcomePanel`] stacks them into
/// its `Switcher` (`crate::welcome::panel::WelcomePanel::recents_list`). Three,
/// not two: "you have no recent works" and "your search matched none of them"
/// are different facts, and showing the first when the second is true reads as
/// *the recents list is gone*.
pub const RECENTS_PAGE_EMPTY: usize = 0;
pub const RECENTS_PAGE_NO_MATCH: usize = 1;
pub const RECENTS_PAGE_LIST: usize = 2;

#[derive(Clone)]
pub struct WelcomeViewModel {
    show_welcome: Signal<bool>,
    check_for_updates: Signal<bool>,
    app_ctx: Rc<AppContext>,
    /// Builds the project window a successful open/create/import opens,
    /// before this (Launcher) window closes.
    factory: ProjectWindowFactory,
    /// The MRU behind the recents list — the *unfiltered* truth.
    recents: RecentWorkListModel,
    /// The live search query. The `SearchField` writes into it on every
    /// keystroke; [`Self::recents_source`] is what reads it.
    search: Signal<String>,
    /// `recents` projected through `search` — what the list actually shows.
    recents_view: SortFilterListModel<RecentWorkDto>,
    recents_selection: SelectionModel,
    /// Keeps the query → filter observer attached for as long as any handle to
    /// this view-model lives (dropping an `ObserverHandle` detaches it, so a
    /// non-held one would unsubscribe at the end of `new`). `Rc` because the
    /// view-model is `Clone` and the handle is not — the same shape
    /// `BinderBinderItemsTreeModel` uses for its filter observers.
    _query_obs: Rc<ObserverHandle>,
}

#[allow(dead_code)]
impl WelcomeViewModel {
    pub fn new(
        store: &SettingsStore,
        app_ctx: Rc<AppContext>,
        factory: ProjectWindowFactory,
    ) -> Self {
        let recents = RecentWorkListModel::new(app_ctx.clone());
        let search = Signal::new(String::new());
        // Single: these rows are launch targets — you open one project, so a
        // multi-select cursor would be meaningless.
        let recents_selection = SelectionModel::new(SelectionMode::Single);
        let (recents_view, query_obs) =
            project_recents(recents.list_model(), &search, recents_selection.clone());
        Self {
            show_welcome: store.signal(SHOW_WELCOME_KEY, true),
            check_for_updates: store.signal(CHECK_FOR_UPDATES_KEY, CHECK_FOR_UPDATES_DEFAULT),
            app_ctx,
            factory,
            recents,
            search,
            recents_view,
            recents_selection,
            _query_obs: Rc::new(query_obs),
        }
    }

    /// The persisted "show at startup" signal — bound by the Launcher's
    /// inline checkbox and the Settings toggle (same cached
    /// `SHOW_WELCOME_KEY` signal).
    pub fn show_welcome(&self) -> Signal<bool> {
        self.show_welcome.clone()
    }

    /// The persisted update-check preference — the same cached
    /// [`crate::CHECK_FOR_UPDATES_KEY`] signal Settings ▸ Notifications binds.
    ///
    /// Read by the Launcher's own panel, which has to start the check itself:
    /// the Launcher is not an `App`, so nothing `App::build` registers reaches it.
    pub fn check_for_updates(&self) -> Signal<bool> {
        self.check_for_updates.clone()
    }

    // ── the recents search ──

    /// Subscribe the recents model to the backend (once) — it refreshes itself
    /// on each `LoadWork`/`NewWork`.
    pub fn wire(&self, ctx: &mut BuildContext) {
        self.recents.wire(ctx);
    }

    /// The live query — hand a clone to `SearchField::new`. It is two-way: the
    /// field writes every keystroke into it, and [`project_recents`]'s observer
    /// re-filters the list on the spot.
    pub fn search_query(&self) -> Signal<String> {
        self.search.clone()
    }

    /// The day a recent project was last opened, as its row shows it: on the
    /// writer's own calendar. The recents list stores the moment in UTC, and a
    /// project opened on a Tokyo morning is the previous day there.
    pub fn last_opened_day(dto: &RecentWorkDto) -> String {
        crate::shared::stamps::iso_day(dto.last_opened_at)
    }

    /// The rows the recents list shows: the MRU seen through the query. Hand to
    /// `ListView::from_source`; resolve the indices it hands back with
    /// [`Self::recent_path`], never against the unfiltered model.
    pub fn recents_source(&self) -> SortFilterListModel<RecentWorkDto> {
        self.recents_view.clone()
    }

    /// The list's keyboard/pointer cursor (index-based, as
    /// `SortFilterListModel` prescribes for a projection: selection over it is
    /// positional, not by identity — hence the reset in [`project_recents`]).
    pub fn recents_selection(&self) -> SelectionModel {
        self.recents_selection.clone()
    }

    /// How many rows survive the current query.
    pub fn visible_recents(&self) -> usize {
        self.recents_view.len()
    }

    /// Path of the **visible** row `i`. The index `ListView::on_activate` hands
    /// back is an index into the projection, not into the MRU — with a query
    /// active the two disagree, and reading the MRU with a visible index is how
    /// you open the wrong project.
    pub fn recent_path(&self, index: usize) -> Option<String> {
        self.recents_view
            .with_item(index, |row| row.absolute_path.clone())
    }

    /// Which page the recents region shows — `RECENTS_PAGE_*`.
    pub fn recents_page(&self) -> Signal<usize> {
        recents_page_signal(
            self.recents.list_model(),
            self.recents_view.clone(),
            &self.search,
            &self.recents.version_signal(),
        )
    }

    /// Put the cursor on the top row if it is nowhere — so the Launcher opens
    /// with the most recent work under it and Enter resumes without aiming
    /// first. Guarded on "nothing selected yet" so a rebuild never yanks the
    /// highlight back to the top after the user has arrowed away from it (a
    /// *query* change does move it, deliberately — see [`project_recents`]).
    pub fn preselect_first(&self) {
        if self.recents_view.len() > 0 && self.recents_selection.selected_indices().is_empty() {
            self.recents_selection.select(0);
        }
    }

    /// Open a recent/known work by path: opens a project window on it, then
    /// closes the Launcher.
    ///
    /// **No backup sniff here.** Opening any known path — backup or otherwise —
    /// goes through the same window-open call, since a window is isolation
    /// enough (`WorkSession`'s `backup_mode`/`backup_context`). A backup still
    /// enters backup mode: the `LoadWork` subscriber in `app.rs` sniffs the
    /// loaded path itself, in the window that loaded it.
    pub fn open_work(&self, path: String, ctx: &mut EventContext) {
        // Open the project window *before* closing the Launcher — the ordering
        // rule in `main.rs`'s module docs. Backwards, the process is briefly
        // windowless and quits.
        crate::shell::windows::open_or_focus_project(ctx, &path);
        ctx.close_window();
    }

    /// Open a bundled example. Its bytes are embedded in the binary; write them
    /// to a per-user temp copy (so the read-only repo original is never mutated
    /// or saved over) and load that.
    pub fn open_example(&self, file_name: &str, bytes: &[u8], ctx: &mut EventContext) {
        match write_temp_example(file_name, bytes) {
            Ok(path) => self.open_work(path, ctx),
            Err(e) => {
                ctx.show_toast(Toast::error(tr!(could_not_open_example(
                    error = e.to_string()
                ))));
            }
        }
    }

    /// "Open" button — native picker for an existing `.skrib`, then open a
    /// project window on it. No backup sniff, same reasoning as
    /// [`Self::open_work`].
    pub fn pick_open(&self, ctx: &mut EventContext) {
        let req = crate::models::dialog_start_in(
            ctx,
            crate::models::FolderPurpose::OpenProject,
            FileDialogRequest::pick_file()
                .title(tr!(dialog_open_work_title()).resolve_now())
                .add_filter(tr!(dialog_filter_skrib()).resolve_now(), &["skrib"]),
        );
        let _ = ctx.pick_file(req, move |res, ectx| {
            if let FileDialogResult::File(Some(path)) = res {
                crate::models::remember_dialog_file(
                    ectx,
                    crate::models::FolderPurpose::OpenProject,
                    &path,
                );
                let file = path.to_string_lossy().into_owned();
                // A file that holds a project already on the recents list is a
                // copy of it: ask before it becomes a second project beside
                // the first — see `copies::open_offer`.
                let known = crate::models::RecentWorkListModel::known_paths();
                let probed = file.clone();
                ectx.spawn_local_with(
                    async move {
                        teksilo::prelude::spawn_blocking(move || {
                            let project = skrib_format::canonical_project_path(&probed);
                            if crate::backup::is_backup_path(&project) {
                                return None;
                            }
                            crate::copies::open_offer::twin_of(&project, None, &known)
                        })
                        .await
                        .unwrap_or(None)
                    },
                    move |twin, ectx| {
                        let open = |file: String| {
                            std::rc::Rc::new(move |c: &mut EventContext| {
                                crate::shell::windows::open_or_focus_project(c, &file);
                                c.close_window();
                            })
                        };
                        let Some(twin) = twin else {
                            open(file)(ectx);
                            return;
                        };
                        crate::copies::open_offer::present(
                            ectx,
                            &file,
                            &twin,
                            crate::copies::open_offer::Doors {
                                compare_here: None,
                                open_mine: open(twin.path.clone()),
                                open_copy: open(file.clone()),
                            },
                        );
                    },
                )
                .detach();
            }
        });
    }

    /// "New Work" button — present the New Work modal directly in the
    /// Launcher window. There is no `App`/`work.new` global action to
    /// dispatch an intent to here (that action only exists inside an
    /// already-open project window's tree), so this builds
    /// [`NewWorkPanel::new_for_launcher`] directly: submitting the form opens
    /// a project window carrying `PendingAction::New`, then closes the
    /// Launcher — see `NewWorkViewModel::create`.
    pub fn new_work(&self, ctx: &mut EventContext) {
        let app_ctx = self.app_ctx.clone();
        let factory = self.factory.clone();
        ctx.present_modal(
            ModalRequest::deferred(move |t| {
                t.add(NewWorkPanel::new_for_launcher(
                    app_ctx.clone(),
                    factory.clone(),
                ))
            })
            .presentation(ModalPresentation::InTree)
            .title(tr!(new_work_title()).resolve_now())
            .close_behavior(ModalCloseBehavior::EscapeOrClickOutside)
            .size(640, 620),
        );
    }

    /// "From documents…" — the cold-start door for a writer whose book is
    /// currently a folder of Markdown files and who has no project yet.
    ///
    /// **Project first, files second**, and files exactly once. This door used
    /// to open a bare file picker before anything else, which put the writer
    /// through three dialogs — pick files, fill a New Work form offering
    /// templates that would collide with what was about to be imported, then the
    /// import wizard asking for the files all over again, because that wizard is
    /// where they are reviewed, ordered and pointed at a destination.
    ///
    /// So: the New Work form ([`crate::new_work::NewWorkPurpose::FromDocuments`]),
    /// which drops the template and paratext questions and says on its last step
    /// what comes next, then the project, then the import wizard over it. The cost of not
    /// validating the documents first is a project on disk that the writer can
    /// close and delete — against a question asked twice, every single time.
    pub fn new_work_from_documents(&self, ctx: &mut EventContext) {
        let app_ctx = self.app_ctx.clone();
        let factory = self.factory.clone();
        ctx.present_modal(
            ModalRequest::deferred(move |t| {
                t.add(NewWorkPanel::new_for_launcher_from_documents(
                    app_ctx.clone(),
                    factory.clone(),
                ))
            })
            .presentation(ModalPresentation::InTree)
            .title(tr!(new_work_documents_title()).resolve_now())
            .close_behavior(ModalCloseBehavior::EscapeOrClickOutside)
            .size(640, 620),
        );
    }

    /// The sidebar's GitHub / Discord links — hand the URL to the OS default
    /// handler, i.e. the user's browser.
    ///
    /// Delegates to [`crate::shared::external_link`], which prose hyperlinks
    /// also go through. These URLs come from the running identity
    /// ([`crate::identity::links`]), not from the writer, and would not need its
    /// scheme check, but one opener means one place where "what may a click
    /// launch" is decided, rather than a rule that holds in the manuscript and
    /// not here.
    pub fn open_link(&self, url: &str, ctx: &mut EventContext) {
        crate::shared::external_link::open_external_link(url, ctx);
    }
}

/// Project a recents `ListModel` through a live query.
///
/// The returned [`SortFilterListModel`] is the framework's own filter
/// projection — the list binds to it and re-renders on its `Reset`, so nothing
/// here has to rebuild a widget or maintain a parallel filtered `Vec`.
///
/// **Why the filter is pushed imperatively** instead of the tidier
/// `view.filters_signal(search.map(|q| ..))`: `SortFilterListModel::filters_signal`
/// *observes* the signal it is handed, and `Signal::observe` panics on a
/// **derived** signal (`try_observe` → `SignalAccessError::ReadOnly`) — which is
/// all `search.map(..)` can ever produce. So we observe the mutable query itself
/// and call `set_filter`, which is the same one-way flow, minus the panic.
///
/// The returned `ObserverHandle` **must be held**: dropping it detaches the
/// observer, and the field goes back to typing into a signal nobody reads.
fn project_recents(
    rows: ListModel<RecentWorkDto>,
    search: &Signal<String>,
    selection: SelectionModel,
) -> (SortFilterListModel<RecentWorkDto>, ObserverHandle) {
    let view = SortFilterListModel::new(rows).with_predicate(RECENTS_QUERY, |text| {
        let needle = text.trim().to_lowercase();
        Box::new(move |row: &RecentWorkDto| recent_matches(row, &needle))
    });

    let filter_view = view.clone();
    let handle = search.observe(move |query| {
        // An all-whitespace query is not a query. `set_filter` with empty text
        // *removes* the column's filter, which is exactly "show everything".
        filter_view.set_filter(RECENTS_QUERY, query.trim());
        // Selection over a projection is positional (`SortFilterListModel::Key
        // = usize`, deliberately), so the rows under the cursor just changed
        // identity: visible row 3 is a different work now, or is gone. Leaving
        // the old index selected would aim the highlight — and Enter — at
        // whatever slid into it. Put the cursor on the top match, the way every
        // search list does.
        if filter_view.len() > 0 {
            selection.select(0);
        } else {
            selection.clear();
        }
    });
    (view, handle)
}

/// Does a recent work match the query? Case-insensitive substring over the two
/// things the row actually shows: its **title** and its **path** — the path
/// being what tells two `Draft.skrib`s in different folders apart. Same rule as
/// the outline tree's search (`BinderBinderItemsTreeModel`), so "find by typing"
/// means one thing across the app.
fn recent_matches(row: &RecentWorkDto, needle: &str) -> bool {
    row.title.to_lowercase().contains(needle) || row.absolute_path.to_lowercase().contains(needle)
}

/// The recents region's page index: nothing recorded / nothing matched / the
/// list. See `RECENTS_PAGE_*`.
///
/// **Derived, and that is what makes it correct.** A derived signal recomputes
/// lazily when a source is dirty — i.e. at bind time, *after* the query
/// observer in [`project_recents`] has already re-run the filter — so reading
/// `view.len()` inside sees the new projection, not the old one. Its two sources
/// are the only roots a row count can move on: the query, and the MRU's refresh
/// counter (bumped on every `LoadWork`/`NewWork`).
fn recents_page_signal(
    rows: ListModel<RecentWorkDto>,
    view: SortFilterListModel<RecentWorkDto>,
    search: &Signal<String>,
    version: &Signal<u64>,
) -> Signal<usize> {
    search.zip(version).map(move |_| {
        if rows.is_empty() {
            RECENTS_PAGE_EMPTY
        } else if view.len() == 0 {
            RECENTS_PAGE_NO_MATCH
        } else {
            RECENTS_PAGE_LIST
        }
    })
}

/// Write an embedded example's bytes to a per-user temp dir (always rewritten,
/// so a stale/partial copy never blocks a fresh open) and return its path.
fn write_temp_example(file_name: &str, bytes: &[u8]) -> std::io::Result<String> {
    let mut dir = std::env::temp_dir();
    dir.push("skribisto-examples");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(file_name);
    std::fs::write(&path, bytes)?;
    Ok(path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::backup::BackupSettingsViewModel;
    use crate::models::{BackupSettingsService, TreeExpansionService, WorkspaceLayoutService};
    use crate::sessions::WorkRegistry;
    use crate::spellcheck::SpellcheckService;

    /// A minimal, fully in-memory `ProjectWindowFactory` — enough plumbing to
    /// construct a `WelcomeViewModel` in a test; these particular tests never
    /// exercise the factory's `window_config` (which now mints a fresh
    /// `AppIds`/`OutlineViewModel`/`ExportViewModel`/`WorkSession` per call —
    /// see `ProjectWindowFactory::window_config`'s doc — so this helper only
    /// needs the *ingredients*, not a pre-built session).
    fn test_factory(app_ctx: Rc<AppContext>) -> ProjectWindowFactory {
        let backup_settings =
            BackupSettingsViewModel::new(BackupSettingsService::in_memory_default());
        ProjectWindowFactory::new(
            app_ctx,
            WorkRegistry::new(),
            SpellcheckService::new(),
            backup_settings,
            WorkspaceLayoutService::in_memory_default(),
            TreeExpansionService::in_memory_default(),
            Signal::new(false), // autosave_menu
            Signal::new(true),  // spellcheck_menu (default on)
            Signal::new(true),  // comments_menu (default on)
            Signal::new(true),  // margin_lane_menu (default on)
            Signal::new(false), // dim_text_menu (default off)
        )
    }

    /// **The defect.** The recents list dated each project on UTC's calendar,
    /// so one opened on a Tokyo morning was listed under the previous day.
    #[test]
    fn a_recent_project_is_dated_on_the_writers_calendar() {
        use crate::shared::stamps::{Zone, override_writer_zone};
        let _tokyo = override_writer_zone(Zone::tokyo());
        let dto = RecentWorkDto {
            last_opened_at: chrono::DateTime::parse_from_rfc3339("2026-03-03T23:30:00Z")
                .expect("a valid instant")
                .with_timezone(&chrono::Utc),
            ..Default::default()
        };
        assert_eq!(WelcomeViewModel::last_opened_day(&dto), "2026-03-04");
    }

    #[test]
    fn welcome_show_default_on_and_persists() {
        // A real TOML store at a unique temp path (no in-memory store exists).
        let path = std::env::temp_dir().join(format!(
            "skribisto-welcome-test-{}.toml",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let store = SettingsStore::open(path.clone()).expect("open settings store");
        let app_ctx = Rc::new(AppContext::new());

        let vm = WelcomeViewModel::new(&store, app_ctx.clone(), test_factory(app_ctx.clone()));
        assert!(vm.show_welcome().get(), "defaults to on");

        vm.show_welcome().set(false);
        // A second facade over the same store observes the change (same cached
        // signal per key) — the store-backed-facade invariant.
        let vm2 = WelcomeViewModel::new(&store, app_ctx.clone(), test_factory(app_ctx));
        assert!(
            !vm2.show_welcome().get(),
            "toggle persists across instances"
        );

        let _ = std::fs::remove_file(&path);
    }

    // ── the recents search ───────────────────────────────────────────────────
    //
    // Exercised through the free functions rather than through a whole
    // `WelcomeViewModel`, so the rows are fabricated here: the real
    // `RecentWorkListModel` reads the *user's* persisted MRU file, which would
    // make "does this query match" depend on whatever the person running the
    // tests happens to have opened.

    fn recent(title: &str, path: &str) -> RecentWorkDto {
        RecentWorkDto {
            title: title.to_string(),
            absolute_path: path.to_string(),
            ..Default::default()
        }
    }

    /// Three works, one of which ("Faux-semblants") is only findable by title,
    /// one ("Draft") only by the folder it sits in.
    fn sample_rows() -> ListModel<RecentWorkDto> {
        ListModel::from_vec(vec![
            recent("Faux-semblants", "/home/w/novels/Faux-semblants.skrib"),
            recent("Starforgers", "/home/w/sci-fi/Starforgers.skrib"),
            recent("Draft", "/home/w/novels/Draft.skrib"),
        ])
    }

    fn wired(
        rows: ListModel<RecentWorkDto>,
    ) -> (
        Signal<String>,
        SortFilterListModel<RecentWorkDto>,
        SelectionModel,
        ObserverHandle,
    ) {
        let search = Signal::new(String::new());
        let selection = SelectionModel::new(SelectionMode::Single);
        let (view, obs) = project_recents(rows, &search, selection.clone());
        (search, view, selection, obs)
    }

    fn titles(view: &SortFilterListModel<RecentWorkDto>) -> Vec<String> {
        (0..view.len())
            .filter_map(|i| view.with_item(i, |r| r.title.clone()))
            .collect()
    }

    /// The bug this whole change exists for: the field wrote into a signal
    /// nobody read, so typing filtered nothing.
    #[test]
    fn typing_filters_the_recents_list() {
        let (search, view, _sel, _obs) = wired(sample_rows());
        assert_eq!(view.len(), 3, "no query = every recent work");

        search.set("star".to_string());
        assert_eq!(titles(&view), ["Starforgers"], "case-insensitive on title");

        // Matched on the *path* only — the row shows it, so it is searchable.
        search.set("sci-fi".to_string());
        assert_eq!(titles(&view), ["Starforgers"]);

        search.set("novels".to_string());
        assert_eq!(titles(&view), ["Faux-semblants", "Draft"]);

        search.set("zzz".to_string());
        assert!(view.len() == 0, "a query nothing matches empties the list");

        search.set(String::new());
        assert_eq!(view.len(), 3, "clearing the field restores every row");
    }

    /// An all-whitespace query is not a query — it must not empty the list.
    #[test]
    fn a_blank_query_is_no_filter() {
        let (search, view, _sel, _obs) = wired(sample_rows());
        search.set("   ".to_string());
        assert_eq!(view.len(), 3);
        // …and a padded one still finds its row.
        search.set("  star  ".to_string());
        assert_eq!(titles(&view), ["Starforgers"]);
    }

    /// The cursor is positional over the projection, so it has to move with it —
    /// otherwise Enter opens whatever row slid under the stale index. Here: park
    /// the cursor on row 2 ("Draft"), then filter down to one row; if the index
    /// stayed at 2 it would point past the end of the list.
    #[test]
    fn the_cursor_follows_the_filtered_rows() {
        let (search, view, selection, _obs) = wired(sample_rows());
        selection.select(2);
        assert_eq!(selection.selected_indices(), [2]);

        search.set("star".to_string());
        assert_eq!(
            selection.selected_indices(),
            [0],
            "the cursor lands on the top match, in range"
        );
        assert_eq!(
            view.with_item(0, |r| r.title.clone()).as_deref(),
            Some("Starforgers"),
            "…and row 0 really is the match — the index the list hands back \
             resolves against the projection"
        );

        search.set("zzz".to_string());
        assert!(
            selection.selected_indices().is_empty(),
            "nothing matched: no cursor to have"
        );
    }

    /// "No recent works yet" and "nothing matched your search" are different
    /// facts; the region shows a different page for each, and the list for
    /// neither.
    #[test]
    fn the_page_tells_empty_apart_from_no_match() {
        let rows = sample_rows();
        let (search, view, _sel, _obs) = wired(rows.clone());
        let version = Signal::new(0u64);
        let page = recents_page_signal(rows.clone(), view, &search, &version);

        assert_eq!(page.get(), RECENTS_PAGE_LIST);

        search.set("zzz".to_string());
        assert_eq!(page.get(), RECENTS_PAGE_NO_MATCH, "matched nothing");

        search.set(String::new());
        assert_eq!(page.get(), RECENTS_PAGE_LIST);

        rows.clear();
        assert_eq!(
            page.get(),
            RECENTS_PAGE_EMPTY,
            "no recents at all — regardless of the query"
        );
        search.set("star".to_string());
        assert_eq!(page.get(), RECENTS_PAGE_EMPTY);
    }
}
