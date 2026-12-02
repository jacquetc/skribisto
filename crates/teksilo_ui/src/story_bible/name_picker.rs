// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! **Insert a name**: a small list of the story bible's names, opened at the caret.
//!
//! A writer who has forgotten how the ship or the old aunt is spelled no longer has to go
//! and copy the name out of the notes. The command opens a popup under the caret with a
//! search field and the names of every story bible entry; typing narrows the list, Enter
//! or a click puts the name in the text, Escape goes back to the text as it was.
//!
//! ## Shape
//!
//! [`NamePickerViewModel`] holds the state and the logic, and is what the tests drive:
//! which rows the query leaves (from [`skribisto_model::name_choices`], which folds the
//! query the way the mention matcher folds names), which one is highlighted, what a screen
//! reader hears, and what goes into the text. [`NamePickerHost`] is the view: a widget with
//! no size of its own, mounted once per window beside the shell, holding the popup's
//! content parked until it is presented, the shape every overlay menu in the app takes
//! (see `resources::text_drop`). One per window, as the Go to popup is, so one window's
//! picker never writes into another window's text.
//!
//! The table is the one the mention scan last built, read when the popup opens: the same
//! entries the story bible finds in prose, with their aliases. An entry whose tag is not
//! found in prose is not in it, as it is not in the roster either.
//!
//! ## What goes into the text
//!
//! The name, at the caret, over the selection if there is one (but not under "Always
//! forward", which keeps a selection: see
//! [`collapse_selection_before_insert`](crate::shared::editor_writes::collapse_selection_before_insert)).
//! An alias row inserts the alias. When the entry's tag asks for italics, the name is set in
//! italics with the same call the typing rule uses
//! ([`set_range_italic`](crate::text_replacement::session::set_range_italic)), and the
//! insertion and its italics are one undo step.
//!
//! What the writer types next is upright. Typed text takes the format of the character
//! before the caret, so after an italic name it would be italic too; the editor is told
//! instead that the next character typed there is upright, as pressing Ctrl+I on a collapsed
//! caret tells it. In an italic passage, where the name was italic already, nothing is
//! changed. The typing rule then has nothing left to do: when the writer types a space
//! after the name, it finds the name italic already and leaves it, so the two never set the
//! same name twice.

use std::cell::RefCell;
use std::rc::Rc;

use skribisto_model::mentions::{DiscoverableEntity, ItalicNames};
use skribisto_model::name_choices::{NameChoice, name_choices};
use teksilo::core::ObserverHandle;
use teksilo::data::{ListModel, SelectionMode, SelectionModel};
use teksilo::prelude::*;
use teksilo::text_document::matching::FoldLocale;
use teksilo::widgets::rich_text::{EditorHandle, WeakEditorHandle};

mod popup;
#[cfg(test)]
mod tests;

pub use popup::NamePickerHost;

/// The command that opens the picker: the shortcut, the palette row and the text's
/// context menu all send it.
pub const INSERT_NAME: &str = "story_bible.insert_name";

/// Present the popup at a point in window coordinates. Left by [`NamePickerHost`] when it
/// builds: only the widget holding the popup's content can show it.
pub type Presenter = Rc<dyn Fn(&mut EventContext, Point)>;

/// The text the popup was opened for, and its selection then.
struct Target {
    editor: WeakEditorHandle,
    anchor: usize,
    caret: usize,
}

struct Inner {
    query: Signal<String>,
    rows: ListModel<NameChoice>,
    selection: SelectionModel,
    /// The sentence under the list, kept in a live region: how many names match and
    /// the first, once a query is typed; empty otherwise.
    results: Signal<String>,
    /// Whether the story bible has any names. Without, the popup says how to make an
    /// entry instead of showing an empty list.
    has_names: Signal<bool>,
    table: RefCell<Vec<DiscoverableEntity>>,
    italic: RefCell<Rc<ItalicNames>>,
    target: RefCell<Option<Target>>,
    open: Signal<bool>,
    presenter: RefCell<Option<Presenter>>,
    /// Re-filters on every change of the query. Held so it lives as long as the state.
    query_observer: RefCell<Option<ObserverHandle>>,
}

