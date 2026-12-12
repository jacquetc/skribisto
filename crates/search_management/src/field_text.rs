// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! **The text of one searchable field**, in the two shapes it comes in.
//!
//! Its own module because two use cases now reach for a field's text and must
//! reach for it the same way: `run_search` over every field in the manuscript,
//! `occurrences_for_result` over the one field a writer opened. Which of the two
//! matchers a field goes through is decided by which shape it is, so a second
//! copy of this enum would be a second answer to that.

use crate::corpus_cache::Corpus;
use std::sync::Arc;
use text_document::matching::MatchOptions;

/// The two kinds of searchable text, which are not the same kind of thing at all.
pub enum FieldText {
    /// A plain string that lives on the item — a title, a label. A dozen characters, no
    /// markup, no parser. Folding it costs nothing, so it is folded on the spot and not
    /// cached: it changes whenever the writer renames anything, and caching it would fill the
    /// cache with entries nobody looks up twice.
    Plain(String),
    /// A scene's **prose**: parsed out of its Djot and folded, once, and kept between
    /// keystrokes (see [`crate::corpus_cache`]). This is where all the cost was.
    Prose(Arc<Corpus>),
}

impl FieldText {
    /// The text a snippet is cut from — the prose the writer sees, never the markup.
    pub fn as_str(&self) -> &str {
        match self {
            FieldText::Plain(s) => s,
            FieldText::Prose(c) => c.source(),
        }
    }

