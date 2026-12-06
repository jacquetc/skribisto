// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The state behind the rail's search: the query, what it finds, and which
//! result is highlighted.
//!
//! The rail shows the category tree while the query is empty and this list of
//! results while it is not. Focus stays in the field the whole time: Down and Up
//! move the highlight from there and Enter goes to the highlighted result, the
//! shape the status bar's "Go to" has.

use teksilo::data::{ListModel, SelectionMode, SelectionModel};
use teksilo::prelude::*;

use super::search::{Hit, SearchIndex};

#[derive(Clone)]
pub(crate) struct SettingsSearchViewModel {
    /// What is typed. Owned by the window, not by the field: the window is
    /// rebuilt by a change of language and by Reset to defaults, and a search
    /// in progress has to come through both.
    query: Signal<String>,
    index: SearchIndex,
    hits: ListModel<Hit>,
    selection: SelectionModel,
    /// The line under the field: how many results there are, or that nothing
    /// matches the query. `None` while nothing is searched for. Written with
    /// the results, so a second query that matches nothing names itself and
    /// not the one before it.
    status: Signal<Option<String>>,
}

impl std::fmt::Debug for SettingsSearchViewModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsSearchViewModel")
            .field("query", &self.query.get())
            .field("hits", &self.hits.len())
            .finish()
    }
}

impl SettingsSearchViewModel {
    pub(crate) fn new(query: Signal<String>, index: SearchIndex) -> Self {
        Self {
            query,
            index,
            hits: ListModel::new(),
            selection: SelectionModel::new(SelectionMode::Single),
            status: Signal::new(None),
        }
    }

    pub(crate) fn query(&self) -> Signal<String> {
        self.query.clone()
    }

    pub(crate) fn hits(&self) -> ListModel<Hit> {
        self.hits.clone()
    }

    pub(crate) fn selection(&self) -> SelectionModel {
        self.selection.clone()
    }

    /// Whether something is being searched for: the rail shows results, not the
    /// tree.
    pub(crate) fn is_searching(&self) -> bool {
        !self.query.get().trim().is_empty()
    }

    /// Search again, for the query as it stands. The best result is highlighted,
    /// so Enter straight after typing goes to it.
    ///
    /// Called when the query changes, and once when every page has been built:
    /// the pages record their texts as they are built, after the rail.
    pub(crate) fn refresh(&self) {
        let hits = if self.is_searching() {
            self.index.search(&self.query.get())
        } else {
            Vec::new()
        };
        let status = self.is_searching().then(|| match hits.len() {
            0 => tr!(settings_search_none(
                query = self.query.get().trim().to_string()
            ))
            .resolve_now(),
            n => tr!(settings_search_results(count = n as i64)).resolve_now(),
        });
        let any = !hits.is_empty();
        self.hits.replace_all(hits);
        self.selection.clear();
        if any {
            self.selection.select(0);
        }
        if self.status.get() != status {
            self.status.set(status);
        }
    }

    /// The highlighted result's place in the list.
    pub(crate) fn highlighted(&self) -> Option<usize> {
        self.selection.selected_indices().first().copied()
    }

    /// The result at `index`.
    pub(crate) fn hit(&self, index: usize) -> Option<Hit> {
        self.hits.with_item(index, Hit::clone)
    }

    /// The result Enter goes to: the highlighted one.
    pub(crate) fn chosen(&self) -> Option<Hit> {
        self.highlighted().and_then(|index| self.hit(index))
    }

    /// Move the highlight by `delta` rows, stopping at either end. Returns the
    /// row it is now on and what to tell a screen reader about it, or `None`
    /// when there is nothing to move through.
    pub(crate) fn step(&self, delta: isize) -> Option<(usize, String)> {
        let total = self.hits.len();
        if total == 0 {
            return None;
        }
        let next = match self.highlighted() {
            Some(at) => at.saturating_add_signed(delta).min(total - 1),
            None => 0,
        };
        self.selection.select(next);
        let hit = self.hit(next)?;
        let (position, total) = ((next + 1) as i64, total as i64);
        let described = match row_place(&hit) {
            // A top-level section has nothing above it to be placed by.
            place if place.is_empty() => tr!(settings_search_row_bare(
                name = hit.title.clone(),
                position = position,
                total = total
            )),
            place => tr!(settings_search_row(
                name = hit.title.clone(),
                place = place,
                position = position,
                total = total
            )),
        }
        .resolve_now();
        Some((next, described))
    }

    /// Empty the field: the tree comes back.
    pub(crate) fn clear(&self) {
        self.query.set(String::new());
    }