/// The name picker's state: see the module docs. Cloneable; one per window.
#[derive(Clone)]
pub struct NamePickerViewModel {
    inner: Rc<Inner>,
}

impl std::fmt::Debug for NamePickerViewModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NamePickerViewModel")
            .field("open", &self.inner.open.get())
            .field("rows", &self.inner.rows.len())
            .finish_non_exhaustive()
    }
}

impl Default for NamePickerViewModel {
    fn default() -> Self {
        Self::new()
    }
}

impl NamePickerViewModel {
    pub fn new() -> Self {
        let inner = Rc::new(Inner {
            query: Signal::new(String::new()),
            rows: ListModel::new(),
            selection: SelectionModel::new(SelectionMode::Single),
            results: Signal::new(String::new()),
            has_names: Signal::new(true),
            table: RefCell::new(Vec::new()),
            italic: RefCell::new(Rc::new(ItalicNames::default())),
            target: RefCell::new(None),
            open: Signal::new(false),
            presenter: RefCell::new(None),
            query_observer: RefCell::new(None),
        });
        // Weak: the observer is held by the state it reads.
        let weak = Rc::downgrade(&inner);
        let observer = inner.query.observe(move |_| {
            if let Some(inner) = weak.upgrade() {
                NamePickerViewModel { inner }.refilter();
            }
        });
        *inner.query_observer.borrow_mut() = Some(observer);
        Self { inner }
    }

    /// The search field's text.
    pub fn query(&self) -> Signal<String> {
        self.inner.query.clone()
    }

    /// The rows the query leaves, in the order shown.
    pub fn rows(&self) -> ListModel<NameChoice> {
        self.inner.rows.clone()
    }

    /// The highlighted row: what Enter inserts.
    pub fn selection(&self) -> SelectionModel {
        self.inner.selection.clone()
    }

    /// The live-region sentence; see [`Self::results_text`].
    pub fn results(&self) -> Signal<String> {
        self.inner.results.clone()
    }

    /// Whether the story bible has any names at all.
    pub fn has_names(&self) -> Signal<bool> {
        self.inner.has_names.clone()
    }

    /// Whether the popup is showing.
    pub fn open_signal(&self) -> Signal<bool> {
        self.inner.open.clone()
    }

    pub fn is_open(&self) -> bool {
        self.inner.open.get()
    }

    /// Install the function that shows the popup. [`NamePickerHost`] calls this on
    /// every build, so the latest build's content is the one presented.
    pub fn set_presenter(&self, presenter: Presenter) {
        *self.inner.presenter.borrow_mut() = Some(presenter);
    }

    /// Open the popup at `handle`'s caret over `table`, the story bible's names, where
    /// `italic` says which entries are written in italics. Returns whether it opened:
    /// not before a [`NamePickerHost`] has built, nor for an editor that has not been
    /// laid out (there is no caret to open at).
    pub fn open(
        &self,
        ctx: &mut EventContext,
        handle: &EditorHandle,
        table: Vec<DiscoverableEntity>,
        italic: Rc<ItalicNames>,
    ) -> bool {
        let Some(present) = self.inner.presenter.borrow().clone() else {
            return false;
        };
        // The caret's own rectangle needs the focus; a text chosen from its context menu
        // has not got it, and its caret offset has a rectangle all the same.
        let Some(caret) = handle
            .caret_window_rect()
            .or_else(|| handle.offset_rect(handle.cursor_position()))
        else {
            return false;
        };
        self.begin(handle, table, italic);
        present(ctx, Point::new(caret.x, caret.y + caret.height));
        true
    }

