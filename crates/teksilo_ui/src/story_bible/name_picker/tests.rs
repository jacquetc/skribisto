// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

use std::time::Duration;

use skribisto_model::mentions::{DiscoverableEntity, ItalicNames};
use teksilo::core::accesskit::Role;
use teksilo::core::widget_tree::WidgetTree;
use teksilo::text_document::TextDocument;
use teksilo::widgets::rich_text::RichTextEditor;
use teksilo::widgets::{Button, VStack};

use super::*;
use crate::test_support::with_real_messages;
use crate::text_replacement::session::range_is_italic;

fn entry(id: u64, title: &str, aliases: &[&str]) -> DiscoverableEntity {
    DiscoverableEntity {
        id,
        title: title.to_string(),
        aliases: aliases.iter().map(|a| a.to_string()).collect(),
    }
}

/// The Nautilus is a ship, written in italics; the two men are not.
fn table() -> Vec<DiscoverableEntity> {
    vec![
        entry(1, "Nautilus", &[]),
        entry(2, "Captain Nemo", &["Nemo"]),
        entry(3, "Pierre Aronnax", &["the professor"]),
    ]
}

fn italic() -> Rc<ItalicNames> {
    Rc::new(ItalicNames::new(&table(), &[1].into_iter().collect()))
}

/// A live editor over `text`, laid out in its own tree. The tree must be kept: it owns
/// the editor the handle reads.
struct Text {
    tree: WidgetTree,
    doc: TextDocument,
    handle: EditorHandle,
    id: WidgetId,
}

fn text(s: &str) -> Text {
    let doc = TextDocument::new();
    doc.set_plain_text(s).expect("plain text");
    let editor = RichTextEditor::editor(doc.clone());
    let handle = editor.handle();
    let mut tree = WidgetTree::new();
    let id = tree.add(editor);
    tree.layout(SizeProposal::exact(600.0, 400.0));
    Text {
        tree,
        doc,
        handle,
        id,
    }
}

fn plain(doc: &TextDocument) -> String {
    doc.to_plain_text().unwrap_or_default()
}

fn settle(tree: &mut WidgetTree) {
    let size = SizeProposal::exact(800.0, 600.0);
    for _ in 0..3 {
        tree.layout(size);
        tree.tick_animations(Duration::from_millis(400));
        tree.layout(size);
        let _ = tree.sync_accessibility();
    }
}

fn row_names(vm: &NamePickerViewModel) -> Vec<String> {
    let rows = vm.rows();
    (0..rows.len())
        .filter_map(|i| rows.with_item(i, |r| r.name.clone()))
        .collect()
}

/// Opening lists every entry by its title, and Enter already has a row to insert.
#[test]
fn opening_lists_every_entry_with_the_first_highlighted() {
    let t = text("");
    let vm = NamePickerViewModel::new();
    vm.begin(&t.handle, table(), italic());
    assert!(vm.is_open());
    assert_eq!(
        row_names(&vm),
        ["Captain Nemo", "Nautilus", "Pierre Aronnax"]
    );
    assert_eq!(vm.highlighted(), Some(0));
    assert_eq!(vm.results_text(), "", "nothing to say before a query");
}

/// Typing narrows the list, the first row is highlighted again, and the line under the
/// list says how many match and which comes first, or that none does.
#[test]
fn typing_narrows_the_list_and_says_what_matches() {
    with_real_messages(|| {
        let t = text("");
        let vm = NamePickerViewModel::new();
        vm.begin(&t.handle, table(), italic());
        vm.step_and_describe(1);
        vm.query().set("nem".into());
        assert_eq!(row_names(&vm), ["Nemo", "Captain Nemo"]);
        assert_eq!(vm.highlighted(), Some(0));
        assert_eq!(vm.results().get(), "Matches: 2. First: Nemo");

        vm.query().set("zzz".into());
        assert!(row_names(&vm).is_empty());
        assert_eq!(vm.results().get(), "No name matches that search.");
        assert_eq!(vm.highlighted(), None);
    });
}

/// A project whose story bible has no names says how to make one rather than showing an
/// empty list, whatever is typed.
#[test]
fn an_empty_story_bible_says_how_to_make_an_entry() {
    with_real_messages(|| {
        let t = text("");
        let vm = NamePickerViewModel::new();
        vm.begin(&t.handle, Vec::new(), Rc::new(ItalicNames::default()));
        assert!(!vm.has_names().get());
        let expected = "Your story bible has no names yet. Select a name in your text and \
                        choose Add as note, or add a Story bible entry in the binder.";
        assert_eq!(vm.results().get(), expected);
        vm.query().set("nem".into());
        assert_eq!(vm.results().get(), expected);
        assert!(vm.insert_current().is_none(), "Enter has nothing to insert");
    });
}

