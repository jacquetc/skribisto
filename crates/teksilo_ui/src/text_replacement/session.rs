// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The per-document state machine around [`engine`](super::engine): decide when
//! to ask it, apply what it answers, and let the writer take it back.
//!
//! One session per open document, held beside the document itself and shared by
//! every editor showing it (a scene's prose and its synopsis get their own).
//!
//! ## Driven from the frame tick, NOT from `on_change`
//!
//! [`TextReplacementSession::tick`] runs from a frame-tick effect, exactly as
//! [`SpellSession`](crate::spellcheck::SpellSession) does, and notices an edit by
//! comparing the document's revision against the last one it saw.
//!
//! It must not run from the editor's `on_change`. That callback is invoked from
//! inside `frame_loop::tick`, which holds a `borrow_mut` on the editor's state
//! for its whole duration — so **every** `EditorHandle` method panics there:
//! `cursor_position`, `has_selection`, `is_composing`, `replace_range`. Doing the
//! work from `on_change` crashed the app on the first character typed. A frame
//! tick fires after that borrow is released, which is why the spell session has
//! always been wired this way.
//!
//! ## Why the caret has to have moved forward
//!
//! `on_change` says only "the content changed", not what changed, and it is
//! **batched per frame** — a fast typist can land two characters in one call.
//! The session therefore gates on the caret having advanced since the previous
//! call rather than on it having advanced by exactly one: an insertion moves it
//! forward, a deletion or a replaced selection does not. Without that gate,
//! deleting the "x" out of "btwx " would leave text that ends in a fired
//! trigger and expand it, which is not something the writer typed.
//!
//! ## Applying the rule
//!
//! The delimiter is replaced along with the trigger and immediately re-added
//! (`"btw "` → `"by the way "`) rather than the trigger alone. Two reasons:
//! [`EditorHandle::replace_range`] leaves the caret after the inserted text, so
//! replacing just the trigger would strand the caret *before* the space the
//! writer typed; and one call is one undo entry, so a single Ctrl+Z takes the
//! whole expansion back.
//!
//! ## Backspace-revert
//!
//! After a rule fires, a `Backspace` pressed immediately after it puts the
//! trigger back — the escape hatch for "that is not what I meant". It is
//! deliberately narrow: only the very next content change is eligible, and only
//! if the document is in exactly the state the fire left it in minus the
//! delimiter. See [`PendingRevert`].
//!
//! ## Lists
//!
//! A paragraph typed as `- `, `* ` or `1. ` becomes a list: the typed characters
//! go and the paragraph joins a bulleted or numbered list, as one undo entry, so
//! Ctrl+Z puts the characters back as text. A Backspace right after does the same
//! thing, the way it takes back a lexicon expansion. It needs a check of its own
//! ([`PendingList`]): the editor answers a Backspace at the start of a list item
//! by taking the paragraph out of the list, which changes formatting and no text,
//! so the document revision every other check reads does not move.
//!
//! ## Names in italics
//!
//! A story bible entry whose tag asks for it (a ship, a newspaper, a novel) has its
//! name set in italics the moment the writer closes it with a delimiter. The match is
//! the story bible's own ([`ItalicNames`](skribisto_model::mentions::ItalicNames)), so
//! case counts and the longest name wins, unlike the lexicon. Only the name is
//! formatted: the delimiter stays roman, so what the writer types next does too, since
//! the typing format follows the character before the caret. It is a format change,
//! made with the caret restored, as its own undo step, so Ctrl+Z takes back the italics
//! and nothing else. Backspace straight after takes them back too, the way it takes
//! back an expansion ([`PendingItalic`]). It is not behind the project's
//! custom-replacements switch: the mark on the tag is the switch.
//!
//! ## Suggesting a name
//!
//! With the writer's setting on, the rest of a story bible name they are typing is shown
//! in grey after the caret ([`suggest_name`](TextReplacementSession::suggest_name)), for
//! Tab to accept. The rule is the model's ([`NameSuggestions`](skribisto_model::name_suggestion::NameSuggestions));
//! this side decides when to ask it: after a typed change this session looked at, in the
//! focused editor, with no selection, no composition and nothing to redo, and only where
//! the name picker is offered (the wiring passes no switch for a scratchpad). The editor
//! keeps the suggestion while the writer types its next letters and drops it on its own
//! when anything else happens, so a renewal is setting it again after each letter, with
//! the same announcement, and nothing is done on a keystroke that matches no name.
//!
//! Tab ([`accept_name`](TextReplacementSession::accept_name)) writes the whole name over
//! the typed letters with the name picker's own call, so the text, the italics and the
//! undo step are the picker's: one Ctrl+Z gives back the letters as typed. The write is
//! the session's own: it is not reported as an arrival, and the revision and caret are
//! taken as seen, so the next keystroke is judged on its own (a space after the name is
//! typing, and the italics rule finds the name italic already). Escape
//! ([`decline_name`](TextReplacementSession::decline_name)) stops suggestions until the
//! writer leaves the word, the way a reverted italic stays roman at its spot.
//!
//! ## Typed text only, in the editor the writer is in
//!
//! The editors report what arrived and how ([`note_arrival`](TextReplacementSession::note_arrival)).
//! A change that brought in pasted, dropped or programmatic text fires nothing: the
//! writer did not type it. The italics go further and need typing to have been
//! reported, because moving text by drag and drop reports nothing at all.
//!
//! One session serves every editor of a document, and each one ticks it. Only the
//! focused one acts: the first to tick after a keystroke would otherwise read its own
//! caret, which in a split view is not where the writer is typing.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use teksilo::prelude::*;
use teksilo::text_document::TextDocument;
use teksilo::widgets::EditSource;
use teksilo::widgets::rich_text::{EditorHandle, InlineSuggestion};

use teksilo::text_document::matching::FoldLocale;

use super::engine::TextReplacementEngine;
use super::typography::{SmartPunctuationFlags, TypographyEngine};
use crate::mentions::ItalicNamesSource;
use crate::settings::TextReplacementRulesViewModel;