    /// Take the state the popup opens on: the text and its selection, the names, an
    /// empty query and the first row highlighted. [`Self::open`] without presenting
    /// anything.
    pub fn begin(
        &self,
        handle: &EditorHandle,
        table: Vec<DiscoverableEntity>,
        italic: Rc<ItalicNames>,
    ) {
        let (anchor, caret) = handle.selection();
        *self.inner.target.borrow_mut() = Some(Target {
            editor: handle.downgrade(),
            anchor,
            caret,
        });
        self.inner.has_names.set_if_changed(!table.is_empty());
        *self.inner.table.borrow_mut() = table;
        *self.inner.italic.borrow_mut() = italic;
        // A popup that opened on the previous search would show a list the writer did
        // not ask for. Set twice over when it was already empty: the observer fires on
        // a change only, and the table is new.
        self.inner.query.set(String::new());
        self.refilter();
        self.inner.open.set(true);
    }

    /// Recompute the rows from the query, highlight the first, and say the result.
    fn refilter(&self) {
        let query = self.inner.query.get();
        let rows = {
            let italic = self.inner.italic.borrow().clone();
            name_choices(
                &self.inner.table.borrow(),
                |id| italic.is_marked(id),
                &query,
                FoldLocale::default(),
            )
        };
        self.inner.rows.replace_all(rows);
        self.inner.selection.clear();
        if !self.inner.rows.is_empty() {
            self.inner.selection.select(0);
        }
        self.inner.results.set_if_changed(self.results_text());
    }

    /// The sentence the popup shows and a screen reader hears under the field: how many
    /// names match and the first, which Enter inserts, once a query is typed; that none
    /// does; or how to make an entry when the story bible has no names. Empty with no
    /// query over a table that has names, when the list is simply all of them.
    pub fn results_text(&self) -> String {
        if self.inner.table.borrow().is_empty() {
            return tr!(name_picker_empty()).into();
        }
        if self.inner.query.get().trim().is_empty() {
            return String::new();
        }
        match self.inner.rows.with_item(0, |row| row.name.clone()) {
            Some(first) => tr!(go_to_results(
                count = self.inner.rows.len() as i64,
                first = first
            ))
            .into(),
            None => tr!(name_picker_no_match()).into(),
        }
    }

    /// The highlighted row's index.
    pub fn highlighted(&self) -> Option<usize> {
        self.inner.selection.selected_indices().first().copied()
    }

    /// What a row says beyond its name: whose alias it is, and that it is written in
    /// italics. `None` for a title in roman. Shown under the name and read after it.
    pub fn detail(row: &NameChoice) -> Option<LocalizedString> {
        match (row.is_alias, row.italic) {
            (true, true) => Some(tr!(name_picker_alias_of_in_italics(
                entry = row.entry_title.clone()
            ))),
            (true, false) => Some(tr!(name_picker_alias_of(entry = row.entry_title.clone()))),
            (false, true) => Some(tr!(name_picker_in_italics())),
            (false, false) => None,
        }
    }

    /// Move the highlight one row down (`+1`) or up (`-1`), stopping at the ends, and
    /// say the row it is on: its name, its detail, and its place in the list. With no
    /// row at all, the sentence that says why.
    pub fn step_and_describe(&self, delta: isize) -> String {
        let count = self.inner.rows.len();
        if count == 0 {
            return self.results_text();
        }
        let next = match self.highlighted() {
            Some(i) => (i as isize + delta).clamp(0, count as isize - 1) as usize,
            None if delta >= 0 => 0,
            None => count - 1,
        };
        self.inner.selection.select(next);
        self.describe(next)
    }

    /// The sentence for row `index`, as [`Self::step_and_describe`] says it.
    pub fn describe(&self, index: usize) -> String {
        let total = self.inner.rows.len() as i64;
        self.inner
            .rows
            .with_item(index, |row| match Self::detail(row) {
                Some(detail) => tr!(name_picker_row_detail(
                    name = row.name.clone(),
                    detail = detail.resolve_now(),
                    position = index as i64 + 1,
                    total = total
                ))
                .into(),
                None => tr!(name_picker_row(
                    name = row.name.clone(),
                    position = index as i64 + 1,
                    total = total
                ))
                .into(),
            })
            .unwrap_or_default()
    }

