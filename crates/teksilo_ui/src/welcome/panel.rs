// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The Welcome content — Skribisto's start screen, hosted as the Launcher
//! window's root (see [`crate::shell::windows::launcher_window_config`]),
//! not a modal. Two panes: a left **sidebar** (brand block + a bottom-pinned
//! vertical nav) and a right **content** area that switches with the nav
//! selection.
//!
//! **It IS the window, not a card inside one** — no rounded `Panel`, no
//! gutter, no inner title strip; the window's own
//! [`TitleBar`](teksilo::widgets::TitleBar) carries the title. Keep this
//! greedy: anything that pins the root to a fixed size brings the gutters
//! back.
//!
//! The nav is a standalone vertical [`TabBar`] — it gives the accent
//! indicator, keyboard nav and `Role::TabList`/`Tab` accessibility for free.
//! The content pane is a sibling [`Switcher`] keyed off the bar's
//! `selected_tab` signal; `[branding, Spacer, TabBar]` is composed by hand so
//! the nav pins to the bottom (a vertical `TabWidget` keeps its tabs
//! top-aligned otherwise). No "show at startup" control here — that setting
//! lives in Settings ▸ Appearance & Behaviour, or a launcher-local copy would
//! hide the very screen you're looking at.
//!
//! All business logic lives on [`WelcomeViewModel`]; this view is thin. The
//! layout is built with the `teksu!` DSL; the nav [`TabBar`] and the content
//! [`Switcher`] are built as plain builders instead, not because the DSL can't
//! express them, but because each needs extra computed configuration (a derived
//! selection index, `.show_scroll_arrows`, …) before it can join the tree, so
//! they're built first and spliced in via `child:`.

use std::cell::Cell;
use std::rc::Rc;

use teksilo::canvas::EdgeInsets;
use teksilo::core::styles::{PanelVariant, SharedStandardItemStyle, StandardItemStyleConfig};
use teksilo::core::widget_builder::HandlerSet;
use teksilo::data::{ListModel, SelectionMode, SelectionModel};
use teksilo::prelude::*;
use teksilo::res;
use teksilo::widgets::GroupHeader;
// `InteractionState` (the hover/press state the standard-item chrome recipe
// consumes) is not re-exported at the widgets root — reach it by module path.
use teksilo::widgets::button::InteractionState;
use teksilo::widgets::styles::{RecipeButtonStyle, RecipeStandardItemStyle};
use teksilo::widgets::{
    ActivateOn, Button, ButtonVariant, Center, Divider, Expand, HStack, IconLocation, IconWidget,
    ListView, MenuItem, MenuList, MinSize, Padding, Panel, PopoverButton, ScrollArea, SearchField,
    Spacer, StandardListItem, Switcher, TabBar, TabDelegate, TabId, TabIndicatorPosition,
    TabSizing, TextWidget, VStack,
};

use frontend::AppContext;

use crate::models::ExamplesListModel;
use crate::settings::SettingsPanel;
use crate::shared::shortcut_group::{ShortcutGroup, ShortcutGroupExt};
use crate::shell::launcher_menu::{
    ACTION_IMPORT_MANUSKRIPT, ACTION_IMPORT_PLUME, ACTION_IMPORT_SCRIVENER, ACTION_NEW,
    ACTION_NEW_FROM_DOCUMENTS, ACTION_OPEN, ACTION_SETTINGS,
};
use crate::welcome::WelcomeViewModel;

/// The four left-rail sections, in order.
#[derive(Clone, Copy)]
enum NavItem {
    Works,
    Examples,
    Learn,
    About,
}

impl NavItem {
    fn icon(self) -> IconWidget {
        let svg = match self {
            NavItem::Works => res!("assets/icons/binder/book.svg"),
            NavItem::Examples => res!("assets/icons/binder/binder.svg"),
            NavItem::Learn => res!("assets/icons/welcome/learn.svg"),
            NavItem::About => res!("assets/icons/welcome/info.svg"),
        };
        IconWidget::from_svg_icon(svg).icon_size(16.0)
    }
}

pub struct WelcomePanel {
    app_ctx: Rc<AppContext>,
    /// The Welcome view-model — **single-instance live state** (it owns the
    /// search query and the recents projection wired to it), so it is created
    /// once on the first `build` (`ctx.settings()` and the window factory only
    /// exist there) and shared by `.clone()` from then on. Rebuilding it per
    /// build would hand the `SearchField` a fresh query signal every frame —
    /// the field would write into one and the list would filter on another.
    vm: Option<WelcomeViewModel>,
    /// This window's Import a Scrivener project wizard (Tier 3): made on the first build,
    /// where the process's import job can be read from app state, and kept from then on,
    /// since the inspection it runs is wired to this window's tree.
    import_scrivener: Option<crate::import_scrivener::ImportScrivenerViewModel>,
    examples: ExamplesListModel,
    /// Bar selection (source of truth); seeded to the first tab so Works shows.
    selected_tab: Signal<Option<TabId>>,
    /// Stable per-tab ids (index ↔ id), shared by the bar's `id_of` and the
    /// content `Switcher`'s derived index.
    tab_ids: Vec<TabId>,
    /// Keyboard/pointer cursor for the examples list. **Required for any row
    /// highlight to exist at all:** `ListView` hands its row delegate
    /// `selection.map(|s| s.is_selected(i)).unwrap_or(false)` — with no
    /// selection model attached, every row is told it is unselected forever, so
    /// arrow keys move the view's internal `focused_index` (Enter still opens
    /// the right row) while nothing on screen — and nothing in the AccessKit
    /// tree — says where the cursor is. Held on the panel, not built inside
    /// `build`, so the highlight survives a rebuild. (The recents list's cursor
    /// lives on the view-model instead — it has to move with the *filter*, not
    /// just with the pointer.)
    examples_selection: SelectionModel,
    /// The recents `ListView`'s id, republished on each build as this panel's
    /// [`Widget::initial_focus_hint`] so the Launcher window opens with the list
    /// focused (Enter then opens the highlighted project straight away).
    /// `None` when there are no recents — see [`Self::recents_list`].
    recents_list_id: Cell<Option<WidgetId>>,
    root_child: Option<WidgetId>,
}

impl WelcomePanel {
    pub fn new(app_ctx: Rc<AppContext>) -> Self {
        let tab_ids: Vec<TabId> = (0..4).map(|_| TabId::fresh()).collect();
        let selected_tab = Signal::new(Some(tab_ids[0]));
        Self {
            vm: None,
            import_scrivener: None,
            examples: ExamplesListModel::new(app_ctx.clone()),
            app_ctx,
            selected_tab,
            tab_ids,
            // Single: this list is a launch target — you open one example, so a
            // multi-select cursor would be meaningless.
            examples_selection: SelectionModel::new(SelectionMode::Single),
            recents_list_id: Cell::new(None),
            root_child: None,
        }
    }

