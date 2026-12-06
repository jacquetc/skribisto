// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What the "Search settings" field can find, and how a query is answered.
//!
//! **The index is a by-product of building the pages.** A page records a text in
//! the same call that puts it on screen ([`PageIndex`], [`Group`], [`Setting`]),
//! so what is searchable is what is shown and there is no second list to keep in
//! step. The list this replaces was written by hand beside the tree and had
//! drifted to 49 fields while the pages held about 120, none of their group
//! headings and none of their explanations.
//!
//! It works because every page's builder function runs when the window opens
//! (`content::build` calls them all); only the *mounting* of a page waits for
//! the first time it is shown. So the whole window's text is known at open, with
//! nothing mounted.
//!
//! A text built later, inside a widget's own `build()`, is outside that reach:
//! such a widget is handed its [`Setting`] handles from the page function, or
//! its texts are recorded against the control that opens it.
//!
//! This file is the model half: plain data and a pure query, testable with no
//! widget. Where a hit *is* on its page, and how the reader is taken there, is
//! [`Anchor`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use teksilo::i18n::LocalizedString;
use teksilo::prelude::*;
use teksilo::text_document::matching::{FoldLocale, FoldSpec, FoldedText, MatchOptions};
use teksilo::widgets::tooltip::TooltipContent;

use super::anchor::Anchor;
use super::nav::{Pane, Root, all_panes, ancestors_of};
use super::section_title;

/// What a recorded text is, on its page. **The order is the ranking**: a page
/// named by the query comes before a setting named by it, which comes before a
/// setting that merely explains itself with the word.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) enum Kind {
    /// A page's own name.
    Page,
    /// The label beside a control.
    Field,
    /// A group heading.
    Group,
    /// Something the page does when asked: a button, a link, a menu row.
    Action,
    /// One of the application's own named things a page lists and a field of
    /// that page brings up: a command on the Keymap page.
    Item,
    /// One of the values a control offers: a segment, a combo item, a radio.
    Choice,
    /// A sentence that explains: a hint under a field, a tooltip, a page's
    /// one-line description.
    Help,
    /// Words that are written nowhere: what a writer calls the thing. Found
    /// last, and never quoted.
    Alias,
}

/// What the tooltip registered under `key` says: its short text, then the
/// longer one behind "more". A widget shown a registry tooltip is handed the key
/// and looks the same entry up, so these are the sentences it shows.
fn concept_texts(key: &str) -> Vec<LocalizedString> {
    crate::tooltip_registry::writing_model_tooltips()
        .into_iter()
        .filter(|tip| tip.key == key)
        .flat_map(|tip| std::iter::once(tip.text).chain(tip.more))
        .collect()
}

/// How good a match is, best first: what the text is, how many of the words
/// were found only around it, where the match falls in it, the page's place in
/// the tree, the order of recording.
type Rank = (Kind, usize, u8, usize, usize);

/// One searchable text.
struct Entry {
    pane: Pane,
    kind: Kind,
    text: LocalizedString,
    /// The setting this text belongs to, when it is not itself that setting's
    /// name: the field a tooltip explains, the page a description is of. A hit
    /// is titled by its owner, with the text shown under it.
    owner: Option<LocalizedString>,
    /// The group heading the setting sits under, if any.
    group: Option<LocalizedString>,
    anchor: Option<Anchor>,
    /// What brings the text up on its page, for one that is not simply there.
    bring: Option<Bring>,
}

/// What a hit does on its page before the reader is put at its anchor: fill the
/// page's own filter with the name found, say.
#[derive(Clone)]
pub(crate) struct Bring(Rc<dyn Fn()>);

impl Bring {
    pub(crate) fn run(&self) {
        (self.0)();
    }
}

impl std::fmt::Debug for Bring {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Bring")
    }
}

/// Where a page is, for a hit's second line and for ties in the ranking.
struct Place {
    /// Position in the tree, top to bottom.
    ordinal: usize,
    label: LocalizedString,
    /// The page's ancestors' labels, outermost first.
    trail: Vec<LocalizedString>,
}

/// One answer to a query, ready to print.
#[derive(Clone, Debug)]
pub(crate) struct Hit {
    pub(crate) pane: Pane,
    /// The setting (or page, or heading) found.
    pub(crate) title: String,
    /// Where it is: "Editor › Focus · Scrolling". Empty for a root page.
    pub(crate) path: String,
    /// The matched sentence, when the match is in a text that explains the
    /// setting and not in its name.
    pub(crate) snippet: Option<String>,
    /// Where on the page, if the page said. `None` lands on the page itself.
    pub(crate) anchor: Option<Anchor>,
    /// What to do on the page first. See [`Bring`].
    pub(crate) bring: Option<Bring>,
}

impl PartialEq for Hit {
    /// Two hits are the same row when they print the same and lead to the same
    /// page: the anchor is where the row *goes*, not what it *is*.
    fn eq(&self, other: &Self) -> bool {
        self.pane == other.pane
            && self.title == other.title
            && self.path == other.path
            && self.snippet == other.snippet
    }
}

/// An entry resolved in the current language and folded once, so a keystroke
/// scans it and does not fold it again.
struct Row {
    /// Index into the entries, for the anchor and the kind.
    entry: usize,
    own: FoldedText,
    /// Everything around the text that a second word may name: its owner, its
    /// group, its page and the page's ancestors.
    around: FoldedText,
    title: String,
    path: String,
    /// The group heading, resolved: with the pane and the title it says which
    /// setting a row is, so two texts of one setting give one row.
    group: String,
}

/// The rows, and what they were resolved under.
struct Resolved {
    /// The language version and the number of entries the rows were made from.
    stamp: (u64, usize),
    rows: Vec<Row>,
}

struct Inner {
    entries: RefCell<Vec<Entry>>,
    places: HashMap<Pane, Place>,
    resolved: RefCell<Option<Resolved>>,
}

/// Every searchable text of the settings window. A cheap handle: clone it.
#[derive(Clone)]
pub(crate) struct SearchIndex(Rc<Inner>);

impl std::fmt::Debug for SearchIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SearchIndex")
            .field("entries", &self.0.entries.borrow().len())
            .finish()
    }
}

