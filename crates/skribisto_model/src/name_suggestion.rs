// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Suggesting a story bible name while the writer types it: when to offer the rest of a
//! name after the caret, and which name.
//!
//! The writer types "Nau", the story bible holds the ship *Nautilus*, and the editor shows
//! "tilus" in grey after the caret; Tab takes it. This module decides whether there is a
//! suggestion and what it is. It takes the text before the caret and answers with the
//! name, how much of it is typed, and the rest. It reads nothing and writes nothing.
//!
//! ## The story bible's rules, not new ones
//!
//! A name is matched as the mention scan matches it
//! ([`mention_options`](crate::mentions::mention_options)): **case counts**, diacritics fold
//! (`Elo` finds `Éloïse`), and the prefix starts on the scan's own word boundary,
//! apostrophes included. The prefix is compared with each name through the same fold, so
//! the suggestion can never disagree with the story bible about what a name is: "nau"
//! suggests nothing for "Nautilus", as "nautilus" in prose is not the ship. Names shorter
//! than [`MIN_NAME_LEN`](crate::mentions::MIN_NAME_LEN) are left out, as the scan leaves
//! them out.
//!
//! ## When there is one
//!
//! - The last character typed is part of a word, or is one space right after a word:
//!   the writer is in the middle of a name, perhaps between its words ("Pierre " still
//!   suggests "Aronnax", so the suggestion stays on screen across the space).
//!   Punctuation, or a second space, ends it.
//! - The prefix starts at a word start and holds at least
//!   [`MIN_PREFIX_CHARS`](crate::name_suggestion::MIN_PREFIX_CHARS) letters (spaces do not
//!   count). It may span words: "Millennium Fa" suggests "lcon". The longest prefix that
//!   some name extends is the one that counts, as the longest name wins in the scan.
//! - **Exactly one** name (titles and aliases, each distinct spelling once) strictly
//!   extends it, or several that all begin with the shortest of them, which is then the
//!   one suggested: "Elise Laroche" with its alias "Elise" suggests "se" for "Eli". Two
//!   names that part ways give nothing until the next letters tell them apart. No dictionary is at hand to say "The" is a word, so a unique candidate is
//!   the first line of defence against suggesting "dora" for every "The".
//! - The prefix is not itself a complete name, with or without the space just typed.
//!   "Grace" and "Grace " suggest nothing even when "Grace Kelly" exists: the writer may
//!   be done. After "Grace K", only "Grace Kelly" is left.
//! - **At the start of a sentence the prefix needs one more letter**
//!   ([`SENTENCE_START_MIN_PREFIX_CHARS`](crate::name_suggestion::SENTENCE_START_MIN_PREFIX_CHARS)).
//!   The whole design rests on a capital being a proper-noun signal, and at a sentence
//!   start it is none: every sentence that begins with "The", "Mar…" or "Her" would offer
//!   Theodora, Marie or Hermione. Mid-sentence the writer types "the", which never matches
//!   a capitalised name. One more letter ("Theo", "Mari") is rarely the start of a common
//!   word and costs a writer typing a name one keystroke. A paragraph start, a line
//!   break, and the end of a sentence (`.`, `!`, `?`, `…`, with closing quotes, brackets,
//!   dashes and spaces between) all count.
//!
//! What is suggested is the rest of the name exactly as stored, its own capitals and
//! accents, in italics when the entry is marked "Write in italics".
//!
//! This is an aid the writer opted into, and it can be wrong: typing on ignores it.

use std::collections::HashSet;
use std::sync::OnceLock;

use text_document::LINE_SEPARATOR;
use text_document::matching::{FoldLocale, FoldedText};

use crate::mentions::{DiscoverableEntity, MIN_NAME_LEN, mention_options};
use crate::replacement::is_delimiter;

/// The shortest prefix a name is suggested for, in characters: the story bible's own
/// shortest name. Two letters are initials, "Mr", and every preposition.
pub const MIN_PREFIX_CHARS: usize = MIN_NAME_LEN;

/// The shortest prefix a name is suggested for at the start of a sentence, where a capital
/// letter says nothing about a name. See the module docs.
pub const SENTENCE_START_MIN_PREFIX_CHARS: usize = MIN_PREFIX_CHARS + 1;

/// How many characters before a prefix are read to tell whether it starts a sentence:
/// room for closing quotes, brackets, dashes and spaces after the full stop.
const SENTENCE_CONTEXT_CHARS: usize = 16;

/// A name to suggest, as [`NameSuggestions::suggest`] finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameSuggestion {
    /// The whole name, as the story bible stores it.
    pub name: String,
    /// How many characters at the end of the text handed in are the typed prefix.
    pub typed_chars: usize,
    /// The rest of the name, after the typed prefix: what is shown after the caret.
    pub remainder: String,
    /// Whether the prefix was typed exactly as the name is stored, letter for letter.
    /// `false` when it differs by accents ("Elo" for "Éloïse"): accepting it then writes
    /// over the typed letters, not only after them.
    pub typed_as_stored: bool,
    /// Whether the entry's names are written in italics.
    pub italic: bool,
}

