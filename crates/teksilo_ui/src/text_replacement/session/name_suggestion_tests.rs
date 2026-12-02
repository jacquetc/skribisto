// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Story bible names suggested while they are typed, against a live editor: the session
//! sets the suggestion, renews it, and writes the name on Tab, and the rules around it
//! leave the result alone.

use frontend::AppContext;
use skribisto_model::mentions::DiscoverableEntity;
use teksilo::canvas::Point;
use teksilo::core::event::{Key, Modifiers, PointerButton, WidgetEvent};
use teksilo::core::widget_tree::WidgetTree;
use teksilo::prelude::SizeProposal;
use teksilo::text_document::TextDocument;
use teksilo::widgets::rich_text::{EditorHandle, RichTextEditor};

use super::*;
use crate::app_ids::AppIds;
use crate::mentions::ItalicNamesSource;
use crate::models::TextReplacementRuleListModel;
use crate::singles::SingleWork;

fn entry(id: u64, title: &str, aliases: &[&str]) -> DiscoverableEntity {
    DiscoverableEntity {
        id,
        title: title.to_string(),
        aliases: aliases.iter().map(|a| a.to_string()).collect(),
    }
}

/// The story bible of these tests: the Nautilus is a ship, written in italics; Nemo and
/// Pierre Aronnax are people.
fn bible() -> ItalicNamesSource {
    ItalicNamesSource::fixed_table(
        &[
            entry(1, "Nautilus", &[]),
            entry(2, "Captain Nemo", &["Nemo"]),
            entry(3, "Pierre Aronnax", &[]),
        ],
        &[1],
    )
}

/// A focused live editor over an empty text, its session holding [`bible`] and the mock
/// lexicon (`btw` → `by the way`), wired as a writing surface wires it: typing reported,
/// Tab and Escape handed to the session.
struct Fixture {
    doc: TextDocument,
    handle: EditorHandle,
    session: Rc<TextReplacementSession>,
    tree: WidgetTree,
    id: teksilo::core::WidgetId,
    /// Whether the writer's setting is on, as the wiring reads it each frame.
    on: bool,
}

impl Fixture {
    fn new() -> Self {
        let ctx = Rc::new(AppContext::new());
        let work = SingleWork::new(ctx.clone());
        work.set_custom_replacement_rules_enabled(true);
        let ids = AppIds::new();
        let vm = TextReplacementRulesViewModel::new(
            TextReplacementRuleListModel::new(ctx, ids.clone()),
            work,
            ids,
        );
        let session = TextReplacementSession::new(vm);
        session.set_italic_names(bible());
        let doc = TextDocument::new();
        let editor =
            RichTextEditor::editor(doc.clone()).on_text_inserted(session.arrival_listener());
        let handle = editor.handle();
        let editor = {
            let weak = handle.downgrade();
            let accepting = Rc::downgrade(&session);
            let declining = Rc::downgrade(&session);
            let doc = doc.clone();
            editor
                .on_inline_suggestion_accepted(move |shown, _| {
                    if let (Some(h), Some(s)) = (weak.upgrade(), accepting.upgrade()) {
                        s.accept_name(&h, &doc, shown);
                    }
                })
                .on_inline_suggestion_dismissed(move |_, _| {
                    if let Some(s) = declining.upgrade() {
                        s.decline_name();
                    }
                })
        };
        let mut tree = WidgetTree::new();
        let id = tree.add(editor);
        tree.layout(SizeProposal::exact(600.0, 400.0));
        let _ = tree.render();
        // A whole click in the text: the editor takes the focus, as under the writer's hand.
        for event in [
            WidgetEvent::pointer_down(
                Point::new(20.0, 20.0),
                PointerButton::Primary,
                Modifiers::NONE,
            ),
            WidgetEvent::pointer_up(
                Point::new(20.0, 20.0),
                PointerButton::Primary,
                Modifiers::NONE,
            ),
        ] {
            tree.dispatch_event(event);
        }
        let mut fixture = Self {
            doc,
            handle,
            session,
            tree,
            id,
            on: true,
        };
        fixture.frame();
        fixture
    }

    /// One frame: the editor's (which takes in what was typed), the session's part as
    /// `wire_replacements` runs it, then layout and paint.
    fn frame(&mut self) {
        self.paint();
        self.session.tick(&self.handle, &self.doc);
        if self.on {
            self.session.suggest_name(&self.handle, &self.doc);
        }
        self.paint();
    }

