// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Renaming a binder row **in place**: the row's title becomes a text field, the
//! writer types, Enter keeps it.
//!
//! `TreeView` has no edit API, so this is built the way the corkboard's card title
//! is: the view-model names the row being edited ([`InlineRename::editing`]), and the
//! tree's delegate gives that one row a [`RenameField`] in place of its title. The
//! rules (what a finished edit writes, when an outside change ends it) live in
//! [`OutlineViewModel`]; the widgets here only show the field and pass its events on.
//!
//! Three things shape the design.
//!
//! * **The row is rebuilt under the field.** `TreeView` rebuilds every realized row
//!   on any change of its source (a reload, an expand), and a row whenever its
//!   selectedness flips. So the text being typed lives in the view-model
//!   ([`InlineRename::buffer`]), not in the field, and a rebuilt field picks it up
//!   where the last one left it.
//! * **The edit is keyed by row, never by index.** A [`BinderTreeKey`] names the same
//!   row through every reload; an index would name whatever row slid into that place.
//! * **The keyboard stays with the field.** Keys the field does not use itself would
//!   otherwise bubble on to the tree (arrows move the cursor, Delete trashes the row);
//!   [`is_a_tree_key`] lists the ones it keeps. A press in the field is wrapped in a
//!   [`DeadZone`], so it neither selects nor opens the row nor starts a drag.
//!
//! A double-click on a row's title starts the same edit as F2. The title is drawn by
//! [`RowTitle`], which watches the presses on it without taking them, so a single
//! click still selects and opens the row and a press still drags it; see
//! [`TitleClicks`] for how the second click of a double-click is told from a click.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use teksilo::core::color_prop::ColorProp;
use teksilo::core::widget::WidgetPlacement;
use teksilo::prelude::*;
use teksilo::widgets::{Activation, DeadZone, TextInput, TextWidget, TreeView, TreeViewHandle};

use crate::binder::OutlineViewModel;
use crate::models::{BinderTreeKey, TreeNode};

/// The binder's inline rename state, shared by clone between the view-model and the
/// widgets that show it.
#[derive(Clone)]
pub(crate) struct InlineRename {
    inner: Rc<Inner>,
}

struct Inner {
    /// The row being renamed, `None` when no row is.
    editing: Signal<Option<BinderTreeKey>>,
    /// What the field holds. Outlives any one field: see the module docs.
    buffer: Signal<String>,
    /// The stored title when the edit began. A reload that changes it means someone
    /// else renamed the row (an undo, another view) and the edit is stale.
    original: RefCell<String>,
    /// The generated name the row shows when untitled ("Chapter 3"), shown in the
    /// emptied field so the writer can see what clearing it gives.
    placeholder: RefCell<Option<String>>,
    /// Whether a field has mounted for this edit yet. The first one takes the
    /// keyboard unconditionally; a rebuilt one only if nothing else has it.
    mounted: Cell<bool>,
    /// The mounted tree's arena id, where the keyboard goes back to.
    tree_id: Cell<Option<WidgetId>>,
    /// The mounted tree's handle, to put its cursor on the edited row and scroll it
    /// into view.
    tree: RefCell<Option<TreeViewHandle>>,
    /// The clicks on the rows' titles, to tell a double-click from a click.
    clicks: RefCell<TitleClicks>,
}

impl InlineRename {
    pub(crate) fn new() -> Self {
        Self {
            inner: Rc::new(Inner {
                editing: Signal::new(None),
                buffer: Signal::new(String::new()),
                original: RefCell::new(String::new()),
                placeholder: RefCell::new(None),
                mounted: Cell::new(false),
                tree_id: Cell::new(None),
                tree: RefCell::new(None),
                clicks: RefCell::new(TitleClicks::default()),
            }),
        }
    }

    pub(crate) fn editing(&self) -> Option<BinderTreeKey> {
        self.inner.editing.get()
    }

    pub(crate) fn buffer(&self) -> Signal<String> {
        self.inner.buffer.clone()
    }

    pub(crate) fn original(&self) -> String {
        self.inner.original.borrow().clone()
    }