    /// Insert what Enter inserts: the highlighted row, else the first. Returns the
    /// editor it went into, for the caller to give it the keyboard back.
    pub fn insert_current(&self) -> Option<EditorHandle> {
        let index = self.highlighted().unwrap_or(0);
        self.insert_at(index)
    }

    /// Insert row `index` into the text the popup was opened for and close. Returns that
    /// editor, or `None` (and stays open) when there is no such row; closes and returns
    /// `None` when the text has gone or no longer takes writes.
    pub fn insert_at(&self, index: usize) -> Option<EditorHandle> {
        let row = self.inner.rows.with_item(index, Clone::clone)?;
        let target = self.inner.target.borrow_mut().take();
        self.inner.open.set(false);
        let target = target?;
        let handle = target
            .editor
            .upgrade()
            .filter(crate::shared::editor_writes::accepts_writes)?;
        insert_name(&handle, target.anchor, target.caret, &row.name, row.italic);
        Some(handle)
    }

    /// Close without inserting, putting the text's selection back as it was. Returns the
    /// text, for the caller to give it the keyboard back; `None` when nothing was open
    /// (the popup already inserted, or its text has gone).
    pub fn cancel(&self) -> Option<EditorHandle> {
        self.inner.open.set(false);
        let target = self.inner.target.borrow_mut().take()?;
        let handle = target.editor.upgrade()?;
        let len = handle.to_plain_text().chars().count();
        handle.select_range(target.anchor.min(len), target.caret.min(len));
        Some(handle)
    }

    /// Forget the text without touching it: the popup was closed by a click elsewhere,
    /// which puts the focus and the caret where it landed.
    pub fn abandon(&self) {
        self.inner.open.set(false);
        self.inner.target.borrow_mut().take();
    }
}

/// Put `name` into `handle`'s text over `[anchor, caret)`, in italics when `italic`, as one
/// undo step, and leave the caret after it with the text typed next upright. See the
/// module docs.
pub(crate) fn insert_name(
    handle: &EditorHandle,
    anchor: usize,
    caret: usize,
    name: &str,
    italic: bool,
) {
    // The offsets were read when the popup opened; the text cannot have moved under a
    // popup holding the keyboard, but a second window on the same text can write to it.
    let len = handle.to_plain_text().chars().count();
    handle.select_range(anchor.min(len), caret.min(len));
    crate::shared::editor_writes::collapse_selection_before_insert(handle);
    let (anchor, caret) = handle.selection();
    write_name(handle, anchor.min(caret), anchor.max(caret), name, italic);
}

/// Write `name` over `[start, end)`, in italics when `italic`, as one undo step, and leave
/// the caret after it with the text typed next upright. What [`insert_name`] does once it
/// knows the range; also what a suggested name accepted with Tab does, over the letters
/// the writer typed of it (see `text_replacement::session`), so the two give the same
/// text, the same italics and the same undo step.
pub(crate) fn write_name(
    handle: &EditorHandle,
    start: usize,
    end: usize,
    name: &str,
    italic: bool,
) {
    // Upright where the name goes: the format typed text would take at `start`.
    handle.select_range(start, start);
    let upright_here = handle.caret_char_format().font_italic != Some(true);
    let name_end = start + name.chars().count();
    handle.break_undo_merge();
    handle.edit_block(|| {
        handle.replace_range(start, end, name);
        if italic && upright_here {
            crate::text_replacement::session::set_range_italic(handle, start, name_end, true);
        }
    });
    handle.break_undo_merge();
    handle.select_range(name_end, name_end);
    if italic && upright_here {
        // The next character typed here is upright, not the italic of the name before it.
        handle.set_italic(false);
    }
}