    fn paint(&mut self) {
        self.tree.request_frame();
        self.tree
            .tick_animations(std::time::Duration::from_millis(16));
        self.tree.layout(SizeProposal::exact(600.0, 400.0));
        let _ = self.tree.render();
    }

    /// Type `s` at the keyboard, a key and a frame at a time.
    fn type_keys(&mut self, s: &str) {
        for c in s.chars() {
            self.tree.type_text(self.id, &c.to_string());
            self.frame();
        }
    }

    fn key(&mut self, key: Key) {
        self.tree.dispatch_event(WidgetEvent::KeyDown {
            key,
            modifiers: Modifiers::NONE,
            text: None,
        });
        self.frame();
    }

    /// What is shown after the caret, if anything.
    fn suggested(&self) -> Option<String> {
        self.handle
            .inline_suggestion()
            .map(|s| s.text().to_string())
    }

    fn text(&self) -> String {
        self.doc.to_plain_text().unwrap_or_default()
    }

    fn italic(&self, start: usize, end: usize) -> bool {
        range_is_italic(&self.doc, start, end)
    }
}

#[test]
fn typing_a_name_suggests_the_rest_and_renews_it_letter_by_letter() {
    let mut f = Fixture::new();
    f.type_keys("aboard the Na");
    assert_eq!(f.suggested(), None, "two letters are not enough");
    f.type_keys("u");
    assert_eq!(f.suggested().as_deref(), Some("tilus"));
    let first = f.handle.inline_suggestion().expect("set");
    assert!(first.is_italic(), "drawn as it will be written");
    f.type_keys("t");
    assert_eq!(f.suggested().as_deref(), Some("ilus"), "renewed");
    let renewed = f.handle.inline_suggestion().expect("set");
    assert_eq!(
        renewed.announcement(),
        first.announcement(),
        "the same sentence, which the editor does not speak twice"
    );
    f.type_keys("x");
    assert_eq!(
        f.suggested(),
        None,
        "no name starts so: the editor dropped it"
    );
}

/// Between the words of a name the suggestion stays: the space typed after "Pierre" is
/// the suggestion's next letter, and "Aronnax" is renewed after it.
#[test]
fn a_multi_word_name_stays_suggested_across_the_space() {
    let mut f = Fixture::new();
    f.type_keys("with Pierre");
    assert_eq!(f.suggested().as_deref(), Some(" Aronnax"));
    f.type_keys(" ");
    assert_eq!(f.suggested().as_deref(), Some("Aronnax"));
    f.type_keys("Ar");
    assert_eq!(f.suggested().as_deref(), Some("onnax"));
    f.type_keys("onnax");
    assert_eq!(f.suggested(), None, "the whole name is typed");
}

#[test]
fn the_announcement_names_the_whole_name() {
    let mut f = Fixture::new();
    f.type_keys("with Pierre");
    let shown = f.handle.inline_suggestion().expect("set");
    assert_eq!(shown.text(), " Aronnax");
    let expected: String = tr!(name_suggestion_announcement(name = "Pierre Aronnax")).into();
    assert_eq!(shown.announcement(), expected);
    assert!(shown.announcement().contains("Pierre Aronnax"));
}

#[test]
fn the_setting_off_suggests_nothing() {
    let mut f = Fixture::new();
    f.on = false;
    f.type_keys("aboard the Nau");
    assert_eq!(f.suggested(), None);
}

/// Pasted text is not the writer typing: nothing is suggested after it, and the next
/// typed letter is judged on its own.
#[test]
fn nothing_after_a_paste() {
    let mut f = Fixture::new();
    f.frame();
    f.handle
        .replace_range_from(0, 0, "aboard the Nau", EditSource::Clipboard);
    f.frame();
    assert_eq!(f.suggested(), None);
    f.type_keys("t");
    assert_eq!(
        f.suggested().as_deref(),
        Some("ilus"),
        "typing on after it is typing"
    );
}

/// Nor after an undo, which puts typed letters back with the caret after them.
#[test]
fn nothing_after_an_undo() {
    let mut f = Fixture::new();
    f.type_keys("aboard the Nau");
    f.type_keys(" ");
    f.handle.undo();
    f.frame();
    assert!(f.doc.can_redo());
    assert_eq!(f.suggested(), None);
}

#[test]
fn tab_writes_the_rest_of_the_name() {
    let mut f = Fixture::new();
    f.type_keys("with Pierre");
    f.key(Key::Tab);
    assert_eq!(f.text(), "with Pierre Aronnax");
    assert_eq!(f.handle.cursor_position(), 19, "the caret after the name");
    assert!(!f.italic(5, 19), "a person is not written in italics");
    assert_eq!(f.suggested(), None);
}