    pub(crate) fn placeholder(&self) -> Option<String> {
        self.inner.placeholder.borrow().clone()
    }

    /// Open an edit of `key`, seeded with its stored title.
    pub(crate) fn start(&self, key: BinderTreeKey, title: String, placeholder: Option<String>) {
        *self.inner.original.borrow_mut() = title.clone();
        *self.inner.placeholder.borrow_mut() = placeholder;
        self.inner.buffer.set(title);
        self.inner.mounted.set(false);
        self.inner.editing.set(Some(key));
    }

    /// Close the edit and hand back what the field held, or `None` if `key` was not
    /// being edited (an edit already finished, or another row's).
    pub(crate) fn finish(&self, key: BinderTreeKey) -> Option<String> {
        if self.inner.editing.get() != Some(key) {
            return None;
        }
        self.inner.editing.set(None);
        Some(self.inner.buffer.get())
    }

    /// Close the edit, whichever row it was on, writing nothing. `true` if there was
    /// one.
    pub(crate) fn drop_edit(&self) -> bool {
        if self.inner.editing.get().is_none() {
            return false;
        }
        self.inner.editing.set(None);
        true
    }

    /// Record a field mounting; `true` the first time for this edit.
    pub(crate) fn note_mounted(&self) -> bool {
        !self.inner.mounted.replace(true)
    }

    pub(crate) fn attach_tree(&self, id: WidgetId, handle: TreeViewHandle) {
        self.inner.tree_id.set(Some(id));
        *self.inner.tree.borrow_mut() = Some(handle);
    }

    pub(crate) fn tree_id(&self) -> Option<WidgetId> {
        self.inner.tree_id.get()
    }

    pub(crate) fn tree(&self) -> Option<TreeViewHandle> {
        self.inner.tree.borrow().clone()
    }

    /// The clicks on the rows' titles; see [`TitleClicks`].
    pub(crate) fn clicks(&self) -> std::cell::RefMut<'_, TitleClicks> {
        self.inner.clicks.borrow_mut()
    }
}

/// Tells a double-click on a row's **title** from one on the rest of the row.
///
/// A click on a row opens it (the tree activates on a single click), so a
/// double-click is two activations. The tree says which click of a run each one is
/// ([`Activation::click_count`]), by the pointer's own double-click rules; what it
/// cannot say is where on the row the clicks landed, and only the title renames.
/// This remembers that: which title, if any, each of the last two presses was on.
///
/// It is kept here, not on the title widget, because the first click selects the
/// row and the tree rebuilds a row whose selection changes: the widget that saw
/// the first press is gone by the second.
#[derive(Debug, Default)]
pub(crate) struct TitleClicks {
    /// The title the press before the last one landed on.
    previous: Option<BinderTreeKey>,
    /// The title the last press landed on.
    last: Option<BinderTreeKey>,
}

impl TitleClicks {
    /// A primary press landed on a row, before its title (if it is on one) sees it.
    pub(crate) fn row_pressed(&mut self) {
        self.previous = self.last.take();
    }

    /// A press landed on `key`'s title.
    ///
    /// Only a plain primary press counts: a Ctrl or Shift click extends the
    /// selection and opens nothing, and another button is a menu or "open to the
    /// side". Either forgets the presses before it.
    pub(crate) fn title_pressed(
        &mut self,
        key: BinderTreeKey,
        button: PointerButton,
        modifiers: Modifiers,
    ) {
        if button != PointerButton::Primary || modifiers.command() || modifiers.shift() {
            self.previous = None;
            self.last = None;
            return;
        }
        self.last = Some(key);
    }

    /// Whether this activation of `key` is the second click of a double-click on
    /// its title: the tree counted it as the second click of a run, and both
    /// presses of the run were on that title. An activation that did not come from
    /// a pointer (Enter, an assistive action) never is.
    ///
    /// A double-click forgets its presses, so a third click cannot rename again.
    pub(crate) fn take_double_click(&mut self, key: BinderTreeKey, how: &Activation) -> bool {
        let on_the_title = self.last == Some(key) && self.previous == Some(key);
        if how.click_count() != Some(2) || !on_the_title {
            return false;
        }
        self.previous = None;
        self.last = None;
        true
    }
}