/// What a fired rule left behind, so the next keystroke can undo it.
///
/// Held for exactly one content change. The `revision` is the document's
/// revision *after* the fire was applied: a callback that observes the same
/// revision is the fire's own echo and changes nothing, while the first
/// callback observing a different one is the writer's next edit — the only one
/// that may revert.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PendingRevert {
    /// Character position where the replacement starts.
    span_start: usize,
    /// Character count of the inserted replacement.
    replacement_chars: usize,
    /// The replacement text, re-checked against the document before reverting
    /// so an unrelated edit of the same length cannot be mistaken for the fire.
    replacement: String,
    /// The trigger exactly as the writer typed it — what goes back.
    typed: String,
    /// `TextDocument::content_revision` immediately after the fire.
    revision: u64,
    /// A different revert shape, for a substitution that inserted **more**
    /// characters than the writer typed — the French guillemet plus its inner
    /// no-break space (`"` → `«\u{202F}` / `\u{202F}»`). A lexicon revert fires
    /// when the writer deletes the *delimiter* the fire re-added; there is no
    /// delimiter here, so instead: the moment the writer backspaces into the
    /// substitution (deleting its last character), collapse the whole thing back
    /// to the one `typed` glyph. Without this, one Backspace removes only the
    /// visible mark and strands the invisible no-break space.
    collapse: bool,
}

/// A list just made from `- `, `* ` or `1. `, so a Backspace right after can
/// put the typed characters back.
///
/// Live only until the document's text changes: typing into the new item is
/// accepting the list. While it lives, the session looks at the caret's list
/// whenever the editor's formatting moves ([`EditorHandle::format_version`]),
/// and once the paragraph has left the list with nothing typed into it, the
/// writer pressed Backspace (or took the list off by hand straight away) and
/// the characters go back.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PendingList {
    /// Where the typed characters stood, which is where the empty item starts.
    span_start: usize,
    /// The characters the list replaced.
    typed: String,
    /// `TextDocument::content_revision` right after the list was made.
    revision: u64,
    /// The editor's format version last looked at, so the list is looked up
    /// once per formatting change rather than on every frame.
    format_seen: u64,
}

/// A trigger that must not fire again at this exact spot.
///
/// Set by a revert: the writer has just said "no" to this expansion, so
/// re-typing the delimiter they deleted must give them the delimiter, not the
/// expansion back. One-shot — it is consumed by the fire it suppresses, and
/// dropped as soon as anything else happens.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Suppressed {
    /// Character position the trigger starts at.
    span_start: usize,
    /// Lowercased trigger, matching the engine's own case-insensitive key.
    key: String,
}

/// A name just set in italics, so a Backspace right after can set it back.
///
/// The sibling of [`PendingRevert`], with the same lifetime: held for exactly one
/// content change, and the change that may revert is "the writer deleted the delimiter
/// that closed the name". What goes back is the format, not text: the delimiter's
/// deletion stands, as it does for an expansion, and the name is roman again.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PendingItalic {
    /// Character range of the name.
    name_start: usize,
    name_end: usize,
    /// The name as it was typed, re-read before reverting so an unrelated edit that
    /// leaves the caret in the same place cannot be mistaken for the Backspace.
    name: String,
    /// `TextDocument::content_revision` right after the italics. A format change does
    /// not move it, so this is the revision of the keystroke that closed the name.
    revision: u64,
}

/// A name that must not turn italic again at this exact spot: the writer has just
/// taken the italics back. One-shot, like [`Suppressed`].
#[derive(Clone, Debug, PartialEq, Eq)]
struct SuppressedItalic {
    name_start: usize,
    name_end: usize,
}

/// The name suggestion last put up after the caret, for Tab and Escape to act on.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SuggestedName {
    /// Where the typed prefix starts.
    start: usize,
    /// Where the last word of the typed prefix starts: the word an Escape turns
    /// suggestions off in.
    word_start: usize,
    /// The caret when it was put up, after the typed prefix.
    caret: usize,
    /// The whole name, and the rest of it shown after the caret.
    name: String,
    remainder: String,
    italic: bool,
}

/// How the text that changed the document since the last look got there, as the
/// editors reported it. See [`TextReplacementSession::note_arrival`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Arrivals {
    /// Typed: at the keyboard, through an input method, by dictation or by an
    /// assistive technology, which for some writers is how they type.
    typed: bool,
    /// Pasted, or written by the application or a system writing assistant.
    other: bool,
}

/// Per-document replace-while-typing state.
///
/// Cloneable by `Rc` at the call site (`Option<Rc<TextReplacementSession>>`,
/// mirroring how the spell session is threaded), so every editor over one
/// document shares one state machine.
pub struct TextReplacementSession {
    vm: TextReplacementRulesViewModel,
    /// Recompiled when the lexicon or the master switch changes; see
    /// [`refresh_engine`](Self::refresh_engine).
    engine: RefCell<TextReplacementEngine>,
    /// The `(lexicon version, master switch)` the engine was compiled from.
    compiled_from: Cell<(u64, bool)>,
    /// The document's BCP-47 language tag, pushed in by the open-docs store and
    /// re-pushed when the writer changes an item's language. Decides how case is
    /// folded and propagated — it is what makes a Turkish trigger match at all
    /// (see `skribisto_model::casing`).
    locale: RefCell<String>,
    /// The locale the current engine was compiled for, so a language change
    /// forces a recompile the same way a lexicon edit does.
    compiled_locale: RefCell<String>,
    /// The locale's punctuation rules — quotes, dashes, the ellipsis, French
    /// spacing, Arabic's own marks. Rebuilt whenever the locale or the project's
    /// flags change; see [`set_punctuation`](Self::set_punctuation).
    typography: RefCell<TypographyEngine>,
    /// Which punctuation rules this project wants on, pushed in from the
    /// `SmartPunctuation` row. `None` until the store has resolved it, which is
    /// **not** the same as "all off" — it means "do not substitute anything
    /// yet", so a document opened before the row loads is never silently
    /// rewritten under a guess.
    punctuation: RefCell<Option<SmartPunctuationFlags>>,
    /// The `(flags, locale)` the typography engine was compiled from.
    ///
    /// The **locale is always part of the key**, even when the flags are still
    /// `None`. It has to be: a paragraph rule that gates on the language rather
    /// than on a flag — Spanish's `¿`, Arabic's mirrored marks — fires from an
    /// engine built with only the locale, so a locale change while the flags are
    /// unresolved must still force a rebuild. A key that dropped the locale
    /// alongside the flags left the engine pinned to whatever locale it was
    /// first built with (`""`), and Spanish never fired in a project whose
    /// punctuation row had not yet loaded when its language was set.
    compiled_punctuation: RefCell<Option<(Option<SmartPunctuationFlags>, String)>>,
    pending: RefCell<Option<PendingRevert>>,
    pending_list: RefCell<Option<PendingList>>,
    suppressed: RefCell<Option<Suppressed>>,
    /// The story bible's names to set in italics, handed in by the open-docs store.
    /// `None` on a document with no project around it.
    italic_names: RefCell<Option<ItalicNamesSource>>,
    pending_italic: RefCell<Option<PendingItalic>>,
    suppressed_italic: RefCell<Option<SuppressedItalic>>,
    /// What arrived since the last change this session looked at.
    arrivals: Cell<Arrivals>,
    /// The typed change the last tick looked at, as `(revision, caret)`, for the name
    /// suggestion asked for right after it. Taken by [`suggest_name`](Self::suggest_name).
    typed_at: Cell<Option<(u64, usize)>>,
    /// The name suggestion last put up.
    suggested: RefCell<Option<SuggestedName>>,
    /// The start of the word in which the writer turned a suggestion down with Escape:
    /// none is made again until the caret leaves it.
    declined_at: Cell<Option<usize>>,
    /// Caret position at the previous tick; `None` until the first one.
    last_caret: Cell<Option<usize>>,
    /// Document revision at the previous tick. Most frames change nothing, so
    /// this is the early-out that keeps the per-frame cost to one field read.
    last_revision: Cell<Option<u64>>,
    /// Set while this session is itself mutating the document, so the change
    /// notification that mutation provokes cannot re-enter the machine. The
    /// revision check would catch a re-entrant call anyway, but only after it
    /// had already read the document back mid-edit.
    applying: Cell<bool>,
}