impl SearchIndex {
    /// The index of a window showing `spec`, holding each page's name and
    /// description. The pages add their own texts as they are built.
    ///
    /// Off the same spec the tree is built from, so a page that is not in the
    /// tree this time (a Work page with nothing open) is not found either.
    pub(crate) fn new(spec: &[Root], work_title: &str) -> Self {
        let label_of = |pane: Pane| match pane {
            Pane::Section(sec) => section_title(sec, work_title),
            other => other.label(),
        };
        let mut places = HashMap::new();
        let mut entries = Vec::new();
        for (ordinal, pane) in all_panes(spec).into_iter().enumerate() {
            let label = label_of(pane);
            places.insert(
                pane,
                Place {
                    ordinal,
                    label: label.clone(),
                    trail: ancestors_of(spec, pane).into_iter().map(label_of).collect(),
                },
            );
            entries.push(Entry {
                pane,
                kind: Kind::Page,
                text: label.clone(),
                owner: None,
                group: None,
                anchor: None,
                bring: None,
            });
            if let Some(description) = pane.description() {
                entries.push(Entry {
                    pane,
                    kind: Kind::Help,
                    text: description,
                    owner: Some(label.clone()),
                    group: None,
                    anchor: None,
                    bring: None,
                });
            }
            if let Some(words) = pane.search_words() {
                entries.push(Entry {
                    pane,
                    kind: Kind::Alias,
                    text: words,
                    owner: Some(label),
                    group: None,
                    anchor: None,
                    bring: None,
                });
            }
        }
        Self(Rc::new(Inner {
            entries: RefCell::new(entries),
            places,
            resolved: RefCell::new(None),
        }))
    }

    /// An index of nothing, for a page built where there is no window to search
    /// (a headless test, the distraction-free strip's own form).
    pub(crate) fn detached() -> Self {
        Self::new(&[], "")
    }

    /// The writer for one page's texts.
    pub(crate) fn page(&self, pane: Pane) -> PageIndex {
        PageIndex {
            index: self.clone(),
            pane,
        }
    }

    fn push(&self, entry: Entry) {
        self.0.entries.borrow_mut().push(entry);
    }

    /// How text folds for a search in the interface's language: case and
    /// diacritics folded, the way that language folds them (a Turkish interface
    /// keeps its dotted and dotless i apart).
    ///
    /// `text_document`'s matcher, the one the project-wide search and the
    /// editor's Find use, so the three boxes agree on what a match is.
    fn fold_spec() -> FoldSpec {
        MatchOptions {
            case_sensitive: false,
            diacritic_sensitive: false,
            whole_word: false,
            locale: teksilo::i18n::current_locale()
                .map(|sig| FoldLocale::from_tag(&sig.get().to_string()))
                .unwrap_or_default(),
        }
        .fold_spec()
    }

    /// Resolve and fold every entry, unless that was already done for this
    /// language and this many entries.
    ///
    /// Resolved here and not when an entry is recorded, because the language can
    /// change with the window open: it is changed from a page of this window.
    fn refresh(&self) {
        let stamp = (
            teksilo::i18n::current_version_signal().map_or(0, |version| version.get()),
            self.0.entries.borrow().len(),
        );
        if self
            .0
            .resolved
            .borrow()
            .as_ref()
            .is_some_and(|resolved| resolved.stamp == stamp)
        {
            return;
        }
        let spec = Self::fold_spec();
        let entries = self.0.entries.borrow();
        let rows = entries
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| {
                let place = self.0.places.get(&entry.pane)?;
                let text = entry.text.resolve_now();
                if text.trim().is_empty() {
                    return None;
                }
                let owner = entry.owner.as_ref().map(LocalizedString::resolve_now);
                let group = entry.group.as_ref().map(LocalizedString::resolve_now);
                let page = place.label.resolve_now();
                let trail: Vec<String> = place
                    .trail
                    .iter()
                    .map(LocalizedString::resolve_now)
                    .collect();

                let mut around = String::new();
                for part in owner
                    .iter()
                    .chain(group.iter())
                    .chain(std::iter::once(&page))
                    .chain(trail.iter())
                {
                    around.push_str(part);
                    around.push('\n');
                }

                // A page is placed by its ancestors alone: its own name is the
                // row's title already. So is what is said about the page as a
                // whole, which is listed under the page's name.
                let mut steps = trail;
                if entry.kind != Kind::Page && owner.as_ref() != Some(&page) {
                    steps.push(page);
                }
                let mut path = steps.into_iter().reduce(|parent, page| {
                    tr!(settings_search_path(parent = parent, page = page)).resolve_now()
                });
                if let Some(group) = &group
                    && entry.kind != Kind::Group
                {
                    path = Some(match path {
                        Some(page) => tr!(settings_search_path_group(
                            page = page,
                            group = group.clone()
                        ))
                        .resolve_now(),
                        None => group.clone(),
                    });
                }

                Some(Row {
                    entry: i,
                    own: FoldedText::new(&text, &spec),
                    around: FoldedText::new(&around, &spec),
                    title: owner.unwrap_or(text),
                    path: path.unwrap_or_default(),
                    group: group.unwrap_or_default(),
                })
            })
            .collect();
        *self.0.resolved.borrow_mut() = Some(Resolved { stamp, rows });
    }

    /// Every text recorded, with the page it is on and what it is there: what a
    /// test compares the mounted pages against.
    #[cfg(test)]
    pub(crate) fn recorded(&self) -> Vec<(Pane, Kind, String)> {
        self.0
            .entries
            .borrow()
            .iter()
            .map(|entry| (entry.pane, entry.kind, entry.text.resolve_now()))
            .collect()
    }

    /// Every recorded text that leads somewhere on its page, with the anchor a
    /// hit on it arrives at: what a test checks is there once the page is shown.
    #[cfg(test)]
    pub(crate) fn recorded_anchors(&self) -> Vec<(Pane, Kind, String, Anchor)> {
        self.0
            .entries
            .borrow()
            .iter()
            .filter_map(|entry| {
                let anchor = entry.anchor.clone()?;
                Some((entry.pane, entry.kind, entry.text.resolve_now(), anchor))
            })
            .collect()
    }

    /// Everything `query` finds, best first.
    ///
    /// **Every word must be found, and at least one in the text itself.** The
    /// others may be in what is around it (its setting, its group, its page, the
    /// page's ancestors), which is what makes "scene typeface" find the Typeface
    /// of the Scene page among the six pages that have one. Without the second
    /// half of the rule, naming a page would list every text on it.
    ///
    /// Ranked by what the text is ([`Kind`]), then by how many of the words it
    /// holds itself ("line s" puts Line spacing before Line height, though the
    /// page's name gives both their "s"), then by where the word falls in it (at
    /// its start, at the start of a word, inside one), then in the order of the
    /// tree. One row per setting: a field found by its label and again by
    /// its tooltip is listed once, by the better of the two.
    pub(crate) fn search(&self, query: &str) -> Vec<Hit> {
        let words: Vec<&str> = query.split_whitespace().collect();
        if words.is_empty() {
            return Vec::new();
        }
        self.refresh();
        let resolved = self.0.resolved.borrow();
        let Some(resolved) = resolved.as_ref() else {
            return Vec::new();
        };
        let entries = self.0.entries.borrow();

        // (kind, words found only around it, quality, tree position, record
        // order) → the row and where in its own text the best match begins.
        let mut found: Vec<(Rank, &Row, usize)> = Vec::new();
        for row in &resolved.rows {
            let Some(entry) = entries.get(row.entry) else {
                continue;
            };
            let mut best: Option<(u8, usize)> = None;
            let mut all = true;
            let mut outside = 0;
            for word in &words {
                let own = row.own.find_all(word, false);
                if let Some(first) = own.first() {
                    let quality = match first.char_start {
                        0 => 0,
                        start if begins_a_word(row.own.source(), start) => 1,
                        _ => 2,
                    };
                    if best.is_none_or(|(q, _)| quality < q) {
                        best = Some((quality, first.char_start));
                    }
                } else if row.around.find_all(word, false).is_empty() {
                    all = false;
                    break;
                } else {
                    outside += 1;
                }
            }
            let (Some((quality, at)), true) = (best, all) else {
                continue;
            };
            let ordinal = self
                .0
                .places
                .get(&entry.pane)
                .map_or(usize::MAX, |place| place.ordinal);
            found.push(((entry.kind, outside, quality, ordinal, row.entry), row, at));
        }
        found.sort_by_key(|(key, ..)| *key);

        let mut seen: Vec<(Pane, &str, &str)> = Vec::new();
        let mut hits = Vec::new();
        for (_, row, at) in found {
            let Some(entry) = entries.get(row.entry) else {
                continue;
            };
            let identity = (entry.pane, row.title.as_str(), row.group.as_str());
            if seen.contains(&identity) {
                continue;
            }
            seen.push(identity);
            let explains = entry.owner.is_some() && matches!(entry.kind, Kind::Choice | Kind::Help);
            hits.push(Hit {
                pane: entry.pane,
                title: row.title.clone(),
                path: row.path.clone(),
                snippet: explains.then(|| excerpt(row.own.source(), at)),
                anchor: entry.anchor.clone(),
                bring: entry.bring.clone(),
            });
        }
        hits
    }
}

