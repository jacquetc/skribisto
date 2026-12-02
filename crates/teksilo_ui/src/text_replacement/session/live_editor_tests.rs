// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

use frontend::AppContext;
use teksilo::core::widget_tree::WidgetTree;
use teksilo::prelude::SizeProposal;
use teksilo::text_document::ListStyle;
use teksilo::text_document::TextDocument;
use teksilo::widgets::rich_text::{EditorHandle, RichTextEditor};

use super::*;
use crate::app_ids::AppIds;
use crate::models::TextReplacementRuleListModel;
use crate::singles::SingleWork;

/// A live editor over `text`, plus a session whose lexicon is the mock one
/// (`--` → `—`, `btw` → `by the way`, and a disabled `teh` → `the`) with the
/// project's master switch turned on.
///
/// The `WidgetTree` is returned and must be kept alive — the handle reads
/// the editor's state, and the tree owns the editor.
fn editor(
    text: &str,
) -> (
    TextDocument,
    EditorHandle,
    Rc<TextReplacementSession>,
    WidgetTree,
) {
    editor_with_switch(text, true)
}

/// [`editor`], with the project's custom-replacements switch as given.
///
/// The editor reports how text arrives to the session, as a writing surface's does,
/// and holds the focus: the session acts only in the editor the writer is in.
fn editor_with_switch(
    text: &str,
    enabled: bool,
) -> (
    TextDocument,
    EditorHandle,
    Rc<TextReplacementSession>,
    WidgetTree,
) {
    let ctx = Rc::new(AppContext::new());
    let work = SingleWork::new(ctx.clone());
    work.set_custom_replacement_rules_enabled(enabled);
    let ids = AppIds::new();
    let vm = TextReplacementRulesViewModel::new(
        TextReplacementRuleListModel::new(ctx, ids.clone()),
        work,
        ids,
    );
    let session = TextReplacementSession::new(vm);

    let doc = TextDocument::new();
    doc.set_plain_text(text).unwrap();
    let ed = RichTextEditor::editor(doc.clone()).on_text_inserted(session.arrival_listener());
    let handle = ed.handle();
    let mut tree = WidgetTree::new();
    tree.add(ed);
    tree.layout(SizeProposal::exact(600.0, 400.0));
    handle.focused_signal().set(true);
    (doc, handle, session, tree)
}

/// Type `s` one character at a time at the caret, running the session after
/// each — the same cadence `on_change` delivers real typing in.
fn type_text(handle: &EditorHandle, doc: &TextDocument, session: &TextReplacementSession, s: &str) {
    // Seed the caret baseline before typing, which is what the real app
    // does for free: the frame-tick effect runs from the moment the editor
    // is built, so by the time anyone types, `tick` has already observed a
    // caret. Without this the FIRST character of each test is swallowed by
    // the caret-advanced gate — invisible to a multi-character lexicon
    // trigger, but fatal to a single-character punctuation rule.
    session.tick(handle, doc);
    for c in s.chars() {
        handle.insert_text(&c.to_string());
        session.tick(handle, doc);
    }
}

fn plain(doc: &TextDocument) -> String {
    doc.to_plain_text().unwrap_or_default()
}

/// The headline behaviour: typing the trigger and then a space expands it,
/// and the space the writer typed is still there afterwards.
#[test]
fn typing_a_trigger_then_a_space_expands_it() {
    let (doc, handle, session, _tree) = editor("");
    type_text(&handle, &doc, &session, "I saw btw ");
    assert_eq!(plain(&doc), "I saw by the way ");
    assert_eq!(
        handle.cursor_position(),
        "I saw by the way ".chars().count(),
        "the caret must end up after the delimiter, not before it"
    );
}

/// Still mid-word, nothing has fired — otherwise the expansion would happen
/// under the writer's fingers as they typed the trigger's last letter.
#[test]
fn typing_the_trigger_alone_does_not_expand() {
    let (doc, handle, session, _tree) = editor("");
    type_text(&handle, &doc, &session, "I saw btw");
    assert_eq!(plain(&doc), "I saw btw");
}

/// The word-start guard, against a real document.
#[test]
fn a_trigger_inside_a_longer_word_does_not_expand() {
    let (doc, handle, session, _tree) = editor("");
    type_text(&handle, &doc, &session, "a xbtw ");
    assert_eq!(plain(&doc), "a xbtw ");
}

/// Case propagation end to end.
#[test]
fn the_typed_case_reaches_the_document() {
    let (doc, handle, session, _tree) = editor("");
    // `--` → `—` has no letters, so it also proves a caseless rule fires.
    type_text(&handle, &doc, &session, "a -- ");
    assert_eq!(plain(&doc), "a — ");
}

/// A disabled rule must not fire even with the project switch on.
#[test]
fn a_disabled_rule_does_not_expand() {
    let (doc, handle, session, _tree) = editor("");
    type_text(&handle, &doc, &session, "teh ");
    assert_eq!(plain(&doc), "teh ");
}

/// The document's language must actually reach the matcher.
///
/// The mock lexicon ships `teh` → `the` (disabled) and `btw` → `by the way`.
/// Under `tr`, typing the SHOUTED form of `btw` is `BTW` either way — `b`,
/// `t` and `w` have no dotted-I problem — so this uses a rule that does:
/// it adds one, then checks that the Turkish fold matches where the default
/// fold would not.
#[test]
fn the_documents_locale_reaches_the_matcher() {
    let (doc, handle, session, _tree) = editor("");
    // A trigger whose uppercase differs between Turkish and the default.
    session.vm_for_test().create("ii", "iyi", true);
    session.set_locale("tr-TR");
    // `İİ` is the Turkish uppercase of `ii`; under the default fold it would
    // carry a combining dot and never match.
    type_text(&handle, &doc, &session, "İİ ");
    assert_eq!(plain(&doc), "İYİ ", "got {:?}", plain(&doc));
}

/// And the same input under a non-Turkish locale must NOT expand — `İİ` is
/// not the uppercase of `ii` anywhere else.
#[test]
fn a_non_turkish_locale_does_not_get_the_turkish_fold() {
    let (doc, handle, session, _tree) = editor("");
    session.vm_for_test().create("ii", "iyi", true);
    session.set_locale("en-US");
    type_text(&handle, &doc, &session, "İİ ");
    assert_eq!(plain(&doc), "İİ ", "got {:?}", plain(&doc));
}