/// What a finished rename stores: the trimmed text, or `None` to write nothing.
///
/// Nothing when the text is what is already stored (no undo step for a no-op), and
/// nothing for an emptied **binder** name, which has no generated name to fall back on.
/// An emptied **item** title is kept: a chapter or a scene is then named by its place
/// ("Chapter 3"), the state Tidy chapter titles… produces in bulk.
pub(crate) fn title_to_write(is_binder: bool, stored: &str, typed: &str) -> Option<String> {
    let typed = typed.trim();
    if typed == stored || (is_binder && typed.is_empty()) {
        return None;
    }
    Some(typed.to_string())
}

/// Whether a key the field let through would act on the tree behind it, and so must
/// stop at the field: the arrows and page keys move the tree's cursor, Delete trashes
/// the row, F2 starts a rename, Ctrl+[ and Ctrl+] indent, Ctrl+Shift+A clears the
/// selection, and a typed character would search the rows.
///
/// Tab, Escape and the function keys other than F2 pass, so focus traversal, the
/// field's own Escape handling and the window's keys still work.
pub(crate) fn is_a_tree_key(key: Key, modifiers: Modifiers) -> bool {
    matches!(
        key,
        Key::ArrowUp
            | Key::ArrowDown
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown
            | Key::Delete
            | Key::Backspace
            | Key::Enter
            | Key::Space
            | Key::F2
            | Key::Character(_)
    ) || (modifiers.command() && key == Key::A)
}

/// Whether the field lost the keyboard to its own context menu (Cut, Copy, Paste,
/// Select all), which a right-click on it opens and which takes the keyboard before
/// any of its rows can run.
///
/// That menu edits the field, so the edit has to outlive it: when it closes, the menu
/// gives the keyboard back to the field. A focus loss does not say where the keyboard
/// went, so this reads it from the pointer: the blur came from a pointer event, and
/// the pointer is over the field. A click anywhere else, Tab, or Enter in another
/// control still ends the edit. The context-menu key opens the same menu without a
/// pointer, and still ends the edit.
pub(crate) fn left_for_its_own_menu(pointer_over_field: bool, ctx: &EventContext) -> bool {
    pointer_over_field && ctx.pointer_position().is_some()
}

/// The text field a row shows in place of its title while it is being renamed.
///
/// Built by the tree's delegate for the edited row only, as the row's label slot, so
/// the icon, the number badge and the subtitle stay where they were.
pub(crate) struct RenameField {
    outline: OutlineViewModel,
    key: BinderTreeKey,
    root: Option<WidgetId>,
}

impl RenameField {
    pub(crate) fn new(outline: OutlineViewModel, key: BinderTreeKey) -> Self {
        Self {
            outline,
            key,
            root: None,
        }
    }
}

impl std::fmt::Debug for RenameField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenameField").finish_non_exhaustive()
    }
}