/// Whether the char at `start` begins a word of `text`: the char before it is
/// not a letter or a digit.
fn begins_a_word(text: &str, start: usize) -> bool {
    start == 0
        || text
            .chars()
            .nth(start - 1)
            .is_none_or(|before| !before.is_alphanumeric())
}

/// How far into a sentence a match may be before the sentence is cut to show it.
const EXCERPT_LEAD: usize = 36;

/// `text`, cut at its start if the match at char `at` is too far in to be seen
/// on a row that ends in an ellipsis: a tooltip is a sentence or three, and the
/// word that was typed may be in the last one.
///
/// Cut at a space, never inside a word.
fn excerpt(text: &str, at: usize) -> String {
    if at <= EXCERPT_LEAD {
        return text.to_string();
    }
    let from = at - EXCERPT_LEAD / 2;
    let chars: Vec<char> = text.chars().collect();
    let start = (from..at)
        .find(|i| chars.get(*i).is_some_and(|c| c.is_whitespace()))
        .map_or(at, |space| space + 1);
    let tail: String = chars.iter().skip(start).collect();
    format!("…{tail}")
}

// ── Recording ────────────────────────────────────────────────────────────────

/// Records one page's texts. Got from [`Crumbs::index`](super::Crumbs::index) by
/// a page that prints its own breadcrumb, or handed over by `content::build`.
#[derive(Clone, Debug)]
pub struct PageIndex {
    index: SearchIndex,
    pane: Pane,
}

impl PageIndex {
    /// A writer that records nowhere anyone searches. See
    /// [`SearchIndex::detached`].
    pub(crate) fn detached(pane: Pane) -> Self {
        SearchIndex::detached().page(pane)
    }

    /// A group heading of this page.
    pub fn group(&self, text: LocalizedString) -> Group {
        let anchor = Anchor::new();
        self.index.push(Entry {
            pane: self.pane,
            kind: Kind::Group,
            text: text.clone(),
            owner: None,
            group: None,
            anchor: Some(anchor.clone()),
            bring: None,
        });
        Group {
            page: self.clone(),
            text,
            anchor,
        }
    }

    /// A setting of this page that sits under no heading.
    pub fn setting(&self, label: LocalizedString) -> Setting {
        self.setting_in(None, Kind::Field, label)
    }

    /// Something this page does when asked, under no heading: a button, a link.
    /// Handled as a setting is, its label being the button's own text.
    pub fn action(&self, label: LocalizedString) -> Setting {
        self.setting_in(None, Kind::Action, label)
    }