impl TextReplacementSession {
    /// A session over `vm`'s lexicon. The engine is compiled lazily on the
    /// first change rather than here, so opening a document costs nothing when
    /// the writer never types in it.
    pub fn new(vm: TextReplacementRulesViewModel) -> Rc<Self> {
        Rc::new(Self {
            vm,
            engine: RefCell::new(TextReplacementEngine::default()),
            // A version the lexicon cannot be at, so the first change always
            // compiles. `(0, false)` would not do: 0 IS the version a freshly
            // opened project's lexicon sits at, so an engine that had never been
            // built would look current and the first rule would never fire.
            compiled_from: Cell::new((u64::MAX, false)),
            locale: RefCell::new(String::new()),
            // Deliberately not equal to `locale`'s initial value, so the very
            // first refresh compiles rather than believing itself current.
            compiled_locale: RefCell::new("\u{0}unset".to_string()),
            // Explicitly all-off, NOT `TypographyEngine::default()`. That
            // default carries `SmartPunctuationFlags::default()`, which is
            // everything **on** — the right default for the app-level
            // preference, and exactly wrong here: it would substitute
            // punctuation in the window between the document opening and its
            // settings resolving, in a project that may want none.
            typography: RefCell::new(TypographyEngine::new("", SmartPunctuationFlags::all_off())),
            punctuation: RefCell::new(None),
            compiled_punctuation: RefCell::new(None),
            pending: RefCell::new(None),
            pending_list: RefCell::new(None),
            suppressed: RefCell::new(None),
            italic_names: RefCell::new(None),
            pending_italic: RefCell::new(None),
            suppressed_italic: RefCell::new(None),
            arrivals: Cell::new(Arrivals::default()),
            typed_at: Cell::new(None),
            suggested: RefCell::new(None),
            declined_at: Cell::new(None),
            last_caret: Cell::new(None),
            last_revision: Cell::new(None),
            applying: Cell::new(false),
        })
    }

    /// One frame. Cheap and safe to call unconditionally — it returns
    /// immediately unless the document actually changed since the last tick.
    ///
    /// Called from a frame-tick effect (see `tabs::shared::editor`), never from
    /// `on_change`; see the module documentation for why that distinction is
    /// load-bearing rather than stylistic.
    pub fn tick(&self, handle: &EditorHandle, doc: &TextDocument) {
        // Our own edit, coming back around. Nothing to decide.
        if self.applying.get() {
            return;
        }
        // Only the editor the writer is typing in. Every editor of this document
        // ticks the one session, and the first to tick after a keystroke would claim
        // the change: an idle pane of a split view read its own caret, found it had
        // not advanced, and the rule never fired in the pane being typed in. Before
        // the early-out below, so an unfocused editor cannot use up the revision.
        if !handle.focused_signal().get() {
            return;
        }
        // Before the early-out: the Backspace this waits for changes no text.
        if self.try_revert_list(handle, doc) {
            return;
        }
        // The early-out: nothing has been typed since the last frame.
        let revision = doc.content_revision();
        if self.last_revision.replace(Some(revision)) == Some(revision) {
            return;
        }
        // How this change arrived. Taken whatever happens below, so it describes one
        // change and never leaks into the next.
        let arrivals = self.arrivals.take();
        // Mid-composition text is provisional — a Japanese or Korean writer is
        // still choosing characters, and expanding one out from under them would
        // break the IME's own editing model.
        if handle.is_composing() {
            return;
        }
        // An undo or a redo is not typing, though it changes the text and often
        // moves the caret forward: undoing a deletion puts the caret after what it
        // restores, so the `- ` a list was made from comes back with the caret
        // behind it and would make the list again, and a restored `btw ` would
        // expand. A history step leaves something to redo; a keystroke clears it.
        // Nothing pending outlives it either: what it was about has just moved.
        if doc.can_redo() {
            self.last_caret.set(Some(handle.cursor_position()));
            self.pending.borrow_mut().take();
            self.pending_list.borrow_mut().take();
            self.pending_italic.borrow_mut().take();
            self.declined_at.set(None);
            return;
        }

        let caret = handle.cursor_position();
        let advanced = self
            .last_caret
            .replace(Some(caret))
            .is_some_and(|p| caret > p);

        // A pending revert outlives only the fire's own echo. The first change
        // that moves the document past it is the writer's, and is the one — the
        // only one — that may revert.
        if let Some(pending) = self.take_pending_if_settled(doc)
            && self.try_revert(handle, doc, &pending, caret)
        {
            return;
        }
        // The italics' own revert, on the same terms.
        if let Some(pending) = self.take_pending_italic_if_settled(doc)
            && self.try_revert_italic(handle, doc, &pending, caret)
        {
            return;
        }

        if !advanced || handle.has_selection().get() {
            return;
        }
        // Text the writer did not type: a paste, or something the application or a
        // writing assistant put there. A paste ending in `btw ` is a quotation, not
        // shorthand, and a pasted ship's name is the writer's to format.
        if arrivals.other {
            self.suppressed.borrow_mut().take();
            self.suppressed_italic.borrow_mut().take();
            self.declined_at.set(None);
            return;
        }
        // Typing forward: the one kind of change a name may be suggested after, once the
        // rules below have had it (any of them that writes moves the revision past this).
        if arrivals.typed {
            self.typed_at.set(Some((revision, caret)));
        }
        self.refresh_engine();
        self.refresh_typography();
        // The lexicon first, and at most one of the two per keystroke.
        //
        // Both can match the same character — typing `dbl.` ends a lexicon
        // trigger *and* could begin an ellipsis. The lexicon wins because it is
        // the writer's own explicit instruction, where typography is a house
        // convention; and only one fires because each leaves a pending revert
        // behind, and two in one tick would make Backspace undo the wrong half.
        if self.try_fire(handle, doc, caret) {
            return;
        }
        // A name closed by this keystroke. It changes formatting and no text, so the
        // rules below still see the text as typed and may still act on the same
        // keystroke: a closing quote curls after an italic name as after any word.
        if arrivals.typed {
            self.try_italic(handle, doc, caret);
        }
        // Before the other paragraph rules, though the two never compete: the
        // engine leaves `- ` to the dialogue dash wherever that one fires.
        if self.try_list_start(handle, doc, caret) {
            return;
        }
        // Paragraph rules before the stateless ones. They know strictly more —
        // a dialogue dash has to be the whole paragraph so far, Spanish's `¿`
        // spans back to where the clause began — so when both could match, the
        // one with more context is the one that should decide.
        if self.try_paragraph(handle, doc, caret) {
            return;
        }
        self.try_typography(handle, doc, caret);
    }