/// Backspace immediately after an expansion puts the writer's own spelling
/// back — the escape hatch, driven through the real handle.
#[test]
fn backspace_right_after_an_expansion_reverts_it() {
    let (doc, handle, session, _tree) = editor("");
    type_text(&handle, &doc, &session, "I saw btw ");
    assert_eq!(plain(&doc), "I saw by the way ");

    // The delimiter the expansion re-added is what Backspace removes.
    let end = handle.cursor_position();
    handle.replace_range(end - 1, end, "");
    session.tick(&handle, &doc);
    assert_eq!(plain(&doc), "I saw btw");
}

/// And having reverted, re-typing the delimiter must NOT expand it again —
/// the writer already said no. (The one-shot suppression.)
#[test]
fn re_typing_the_delimiter_after_a_revert_does_not_re_expand() {
    let (doc, handle, session, _tree) = editor("");
    type_text(&handle, &doc, &session, "I saw btw ");
    let end = handle.cursor_position();
    handle.replace_range(end - 1, end, "");
    session.tick(&handle, &doc);
    assert_eq!(plain(&doc), "I saw btw");

    type_text(&handle, &doc, &session, " ");
    assert_eq!(
        plain(&doc),
        "I saw btw ",
        "the rule the writer just rejected must not fire again at that spot"
    );
}

/// The suppression is one-shot: a *different* occurrence later still fires,
/// or rejecting one expansion would disable the rule for the session.
#[test]
fn a_later_occurrence_still_expands_after_a_revert() {
    let (doc, handle, session, _tree) = editor("");
    type_text(&handle, &doc, &session, "I saw btw ");
    let end = handle.cursor_position();
    handle.replace_range(end - 1, end, "");
    session.tick(&handle, &doc);
    type_text(&handle, &doc, &session, " and btw ");
    assert!(
        plain(&doc).ends_with("and by the way "),
        "got {:?}",
        plain(&doc)
    );
}

/// Deleting text that happens to leave a fired trigger behind the caret is
/// not typing, and must not expand — the caret-advanced gate.
#[test]
fn a_deletion_that_exposes_a_trigger_does_not_expand() {
    let (doc, handle, session, _tree) = editor("say btw x ");
    // Put the caret after the "x " and delete the "x", leaving "say btw  ".
    handle.select_range(9, 9);
    session.tick(&handle, &doc); // seed the caret baseline
    handle.replace_range(8, 9, "");
    session.tick(&handle, &doc);
    assert!(
        !plain(&doc).contains("by the way"),
        "a deletion must not fire a rule, got {:?}",
        plain(&doc)
    );
}

/// Undoing a deletion is not typing either, though it moves the caret forward,
/// to the end of what it restores: a `btw ` brought back by Ctrl+Z stays as the
/// writer left it.
#[test]
fn undoing_a_deletion_does_not_expand_what_it_restores() {
    let (doc, handle, session, _tree) = editor("say btw x");
    handle.select_range(8, 8);
    session.tick(&handle, &doc); // seed the caret baseline
    handle.replace_range(4, 8, "");
    session.tick(&handle, &doc);
    assert_eq!(plain(&doc), "say x");
    handle.undo();
    session.tick(&handle, &doc);
    assert_eq!(plain(&doc), "say btw x");
}

// ── Typography, through the same live editor ─────────────────────────────

/// Turn on the punctuation rules for `locale` on an existing session.
fn punctuate(session: &TextReplacementSession, locale: &str) {
    session.set_locale(locale);
    session.set_punctuation(Some(SmartPunctuationFlags::default()));
}

#[test]
fn typing_three_dots_produces_an_ellipsis() {
    let (doc, handle, session, _tree) = editor("");
    punctuate(&session, "en-US");
    type_text(&handle, &doc, &session, "wait...");
    assert_eq!(plain(&doc), "wait…");
}

/// The chained case, through a real document: two hyphens become an en dash
/// and the third has to upgrade it rather than sit beside it.
#[test]
fn typing_three_hyphens_climbs_to_an_em_dash() {
    let (doc, handle, session, _tree) = editor("");
    punctuate(&session, "en-US");
    type_text(&handle, &doc, &session, "a--");
    assert_eq!(plain(&doc), "a–", "two hyphens make an en dash");
    type_text(&handle, &doc, &session, "-");
    assert_eq!(plain(&doc), "a—", "the third upgrades it");
}

#[test]
fn quotes_curl_by_side_against_a_real_document() {
    let (doc, handle, session, _tree) = editor("");
    punctuate(&session, "en-US");
    type_text(&handle, &doc, &session, "he said \"yes\"");
    assert_eq!(plain(&doc), "he said “yes”");
}

/// French takes guillemets and a narrow no-break space before its question
/// mark — both rules on one line of prose.
#[test]
fn french_gets_its_guillemets_and_its_thin_space() {
    let (doc, handle, session, _tree) = editor("");
    session.set_locale("fr-FR");
    session.set_punctuation(Some(SmartPunctuationFlags {
        pre_punctuation_spacing: true,
        ..SmartPunctuationFlags::default()
    }));
    type_text(&handle, &doc, &session, "\"Quoi ?");
    // « takes its inner thin space too, and ? takes its space-before.
    assert_eq!(plain(&doc), "«\u{202F}Quoi\u{202F}?");
}

/// Arabic mirroring, end to end.
#[test]
fn arabic_punctuation_is_mirrored_in_the_document() {
    let (doc, handle, session, _tree) = editor("");
    punctuate(&session, "ar");
    type_text(&handle, &doc, &session, "كيف?");
    assert_eq!(plain(&doc), "كيف؟");
}

/// The reason mirroring is gated on script rather than direction — Hebrew is
/// right-to-left and keeps its ASCII question mark.
#[test]
fn hebrew_keeps_its_ascii_question_mark_in_the_document() {
    let (doc, handle, session, _tree) = editor("");
    punctuate(&session, "he-IL");
    type_text(&handle, &doc, &session, "מה?");
    assert_eq!(plain(&doc), "מה?");
}

/// Both engines can match the same keystroke. The lexicon wins, because it
/// is the writer's own instruction where typography is a house convention —
/// and only one fires, or Backspace would undo the wrong half.
#[test]
fn the_lexicon_wins_a_keystroke_both_engines_could_claim() {
    let (doc, handle, session, _tree) = editor("");
    punctuate(&session, "en-US");
    // `btw` + `.` ends a lexicon trigger; the `.` could also begin an
    // ellipsis. Only the expansion may happen.
    type_text(&handle, &doc, &session, "I saw btw.");
    assert_eq!(plain(&doc), "I saw by the way.");
}