    /// A tooltip from the registry (`tooltip_registry::CONCEPT_*` and the like),
    /// shown by key: what it says is recorded as an explanation of the page.
    /// Returns the key, for the widget that shows it.
    pub fn concept(&self, key: &'static str) -> &'static str {
        for text in concept_texts(key) {
            self.note(text);
        }
        key
    }

    /// A sentence about the page as a whole. Returns the text, to be shown.
    pub fn note(&self, text: LocalizedString) -> LocalizedString {
        let owner = self
            .index
            .0
            .places
            .get(&self.pane)
            .map(|place| place.label.clone());
        self.index.push(Entry {
            pane: self.pane,
            kind: Kind::Help,
            text: text.clone(),
            owner,
            group: None,
            anchor: None,
            bring: None,
        });
        text
    }

    /// Record an action of every row of a list, placed at `place`: where the
    /// list is, not where one of its rows is.
    fn row_action(
        &self,
        label: LocalizedString,
        group: Option<LocalizedString>,
        place: &Anchor,
    ) -> RowAction {
        self.index.push(Entry {
            pane: self.pane,
            kind: Kind::Action,
            text: label.clone(),
            owner: None,
            group: group.clone(),
            anchor: Some(place.clone()),
            bring: None,
        });
        RowAction(Setting {
            page: self.clone(),
            label,
            group,
            anchor: place.clone(),
        })
    }

    /// A place for the sentence the page shows instead of a part that is not
    /// there. See [`Fallback`].
    pub fn fallback(&self) -> Fallback {
        Fallback(Anchor::new())
    }

    fn setting_in(&self, group: Option<&Group>, kind: Kind, label: LocalizedString) -> Setting {
        let anchor = Anchor::new();
        if let Some(group) = group {
            anchor.leads(&group.anchor);
            // In the same part of the page as its heading.
            if let Some(show) = group.anchor.shower() {
                anchor.shown_by(show);
            }
            if let Some(instead) = group.anchor.instead() {
                anchor.or_at(&instead);
            }
        }
        self.index.push(Entry {
            pane: self.pane,
            kind,
            text: label.clone(),
            owner: None,
            group: group.map(|g| g.text.clone()),
            anchor: Some(anchor.clone()),
            bring: None,
        });
        Setting {
            page: self.clone(),
            label,
            group: group.map(|g| g.text.clone()),
            anchor,
        }
    }
}

/// The sentence a page shows in the place of a part that is not there: "Select
/// a style to edit it", under a list with nothing chosen.
///
/// The fields of that part are recorded all the same, so they are found. A hit
/// on one, while the part is not there, arrives at this sentence instead of at
/// the top of the page: it says what to do to get to the field. Wrap the
/// sentence in [`Fallback::mark`], and name the fallback on each heading of the
/// part with [`Group::or_at`].
#[derive(Clone, Debug)]
pub struct Fallback(Anchor);

impl Fallback {
    pub(crate) fn anchor(&self) -> &Anchor {
        &self.0
    }
}

/// Something every row of a list offers: its own "Duplicate" or "Delete"
/// button, built once per row.
///
/// Found by its name like any action, but no one row is the place to go: a hit
/// arrives at the heading or the field the list stands under, and the reader
/// chooses the row. Sending the keyboard to one row's button would be a guess,
/// and a guess that leaves "Delete" one key away from a row nobody chose. So a
/// row action has no `control`: **its buttons are built bare.**
#[derive(Clone, Debug)]
pub struct RowAction(Setting);

impl RowAction {
    /// The label's text, as recorded.
    pub fn text(&self) -> LocalizedString {
        self.0.text()
    }

    /// One of the values the action offers. See [`Setting::choice`].
    pub fn choice(&self, text: LocalizedString) -> LocalizedString {
        self.0.choice(text)
    }

    /// A sentence about the action. See [`Setting::note`].
    pub fn note(&self, text: LocalizedString) -> LocalizedString {
        self.0.note(text)
    }
}

/// A group heading, and the way to say which settings are under it.
#[derive(Clone, Debug)]
pub struct Group {
    page: PageIndex,
    text: LocalizedString,
    anchor: Anchor,
}

impl Group {
    /// The heading's text, as recorded.
    pub fn text(&self) -> LocalizedString {
        self.text.clone()
    }

    /// Where the heading is on its page.
    pub(crate) fn anchor(&self) -> &Anchor {
        &self.anchor
    }

    /// Say what shows the part of the page this heading and its settings are
    /// in, for a part that is not simply there (the second tab of an editor):
    /// a hit on any of them runs `show` first, and arrives once the part is
    /// built. **Call it before recording the settings under the heading**:
    /// each takes it from the heading as it is recorded.
    pub fn shown_by(&self, show: impl Fn() + 'static) {
        self.anchor.shown_by(Rc::new(show));
    }

    /// Say which sentence stands in the place of this heading and its settings
    /// while their part of the page is not there. **Call it before recording
    /// the settings under the heading**, like [`shown_by`](Self::shown_by).
    pub fn or_at(&self, fallback: &Fallback) {
        self.anchor.or_at(fallback.anchor());
    }

    /// A setting under this heading.
    pub fn setting(&self, label: LocalizedString) -> Setting {
        self.page.setting_in(Some(self), Kind::Field, label)
    }

    /// Something the page does when asked, under this heading. See
    /// [`PageIndex::action`].
    pub fn action(&self, label: LocalizedString) -> Setting {
        self.page.setting_in(Some(self), Kind::Action, label)
    }

    /// Something every row of the list under this heading offers (the "Delete"
    /// button of each row). See [`RowAction`].
    pub fn row_action(&self, label: LocalizedString) -> RowAction {
        self.page
            .row_action(label, Some(self.text.clone()), &self.anchor)
    }