impl Widget for RenameField {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let key = self.key;
        // Bound to the view-model's buffer, so a rebuilt row keeps what was typed.
        // The accessible name says what the field is for: "Rename, edit text,
        // <title>", rather than a bare "edit text".
        // Whether the pointer is over the field, which tells a right-click on it (its
        // own menu) from one elsewhere. See `left_for_its_own_menu`.
        let hovered = Signal::new(false);
        ctx.apply_self_handlers(
            teksilo::core::widget_builder::HandlerSet::new().hover_within(hovered.clone()),
        );
        let mut input = TextInput::new(self.outline.rename_buffer()).label(tr!(dialog_rename()));
        if let Some(generated) = self.outline.rename_placeholder() {
            input = input.placeholder(lit!(generated));
        }
        // Both taken before the field is added: the handle selects its text, and
        // the id is the inner node that holds focus (a `TextInput`'s outer node
        // cannot).
        let handle = input.handle();
        let focus_slot = input.field_id();
        let input = input
            // Enter keeps the name and gives the keyboard back to the tree.
            .on_submit_fn({
                let vm = self.outline.clone();
                move |ctx| {
                    vm.commit_rename(key);
                    vm.return_focus_to_tree(key, ctx);
                }
            })
            // Leaving the field keeps the name too, as the corkboard's title does.
            // After Enter or Escape the edit is already closed and this does nothing.
            .on_commit_fn({
                let vm = self.outline.clone();
                let hovered = hovered.clone();
                move |ctx| vm.rename_field_left(key, hovered.get(), ctx)
            })
            .on_key({
                let vm = self.outline.clone();
                move |ev, ctx| vm.rename_field_key(key, ev, ctx)
            });
        let field = ctx.add(input);
        if let Some(target) = focus_slot.get() {
            let vm = self.outline.clone();
            ctx.run_after_mount(move |ctx| vm.rename_field_mounted(key, target, &handle, ctx));
        }
        // A gesture dead zone, for the reason the corkboard's title is one: a press in
        // the field claims itself here, so the tree neither selects nor opens the row
        // on it, and press-move-release to select a word never arms the row's drag.
        let id = ctx.add(DeadZone::new().child(field));
        self.root = Some(id);
        vec![id]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root
            .and_then(|id| ctx.child_size(id, proposal))
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0))
            .into()
    }

    fn children(&self) -> Vec<WidgetId> {
        self.root.into_iter().collect()
    }
}

/// A row's title as the binder draws it, watching the presses on it for a
/// double-click (see [`TitleClicks`]).
///
/// Given to the row as its label slot, which keeps the row's label as its
/// accessible name: this only draws the text, as the row would have drawn it.
/// The presses are watched, never taken: the handler answers `Ignored` and adds no
/// gesture of its own, so the tree still selects, opens and drags the row from a
/// press on its title exactly as from anywhere else on it.
pub(crate) struct RowTitle {
    outline: OutlineViewModel,
    key: BinderTreeKey,
    text: String,
    /// The row's own colour for its title, when it sets one (an item row, which
    /// shows the open document in the accent). `None` paints it as an unstyled
    /// row's label would be.
    color: Option<ColorProp>,
    selected: bool,
    root: Option<WidgetId>,
}

impl RowTitle {
    pub(crate) fn new(
        outline: OutlineViewModel,
        key: BinderTreeKey,
        text: String,
        color: Option<ColorProp>,
        selected: bool,
    ) -> Self {
        Self {
            outline,
            key,
            text,
            color,
            selected,
            root: None,
        }
    }
}

impl std::fmt::Debug for RowTitle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RowTitle")
            .field("text", &self.text)
            .finish_non_exhaustive()
    }
}

/// The colour a row's label takes when the row sets none: what the row would paint
/// it in itself. Primary, except on a selected row that a style fills with a solid
/// colour (macOS), whose label then takes the style's colour while the selection is
/// emphasised.
fn plain_label_color(ctx: &mut BuildContext, selected: bool) -> ColorProp {
    let on_selected = ctx
        .theme()
        .style_slots
        .standard_item
        .clone()
        .and_then(|style| Some((style.selected_label_role()?, style.selection_emphasis())));
    match on_selected {
        Some((role, emphasis)) if selected => {
            let emphasised =
                emphasis.emphasised(&ctx.view_focus_active(), &ctx.window_active_signal());
            emphasised
                .map(move |on| if *on { role } else { TextRole::Primary })
                .into()
        }
        _ => TextRole::Primary.into(),
    }
}

