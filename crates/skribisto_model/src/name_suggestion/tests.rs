// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

use super::*;

fn entity(id: u64, title: &str, aliases: &[&str]) -> DiscoverableEntity {
    DiscoverableEntity {
        id,
        title: title.to_string(),
        aliases: aliases.iter().map(|a| a.to_string()).collect(),
    }
}

/// The Nautilus is a ship, written in italics; the rest are people and a place.
fn bible() -> NameSuggestions {
    NameSuggestions::new(
        &[
            entity(1, "Nautilus", &[]),
            entity(2, "Captain Nemo", &["Nemo"]),
            entity(3, "Éloïse", &[]),
            entity(4, "Millennium Falcon", &[]),
            entity(5, "Theodora", &[]),
            entity(6, "Grace", &[]),
            entity(7, "Grace Kelly", &[]),
            entity(8, "Pierre Aronnax", &["the professor"]),
        ],
        &[1, 4].into_iter().collect(),
    )
}

fn suggest(before: &str) -> Option<NameSuggestion> {
    bible().suggest(before, FoldLocale::default())
}

/// What is shown after the caret, or `None`.
fn rest(before: &str) -> Option<String> {
    suggest(before).map(|s| s.remainder)
}

#[test]
fn a_unique_prefix_suggests_the_rest_of_the_name() {
    let found = suggest("aboard the Nau").expect("a suggestion");
    assert_eq!(found.name, "Nautilus");
    assert_eq!(found.remainder, "tilus");
    assert_eq!(found.typed_chars, 3);
    assert!(found.typed_as_stored);
    assert!(found.italic, "the ship is written in italics");
    let person = suggest("with Pie").expect("a suggestion");
    assert_eq!(person.remainder, "rre Aronnax");
    assert!(!person.italic, "a person is not");
}

/// Case counts, as it does in the story bible: "nautilus" in prose is not the ship.
#[test]
fn case_counts() {
    assert_eq!(rest("aboard the nau"), None);
    assert_eq!(rest("aboard the NAU"), None);
}

/// Diacritics fold, and what is suggested is the rest exactly as stored.
#[test]
fn diacritics_fold_and_the_rest_keeps_its_accents() {
    let found = suggest("he met Elo").expect("a suggestion");
    assert_eq!(found.name, "Éloïse");
    assert_eq!(found.remainder, "ïse");
    assert!(
        !found.typed_as_stored,
        "the typed E is not the stored É: accepting writes over it"
    );
    assert_eq!(rest("he met Élo"), Some("ïse".to_string()));
    assert!(suggest("he met Élo").is_some_and(|s| s.typed_as_stored));
}

/// Three letters at least: two are initials and prepositions.
#[test]
fn the_prefix_needs_three_letters() {
    assert_eq!(MIN_PREFIX_CHARS, 3);
    assert_eq!(rest("aboard the Na"), None);
    assert_eq!(rest("aboard the N"), None);
    assert_eq!(rest("aboard the Nau"), Some("tilus".to_string()));
}

/// Only at the start of a word: "Nau" inside a longer word is not the ship.
#[test]
fn only_at_a_word_start() {
    assert_eq!(rest("the xNau"), None);
    assert_eq!(rest("the 3Nau"), None);
    // An apostrophe is a word boundary, as in the mention scan.
    assert_eq!(rest("l'Nau"), Some("tilus".to_string()));
}

/// The writer is in a word, or between the words of a name: one space after a word keeps
/// the suggestion, so it does not go and come back as "Pierre Aronnax" is typed. A mark, or a
/// second space, ends it.
#[test]
fn one_space_between_words_keeps_it_and_a_mark_ends_it() {
    assert_eq!(rest("the Millennium "), Some("Falcon".to_string()));
    let found = suggest("the Millennium ").expect("a suggestion");
    assert_eq!(found.typed_chars, "Millennium ".chars().count());
    assert_eq!(rest("the Millennium  "), None);
    assert_eq!(rest("the Nau,"), None);
    assert_eq!(rest("the Nau "), None, "no name goes on with \"Nau \"");
    assert_eq!(rest(""), None);
    assert_eq!(rest(" "), None);
}