/// The arrows say the row they reach: its name, whose alias it is or that it is written
/// in italics, and its place in the list. At an end the same row is said again.
#[test]
fn the_arrows_describe_the_row_they_reach() {
    with_real_messages(|| {
        let t = text("");
        let vm = NamePickerViewModel::new();
        vm.begin(&t.handle, table(), italic());
        assert_eq!(
            vm.step_and_describe(1),
            "Nautilus, Written in italics, 2 of 3"
        );
        assert_eq!(vm.step_and_describe(-1), "Captain Nemo, 1 of 3");
        assert_eq!(vm.step_and_describe(-1), "Captain Nemo, 1 of 3");
        vm.query().set("profess".into());
        assert_eq!(
            vm.step_and_describe(1),
            "the professor, Alias of Pierre Aronnax, 1 of 1"
        );
    });
}

/// Enter puts the highlighted name at the caret and closes; the caret ends after it.
#[test]
fn enter_inserts_the_highlighted_name_at_the_caret() {
    let t = text("Then  threw the harpoon.");
    t.handle.select_range(5, 5);
    let vm = NamePickerViewModel::new();
    vm.begin(&t.handle, table(), italic());
    vm.query().set("captain".into());
    assert!(vm.insert_current().is_some());
    assert_eq!(plain(&t.doc), "Then Captain Nemo threw the harpoon.");
    assert_eq!(t.handle.cursor_position(), 17);
    assert!(!vm.is_open());
    assert!(
        !range_is_italic(&t.doc, 5, 17),
        "an entry not written in italics goes in as the text around it"
    );
}

/// A selection is replaced by the name.
#[test]
fn a_selection_is_replaced_by_the_name() {
    let t = text("Ask the harpooner.");
    t.handle.select_range(4, 17);
    let vm = NamePickerViewModel::new();
    vm.begin(&t.handle, table(), italic());
    vm.query().set("captain".into());
    assert!(vm.insert_current().is_some());
    assert_eq!(plain(&t.doc), "Ask Captain Nemo.");
}

/// A row found by its alias inserts the alias, not the entry's title.
#[test]
fn an_alias_row_inserts_the_alias() {
    let t = text("Ask ");
    t.handle.select_range(4, 4);
    let vm = NamePickerViewModel::new();
    vm.begin(&t.handle, table(), italic());
    vm.query().set("profess".into());
    assert!(vm.insert_at(0).is_some());
    assert_eq!(plain(&t.doc), "Ask the professor");
}

/// A ship goes in in italics, and the words typed after it at the keyboard are upright:
/// typed text would otherwise follow the italic character before the caret.
#[test]
fn an_italic_name_goes_in_italics_and_what_is_typed_after_it_is_upright() {
    let mut t = text("Aboard the ");
    t.tree.focus(t.id);
    t.handle.select_range(11, 11);
    let vm = NamePickerViewModel::new();
    vm.begin(&t.handle, table(), italic());
    vm.query().set("naut".into());
    assert!(vm.insert_current().is_some());
    assert_eq!(plain(&t.doc), "Aboard the Nautilus");
    assert!(range_is_italic(&t.doc, 11, 19), "the name");
    assert!(!range_is_italic(&t.doc, 0, 11), "nothing before it");

    t.tree.type_text(t.id, " dived");
    settle(&mut t.tree);
    assert_eq!(plain(&t.doc), "Aboard the Nautilus dived");
    assert!(range_is_italic(&t.doc, 11, 19), "the name stays italic");
    assert!(!range_is_italic(&t.doc, 19, 20), "the space typed after it");
    assert!(!range_is_italic(&t.doc, 20, 25), "the word typed after it");
}

/// In an italic passage the name is already italic, and so is what follows: the
/// passage's format is left alone.
#[test]
fn in_an_italic_passage_what_follows_stays_in_the_passage() {
    let mut t = text("A dream of the ");
    t.handle.select_range(0, 15);
    t.handle.set_italic(true);
    t.tree.focus(t.id);
    t.handle.select_range(15, 15);
    let vm = NamePickerViewModel::new();
    vm.begin(&t.handle, table(), italic());
    vm.query().set("naut".into());
    assert!(vm.insert_current().is_some());
    t.tree.type_text(t.id, " sea");
    settle(&mut t.tree);
    assert_eq!(plain(&t.doc), "A dream of the Nautilus sea");
    assert!(
        range_is_italic(&t.doc, 0, 27),
        "the whole passage is italic"
    );
}