    /// Suggest the rest of a story bible name after the caret, if the change [`tick`](Self::tick)
    /// just looked at was typed and the text before the caret calls for one. Called from
    /// the frame tick right after `tick`, by an editor where names may be suggested and
    /// while the writer's setting is on. See the module docs.
    ///
    /// Sets the suggestion again on each letter the writer types into it, with the same
    /// announcement, which the editor neither repaints nor announces again. Does nothing
    /// when no name is called for: the editor has already dropped the last one.
    pub fn suggest_name(&self, handle: &EditorHandle, doc: &TextDocument) {
        // Only the editor the writer is in, checked before the change is taken: an idle
        // pane of a split view ticking first must not use it up.
        if self.applying.get() || !handle.focused_signal().get() {
            return;
        }
        let Some((revision, caret)) = self.typed_at.take() else {
            return;
        };
        // A rule rewrote what was typed, or the caret has moved since.
        if doc.content_revision() != revision || handle.cursor_position() != caret {
            return;
        }
        if handle.has_selection().get()
            || handle.is_composing()
            || !crate::shared::editor_writes::accepts_writes(handle)
        {
            return;
        }
        let Some(source) = self.italic_names.borrow().clone() else {
            return;
        };
        let names = source.suggestions();
        if names.is_empty() {
            return;
        }
        let window_chars = names.window_chars();
        if let Some(word_start) = self.declined_at.get() {
            let still_in_word = caret > word_start
                && caret - word_start <= window_chars
                && text_before(doc, caret, caret - word_start)
                    .is_some_and(|typed| skribisto_model::name_suggestion::is_one_word(&typed));
            if still_in_word {
                return;
            }
            self.declined_at.set(None);
        }
        let in_block = doc.cursor_at(caret).position_in_block();
        let Some(window) = text_before(doc, caret, in_block.min(window_chars)) else {
            return;
        };
        let locale = FoldLocale::from_tag(&self.locale.borrow());
        let Some(found) = names.suggest(&window, locale) else {
            return;
        };
        // Accepting writes the name over the typed letters. Where the writer typed them
        // otherwise (without the accents), that takes letters away, which "Always
        // forward" forbids: no suggestion there.
        if !found.typed_as_stored && !crate::shared::editor_writes::accepts_deletions(handle) {
            return;
        }
        let Some(start) = caret.checked_sub(found.typed_chars) else {
            return;
        };
        let last_word = window
            .chars()
            .rev()
            .take(found.typed_chars)
            .take_while(|c| !skribisto_model::replacement::is_delimiter(*c))
            .count();
        let announcement: String =
            tr!(name_suggestion_announcement(name = found.name.clone())).into();
        // Whether it is drawn is the editor's business: where it cannot be (text after the
        // caret, a table, a block quotation, right-to-left text), Tab and Escape never
        // reach the session for it. Kept all the same, since the placement is checked
        // again when the key comes, against a layout that may since have caught up.
        let _drawn = handle.set_inline_suggestion(
            InlineSuggestion::new(found.remainder.clone(), announcement).italic(found.italic),
        );
        *self.suggested.borrow_mut() = Some(SuggestedName {
            start,
            word_start: caret - last_word,
            caret,
            name: found.name,
            remainder: found.remainder,
            italic: found.italic,
        });
    }

    /// The writer pressed Tab on the suggested name: write the whole name over what they
    /// typed of it, as the name picker writes a name, and take the change as seen. `shown`
    /// is what the editor still showed, which is shorter than what was suggested when the
    /// writer typed its first letters in the meantime.
    pub fn accept_name(&self, handle: &EditorHandle, doc: &TextDocument, shown: &InlineSuggestion) {
        let Some(made) = self.suggested.borrow_mut().take() else {
            return;
        };
        let suggested = made.remainder.chars().count();
        let left = shown.text().chars().count();
        if left > suggested || !made.remainder.ends_with(shown.text()) {
            return;
        }
        let caret = made.caret + (suggested - left);
        if handle.cursor_position() != caret
            || !crate::shared::editor_writes::accepts_writes(handle)
        {
            return;
        }
        self.apply(|| {
            crate::story_bible::name_picker::write_name(
                handle,
                made.start,
                caret,
                &made.name,
                made.italic,
            )
        });
        // The session's own write, seen: neither typing for the rules nor a paste that
        // would keep them from the next keystroke.
        self.arrivals.take();
        self.typed_at.set(None);
        self.last_caret.set(Some(handle.cursor_position()));
        self.last_revision.set(Some(doc.content_revision()));
    }

