// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Replace-side helpers, over the **shared** matcher.
//!
//! Finding is done by `text_document::matching`, the one definition of "a match" — the same
//! one the editor's own find and find-and-replace use, so the search panel can never disagree
//! with the editor about a hit. It also means an offset computed in folded text is never
//! reused as-is in the original text (`'İ'.to_lowercase()` is two chars, so a match found in
//! a lowercased haystack must be mapped back to the source).
//!
//! What stays here is the one thing text-document cannot do for us: rewrite a **plain
//! string**. A title and a label are not documents — there is no parser, no format run and
//! no `BatchDocument` to splice inside — so they get a string rewrite. Prose goes through
//! `BatchDocument::find_and_replace` instead, splicing inside the parsed document at the
//! offsets the parser itself reports.
//!
//! `preserve_case` comes from `text_document::matching` because it needs the scene's
//! **locale**: in Turkish the uppercase of `i` is `İ`, and a locale-blind case-preserver
//! would rewrite Turkish prose into a different word.

use text_document::matching::{MatchOptions, find_all};

/// Occurrences of `query` in `haystack`, as `(char_start, char_len)` into the ORIGINAL.
///
/// A thin adapter over the shared matcher, kept only so the call sites read in the terms
/// this crate thinks in.
///
/// A text is found whichever way its letters were typed or stored, in any mix of the
/// two ([`as_composed`]).
pub fn occurrences(haystack: &str, query: &str, options: MatchOptions) -> Vec<(usize, usize)> {
    as_composed(haystack, query, &options, |haystack, query| {
        find_all(haystack, query, &options)
            .into_iter()
            .map(|m| (m.char_start, m.char_len))
            .collect()
    })
}

/// One occurrence in a text as it is stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    /// The first character of the stored text it stands for.
    pub start: usize,
    /// How many characters of the stored text it stands for.
    pub len: usize,
    /// What those characters hold besides the occurrence, before it and after it: to
    /// be written back around whatever replaces it. Empty but in a text stored with
    /// letters and their marks apart, where a mark that is no part of the occurrence
    /// stands between the two characters a letter of it is composed of (`e`, a comma
    /// below, an acute: the `é` is the first and the third).
    pub before: String,
    pub after: String,
}

/// The occurrences `find` gives for `query` in `text`, whichever form each was typed
/// or stored in: a letter as one character, or as a letter and its combining marks
/// (`skribisto_model::text_form`).
///
/// The shared matcher decomposes both sides when it folds marks away, so every form
/// is one text to it and both go to `find` as they are. Asked to tell marks apart, it
/// is literal about the form as well, on the reasoning that one document holds one
/// form. A project does not: typed text is stored composed, a text stored before that
/// rule may be decomposed, and some keyboards give a mix (a Vietnamese vowel composed
/// with its circumflex and followed by its tone as a mark). So both sides are then
/// compared composed, and each occurrence is given back as the characters of `text`
/// it stands for: the offsets are those of the text as it is stored. Marks are still
/// told apart: `ete` finds no spelling of `été`.
///
/// `find` is handed the text and the query to compare. It is given `text` itself
/// when that is composed already, which nearly every text is, so a caller holding
/// the text folded ahead of time can answer from that.
pub fn as_composed(
    text: &str,
    query: &str,
    options: &MatchOptions,
    find: impl Fn(&str, &str) -> Vec<(usize, usize)>,
) -> Vec<(usize, usize)> {
    occurrences_as_composed(text, query, options, find)
        .into_iter()
        .map(|found| (found.start, found.len))
        .collect()
}

/// [`as_composed`], each occurrence with what a replacement of it must write back
/// ([`Occurrence`]).
pub fn occurrences_as_composed(
    text: &str,
    query: &str,
    options: &MatchOptions,
    find: impl Fn(&str, &str) -> Vec<(usize, usize)>,
) -> Vec<Occurrence> {
    use skribisto_model::text_form::{composed, composed_with_sources, is_composed};
    let plain = |(start, len): (usize, usize)| Occurrence {
        start,
        len,
        before: String::new(),
        after: String::new(),
    };
    if !options.diacritic_sensitive {
        return find(text, query).into_iter().map(plain).collect();
    }
    let query = composed(query);
    if is_composed(text) {
        return find(text, &query).into_iter().map(plain).collect();
    }
    let map = composed_with_sources(text);
    find(map.text(), &query)
        .into_iter()
        .filter_map(|(start, len)| {
            let stands = map.stands_for(start, len)?;
            Some(Occurrence {
                start: stands.range.start,
                len: stands.range.len(),
                before: stands.before,
                after: stands.after,
            })
        })
        .collect()
}

/// What a replacement of `written`, one occurrence of `query` as a text holds it,
/// must write back before and after itself ([`Occurrence`]): empty both, nearly
/// always.
pub fn kept_around(written: &str, query: &str, options: &MatchOptions) -> (String, String) {
    let found = occurrences_as_composed(written, query, options, |text, query| {
        find_all(text, query, options)
            .into_iter()
            .map(|m| (m.char_start, m.char_len))
            .collect()
    });
    match found.as_slice() {
        [only] if only.start == 0 && only.len == written.chars().count() => {
            (only.before.clone(), only.after.clone())
        }
        _ => (String::new(), String::new()),
    }
}