/// One undo takes back the name and its italics together, and puts back the words the
/// name replaced.
#[test]
fn one_undo_takes_the_name_and_its_italics_back() {
    let t = text("the ship sails");
    t.handle.select_range(4, 8);
    let vm = NamePickerViewModel::new();
    vm.begin(&t.handle, table(), italic());
    vm.query().set("naut".into());
    assert!(vm.insert_current().is_some());
    assert_eq!(plain(&t.doc), "the Nautilus sails");
    assert!(range_is_italic(&t.doc, 4, 12));

    t.handle.undo();
    assert_eq!(plain(&t.doc), "the ship sails");
    assert!(!range_is_italic(&t.doc, 4, 8), "no italics left behind");
}

/// Cancelling puts the selection back as it was and inserts nothing.
#[test]
fn cancelling_restores_the_selection_and_inserts_nothing() {
    let t = text("the ship sails");
    t.handle.select_range(8, 4);
    let vm = NamePickerViewModel::new();
    vm.begin(&t.handle, table(), italic());
    t.handle.select_range(0, 0);
    assert!(vm.cancel().is_some());
    assert_eq!(plain(&t.doc), "the ship sails");
    assert_eq!(t.handle.selection(), (8, 4));
    assert!(!vm.is_open());
    assert!(
        vm.insert_current().is_none(),
        "a closed popup inserts nothing"
    );
    assert_eq!(plain(&t.doc), "the ship sails");
}

/// A read-only text, a trashed item's, takes nothing even if a popup was opened on it.
#[test]
fn a_read_only_text_takes_no_name() {
    let doc = TextDocument::new();
    doc.set_plain_text("the ship").expect("plain text");
    let editor = RichTextEditor::read_only(doc.clone());
    let handle = editor.handle();
    let mut tree = WidgetTree::new();
    tree.add(editor);
    tree.layout(SizeProposal::exact(600.0, 400.0));
    let vm = NamePickerViewModel::new();
    vm.begin(&handle, table(), italic());
    assert!(vm.insert_current().is_none());
    assert_eq!(plain(&doc), "the ship");
}

// ── The popup itself ──────────────────────────────────────────────────────

/// A window in small: the text, a button standing for the command (it opens the popup at
/// the caret, as `story_bible.insert_name` does), and the host.
struct Window {
    tree: WidgetTree,
    doc: TextDocument,
    handle: EditorHandle,
    vm: NamePickerViewModel,
}

fn window(s: &str) -> Window {
    let doc = TextDocument::new();
    doc.set_plain_text(s).expect("plain text");
    let editor = RichTextEditor::editor(doc.clone());
    let handle = editor.handle();
    let vm = NamePickerViewModel::new();
    let opener = {
        let (vm, handle) = (vm.clone(), handle.clone());
        Button::new(lit!("Insert a name")).on_activate_fn(move |c| {
            vm.open(c, &handle, table(), italic());
        })
    };
    let mut tree = WidgetTree::new();
    tree.add(
        VStack::new()
            .child(
                teksilo::widgets::FixedSize::new()
                    .height(200.0)
                    .child(editor),
            )
            .child(opener)
            .child(NamePickerHost::new(vm.clone())),
    );
    settle(&mut tree);
    // A paint lays the text out, which is what the caret's rectangle is read from.
    let _ = tree.render();
    Window {
        tree,
        doc,
        handle,
        vm,
    }
}

impl Window {
    fn open(&mut self) {
        let opener = self
            .tree
            .find_by_label("Insert a name")
            .expect("the opener");
        crate::test_support::click(&mut self.tree, opener);
        settle(&mut self.tree);
        assert!(self.vm.is_open(), "the popup opened");
    }

    fn field(&self) -> WidgetId {
        self.tree
            .find_by_label("Name to insert")
            .expect("the field")
    }
}

/// The popup's field takes the keyboard; Escape closes it, puts the text's selection back
/// and gives the text the keyboard, with nothing inserted.
#[test]
fn escape_closes_the_popup_and_returns_to_the_text_as_it_was() {
    with_real_messages(|| {
        let mut w = window("the ship sails");
        w.handle.select_range(4, 8);
        w.open();
        let focused = w.tree.focused().expect("something has the keyboard");
        assert!(
            w.tree.is_descendant_of(focused, w.field()) || focused == w.field(),
            "the keyboard is in the field"
        );

        w.tree.press_key(Key::Escape, Modifiers::NONE);
        settle(&mut w.tree);
        assert!(!w.vm.is_open());
        assert_eq!(plain(&w.doc), "the ship sails");
        assert_eq!(w.handle.selection(), (4, 8));
        assert!(w.handle.focused_signal().get(), "back in the text");
    });
}