    /// Works pane: search + Open/New-Work actions, then the recent-works list.
    ///
    /// The three action controls **send named intents** rather than calling the
    /// view-model: each of them is also a row in the Launcher menu's Work menu,
    /// and the pair must run one implementation. `WelcomePanel::build` registers
    /// all of them on this window's tree.
    fn works_pane(&self, vm: &WelcomeViewModel, ctx: &mut BuildContext) -> impl Widget + 'static {
        let open_icon =
            IconWidget::from_svg_icon(res!("assets/icons/binder/folder.svg")).icon_size(16.0);
        let plus_icon =
            IconWidget::from_svg_icon(res!("assets/icons/welcome/plus.svg")).icon_size(16.0);

        teksu!(
            VStack {
                spacing: 0.0
                Padding::symmetric(12.0, 16.0) {
                    HStack {
                        spacing: 10.0
                        Expand::horizontal {
                            SearchField::new(vm.search_query()) {
                                // A placeholder is gone once the writer types and is
                                // never a name.
                                label: tr!(welcome_search())
                                placeholder: tr!(welcome_search())
                            }
                        }
                        Button::new(tr!(welcome_open())) {
                            variant: ButtonVariant::Plain
                            icon: open_icon, IconLocation::Leading
                            on_activate_fn: |ctx| ctx.send_intent(Intent::new(ACTION_OPEN))
                        }
                        // The cold-start doors for a book that is not a
                        // `.skrib` yet — a folder of Markdown files, or a Plume
                        // Creator project. Plain, beside Open rather than beside
                        // New Work: these are ways *in*, not a second kind of
                        // blank project.
                        //
                        // A popover and no longer a single button: there are two
                        // of these now, and a second flat button in this row
                        // would read as a second way to start a blank project.
                        // The rows fire the same two named actions the Launcher
                        // menu's Create from ▸ submenu does — one command each,
                        // two surfaces.
                        create_from_button()
                        Button::new(tr!(welcome_new_work())) {
                            variant: ButtonVariant::Filled
                            icon: plus_icon, IconLocation::Leading
                            on_activate_fn: |ctx| ctx.send_intent(Intent::new(ACTION_NEW))
                        }
                    }
                }
                Padding::symmetric(6.0, 16.0) {
                    GroupHeader::new(tr!(welcome_recent_works())) {
                        style: TextStyleRole::SmallBold
                        color: TextRole::Secondary
                    }
                }
                Expand::vertical {
                    self.recents_list(vm, ctx)
                }
            }
        )
    }

    /// The recent-works region: a virtualized [`ListView`] of hand-rolled rows
    /// (see [`RecentRow`]) — or a muted placeholder when there are none, or when
    /// the search matched none. All three arms sit under a [`Switcher`] keyed off
    /// [`WelcomeViewModel::recents_page`], so the region resolves to one widget
    /// type (only the active page is mounted) — keep the child order in lock-step
    /// with the `RECENTS_PAGE_*` constants.
    ///
    /// **Everything here reads the view-model's *projection*, never the raw MRU.**
    /// With a query active the two disagree, and the index a `ListView` hands
    /// back is an index into what it was given — resolving it against the
    /// unfiltered model is how a click on the one visible search hit opens a
    /// different project.
    fn recents_list(&self, vm: &WelcomeViewModel, ctx: &mut BuildContext) -> impl Widget + 'static {
        // Open with the most recent work under the cursor — the launcher
        // convention: Enter resumes your last project without aiming first, and
        // the arrow keys step from a row you can actually see (`ListView` adopts
        // a preset selection as its keyboard cursor).
        vm.preselect_first();

        let row_vm = vm.clone();
        let list = ListView::from_source(vm.recents_source(), |_i, dto, selected| {
            let icon =
                IconWidget::from_svg_icon(res!("assets/icons/binder/book.svg")).icon_size(20.0);
            let date = WelcomeViewModel::last_opened_day(dto);
            Box::new(RecentRow::new(
                icon,
                dto.title.clone(),
                dto.absolute_path.clone(),
                date,
                selected,
            ))
        })
        // Single-click to open (these rows are launch targets, not multi-select
        // list items); arrow keys still move the highlight without opening.
        .activate_on(ActivateOn::SingleClick)
        .selection(vm.recents_selection())
        .auto_item_height(52.0)
        .on_activate(move |i, ctx| {
            if let Some(path) = row_vm.recent_path(i) {
                row_vm.open_work(path, ctx);
            }
        });

        // Mount the list by id so the panel can hand it back as its
        // `initial_focus_hint` — the window opens with the list already focused,
        // so Enter resumes the highlighted project with no Tab first. Published
        // only when the list is the mounted page: otherwise the Switcher shows a
        // note instead, and focusing an unmounted list would be a dead focus.
        let list_id = ctx.add(list);
        self.recents_list_id
            .set((vm.visible_recents() > 0).then_some(list_id));

        Switcher::new(vm.recents_page())
            .child(empty_note(tr!(welcome_empty_recents()))) // RECENTS_PAGE_EMPTY
            .child(empty_note(tr!(welcome_no_matches()))) // RECENTS_PAGE_NO_MATCH
            .child(list_id) // RECENTS_PAGE_LIST
    }

    /// Learn pane: the doors out of the Launcher for someone who does not yet know
    /// what to do.
    ///
    /// The Launcher builds **no menu bar**, so before a project is open this pane is the
    /// only route to Help that can exist. It replaced a centred "Guides and tips are
    /// coming soon." placeholder; a row here that led nowhere would be the same promise
    /// broken twice.
    fn learn_pane(&self) -> impl Widget + 'static {
        let rows = learn_rows(&crate::identity::links());

        teksu!(
            VStack {
                spacing: 0.0
                Padding::symmetric(12.0, 16.0) {
                    GroupHeader::new(tr!(nav_learn())) {
                        style: TextStyleRole::SmallBold
                        color: TextRole::Secondary
                    }
                }
                Padding::symmetric(0.0, 8.0) {
                    child: rows
                }
                Expand::vertical {
                    Spacer
                }
            }
        )
    }

    /// About pane: what the Help ▸ About modal shows, from the same builder
    /// ([`crate::panels::about::content::about_body`]), so the Launcher, which has
    /// no menu bar of its own, is not left with less. The name, the version and the
    /// update line are the sidebar's, right beside it, so the pane starts at the
    /// tagline.
    fn about_pane(&self) -> impl Widget + 'static {
        teksu!(
            VStack {
                spacing: 0.0
                Padding::symmetric(12.0, 16.0) {
                    GroupHeader::new(crate::panels::about::title()) {
                        style: TextStyleRole::SmallBold
                        color: TextRole::Secondary
                    }
                }
                Expand::vertical {
                    ScrollArea::new() {
                        Padding::new(0.0, 24.0, 16.0, 16.0) {
                            child: crate::panels::about::content::about_body()
                        }
                    }
                }
            }
        )
    }

    /// Examples pane: the bundled example works (one today — Starforgers).
    fn examples_pane(&self, vm: &WelcomeViewModel) -> impl Widget + 'static {
        teksu!(
            VStack {
                spacing: 0.0
                Padding::symmetric(12.0, 16.0) {
                    GroupHeader::new(tr!(nav_examples())) {
                        style: TextStyleRole::SmallBold
                        color: TextRole::Secondary
                    }
                }
                Expand::vertical {
                    self.examples_list(vm)
                }
            }
        )
    }

    /// The examples region — same [`ListView`] + [`StandardListItem`] shape as
    /// [`recents_list`](Self::recents_list). Always non-empty (the bundled set),
    /// so no placeholder branch.
    fn examples_list(&self, vm: &WelcomeViewModel) -> impl Widget + 'static {
        let model = self.examples.list_model();

        // Preselect the first example, exactly as `recents_list` does: a
        // `SelectionModel` only makes a highlight *possible*, something has to
        // place the cursor. Guarded on "nothing selected yet" so a rebuild
        // can't yank the highlight back after the user has arrowed away.
        if !model.is_empty() && self.examples_selection.selected_indices().is_empty() {
            self.examples_selection.select(0);
        }

        let open_model = model.clone();
        let ex_vm = vm.clone();
        ListView::new(model, |_i, ex, selected| {
            let icon =
                IconWidget::from_svg_icon(res!("assets/icons/binder/book.svg")).icon_size(20.0);
            Box::new(
                StandardListItem::new(lit!(ex.title))
                    // An example's title is the book's, and a book's title is as long
                    // as its author made it. See `binder::dock`.
                    .label_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
                    .subtitle_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
                    .subtitle(tr!(welcome_example_byline(author = ex.author)))
                    .leading_slot(icon)
                    .selected(selected),
            )
        })
        .activate_on(ActivateOn::SingleClick)
        .selection(self.examples_selection.clone())
        .auto_item_height(52.0)
        .on_activate(move |i, ctx| {
            if let Some((file_name, bytes)) = open_model.with_item(i, |e| (e.file_name, e.bytes)) {
                ex_vm.open_example(file_name, bytes, ctx);
            }
        })
    }
}