/// Typography must not disturb the lexicon's own backspace-revert.
#[test]
fn backspace_revert_still_works_with_punctuation_on() {
    let (doc, handle, session, _tree) = editor("");
    punctuate(&session, "en-US");
    type_text(&handle, &doc, &session, "I saw btw ");
    assert_eq!(plain(&doc), "I saw by the way ");
    let end = handle.cursor_position();
    handle.replace_range(end - 1, end, "");
    session.tick(&handle, &doc);
    assert_eq!(plain(&doc), "I saw btw");
}

/// A punctuation substitution leaves NO pending revert: one glyph replaced
/// one glyph, so Backspace must delete it like any character rather than
/// restoring the literal and needing a second press.
#[test]
fn backspace_after_a_substitution_just_deletes_it() {
    let (doc, handle, session, _tree) = editor("");
    punctuate(&session, "en-US");
    // A space before it, so the quote opens rather than closes — the side
    // is decided by what precedes, and `a"` would legitimately give `a”`.
    type_text(&handle, &doc, &session, "a \"");
    assert_eq!(plain(&doc), "a “");
    let end = handle.cursor_position();
    handle.replace_range(end - 1, end, "");
    session.tick(&handle, &doc);
    assert_eq!(
        plain(&doc),
        "a ",
        "the quote is gone, not turned back into a literal one"
    );
}

/// Until the project's row resolves, nothing is substituted — a document
/// must never be rewritten under a guess about settings still loading.
#[test]
fn nothing_is_substituted_before_the_settings_resolve() {
    let (doc, handle, session, _tree) = editor("");
    session.set_locale("en-US");
    // `set_punctuation` deliberately not called.
    type_text(&handle, &doc, &session, "wait... \"no\"");
    assert_eq!(plain(&doc), "wait... \"no\"");
}

/// And an explicitly all-off row substitutes nothing either, while the
/// lexicon carries on working — the two switches are independent.
#[test]
fn punctuation_off_leaves_the_lexicon_running() {
    let (doc, handle, session, _tree) = editor("");
    session.set_locale("en-US");
    session.set_punctuation(Some(SmartPunctuationFlags::all_off()));
    type_text(&handle, &doc, &session, "wait... btw ");
    assert_eq!(plain(&doc), "wait... by the way ");
}

/// **The document's language picks the quotation marks**, through the same
/// live editor a writer types into.
///
/// This is the test that answers "does it adapt to the project's language,
/// or is it really just English and French?" — every row here is a locale
/// the ruleset table carries, and each opens with its own glyph. Dashes and
/// the ellipsis are deliberately absent: they are locale-independent, which
/// is exactly why the feature can *look* English-only until someone types a
/// quotation mark.
#[test]
fn the_documents_language_picks_the_quotation_marks() {
    for (locale, want) in [
        ("en-US", "\u{201C}"),         // “
        ("fr-FR", "\u{00AB}\u{202F}"), // « + its inner thin space
        ("de-DE", "\u{201E}"),         // „
        ("de-CH", "\u{00AB}"),         // « — Switzerland departs from German
        ("es-ES", "\u{00AB}"),
        ("it-IT", "\u{00AB}"),
        ("pt-PT", "\u{00AB}"),
        ("pt-BR", "\u{201C}"), // Brazil departs from Portugal
        ("nl-NL", "\u{201C}"),
        ("pl-PL", "\u{201E}"),
        ("ru-RU", "\u{00AB}"),
        ("sv-SE", "\u{201D}"), // ” at BOTH ends
        ("tr-TR", "\u{201C}"),
        ("ar", "\u{00AB}"),
    ] {
        let (doc, handle, session, _tree) = editor("");
        punctuate(&session, locale);
        type_text(&handle, &doc, &session, "x \"");
        assert_eq!(
            plain(&doc),
            format!("x {want}"),
            "{locale} must open its quotation with {want}"
        );
    }
}

/// A region with no row of its own inherits its language's typography
/// rather than falling back to English — `fr-CA` is French.
#[test]
fn an_unlisted_region_inherits_its_language() {
    let (doc, handle, session, _tree) = editor("");
    punctuate(&session, "fr-CA");
    type_text(&handle, &doc, &session, "il dit \"");
    assert_eq!(plain(&doc), "il dit \u{00AB}\u{202F}");
}

/// **One Backspace undoes a spaced guillemet whole.** French opens with `«`
/// plus an inner narrow no-break space, so the substitution puts TWO
/// characters in for the one `"` the writer typed. A plain per-character
/// Backspace would delete only the trailing space (its own grapheme cluster)
/// and leave a bare `«` — or delete the `«` and strand an invisible space.
/// The collapse revert restores the single `"` the writer actually typed.
#[test]
fn one_backspace_collapses_a_spaced_guillemet_to_the_typed_quote() {
    let (doc, handle, session, _tree) = editor("");
    punctuate(&session, "fr-FR");
    type_text(&handle, &doc, &session, "il dit \"");
    assert_eq!(plain(&doc), "il dit \u{00AB}\u{202F}");

    // Backspace removes the trailing no-break space; the tick that follows
    // collapses the whole substitution back to the `"`.
    let end = handle.cursor_position();
    handle.replace_range(end - 1, end, "");
    session.tick(&handle, &doc);
    assert_eq!(
        plain(&doc),
        "il dit \"",
        "one Backspace must undo the auto-guillemet, not strand its inner space"
    );
}

/// The collapse revert is armed for exactly one keystroke. If the writer
/// keeps typing inside the fresh guillemet instead of backspacing, a later
/// Backspace is an ordinary character delete, not a collapse.
#[test]
fn typing_on_after_a_guillemet_disarms_the_collapse() {
    let (doc, handle, session, _tree) = editor("");
    punctuate(&session, "fr-FR");
    type_text(&handle, &doc, &session, "il dit \"a");
    assert_eq!(plain(&doc), "il dit \u{00AB}\u{202F}a");

    // Backspace now deletes the "a" as any character, leaving the guillemet
    // and its space intact — the collapse window closed when "a" was typed.
    let end = handle.cursor_position();
    handle.replace_range(end - 1, end, "");
    session.tick(&handle, &doc);
    assert_eq!(plain(&doc), "il dit \u{00AB}\u{202F}");
}

// ── The paragraph/clause subsystem ───────────────────────────────────────

fn spanish(session: &TextReplacementSession) {
    session.set_locale("es-ES");
    session.set_punctuation(Some(SmartPunctuationFlags::default()));
}

