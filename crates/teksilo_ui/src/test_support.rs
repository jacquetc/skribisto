// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Test-only scaffolding for headless widget tests.
//!
//! **Why this exists.** Several panes call `ctx.subscribe_event(..)` in their wiring
//! child so they re-source on backend changes — the Overview table, the Corkboard grid,
//! the manuscript stream. A bare [`WidgetTree`](teksilo::core::widget_tree::WidgetTree)
//! has no event source, and `subscribe_event` *panics* when there is none, so those panes
//! simply could not be laid out in a test at all. They were therefore only ever tested on
//! the container's own page, which is precisely the segment none of them occupy.
//!
//! [`tree_with_events`] closes that hole: it registers the same
//! [`EventSource`](teksilo::core::event_source::EventSource) adapter the real app does,
//! over a throwaway `AppContext`, plus a no-op poster. The subscriptions are real — they
//! are simply never fired, because nothing in a headless test mutates the store on a
//! background thread.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use teksilo::core::WidgetEvent;
use teksilo::core::accessibility::widget_id_to_node_id;
use teksilo::core::event_source::{
    AppEventPoster, EventSourceAdapter, SubscriptionId, TreeAppContext,
};
use teksilo::core::widget_id::WidgetId;
use teksilo::core::widget_tree::WidgetTree;
use teksilo::i18n::lit;
use teksilo::prelude::{EventContext, SizeProposal};
use teksilo::settings::SettingsStore;
use teksilo::widgets::{Button, ToastRegistry};

use frontend::{AppContext, EventHubClient};

/// A poster that drops everything.
///
/// The real one hands an event to the winit event loop; there is no loop here, and a
/// headless test asserts on **layout**, not on delivery. Dropping is honest — the
/// alternative (buffering events nobody drains) would only look like it worked.
struct NullPoster;

impl AppEventPoster for NullPoster {
    fn post_subscription_event(&self, _sub_id: SubscriptionId, _event: Box<dyn Any + Send>) {}
}

/// A poster that keeps what it is handed, for a test that delivers it itself.
// Its only users are tests over the real store, which the `mocks` build does not compile.
#[cfg(not(feature = "mocks"))]
#[derive(Default)]
struct QueuePoster {
    posted: std::sync::Mutex<Vec<(SubscriptionId, Box<dyn Any + Send>)>>,
}

#[cfg(not(feature = "mocks"))]
impl AppEventPoster for QueuePoster {
    fn post_subscription_event(&self, sub_id: SubscriptionId, event: Box<dyn Any + Send>) {
        self.posted.lock().unwrap().push((sub_id, event));
    }
}

/// The backend events posted to a tree built by [`tree_with_delivered_events`].
// Its only users are tests over the real store, which the `mocks` build does not compile.
#[cfg(not(feature = "mocks"))]
pub(crate) struct PostedEvents {
    poster: Arc<QueuePoster>,
}