/// A recent-work row: icon, title + middle-ellipsized path, trailing date.
///
/// **The layout is hand-rolled; the chrome is not.** The selection background,
/// hover wash and focus ring come from the same
/// [`StandardItemStyle`](teksilo::core::styles::StandardItemStyle) recipe
/// [`StandardListItem`] uses (`theme.style_slots.standard_item`), so a
/// highlighted recents row matches a highlighted Examples row exactly.
///
/// Not a plain [`StandardListItem`] because its `label_column` is a non-flex
/// child measured at intrinsic width before the row's trailing `Spacer` claims
/// the rest — an `Expand` nested inside `subtitle_leading_slot` can only fill
/// that already-narrow box, never widen it. Owning the row lets the path's
/// `Expand` compete for the row's actual remaining width, so a long path stays
/// on one line, filename still readable.
struct RecentRow {
    /// `Option` only so `build` can move it into the tree (built once).
    icon: Option<IconWidget>,
    title: String,
    path: String,
    date: String,
    selected: Signal<bool>,
    /// Hover/press state feeding the recipe's non-selected chrome. Rows are
    /// rebuilt on selection change, so a per-build `Signal` is enough.
    interaction: Signal<InteractionState>,
    root_child: Option<WidgetId>,
}

impl RecentRow {
    fn new(icon: IconWidget, title: String, path: String, date: String, selected: bool) -> Self {
        Self {
            icon: Some(icon),
            title,
            path,
            date,
            selected: Signal::new(selected),
            interaction: Signal::new(InteractionState::Idle),
            root_child: None,
        }
    }
}

impl std::fmt::Debug for RecentRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RecentRow")
            .field("title", &self.title)
            .finish()
    }
}

impl Widget for RecentRow {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let body = VStack::new()
            .spacing(2.0)
            .child(
                TextWidget::new(lit!(self.title.clone()))
                    .style(TextStyleRole::Body)
                    .color(TextRole::Primary)
                    .single_line(),
            )
            .child(
                TextWidget::new(lit!(self.path.clone()))
                    .style(TextStyleRole::Small)
                    .color(TextRole::Secondary)
                    .overflow(TextOverflow::Ellipsis(EllipsisMode::Middle)),
            );
        let row = HStack::new()
            .spacing(10.0)
            .child(self.icon.take().expect("RecentRow builds once"))
            .child(Expand::horizontal().child(body))
            .child(
                TextWidget::new(lit!(self.date.clone()))
                    .style(TextStyleRole::Small)
                    .color(TextRole::Secondary),
            )
            .access_label_literal(self.title.clone())
            .access_description_literal(self.path.clone());
        let content = ctx.add(row);

        // The stock chrome, driven by this row's own state signals — the theme's
        // slot when one is installed, else the default recipe (mirrors
        // `StandardListItem::build_with_background`).
        let style: SharedStandardItemStyle = ctx
            .theme()
            .style_slots
            .standard_item
            .clone()
            .unwrap_or_else(|| Rc::new(RecipeStandardItemStyle::default()));
        let cfg = StandardItemStyleConfig {
            content,
            is_selected: self.selected.clone(),
            is_hovered: self
                .interaction
                .map(|s| matches!(s, InteractionState::Hovered)),
            is_pressed: self
                .interaction
                .map(|s| matches!(s, InteractionState::Pressed)),
            // Resolves this row's focus scope — the enclosing `ListView` — so a
            // selected row pales to `SelectedInactive` when focus leaves it.
            is_focused: ctx.view_focus_active(),
            is_focus_visible: ctx.focus_visible(),
            is_disabled: Signal::new(false),
            is_window_active: ctx.window_active_signal(),
        };
        let root = style.make_body(&cfg, ctx);

        let interaction = self.interaction.clone();
        ctx.apply_self_handlers(HandlerSet::new().on_hover(
            move |entered: bool, _ctx: &mut EventContext| {
                interaction.set(if entered {
                    InteractionState::Hovered
                } else {
                    InteractionState::Idle
                });
            },
        ));

        self.root_child = Some(root);
        vec![root]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root_child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }
}

/// Width of the sidebar column, in dp.
const SIDEBAR_W: f32 = 264.0;

/// Gap between the nav and the social row beneath it, in dp.
const SOCIAL_GAP: f32 = 10.0;

/// Sidebar insets, in dp — `Padding::new`'s order: top, trailing, bottom,
/// leading. The top one replaces the height the old inner title strip used to
/// give the brand block; the side ones keep the brand — and the full-width nav
/// pills — off the window edge and the divider; the bottom one keeps the social
/// row off the window's bottom edge.
const SIDEBAR_INSETS: (f32, f32, f32, f32) = (14.0, 16.0, 14.0, 16.0);

/// Size of the two link marks, in dp.
const SOCIAL_ICON: f32 = 18.0;

/// The chrome of a flat icon button: IntUI's **Ghost** recipe (transparent fill
/// and border until hover, where it takes the standard `SurfaceRole::Hover`
/// wash) with one thing changed — its footprint.
///
/// Every stock recipe, Ghost included, carries `min_size: 72 × 24`: the width a
/// *text* button needs so that "OK" and "Cancel" line up in a dialog. On an
/// icon-only button that is nothing but dead area — invisible at rest, but the
/// hover wash paints it, so an 18 dp mark would light up a 72 dp pill on
/// mouseover, and two of them side by side would read as a button bar rather
/// than a pair of glyphs. Squaring the box to the icon + its padding makes the
/// hover state the icon's own outline, which is what "flat icon button" means
/// everywhere else.
///
/// The recipe is edited rather than written from scratch so this stays a Ghost
/// button — the fill/border/focus-ring states, and any theme that reshapes them,
/// still apply.
fn flat_icon_button_style() -> RecipeButtonStyle {
    let mut style = RecipeButtonStyle::intui();
    let ghost = style
        .recipes
        .get_mut(&ButtonVariant::Ghost)
        .expect("IntUI defines a Ghost recipe");
    // `EdgeInsets::symmetric` takes (horizontal, vertical).
    ghost.padding = EdgeInsets::symmetric(6.0, 4.0);
    ghost.min_size = Size::new(SOCIAL_ICON + 12.0, SOCIAL_ICON + 8.0);
    style
}