/// **The rule that cannot work from the tail.** Spanish opens a question
/// where the *clause* began, which is most of a line behind the caret.
#[test]
fn spanish_opens_its_question_at_the_start_of_the_clause() {
    let (doc, handle, session, _tree) = editor("");
    spanish(&session);
    type_text(&handle, &doc, &session, "Que hora es?");
    assert_eq!(plain(&doc), "\u{00BF}Que hora es?");
    assert_eq!(
        handle.cursor_position(),
        "\u{00BF}Que hora es?".chars().count(),
        "the caret stays after the `?` — it must NOT jump back to the mark"
    );
}

#[test]
fn spanish_opens_an_exclamation_too() {
    let (doc, handle, session, _tree) = editor("");
    spanish(&session);
    type_text(&handle, &doc, &session, "Que bien!");
    assert_eq!(plain(&doc), "\u{00A1}Que bien!");
}

/// The case that makes this a *clause* scan and not a sentence one: Spanish
/// re-opens mid sentence.
#[test]
fn spanish_reopens_after_a_comma_mid_sentence() {
    let (doc, handle, session, _tree) = editor("");
    spanish(&session);
    type_text(&handle, &doc, &session, "Si puedes, vienes?");
    assert_eq!(plain(&doc), "Si puedes, \u{00BF}vienes?");
}

/// A second question in the same paragraph opens its own clause, not the
/// first one again.
#[test]
fn a_second_question_opens_its_own_clause() {
    let (doc, handle, session, _tree) = editor("");
    spanish(&session);
    type_text(&handle, &doc, &session, "Vienes? Cuando?");
    assert_eq!(plain(&doc), "\u{00BF}Vienes? \u{00BF}Cuando?");
}

/// A writer who typed the mark themselves must not get a second one.
#[test]
fn an_already_opened_question_is_left_alone() {
    let (doc, handle, session, _tree) = editor("");
    spanish(&session);
    type_text(&handle, &doc, &session, "\u{00BF}Vienes?");
    assert_eq!(plain(&doc), "\u{00BF}Vienes?");
}

/// And a `¿` the writer placed *mid*-clause is still an existing mark: the
/// guard checks the whole clause, not just its first character, so no second
/// `¿` is prepended to give `¿Es ¿que?`.
#[test]
fn a_mid_clause_question_mark_is_not_doubled() {
    let (doc, handle, session, _tree) = editor("");
    spanish(&session);
    type_text(&handle, &doc, &session, "Es \u{00BF}que?");
    assert_eq!(plain(&doc), "Es \u{00BF}que?");
}

/// A decimal point does not end the clause: the `.` in `3.14` is part of a
/// number, so the mark opens the whole question, not the fraction — `¿Cuesta
/// 3.14?`, never `Cuesta 3.¿14?`.
#[test]
fn a_decimal_point_does_not_split_the_clause() {
    let (doc, handle, session, _tree) = editor("");
    spanish(&session);
    type_text(&handle, &doc, &session, "Cuesta 3.14?");
    assert_eq!(plain(&doc), "\u{00BF}Cuesta 3.14?");
}

/// Nor does the colon of a clock time: `10:30` is one token, so the question
/// opens before it — `¿Son las 10:30?`, not `Son las 10:¿30?`.
#[test]
fn a_clock_time_does_not_split_the_clause() {
    let (doc, handle, session, _tree) = editor("");
    spanish(&session);
    type_text(&handle, &doc, &session, "Son las 10:30?");
    assert_eq!(plain(&doc), "\u{00BF}Son las 10:30?");
}

/// A colon that is genuinely punctuation — not between digits — still ends
/// the clause, so the question that follows opens after it.
#[test]
fn a_real_colon_still_opens_the_next_clause() {
    let (doc, handle, session, _tree) = editor("");
    spanish(&session);
    type_text(&handle, &doc, &session, "Dice: vienes?");
    assert_eq!(plain(&doc), "Dice: \u{00BF}vienes?");
}

/// A dialogue dash left as a plain hyphen — the conversion off, or the raw
/// character — still sits *outside* the clause, so the opening mark lands
/// after it: `-¿Vienes?`, never `¿-Vienes?`.
#[test]
fn a_plain_hyphen_dash_keeps_the_mark_after_it() {
    let (doc, handle, session, _tree) = editor("");
    spanish(&session);
    type_text(&handle, &doc, &session, "-Vienes?");
    assert_eq!(plain(&doc), "-\u{00BF}Vienes?");
}

/// Neighbours that do NOT invert. Catalan and Portuguese sit next to Spanish
/// in the locale table and share its guillemets — inserting `¿` into either
/// would be a character no reader of them expects.
#[test]
fn the_neighbouring_languages_do_not_invert() {
    for locale in ["ca", "pt-PT", "pt-BR", "fr-FR", "it-IT", "en-US"] {
        let (doc, handle, session, _tree) = editor("");
        session.set_locale(locale);
        session.set_punctuation(Some(SmartPunctuationFlags::default()));
        type_text(&handle, &doc, &session, "Que tal?");
        assert_eq!(plain(&doc), "Que tal?", "{locale} must not invert");
    }
}

/// **The bug this pins.** The order the real app pushes state in is: the
/// document's language first, its punctuation flags later (they come from a
/// row that loads asynchronously). Between the two, the session's flags are
/// `None` — and Spanish's `¿` does not need them, only the locale. A cache
/// key that dropped the locale while the flags were `None` left the engine
/// pinned to locale `""`, so `¿` never fired in exactly this window.
#[test]
fn spanish_fires_when_the_language_arrives_before_the_flags() {
    let (doc, handle, session, _tree) = editor("");
    // Language known; flags NOT yet resolved — `set_punctuation` never
    // called, so `punctuation` is `None`.
    session.set_locale("es-ES");
    type_text(&handle, &doc, &session, "Hola?");
    assert_eq!(
        plain(&doc),
        "\u{00BF}Hola?",
        "the opening mark must fire on the locale alone, before any flags load"
    );
}

/// And a language *change* while the flags stay unresolved must re-reach the
/// engine — the same key bug, in its other guise.
#[test]
fn a_language_change_reaches_the_engine_with_no_flags_set() {
    let (doc, handle, session, _tree) = editor("");
    session.set_locale("en-US");
    type_text(&handle, &doc, &session, "Hola?");
    assert_eq!(plain(&doc), "Hola?", "English does not invert");

    session.set_locale("es-ES");
    type_text(&handle, &doc, &session, " Que?");
    assert!(
        plain(&doc).ends_with("\u{00BF}Que?"),
        "the switch to Spanish must take effect, got {:?}",
        plain(&doc)
    );
}