/// One name the table answers to.
#[derive(Clone, Debug)]
struct Candidate {
    name: String,
    italic: bool,
}

/// The story bible's names, ready to suggest from. See the module docs for the rules.
///
/// Built once per scan of the project, never per keystroke: the names' folds, the one
/// costly part, are made once per fold locale on the first keystroke that needs them.
#[derive(Default)]
pub struct NameSuggestions {
    candidates: Vec<Candidate>,
    /// Length in chars of the longest name.
    longest: usize,
    /// The names folded for matching, in the order of `candidates`, per fold locale.
    folded_root: OnceLock<Vec<FoldedText>>,
    folded_turkic: OnceLock<Vec<FoldedText>>,
}

impl std::fmt::Debug for NameSuggestions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NameSuggestions")
            .field("names", &self.candidates.len())
            .field("longest", &self.longest)
            .finish_non_exhaustive()
    }
}

impl NameSuggestions {
    /// The names of `table`, where the entries in `marked` are written in italics.
    ///
    /// Every title and alias, trimmed, once per spelling. When two entries share a
    /// spelling, the one the mention scan would credit gives the italics: a title before
    /// an alias, then the lower id.
    pub fn new(table: &[DiscoverableEntity], marked: &HashSet<u64>) -> Self {
        // (is_alias, id, name, italic), sorted so the scan's winner comes first.
        let mut all: Vec<(bool, u64, &str, bool)> = Vec::new();
        for entity in table {
            let italic = marked.contains(&entity.id);
            all.push((false, entity.id, entity.title.trim(), italic));
            for alias in &entity.aliases {
                all.push((true, entity.id, alias.trim(), italic));
            }
        }
        all.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut seen: HashSet<&str> = HashSet::new();
        let mut candidates = Vec::new();
        for (_, _, name, italic) in all {
            if name.chars().count() < MIN_NAME_LEN || !seen.insert(name) {
                continue;
            }
            candidates.push(Candidate {
                name: name.to_string(),
                italic,
            });
        }
        let longest = candidates
            .iter()
            .map(|c| c.name.chars().count())
            .max()
            .unwrap_or(0);
        Self {
            candidates,
            longest,
            folded_root: OnceLock::new(),
            folded_turkic: OnceLock::new(),
        }
    }

    /// Whether there is no name to suggest.
    pub fn is_empty(&self) -> bool {
        self.candidates.is_empty()
    }

    /// How many characters before the caret [`suggest`](Self::suggest) needs: the longest
    /// prefix a name can have, and enough before it to tell whether it starts a sentence.
    pub fn window_chars(&self) -> usize {
        self.longest + SENTENCE_CONTEXT_CHARS
    }

    fn folded(&self, locale: FoldLocale) -> &[FoldedText] {
        let cell = match locale {
            FoldLocale::Root => &self.folded_root,
            FoldLocale::Turkic => &self.folded_turkic,
        };
        cell.get_or_init(|| {
            let spec = mention_options(locale).fold_spec();
            self.candidates
                .iter()
                .map(|c| FoldedText::new(&c.name, &spec))
                .collect()
        })
    }