/// One flat icon link — an icon-only ghost [`Button`] that
/// [`WelcomeViewModel::open_link`] opens in the browser, re-declared to
/// assistive tech as a **link** rather than a button.
///
/// `.access_role(Role::Link)` overrides the `Role::Button`
/// [`Button::accessibility`] hardcodes — applied after the widget's own
/// `accessibility()`, so no bespoke widget is needed. Built as a plain builder
/// (not `teksu!`) because the override wraps the button in a
/// `WidgetWithHandlers`, which must be the last call in the chain.
///
/// `label` serves triple duty: dropped from the drawn content
/// ([`IconLocation::IconOnly`]), but still the AT name and the tooltip — one
/// string, so they can't drift.
///
/// The chrome is [`flat_icon_button_style`]; the mark stays
/// [`IconMode::Tintable`](teksilo::widgets::primitives::icon_widget::IconMode::Tintable)
/// (see [`social_links`]).
fn link_button(
    icon: IconWidget,
    label: LocalizedString,
    on_activate: impl Fn(&mut EventContext) + 'static,
) -> impl Widget + 'static {
    Button::new(label.clone())
        .variant(ButtonVariant::Ghost)
        .style(flat_icon_button_style())
        .icon(icon, IconLocation::IconOnly)
        .tooltip(label)
        .on_activate_fn(on_activate)
        // Last: this wraps the Button, so every Button-specific call is above it.
        .access_role(teksilo::core::accesskit::Role::Link)
}

/// The project's two public links, tucked under the sidebar nav: the GitHub
/// repository and the Discord server, each a flat icon [`link_button`].
///
/// **Both marks stay
/// [`IconMode::Tintable`](teksilo::widgets::primitives::icon_widget::IconMode::Tintable)**,
/// so they follow the theme into
/// dark mode and pick up the sidebar's hover/press tint. The shipped artwork
/// can't do that by itself — the Octicons mark is a near-black silhouette
/// (invisible on a dark sidebar) and the Discord logo is brand blurple; the
/// shape alone already says "Discord", so tinting costs no information.
/// The Works pane's **Create from…** control: a popover offering the two ways
/// into a project that does not start from a `.skrib`.
///
/// Each row sends a *named intent* rather than calling the view-model, so this
/// button and the Launcher menu's Create from ▸ submenu run the one
/// implementation `WelcomePanel::build` registered on this window's tree —
/// [`ACTION_NEW_FROM_DOCUMENTS`] and [`ACTION_IMPORT_PLUME`], the same constants
/// that menu's rows name.
///
/// `bare()`: the popover's content is a `MenuList`, which brings its own themed
/// surface; the popover's default one would draw a second frame around it.
fn create_from_button() -> impl Widget + 'static {
    // The same labels the menu's Create from ▸ submenu carries, which are in
    // turn the project window's own Work ▸ Import from rows — three surfaces
    // naming one set of importers.
    let menu = MenuList::new()
        .item(
            MenuItem::new(tr!(menu_import_document()))
                .on_activate_fn(|ctx| ctx.send_intent(Intent::new(ACTION_NEW_FROM_DOCUMENTS))),
        )
        .item(
            MenuItem::new(tr!(menu_import_plume()))
                .on_activate_fn(|ctx| ctx.send_intent(Intent::new(ACTION_IMPORT_PLUME))),
        )
        .item(
            MenuItem::new(tr!(menu_import_manuskript()))
                .on_activate_fn(|ctx| ctx.send_intent(Intent::new(ACTION_IMPORT_MANUSKRIPT))),
        )
        .item(
            MenuItem::new(tr!(menu_import_scrivener()))
                .on_activate_fn(|ctx| ctx.send_intent(Intent::new(ACTION_IMPORT_SCRIVENER))),
        );
    PopoverButton::new(Button::new(tr!(welcome_create_from())).variant(ButtonVariant::Plain))
        .bare()
        .content(menu)
}

fn social_links(vm: &WelcomeViewModel) -> impl Widget + 'static {
    let vm = vm.clone();
    social_row(crate::identity::links(), move |url, ctx| {
        vm.open_link(url, ctx)
    })
}

/// The Learn pane's rows: the two inward doors, then one row per outward address
/// the running edition declares ([`crate::identity::links`]), as the Help menu
/// builds its own. An edition that declares none gets no row leading to the
/// community project.
///
/// Each row is a button rather than a `ListView` selection: these are unrelated
/// actions, not a list of like things to pick between, and a selection highlight
/// would suggest the pane remembers which one you chose.
fn learn_rows(links: &crate::identity::ProjectLinks) -> VStack {
    let mut rows = VStack::new()
        .spacing(2.0)
        .child(
            Button::new(tr!(learn_help_topics()))
                .variant(ButtonVariant::Ghost)
                .on_activate_fn(|ctx| crate::help::window::open_or_focus_help(ctx, None)),
        )
        .child(
            Button::new(tr!(learn_shortcuts()))
                .variant(ButtonVariant::Ghost)
                // Settings ▸ Keymap, as from a project window's Help menu.
                .on_activate_fn(|ctx| {
                    crate::settings::present(ctx, || {
                        SettingsPanel::without_project_at(crate::settings::Pane::Keymap)
                    })
                }),
        );
    if let Some(url) = links.website.clone() {
        rows = rows.child(
            Button::new(tr!(learn_website()))
                .variant(ButtonVariant::Ghost)
                .on_activate_fn(move |ctx| {
                    crate::shared::external_link::open_external_link(&url, ctx)
                }),
        );
    }
    if links.translation_form.is_some() {
        rows = rows.child(
            Button::new(tr!(learn_report_translation()))
                .variant(ButtonVariant::Ghost)
                .on_activate_fn(|ctx| {
                    crate::translation_report::window::open_or_focus_translation_report(ctx, None)
                }),
        );
    }
    if let Some(url) = links.discord.clone() {
        rows = rows.child(
            Button::new(tr!(welcome_discord()))
                .variant(ButtonVariant::Ghost)
                .on_activate_fn(move |ctx| {
                    crate::shared::external_link::open_external_link(&url, ctx)
                }),
        );
    }
    rows
}