    /// The writer pressed Escape on the suggested name: suggest nothing more in this word.
    pub fn decline_name(&self) {
        if let Some(made) = self.suggested.borrow_mut().take() {
            self.declined_at.set(Some(made.word_start));
        }
    }

    /// Hand the session the story bible's names to set in italics. Idempotent; the
    /// source reads the latest scan by itself.
    pub fn set_italic_names(&self, names: ItalicNamesSource) {
        *self.italic_names.borrow_mut() = Some(names);
    }

    /// An editor reports text arriving, with the channel it came through. Wired to
    /// each editor's `on_text_inserted` (see [`arrival_listener`](Self::arrival_listener)).
    ///
    /// What the session does itself is not reported: its own insertions are
    /// programmatic, and counting them would make the next keystroke look pasted.
    pub fn note_arrival(&self, source: EditSource) {
        if self.applying.get() {
            return;
        }
        let mut a = self.arrivals.get();
        match source {
            EditSource::Keyboard
            | EditSource::Ime
            | EditSource::Dictation
            | EditSource::Accessibility => a.typed = true,
            EditSource::Clipboard | EditSource::Programmatic | EditSource::WritingTools => {
                a.other = true
            }
        }
        self.arrivals.set(a);
    }

    /// [`note_arrival`](Self::note_arrival) as an `on_text_inserted` callback. Holds the
    /// session weakly: the editor stores the callback, and the session outliving its
    /// editors is the open-docs store's business, not the editor's.
    pub fn arrival_listener(self: &Rc<Self>) -> impl Fn(EditSource, usize) + 'static {
        let weak = Rc::downgrade(self);
        move |source, _chars| {
            if let Some(session) = weak.upgrade() {
                session.note_arrival(source);
            }
        }
    }

    /// Set the document's language tag. Cheap and idempotent; a real change
    /// invalidates the compiled engine so the next tick rebuilds it.
    ///
    /// Pushed rather than pulled because the effective language of an item is
    /// resolved against the whole binder (item's own tag, else the Work's), and
    /// the open-docs store already does that work for spell-check.
    pub fn set_locale(&self, tag: &str) {
        let mut locale = self.locale.borrow_mut();
        if *locale != tag {
            *locale = tag.to_string();
        }
    }

    /// Set which punctuation rules this project wants, from its
    /// `SmartPunctuation` row. Cheap and idempotent, like [`set_locale`].
    ///
    /// `None` means "not resolved yet" and substitutes nothing. It is
    /// deliberately distinct from `Some(everything off)`: a document whose row
    /// has not loaded must not be rewritten under a guess, and once the row
    /// arrives with `override_app_default` false the caller passes the
    /// app-level default rather than this row's inert flags.
    ///
    /// [`set_locale`]: Self::set_locale
    pub fn set_punctuation(&self, flags: Option<SmartPunctuationFlags>) {
        let mut current = self.punctuation.borrow_mut();
        if *current != flags {
            *current = flags;
        }
    }

    /// Rebuild the typography engine when the flags or the locale have moved.
    ///
    /// Separate from [`refresh_engine`](Self::refresh_engine) because the two
    /// have different inputs — the lexicon's version counter versus a pushed
    /// flag set — even though both are recompiled on the same tick.
    fn refresh_typography(&self) {
        let flags = self.punctuation.borrow().clone();
        let locale = self.locale.borrow().clone();
        // The locale is in the key unconditionally — see the field's own note
        // for why collapsing it into the flags was a bug.
        let wanted = (flags.clone(), locale.clone());
        if self.compiled_punctuation.borrow().as_ref() == Some(&wanted) {
            return;
        }
        *self.compiled_punctuation.borrow_mut() = Some(wanted);
        *self.typography.borrow_mut() = match flags {
            Some(flags) => TypographyEngine::new(&locale, flags),
            // Not resolved: an engine with every rule off — but built with the
            // real locale, so a language-only rule (Spanish's `¿`, Arabic's
            // marks) still fires while the flags are pending.
            None => TypographyEngine::new(&locale, SmartPunctuationFlags::all_off()),
        };
    }

    /// The lexicon this session reads. Test-only: the live-editor tests need to
    /// add a rule to the very view-model the session compiles from, and going
    /// through the session keeps them from having to thread a second handle.
    #[cfg(test)]
    pub fn vm_for_test(&self) -> &TextReplacementRulesViewModel {
        &self.vm
    }

    /// The locale the session currently holds — the one the next tick compiles
    /// the engines against. Test-only, for pinning that a language pushed
    /// through the open-docs store actually reaches here.
    #[cfg(test)]
    pub fn locale_for_test(&self) -> String {
        self.locale.borrow().clone()
    }

    /// Recompile the engine when the lexicon, the project's master switch, or
    /// the document's language has changed since it was last built. All plain
    /// reads — cheaper per keystroke than a subscription would be to keep
    /// correct across project switches.
    fn refresh_engine(&self) {
        let enabled = self.vm.enabled_signal().get();
        let version = self.vm.changed_signal().get();
        let locale = self.locale.borrow().clone();
        if self.compiled_from.get() == (version, enabled)
            && *self.compiled_locale.borrow() == locale
        {
            return;
        }
        self.compiled_from.set((version, enabled));
        *self.compiled_locale.borrow_mut() = locale.clone();
        *self.engine.borrow_mut() = if enabled {
            TextReplacementEngine::from_rules_for_locale(&self.vm.rows(), &locale)
        } else {
            // Switched off: an empty engine, so the per-keystroke path is a
            // single `is_empty` check rather than a branch on the flag.
            TextReplacementEngine::default()
        };
    }

    /// Take the pending revert if the document has moved past the fire that
    /// created it, leaving it in place if this callback is that fire's echo.
    fn take_pending_if_settled(&self, doc: &TextDocument) -> Option<PendingRevert> {
        let is_echo = {
            let pending = self.pending.borrow();
            let pending = pending.as_ref()?;
            doc.content_revision() == pending.revision
        };
        if is_echo {
            return None;
        }
        self.pending.borrow_mut().take()
    }

    /// Put the trigger back if this change was exactly "the writer deleted the
    /// delimiter the fire re-added". Returns whether it did.
    fn try_revert(
        &self,
        handle: &EditorHandle,
        doc: &TextDocument,
        pending: &PendingRevert,
        caret: usize,
    ) -> bool {
        // Collapse revert: the writer backspaced into a substitution that
        // inserted more characters than they typed (a spaced guillemet). One
        // Backspace has just removed its last character; finish the job by
        // restoring the single `typed` glyph, so the companion no-break space is
        // not left stranded and one press fully undoes the auto-substitution.
        if pending.collapse && caret + 1 == pending.span_start + pending.replacement_chars {
            let kept = pending.replacement_chars - 1;
            let before = text_before(doc, caret, kept);
            let expected: String = pending.replacement.chars().take(kept).collect();
            if before.as_deref() == Some(expected.as_str()) {
                // ⚠ **`Keyboard`, not `Programmatic`.** What goes back is
                // `pending.typed` — the very characters the writer pressed,
                // being restored because they rejected what this replaced them
                // with. Reporting a revert as the application's own insertion
                // would credit the application with the writer's words, and
                // would mean an autocorrect the writer *undid* still counted
                // against them.
                self.apply(|| {
                    handle.replace_range_from(
                        pending.span_start,
                        caret,
                        &pending.typed,
                        EditSource::Keyboard,
                    )
                });
                self.last_caret.set(Some(handle.cursor_position()));
                self.last_revision.set(Some(doc.content_revision()));
                return true;
            }
            return false;
        }
        if caret != pending.span_start + pending.replacement_chars {
            return false;
        }
        // The caret being in the right place is not enough — an edit elsewhere
        // could leave it there. Read the replacement back and require it to
        // still be exactly what was inserted.
        let before = text_before(doc, caret, pending.replacement_chars);
        if before.as_deref() != Some(pending.replacement.as_str()) {
            return false;
        }
        // `Keyboard` for the same reason as the collapse revert above: these are
        // the writer's own characters going back in.
        self.apply(|| {
            handle.replace_range_from(
                pending.span_start,
                caret,
                &pending.typed,
                EditSource::Keyboard,
            )
        });
        // Re-typing the delimiter now must give the writer the delimiter, not
        // the expansion they just rejected.
        *self.suppressed.borrow_mut() = Some(Suppressed {
            span_start: pending.span_start,
            key: pending.typed.to_lowercase(),
        });
        self.last_caret.set(Some(handle.cursor_position()));
        self.last_revision.set(Some(doc.content_revision()));
        true
    }

    /// Take the pending italics revert if the document has moved past the keystroke
    /// that set them, as [`take_pending_if_settled`](Self::take_pending_if_settled).
    fn take_pending_italic_if_settled(&self, doc: &TextDocument) -> Option<PendingItalic> {
        let is_echo = {
            let pending = self.pending_italic.borrow();
            let pending = pending.as_ref()?;
            doc.content_revision() == pending.revision
        };
        if is_echo {
            return None;
        }
        self.pending_italic.borrow_mut().take()
    }

    /// Set the name back in roman if this change was exactly "the writer deleted the
    /// delimiter that closed it". Returns whether it did.
    fn try_revert_italic(
        &self,
        handle: &EditorHandle,
        doc: &TextDocument,
        pending: &PendingItalic,
        caret: usize,
    ) -> bool {
        if caret != pending.name_end {
            return false;
        }
        let len = pending.name_end - pending.name_start;
        if text_before(doc, caret, len).as_deref() != Some(pending.name.as_str()) {
            return false;
        }
        self.apply(|| set_range_italic(handle, pending.name_start, pending.name_end, false));
        // Typing the delimiter again now must leave the name as the writer just set it.
        *self.suppressed_italic.borrow_mut() = Some(SuppressedItalic {
            name_start: pending.name_start,
            name_end: pending.name_end,
        });
        self.last_caret.set(Some(handle.cursor_position()));
        self.last_revision.set(Some(doc.content_revision()));
        true
    }

    /// Set the story bible name the writer has just closed in italics, if its entry is
    /// marked. Returns whether it did.
    ///
    /// Reads the paragraph before the caret, bounded by the matcher's window, and
    /// formats `[name_start, name_end)` only: never the delimiter, never a name earlier
    /// in the text.
    fn try_italic(&self, handle: &EditorHandle, doc: &TextDocument, caret: usize) -> bool {
        let Some(source) = self.italic_names.borrow().clone() else {
            return false;
        };
        let names = source.current();
        if names.is_empty() {
            self.suppressed_italic.borrow_mut().take();
            return false;
        }
        let in_block = doc.cursor_at(caret).position_in_block();
        let Some(window) = text_before(doc, caret, in_block.min(names.window_chars())) else {
            return false;
        };
        let locale = FoldLocale::from_tag(&self.locale.borrow());
        let Some(name) = names.typed_before(&window, locale) else {
            // Anything else typed ends the one-shot suppression, as for the lexicon.
            self.suppressed_italic.borrow_mut().take();
            return false;
        };
        let window_len = window.chars().count();
        let Some(name_start) = caret.checked_sub(window_len - name.char_start) else {
            return false;
        };
        let name_end = name_start + name.char_len;
        let suppressed = self.suppressed_italic.borrow_mut().take();
        if suppressed
            == Some(SuppressedItalic {
                name_start,
                name_end,
            })
        {
            return false;
        }
        // Already italic (the writer formatted it, or it sits in italic prose): there is
        // nothing to do, and so nothing for Backspace or Ctrl+Z to take back.
        if range_is_italic(doc, name_start, name_end) {
            return false;
        }
        self.apply(|| set_range_italic(handle, name_start, name_end, true));
        *self.pending_italic.borrow_mut() = Some(PendingItalic {
            name_start,
            name_end,
            name: window
                .chars()
                .skip(name.char_start)
                .take(name.char_len)
                .collect(),
            revision: doc.content_revision(),
        });
        self.last_caret.set(Some(handle.cursor_position()));
        self.last_revision.set(Some(doc.content_revision()));
        true
    }

    /// Expand a lexicon rule if one just fired. Returns whether it did, so the
    /// caller knows not to also run a typography rule over the same keystroke.
    fn try_fire(&self, handle: &EditorHandle, doc: &TextDocument, caret: usize) -> bool {
        let fired = {
            let engine = self.engine.borrow();
            if engine.is_empty() {
                // No lexicon to fire — but a suppression left by an earlier
                // revert must not outlive the keystroke it was meant for, or it
                // would silently swallow a real fire once the lexicon comes back.
                self.suppressed.borrow_mut().take();
                return false;
            }
            let Some(window) = text_before(doc, caret, engine.window_chars()) else {
                return false;
            };
            engine.check(&window)
        };
        let Some(fired) = fired else {
            // Anything the writer types that is not a fired rule ends the
            // one-shot suppression — it only covers re-typing the delimiter
            // they just deleted, not the rest of the paragraph.
            self.suppressed.borrow_mut().take();
            return false;
        };

        // The delimiter that fired sits between the trigger and the caret.
        let Some(span_start) = caret.checked_sub(fired.trigger_chars + 1) else {
            return false;
        };
        if self.consume_suppression(span_start, &fired.typed) {
            // Suppressed still counts as handled: the writer just rejected this
            // expansion, and letting typography have the same keystroke would
            // substitute something else in its place.
            return true;
        }

        let delimiter = match text_before(doc, caret, 1) {
            Some(d) if !d.is_empty() => d,
            // The delimiter is what fired the rule, so it must be readable; if
            // it is not, the document moved under us and doing nothing is right.
            _ => return false,
        };
        let replacement_chars = fired.replacement.chars().count();
        let text = format!("{}{delimiter}", fired.replacement);
        self.apply(|| handle.replace_range(span_start, caret, &text));

        *self.pending.borrow_mut() = Some(PendingRevert {
            span_start,
            replacement_chars,
            replacement: fired.replacement,
            typed: fired.typed,
            revision: doc.content_revision(),
            collapse: false,
        });
        self.last_caret.set(Some(handle.cursor_position()));
        self.last_revision.set(Some(doc.content_revision()));
        true
    }

    /// Make a list of a paragraph typed as `- `, `* ` or `1. `. Returns whether it
    /// did.
    ///
    /// The typed characters are deleted and the paragraph joins a new list in one
    /// edit block, so one Ctrl+Z restores them as text. A paragraph already in a
    /// list, or a heading, is left alone: `- ` in a list item is text the writer
    /// meant, and a heading does not become a list item by accident.
    fn try_list_start(&self, handle: &EditorHandle, doc: &TextDocument, caret: usize) -> bool {
        // The three triggers are two or three characters and the whole
        // paragraph, so anything longer is answered without reading it.
        let in_block = doc.cursor_at(caret).position_in_block();
        if !(2..=3).contains(&in_block) {
            return false;
        }
        let Some(block_before) = text_before(doc, caret, in_block) else {
            return false;
        };
        let Some(start) = self.typography.borrow().check_list_start(&block_before) else {
            return false;
        };
        if handle.current_list_style().is_some() || handle.get_heading_level() != 0 {
            return false;
        }
        let Some(span_start) = caret.checked_sub(start.typed.chars().count()) else {
            return false;
        };
        self.apply(|| {
            handle.edit_block(|| {
                handle.select_range(span_start, caret);
                handle.delete_selection();
                handle.insert_list(start.ordered);
            })
        });
        // A pending lexicon or quote revert is about text that has just gone.
        self.pending.borrow_mut().take();
        *self.pending_list.borrow_mut() = Some(PendingList {
            span_start,
            typed: start.typed,
            revision: doc.content_revision(),
            format_seen: handle.format_version().get(),
        });
        self.last_caret.set(Some(handle.cursor_position()));
        self.last_revision.set(Some(doc.content_revision()));
        true
    }

    /// Put `- `, `* ` or `1. ` back if the list made from it has just been taken
    /// away with nothing typed. Returns whether it did. See [`PendingList`].
    fn try_revert_list(&self, handle: &EditorHandle, doc: &TextDocument) -> bool {
        let Some(pending) = self.pending_list.borrow().clone() else {
            return false;
        };
        // Text typed, pasted or deleted since: the list was kept.
        if doc.content_revision() != pending.revision {
            self.pending_list.borrow_mut().take();
            return false;
        }
        let format = handle.format_version().get();
        if format == pending.format_seen {
            return false;
        }
        if let Some(p) = self.pending_list.borrow_mut().as_mut() {
            p.format_seen = format;
        }
        if handle.current_list_style().is_some()
            || handle.cursor_position() != pending.span_start
            || handle.has_selection().get()
        {
            return false;
        }
        self.pending_list.borrow_mut().take();
        // `Keyboard`: the writer's own characters going back, as in `try_revert`.
        self.apply(|| {
            handle.replace_range_from(
                pending.span_start,
                pending.span_start,
                &pending.typed,
                EditSource::Keyboard,
            )
        });
        self.last_caret.set(Some(handle.cursor_position()));
        self.last_revision.set(Some(doc.content_revision()));
        true
    }

    /// The paragraph-aware rules — a dialogue dash, Spanish's opening marks.
    ///
    /// Reads the current paragraph up to the caret, bounded by
    /// `position_in_block()`. That bound is the whole reason this is cheap and
    /// safe: it cannot reach into the paragraph above, so there is no scanning
    /// for newlines, and the read is proportional to the line rather than the
    /// document.
    ///
    /// No pending revert, for the same reason [`try_typography`] leaves none:
    /// these substitute rather than swallow, so Backspace should delete what is
    /// there and Ctrl+Z restores the literal in one step.
    ///
    /// [`try_typography`]: Self::try_typography
    fn try_paragraph(&self, handle: &EditorHandle, doc: &TextDocument, caret: usize) -> bool {
        let in_block = doc.cursor_at(caret).position_in_block();
        if in_block == 0 {
            return false;
        }
        let Some(block_before) = text_before(doc, caret, in_block) else {
            return false;
        };
        let fired = self.typography.borrow().check_paragraph(&block_before);
        let Some(fired) = fired else {
            return false;
        };
        let Some(span_start) = caret.checked_sub(fired.replace_chars) else {
            return false;
        };
        if fired.prepend {
            // Insert the mark at `span_start`, delete nothing (so the clause
            // between keeps its formatting), then put the caret back where the
            // writer left it — shifted right by the one glyph we inserted.
            let shift = fired.replacement.chars().count();
            self.apply(|| {
                handle.replace_range(span_start, span_start, &fired.replacement);
                handle.select_range(caret + shift, caret + shift);
            });
        } else {
            self.apply(|| handle.replace_range(span_start, caret, &fired.replacement));
            self.note_expanded_substitution(span_start, &fired, doc);
        }
        self.last_caret.set(Some(handle.cursor_position()));
        self.last_revision.set(Some(doc.content_revision()));
        true
    }

    /// Substitute the locale's own punctuation if the character just typed calls
    /// for it.
    ///
    /// Unlike a lexicon rule this replaces text ending *at* the caret rather
    /// than one character before it: the trigger here IS the character the
    /// writer just typed, not a delimiter following a word.
    ///
    /// ## Revert, only where the substitution grew
    ///
    /// A punctuation substitution that is one-glyph-in-one-glyph-out (a curled
    /// quote, an em dash) leaves no pending revert: Backspace deletes it like any
    /// character, and Ctrl+Z restores the literal since it is one
    /// [`EditorHandle::replace_range`] / one undo entry — the same as Word.
    ///
    /// The exception is a substitution that inserted MORE characters than the
    /// writer typed — the French guillemet plus its inner no-break space. There,
    /// a plain per-character Backspace would remove the visible mark and strand
    /// the invisible space, so [`note_expanded_substitution`](Self::note_expanded_substitution)
    /// records a collapse revert that restores the single typed glyph on the
    /// first Backspace instead.
    fn try_typography(&self, handle: &EditorHandle, doc: &TextDocument, caret: usize) {
        let fired = {
            let typography = self.typography.borrow();
            let Some(window) = text_before(doc, caret, typography.window_chars()) else {
                return;
            };
            typography.check(&window)
        };
        let Some(fired) = fired else {
            return;
        };
        let Some(span_start) = caret.checked_sub(fired.replace_chars) else {
            return;
        };
        self.apply(|| handle.replace_range(span_start, caret, &fired.replacement));
        self.note_expanded_substitution(span_start, &fired, doc);
        self.last_caret.set(Some(handle.cursor_position()));
        self.last_revision.set(Some(doc.content_revision()));
    }

    /// Record a collapse revert for a punctuation substitution that inserted
    /// **more** characters than the writer typed — the only such case is the
    /// French guillemet plus its inner no-break space. Everything else (one glyph
    /// in for one-or-more typed) leaves no revert and is deleted char-by-char.
    /// See [`PendingRevert::collapse`].
    fn note_expanded_substitution(
        &self,
        span_start: usize,
        fired: &super::typography::Fired,
        doc: &TextDocument,
    ) {
        if fired.replacement.chars().count() <= fired.typed.chars().count() {
            return;
        }
        *self.pending.borrow_mut() = Some(PendingRevert {
            span_start,
            replacement_chars: fired.replacement.chars().count(),
            replacement: fired.replacement.clone(),
            typed: fired.typed.clone(),
            revision: doc.content_revision(),
            collapse: true,
        });
    }

    /// Whether a fire at `span_start` for `typed` is the one a revert just
    /// suppressed. Consumes the suppression either way — it covers the one
    /// keystroke that follows the revert, not the rest of the session.
    fn consume_suppression(&self, span_start: usize, typed: &str) -> bool {
        let Some(s) = self.suppressed.borrow_mut().take() else {
            return false;
        };
        s.span_start == span_start && s.key == typed.to_lowercase()
    }

    /// Run a document mutation with the re-entrancy guard held.
    fn apply(&self, edit: impl FnOnce()) {
        self.applying.set(true);
        edit();
        self.applying.set(false);
    }
}