/// The dialogue dash opens a paragraph typed as `- `.
#[test]
fn a_dialogue_dash_opens_the_paragraph() {
    let (doc, handle, session, _tree) = editor("");
    session.set_locale("fr-FR");
    session.set_punctuation(Some(SmartPunctuationFlags {
        dialogue_marker: true,
        ..SmartPunctuationFlags::default()
    }));
    type_text(&handle, &doc, &session, "- ");
    assert_eq!(plain(&doc), "\u{2014}\u{00A0}");
}

/// And a hyphen anywhere else is a hyphen. A rule that fired mid-line would
/// mangle ordinary prose, which is why it matches the whole paragraph so far
/// rather than just the two characters behind the caret.
#[test]
fn a_hyphen_mid_paragraph_is_left_alone() {
    let (doc, handle, session, _tree) = editor("");
    session.set_locale("fr-FR");
    session.set_punctuation(Some(SmartPunctuationFlags {
        dialogue_marker: true,
        ..SmartPunctuationFlags::default()
    }));
    type_text(&handle, &doc, &session, "eh bien - ");
    assert_eq!(plain(&doc), "eh bien - ");
}

/// The dialogue dash IS behind a flag, unlike Spanish's marks — it is a
/// convention some books follow and others do not, where writing `¿` is
/// simply writing the language.
#[test]
fn the_dialogue_dash_is_off_unless_asked_for() {
    let (doc, handle, session, _tree) = editor("");
    session.set_locale("fr-FR");
    // Lists off, or the `- ` this checks would become a bullet instead.
    session.set_punctuation(Some(SmartPunctuationFlags {
        auto_lists: false,
        ..SmartPunctuationFlags::default()
    }));
    type_text(&handle, &doc, &session, "- ");
    assert_eq!(plain(&doc), "- ", "default is off");
}

/// A language with no dialogue dash in its table gets none even when asked.
#[test]
fn a_language_without_a_dialogue_dash_gets_none() {
    let (doc, handle, session, _tree) = editor("");
    session.set_locale("en-US");
    session.set_punctuation(Some(SmartPunctuationFlags {
        dialogue_marker: true,
        auto_lists: false,
        ..SmartPunctuationFlags::default()
    }));
    type_text(&handle, &doc, &session, "- ");
    assert_eq!(plain(&doc), "- ");
}

// ── Nested quotes ────────────────────────────────────────────────────────

fn quotes_for(session: &TextReplacementSession, locale: &str) {
    session.set_locale(locale);
    session.set_punctuation(Some(SmartPunctuationFlags::default()));
}

/// French switches to curly doubles inside its guillemets, and the writer
/// types `"` for every level.
#[test]
fn french_quotes_nest_from_guillemets_to_curly_doubles() {
    let (doc, handle, session, _tree) = editor("");
    quotes_for(&session, "fr-FR");
    type_text(&handle, &doc, &session, "\"a \"b\" c\"");
    // Outer guillemets carry their French inner space; the inner curly
    // doubles do not.
    assert_eq!(
        plain(&doc),
        "\u{00AB}\u{202F}a \u{201C}b\u{201D} c\u{202F}\u{00BB}"
    );
}

/// Russian nests guillemets into low-high doubles — a different inner mark,
/// proving the rule reads the locale's own secondary rather than a constant.
#[test]
fn russian_quotes_nest_from_guillemets_to_low_high() {
    let (doc, handle, session, _tree) = editor("");
    quotes_for(&session, "ru-RU");
    type_text(&handle, &doc, &session, "\"a \"b\" c\"");
    assert_eq!(plain(&doc), "\u{00AB}a \u{201E}b\u{201C} c\u{00BB}");
}

/// Three levels deep, the marks alternate back to the outer style — the
/// same as every word processor.
#[test]
fn a_third_level_alternates_back_to_the_primary() {
    let (doc, handle, session, _tree) = editor("");
    quotes_for(&session, "fr-FR");
    type_text(&handle, &doc, &session, "\"a \"b \"c\"");
    // « (spaced) then “ then « (spaced) again at depth 2, closing » (spaced).
    assert_eq!(
        plain(&doc),
        "\u{00AB}\u{202F}a \u{201C}b \u{00AB}\u{202F}c\u{202F}\u{00BB}"
    );
}

/// **The reason nesting is gated on double-width secondaries.** English's
/// inner mark is a single curly quote, which the writer reaches with `'`,
/// not `"`. Typing `"` inside a quote must stay a double, curled by context
/// — exactly what Word does — not silently turn into a `’`.
#[test]
fn english_quotes_do_not_switch_to_single_when_nested() {
    let (doc, handle, session, _tree) = editor("");
    quotes_for(&session, "en-US");
    type_text(&handle, &doc, &session, "\"a \"b\" c\"");
    assert_eq!(plain(&doc), "\u{201C}a \u{201C}b\u{201D} c\u{201D}");
}

/// And the apostrophe hazard the gate exists to avoid: an elision inside a
/// French quotation must not be counted as a closing mark and throw the
/// depth off. `l'ami` carries an apostrophe; the closing `"` must still land
/// on the guillemet.
#[test]
fn an_apostrophe_inside_a_quote_does_not_corrupt_the_depth() {
    let (doc, handle, session, _tree) = editor("");
    quotes_for(&session, "fr-FR");
    type_text(&handle, &doc, &session, "\"l'ami\"");
    // «…» (spaced) — the apostrophe curled to ’, and the close is still a
    // guillemet, not thrown off by counting the apostrophe as a quote.
    assert_eq!(plain(&doc), "\u{00AB}\u{202F}l\u{2019}ami\u{202F}\u{00BB}");
}

/// With the project's master switch off, nothing expands at all.
#[test]
fn the_master_switch_off_disables_every_rule() {
    let doc = TextDocument::new();
    let ed = RichTextEditor::editor(doc.clone());
    let handle = ed.handle();
    let mut tree = WidgetTree::new();
    tree.add(ed);
    tree.layout(SizeProposal::exact(600.0, 400.0));
    // Focused, or the test would pass for the wrong reason: the session acts only in
    // the editor the writer is in.
    handle.focused_signal().set(true);

    let ctx = Rc::new(AppContext::new());
    let work = SingleWork::new(ctx.clone());
    // Left at its default: off.
    let ids = AppIds::new();
    let vm = TextReplacementRulesViewModel::new(
        TextReplacementRuleListModel::new(ctx, ids.clone()),
        work,
        ids,
    );
    let session = TextReplacementSession::new(vm);
    type_text(&handle, &doc, &session, "I saw btw ");
    assert_eq!(plain(&doc), "I saw btw ");
    drop(tree);
}