/// The sidebar's logo row: one flat [`link_button`] per service the running
/// edition declares. An edition with no Discord server must not show the
/// community's.
fn social_row(
    links: crate::identity::ProjectLinks,
    open: impl Fn(&str, &mut EventContext) + Clone + 'static,
) -> impl Widget + 'static {
    // The Discord logo's viewBox is 71×55, not square — `SvgIcon` fits it into
    // the icon box preserving aspect and centring, so it lands ~18×14 next to
    // the square GitHub mark. That is the logo's own proportion, not a squash.
    let mut row = HStack::new().spacing(4.0);
    if let Some(url) = links.github {
        let icon =
            IconWidget::from_svg_icon(res!("../../resources/icons/Octicons-mark-github.svg"))
                .icon_size(SOCIAL_ICON);
        let open = open.clone();
        row = row.child(link_button(icon, tr!(welcome_github()), move |ctx| {
            open(&url, ctx)
        }));
    }
    if let Some(url) = links.discord {
        let icon = IconWidget::from_svg_icon(res!("../../resources/icons/Discord-Logo-Color.svg"))
            .icon_size(SOCIAL_ICON);
        row = row.child(link_button(icon, tr!(welcome_discord()), move |ctx| {
            open(&url, ctx)
        }));
    }
    teksu!(Center { child: row })
}

/// The sidebar column: the brand block at the top, then — pushed to the bottom
/// by the `Spacer` between them — the nav with the social row under it. Split
/// out of [`WelcomePanel::build`] so the geometry can be laid out headlessly
/// (see this module's tests); nothing here decides what the three blocks
/// *contain*.
///
/// Nothing in this column may be given an unbounded height, or the `Spacer`
/// collapses and the nav floats up under the brand block. The nav itself takes
/// no height pin: a vertical `TabBar` reports its own content height, and
/// pinning it would hide the sidebar's width and defeat `TabSizing::Fill`.
fn welcome_sidebar(
    branding: impl Widget + 'static,
    nav: impl Widget + 'static,
    links: impl Widget + 'static,
) -> impl Widget + 'static {
    let (top, trailing, bottom, leading) = SIDEBAR_INSETS;
    teksu!(
        Padding::new(top, trailing, bottom, leading) {
            VStack {
                spacing: 0.0
                child: branding
                Spacer
                child: nav
                Padding::new(SOCIAL_GAP, 0.0, 0.0, 0.0) {
                    child: links
                }
            }
        }
    )
}

/// The Welcome body: fixed-width **sidebar** · vertical rule · flexible
/// **content pane**, all three filling whatever the window offers. Split out
/// of [`WelcomePanel::build`] so the geometry can be laid out headlessly (see
/// this module's tests).
///
/// **`MinSize::width`, not `FixedSize::width`, for the sidebar.** `FixedSize`
/// proposes `None` on the axis it doesn't bind, so a width-only one would give
/// the sidebar unbounded height and collapse its `Spacer`. `MinSize` clamps
/// only the axis it constrains, so the sidebar is measured at 264 × the body
/// height; its brand text wraps rather than overflowing that width.
///
/// Each column claims the body height without a pin: `HStack` offers its
/// height to every child, and `Expand::vertical` takes it while reporting zero
/// horizontal flex, so it doesn't steal width from the content pane's own
/// `Expand::horizontal`.
fn welcome_body(
    sidebar: impl Widget + 'static,
    content: impl Widget + 'static,
) -> impl Widget + 'static {
    teksu!(
        HStack {
            spacing: 0.0
            MinSize::width(SIDEBAR_W) {
                child: sidebar
            }
            // Vertical rule between the sidebar and the content pane.
            Expand::vertical {
                Divider::vertical()
            }
            Expand::horizontal {
                child: content
            }
        }
    )
}

/// Muted top-aligned note shown in place of a list when it has no rows.
fn empty_note(text: impl Into<LocalizedString>) -> impl Widget + 'static {
    teksu!(
        Padding::symmetric(8.0, 10.0) {
            TextWidget::new(text) {
                style: TextStyleRole::Body
                color: TextRole::Secondary
            }
        }
    )
}

impl std::fmt::Debug for WelcomePanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WelcomePanel").finish()
    }
}

impl Widget for WelcomePanel {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        // See `App::build`: the first window of the run makes the offer.
        crate::shared::screen_reader_offer::offer_once(ctx);
        // All logic on the view-model — created **once** (it owns the live search
        // query and the recents projection reading it; a per-build instance would
        // give the `SearchField` a new query signal every frame, so typing would
        // filter a list nobody is looking at) and shared by clone from then on.
        // The project-window factory is process-wide `app_state` (registered once
        // in `main`), shared by clone rather than reconstructed.
        let factory = ctx
            .app_state::<crate::shell::windows::ProjectWindowFactory>()
            .cloned()
            .expect("ProjectWindowFactory registered in main");
        let app_ctx = self.app_ctx.clone();
        // Taken before the factory is moved into the view-model below: the quit
        // sequencer is app-global and this window is one of its two callers.
        let quit = factory.quit();
        let vm = self
            .vm
            .get_or_insert_with(|| WelcomeViewModel::new(ctx.settings(), app_ctx, factory))
            .clone();

        // Ctrl+Q / the Launcher menu's Quit. Registered here rather than reused
        // from `App` because each `WidgetTree` (one per OS window) has its own
        // independent `global_actions`/`shortcut_registry`, so `App::build`'s
        // registration is unreachable from a window that never builds an `App`.
        //
        // It runs the shared `QuitSequencer` — NOT a bare `close_window()`, which
        // is what this used to do on the reasoning that a window with no project
        // has nothing to veto. True of the window, wrong about the app: under
        // single-instance the Launcher sits beside however many project windows
        // are open (a second launch asks the primary to `ShowLauncher`, and
        // Work ▸ Welcome leaves one behind), and any of them can hold unsaved
        // prose. Quit closed the Launcher and left the app running — a command
        // that did not do what its label said. The sequencer walks every open
        // Work through the app's one shared unsaved-changes branch, takes each
        // on-close backup, then closes every window; with nothing open it drains
        // immediately and behaves exactly as before.
        ctx.register_shortcut_global(
            Shortcut::new("app.quit")
                .group(ShortcutGroup::Work)
                .name(tr!(shortcut_name_app_quit()))
                .primary(KeyStroke::ctrl(Key::Q))
                .build(),
        );
        ctx.register_action_global(Action::new("app.quit").on_invoke(move |_i, c| quit.begin(c)));

        // New Work and Open Work. Both are already buttons on the Works pane, and
        // both now have a menu row and a chord as well — a menu is where a
        // keyboard user and a screen reader go looking for a command, and Ctrl+N
        // / Ctrl+O are the two chords a writer arriving from the project window
        // has already learnt. One named action each, so the button and the row
        // cannot drift into two flows.
        //
        // The same action *names* the project window registers, over different
        // bodies: there the two go through `ProjectSwitchViewModel` first,
        // because creating or opening a project *replaces* the one on screen and
        // may have unsaved prose to account for. This window holds no project,
        // so there is nothing to guard — it opens a project window and closes
        // itself, which is what every launch door here does.
        ctx.register_shortcut_global(
            Shortcut::new(ACTION_NEW)
                .group(ShortcutGroup::Work)
                .name(tr!(shortcut_name_work_new()))
                .primary(KeyStroke::ctrl(Key::N))
                .build(),
        );
        {
            let new_vm = vm.clone();
            ctx.register_action_global(
                Action::new(ACTION_NEW).on_invoke(move |_i, c| new_vm.new_work(c)),
            );
        }
        ctx.register_shortcut_global(
            Shortcut::new(ACTION_OPEN)
                .group(ShortcutGroup::Work)
                .name(tr!(shortcut_name_work_open()))
                .primary(KeyStroke::ctrl(Key::O))
                .build(),
        );
        {
            let open_vm = vm.clone();
            ctx.register_action_global(
                Action::new(ACTION_OPEN).on_invoke(move |_i, c| open_vm.pick_open(c)),
            );
        }