/// Set `[start, end)` in italics, or back in roman, and put the caret back where it
/// was, as one undo step of its own.
///
/// Through the selection rather than [`EditorHandle::replace_range`], which would
/// re-insert the text with the format found at `start`. A format change does not merge
/// with the typing before it (the live tests pin that Ctrl+Z takes back the italics and
/// leaves the name); the merge is broken on both sides all the same, because typing
/// coalesces into word-sized steps by the shape of the edits alone, and a step the
/// writer must be able to take back on its own should not rest on that staying so.
///
/// Shared with "Add as note", which italicises the selection it files.
pub(crate) fn set_range_italic(handle: &EditorHandle, start: usize, end: usize, italic: bool) {
    let (anchor, caret) = handle.selection();
    handle.break_undo_merge();
    handle.edit_block(|| {
        handle.select_range(start, end);
        handle.set_italic(italic);
        handle.select_range(anchor, caret);
    });
    handle.break_undo_merge();
}

/// Whether every character of `[start, end)` is italic. `false` for an empty range,
/// for one the document cannot answer for, and for one holding anything but text.
pub(crate) fn range_is_italic(doc: &TextDocument, start: usize, end: usize) -> bool {
    use teksilo::text_document::FragmentContent;
    if start >= end {
        return false;
    }
    let Some(block) = doc.block_at_position(start) else {
        return false;
    };
    let base = block.position();
    let (Some(from), Some(to)) = (start.checked_sub(base), end.checked_sub(base)) else {
        return false;
    };
    let mut covered = 0usize;
    for fragment in block.fragments() {
        let (offset, length, italic) = match &fragment {
            FragmentContent::Text {
                offset,
                length,
                format,
                ..
            } => (*offset, *length, format.font_italic == Some(true)),
            // An image or a footnote marker is not a name, and has no italics to read.
            _ => continue,
        };
        let (lo, hi) = (offset.max(from), (offset + length).min(to));
        if lo >= hi {
            continue;
        }
        if !italic {
            return false;
        }
        covered += hi - lo;
    }
    covered == to - from
}