impl Widget for RowTitle {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let color = match self.color.take() {
            Some(color) => color,
            None => plain_label_color(ctx, self.selected),
        };
        let vm = self.outline.clone();
        let key = self.key;
        ctx.apply_self_handlers(
            teksilo::core::widget_builder::HandlerSet::new().on_pointer_event(move |ev, _ctx| {
                if let WidgetEvent::PointerDown {
                    button, modifiers, ..
                } = ev
                {
                    vm.title_pressed(key, *button, *modifiers);
                }
                EventResponse::Ignored
            }),
        );
        let id = ctx.add(
            TextWidget::new(lit!(self.text.clone()))
                .style(TextStyleRole::Body)
                .color(color)
                .overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
                .a11y_hidden(),
        );
        self.root = Some(id);
        vec![id]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root
            .and_then(|id| ctx.child_size(id, proposal))
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0))
            .into()
    }

    fn children(&self) -> Vec<WidgetId> {
        self.root.into_iter().collect()
    }
}

/// Mounts the binder tree and tells the view-model where it is: its arena id (the
/// keyboard goes back there after a rename) and its handle (to put the cursor on the
/// renamed row). It also ends an edit an outside change made stale; see
/// [`OutlineViewModel::rows_changed`].
///
/// The watch lives here, owned by this widget, rather than in the view-model: it hangs
/// off the tree model's own version signal and needs the view-model, so a view-model
/// owning it would keep itself alive.
pub(crate) struct TreeHost {
    outline: OutlineViewModel,
    tree: Option<TreeView<TreeNode>>,
    child: Option<WidgetId>,
}

impl TreeHost {
    pub(crate) fn new(outline: OutlineViewModel, tree: TreeView<TreeNode>) -> Self {
        Self {
            outline,
            tree: Some(tree),
            child: None,
        }
    }
}

impl std::fmt::Debug for TreeHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TreeHost").finish_non_exhaustive()
    }
}

impl Widget for TreeHost {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        use teksilo::data::TreeDataSource;