// ── Lists ────────────────────────────────────────────────────────────────

/// Let the editor drain its document events, as a frame does: that is when
/// `format_version` moves, which the list revert waits on.
fn settle(tree: &mut WidgetTree) {
    tree.request_frame();
    tree.tick_animations(std::time::Duration::from_millis(16));
    tree.layout(SizeProposal::exact(600.0, 400.0));
}

fn lists_on(session: &TextReplacementSession, locale: &str) {
    session.set_locale(locale);
    session.set_punctuation(Some(SmartPunctuationFlags::default()));
}

#[test]
fn a_hyphen_and_a_space_start_a_bullet_list() {
    let (doc, handle, session, _tree) = editor("");
    lists_on(&session, "en-US");
    type_text(&handle, &doc, &session, "- ");
    assert_eq!(plain(&doc), "", "the typed characters go");
    assert_eq!(handle.current_list_style(), Some(ListStyle::Disc));
}

#[test]
fn an_asterisk_and_a_space_start_a_bullet_list() {
    let (doc, handle, session, _tree) = editor("");
    lists_on(&session, "en-US");
    type_text(&handle, &doc, &session, "* ");
    assert_eq!(handle.current_list_style(), Some(ListStyle::Disc));
}

#[test]
fn one_and_a_full_stop_start_a_numbered_list() {
    let (doc, handle, session, _tree) = editor("");
    lists_on(&session, "en-US");
    type_text(&handle, &doc, &session, "1. ");
    assert_eq!(plain(&doc), "");
    assert_eq!(handle.current_list_style(), Some(ListStyle::Decimal));
}

/// The writer goes on typing into the new item, and the text lands in it.
#[test]
fn the_text_typed_next_is_the_first_item() {
    let (doc, handle, session, _tree) = editor("");
    lists_on(&session, "en-US");
    type_text(&handle, &doc, &session, "- Milk");
    assert_eq!(plain(&doc), "Milk");
    assert_eq!(handle.current_list_style(), Some(ListStyle::Disc));
}

/// Only the start of a paragraph: a hyphen mid-line stays a hyphen.
#[test]
fn a_hyphen_mid_line_makes_no_list() {
    let (doc, handle, session, _tree) = editor("");
    lists_on(&session, "en-US");
    type_text(&handle, &doc, &session, "well - ");
    assert_eq!(plain(&doc), "well - ");
    assert_eq!(handle.current_list_style(), None);
}

/// The start of the second paragraph counts as much as the first's.
#[test]
fn a_later_paragraph_can_start_a_list() {
    let (doc, handle, session, _tree) = editor("Shopping:");
    lists_on(&session, "en-US");
    let end = plain(&doc).chars().count();
    handle.select_range(end, end);
    handle.insert_block();
    type_text(&handle, &doc, &session, "- Eggs");
    assert_eq!(plain(&doc), "Shopping:\nEggs");
    assert_eq!(handle.current_list_style(), Some(ListStyle::Disc));
}

/// Where the dialogue dash fires, `- ` opens a line of dialogue, not a list.
#[test]
fn the_dialogue_dash_takes_the_hyphen_first() {
    let (doc, handle, session, _tree) = editor("");
    session.set_locale("fr-FR");
    session.set_punctuation(Some(SmartPunctuationFlags {
        dialogue_marker: true,
        ..SmartPunctuationFlags::default()
    }));
    type_text(&handle, &doc, &session, "- ");
    assert_eq!(plain(&doc), "\u{2014}\u{00A0}");
    assert_eq!(handle.current_list_style(), None);
}

/// …and `* ` still makes bullets there.
#[test]
fn an_asterisk_makes_bullets_beside_the_dialogue_dash() {
    let (doc, handle, session, _tree) = editor("");
    session.set_locale("fr-FR");
    session.set_punctuation(Some(SmartPunctuationFlags {
        dialogue_marker: true,
        ..SmartPunctuationFlags::default()
    }));
    type_text(&handle, &doc, &session, "* ");
    assert_eq!(handle.current_list_style(), Some(ListStyle::Disc));
}

#[test]
fn lists_off_leaves_the_characters_as_text() {
    let (doc, handle, session, _tree) = editor("");
    session.set_locale("en-US");
    session.set_punctuation(Some(SmartPunctuationFlags {
        auto_lists: false,
        ..SmartPunctuationFlags::default()
    }));
    type_text(&handle, &doc, &session, "- ");
    assert_eq!(plain(&doc), "- ");
    assert_eq!(handle.current_list_style(), None);
}

/// Nothing is made into a list before the project's settings resolve.
#[test]
fn no_list_before_the_settings_resolve() {
    let (doc, handle, session, _tree) = editor("");
    session.set_locale("en-US");
    type_text(&handle, &doc, &session, "- ");
    assert_eq!(plain(&doc), "- ");
}

/// Inside a list, `- ` is text the writer meant.
#[test]
fn a_hyphen_inside_a_list_item_stays_text() {
    let (doc, handle, session, _tree) = editor("Item");
    lists_on(&session, "en-US");
    handle.select_range(0, 0);
    handle.insert_list(false);
    type_text(&handle, &doc, &session, "- ");
    assert_eq!(plain(&doc), "- Item");
}

/// One Ctrl+Z puts the typed characters back as text, and the list does not
/// come straight back.
#[test]
fn undo_puts_the_typed_characters_back() {
    let (doc, handle, session, mut tree) = editor("");
    lists_on(&session, "en-US");
    type_text(&handle, &doc, &session, "- ");
    settle(&mut tree);
    session.tick(&handle, &doc);
    handle.undo();
    settle(&mut tree);
    session.tick(&handle, &doc);
    assert_eq!(plain(&doc), "- ");
    assert_eq!(handle.current_list_style(), None);
}