        // Settings (Ctrl+, / the Launcher menu's Settings row / macOS's ⌘,).
        //
        // Registered here for the same reason `app.quit` is: each `WidgetTree`
        // (one per OS window) owns its `global_actions`/`shortcut_registry`, and
        // this window never builds an `App`, so `app/commands/file.rs`'s
        // registration is unreachable from it.
        //
        // It has to reach here. On Linux and Windows the app *starts* at this
        // window, so until this landed the theme, the interface text scale, the
        // dictionaries, the keybindings and the backup defaults could not be
        // changed at all without first creating or opening a project — the
        // first-run state being exactly where a reader is most likely to want
        // them. `SettingsPanel::without_project` is the same window the project
        // one opens, minus the Work section its tree cannot fill in.
        //
        // `register_action_global`, never `register_action`: an intent walks
        // source-widget → root and the title-bar menu renders in an overlay that
        // is a sibling of this window's root, so a plain registration here would
        // never be reached by the menu row that fires it.
        ctx.register_shortcut_global(
            Shortcut::new(ACTION_SETTINGS)
                .group(ShortcutGroup::Work)
                .name(tr!(shortcut_name_app_settings()))
                .primary(KeyStroke::ctrl(Key::Character(',')))
                .build(),
        );
        ctx.register_action_global(Action::new(ACTION_SETTINGS).on_invoke(|_i, c| {
            // One door for every entry point — presentation, title and close
            // behaviour are stated once, in `settings::present`.
            crate::settings::present(c, SettingsPanel::without_project);
        }));

        // The two "start a project from something that is not a `.skrib`"
        // commands. Named actions and not two closures, because two surfaces
        // fire each of them — the title bar's Create from ▸ submenu
        // (`shell::launcher_menu`) and the Works pane's own "Create from…"
        // button ([`create_from_button`]) — and one command must have one
        // implementation.
        {
            let documents_vm = vm.clone();
            ctx.register_action_global(
                Action::new(ACTION_NEW_FROM_DOCUMENTS)
                    .on_invoke(move |_i, c| documents_vm.new_work_from_documents(c)),
            );
        }
        // Same action name the project window registers for Work ▸ Import from ▸
        // Plume Creator, over the same shared body: an import writes a brand-new
        // `.skrib` and touches no store entity, so it needs no open project and
        // means exactly the same thing here.
        ctx.register_action_global(
            Action::new(ACTION_IMPORT_PLUME)
                .on_invoke(|_i, c| crate::import_plume::panel::present_import_plume(c)),
        );
        ctx.register_action_global(
            Action::new(ACTION_IMPORT_MANUSKRIPT)
                .on_invoke(|_i, c| crate::import_manuskript::panel::present_import_manuskript(c)),
        );
        // The Scrivener wizard, over this window's own view-model: its inspection is
        // wired to this window's tree, and an import needs no open project.
        if self.import_scrivener.is_none()
            && let Some(job) = ctx
                .app_state::<crate::shared::project_import::ProjectImportJob>()
                .cloned()
        {
            self.import_scrivener = Some(crate::import_scrivener::ImportScrivenerViewModel::new(
                self.app_ctx.clone(),
                job,
            ));
        }
        ctx.register_shortcut_global(
            Shortcut::new(ACTION_IMPORT_SCRIVENER)
                .name(tr!(shortcut_name_work_import_scrivener()))
                .build(),
        );
        // The Scrivener import report, reopened by name (the command palette) or for one
        // import (its result notice's **See report**, live or archived). The
        // Launcher shows no project, so a report's items are not linked here.
        ctx.register_shortcut_global(
            Shortcut::new(crate::import_scrivener::REPORT_ACTION)
                .name(tr!(shortcut_name_work_import_scrivener_report()))
                .build(),
        );
        if let Some(import) = self.import_scrivener.clone() {
            import.wire(ctx);
            {
                let reporting = import.clone();
                ctx.register_action_global(
                    Action::new(crate::import_scrivener::REPORT_ACTION)
                        .on_invoke(move |_i, c| reporting.show_window_report(c, None, None)),
                );
                let reporting = import.clone();
                ctx.register_action_global(
                    Action::new("work.import_scrivener_report_of").on_invoke(move |i, c| {
                        if let Some(crate::intents::AppIntent::ImportScrivenerReportOf {
                            output_path,
                        }) = crate::intents::AppIntent::from_intent(i)
                        {
                            reporting.show_report_of(c, output_path, None, None);
                        }
                    }),
                );
            }
            let reviewing = import.clone();
            ctx.register_action_global(Action::new(ACTION_IMPORT_SCRIVENER).on_invoke(
                move |_i, c| {
                    crate::import_scrivener::panel::present_import_scrivener(
                        c,
                        import.clone(),
                        None,
                    )
                },
            ));
            ctx.register_action_global(Action::new("work.import_scrivener_path").on_invoke(
                move |i, c| {
                    if let Some(crate::intents::AppIntent::ImportScrivenerPath { path }) =
                        crate::intents::AppIntent::from_intent(i)
                    {
                        crate::import_scrivener::panel::present_import_scrivener(
                            c,
                            reviewing.clone(),
                            Some(path.clone()),
                        );
                    }
                },
            ));
        }

        // The import's toast is `broadcast()`, so its **Open now** button reaches
        // this window too — and fires `work.open_path`, which nothing in the
        // Launcher's tree answered. Dead exactly where the import was most likely
        // started. No unsaved-changes guard to consult (this window holds no
        // project): open a project window on the path, then close the Launcher —
        // in that order, per `main.rs`'s ordering rule, and the same thing every
        // other launch door here does.
        ctx.register_action_global(Action::new("work.open_path").on_invoke(|i, c| {
            if let Some(crate::intents::AppIntent::OpenWorkPath { path }) =
                crate::intents::AppIntent::from_intent(i)
            {
                crate::shell::windows::open_or_focus_project(c, path);
                c.close_window();
            }
        }));
        // The Scrivener import's **Open now** asks for a window of its own, which from the
        // Launcher is the same thing as any other launch door.
        ctx.register_action_global(Action::new("work.open_path_new_window").on_invoke(|i, c| {
            if let Some(crate::intents::AppIntent::OpenWorkPathInNewWindow { path }) =
                crate::intents::AppIntent::from_intent(i)
            {
                crate::shell::windows::open_or_focus_project(c, path);
                c.close_window();
            }
        }));

        // Drive a project import's progress/result toast from this window as
        // well: long-operation subscriptions are per widget tree, and the project
        // window's (`app::wiring::long_ops`) does not exist when the Launcher is
        // the only window on screen.
        if let Some(job) = ctx
            .app_state::<crate::shared::project_import::ProjectImportJob>()
            .cloned()
        {
            job.wire_long_operation(ctx);
        }