        if let Some(tree) = self.tree.take() {
            let handle = tree.handle();
            let id = ctx.add(tree);
            self.outline.attach_tree(id, handle);
            self.child = Some(id);
        }
        let vm = self.outline.clone();
        ctx.effect(&self.outline.model().version_signal(), move |_| {
            vm.rows_changed()
        });
        self.child.into_iter().collect()
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        match self.child.and_then(|id| ctx.child_size(id, proposal)) {
            Some(size) => size.into(),
            None => proposal.resolve(0.0, 0.0).into(),
        }
    }

    fn place_children(
        &self,
        bounds: Rect,
        _proposal: SizeProposal,
        children: &mut [WidgetPlacement],
        _ctx: &LayoutContext,
    ) {
        for child in children.iter_mut() {
            child.origin = bounds.origin();
            child.size = bounds.size();
        }
    }

    fn children(&self) -> Vec<WidgetId> {
        self.child.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unchanged_title_writes_nothing() {
        assert_eq!(title_to_write(false, "Rain", "Rain"), None);
        assert_eq!(
            title_to_write(false, "Rain", "  Rain "),
            None,
            "surrounding spaces are not a change"
        );
    }

    #[test]
    fn a_new_title_is_written_trimmed() {
        assert_eq!(
            title_to_write(false, "Rain", " Storm "),
            Some("Storm".to_string())
        );
        assert_eq!(
            title_to_write(true, "Draft", "Research"),
            Some("Research".to_string())
        );
    }

    #[test]
    fn an_emptied_item_title_is_kept_and_an_emptied_binder_name_is_refused() {
        assert_eq!(
            title_to_write(false, "Chapter 3", "  "),
            Some(String::new())
        );
        assert_eq!(title_to_write(true, "Research", ""), None);
        assert_eq!(
            title_to_write(false, "", ""),
            None,
            "an untitled row left empty is unchanged"
        );
    }

    #[test]
    fn the_keys_that_act_on_the_tree_stop_at_the_field() {
        for key in [
            Key::ArrowUp,
            Key::ArrowDown,
            Key::Home,
            Key::End,
            Key::PageDown,
            Key::Delete,
            Key::F2,
            Key::Character('['),
            Key::Character('*'),
        ] {
            assert!(is_a_tree_key(key, Modifiers::NONE), "{key:?}");
        }
        assert!(is_a_tree_key(Key::Character(']'), Modifiers::CTRL));
        assert!(is_a_tree_key(Key::A, Modifiers::COMMAND | Modifiers::SHIFT));
        for key in [Key::Tab, Key::Escape, Key::F6, Key::F8] {
            assert!(!is_a_tree_key(key, Modifiers::NONE), "{key:?}");
        }
    }

    fn row(n: u128) -> BinderTreeKey {
        BinderTreeKey::Item(uuid::Uuid::from_u128(n))
    }

    /// The activation of the `count`th click of a run.
    fn nth(count: u8) -> Activation {
        Activation::Pointer(
            TapEvent::new(
                Point { x: 10.0, y: 5.0 },
                PointerButton::Primary,
                Modifiers::NONE,
            )
            .with_count(count),
        )
    }

    /// A primary press on `key`'s title, as the row and then the title hear of it.
    fn press_title(clicks: &mut TitleClicks, key: BinderTreeKey) {
        clicks.row_pressed();
        clicks.title_pressed(key, PointerButton::Primary, Modifiers::NONE);
    }

    #[test]
    fn the_second_click_of_a_run_on_the_title_is_a_double_click() {
        let mut clicks = TitleClicks::default();
        press_title(&mut clicks, row(1));
        assert!(
            !clicks.take_double_click(row(1), &nth(1)),
            "the first click opens"
        );
        press_title(&mut clicks, row(1));
        assert!(clicks.take_double_click(row(1), &nth(2)));
        assert!(
            !clicks.take_double_click(row(1), &nth(2)),
            "a double-click is spent once"
        );
        press_title(&mut clicks, row(1));
        assert!(
            !clicks.take_double_click(row(1), &nth(3)),
            "a third click renames nothing"
        );
    }

    /// The tree decides what a run is: two presses on the title that it counts as
    /// two single clicks (too slow, too far apart) rename nothing.
    #[test]
    fn two_clicks_the_tree_counts_apart_are_not_a_double_click() {
        let mut clicks = TitleClicks::default();
        press_title(&mut clicks, row(1));
        assert!(!clicks.take_double_click(row(1), &nth(1)));
        press_title(&mut clicks, row(1));
        assert!(!clicks.take_double_click(row(1), &nth(1)));
    }

    #[test]
    fn both_presses_must_be_on_the_same_title() {
        // The first beside the title, on the row.
        let mut clicks = TitleClicks::default();
        clicks.row_pressed();
        assert!(!clicks.take_double_click(row(1), &nth(1)));
        press_title(&mut clicks, row(1));
        assert!(!clicks.take_double_click(row(1), &nth(2)));

        // The second beside the title.
        let mut clicks = TitleClicks::default();
        press_title(&mut clicks, row(1));
        assert!(!clicks.take_double_click(row(1), &nth(1)));
        clicks.row_pressed();
        assert!(!clicks.take_double_click(row(1), &nth(2)));

        // Two titles.
        let mut clicks = TitleClicks::default();
        press_title(&mut clicks, row(1));
        press_title(&mut clicks, row(2));
        assert!(!clicks.take_double_click(row(2), &nth(2)));
    }

    #[test]
    fn a_modified_press_another_button_and_the_keyboard_are_not_clicks() {
        let mut clicks = TitleClicks::default();
        press_title(&mut clicks, row(1));
        clicks.row_pressed();
        clicks.title_pressed(row(1), PointerButton::Primary, Modifiers::COMMAND);
        assert!(
            !clicks.take_double_click(row(1), &nth(2)),
            "a Ctrl click (⌘ on a Mac) selects"
        );

        let mut clicks = TitleClicks::default();
        press_title(&mut clicks, row(1));
        clicks.title_pressed(row(1), PointerButton::Secondary, Modifiers::NONE);
        press_title(&mut clicks, row(1));
        assert!(
            !clicks.take_double_click(row(1), &nth(2)),
            "a right click between the two"
        );

        let mut clicks = TitleClicks::default();
        press_title(&mut clicks, row(1));
        press_title(&mut clicks, row(1));
        assert!(
            !clicks.take_double_click(row(1), &Activation::Keyboard),
            "Enter is not a click"
        );
    }
}