/// The last `count` characters before `at`, or `None` if the document could not
/// be read (it moved under us, or holds a structure the fast path rejects and
/// the slow path failed too).
fn text_before(doc: &TextDocument, at: usize, count: usize) -> Option<String> {
    if count == 0 {
        return Some(String::new());
    }
    doc.cursor_at(at).text_before(count).ok()
}

#[cfg(test)]
mod tests;

/// The session against a **live editor** — the integration the pure tests above
/// cannot reach.
///
/// Everything here goes through the same `EditorHandle` the writing surfaces
/// hand `tick`, over a real `RichTextEditor` in a laid-out
/// `WidgetTree` (the shape `tabs::shared::dictionary_menu`'s tests established).
/// This is what actually proves the feature works: the pure engine tests say a
/// rule *matches*, and these say the document *changes*.
///
/// `mocks` because the lexicon comes from a `TextReplacementRulesViewModel`,
/// whose list model only fabricates rows in that feature set.
#[cfg(all(test, feature = "mocks"))]
mod live_editor_tests;

/// Story bible names suggested while they are typed, against a live editor: set, renewed,
/// accepted with Tab, turned down with Escape. `mocks` for the lexicon, as above.
#[cfg(all(test, feature = "mocks"))]
mod name_suggestion_tests;