    /// Every occurrence of `query` in this field, as `(char_start, char_len)`.
    ///
    /// **The one place that picks between the two matchers**, and it has to be one
    /// place. Three use cases ask a field where the query occurs — `run_search` to
    /// count them, `occurrences_for_result` to list them, `replace_in_project` to
    /// work out which of them a writer named — and the third *identifies* an
    /// occurrence by an offset the first two produced. A second copy of this choice
    /// is a second coordinate system, and the failure it buys is silent: an offset
    /// resolved against the wrong list of hits rewrites the wrong word.
    ///
    /// The two arms are not interchangeable implementations of one thing. A title
    /// is a dozen characters and folds on the spot; prose is folded once and kept
    /// between keystrokes, which is where all the cost of a search went. Which is
    /// also why a `Prose` field only reads `whole_word` off `options`: case and
    /// diacritics were already decided when the corpus was folded, and the caller
    /// owes it a corpus folded under *these* options' [`MatchOptions::fold_spec`].
    ///
    /// Both arms find a text whichever form its letters were typed or stored in
    /// ([`crate::matching::as_composed`]). A corpus is folded from the prose as it is
    /// stored, so it answers for prose that is composed already; the rare prose that
    /// is not is compared composed, on the spot.
    pub fn hits(&self, query: &str, options: MatchOptions) -> Vec<(usize, usize)> {
        match self {
            FieldText::Plain(s) => crate::matching::occurrences(s, query, options),
            FieldText::Prose(corpus) => {
                let source = corpus.source();
                crate::matching::as_composed(source, query, &options, |text, query| {
                    if std::ptr::eq(text, source) {
                        corpus
                            .find_all(query, options.whole_word)
                            .into_iter()
                            .map(|m| (m.char_start, m.char_len))
                            .collect()
                    } else {
                        text_document::matching::find_all(text, query, &options)
                            .into_iter()
                            .map(|m| (m.char_start, m.char_len))
                            .collect()
                    }
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corpus_cache;

    /// Each word typed with combining marks or conjoining jamo, and with the single
    /// characters that exist for them: Latin accents, Vietnamese stacked marks, Hangul.
    const WORDS: &[(&str, &str)] = &[
        ("e\u{301}te\u{301}", "\u{e9}t\u{e9}"),
        ("Vie\u{323}\u{302}t", "Vi\u{1ec7}t"),
        (
            "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}",
            "\u{d55c}\u{ae00}",
        ),
    ];

    fn options(case_sensitive: bool, diacritic_sensitive: bool) -> MatchOptions {
        MatchOptions {
            case_sensitive,
            whole_word: false,
            diacritic_sensitive,
            ..MatchOptions::default()
        }
    }

    /// The hits of `query` in `text`, as a title is searched and as prose is.
    fn hits_both_ways(text: &str, query: &str, o: MatchOptions) -> Vec<(usize, usize)> {
        let plain = FieldText::Plain(text.to_string()).hits(query, o);
        let prose = FieldText::Prose(corpus_cache::uncached(text, &o.fold_spec())).hits(query, o);
        assert_eq!(plain, prose, "a title and prose are searched by one rule");
        plain
    }

    /// A text is found whichever form it was typed or stored in, by a query in either
    /// form, with every combination of the two options. With marks told apart, the
    /// shared matcher is literal about the form too, and neither direction was found.
    #[test]
    fn a_word_is_found_whichever_form_it_and_the_query_are_in() {
        for case_sensitive in [false, true] {
            for diacritic_sensitive in [false, true] {
                let o = options(case_sensitive, diacritic_sensitive);
                for (typed, composed) in WORDS {
                    for (stored, query) in [
                        (typed, composed),
                        (composed, typed),
                        (composed, composed),
                        (typed, typed),
                    ] {
                        let text = format!("xx {stored} yy {stored}.");
                        let hits = hits_both_ways(&text, query, o);
                        let at = |n: usize| {
                            let byte = text.match_indices(*stored).nth(n).expect("there").0;
                            (text[..byte].chars().count(), stored.chars().count())
                        };
                        assert_eq!(
                            hits,
                            vec![at(0), at(1)],
                            "{stored:?} by {query:?}, case {case_sensitive}, marks {diacritic_sensitive}: \
                             offsets are those of the text as it is stored"
                        );
                    }
                }
            }
        }
    }

    /// One text holding both forms gives its hits once each, in the order of the text.
    #[test]
    fn a_text_in_both_forms_gives_each_occurrence_once_in_order() {
        let (typed, composed) = WORDS[0];
        let text = format!("{composed} puis {typed} puis {composed}");
        for query in [typed, composed] {
            let hits = hits_both_ways(&text, query, options(true, true));
            assert_eq!(hits.len(), 3);
            assert!(hits.windows(2).all(|w| w[0].0 < w[1].0), "{hits:?}");
            assert_eq!(hits[1].1, typed.chars().count());
            assert_eq!(hits[0].1, composed.chars().count());
        }
    }

    /// Telling marks apart still tells them apart, in either form, and a text with no
    /// mark in it is searched once.
    #[test]
    fn marks_are_still_told_apart() {
        for (typed, composed) in &WORDS[..2] {
            let bare: String = typed.chars().filter(|c| c.is_ascii()).collect();
            for stored in [typed, composed] {
                let text = format!("xx {stored} yy");
                assert!(hits_both_ways(&text, &bare, options(false, true)).is_empty());
                assert_eq!(hits_both_ways(&text, &bare, options(false, false)).len(), 1);
            }
        }
        assert_eq!(
            hits_both_ways("plain text, plain", "plain", options(true, true)),
            vec![(0, 5), (12, 5)]
        );
    }

    /// A word spelled partly composed (a vowel composed with its circumflex, the tone
    /// after it as a mark) is found by every spelling of it, its own included, and a
    /// query spelled that way finds every spelling. The occurrence is the characters
    /// of the text as it is stored.
    #[test]
    fn a_word_in_a_mix_of_forms_is_found_by_any_spelling() {
        let spellings = [
            "Vi\u{ea}\u{323}t",
            "Vi\u{1ec7}t",
            "Vie\u{323}\u{302}t",
            "Vie\u{302}\u{323}t",
        ];
        for diacritic_sensitive in [false, true] {
            let o = options(true, diacritic_sensitive);
            for stored in spellings {
                for query in spellings {
                    let text = format!("{stored} Nam, {stored}.");
                    let len = stored.chars().count();
                    assert_eq!(
                        hits_both_ways(&text, query, o),
                        vec![(0, len), (len + 6, len)],
                        "{stored:?} by {query:?}, marks {diacritic_sensitive}"
                    );
                }
            }
        }
        // And one text holding all of them.
        let text = spellings.join(" ");
        assert_eq!(
            hits_both_ways(&text, "Vi\u{1ec7}t", options(true, true)).len(),
            4
        );
    }

    /// A character that is not another one typed differently is not found by the
    /// other when marks are told apart: an old-form ideograph and the unified one,
    /// the ohm sign and omega (`skribisto_model::text_form`). Each finds itself.
    #[test]
    fn a_character_kept_as_typed_is_itself_to_a_search_that_tells_marks_apart() {
        for (kept, other) in [("\u{fa19}", "\u{795e}"), ("\u{2126}", "\u{3a9}")] {
            let text = format!("a {kept} e\u{301} {other}");
            assert_eq!(
                hits_both_ways(&text, kept, options(true, true)),
                vec![(2, 1)]
            );
            assert_eq!(
                hits_both_ways(&text, other, options(true, true)),
                vec![(7, 1)]
            );
        }
    }
}