        // Help, on the Launcher's own registry for the same reason `app.quit` is: each
        // `WidgetTree` (one per OS window) has its own `global_actions`/
        // `shortcut_registry`, and this window never builds an `App`, so
        // `app/commands/help.rs` is unreachable from here.
        //
        // It has to reach here. The Launcher builds no menu bar, so before a project is
        // open F1 and the Learn pane are the *only* two routes to Help that can exist,
        // and the reader most likely to want one is the one who has not opened a
        // project yet.
        ctx.register_shortcut_global(
            Shortcut::new("help.topics")
                .group(ShortcutGroup::Help)
                .name(tr!(shortcut_name_help_topics()))
                .primary(KeyStroke::new(Key::F1, Modifiers::NONE))
                .build(),
        );
        ctx.register_action_global(
            Action::new("help.topics")
                .on_invoke(|_i, c| crate::help::window::open_or_focus_help(c, None)),
        );

        // The lists are reactive `ListView`s bound to Layer-A `ListModel`s, so
        // they refresh themselves on `LoadWork` — no widget rebuild needed here.
        // `wire` just subscribes each model to the backend (examples: a no-op).
        vm.wire(ctx);
        self.examples.wire(ctx);

        // Brand block (top of the sidebar).
        let mut title_style = ctx.theme().typography.body_bold.clone();
        title_style.size = 22.0;
        // Tagline in EB Garamond italic, so the brand block reads as *written*
        // rather than chromed. The italic run comes from the `*…*` markup in
        // the ftl value (needs `markup: true` below); `small` (12px) is too
        // small for Garamond's short x-height, hence 15.
        let mut tagline_style = ctx.theme().typography.small.clone();
        tagline_style.family = "EB Garamond".to_string();
        tagline_style.size = 15.0;
        let logo = crate::identity::brand_mark().widget(60.0);
        // The Launcher is not an `App`, so nothing `App::build` registers runs
        // here. It has to start its own check, and `start_if_due` is idempotent
        // across the whole process, so a session that opens the Launcher and then
        // a project window still makes one request.
        let updates = crate::updates::view_model();
        updates.start_if_due(ctx, vm.check_for_updates().get());
        let update_line = crate::updates::UpdateLine::new(updates);
        let branding = teksu!(
            Padding::symmetric(8.0, 4.0) {
                VStack {
                    spacing: 6.0
                    child: logo
                    TextWidget::new(lit!(crate::identity::display_name())) {
                        style: title_style
                        color: TextRole::Primary
                    }
                    TextWidget::new(tr!(welcome_version(version = crate::version::app_version()))) {
                        style: TextStyleRole::Small
                        color: TextRole::Secondary
                    }
                    // Directly under the version, and only when there is a newer
                    // one: the Launcher is the one screen a writer passes through
                    // while *not* mid-sentence, which is the only moment at which
                    // being told to go and install something is welcome. It builds
                    // nothing at all when this copy is current, so the tagline
                    // closes straight up under the version as before.
                    child: update_line
                    TextWidget::new(tr!(welcome_tagline())) {
                        style: tagline_style
                        color: TextRole::Secondary
                        markup: true
                    }
                }
            }
        );

        // Vertical nav TabBar (bottom of the sidebar).
        let nav_model = ListModel::from_vec(vec![
            NavItem::Works,
            NavItem::Examples,
            NavItem::Learn,
            NavItem::About,
        ]);
        let delegate = TabDelegate::new(|_, item: &NavItem| match item {
            NavItem::Works => tr!(nav_works()),
            NavItem::Examples => tr!(nav_examples()),
            NavItem::Learn => tr!(nav_learn()),
            NavItem::About => tr!(nav_about()),
        })
        .icon(|_, item: &NavItem| Some(item.icon()));

        let ids_for_idof = self.tab_ids.clone();
        let bar = TabBar::vertical(
            nav_model,
            delegate,
            self.selected_tab.clone(),
            move |i, _item| ids_for_idof[i],
        )
        .selected_text_role(TextRole::Accent)
        .idle_text_role(TextRole::Secondary)
        .selected_tab_background(SurfaceRole::AccentSubtle)
        .active_indicator(TabIndicatorPosition::OuterEdge)
        .tab_bar_height(34.0) // compact pills (~design's 30 dp), not the 50 dp default
        // Nav-rail sizing: the pills span the sidebar instead of shrinking to
        // their label ("Learn" would otherwise be a stub next to "Examples").
        // The default `Shared` fits the widest label; `Fill` takes the width
        // the sidebar column offers — which is why the bar must not be wrapped
        // in a height-only `FixedSize` (that proposes `width: None` and there
        // would be nothing to fill).
        .tab_sizing(TabSizing::Fill)
        .show_scroll_arrows(false)
        .show_overflow_dropdown(false)
        .access_label(tr!(welcome_sections_a11y()));

        // Right pane: a Switcher keyed off the bar's selection. `TabBar` and
        // `Switcher` both parse fine in `teksu!`; they stay plain builders here
        // because each needs its own computed configuration first (the derived
        // `switch_index`, the bar's trailing chrome), then join the tree below
        // via `child:`.
        let ids_for_idx = self.tab_ids.clone();
        let switch_index = self.selected_tab.map(move |opt: &Option<TabId>| {
            (*opt)
                .and_then(|tid| ids_for_idx.iter().position(|t| *t == tid))
                .unwrap_or(0)
        });
        let content = Switcher::new(switch_index)
            .child(self.works_pane(&vm, ctx))
            .child(self.examples_pane(&vm))
            .child(self.learn_pane())
            .child(self.about_pane());

        // Sidebar: brand block, a Spacer, the bottom-pinned nav + links.
        let sidebar = welcome_sidebar(branding, bar, social_links(&vm));

        // Two-tone: the content pane sits on a darker (Sunken) base, against the
        // sidebar's window surface (`surface_main` — the same fill the title bar
        // above it paints, which is what makes the sidebar read as part of the
        // window chrome rather than as a card on top of it). A `Panel` stretches
        // its child (unlike `ZStack`, which centres and collapses the greedy
        // content).
        let content_pane = teksu!(
            Panel {
                variant: PanelVariant::Sunken
                corner_radius: 0.0
                padding: 0.0
                child: content
            }
        );