    /// A tooltip from the registry (`tooltip_registry::CONCEPT_*` and the like),
    /// shown by key: what it says is recorded as an explanation of the group.
    /// Returns the key, for the widget that shows it.
    pub fn concept(&self, key: &'static str) -> &'static str {
        for text in concept_texts(key) {
            self.note(text);
        }
        key
    }

    /// One of the values offered straight under the heading, by a control that
    /// has no label of its own (a column of radio buttons, say): the heading is
    /// its label. Returns the text, to be shown. Wrap the control in
    /// [`Group::control`], so a hit puts the keyboard in it.
    pub fn choice(&self, text: LocalizedString) -> LocalizedString {
        self.page.index.push(Entry {
            pane: self.page.pane,
            kind: Kind::Choice,
            text: text.clone(),
            owner: Some(self.text.clone()),
            group: None,
            anchor: Some(self.anchor.clone()),
            bring: None,
        });
        text
    }

    /// A rich tooltip under this heading, its text recorded as an explanation.
    pub fn tip(&self, key: &'static str, text: LocalizedString) -> TooltipContent {
        TooltipContent::new(key, self.note(text))
    }

    /// A sentence about the group as a whole. Returns the text, to be shown.
    pub fn note(&self, text: LocalizedString) -> LocalizedString {
        self.page.index.push(Entry {
            pane: self.page.pane,
            kind: Kind::Help,
            text: text.clone(),
            owner: Some(self.text.clone()),
            group: None,
            anchor: Some(self.anchor.clone()),
            bring: None,
        });
        text
    }
}

/// One setting: its label, and the way to record what else says something about
/// it. **Every text is recorded against the setting by name**, never against
/// "the setting recorded last": a page builds its controls where it likes, often
/// well before the form that holds their labels.
#[derive(Clone, Debug)]
pub struct Setting {
    page: PageIndex,
    label: LocalizedString,
    group: Option<LocalizedString>,
    anchor: Anchor,
}

impl Setting {
    /// The label's text, as recorded.
    pub fn text(&self) -> LocalizedString {
        self.label.clone()
    }

    /// Where the setting is on its page.
    pub(crate) fn anchor(&self) -> &Anchor {
        &self.anchor
    }

    fn record(&self, kind: Kind, text: &LocalizedString) {
        self.page.index.push(Entry {
            pane: self.page.pane,
            kind,
            text: text.clone(),
            owner: Some(self.label.clone()),
            group: self.group.clone(),
            anchor: Some(self.anchor.clone()),
            bring: None,
        });
    }

    /// Say what shows the part of the page this setting is in, when the part
    /// has no heading to say it for all its settings (a tab of a tab widget):
    /// a hit on it runs `show` first. See [`Group::shown_by`].
    pub fn shown_by(&self, show: impl Fn() + 'static) {
        self.anchor.shown_by(Rc::new(show));
    }

    /// Something every row of the list this setting stands over offers (the
    /// list a filter field narrows, say). See [`RowAction`].
    pub fn row_action(&self, label: LocalizedString) -> RowAction {
        self.page
            .row_action(label, self.group.clone(), &self.anchor)
    }

    /// One of the application's own named things that this field brings up on
    /// the page (a command, in the Keymap's filter): found by its name, titled
    /// by it, and `bring` is run on arrival, before the keyboard is put in the
    /// field. Not for what the writer made: see the rule on run-time data.
    pub fn item(&self, text: LocalizedString, bring: impl Fn() + 'static) {
        self.page.index.push(Entry {
            pane: self.page.pane,
            kind: Kind::Item,
            text,
            owner: None,
            group: self.group.clone(),
            anchor: Some(self.anchor.clone()),
            bring: Some(Bring(Rc::new(bring))),
        });
    }

    /// One of the values the setting offers. Returns the text, to be shown.
    pub fn choice(&self, text: LocalizedString) -> LocalizedString {
        self.record(Kind::Choice, &text);
        text
    }

    /// Every value the setting offers, for a control that is handed its values
    /// as a list and shows them only once it is opened (a combo box).
    pub fn choices(&self, texts: impl IntoIterator<Item = LocalizedString>) {
        for text in texts {
            self.record(Kind::Choice, &text);
        }
    }

    /// Words that lead to the setting though it shows none of them, separated
    /// by commas ("font" for Typeface). Never displayed.
    pub fn also(&self, words: LocalizedString) {
        self.record(Kind::Alias, &words);
    }

    /// A sentence explaining the setting. Returns the text, to be shown.
    pub fn note(&self, text: LocalizedString) -> LocalizedString {
        self.record(Kind::Help, &text);
        text
    }