/// Replace every occurrence of `query`, rewriting the ORIGINAL text.
///
/// `case_of` decides what each individual occurrence becomes — it is handed the matched
/// text, so a rename can preserve the case it found (`AURÉLIEN` → `AURÉLIAN`, not
/// `aurélian`).
pub fn replace_all(
    haystack: &str,
    query: &str,
    options: MatchOptions,
    case_of: impl Fn(&str) -> String,
) -> String {
    replace_matches(haystack, query, options, |matched, _| {
        Some(case_of(matched))
    })
    .0
}

/// Replace the occurrences of `query` that `decide` accepts, and no others.
///
/// `decide` is handed the matched text and the **index** of the match, and returns
/// what to put there, or `None` to leave that one exactly as it is. Returns the
/// rewritten text and how many occurrences were actually replaced.
///
/// This is the plain-string twin of `BatchDocument::find_and_replace`, down to the
/// signature, and deliberately so: a title and a scene's prose are rewritten by two
/// different engines, and a reviewed rename that honoured the writer's picks in
/// prose but not in titles would be exactly the kind of half-done edit
/// `replace_in_project` exists to prevent. One shape, so one caller can drive both.
pub fn replace_matches(
    haystack: &str,
    query: &str,
    options: MatchOptions,
    mut decide: impl FnMut(&str, usize) -> Option<String>,
) -> (String, usize) {
    let hits = occurrences_as_composed(haystack, query, &options, |haystack, query| {
        find_all(haystack, query, &options)
            .into_iter()
            .map(|m| (m.char_start, m.char_len))
            .collect()
    });
    if hits.is_empty() {
        return (haystack.to_string(), 0);
    }
    let chars: Vec<char> = haystack.chars().collect();
    let mut out = String::with_capacity(haystack.len());
    let mut cursor = 0usize;
    let mut replaced = 0usize;
    // The index counts EVERY hit, including the ones left alone and the overlapping
    // ones dropped below. It is the position in `occurrences`, because that is the
    // list the caller's exclusions were resolved against — numbering only the hits
    // that happened to be rewritten would shift under its own decisions.
    for (index, found) in hits.into_iter().enumerate() {
        let (start, len) = (found.start, found.len);
        if start < cursor {
            continue; // overlapping match; the earlier one won
        }
        let matched: String = chars[start..(start + len).min(chars.len())]
            .iter()
            .collect();
        let Some(replacement) = decide(&matched, index) else {
            continue; // left alone: `cursor` stays put and the text comes through below
        };
        out.extend(&chars[cursor..start]);
        out.push_str(&found.before);
        out.push_str(&replacement);
        out.push_str(&found.after);
        cursor = start + len;
        replaced += 1;
    }
    out.extend(&chars[cursor.min(chars.len())..]);
    (out, replaced)
}

#[cfg(test)]
mod tests {
    use super::*;
    use text_document::matching::{FoldLocale, preserve_case};

    fn opts(case_sensitive: bool, whole_word: bool) -> MatchOptions {
        MatchOptions {
            case_sensitive,
            whole_word,
            ..MatchOptions::default()
        }
    }

    /// A text stored with a mark that does not compose before the accent that does:
    /// the composed letter is the first and the third character. An occurrence names
    /// the stretch it can be replaced in, and the replacement writes back what that
    /// stretch holds besides it.
    #[test]
    fn a_letter_composed_across_another_mark_is_found_and_replaced_whole() {
        let marks = MatchOptions {
            case_sensitive: true,
            diacritic_sensitive: true,
            ..MatchOptions::default()
        };
        let text = "e\u{326}\u{301} x e\u{301}";
        assert_eq!(occurrences(text, "\u{e9}", marks.clone()), [(0, 3), (6, 2)]);
        let (out, replaced) =
            replace_matches(text, "\u{e9}", marks.clone(), |_, _| Some("X".to_string()));
        assert_eq!((out.as_str(), replaced), ("X\u{326} x X", 2));
        let (out, replaced) =
            replace_matches(text, "\u{326}", marks.clone(), |_, _| Some("X".to_string()));
        assert_eq!((out.as_str(), replaced), ("\u{e9}X x e\u{301}", 1));
        assert_eq!(
            kept_around("e\u{326}\u{301}", "\u{e9}", &marks),
            (String::new(), "\u{326}".to_string())
        );
        assert_eq!(
            kept_around("\u{e9}", "\u{e9}", &marks),
            (String::new(), String::new())
        );
    }