/// Typing in the field and pressing Enter inserts the first match and gives the text the
/// keyboard back, in place of the selection.
#[test]
fn enter_in_the_popup_inserts_and_returns_to_the_text() {
    with_real_messages(|| {
        let mut w = window("the ship sails");
        w.handle.select_range(4, 8);
        w.open();
        let field = w.tree.focused().expect("the field has the keyboard");
        w.tree.type_text(field, "naut");
        settle(&mut w.tree);
        assert_eq!(w.vm.query().get(), "naut");
        w.tree.press_key(Key::Enter, Modifiers::NONE);
        settle(&mut w.tree);
        assert_eq!(plain(&w.doc), "the Nautilus sails");
        assert!(range_is_italic(&w.doc, 4, 12));
        assert!(!w.vm.is_open());
        assert!(w.handle.focused_signal().get(), "back in the text");
    });
}

/// What a screen reader is handed: a named field, a dialog named after the command, and
/// rows whose description says whose alias they are.
#[test]
fn a_reader_hears_the_field_and_whose_alias_a_row_is() {
    with_real_messages(|| {
        let mut w = window("");
        w.open();
        let _ = w.field();
        assert!(
            w.tree.find_by_role(Role::Dialog).is_some(),
            "the popup is a dialog"
        );
        w.vm.query().set("profess".into());
        settle(&mut w.tree);
        let update = w.tree.sync_accessibility();
        let option = update
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::ListBoxOption)
            .and_then(|(_, n)| n.label().map(str::to_string));
        assert_eq!(
            option.as_deref(),
            Some("the professor, Alias of Pierre Aronnax"),
            "the option says whose alias it is"
        );
    });
}

/// The typing rule and the picker compose: after an inserted italic name, the space typed
/// at the keyboard is upright and the rule finds nothing left to do, so Backspace takes
/// the space and nothing else.
#[cfg(feature = "mocks")]
#[test]
fn the_typing_rule_leaves_an_inserted_italic_name_alone() {
    use crate::app_ids::AppIds;
    use crate::mentions::ItalicNamesSource;
    use crate::models::TextReplacementRuleListModel;
    use crate::settings::TextReplacementRulesViewModel;
    use crate::singles::SingleWork;
    use crate::text_replacement::TextReplacementSession;

    let app_ctx = Rc::new(frontend::AppContext::new());
    let ids = AppIds::new();
    let rules = TextReplacementRulesViewModel::new(
        TextReplacementRuleListModel::new(app_ctx.clone(), ids.clone()),
        SingleWork::new(app_ctx),
        ids,
    );
    let session = TextReplacementSession::new(rules);
    session.set_italic_names(ItalicNamesSource::fixed(ItalicNames::new(
        &table(),
        &[1].into_iter().collect(),
    )));

    let doc = TextDocument::new();
    doc.set_plain_text("Aboard the ").expect("plain text");
    let editor = RichTextEditor::editor(doc.clone()).on_text_inserted(session.arrival_listener());
    let handle = editor.handle();
    let mut tree = WidgetTree::new();
    let id = tree.add(editor);
    tree.layout(SizeProposal::exact(600.0, 400.0));
    tree.focus(id);
    handle.focused_signal().set(true);
    handle.select_range(11, 11);
    session.tick(&handle, &doc);

    let vm = NamePickerViewModel::new();
    vm.begin(&handle, table(), italic());
    vm.query().set("naut".into());
    assert!(vm.insert_current().is_some());
    session.tick(&handle, &doc);

    tree.type_text(id, ",");
    settle(&mut tree);
    session.tick(&handle, &doc);
    assert_eq!(plain(&doc), "Aboard the Nautilus,");
    assert!(range_is_italic(&doc, 11, 19), "the name");
    assert!(!range_is_italic(&doc, 19, 20), "the comma typed after it");

    // Nothing for the rule to take back: Backspace takes the comma, the name stays.
    tree.press_key(Key::Backspace, Modifiers::NONE);
    settle(&mut tree);
    session.tick(&handle, &doc);
    assert_eq!(plain(&doc), "Aboard the Nautilus");
    assert!(range_is_italic(&doc, 11, 19), "still italic");
}