    /// The name to suggest after `before`, the text before the caret (the last character
    /// is the one just typed), or `None`. See the module docs for the rules.
    ///
    /// `before` holds at least [`window_chars`](Self::window_chars) characters, or all of
    /// the paragraph before the caret: its first character then starts the paragraph, and
    /// so a sentence.
    pub fn suggest(&self, before: &str, locale: FoldLocale) -> Option<NameSuggestion> {
        if self.is_empty() {
            return None;
        }
        let chars: Vec<char> = before.chars().collect();
        let len = chars.len();
        // In a word, or on the one space just typed after one: "Pierre " is still on its
        // way to "Pierre Aronnax", and the suggestion must not go and come back at each space.
        let trailing_space = match chars.as_slice() {
            [.., previous, ' '] if !is_delimiter(*previous) => true,
            [.., last] if !is_delimiter(*last) => false,
            _ => return None,
        };
        let options = mention_options(locale);
        let window = FoldedText::new(before, &options.fold_spec());
        let names = self.folded(locale);
        // Longest prefix first: the earliest start a name could begin at.
        let earliest = len.saturating_sub(self.longest.saturating_sub(1));
        for start in earliest..len {
            // Letters, not spaces, are what tell a name: "The " is three.
            let typed = len - start;
            let letters = chars[start..].iter().filter(|c| !c.is_whitespace()).count();
            if letters < MIN_PREFIX_CHARS || !chars[start].is_alphanumeric() {
                continue;
            }
            let prefix: String = chars[start..].iter().collect();
            // On the scan's word boundary. The match runs to the end of the window, which
            // is a boundary of its own, so only the start is in question.
            let at_word_start = window
                .find_all(&prefix, true)
                .iter()
                .any(|m| m.char_start == start && m.char_start + m.char_len == len);
            if !at_word_start {
                continue;
            }
            // The prefix without the space just typed, which may be a whole name.
            let word = prefix.trim_end();
            let mut complete = false;
            // Every name that extends the prefix: (index, chars of the name matched).
            let mut extending: Vec<(usize, usize)> = Vec::new();
            for (index, folded) in names.iter().enumerate() {
                let name_len = self.candidates[index].name.chars().count();
                let starts = |needle: &str| {
                    folded
                        .find_all(needle, false)
                        .into_iter()
                        .find(|m| m.char_start == 0)
                };
                if trailing_space && starts(word).is_some_and(|m| m.char_len >= name_len) {
                    complete = true;
                    break;
                }
                let Some(m) = starts(&prefix) else {
                    continue;
                };
                if m.char_len >= name_len {
                    complete = true;
                    break;
                }
                extending.push((index, m.char_len));
            }
            if complete {
                // The writer may be done: a longer name is offered once they type on.
                return None;
            }
            if extending.is_empty() {
                // No name starts this way: perhaps one starts at a later word.
                continue;
            }
            let (index, matched) = self.the_one_to_suggest(&extending, names)?;
            let head: String = chars[..start].iter().collect();
            let needed = if starts_sentence(&head) {
                SENTENCE_START_MIN_PREFIX_CHARS
            } else {
                MIN_PREFIX_CHARS
            };
            if letters < needed {
                return None;
            }
            let candidate = &self.candidates[index];
            let stored: String = candidate.name.chars().take(matched).collect();
            return Some(NameSuggestion {
                name: candidate.name.clone(),
                typed_chars: typed,
                remainder: candidate.name.chars().skip(matched).collect(),
                typed_as_stored: stored == prefix,
                italic: candidate.italic,
            });
        }
        None
    }

    /// Among the names that extend the typed prefix, the one to suggest: the only one, or
    /// the shortest when every other begins with it.
    ///
    /// "Elise Laroche" with the alias "Elise" are two names for "Eli", and they agree on
    /// what comes next: "se". The shortest is suggested, and once it is written it is a
    /// whole name, so nothing more is offered until the writer types on ("Elise L" then
    /// leaves "Elise Laroche" alone). Names that part ways ("Elise" and "Eliott") still
    /// give nothing until the letters tell them apart.
    fn the_one_to_suggest(
        &self,
        extending: &[(usize, usize)],
        names: &[FoldedText],
    ) -> Option<(usize, usize)> {
        let shortest = *extending
            .iter()
            .min_by_key(|(index, _)| self.candidates[*index].name.chars().count())?;
        let stem = &self.candidates[shortest.0].name;
        let all_begin_with_it = extending.iter().all(|(index, _)| {
            *index == shortest.0
                || names[*index]
                    .find_all(stem, false)
                    .iter()
                    .any(|m| m.char_start == 0)
        });
        all_begin_with_it.then_some(shortest)
    }
}

/// Whether `text`, the characters the writer typed since the start of a word, is still that
/// one word: the writer has not left it. Empty text is not: the caret went back before it.
pub fn is_one_word(text: &str) -> bool {
    !text.is_empty() && !text.chars().any(is_delimiter)
}

/// Whether a word after `head` starts a sentence: `head` ends, once spaces, quotes,
/// brackets and dashes are passed over, with the end of a sentence or a line, or with
/// nothing at all.
///
/// Nothing at all is the paragraph's start, or a run of spaces and quotes longer than the
/// window, which counts as a start too: the longer prefix is the cautious answer.
fn starts_sentence(head: &str) -> bool {
    for c in head.chars().rev() {
        if c == LINE_SEPARATOR || c == '\n' || c == '\u{2029}' {
            return true;
        }
        if c.is_whitespace() || is_quote_bracket_or_dash(c) {
            continue;
        }
        return is_sentence_end(c);
    }
    true
}

/// The marks that end a sentence.
fn is_sentence_end(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…' | '‽' | '。' | '！' | '？' | '؟')
}

/// Marks that may stand between the end of a sentence and the next word: quotes of every
/// kind, brackets, and dashes, which open a line of dialogue.
fn is_quote_bracket_or_dash(c: char) -> bool {
    matches!(
        c,
        '"' | '\''
            | '“'
            | '”'
            | '„'
            | '‟'
            | '‘'
            | '’'
            | '‚'
            | '‛'
            | '«'
            | '»'
            | '‹'
            | '›'
            | '「'
            | '」'
            | '『'
            | '』'
            | '('
            | ')'
            | '['
            | ']'
            | '{'
            | '}'
            | '¿'
            | '¡'
            | '-'
            | '‐'
            | '‑'
            | '‒'
            | '–'
            | '—'
            | '―'
    )
}

#[cfg(test)]
mod tests;