    /// A refused occurrence comes through **verbatim**, and the ones around it are
    /// still rewritten.
    ///
    /// The failure this pins is not "nothing was replaced": it is the text either
    /// side of a skipped hit going missing, because the cursor that copies the
    /// untouched runs is the same cursor the replacements advance.
    #[test]
    fn a_refused_occurrence_is_left_exactly_as_it_was() {
        let (out, replaced) = replace_matches(
            "Anna partit. Anna revint. Anna resta.",
            "Anna",
            opts(false, false),
            |_, i| (i != 1).then(|| "Bérénice".to_string()),
        );
        assert_eq!(out, "Bérénice partit. Anna revint. Bérénice resta.");
        assert_eq!(replaced, 2);
    }

    /// The index `decide` is handed counts **every** hit, not only the accepted
    /// ones -- it is the position in the list the caller's picks were resolved
    /// against, and a numbering that skipped the refusals would shift under its own
    /// decisions and start refusing the wrong ones.
    #[test]
    fn the_decision_index_counts_every_occurrence() {
        let mut seen = Vec::new();
        let (out, replaced) = replace_matches("a a a a", "a", opts(false, false), |_, i| {
            seen.push(i);
            (i == 3).then(|| "Z".to_string())
        });
        assert_eq!(seen, vec![0, 1, 2, 3]);
        assert_eq!(out, "a a a Z");
        assert_eq!(replaced, 1);
    }

    /// Refusing every occurrence gives the original string back, untouched.
    #[test]
    fn refusing_everything_writes_nothing() {
        let text = "Anna partit. Anna revint.";
        let (out, replaced) = replace_matches(text, "Anna", opts(false, false), |_, _| None);
        assert_eq!(out, text);
        assert_eq!(replaced, 0);
    }

    /// The property this crate no longer has to implement itself, but still depends on:
    /// an offset from folded text must be valid in the source.
    #[test]
    fn the_shared_matcher_reports_offsets_in_the_source() {
        let text = "İİİİİİİİİİ ipsum";
        assert!(text.to_lowercase().chars().count() > text.chars().count());

        let hits = occurrences(text, "ipsum", opts(false, false));
        assert_eq!(hits.len(), 1);
        let (start, len) = hits[0];
        let chars: Vec<char> = text.chars().collect();
        assert_eq!(
            chars[start..start + len].iter().collect::<String>(),
            "ipsum"
        );
    }

    /// And the one this crate now gets for free: whole-word finds the possessive, so a
    /// Replace All cannot leave a manuscript half-renamed.
    #[test]
    fn whole_word_reaches_the_possessive() {
        let out = replace_all(
            "Elena went home. Elena's coat stayed.",
            "Elena",
            opts(false, true),
            |_| "Marta".to_string(),
        );
        assert_eq!(out, "Marta went home. Marta's coat stayed.");
    }

    #[test]
    fn replace_preserves_the_case_it_found() {
        let out = replace_all(
            "Aurélien, AURÉLIEN and aurélien",
            "aurélien",
            opts(false, false),
            |m| preserve_case(m, "aurélian", FoldLocale::Root),
        );
        assert_eq!(out, "Aurélian, AURÉLIAN and aurélian");
    }

    /// A title in a Turkish scene. The case-preserver is the shared, **locale-aware** one:
    /// the untailored uppercase of `i` is `I`, which in Turkish is the capital of a
    /// different letter — so an unaware rename would write `ILK` where the prose needs
    /// `İLK`, silently turning the word into another word.
    #[test]
    fn replace_preserves_turkish_case_correctly() {
        let turkish = MatchOptions {
            locale: FoldLocale::Turkic,
            ..MatchOptions::default()
        };
        let out = replace_all("KISA yol", "kısa", turkish, |m| {
            preserve_case(m, "ilk", FoldLocale::Turkic)
        });
        assert_eq!(out, "İLK yol");
    }

    /// A plain ASCII query finds accented prose — the fold reaches the plain-string fields
    /// (a title, a label) too, not just the parsed prose.
    #[test]
    fn a_plain_query_folds_onto_an_accented_title() {
        let hits = occurrences("La forêt d'Aurélien", "aurelien", opts(false, false));
        assert_eq!(hits.len(), 1);
        let out = replace_all(
            "La forêt d'Aurélien",
            "aurelien",
            opts(false, false),
            |m| preserve_case(m, "aurélian", FoldLocale::Root),
        );
        assert_eq!(out, "La forêt d'Aurélian");
    }

    #[test]
    fn replace_rewrites_correctly_even_when_folding_changes_length() {
        let out = replace_all("İİ ipsum İİ ipsum", "ipsum", opts(false, false), |_| {
            "LOREM".into()
        });
        assert_eq!(out, "İİ LOREM İİ LOREM");
    }

    #[test]
    fn a_case_sensitive_search_does_not_match_the_other_case() {
        assert!(occurrences("Ipsum", "ipsum", opts(true, false)).is_empty());
        assert_eq!(occurrences("Ipsum", "Ipsum", opts(true, false)).len(), 1);
    }

    #[test]
    fn an_empty_query_matches_nothing() {
        assert!(occurrences("anything", "", opts(false, false)).is_empty());
        assert_eq!(
            replace_all("anything", "", opts(false, false), |_| "x".into()),
            "anything"
        );
    }
}