    /// A tooltip from the registry (`tooltip_registry::CONCEPT_*` and the like),
    /// shown by key: what it says is recorded as an explanation of the setting.
    /// Returns the key, for the widget that shows it.
    pub fn concept(&self, key: &'static str) -> &'static str {
        for text in concept_texts(key) {
            self.note(text);
        }
        key
    }

    /// The setting's rich tooltip, its text recorded as an explanation.
    pub fn tip(&self, key: &'static str, text: LocalizedString) -> TooltipContent {
        TooltipContent::new(key, self.note(text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::nav::{GroupKind, Sec, tree_spec};

    /// The tree with everything switched on: a project open, one extension page.
    fn full_spec() -> Vec<Root> {
        tree_spec(true, &["t.search.page"])
    }

    fn titles(hits: &[Hit]) -> Vec<&str> {
        hits.iter().map(|hit| hit.title.as_str()).collect()
    }

    /// An index over the real tree, with a Focus page like the real one.
    fn index_with_focus() -> SearchIndex {
        let index = SearchIndex::new(&full_spec(), "Starforgers");
        let page = index.page(Pane::Focus);
        let scrolling = page.group(lit!("Scrolling".to_string()));
        let typewriter = scrolling.setting(lit!("Typewriter scrolling".to_string()));
        typewriter.note(lit!(
            "Keeps the line you are writing at one height of the window, so your eyes stay put."
                .to_string()
        ));
        let position = scrolling.setting(lit!("Pinned line".to_string()));
        position.choice(lit!("Top third".to_string()));
        position.choice(lit!("Middle".to_string()));
        index
    }

    /// **Every page in the tree can be found by typing its name.**
    ///
    /// The guard the hand-written list had, kept: it walks the same `all_panes`
    /// the tree is asserted against, so a page added to the spec is found
    /// without anything being added here.
    #[test]
    fn every_page_in_the_tree_is_found_by_its_name() {
        let spec = full_spec();
        let index = SearchIndex::new(&spec, "Starforgers");
        for pane in all_panes(&spec) {
            let name = match pane {
                Pane::Section(sec) => section_title(sec, "Starforgers").resolve_now(),
                other => other.label().resolve_now(),
            };
            let hits = index.search(&name);
            assert!(
                hits.iter().any(|hit| hit.pane == pane && hit.title == name),
                "'{}' has a row in the settings tree and typing its name ({name:?}) does not \
                 find it",
                pane.id()
            );
        }
    }

    /// **With no project open, the project's pages are not found.** The tree
    /// does not show them either.
    #[test]
    fn a_page_the_tree_does_not_place_is_not_found() {
        let index = SearchIndex::new(&tree_spec(false, &[]), "");
        let name = Pane::WorkTags.label().resolve_now();
        assert!(
            index
                .search(&name)
                .iter()
                .all(|hit| hit.pane != Pane::WorkTags),
            "the tag palette is a page of the open project and nothing is open"
        );
        // …and a page recording into an index that does not place it stays out.
        index
            .page(Pane::WorkTags)
            .setting(lit!("Zebra".to_string()));
        assert!(index.search("zebra").is_empty());
    }

    /// **A setting is found by its label, and says where it is.**
    #[test]
    fn a_setting_is_found_by_its_label_and_placed() {
        // The page's own description speaks of it too, and comes after.
        let hits = index_with_focus().search("typewriter");
        assert_eq!(titles(&hits).first(), Some(&"Typewriter scrolling"));
        let hit = &hits[0];
        assert_eq!(hit.pane, Pane::Focus);
        let editor = Sec::Editor.label().resolve_now();
        let focus = Pane::Focus.label().resolve_now();
        assert!(
            hit.path.contains(&editor)
                && hit.path.contains(&focus)
                && hit.path.contains("Scrolling"),
            "the row must say the section, the page and the group, got {:?}",
            hit.path
        );
        assert!(
            hit.snippet.is_none(),
            "found by its own name, nothing to quote"
        );
        assert!(hit.anchor.is_some());
    }

    /// **A setting is found by what its tooltip says**, titled by its label,
    /// with the sentence shown.
    #[test]
    fn a_setting_is_found_by_its_explanation() {
        let hits = index_with_focus().search("eyes");
        assert_eq!(titles(&hits), vec!["Typewriter scrolling"]);
        let snippet = hits[0].snippet.as_deref().unwrap_or_default();
        assert!(snippet.contains("eyes"), "got {snippet:?}");
        assert!(
            snippet.starts_with('…'),
            "the word is far into the sentence, so the sentence is cut to show it: {snippet:?}"
        );
    }

    /// **A setting is found by one of its values.**
    #[test]
    fn a_setting_is_found_by_a_choice() {
        let hits = index_with_focus().search("middle");
        assert_eq!(titles(&hits), vec!["Pinned line"]);
        assert_eq!(hits[0].snippet.as_deref(), Some("Middle"));
    }

    /// **One row per setting**, by the best of its texts: the label and the
    /// tooltip of the same field both hold the word.
    #[test]
    fn a_setting_found_twice_is_listed_once() {
        let index = SearchIndex::new(&full_spec(), "Starforgers");
        let setting = index
            .page(Pane::Focus)
            .setting(lit!("Fade the rest".to_string()));
        setting.note(lit!(
            "How far to fade the text you are not writing.".to_string()
        ));
        let hits = index.search("fade");
        assert_eq!(titles(&hits), vec!["Fade the rest"]);
        assert!(hits[0].snippet.is_none(), "the label is the better match");
    }

    /// **A second word may name the page**, which is how one field among six
    /// alike is reached. The hand-written list did this with a row per page
    /// ("Scene — Typeface"); here it is the rule.
    #[test]
    fn a_second_word_narrows_to_a_page() {
        let index = SearchIndex::new(&full_spec(), "Starforgers");
        for pane in [Pane::SceneTypography, Pane::NotesTypography] {
            index.page(pane).setting(lit!("Quillface".to_string()));
        }
        assert_eq!(index.search("quillface").len(), 2);

        let scene = Pane::SceneTypography.label().resolve_now();
        let hits = index.search(&format!("{scene} quillface"));
        assert_eq!(
            hits.iter().map(|hit| hit.pane).collect::<Vec<_>>(),
            vec![Pane::SceneTypography]
        );
    }

    /// **Naming a page does not list everything on it.** One word of the query
    /// has to be in the text itself.
    #[test]
    fn naming_a_page_alone_finds_the_page() {
        let focus = Pane::Focus.label().resolve_now();
        let hits = index_with_focus().search(&focus);
        assert!(
            hits.iter().all(|hit| hit.title != "Pinned line"),
            "a setting whose own text does not hold the word is not a match: {:?}",
            titles(&hits)
        );
        assert_eq!(hits[0].title, focus);
    }

    /// **A page comes before a setting, a setting before an explanation.**
    #[test]
    fn hits_are_ranked_by_what_was_found() {
        let index = SearchIndex::new(&full_spec(), "Starforgers");
        let page = index.page(Pane::Autosave);
        let explained = page.setting(lit!("Write to disk".to_string()));
        explained.note(lit!("Themes are not saved here.".to_string()));
        page.setting(lit!("Themes folder".to_string()));
        let themes = Pane::Themes.label().resolve_now();

        let hits = index.search("themes");
        let order = titles(&hits);
        // Each of the three has to be there: a row that is missing has no
        // place, and "no place" must not pass for "before the others".
        let at = |title: &str| {
            order
                .iter()
                .position(|t| *t == title)
                .unwrap_or_else(|| panic!("'{title}' is not among the results: {order:?}"))
        };
        assert!(
            at(&themes) < at("Themes folder") && at("Themes folder") < at("Write to disk"),
            "expected the page, then the field, then the explained one, got {order:?}"
        );
    }

    /// **Two settings of one page with the same name are two results when they
    /// are under different headings, and one when they are the same setting
    /// said twice.** The heading is what tells the reader which is which.
    #[test]
    fn same_named_settings_under_two_headings_are_both_listed() {
        let index = SearchIndex::new(&full_spec(), "Starforgers");
        let page = index.page(Pane::Autosave);
        let left = page.group(lit!("Left margin".to_string()));
        let right = page.group(lit!("Right margin".to_string()));
        left.setting(lit!("Quillwidth".to_string()));
        right.setting(lit!("Quillwidth".to_string()));
        // Said again under the same heading, by a row built twice, say.
        right.setting(lit!("Quillwidth".to_string()));

        let hits = index.search("quillwidth");
        assert_eq!(titles(&hits), vec!["Quillwidth", "Quillwidth"]);
        assert!(hits[0].path.contains("Left margin"), "{:?}", hits[0].path);
        assert!(hits[1].path.contains("Right margin"), "{:?}", hits[1].path);
    }

    /// **What every row of a list offers is found, and leads to the list, not
    /// to one row.** The hit carries the heading's own place.
    #[test]
    fn a_row_action_leads_to_its_list() {
        let index = SearchIndex::new(&full_spec(), "Starforgers");
        let page = index.page(Pane::Autosave);
        let quills = page.group(lit!("Quills".to_string()));
        let sharpen = quills.row_action(lit!("Sharpen quillon".to_string()));
        sharpen.note(lit!("Takes a whetstone.".to_string()));

        let hits = index.search("sharpen");
        assert_eq!(titles(&hits), vec!["Sharpen quillon"]);
        assert!(hits[0].path.contains("Quills"));
        // No widget is built here, so the two anchors can only be told to be
        // one by what is said to one showing on the other.
        let place = hits[0].anchor.clone().expect("a row action has a place");
        assert!(place.shower().is_none());
        quills.shown_by(|| {});
        assert!(place.shower().is_some(), "the place is the heading's own");
        assert_eq!(titles(&index.search("whetstone")), vec!["Sharpen quillon"]);
    }

    /// **A named thing a field brings up is found by its name, and going to it
    /// brings it up.** A command of the Keymap page: the hit is titled by the
    /// command, placed on the page, and carries what fills the page's filter.
    #[test]
    fn an_item_is_found_by_name_and_brought_up() {
        let index = SearchIndex::new(&full_spec(), "Starforgers");
        let filter = index
            .page(Pane::Keymap)
            .setting(lit!("Filter shortcuts".to_string()));
        let typed = Rc::new(RefCell::new(String::new()));
        let fill = typed.clone();
        filter.item(lit!("Zap the quillon".to_string()), move || {
            *fill.borrow_mut() = "Zap the quillon".to_string();
        });

        let hits = index.search("quillon");
        assert_eq!(titles(&hits), vec!["Zap the quillon"]);
        assert_eq!(hits[0].pane, Pane::Keymap);
        assert!(hits[0].snippet.is_none(), "its name is the row's title");
        assert!(hits[0].anchor.is_some(), "the keyboard goes to the filter");
        assert!(typed.borrow().is_empty(), "finding it does nothing yet");
        if let Some(bring) = &hits[0].bring {
            bring.run();
        }
        assert_eq!(*typed.borrow(), "Zap the quillon");
    }

    /// **The values of a control with no label are found under its heading.**
    #[test]
    fn a_headings_own_choice_is_found_under_the_heading() {
        let index = SearchIndex::new(&full_spec(), "Starforgers");
        let counting = index.page(Pane::Goals).group(lit!("Counting".to_string()));
        counting.choice(lit!("Split on quillmarks".to_string()));
        let hits = index.search("quillmarks");
        assert_eq!(titles(&hits), vec!["Counting"]);
        assert_eq!(hits[0].snippet.as_deref(), Some("Split on quillmarks"));
    }

    /// **A tooltip shown from the registry by key is found by what it says.**
    #[test]
    fn a_registry_tooltip_is_recorded_by_its_key() {
        let index = SearchIndex::new(&full_spec(), "Starforgers");
        let key = crate::tooltip_registry::CONCEPT_BACKUP;
        let said = concept_texts(key);
        assert!(!said.is_empty(), "the registry holds the backup concept");
        let group = index
            .page(Pane::Backup)
            .group(lit!("Quilltriggers".to_string()));
        assert_eq!(group.concept(key), key);
        let recorded = index.recorded();
        for text in said {
            let text = text.resolve_now();
            assert!(
                recorded.iter().any(|(pane, kind, t)| *pane == Pane::Backup
                    && *kind == Kind::Help
                    && *t == text),
                "the tooltip's text is not recorded: {text:?}"
            );
        }
    }

    /// **A word written nowhere still leads somewhere**: what a writer calls the
    /// thing. Found last, titled by the page or the setting, and never quoted:
    /// the list of words is not something to show.
    #[test]
    fn an_alias_leads_to_its_page_and_to_its_setting() {
        crate::test_support::with_real_messages(|| {
            let index = SearchIndex::new(&full_spec(), "Starforgers");
            let keymap = Pane::Keymap.label().resolve_now();
            let hits = index.search("hotkeys");
            assert_eq!(titles(&hits), vec![keymap.as_str()]);
            assert!(hits[0].snippet.is_none(), "the words are never shown");

            let typeface = index
                .page(Pane::SceneTypography)
                .setting(lit!("Typeface".to_string()));
            typeface.also(lit!("quillfont, glyph family".to_string()));
            typeface.note(lit!("The quillfont of the scene.".to_string()));
            let hits = index.search("quillfont");
            assert_eq!(titles(&hits), vec!["Typeface"]);
            assert!(
                hits[0].snippet.is_some(),
                "a sentence that says the word comes before the hidden words"
            );
        });
    }

    /// Every page with words of its own has them in this language: an alias
    /// message that resolved to its own key would be searched as that key.
    #[test]
    fn every_pages_alias_words_resolve() {
        crate::test_support::with_real_messages(|| {
            for pane in all_panes(&full_spec()) {
                if let Some(words) = pane.search_words() {
                    let words = words.resolve_now();
                    assert!(
                        !words.is_empty() && !words.starts_with("settings-also"),
                        "'{}' has no alias words: {words:?}",
                        pane.id()
                    );
                }
            }
        });
    }

    /// **Every language the app ships has every search string of its own.** A
    /// message missing from a locale resolves to its key, which would be shown
    /// (the result count) or searched (the alias words) as that key; and a
    /// Fluent syntax error drops a whole file without a word, which this is the
    /// first to notice for the keys it reads.
    #[test]
    fn every_shipped_language_has_the_search_strings() {
        for (locale, _) in crate::startup::app_locales() {
            crate::test_support::with_shipped_messages(locale, || {
                for pane in all_panes(&full_spec()) {
                    if let Some(words) = pane.search_words() {
                        let words = words.resolve_now();
                        assert!(
                            !words.trim().is_empty() && !words.contains("settings-also"),
                            "{locale}: no alias words for '{}': {words:?}",
                            pane.id()
                        );
                    }
                }
                let said = [
                    tr!(settings_search_results(count = 3_i64)).resolve_now(),
                    tr!(settings_search_none(query = "quill".to_string())).resolve_now(),
                    tr!(settings_search_path(
                        parent = "A".to_string(),
                        page = "B".to_string()
                    ))
                    .resolve_now(),
                    tr!(settings_search_path_group(
                        page = "A".to_string(),
                        group = "B".to_string()
                    ))
                    .resolve_now(),
                    tr!(settings_search_quote(
                        place = "A".to_string(),
                        text = "B".to_string()
                    ))
                    .resolve_now(),
                    tr!(settings_search_row(
                        name = "A".to_string(),
                        place = "B".to_string(),
                        position = 1_i64,
                        total = 3_i64
                    ))
                    .resolve_now(),
                    tr!(settings_search_row_bare(
                        name = "A".to_string(),
                        position = 1_i64,
                        total = 3_i64
                    ))
                    .resolve_now(),
                    tr!(settings_search_results_list()).resolve_now(),
                ];
                for line in said {
                    assert!(
                        !line.contains("settings-search") && !line.contains('{'),
                        "{locale}: a search string did not resolve: {line:?}"
                    );
                }
                assert!(
                    tr!(settings_search_none(query = "quill".to_string()))
                        .resolve_now()
                        .contains("quill"),
                    "{locale}: the empty-result line does not say what was typed"
                );
            });
        }
    }

    /// **A match at the start of a label comes before one inside it.**
    #[test]
    fn a_label_that_starts_with_the_word_comes_first() {
        let index = SearchIndex::new(&full_spec(), "Starforgers");
        let page = index.page(Pane::Focus);
        page.setting(lit!("Show the quill number".to_string()));
        page.setting(lit!("Underquill links".to_string()));
        page.setting(lit!("Quill height".to_string()));
        assert_eq!(
            titles(&index.search("quill")),
            vec!["Quill height", "Show the quill number", "Underquill links"]
        );
    }

    /// **A text that holds every word comes before one that borrows a word from
    /// its page.** "quill s" finds all three (the page's name has an "s" for the
    /// others) and leads with the one that has both.
    #[test]
    fn a_text_holding_every_word_comes_first() {
        let index = SearchIndex::new(&full_spec(), "Starforgers");
        let page = index.page(Pane::Focus);
        page.setting(lit!("Quill height".to_string()));
        page.setting(lit!("Quill width".to_string()));
        page.setting(lit!("Quill spacing".to_string()));
        assert_eq!(
            titles(&index.search("quill s")),
            vec!["Quill spacing", "Quill height", "Quill width"]
        );
    }

    /// **A query matches without its accents**, and whatever its case.
    #[test]
    fn a_query_finds_an_accented_label_without_the_accents() {
        let index = SearchIndex::new(&full_spec(), "Starforgers");
        index
            .page(Pane::Focus)
            .setting(lit!("Étiquettes".to_string()));
        assert_eq!(titles(&index.search("etiquettes")), vec!["Étiquettes"]);
        assert_eq!(titles(&index.search("ÉTIQ")), vec!["Étiquettes"]);
        assert!(index.search("statuts").is_empty());
    }

    /// **An empty query finds nothing**, and so does one of spaces.
    #[test]
    fn an_empty_query_finds_nothing() {
        let index = index_with_focus();
        assert!(index.search("").is_empty());
        assert!(index.search("   ").is_empty());
    }

    /// **A page's description is searched too**, and leads to the page.
    #[test]
    fn a_page_is_found_by_its_description() {
        let spec = full_spec();
        let index = SearchIndex::new(&spec, "Starforgers");
        let description = Pane::Autosave
            .description()
            .map(|d| d.resolve_now())
            .unwrap_or_default();
        let word = description
            .split_whitespace()
            .max_by_key(|word| word.chars().count())
            .unwrap_or_default()
            .trim_matches(|c: char| !c.is_alphanumeric());
        let hits = index.search(word);
        assert!(
            hits.iter().any(|hit| hit.pane == Pane::Autosave),
            "typing {word:?}, a word of the Autosave page's description, must find that page"
        );
    }

    /// **A group heading is found, and its page's nested ancestors are named.**
    #[test]
    fn a_page_in_a_group_names_both_ancestors() {
        let index = SearchIndex::new(&full_spec(), "Starforgers");
        index
            .page(Pane::SceneTypography)
            .group(lit!("Paragraphs".to_string()));
        let hits = index.search("paragraphs");
        assert_eq!(titles(&hits), vec!["Paragraphs"]);
        let editor = Sec::Editor.label().resolve_now();
        let typography = GroupKind::Typography.label().resolve_now();
        assert!(
            hits[0].path.contains(&editor) && hits[0].path.contains(&typography),
            "got {:?}",
            hits[0].path
        );
    }

    /// **A text recorded after a search is found by the next one**: the rows
    /// are resolved again when the entries have changed.
    #[test]
    fn a_text_recorded_after_a_search_is_found() {
        let index = index_with_focus();
        assert!(index.search("zebra").is_empty());
        index
            .page(Pane::Focus)
            .setting(lit!("Zebra stripes".to_string()));
        assert_eq!(titles(&index.search("zebra")), vec!["Zebra stripes"]);
    }

    #[test]
    fn an_excerpt_is_cut_at_a_space_before_the_match() {
        let text = "one two three four five six seven eight nine ten eleven twelve";
        let at = text.find("eleven").unwrap_or_default();
        let cut = excerpt(text, at);
        assert!(cut.starts_with('…') && cut.contains("eleven"), "{cut:?}");
        let after = cut.trim_start_matches('…');
        assert!(
            text.split_whitespace().any(|word| after.starts_with(word)),
            "the cut must fall between two words: {cut:?}"
        );
        assert_eq!(excerpt("short text", 6), "short text");
    }
}