        let root = ctx.add(welcome_body(sidebar, content_pane));
        self.root_child = Some(root);
        vec![root]
    }

    /// Open the Launcher with keyboard focus already on the recent-works list,
    /// so **Enter opens the highlighted project immediately** — no Tab hunt
    /// first. The window machinery consults this after the root is built (it
    /// walks descendants, so the hint is found under the title bar / resize
    /// frame chrome) and focuses what we point at. Paired with the preselected
    /// top row in [`Self::recents_list`]: highlight *and* focus, or Enter would
    /// still go nowhere.
    ///
    /// `None` when there are no recents — the list isn't the mounted page then,
    /// and the window falls back to opening with nothing focused, as before.
    fn initial_focus_hint(&self) -> Option<WidgetId> {
        self.recents_list_id.get()
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        // Delegate to the body: it is greedy, and the Launcher wants it that way
        // — this panel *is* the window's content, so it takes the whole
        // proposal. (Filling like this is the trap `SettingsPanel` documents,
        // where a modal must NOT fill its host; here it is the requirement.)
        self.root_child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use teksilo::core::widget_tree::WidgetTree;
    use teksilo::widgets::FixedSize;

    /// A stand-in block of a known size — the sidebar test cares where the three
    /// blocks land, not what they draw.
    fn block(w: f32, h: f32) -> FixedSize {
        FixedSize::new().width(w).height(h).child(Spacer::new())
    }

    /// The two link marks must announce to assistive tech as *links*, not
    /// buttons — the override [`link_button`] declares must actually reach the
    /// AT tree, and leave nothing behind on a sibling node.
    #[test]
    fn link_button_announces_as_a_link() {
        use teksilo::core::accessibility::widget_id_to_node_id;
        use teksilo::core::accesskit::Role;

        let icon =
            IconWidget::from_svg_icon(res!("../../resources/icons/Octicons-mark-github.svg"))
                .icon_size(SOCIAL_ICON);

        let mut tree = WidgetTree::new().with_theme(teksilo::presets::intui::light());
        let id = tree.add_boxed(Box::new(link_button(icon, lit!("GitHub"), |_| {})));
        tree.layout(SizeProposal::exact(120.0, 40.0));
        let _ = tree.render();
        let update = tree.sync_accessibility();

        let (_, node) = update
            .nodes
            .iter()
            .find(|(nid, _)| *nid == widget_id_to_node_id(id))
            .expect("the link button emits an AT node");
        assert_eq!(
            node.role(),
            Role::Link,
            "it opens a URL — a link, not a button"
        );
        assert_eq!(node.label(), Some("GitHub"), "…named by its label");
        assert!(
            !update.nodes.iter().any(|(_, n)| n.role() == Role::Button),
            "the Button role is overridden in place, not left on a sibling node"
        );
    }

    /// Builds `widget` alone and returns how many children its first container
    /// holds after layout.
    fn child_count(widget: impl Widget + 'static, path: &[usize]) -> usize {
        let mut tree = WidgetTree::new();
        let mut id = tree.add_boxed(Box::new(widget));
        tree.layout(SizeProposal::exact(300.0, 300.0));
        for &i in path {
            id = tree.children(id)[i];
        }
        tree.children(id).len()
    }

    /// The Launcher's outward rows follow the running edition, as the Help menu's
    /// do: Help topics and Shortcuts always; Website, Report a translation error and
    /// Discord only where the edition declares them.
    #[test]
    fn the_learn_rows_follow_the_editions_links() {
        use crate::identity::ProjectLinks;
        assert_eq!(child_count(learn_rows(&ProjectLinks::community()), &[]), 5);
        assert_eq!(child_count(learn_rows(&ProjectLinks::default()), &[]), 2);
    }

    /// The sidebar logos likewise: none for an edition that declares neither
    /// service, so it never shows the community's Discord server.
    #[test]
    fn the_sidebar_logos_follow_the_editions_links() {
        use crate::identity::ProjectLinks;
        let open = |_: &str, _: &mut EventContext| {};
        // Center ▸ HStack ▸ [logos]
        assert_eq!(
            child_count(social_row(ProjectLinks::community(), open), &[0]),
            2
        );
        assert_eq!(
            child_count(social_row(ProjectLinks::default(), open), &[0]),
            0
        );
        let github_only = ProjectLinks {
            github: Some("https://example.org/repo".to_string()),
            ..ProjectLinks::default()
        };
        assert_eq!(child_count(social_row(github_only, open), &[0]), 1);
    }

    /// The social links stay pinned to the sidebar's bottom, under the nav —
    /// the piece that breaks if anything in the column is ever handed an
    /// unbounded height (see [`welcome_sidebar`]). Laid out on stand-in blocks
    /// so the column geometry doesn't depend on `TabBar`'s own height.
    #[test]
    fn the_social_links_sit_below_the_bottom_pinned_nav() {
        const H: f32 = 546.0;
        const NAV_H: f32 = 136.0; // 4 pills × 34 dp, as the real bar reports
        const LINKS_H: f32 = 30.0;
        let (top, _trailing, bottom, leading) = SIDEBAR_INSETS;

        let mut tree = WidgetTree::new();
        let id = tree.add_boxed(Box::new(welcome_sidebar(
            block(120.0, 110.0),
            block(SIDEBAR_W, NAV_H),
            block(60.0, LINKS_H),
        )));
        tree.layout(SizeProposal::exact(SIDEBAR_W, H));

        // Padding ▸ VStack ▸ [branding, Spacer, nav, Padding ▸ links]
        let column = tree.children(id)[0];
        let rows = tree.children(column);
        assert_eq!(rows.len(), 4, "branding · Spacer · nav · the links row");
        let branding = tree.bounds(rows[0]);
        let nav = tree.bounds(rows[2]);
        let links = tree.bounds(rows[3]);

        assert_eq!(branding.y, top, "the brand block stays at the top");
        assert_eq!(branding.x, leading, "…inside the leading inset");

        assert_eq!(
            links.y,
            nav.bottom(),
            "the links row starts where the nav ends (its own top gap is inside it)"
        );
        assert_eq!(
            links.bottom(),
            H - bottom,
            "the links row — not the nav — is what now rides the bottom inset"
        );
        assert_eq!(
            nav.bottom(),
            H - bottom - LINKS_H - SOCIAL_GAP,
            "the nav is pushed up by exactly the links row and its gap"
        );
        assert!(
            nav.y > branding.bottom(),
            "the Spacer still holds the bottom group away from the brand block"
        );
    }

    /// **The Welcome content is the window, not a card inside it**: the body
    /// starts at x = 0, the content pane ends at the right edge, and both
    /// columns are as tall as the window.
    ///
    /// Laid out on stand-in panes. The sidebar stub keeps a `Spacer`, like the
    /// real one, so a sidebar that fails to fill the body collapses here
    /// rather than passing by accident.
    #[test]
    fn the_body_fills_the_window_edge_to_edge() {
        const W: f32 = 820.0;
        const H: f32 = 546.0;

        let mut tree = WidgetTree::new();
        let id = tree.add_boxed(Box::new(welcome_body(
            VStack::new().spacing(0.0).child(Spacer::new()),
            Spacer::new(),
        )));
        tree.layout(SizeProposal::exact(W, H));

        let body = tree.bounds(id);
        assert_eq!(body.x, 0.0, "the body starts at the window's left edge");
        assert_eq!(body.width, W, "the body spans the window's full width");

        let cols = tree.children(id);
        assert_eq!(cols.len(), 3, "sidebar · rule · content pane");
        let sidebar = tree.bounds(cols[0]);
        let rule = tree.bounds(cols[1]);
        let pane = tree.bounds(cols[2]);

        assert_eq!(sidebar.x, 0.0, "no gutter to the left of the sidebar");
        assert_eq!(sidebar.width, SIDEBAR_W);
        assert_eq!(sidebar.height, H, "the sidebar fills the body height");
        assert_eq!(rule.x, sidebar.right(), "the rule abuts the sidebar");
        assert_eq!(rule.height, H, "the rule runs the full height");
        assert_eq!(pane.x, rule.right(), "the pane abuts the rule");
        assert_eq!(
            pane.right(),
            W,
            "no gutter to the right of the content pane"
        );
        assert_eq!(pane.height, H, "the content pane fills the body height");
    }
}