#[cfg(not(feature = "mocks"))]
impl PostedEvents {
    /// Hands the tree's subscriptions every event posted so far, the way the event
    /// loop does, and keeps doing so until `done` holds or two seconds have passed:
    /// the hub posts from its own thread, a moment after the store changed.
    /// Returns whether `done` held.
    pub(crate) fn deliver_until(&self, tree: &WidgetTree, done: impl Fn() -> bool) -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            let posted = std::mem::take(&mut *self.poster.posted.lock().unwrap());
            for (sub_id, event) in posted {
                tree.app_context()
                    .dispatch_subscription_event(sub_id, event.as_ref());
            }
            if done() {
                return true;
            }
            if std::time::Instant::now() > deadline {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

// Its only users are flow tests, which the `mocks` build does not compile.
#[cfg(not(feature = "mocks"))]
impl PostedEvents {
    /// Hands every event posted so far to the tree's subscriptions, the way the
    /// application's event loop does: a plain subscription is called with the
    /// event, one registered with `subscribe_event_with_ctx` with a real
    /// `EventContext` of the tree (whatever it asks of it, a modal, a dismissal, a
    /// toast, is queued on the tree as in a window). Returns how many it handed.
    pub(crate) fn deliver_all(&self, tree: &mut WidgetTree) -> usize {
        let posted = std::mem::take(&mut *self.poster.posted.lock().unwrap());
        let count = posted.len();
        for (sub_id, event) in posted {
            let app = tree.app_context().clone();
            if app.ctx_subscription_target(sub_id).is_some() {
                tree.run_with_event_context(&mut teksilo::core::NoopWindowOps, |c| {
                    app.dispatch_subscription_event_with_ctx(sub_id, event.as_ref(), c);
                });
            } else {
                app.dispatch_subscription_event(sub_id, event.as_ref());
            }
        }
        count
    }
}

/// As [`tree_with_events`], with the events really delivered: for a test of what a
/// widget does when the store changes under it.
// Its only users are tests over the real store, which the `mocks` build does not compile.
#[cfg(not(feature = "mocks"))]
pub(crate) fn tree_with_delivered_events(app_ctx: &Rc<AppContext>) -> (WidgetTree, PostedEvents) {
    let mut tree = WidgetTree::new();
    let client = EventHubClient::new(&app_ctx.event_hub);
    // Started, unlike `tree_with_events`'s: this one's subscribers are to be called.
    client.start(app_ctx.shutdown_rx.clone());
    let adapter = EventSourceAdapter::new(crate::EventHubSource { client });
    let poster = Arc::new(QueuePoster::default());
    tree.set_app_context(Rc::new(TreeAppContext::with_source_and_poster(
        adapter,
        poster.clone(),
    )));
    (tree, PostedEvents { poster })
}

/// [`tree_with_delivered_events`], with a [`ToastHost`](teksilo::widgets::ToastHost)
/// mounted over a real [`ToastRegistry`]: a toast a handler shows is built into
/// widgets the way a window shows it, so what a test then finds in the tree (the
/// toast named by its title, its body under it) is what the writer reads. The
/// registry is returned for the test to bind its window to a Work, as the
/// application does (`ToastRegistry::set_window_audience`): a toast about a Work
/// is shown only in the windows on that Work. The last value is the host, under
/// which the toasts are built. `runtime`, when given, is the application's
/// asynchronous runtime, which the test ticks itself.
// Its only users are flow tests, which the `mocks` build does not compile.
#[cfg(not(feature = "mocks"))]
pub(crate) fn tree_with_delivered_events_and_toasts(
    app_ctx: &Rc<AppContext>,
    runtime: Option<teksilo::prelude::AsyncRuntimeHandle>,
) -> (WidgetTree, PostedEvents, ToastRegistry, WidgetId) {
    use teksilo::widgets::{ToastHost, ToastInstallOptions};

    let options = ToastInstallOptions {
        archive: None,
        ..ToastInstallOptions::default()
    };
    let registry = ToastRegistry::new(options.clone());
    let mut state: HashMap<TypeId, Box<dyn Any>> = HashMap::new();
    state.insert(TypeId::of::<ToastRegistry>(), Box::new(registry.clone()));
    if let Some(runtime) = runtime {
        state.insert(
            TypeId::of::<teksilo::prelude::AsyncRuntimeHandle>(),
            Box::new(runtime),
        );
    }
    let mut tree = WidgetTree::new();
    let client = EventHubClient::new(&app_ctx.event_hub);
    client.start(app_ctx.shutdown_rx.clone());
    let adapter = EventSourceAdapter::new(crate::EventHubSource { client });
    let poster = Arc::new(QueuePoster::default());
    tree.set_app_context(Rc::new(
        TreeAppContext::with_source_and_poster(adapter, poster.clone()).with_app_state(state),
    ));
    tree.set_theme(teksilo::presets::intui::light());
    let host = tree.add(ToastHost::new(registry.clone(), options));
    (tree, PostedEvents { poster }, registry, host)
}

/// Put at `at` the project of the file `from` as a build of a later version
/// of the format would have written it: a project kept as a folder whose
/// manifest asks for a version this build does not have. Whatever was at `at`
/// is replaced. Reading it answers that a newer version is needed.
// Its only users are flow tests, which the `mocks` build does not compile.
#[cfg(not(feature = "mocks"))]
pub(crate) fn later_version_at(from: &std::path::Path, at: &std::path::Path) {
    let mut bundle = skrib_format::read_bundle(&from.to_string_lossy()).expect("a project");
    bundle.manifest.shape = skrib_format::ShapeTag::Folder;
    if at.is_dir() {
        std::fs::remove_dir_all(at).unwrap();
    } else if at.exists() {
        std::fs::remove_file(at).unwrap();
    }
    skrib_format::write_bundle(
        &at.to_string_lossy(),
        skrib_format::SkribShape::ExplodedFolder,
        &bundle,
    )
    .unwrap();
    let manifest = at.join("project.skrib");
    let text = std::fs::read_to_string(&manifest).unwrap();
    let now = format!("format_version: {}", skrib_format::FORMAT_VERSION);
    assert!(text.contains(&now), "{text}");
    let mut text = text.replace(&now, "format_version: 9999");
    // Its read floor, when it states one, raised out of reach too.
    let key = "format_min_read_version: Some(";
    if let Some(start) = text.find(key) {
        let rest = &text[start + key.len()..];
        let end = rest.find(')').unwrap();
        text = format!("{}{key}9999{}", &text[..start], &rest[end..]);
    }
    std::fs::write(&manifest, text).unwrap();
    assert!(matches!(
        skrib_format::read_bundle(&at.to_string_lossy()),
        Err(skrib_format::SkribFormatError::TooNew { .. })
    ));
}

/// A `WidgetTree` that can host widgets which subscribe to backend events.
///
/// Pass the same `AppContext` the widgets under test were built against, so their
/// subscriptions land on the store they read.
pub(crate) fn tree_with_events(app_ctx: &Rc<AppContext>) -> WidgetTree {
    tree_with_events_and_state(app_ctx, HashMap::new())
}

pub(crate) fn tree_with_settings(app_ctx: &Rc<AppContext>) -> WidgetTree {
    tree_with_settings_store(app_ctx, &temp_settings_store())
}

/// [`tree_with_settings`] over a store the test keeps, so it can write a key before
/// the widgets under test read it, read back what they wrote, and hand the same store
/// to a second tree, as a second opening of a window would find it.
pub(crate) fn tree_with_settings_store(
    app_ctx: &Rc<AppContext>,
    store: &SettingsStore,
) -> WidgetTree {
    let mut state: HashMap<TypeId, Box<dyn Any>> = HashMap::new();
    state.insert(TypeId::of::<SettingsStore>(), Box::new(store.clone()));
    tree_with_events_and_state(app_ctx, state)
}

/// A settings store of the test's own, in a file no other test opens.
pub(crate) fn temp_settings_store() -> SettingsStore {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "skribisto_test_support_settings_{}_{n}.toml",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    SettingsStore::open(path).expect("open temp settings store")
}

/// A `WidgetTree` with a real [`ToastRegistry`] installed as `app_state`, so
/// `ctx.show_toast(...)` inside a wired handler reaches the SAME registry the
/// caller can then inspect via [`ToastRegistry::live_count`].
///
/// **Why this exists.** A test that only calls `work_scoped_toast_id(...)`
/// twice and compares the strings never touches the real call site — reverting
/// it to a bare static id would still pass. Driving the ACTUAL view-model
/// method through a real `EventContext` (wire a `Button` to it, then
/// [`click`] it) and asserting on `registry.live_count()` catches that: a bare
/// id collapses two Works' toasts into one live entry via
/// `ToastRegistry::enqueue`'s update-in-place merge.
pub(crate) fn tree_with_toast_registry(
    app_ctx: &Rc<AppContext>,
    registry: &ToastRegistry,
) -> WidgetTree {
    let mut state: HashMap<TypeId, Box<dyn Any>> = HashMap::new();
    state.insert(TypeId::of::<ToastRegistry>(), Box::new(registry.clone()));
    tree_with_events_and_state(app_ctx, state)
}

/// [`tree_with_toast_registry`] with a [`ToastHost`] mounted over a blank page, so a
/// toast is built into widgets the way a window shows it: what a test then finds in the
/// tree is what the writer sees, spinner included.
pub(crate) fn tree_with_toast_host(app_ctx: &Rc<AppContext>) -> (WidgetTree, ToastRegistry) {
    toast_host_over(app_ctx, HashMap::new())
}

/// [`tree_with_toast_host`] with a settings store of the test's own too, for a handler
/// that reads a setting before it says anything. Real-backend only, as its one user is.
#[cfg(not(feature = "mocks"))]
pub(crate) fn tree_with_toast_host_and_settings(
    app_ctx: &Rc<AppContext>,
) -> (WidgetTree, ToastRegistry) {
    let mut state: HashMap<TypeId, Box<dyn Any>> = HashMap::new();
    state.insert(
        TypeId::of::<SettingsStore>(),
        Box::new(temp_settings_store()),
    );
    toast_host_over(app_ctx, state)
}

fn toast_host_over(
    app_ctx: &Rc<AppContext>,
    mut state: HashMap<TypeId, Box<dyn Any>>,
) -> (WidgetTree, ToastRegistry) {
    use teksilo::presets::intui;
    use teksilo::widgets::{Expand, FixedSize, Spacer, ToastHost, ToastInstallOptions, ZStack};

    let options = ToastInstallOptions {
        archive: None,
        ..ToastInstallOptions::default()
    };
    let registry = ToastRegistry::new(options.clone());
    state.insert(TypeId::of::<ToastRegistry>(), Box::new(registry.clone()));
    let mut tree = tree_with_events_and_state(app_ctx, state);
    tree.set_theme(intui::light());
    let page = tree.add(
        FixedSize::new()
            .width(400.0)
            .height(300.0)
            .child(Spacer::new()),
    );
    let host = tree.add(ToastHost::new(registry.clone(), options));
    let filled = tree.add(Expand::new().respect_intrinsic().child(page));
    tree.add(ZStack::new().child(filled).child(host));
    (tree, registry)
}

/// Whether a toast in `tree` shows a spinner: the progress indicator a loading toast
/// leads with, and the only one a tree from [`tree_with_toast_host`] can hold.
pub(crate) fn shows_a_spinner(tree: &WidgetTree) -> bool {
    tree.find_by_role(teksilo::core::accesskit::Role::ProgressIndicator)
        .is_some()
}

/// Click `id` in `tree` via an AccessKit `Click` action — the same
/// synthetic-activation path `outline.rs`'s rename tests use, so a wired
/// `Button::on_activate_fn` (or any `on_activate_fn`) handler runs with a
/// real `EventContext`, not merely a direct fn call bypassing dispatch.
pub(crate) fn click(tree: &mut WidgetTree, id: WidgetId) {
    tree.dispatch_event(WidgetEvent::AccessAction {
        action: teksilo::core::accesskit::Action::Click,
        target: Some(id),
        target_node: widget_id_to_node_id(id),
        data: None,
    });
}

/// Run `f` with a real `EventContext`, the way a button press would: a `Button`
/// wired to it is added to `tree` as a root of its own and [`click`]ed, with a
/// layout pass on either side so whatever `f` raised (a toast, a modal request)
/// has been built by the time this returns. For view-model methods that need
/// the context but do not call for a widget of their own to test.
pub(crate) fn press(tree: &mut WidgetTree, f: impl Fn(&mut EventContext) + 'static) {
    let button = tree.add(Button::new(lit!("press")).on_activate_fn(f));
    tree.layout(SizeProposal::exact(900.0, 600.0));
    click(tree, button);
    tree.layout(SizeProposal::exact(900.0, 600.0));
}

/// The titles of the dialogs presented since the last drain, taking them off the
/// queue. A headless tree has no window manager to present them, so they wait
/// there, and the title is what tells one dialog from another.
pub(crate) fn drain_dialog_titles(tree: &mut WidgetTree) -> Vec<String> {
    tree.drain_pending_modal_requests()
        .into_iter()
        .filter_map(|queued| queued.request.title)
        .collect()
}

/// Click the button labelled `label` in the dialog a press raised last, after
/// checking it is the one titled `title`. The others still queued are dropped.
pub(crate) fn answer_dialog(tree: &mut WidgetTree, title: &str, label: &str) {
    answer_dialog_with(tree, title, label, &mut teksilo::core::NoopWindowOps);
}

/// [`answer_dialog`], dispatching the click through `ops`: for an answer that
/// opens or closes windows, which a bare tree's own no-op window sink refuses.
pub(crate) fn answer_dialog_with(
    tree: &mut WidgetTree,
    title: &str,
    label: &str,
    ops: &mut dyn teksilo::core::window::WindowOps,
) {
    use teksilo::core::ModalContent;
    let request = tree
        .drain_pending_modal_requests()
        .pop()
        .expect("a question is asked")
        .request;
    assert_eq!(request.title.as_deref(), Some(title));
    let ModalContent::Deferred(builder) = request.content else {
        panic!("a MessageBox presents deferred content");
    };
    builder(tree);
    tree.layout(SizeProposal::exact(900.0, 600.0));
    let button = tree.find_by_label(label).expect("the question offers it");
    tree.dispatch_event_with_ops(
        WidgetEvent::AccessAction {
            action: teksilo::core::accesskit::Action::Click,
            target: Some(button),
            target_node: widget_id_to_node_id(button),
            data: None,
        },
        ops,
    );
}

/// Points the open registry at a directory of the test's own for as long as
/// this lives, so code that consults it (the import dialogs' refusal to write
/// over an open project) neither reads nor reaps the machine's real lock files.
/// The override is per thread, like the test itself.
pub(crate) struct IsolatedOpenRegistry {
    _dir: tempfile::TempDir,
}

impl IsolatedOpenRegistry {
    pub(crate) fn new() -> Self {
        let dir = tempfile::tempdir().expect("a temporary open-registry directory");
        crate::shell::open_registry::set_dir_override(Some(dir.path().to_path_buf()));
        Self { _dir: dir }
    }
}

impl Drop for IsolatedOpenRegistry {
    fn drop(&mut self) {
        crate::shell::open_registry::set_dir_override(None);
    }
}

/// Has the open registry compare project paths in another platform's rules for as
/// long as this lives, on this thread: how a test on Linux proves that two Windows
/// spellings of one target are one project.
pub(crate) struct ForeignPathStyle;

impl ForeignPathStyle {
    pub(crate) fn new(style: crate::shell::open_registry::PathStyle) -> Self {
        crate::shell::open_registry::set_path_style_override(Some(style));
        Self
    }
}

impl Drop for ForeignPathStyle {
    fn drop(&mut self) {
        crate::shell::open_registry::set_path_style_override(None);
    }
}

/// As [`tree_with_events`], plus whatever `state` the caller supplies: the general
/// form [`tree_with_settings`]/[`tree_with_toast_registry`] each specialise for one
/// type. Reach for this directly when a pane needs more than one `app_state` type at
/// once (e.g. both `TagsViewModel` and `MentionIndex`), rather than layering two
/// single-purpose helpers that would each build (and discard) their own `WidgetTree`.
pub(crate) fn tree_with_app_state(
    app_ctx: &Rc<AppContext>,
    state: HashMap<TypeId, Box<dyn Any>>,
) -> WidgetTree {
    tree_with_events_and_state(app_ctx, state)
}

pub(crate) fn tree_with_events_and_state(
    app_ctx: &Rc<AppContext>,
    state: HashMap<TypeId, Box<dyn Any>>,
) -> WidgetTree {
    let mut tree = WidgetTree::new();
    let client = EventHubClient::new(&app_ctx.event_hub);
    let adapter = EventSourceAdapter::new(crate::EventHubSource { client });
    tree.set_app_context(Rc::new(
        TreeAppContext::with_source_and_poster(adapter, Arc::new(NullPoster)).with_app_state(state),
    ));
    tree
}

/// First node at/under `root` whose fully-qualified type name ends with `suffix`
/// (DFS pre-order); type names come from `std::any::type_name`, so match the leaf.
///
/// Shared rather than re-declared per test module: this was written twice, once
/// in `tabs::tests` and once in `docks::inspector::tests`, and the two copies had
/// already drifted (`ends_with` against `contains`) — which is the difference
/// between "the Wrap" and "the WrapPanel that happens to contain it".
pub(crate) fn first_of_type(tree: &WidgetTree, root: WidgetId, suffix: &str) -> Option<WidgetId> {
    if tree
        .widget_type_name(root)
        .is_some_and(|n| n.ends_with(suffix))
    {
        return Some(root);
    }
    tree.children(root)
        .into_iter()
        .find_map(|c| first_of_type(tree, c, suffix))
}

/// Run `f` with the **real shipped** `en-US` messages installed.
///
/// Not `I18nConfig::test_only` with a hand-copied list of patterns, which is
/// the other precedent in this crate (`project::open_failure`): that proves a
/// copy agrees with itself, and the point here is to assert the text a writer
/// actually reads, from the message that actually shipped.
///
/// It also has to exist at all: with no manager installed, a message carrying
/// a `{ $count -> … }` plural selector resolves to its own id. A test comparing
/// two such strings then compares two ids, and passes whatever the arguments.
pub(crate) fn with_real_messages(f: impl FnOnce()) {
    with_shipped_messages("en-US", f);
}

/// Run `f` with the shipped `.ftl` files of `locale` installed as the only locale,
/// so `tr!(…).resolve_now()` returns exactly what a writer running in it reads.
///
/// For the locales `tr!` cannot check at compile time: keys are validated against
/// `en-US` only, so a French message with a misspelt argument or a missing key
/// compiles, and only resolving it says so.
pub(crate) fn with_shipped_messages(locale: &str, f: impl FnOnce()) {
    use teksilo::i18n::config::I18nConfig;
    use teksilo::i18n::manager::I18nManager;
    use teksilo::i18n::thread_local::{clear, install};

    // The app's own catalogue, so a `.ftl` file added to it reaches these tests
    // too: `startup`'s drift test holds that list in step with the files on disk.
    let Some(&(tag, files)) = crate::startup::app_locales()
        .iter()
        .find(|(tag, _)| *tag == locale)
    else {
        panic!("{locale} is not a locale the app ships");
    };
    let id: teksilo::i18n::LanguageIdentifier = match tag.parse() {
        Ok(id) => id,
        Err(e) => panic!("{tag} is not a locale: {e:?}"),
    };
    clear();
    let cfg = I18nConfig::new()
        .source_locale(id.clone())
        .supported_locales([id.clone()])
        .compile_in(&[(tag, files)])
        .auto_detect_os_locale(false)
        .fallback_locale(id);
    install(I18nManager::from_config(&cfg));
    f();
    clear();
}

/// A project in a real backend, made the way New Work makes one and saved the way
/// Save does, for a test that follows a writer's edit all the way into the file.
///
/// Real-backend only: under `--features mocks` the Layer A singles fabricate their
/// rows, and nothing an edit does reaches a bundle.
#[cfg(not(feature = "mocks"))]
pub(crate) struct RealProject {
    pub(crate) app_ctx: Rc<AppContext>,
    pub(crate) ids: crate::app_ids::AppIds,
    pub(crate) work_id: u64,
    /// Where [`Self::save`] writes the project.
    pub(crate) path: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

#[cfg(not(feature = "mocks"))]
impl RealProject {
    /// An empty novel (a Book, one chapter folder holding one empty Scene), not yet
    /// on disk, with its ids seeded and an undo stack open.
    pub(crate) fn empty_novel() -> Self {
        Self::new_novel(false)
    }

    /// [`Self::empty_novel`], kept as a folder of files rather than one file.
    pub(crate) fn folder_novel() -> Self {
        Self::new_novel(true)
    }

    /// The project at `path` in `dir`, opened in a backend of its own the way
    /// Open Work opens one: what another session, or another computer, finds
    /// there.
    pub(crate) fn opened(path: std::path::PathBuf, dir: tempfile::TempDir) -> Self {
        use frontend::commands::{handling_app_lifecycle_commands, work_management_commands};

        let app_ctx = Rc::new(AppContext::new());
        handling_app_lifecycle_commands::initialize_app(&app_ctx).expect("initialize the app");
        work_management_commands::load_work(
            &app_ctx,
            &frontend::work_management::LoadWorkDto {
                media_root: String::new(),
                file_name: path.to_string_lossy().into_owned(),
            },
        )
        .expect("load_work opens the project");
        let work_id = frontend::commands::work_commands::get_all_work(&app_ctx)
            .expect("get_all_work")
            .pop()
            .expect("load_work made a Work")
            .id;
        let ids = crate::app_ids::AppIds::new();
        ids.seed(&app_ctx, work_id);
        ids.open_stack(&app_ctx);
        Self {
            app_ctx,
            ids,
            work_id,
            path,
            _dir: dir,
        }
    }

    /// Give the project's place on disk away, to be opened again with
    /// [`Self::opened`]: this session is over.
    pub(crate) fn into_place(self) -> (std::path::PathBuf, tempfile::TempDir) {
        (self.path, self._dir)
    }

    fn new_novel(is_folder: bool) -> Self {
        use frontend::commands::{handling_app_lifecycle_commands, work_management_commands};
        use frontend::work_management::{NewWorkDto, NewWorkTemplate};

        let dir = tempfile::tempdir().expect("a directory for the project");
        let path = if is_folder {
            dir.path().join("Novel")
        } else {
            dir.path().join("Novel.skrib")
        };
        let app_ctx = Rc::new(AppContext::new());
        handling_app_lifecycle_commands::initialize_app(&app_ctx).expect("initialize the app");
        work_management_commands::new_work(
            &app_ctx,
            &NewWorkDto {
                goal_unit: Default::default(),
                file_name: path.to_string_lossy().into_owned(),
                title: String::new(),
                is_folder,
                template_kind: NewWorkTemplate::EmptyNovel,
                labels: vec![],
                language: vec!["en-US".to_string()],
                author_name: String::new(),
                chapter_scene_mode: false,
                paratext_front: Vec::new(),
                paratext_back: Vec::new(),
                status_names: Vec::new(),
                status_ladder: Default::default(),
            },
        )
        .expect("new_work seeds the store");
        let work_id = frontend::commands::work_commands::get_all_work(&app_ctx)
            .expect("get_all_work")
            .pop()
            .expect("new_work made a Work")
            .id;
        let ids = crate::app_ids::AppIds::new();
        ids.seed(&app_ctx, work_id);
        ids.open_stack(&app_ctx);
        Self {
            app_ctx,
            ids,
            work_id,
            path,
            _dir: dir,
        }
    }

    /// The project's Scenes, in binder order: store id and durable uid.
    pub(crate) fn scenes(&self) -> Vec<(u64, uuid::Uuid)> {
        use frontend::common::entities::{BinderItemRole, BinderItemSubRole};
        crate::models::binder_stream::ordered_binder_items(&self.app_ctx, self.work_id)
            .into_iter()
            .filter_map(|row| {
                let item = frontend::commands::binder_item_commands::get_binder_item(
                    &self.app_ctx,
                    &row.id,
                )
                .ok()
                .flatten()?;
                (item.role == BinderItemRole::Item && item.sub_role == BinderItemSubRole::Scene)
                    .then_some((item.id, item.uid))
            })
            .collect()
    }

    /// Add a Scene right after the row `after`, at its indent, in its binder: store
    /// id and durable uid.
    pub(crate) fn add_scene_after(&self, after: u64, title: &str) -> (u64, uuid::Uuid) {
        use frontend::commands::{binder_commands, binder_item_commands, work_commands};
        use frontend::common::direct_access::binder::BinderRelationshipField;
        use frontend::common::direct_access::work::WorkRelationshipField;
        use frontend::common::entities::{BinderItemRole, BinderItemSubRole};
        use frontend::direct_access::CreateBinderItemDto;

        let indent = binder_item_commands::get_binder_item(&self.app_ctx, &after)
            .expect("get_binder_item")
            .expect("the row exists")
            .indent;
        let (binder_id, index) = work_commands::get_work_relationship(
            &self.app_ctx,
            &self.work_id,
            &WorkRelationshipField::Binders,
        )
        .expect("the project's binders")
        .into_iter()
        .find_map(|binder_id| {
            let items = binder_commands::get_binder_relationship(
                &self.app_ctx,
                &binder_id,
                &BinderRelationshipField::BinderItems,
            )
            .ok()?;
            let at = items.iter().position(|id| *id == after)?;
            Some((binder_id, at + 1))
        })
        .expect("the row is in a binder");
        let item = binder_item_commands::create_binder_item(
            &self.app_ctx,
            self.ids.stack_id.get(),
            &CreateBinderItemDto {
                title: title.to_string(),
                role: BinderItemRole::Item,
                sub_role: BinderItemSubRole::Scene,
                activated: true,
                is_exportable: true,
                indent,
                ..Default::default()
            },
            binder_id,
            i32::try_from(index).expect("a binder of a few rows"),
        )
        .expect("the scene is made");
        (item.id, item.uid)
    }

    /// Save to [`Self::path`] and wait for the write to finish.
    pub(crate) fn save(&self) {
        use frontend::commands::work_management_commands;
        use frontend::work_management::SaveWorkDto;

        let op_id = work_management_commands::save_work(
            &self.app_ctx,
            &SaveWorkDto {
                media_root: crate::media_paths::media_root_string(),
                work_id: self.work_id,
                file_name: self.path.to_string_lossy().into_owned(),
                replace: String::new(),
                without_history: false,
            },
        )
        .expect("the save starts");
        // Take the completion signal and let go of the manager's lock before
        // waiting: holding it would stall the very operation being waited on.
        let completion = self
            .app_ctx
            .long_operation_manager
            .lock()
            .expect("the long-operation manager")
            .completion_signal();
        assert!(
            completion.wait_for(&op_id, Some(std::time::Duration::from_secs(60))),
            "the save never finished"
        );
        work_management_commands::get_save_work_result(&self.app_ctx, &op_id)
            .expect("the save succeeded")
            .expect("a finished save has a result");
    }

    /// A session over this project, the way a project window holds one.
    pub(crate) fn session(&self) -> crate::sessions::WorkSession {
        work_session(&self.app_ctx, &self.ids)
    }

    /// Make every later save of this project fail, as a network drive that
    /// dropped or a USB key taken out does: the project's file is now said to
    /// live under a plain file, so nothing can be written there, even by root.
    ///
    /// The save's look at the file before writing is taken away first. With it,
    /// a path nothing can be read at is a save that stops and asks, which is
    /// another outcome with tests of its own; these tests want the write itself
    /// to fail, as a full disk makes it.
    pub(crate) fn make_unwritable(&self) {
        use frontend::commands::work_info_commands;

        if let Some(work) = self.ids.open_work(&self.app_ctx) {
            frontend::work_management::disk_baseline::forget(work);
        }

        let blocker = self.path.with_file_name("not-a-folder");
        std::fs::write(&blocker, b"").expect("the blocking file");
        let work_info_id = self.ids.work_info_id.get().expect("a WorkInfo");
        let mut info = work_info_commands::get_work_info(&self.app_ctx, &work_info_id)
            .expect("get_work_info")
            .expect("the WorkInfo exists");
        info.file_name = Some(blocker.join("Novel.skrib").to_string_lossy().into_owned());
        work_info_commands::update_work_info(&self.app_ctx, &info.into())
            .expect("the WorkInfo is updated");
    }

    /// Say the project now lives at `path`, as a Save As does once its copy is
    /// written: the window follows the copy.
    pub(crate) fn follow(&self, path: &std::path::Path) {
        use frontend::commands::work_info_commands;

        let work_info_id = self.ids.work_info_id.get().expect("a WorkInfo");
        let mut info = work_info_commands::get_work_info(&self.app_ctx, &work_info_id)
            .expect("get_work_info")
            .expect("the WorkInfo exists");
        info.file_name = Some(path.to_string_lossy().into_owned());
        work_info_commands::update_work_info(&self.app_ctx, &info.into())
            .expect("the WorkInfo is updated");
    }

    /// Open the saved project in a backend of its own, as reopening the file does.
    pub(crate) fn reopened(&self) -> Rc<AppContext> {
        use frontend::commands::work_management_commands;
        use frontend::work_management::LoadWorkDto;

        let app_ctx = Rc::new(AppContext::new());
        work_management_commands::load_work(
            &app_ctx,
            &LoadWorkDto {
                media_root: crate::media_paths::media_root_string(),
                file_name: self.path.to_string_lossy().into_owned(),
            },
        )
        .expect("the saved project opens");
        app_ctx
    }
}

/// A session over the Work `ids` names in `app_ctx`, the way a project window
/// holds one, with in-memory settings.
#[cfg(not(feature = "mocks"))]
pub(crate) fn work_session(
    app_ctx: &Rc<AppContext>,
    ids: &crate::app_ids::AppIds,
) -> crate::sessions::WorkSession {
    crate::sessions::WorkSession::new(
        app_ctx.clone(),
        ids.clone(),
        crate::spellcheck::SpellcheckService::new(),
        teksilo::widgets::DockingModel::new(),
        crate::backup::BackupSettingsViewModel::new(
            crate::models::BackupSettingsService::in_memory_default(),
        ),
        crate::models::WorkspaceLayoutService::in_memory_default(),
        crate::models::TreeExpansionService::in_memory_default(),
    )
}

/// Wait for the one save of `app_ctx` that failed, and the `LongOperation::Failed`
/// event its worker sent, built the way the long-operation manager builds it.
#[cfg(not(feature = "mocks"))]
pub(crate) fn failed_save_event(app_ctx: &AppContext) -> frontend::Event {
    use frontend::common::event::{LongOperationEvent, Origin};
    use frontend::common::long_operation::{OperationStatus, lock_or_recover};

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let failed = lock_or_recover(&app_ctx.long_operation_manager)
            .get_operations_summary()
            .into_iter()
            .find_map(|(id, status, _)| match status {
                OperationStatus::Failed(error) => Some((id, error)),
                _ => None,
            });
        if let Some((id, error)) = failed {
            return frontend::Event {
                origin: Origin::LongOperation(LongOperationEvent::Failed),
                ids: Vec::new(),
                data: Some(serde_json::json!({ "id": id, "error": error }).to_string()),
            };
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the save never failed"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// What the file at `path`, read by [`skrib_format::read_bundle`] (the reader every
/// open, backup and version goes through), holds for the row `uid`: its scene text,
/// and the footnotes kept beside it.
#[cfg(not(feature = "mocks"))]
pub(crate) fn saved_scene(
    path: &std::path::Path,
    uid: uuid::Uuid,
) -> (String, Vec<skrib_format::FootnoteFile>) {
    use frontend::common::entities::ContentRole;

    let bundle = match skrib_format::read_bundle(&path.to_string_lossy()) {
        Ok(bundle) => bundle,
        Err(e) => panic!("the saved project must read back: {e}"),
    };
    let Some(row) = bundle
        .binders
        .iter()
        .flat_map(|binder| &binder.items)
        .find(|row| row.item.uid == uid)
    else {
        panic!("the saved project holds no row {uid}");
    };
    let Some(prose_ref) = row
        .item
        .prose_refs
        .iter()
        .find(|prose_ref| prose_ref.role == ContentRole::SceneText)
    else {
        panic!("the saved row {uid} holds no scene text");
    };
    let text = row
        .prose
        .get(&prose_ref.file_id)
        .cloned()
        .unwrap_or_default();
    let notes = row
        .footnotes
        .get(&prose_ref.file_id)
        .cloned()
        .unwrap_or_default();
    (text, notes)
}

/// How long a test gives a text-document long operation, the import or export of a few
/// lines, before calling it stuck.
pub(crate) const OPERATION_LIMIT: std::time::Duration = std::time::Duration::from_secs(30);

/// Waits for a text-document long operation, and fails the test if it has not finished
/// within [`OPERATION_LIMIT`].
///
/// `Operation::wait` has no deadline, so an operation that never finished would hold
/// its test, and the CI job running it, until the job's own timeout. Use as
/// `doc.set_djot(text).and_then(finish)`.
pub(crate) fn finish<T>(
    operation: teksilo::text_document::Operation<T>,
) -> teksilo::text_document::Result<T> {
    operation.wait_timeout(OPERATION_LIMIT).unwrap_or_else(|| {
        panic!("a text-document operation did not finish within {OPERATION_LIMIT:?}")
    })
}

/// What [`PaneHost`] calls to build its pane.
#[cfg(feature = "mocks")]
type PaneBuilder =
    dyn FnMut(&mut teksilo::prelude::BuildContext) -> Box<dyn teksilo::prelude::Widget>;

/// Hosts what a plain pane builder returns, the way `settings::content::build` hosts a
/// Settings page: the builder is handed the host's own `BuildContext`, so effects it
/// installs live as long as the host.
#[cfg(feature = "mocks")]
pub(crate) struct PaneHost {
    build: Box<PaneBuilder>,
    child: Option<WidgetId>,
}

#[cfg(feature = "mocks")]
impl PaneHost {
    pub(crate) fn new(
        build: impl FnMut(&mut teksilo::prelude::BuildContext) -> Box<dyn teksilo::prelude::Widget>
        + 'static,
    ) -> Self {
        Self {
            build: Box::new(build),
            child: None,
        }
    }
}

#[cfg(feature = "mocks")]
impl std::fmt::Debug for PaneHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PaneHost").finish()
    }
}

#[cfg(feature = "mocks")]
impl teksilo::prelude::Widget for PaneHost {
    fn build(&mut self, ctx: &mut teksilo::prelude::BuildContext) -> Vec<WidgetId> {
        let pane = (self.build)(ctx);
        let id = ctx.add_boxed(pane);
        self.child = Some(id);
        vec![id]
    }

    fn layout_response(
        &self,
        proposal: SizeProposal,
        ctx: &teksilo::prelude::LayoutContext,
    ) -> teksilo::prelude::LayoutResponse {
        self.child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(teksilo::prelude::LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }

    fn children(&self) -> Vec<WidgetId> {
        self.child.into_iter().collect()
    }
}

/// The names a screen reader hears for the rows of every list in `tree`, in tree order:
/// the `ListBoxOption` nodes the accessibility walk emits, each named from its content.
#[cfg(feature = "mocks")]
pub(crate) fn list_row_names(tree: &mut WidgetTree) -> Vec<String> {
    tree.sync_accessibility()
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == teksilo::core::accesskit::Role::ListBoxOption)
        .map(|(_, node)| node.label().unwrap_or_default().to_string())
        .collect()
}

/// A Work with `unique_id` set to `uid` in `ctx`'s store, owning the punctuation row
/// every Work must have its own of. Two calls with one `uid` build two open copies of one
/// project, as a backup opened beside it does.
pub(crate) fn work_with_uid(ctx: &frontend::AppContext, uid: &str) -> u64 {
    use frontend::commands::{smart_punctuation_commands, work_commands};
    use frontend::common::entities::QuoteStyle;
    use frontend::direct_access::{CreateSmartPunctuationDto, CreateWorkDto};
    let now = chrono::Utc::now();
    let smart_punctuation = smart_punctuation_commands::create_orphan_smart_punctuation(
        ctx,
        None,
        &CreateSmartPunctuationDto {
            created_at: now,
            updated_at: now,
            override_app_default: false,
            dashes: false,
            ellipsis: false,
            quotes: false,
            quote_style: QuoteStyle::LocaleDefault,
            pre_punctuation_spacing: false,
            dialogue_marker: false,
            auto_lists: true,
        },
    )
    .expect("smart punctuation")
    .id;
    work_commands::create_orphan_work(
        ctx,
        None,
        &CreateWorkDto {
            unique_id: uid.into(),
            smart_punctuation,
            ..Default::default()
        },
    )
    .expect("work")
    .id
}

/// A stand-in writing column whose text wraps: it takes the width it is offered and is as
/// tall as `area / width`, so a narrower column is a taller one, as prose is.
///
/// For the geometry tests that must tell the height a column was measured at from the
/// height it is placed at: a fixed-height stand-in reports the same number at every
/// width, and so cannot catch a widget that narrows a column and keeps the wide height.
#[derive(Debug)]
pub(crate) struct WrapsLikeProse {
    pub area: f32,
}

impl teksilo::prelude::Widget for WrapsLikeProse {
    fn build(
        &mut self,
        _ctx: &mut teksilo::prelude::BuildContext,
    ) -> Vec<teksilo::prelude::WidgetId> {
        Vec::new()
    }

    fn layout_response(
        &self,
        proposal: teksilo::prelude::SizeProposal,
        _ctx: &teksilo::prelude::LayoutContext,
    ) -> teksilo::prelude::LayoutResponse {
        let width = proposal.resolve(0.0, 0.0).width.max(1.0);
        teksilo::prelude::Size::new(width, self.area / width).into()
    }
}

/// A Work in `language` holding one scene whose prose is `djot`: the Work's id and the
/// scene's. For a test of what is read from the two together, such as a count.
#[cfg(not(feature = "mocks"))]
pub(crate) fn scene_in_a_work(language: &[&str], djot: &str) -> (Rc<AppContext>, u64, u64) {
    use frontend::commands::{binder_commands, binder_item_commands, content_commands};
    use frontend::common::entities::{BinderItemRole, BinderItemSubRole, ContentRole};
    use frontend::direct_access::{
        CreateBinderDto, CreateBinderItemDto, CreateContentDto, CreateWorkDto,
    };

    let ctx = Rc::new(AppContext::new());
    let work = frontend::commands::work_commands::create_orphan_work(
        &ctx,
        None,
        &CreateWorkDto {
            dict_language: language.iter().map(|l| l.to_string()).collect(),
            ..Default::default()
        },
    )
    .unwrap();
    let binder = binder_commands::create_binder(
        &ctx,
        None,
        &CreateBinderDto {
            name: "B".into(),
            activated: true,
            ..Default::default()
        },
        work.id,
        0,
    )
    .unwrap();
    let item = binder_item_commands::create_binder_item(
        &ctx,
        None,
        &CreateBinderItemDto {
            status: None,
            title: "Scene".into(),
            role: BinderItemRole::Item,
            sub_role: BinderItemSubRole::Scene,
            activated: true,
            ..Default::default()
        },
        binder.id,
        -1,
    )
    .unwrap();
    content_commands::create_content(
        &ctx,
        None,
        &CreateContentDto {
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            uid: uuid::Uuid::new_v4(),
            activated: true,
            role: ContentRole::SceneText,
            data: djot.to_string(),
        },
        item.id,
        -1,
    )
    .unwrap();
    (ctx, work.id, item.id)
}

/// Sets the language of a Work, as the project's settings do.
#[cfg(not(feature = "mocks"))]
pub(crate) fn set_work_language(ctx: &AppContext, work_id: u64, language: &[&str]) {
    use frontend::commands::work_commands;
    let work = work_commands::get_work(ctx, &work_id).unwrap().unwrap();
    let mut dto: frontend::direct_access::UpdateWorkDto = work.into();
    dto.dict_language = language.iter().map(|l| l.to_string()).collect();
    work_commands::update_work(ctx, None, &dto).unwrap();
}