/// A name marked "Write in italics" comes out as the name picker writes it: the whole name
/// in italics, the letters typed before Tab included, and what is typed next upright.
#[test]
fn an_italic_name_is_written_whole_in_italics_and_what_follows_upright() {
    let mut f = Fixture::new();
    f.type_keys("aboard the Nau");
    f.key(Key::Tab);
    assert_eq!(f.text(), "aboard the Nautilus");
    assert!(f.italic(11, 19), "the whole name, Nau included");
    assert!(!f.italic(0, 11));
    f.type_keys(" at sea");
    assert_eq!(f.text(), "aboard the Nautilus at sea");
    assert!(!f.italic(19, 26), "what is typed next is upright");
    assert!(f.italic(11, 19), "and the name stays italic");
}

/// One Ctrl+Z takes back the accepted name and its italics, and leaves the letters as the
/// writer typed them.
#[test]
fn one_undo_gives_back_the_typed_letters() {
    let mut f = Fixture::new();
    f.type_keys("aboard the Nau");
    f.key(Key::Tab);
    assert_eq!(f.text(), "aboard the Nautilus");
    f.handle.undo();
    f.frame();
    assert_eq!(f.text(), "aboard the Nau");
    assert!(!f.italic(11, 14), "the typed letters are upright again");
    assert_eq!(f.handle.cursor_position(), 14);
}

/// A space right after Tab is typing like any other: the italics rule finds the name italic
/// already and leaves it, and the space is not mistaken for a paste, so a lexicon trigger
/// typed next still fires.
#[test]
fn a_space_typed_after_accepting_fires_nothing_wrong() {
    let mut f = Fixture::new();
    f.type_keys("aboard the Nau");
    f.key(Key::Tab);
    f.type_keys(" ");
    assert_eq!(f.text(), "aboard the Nautilus ");
    assert!(f.italic(11, 19));
    assert!(!f.italic(19, 20), "the space is upright");
    f.handle.undo();
    f.frame();
    assert!(
        f.italic(11, 19),
        "no second italics step was made for the rule to take back: {:?}",
        f.text()
    );
    f.type_keys(" btw ");
    assert!(
        f.text().ends_with("Nautilus by the way "),
        "typing after the accepted name is still typing: {:?}",
        f.text()
    );
}

/// Escape turns the suggestion down: none comes back while the writer goes on in that
/// word, and the next word gets them again.
#[test]
fn escape_suppresses_until_the_word_is_left() {
    let mut f = Fixture::new();
    f.type_keys("with Pierre");
    assert!(f.suggested().is_some());
    f.key(Key::Escape);
    assert_eq!(f.suggested(), None);
    assert_eq!(f.text(), "with Pierre", "Escape writes nothing");
    f.type_keys(" ");
    f.type_keys("then Nau");
    assert_eq!(
        f.suggested().as_deref(),
        Some("tilus"),
        "the space left the word: {:?}",
        f.text()
    );
    let mut g = Fixture::new();
    g.type_keys("the Nau");
    g.key(Key::Escape);
    g.type_keys("t");
    assert_eq!(g.suggested(), None, "still in the word: nothing");
    g.type_keys(" and Pierre");
    assert_eq!(
        g.suggested().as_deref(),
        Some(" Aronnax"),
        "a new word: suggestions again"
    );
}

/// Two panes on one text share the session: only the focused one suggests.
#[test]
fn not_in_the_unfocused_pane() {
    let mut f = Fixture::new();
    let other = RichTextEditor::editor(f.doc.clone());
    let idle = other.handle();
    f.tree.add(other);
    f.tree.layout(SizeProposal::exact(600.0, 400.0));
    idle.focused_signal().set(false);
    for c in "aboard the Nau".chars() {
        let at = f.handle.cursor_position();
        f.handle
            .replace_range_from(at, at, &c.to_string(), EditSource::Keyboard);
        // The idle pane first, as a frame may well order them.
        f.session.tick(&idle, &f.doc);
        f.session.suggest_name(&idle, &f.doc);
        f.frame();
    }
    assert_eq!(
        idle.inline_suggestion(),
        None,
        "the idle pane shows nothing"
    );
    assert_eq!(
        f.suggested().as_deref(),
        Some("tilus"),
        "the pane being typed in does"
    );
}