/// Spaces do not count as letters: "The " at the start of a sentence is the word "The"
/// and the start of no newspaper.
#[test]
fn spaces_are_not_letters() {
    let papers = NameSuggestions::new(&[entity(1, "The Times", &[])], &HashSet::new());
    let at = |before: &str| {
        papers
            .suggest(before, FoldLocale::default())
            .map(|s| s.remainder)
    };
    assert_eq!(at("The "), None);
    assert_eq!(at("It was late. The "), None);
    assert_eq!(at("The T"), Some("imes".into()));
    assert_eq!(at("she read The "), Some("Times".into()));
}

/// Two names sharing the prefix: nothing until the letters tell them apart.
#[test]
fn two_names_sharing_the_prefix_suggest_nothing() {
    let two = NameSuggestions::new(
        &[entity(1, "Marie", &[]), entity(2, "Marius", &[])],
        &HashSet::new(),
    );
    let at = |before: &str| two.suggest(before, FoldLocale::default());
    assert_eq!(at("and then Mar"), None);
    assert_eq!(at("and then Mari"), None);
    assert_eq!(at("and then Mariu").map(|s| s.remainder), Some("s".into()));
}

/// A name and a longer one that begins with it, such as a first name kept as an alias of
/// the full name: they agree on what comes next, so the shorter is suggested. Written, it
/// is a whole name and nothing more is offered until the writer types on.
#[test]
fn names_that_begin_with_the_shortest_suggest_the_shortest() {
    let elise = NameSuggestions::new(
        &[
            entity(1, "Elise Laroche", &["Elise"]),
            entity(2, "Eliott", &[]),
        ],
        &HashSet::new(),
    );
    let at = |before: &str| {
        elise
            .suggest(before, FoldLocale::default())
            .map(|s| (s.name, s.remainder))
    };
    assert_eq!(at("and then Eli"), None, "Eliott parts ways with Elise");
    assert_eq!(
        at("and then Elis"),
        Some(("Elise".into(), "e".into())),
        "both names left begin with Elise"
    );
    assert_eq!(at("and then Elise"), None, "a whole name");
    assert_eq!(at("and then Elise "), None);
    assert_eq!(
        at("and then Elise L"),
        Some(("Elise Laroche".into(), "aroche".into()))
    );
    // Two entries, no alias: the shorter title is suggested the same way.
    assert_eq!(rest("she called Gra"), Some("ce".to_string()));
}

/// The same spelling in two entries is one name, not two candidates.
#[test]
fn one_spelling_in_two_entries_is_one_name() {
    let twice = NameSuggestions::new(
        &[entity(1, "Nautilus", &[]), entity(2, "Nemo", &["Nautilus"])],
        &[1].into_iter().collect(),
    );
    let found = twice
        .suggest("the Naut", FoldLocale::default())
        .expect("one name");
    assert_eq!(found.remainder, "ilus");
    assert!(found.italic, "the title's entry gives the italics");
}

/// A prefix that is already a complete name suggests nothing, even when a longer name
/// extends it: the writer may be done. After the space and a letter, the longer one is the
/// only candidate.
#[test]
fn a_complete_name_suggests_nothing() {
    assert_eq!(rest("she called Grace"), None);
    assert_eq!(
        rest("she called Grace "),
        None,
        "nor with the space after it"
    );
    assert_eq!(rest("she called Grace K"), Some("elly".to_string()));
    assert_eq!(rest("aboard the Nautilus"), None);
}

/// A multi-word name: the prefix may span words, and while only the first word is typed
/// the whole remainder is suggested.
#[test]
fn a_multi_word_name() {
    assert_eq!(rest("the Mill"), Some("ennium Falcon".to_string()));
    assert_eq!(rest("the Millennium Fa"), Some("lcon".to_string()));
    let found = suggest("the Millennium Fa").expect("a suggestion");
    assert_eq!(found.typed_chars, "Millennium Fa".chars().count());
    assert_eq!(found.name, "Millennium Falcon");
}