    /// The line under the results: how many there are, or that there are none.
    /// `None` while nothing is searched for.
    pub(crate) fn status(&self) -> Signal<Option<String>> {
        self.status.clone()
    }
}

/// A result's second line: where it is, and the sentence that matched if the
/// match was not in its name.
pub(crate) fn row_place(hit: &Hit) -> String {
    match (&hit.snippet, hit.path.is_empty()) {
        (Some(text), false) => tr!(settings_search_quote(
            place = hit.path.clone(),
            text = text.clone()
        ))
        .resolve_now(),
        (Some(text), true) => text.clone(),
        (None, _) => hit.path.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::nav::{Pane, tree_spec};

    fn vm() -> SettingsSearchViewModel {
        let index = SearchIndex::new(&tree_spec(true, &[]), "Starforgers");
        let page = index.page(Pane::Focus);
        for label in ["Quill height", "Quill spacing", "Quill numbers"] {
            page.setting(lit!(label.to_string()));
        }
        SettingsSearchViewModel::new(Signal::new(String::new()), index)
    }

    #[test]
    fn nothing_typed_is_no_search() {
        let vm = vm();
        vm.refresh();
        assert!(!vm.is_searching());
        assert_eq!(vm.hits().len(), 0);
        assert_eq!(vm.status().get(), None);
        assert!(vm.chosen().is_none());
        assert!(vm.step(1).is_none());
    }

    /// The best result is highlighted as soon as there is one, so Enter straight
    /// after typing goes somewhere.
    #[test]
    fn the_first_result_is_highlighted() {
        let vm = vm();
        vm.query().set("quill".to_string());
        vm.refresh();
        assert_eq!(vm.hits().len(), 3);
        assert_eq!(vm.highlighted(), Some(0));
        assert_eq!(
            vm.chosen().map(|hit| hit.title),
            Some("Quill height".to_string())
        );
        assert_eq!(
            vm.status().get(),
            Some(tr!(settings_search_results(count = 3)).resolve_now())
        );
    }

    /// The line that says nothing matches names the query as it is now: a
    /// second query with no result is not answered with the first one's name.
    #[test]
    fn the_empty_line_names_the_query_as_it_stands() {
        let vm = vm();
        vm.query().set("zebra".to_string());
        vm.refresh();
        let first = vm.status().get();
        assert!(vm.hits().is_empty());
        vm.query().set("zzzz".to_string());
        vm.refresh();
        let second = vm.status().get();
        assert!(second.is_some());
        assert_ne!(first, second);
        assert_eq!(
            second,
            Some(tr!(settings_search_none(query = "zzzz".to_string())).resolve_now())
        );
        // Only spaces is not a search: the line goes, and so does the list.
        vm.query().set("   ".to_string());
        vm.refresh();
        assert!(!vm.is_searching());
        assert_eq!(vm.status().get(), None);
    }

    /// Down and Up stop at the ends: a list that wraps under a field loses the
    /// reader's place.
    #[test]
    fn the_highlight_steps_and_stops_at_both_ends() {
        let vm = vm();
        vm.query().set("quill".to_string());
        vm.refresh();
        assert_eq!(vm.step(-1).map(|(at, _)| at), Some(0));
        assert_eq!(vm.step(1).map(|(at, _)| at), Some(1));
        assert_eq!(vm.step(5).map(|(at, _)| at), Some(2));
        assert_eq!(
            vm.chosen().map(|hit| hit.title),
            Some("Quill numbers".to_string())
        );
    }

    /// A narrower query moves the highlight back to the best result: the row it
    /// was on may be gone.
    #[test]
    fn a_new_query_highlights_the_best_result_again() {
        let vm = vm();
        vm.query().set("quill".to_string());
        vm.refresh();
        vm.step(2);
        vm.query().set("quill s".to_string());
        vm.refresh();
        assert_eq!(vm.highlighted(), Some(0));
        assert_eq!(
            vm.chosen().map(|hit| hit.title),
            Some("Quill spacing".to_string())
        );
    }

    #[test]
    fn a_query_that_finds_nothing_says_so() {
        let vm = vm();
        vm.query().set("zebra".to_string());
        vm.refresh();
        assert!(vm.is_searching());
        assert_eq!(vm.hits().len(), 0);
        assert!(
            vm.status().get().is_some_and(|line| line.contains("zebra")),
            "the line must name what was typed"
        );
        assert!(vm.chosen().is_none());
    }

    #[test]
    fn clearing_brings_the_tree_back() {
        let vm = vm();
        vm.query().set("quill".to_string());
        vm.refresh();
        vm.clear();
        vm.refresh();
        assert!(!vm.is_searching());
        assert_eq!(vm.hits().len(), 0);
    }
}