/// A Backspace right after takes the paragraph out of the list, as the editor
/// always does at the start of an item, and the typed characters come back.
#[test]
fn backspace_right_after_puts_the_typed_characters_back() {
    let (doc, handle, session, mut tree) = editor("");
    lists_on(&session, "en-US");
    type_text(&handle, &doc, &session, "1. ");
    settle(&mut tree);
    session.tick(&handle, &doc);
    assert_eq!(handle.current_list_style(), Some(ListStyle::Decimal));

    // The editor's Backspace at the start of a top-level item.
    handle.remove_from_list();
    settle(&mut tree);
    session.tick(&handle, &doc);
    assert_eq!(plain(&doc), "1. ");
    assert_eq!(handle.current_list_style(), None);
    assert_eq!(
        handle.cursor_position(),
        3,
        "the caret after what came back"
    );
}

/// Once the writer has typed into the item, leaving the list later is just
/// leaving the list.
#[test]
fn leaving_the_list_after_typing_keeps_the_text() {
    let (doc, handle, session, mut tree) = editor("");
    lists_on(&session, "en-US");
    type_text(&handle, &doc, &session, "- Milk");
    settle(&mut tree);
    session.tick(&handle, &doc);
    handle.select_range(0, 0);
    handle.remove_from_list();
    settle(&mut tree);
    session.tick(&handle, &doc);
    assert_eq!(plain(&doc), "Milk");
}

// ── Names in italics ─────────────────────────────────────────────────────

use skribisto_model::mentions::{DiscoverableEntity, ItalicNames};

use super::range_is_italic;
use crate::mentions::ItalicNamesSource;

fn entry(id: u64, title: &str, aliases: &[&str]) -> DiscoverableEntity {
    DiscoverableEntity {
        id,
        title: title.to_string(),
        aliases: aliases.iter().map(|a| a.to_string()).collect(),
    }
}

/// Give the session a story bible: `table`, with the entries in `marked` italic.
fn names(session: &TextReplacementSession, table: &[DiscoverableEntity], marked: &[u64]) {
    session.set_italic_names(ItalicNamesSource::fixed(ItalicNames::new(
        table,
        &marked.iter().copied().collect(),
    )));
}

/// The usual fixture: the Nautilus is a ship, written in italics; Nemo is not.
fn ships(session: &TextReplacementSession) {
    names(
        session,
        &[entry(1, "Nautilus", &[]), entry(2, "Nemo", &[])],
        &[1],
    );
}

/// Type `s` at the caret one key at a time, **reported as typing**, the way the
/// keyboard reaches a writing surface, ticking the session after each.
fn type_keys(handle: &EditorHandle, doc: &TextDocument, session: &TextReplacementSession, s: &str) {
    session.tick(handle, doc);
    for c in s.chars() {
        let at = handle.cursor_position();
        handle.replace_range_from(at, at, &c.to_string(), EditSource::Keyboard);
        session.tick(handle, doc);
    }
}

/// Backspace: the character before the caret goes, as typing would take it.
fn backspace(handle: &EditorHandle, doc: &TextDocument, session: &TextReplacementSession) {
    let end = handle.cursor_position();
    handle.replace_range(end - 1, end, "");
    session.tick(handle, doc);
}

fn italic(doc: &TextDocument, start: usize, end: usize) -> bool {
    range_is_italic(doc, start, end)
}

#[test]
fn a_marked_name_turns_italic_when_the_writer_closes_it() {
    let (doc, handle, session, _tree) = editor("");
    ships(&session);
    type_keys(&handle, &doc, &session, "aboard the Nautilus ");
    assert_eq!(plain(&doc), "aboard the Nautilus ");
    assert!(italic(&doc, 11, 19), "the name");
    assert!(!italic(&doc, 0, 11), "nothing before it");
    assert_eq!(
        handle.cursor_position(),
        20,
        "the caret stays after the space"
    );
    assert!(
        !handle.has_selection().get(),
        "and nothing is left selected"
    );
}

/// Not before the word is closed: mid-word the name could still be a longer word.
#[test]
fn nothing_turns_italic_before_the_delimiter() {
    let (doc, handle, session, _tree) = editor("");
    ships(&session);
    type_keys(&handle, &doc, &session, "the Nautilus");
    assert!(!italic(&doc, 4, 12));
}

/// The delimiter stays roman, and so does what the writer types next.
#[test]
fn the_delimiter_and_what_follows_stay_roman() {
    let (doc, handle, session, _tree) = editor("");
    ships(&session);
    type_keys(&handle, &doc, &session, "the Nautilus, then more");
    assert!(italic(&doc, 4, 12));
    assert!(!italic(&doc, 12, 13), "the comma");
    assert!(!italic(&doc, 13, 23), "the words after it");
}

/// A format change does not move the content revision: the session cannot see its
/// own edit coming back as a change.
#[test]
fn a_format_change_does_not_move_the_content_revision() {
    let (doc, handle, _session, _tree) = editor("the Nautilus ");
    let before = doc.content_revision();
    super::set_range_italic(&handle, 4, 12, true);
    assert!(italic(&doc, 4, 12));
    assert_eq!(doc.content_revision(), before);
}

/// Ctrl+Z straight after takes back the italics, and only them: the name and the
/// space the writer typed stay.
#[test]
fn ctrl_z_right_after_takes_back_only_the_italics() {
    let (doc, handle, session, _tree) = editor("");
    ships(&session);
    type_keys(&handle, &doc, &session, "the Nautilus ");
    assert!(italic(&doc, 4, 12));
    handle.undo();
    session.tick(&handle, &doc);
    assert_eq!(
        plain(&doc),
        "the Nautilus ",
        "the typing is not undone with it"
    );
    assert!(!italic(&doc, 4, 12));
}

/// Backspace straight after takes the delimiter, as it always does, and the
/// italics with it.
#[test]
fn backspace_right_after_sets_the_name_back_in_roman() {
    let (doc, handle, session, _tree) = editor("");
    ships(&session);
    type_keys(&handle, &doc, &session, "the Nautilus ");
    backspace(&handle, &doc, &session);
    assert_eq!(plain(&doc), "the Nautilus");
    assert!(!italic(&doc, 4, 12));
}

/// Having taken them back, typing the delimiter again leaves the name roman.
#[test]
fn the_name_does_not_turn_italic_again_after_a_revert() {
    let (doc, handle, session, _tree) = editor("");
    ships(&session);
    type_keys(&handle, &doc, &session, "the Nautilus ");
    backspace(&handle, &doc, &session);
    type_keys(&handle, &doc, &session, " ");
    assert_eq!(plain(&doc), "the Nautilus ");
    assert!(!italic(&doc, 4, 12), "the writer already said no");
    // One-shot: the next time the name is typed, it turns italic again.
    type_keys(&handle, &doc, &session, "and the Nautilus ");
    assert!(italic(&doc, 21, 29));
}

