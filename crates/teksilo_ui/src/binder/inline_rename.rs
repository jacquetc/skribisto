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

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use teksilo::core::widget::WidgetPlacement;
use teksilo::prelude::*;
use teksilo::widgets::{DeadZone, TextInput, TreeView, TreeViewHandle};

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
}