/// An alias is a name of its own.
#[test]
fn an_alias_is_suggested() {
    assert_eq!(rest("and then the prof"), Some("essor".to_string()));
    let found = suggest("and then the prof").expect("a suggestion");
    assert_eq!(found.name, "the professor");
    assert_eq!(found.typed_chars, "the prof".chars().count());
}

/// The guard for a capital that says nothing: at the start of a sentence "The" is a word,
/// not the start of Theodora, and needs one more letter.
#[test]
fn a_sentence_start_needs_one_more_letter() {
    assert_eq!(SENTENCE_START_MIN_PREFIX_CHARS, 4);
    // The paragraph's start, after a full stop, after a question and a closing quote,
    // after an opening dash of dialogue, after a line break.
    for before in [
        "The",
        "It was late. The",
        "\"Who?\" The",
        "— The",
        "first line\u{2028}The",
        "Gone! (The",
    ] {
        assert_eq!(rest(before), None, "{before:?}");
    }
    assert_eq!(rest("It was late. Theo"), Some("dora".to_string()));
    assert_eq!(rest("Theo"), Some("dora".to_string()));
    // Mid-sentence a capital is a name: three letters are enough.
    assert_eq!(rest("and then The"), Some("odora".to_string()));
    assert_eq!(rest("he said, The"), Some("odora".to_string()));
}

/// "Mar" for Marie at a sentence start waits for "Mari".
#[test]
fn a_sentence_start_waits_for_the_fourth_letter() {
    let marie = NameSuggestions::new(&[entity(1, "Marie", &[])], &HashSet::new());
    let at = |before: &str| {
        marie
            .suggest(before, FoldLocale::default())
            .map(|s| s.remainder)
    };
    assert_eq!(at("Mar"), None);
    assert_eq!(at("Mari"), Some("e".into()));
    assert_eq!(at("with Mar"), Some("ie".into()));
}

/// The longest prefix a name extends wins, as the longest name wins in the scan.
#[test]
fn the_longest_prefix_wins() {
    let ships = NameSuggestions::new(
        &[entity(1, "Han Solo", &[]), entity(2, "Solomon", &[])],
        &HashSet::new(),
    );
    let at = |before: &str| ships.suggest(before, FoldLocale::default()).map(|s| s.name);
    assert_eq!(at("with Han Sol"), Some("Han Solo".into()));
    assert_eq!(at("with old Sol"), Some("Solomon".into()));
}

/// Names shorter than the story bible's minimum are not in it.
#[test]
fn short_names_are_left_out() {
    let short = NameSuggestions::new(&[entity(1, "Al", &["Albert"])], &HashSet::new());
    assert_eq!(
        short
            .suggest("with Alb", FoldLocale::default())
            .map(|s| s.name),
        Some("Albert".into())
    );
    assert!(NameSuggestions::new(&[entity(1, "Al", &[])], &HashSet::new()).is_empty());
    assert!(NameSuggestions::default().is_empty());
    assert_eq!(
        NameSuggestions::default().suggest("Nau", FoldLocale::default()),
        None
    );
}

/// The window holds the longest name and the context before it.
#[test]
fn the_window_holds_the_longest_name_and_its_context() {
    let b = bible();
    assert!(b.window_chars() >= "Millennium Falcon".chars().count());
    // A window cut to its size still finds the name at its end.
    let long = format!("{}the Millennium Fa", "x ".repeat(100));
    let chars: Vec<char> = long.chars().collect();
    let cut: String = chars[chars.len() - b.window_chars()..].iter().collect();
    assert_eq!(
        b.suggest(&cut, FoldLocale::default()).map(|s| s.remainder),
        Some("lcon".into())
    );
}

#[test]
fn one_word_is_letters_only() {
    assert!(is_one_word("Nau"));
    assert!(is_one_word("Naut"));
    assert!(!is_one_word("Nau "));
    assert!(!is_one_word("Nau,"));
    assert!(!is_one_word(""));
}