/// Typing on after the italics accepts them: a later Backspace deletes a character
/// and leaves the name as it is.
#[test]
fn typing_on_keeps_the_italics() {
    let (doc, handle, session, _tree) = editor("");
    ships(&session);
    type_keys(&handle, &doc, &session, "the Nautilus s");
    backspace(&handle, &doc, &session);
    assert!(italic(&doc, 4, 12));
}

/// Already italic: nothing to do, and so nothing for Backspace to take back.
#[test]
fn an_already_italic_name_is_left_alone() {
    let (doc, handle, session, _tree) = editor("the Nautilus");
    ships(&session);
    // The writer set it in italics themselves.
    super::set_range_italic(&handle, 4, 12, true);
    handle.select_range(12, 12);
    type_keys(&handle, &doc, &session, " ");
    assert!(italic(&doc, 4, 12));
    backspace(&handle, &doc, &session);
    assert_eq!(plain(&doc), "the Nautilus");
    assert!(
        italic(&doc, 4, 12),
        "no revert was armed, so the Backspace only deleted the space"
    );
}

/// The story bible's rule: capitals count.
#[test]
fn case_counts() {
    let (doc, handle, session, _tree) = editor("");
    names(&session, &[entry(1, "Hope", &[])], &[1]);
    type_keys(&handle, &doc, &session, "with hope ");
    assert!(!italic(&doc, 5, 9), "an ordinary word");
    type_keys(&handle, &doc, &session, "aboard Hope ");
    assert!(italic(&doc, 17, 21), "the ship");
}

#[test]
fn a_multi_word_name_turns_italic_whole() {
    let (doc, handle, session, _tree) = editor("");
    names(&session, &[entry(1, "Le Grand Bleu", &[])], &[1]);
    type_keys(&handle, &doc, &session, "sur Le Grand ");
    assert!(!italic(&doc, 4, 12), "half a name is no name");
    type_keys(&handle, &doc, &session, "Bleu.");
    assert!(italic(&doc, 4, 17));
    assert!(!italic(&doc, 17, 18));
}

#[test]
fn an_alias_turns_italic_too() {
    let (doc, handle, session, _tree) = editor("");
    names(
        &session,
        &[entry(1, "The Daily Prophet", &["Prophet"])],
        &[1],
    );
    type_keys(&handle, &doc, &session, "read the Prophet ");
    assert!(italic(&doc, 9, 16));
}

/// Longest wins, as in the story bible: Grace Kelly the character beats Kelly the
/// ship, so her name stays roman.
#[test]
fn the_longest_name_wins() {
    let (doc, handle, session, _tree) = editor("");
    names(
        &session,
        &[entry(1, "Grace Kelly", &[]), entry(2, "Kelly", &[])],
        &[2],
    );
    type_keys(&handle, &doc, &session, "met Grace Kelly ");
    assert!(!italic(&doc, 4, 15));
    type_keys(&handle, &doc, &session, "on the Kelly ");
    assert!(italic(&doc, 23, 28));
}

#[test]
fn an_unmarked_name_stays_roman() {
    let (doc, handle, session, _tree) = editor("");
    ships(&session);
    type_keys(&handle, &doc, &session, "said Nemo ");
    assert!(!italic(&doc, 5, 9));
}

/// Until the story bible's first scan lands the table is empty, and nothing happens.
#[test]
fn no_names_yet_means_nothing_happens() {
    let (doc, handle, session, _tree) = editor("");
    names(&session, &[entry(1, "Nautilus", &[])], &[]);
    type_keys(&handle, &doc, &session, "the Nautilus ");
    assert!(!italic(&doc, 4, 12));
}

/// The mark on the tag is the switch: the project's custom-replacements switch off
/// does not stop it.
#[test]
fn the_custom_replacements_switch_does_not_gate_the_italics() {
    let (doc, handle, session, _tree) = editor_with_switch("", false);
    ships(&session);
    type_keys(&handle, &doc, &session, "the Nautilus ");
    assert!(italic(&doc, 4, 12));
}

/// Pasted text is the writer's to format, even when it ends in a name and a space.
#[test]
fn pasted_text_is_not_italicised() {
    let (doc, handle, session, _tree) = editor("");
    ships(&session);
    session.tick(&handle, &doc);
    handle.replace_range_from(0, 0, "aboard the Nautilus ", EditSource::Clipboard);
    session.tick(&handle, &doc);
    assert!(!italic(&doc, 11, 19));
}

/// Text that arrives with no report at all (moved by drag and drop) is not typing
/// either.
#[test]
fn unreported_text_is_not_italicised() {
    let (doc, handle, session, _tree) = editor("");
    ships(&session);
    type_text(&handle, &doc, &session, "the Nautilus ");
    assert!(!italic(&doc, 4, 12));
}

/// The same guard covers the lexicon: a paste ending in a trigger and a space is a
/// quotation, not shorthand.
#[test]
fn a_paste_does_not_fire_a_lexicon_rule() {
    let (doc, handle, session, _tree) = editor("");
    session.tick(&handle, &doc);
    handle.replace_range_from(0, 0, "I saw btw ", EditSource::Clipboard);
    session.tick(&handle, &doc);
    assert_eq!(plain(&doc), "I saw btw ");
    // …and typing it still does.
    type_keys(&handle, &doc, &session, "and btw ");
    assert!(
        plain(&doc).ends_with("and by the way "),
        "{:?}",
        plain(&doc)
    );
}

/// Two panes on one document share the session. The idle pane ticking first must not
/// claim the keystroke typed in the other: before the focus gate it read its own
/// caret, found it had not moved, used up the revision, and the rule never fired.
#[test]
fn only_the_focused_pane_acts() {
    let (doc, handle, session, mut tree) = editor("");
    let other = RichTextEditor::editor(doc.clone());
    let idle = other.handle();
    tree.add(other);
    tree.layout(SizeProposal::exact(600.0, 400.0));
    idle.focused_signal().set(false);
    ships(&session);

    session.tick(&idle, &doc);
    session.tick(&handle, &doc);
    for c in "I saw btw on the Nautilus ".chars() {
        let at = handle.cursor_position();
        handle.replace_range_from(at, at, &c.to_string(), EditSource::Keyboard);
        // The idle pane first, as a frame may well order them.
        session.tick(&idle, &doc);
        session.tick(&handle, &doc);
    }
    assert_eq!(plain(&doc), "I saw by the way on the Nautilus ");
    assert!(italic(&doc, 24, 32));
}
