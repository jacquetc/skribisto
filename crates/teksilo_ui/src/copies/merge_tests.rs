// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The review of a plan, without a window: which answers it starts with, when
//! it can be written, what is sent, how its rows are grouped, and which words
//! each line gets.

use super::*;
use crate::test_support::with_real_messages;

const TEXT: &str = "text/0a/SceneText";
const TITLE: &str = "item/0b/title";
const PLACE: &str = "item/0b/place";
const REMOVED: &str = "item/0c/removed";
const TRASHED: &str = "item/0d/trash";
const PICTURE: &str = "asset/0e";

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

/// A plan with one question of every kind, and rows of every class.
fn plan() -> CopyMergePlanDto {
    CopyMergePlanDto {
        outcome: CopyMergeAnalysis::Ready,
        plan_fingerprint: "plan-1".to_string(),
        base_kind: CopyMergeBase::Snapshot,
        row_keys: strings(&[
            TEXT,
            "item/0b",
            "item/0c",
            "item/0d",
            PICTURE,
            "text/0f/SceneText",
            "item/10",
            "tag/11",
            "word/12",
            "binder/13",
            "later/14",
        ]),
        row_kinds: strings(&[
            "text", "item", "item", "item", "asset", "text", "item", "tag", "word", "binder",
            "later",
        ]),
        row_titles: strings(&[
            "The harbour",
            "The storm",
            "The letter",
            "The attic",
            "map.png",
            "The crossing",
            "The return",
            "Draft",
            "",
            "Manuscript",
            "Something new",
        ]),
        row_classes: strings(&[
            "conflict", "conflict", "conflict", "conflict", "conflict", "merged", "other", "other",
            "mine", "mine", "other",
        ]),
        conflict_keys: strings(&[TEXT, TITLE, PLACE, REMOVED, TRASHED, PICTURE]),
        conflict_row_keys: strings(&[TEXT, "item/0b", "item/0b", "item/0c", "item/0d", PICTURE]),
        conflict_kinds: strings(&[
            "text",
            "scalar",
            "moved",
            "removed_vs_changed",
            "trashed_vs_edited",
            "bytes",
        ]),
        conflict_whats: strings(&[
            "",
            "title",
            "The storm",
            "The letter",
            "The attic",
            "assets/map.png",
        ]),
        conflict_mine: strings(&["", "The storm", "Chapter 2", "", "", "assets/map.png"]),
        conflict_other: strings(&["", "", "Chapter 3", "The letter", "", "assets/map.png"]),
        conflict_base: strings(&["", "The gale", "Chapter 1", "The letter", "", ""]),
        conflict_defaults: strings(&["", "mine", "mine", "other", "mine", "mine"]),
        conflict_allowed: strings(&[
            "mine,other,both",
            "mine,other",
            "mine,other",
            "mine,other",
            "mine,other",
            "mine,other",
        ]),
        notice_kinds: strings(&["texts_only", "order_kept_mine", "day_kept_mine", "later"]),
        notice_subjects: strings(&["", "Manuscript", "2026-08-07", "x"]),
    }
}

fn review() -> Review {
    Review::of(
        &plan(),
        "/home/tav/Novel.skrib",
        "/media/key/Novel (copy).skrib",
    )
}

fn said(text: LocalizedString) -> String {
    text.resolve_now()
}

#[test]
fn every_default_is_preselected_and_a_text_is_left_to_the_writer() {
    let review = review();
    assert_eq!(review.answer(TEXT), None);
    assert_eq!(review.answer(TITLE), Some(Answer::Mine));
    assert_eq!(review.answer(PLACE), Some(Answer::Mine));
    assert_eq!(review.answer(REMOVED), Some(Answer::Other));
    assert_eq!(review.answer(TRASHED), Some(Answer::Mine));
    assert_eq!(review.answer(PICTURE), Some(Answer::Mine));
    assert_eq!(review.unanswered(), 1);
}

#[test]
fn nothing_can_be_written_until_every_question_has_an_answer() {
    let mut review = review();
    assert_eq!(review.unanswered(), 1);
    // Changing an answer that had a default does not answer the text.
    assert!(review.set_answer(TITLE, Answer::Other));
    assert_eq!(review.unanswered(), 1);
    assert!(review.set_answer(TEXT, Answer::Other));
    assert_eq!(review.unanswered(), 0);
}

#[test]
fn an_answer_a_question_does_not_allow_is_not_taken() {
    let mut review = review();
    assert!(!review.set_answer(TITLE, Answer::Both));
    assert_eq!(review.answer(TITLE), Some(Answer::Mine));
    assert!(!review.set_answer("item/none", Answer::Mine));
    assert_eq!(review.choices_for_apply().0.len(), 5);
}

#[test]
fn keeping_both_for_all_answers_only_what_is_unanswered_and_allows_it() {
    let mut review = review();
    assert!(review.can_keep_both());
    assert_eq!(review.keep_both_for_all(), vec![TEXT.to_string()]);
    assert_eq!(review.answer(TEXT), Some(Answer::Both));
    // The defaults stay: none of them allows Both, and none was unanswered.
    assert_eq!(review.answer(TITLE), Some(Answer::Mine));
    assert_eq!(review.answer(REMOVED), Some(Answer::Other));
    assert_eq!(review.unanswered(), 0);
    // A second press has nothing left to answer.
    assert!(!review.can_keep_both());
    assert!(review.keep_both_for_all().is_empty());
}

#[test]
fn keeping_both_for_all_leaves_an_answer_already_given() {
    let mut review = review();
    assert!(review.set_answer(TEXT, Answer::Mine));
    assert!(!review.can_keep_both());
    assert!(review.keep_both_for_all().is_empty());
    assert_eq!(review.answer(TEXT), Some(Answer::Mine));
}

#[test]
fn the_answers_are_sent_by_key_in_the_order_of_the_plan() {
    let mut review = review();
    // The unanswered text is not sent: the command refuses a plan with a
    // question left open, and the review does not send one.
    let (keys, choices) = review.choices_for_apply();
    assert_eq!(keys, strings(&[TITLE, PLACE, REMOVED, TRASHED, PICTURE]));
    assert_eq!(choices, strings(&["mine", "mine", "other", "mine", "mine"]));

    review.set_answer(TEXT, Answer::Both);
    review.set_answer(PLACE, Answer::Other);
    let (keys, choices) = review.choices_for_apply();
    assert_eq!(
        keys,
        strings(&[TEXT, TITLE, PLACE, REMOVED, TRASHED, PICTURE])
    );
    assert_eq!(
        choices,
        strings(&["both", "mine", "other", "other", "mine", "mine"])
    );
}

#[test]
fn questions_are_grouped_under_the_row_they_are_about() {
    let review = review();
    let groups = review.groups();
    let shape: Vec<(&str, Vec<&str>)> = groups
        .iter()
        .map(|group| {
            (
                group.row.key.as_str(),
                group.conflicts.iter().map(|c| c.key.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        vec![
            (TEXT, vec![TEXT]),
            ("item/0b", vec![TITLE, PLACE]),
            ("item/0c", vec![REMOVED]),
            ("item/0d", vec![TRASHED]),
            (PICTURE, vec![PICTURE]),
        ]
    );
}

#[test]
fn what_needs_no_answer_is_listed_by_where_it_comes_from() {
    let review = review();
    let keys = |rows: Vec<Row>| rows.into_iter().map(|row| row.key).collect::<Vec<_>>();
    assert_eq!(keys(review.merged_rows()), strings(&["text/0f/SceneText"]));
    assert_eq!(
        keys(review.taken_rows()),
        strings(&["item/10", "tag/11", "later/14"])
    );
    assert_eq!(review.kept_count(), 2);
    assert!(review.merged_rows()[0].is_text());
}

fn kept_both(review: &Review) -> Vec<&str> {
    let rows = review.texts_kept_both();
    rows.into_iter().map(|row| row.title.as_str()).collect()
}

#[test]
fn the_texts_answered_both_are_the_ones_to_reread() {
    let mut review = review();
    assert!(review.texts_kept_both().is_empty());
    review.set_answer(TEXT, Answer::Both);
    assert_eq!(kept_both(&review), ["The harbour"]);
    review.set_answer(TEXT, Answer::Other);
    assert!(review.texts_kept_both().is_empty());
}

#[test]
fn a_plan_with_a_vector_cut_short_still_reads() {
    let mut plan = plan();
    plan.conflict_defaults.truncate(1);
    plan.conflict_allowed.truncate(1);
    plan.row_titles.clear();
    let review = Review::of(&plan, "a", "b");
    // No default and no allowed answer: the question stays open, and nothing
    // can be written.
    assert_eq!(review.unanswered(), 6);
    assert_eq!(review.groups().len(), 5);
}

#[test]
fn a_row_with_a_question_is_one_to_decide_whatever_its_class_says() {
    let mut plan = plan();
    plan.row_classes[0] = "merged".to_string();
    let review = Review::of(&plan, "a", "b");
    assert_eq!(review.groups()[0].row.class, RowClass::Conflict);
    assert_eq!(review.merged_rows().len(), 1);
}

#[test]
fn a_row_is_named_by_its_kind_and_its_title() {
    with_real_messages(|| {
        let review = review();
        let label = |key: &str| said(review.row(key).unwrap().label());
        assert_eq!(label(TEXT), "Text: The harbour");
        assert_eq!(label(PICTURE), "Picture: map.png");
        assert_eq!(label("tag/11"), "Tag: Draft");
        // Nothing to call it by: its kind alone.
        assert_eq!(label("word/12"), "Dictionary word");
        // A kind this build has no word for: its title alone.
        assert_eq!(label("later/14"), "Something new");
    });
}

#[test]
fn each_kind_of_question_says_what_disagrees() {
    with_real_messages(|| {
        let review = review();
        let sentence = |key: &str| said(review.conflict(key).unwrap().sentence());
        assert_eq!(
            sentence(TEXT),
            "Both changed this text, and the changes meet."
        );
        assert_eq!(sentence(TITLE), "“Title” was given two values.");
        assert_eq!(sentence(PLACE), "Moved to two places.");
        // The project no longer has it; the copy changed it.
        assert_eq!(
            sentence(REMOVED),
            "Removed in this project, changed in the copy."
        );
        // The default keeps it out of the trash, on the project's side: the
        // project changed it.
        assert_eq!(
            sentence(TRASHED),
            "Changed in this project, put in the trash in the copy."
        );
        assert_eq!(sentence(PICTURE), "Both changed the file assets/map.png.");
    });
}

#[test]
fn the_side_that_removed_or_trashed_is_the_one_named() {
    with_real_messages(|| {
        let mut plan = plan();
        // Told by the default, which keeps it: a title may be empty.
        plan.conflict_defaults[3] = "mine".to_string();
        plan.conflict_mine[3] = String::new();
        plan.conflict_defaults[4] = "other".to_string();
        let review = Review::of(&plan, "a", "b");
        assert_eq!(
            said(review.conflict(REMOVED).unwrap().sentence()),
            "Changed in this project, removed in the copy."
        );
        assert_eq!(
            said(review.conflict(TRASHED).unwrap().sentence()),
            "Put in the trash in this project, changed in the copy."
        );
    });
}

#[test]
fn a_kind_of_question_from_a_later_version_shows_its_two_values() {
    with_real_messages(|| {
        let mut plan = plan();
        plan.conflict_kinds[1] = "later".to_string();
        let review = Review::of(&plan, "a", "b");
        let conflict = review.conflict(TITLE).unwrap();
        assert_eq!(conflict.kind, ConflictKind::Scalar);
        assert_eq!(conflict.value_lines().len(), 3);
    });
}

#[test]
fn the_two_values_are_shown_where_they_are_values() {
    with_real_messages(|| {
        let review = review();
        let lines = |key: &str| -> Vec<String> {
            review
                .conflict(key)
                .unwrap()
                .value_lines()
                .into_iter()
                .map(said)
                .collect()
        };
        // An empty value is said, not left as a line that ends on a colon.
        assert_eq!(
            lines(TITLE),
            [
                "This project: The storm",
                "The copy: (nothing)",
                "Before: The gale"
            ]
        );
        assert_eq!(
            lines(PLACE),
            [
                "This project: Chapter 2",
                "The copy: Chapter 3",
                "Before: Chapter 1"
            ]
        );
        // A title or a path is already in the sentence and the row.
        for key in [TEXT, REMOVED, TRASHED, PICTURE] {
            assert!(lines(key).is_empty(), "{key}");
        }
    });
}

#[test]
fn each_notice_is_one_sentence_and_the_base_is_said_once() {
    with_real_messages(|| {
        let review = review();
        let lines: Vec<String> = review.notice_lines().into_iter().map(said).collect();
        // "texts_only" is what the first line of the review says; a kind this
        // build does not know has no sentence.
        assert_eq!(
            lines,
            [
                "The order of “Manuscript” could not be brought together. This project's order is kept, and what the copy adds comes after its neighbours.",
                "Both counted words on 2026-08-07. This project's count is kept. Which words of that day the two share cannot be told, so what only the copy wrote or took out that day may not be counted for it.",
            ]
        );

        let all = [
            NoticeKind::NoCommonState,
            NoticeKind::TextsOnly,
            NoticeKind::OrderKeptMine,
            NoticeKind::ReadingChanged,
            NoticeKind::MoveRefused,
            NoticeKind::OutOfTrash,
            NoticeKind::CommentDetached,
            NoticeKind::KeptBoth,
            NoticeKind::DayKeptMine,
            NoticeKind::DayShortInCopy,
            NoticeKind::ReferenceDropped,
            NoticeKind::TrashedWith,
            NoticeKind::FootnoteDetached,
            NoticeKind::FootnoteRelabelled,
            NoticeKind::PairedByTitle,
        ];
        let mut sentences = Vec::new();
        for kind in all {
            let notice = Notice {
                kind,
                subject: "The harbour".to_string(),
            };
            match notice.sentence() {
                None => assert!(
                    matches!(kind, NoticeKind::NoCommonState | NoticeKind::TextsOnly),
                    "{kind:?}"
                ),
                Some(sentence) => {
                    let sentence = said(sentence);
                    // Each names what it is about; pairing by title names
                    // the items paired.
                    assert!(sentence.contains("The harbour"), "{sentence}");
                    assert!(!sentence.starts_with("copies-"), "{sentence}");
                    sentences.push(sentence);
                }
            }
        }
        sentences.sort();
        sentences.dedup();
        assert_eq!(sentences.len(), 13, "each kind has its own sentence");
    });
}

/// A question about a field names it in the writer's words: the name the
/// project file gives the field is never shown.
#[test]
fn a_field_is_named_in_words_and_never_by_the_name_the_file_gives_it() {
    with_real_messages(|| {
        let asked = |what: &str, mine: &str, other: &str| {
            let mut plan = plan();
            plan.conflict_whats[1] = what.to_string();
            plan.conflict_mine[1] = mine.to_string();
            plan.conflict_other[1] = other.to_string();
            plan.conflict_base[1] = String::new();
            let review = Review::of(&plan, "a", "b");
            let conflict = review.conflict(TITLE).unwrap();
            (
                said(conflict.sentence()),
                conflict
                    .value_lines()
                    .into_iter()
                    .map(said)
                    .collect::<Vec<_>>(),
            )
        };
        // A value the writer typed: shown as it is.
        assert_eq!(
            asked("sub_title", "A winter", "A summer"),
            (
                "“Subtitle” was given two values.".to_string(),
                vec![
                    "This project: A winter".to_string(),
                    "The copy: A summer".to_string()
                ]
            )
        );
        // Yes and no are said in the writer's language, not the plan's.
        assert_eq!(
            asked("is_exportable", "yes", "no"),
            (
                "“Included in exports” was given two values.".to_string(),
                vec!["This project: yes".to_string(), "The copy: no".to_string()]
            )
        );
        // A field of a group is told by its group.
        assert_eq!(
            asked("smart_punctuation.quotes", "yes", "no").0,
            "“Typing aids” was given two values."
        );
        // A value that is a name the file gives one of a few choices is said
        // in words, never by that name.
        assert_eq!(
            asked("role", "Folder", "Item"),
            (
                "“Type” was given two values.".to_string(),
                vec![
                    "This project: Folder".to_string(),
                    "The copy: Item".to_string()
                ]
            )
        );
        // A field this build has no word for is still not named by the file's,
        // and its two values, all there is to go by, are shown as they are.
        let (sentence, lines) = asked("some_later_field", "a_b", "c_d");
        assert_eq!(sentence, "“Another setting” was given two values.");
        assert_eq!(lines, ["This project: a_b", "The copy: c_d"]);
    });
}

/// Every question about a value shows the two values in the writer's words,
/// for the fields whose values are names the project file gives one of a few
/// choices, and for those that read "Another setting" before.
#[test]
fn every_question_shows_its_two_choices_in_words() {
    with_real_messages(|| {
        let lines = |what: &str, mine: &str, other: &str| -> Vec<String> {
            let mut plan = plan();
            plan.conflict_whats[1] = what.to_string();
            plan.conflict_mine[1] = mine.to_string();
            plan.conflict_other[1] = other.to_string();
            plan.conflict_base[1] = String::new();
            let review = Review::of(&plan, "a", "b");
            let conflict = review.conflict(TITLE).unwrap();
            assert_ne!(
                Field::named(what),
                Field::Other,
                "{what} has a word of its own"
            );
            conflict.value_lines().into_iter().map(said).collect()
        };
        let pair = |mine: &str, other: &str| {
            vec![
                format!("This project: {mine}"),
                format!("The copy: {other}"),
            ]
        };
        assert_eq!(
            lines("category", "Planned", "NeedsWork"),
            pair("Planned", "Needs work")
        );
        assert_eq!(
            lines("goal_unit", "Words", "Characters"),
            pair("Words", "Characters")
        );
        assert_eq!(
            lines("sub_role", "ChapterScene", "Scene"),
            pair("Chapter", "Scene")
        );
        assert_eq!(
            lines("sub_role", "None", "BookBegin"),
            pair("Folder", "Book start")
        );
        assert_eq!(
            lines(
                "smart_punctuation.quote_style",
                "curly_double",
                "guillemets"
            ),
            pair("“Double”", "«Guillemets»")
        );
        assert_eq!(
            lines("smart_punctuation", "", "{\"dashes\":true}"),
            pair("the application's settings", "settings of its own")
        );
        assert_eq!(
            lines("export_style", "neutral", "my-own-style"),
            pair("Neutral", "my-own-style")
        );
        assert_eq!(
            lines("weekday_mask", "31", "96"),
            pair("Mon, Tue, Wed, Thu, Fri", "Sat, Sun")
        );
        assert_eq!(lines("weekday_mask", "0", "1"), pair("no day", "Mon"));
        assert_eq!(
            lines("kind", "StoredFile", "WebLink"),
            pair("a file kept in the project", "a web link")
        );
        assert_eq!(
            lines("kind", "Paragraph", "Document"),
            pair("on a paragraph", "on the whole text")
        );
        assert_eq!(
            lines("kind", "Item", "BookCumulative"),
            pair(
                "the words of this item",
                "the words of the whole book so far"
            )
        );
        assert_eq!(
            lines("target_date", "2027-03-01", "2027-04-01"),
            pair("2027-03-01", "2027-04-01")
        );
        assert_eq!(
            lines("target_word_count", "80000", ""),
            pair("80000", "(nothing)")
        );
        assert_eq!(
            lines("file_name", "map.png", "harbour.png"),
            pair("map.png", "harbour.png")
        );
        assert_eq!(
            lines("activated", "yes", "no"),
            pair("in use", "in the trash")
        );
        assert_eq!(
            lines("text", "Part One", "The Sea"),
            pair("Part One", "The Sea")
        );
        assert_eq!(
            lines("dict_language", "[\"en-US\"]", "[\"en-US\",\"fr-FR\"]"),
            pair("en-US", "en-US, fr-FR")
        );
    });
}

/// The names serde gives the fields of a struct `T`, or the variants of an
/// enum `T`, read off its `Deserialize` without a value: what a project file
/// writes for it, and so what a plan names.
fn names_of<T: serde::de::DeserializeOwned>() -> Vec<&'static str> {
    use serde::de::{Error, Visitor};
    struct Names<'a>(&'a mut Vec<&'static str>);
    impl<'de> serde::Deserializer<'de> for Names<'_> {
        type Error = serde::de::value::Error;
        fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Self::Error> {
            Err(Self::Error::custom("names only"))
        }
        fn deserialize_struct<V: Visitor<'de>>(
            self,
            _: &'static str,
            fields: &'static [&'static str],
            _: V,
        ) -> Result<V::Value, Self::Error> {
            self.0.extend_from_slice(fields);
            Err(Self::Error::custom("names only"))
        }
        fn deserialize_enum<V: Visitor<'de>>(
            self,
            _: &'static str,
            variants: &'static [&'static str],
            _: V,
        ) -> Result<V::Value, Self::Error> {
            self.0.extend_from_slice(variants);
            Err(Self::Error::custom("names only"))
        }
        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
            bytes byte_buf option unit unit_struct newtype_struct seq tuple
            tuple_struct map identifier ignored_any
        }
    }
    let mut names = Vec::new();
    let _ = T::deserialize(Names(&mut names));
    assert!(
        !names.is_empty(),
        "{} gave no names",
        std::any::type_name::<T>()
    );
    names
}

/// The fields of the rows `project_merge` merges field by field that it never
/// asks about, with why. Anything else a project file holds in those rows can
/// be a question, and needs a word.
const NEVER_ASKED: &[(&str, &str)] = &[
    ("created_at", "a moment the app stamps: the later is kept"),
    ("updated_at", "a moment the app stamps: the later is kept"),
    ("trashed_at", "a moment the app stamps: the later is kept"),
    ("file_id", "a row's number in its file"),
    ("uid", "a row's identity"),
    ("unique_id", "the project's identity"),
    (
        "content_hash",
        "a picture's identity; a resource's bytes go whole",
    ),
    ("path", "where a file is kept inside the project"),
    ("item_order", "the order of a binder, merged on its own"),
    ("indent", "where an item stands, merged with the order"),
    (
        "inline_contents",
        "an item's titles, merged as rows of their own",
    ),
    ("prose_refs", "an item's texts, merged as rows of their own"),
    (
        "replies",
        "a comment's replies, merged as rows of their own",
    ),
    ("holidays", "a plan's holidays, merged as rows of their own"),
    (
        "milestones",
        "a plan's milestones, merged as rows of their own",
    ),
    (
        "tag_ids",
        "a list: what either added, less what either removed",
    ),
    (
        "dict_word_ids",
        "a list: what either added, less what either removed",
    ),
    (
        "text_replacement_rule_ids",
        "a list: what either added, less what either removed",
    ),
    (
        "reference_ids",
        "a list: what either added, less what either removed",
    ),
    (
        "point_of_view_ids",
        "a list: what either added, less what either removed",
    ),
    (
        "book_ids",
        "a list: what either added, less what either removed",
    ),
    (
        "resource_ids",
        "a list: what either added, less what either removed",
    ),
    (
        "aliases",
        "a list: what either added, less what either removed",
    ),
    (
        "range_start",
        "where a comment points: found again in the merged text",
    ),
    (
        "range_length",
        "where a comment points: found again in the merged text",
    ),
    (
        "quote_prefix",
        "where a comment points: found again in the merged text",
    ),
    (
        "quote_exact",
        "where a comment points: found again in the merged text",
    ),
    (
        "quote_exact_truncated",
        "where a comment points: found again in the merged text",
    ),
    (
        "quote_suffix",
        "where a comment points: found again in the merged text",
    ),
    (
        "block_ordinal_hint",
        "where a comment points: found again in the merged text",
    ),
    (
        "orphaned",
        "where a comment points: found again in the merged text",
    ),
    (
        "orphan_reason",
        "where a comment points: found again in the merged text",
    ),
    (
        "origin_binder_id",
        "where a trashed row came from, taken with it",
    ),
    (
        "trashed_binder",
        "what a trash entry is about, its identity",
    ),
    (
        "trashed_binder_item",
        "what a trash entry is about, its identity",
    ),
    ("book_item", "the book a plan is about, its identity"),
    ("target_item", "what a milestone is about, its identity"),
];

/// Every field a plan can ask about has a word, and its values are shown in
/// words. The fields are read off the rows of a project file that
/// `project_merge` merges field by field, so a field a later change adds to
/// one of them fails here until it has a word or is said never to be asked.
/// So does a choice a later change adds to one of the lists of choices a
/// question shows.
#[test]
fn every_field_a_plan_asks_about_has_a_word() {
    use skrib_format as f;
    let rows: Vec<(&str, Vec<&'static str>)> = vec![
        ("", names_of::<f::WorkFile>()),
        ("smart_punctuation.", names_of::<f::SmartPunctuationFile>()),
        ("", names_of::<f::BinderTagFile>()),
        ("", names_of::<f::BinderStatusFile>()),
        ("", names_of::<f::DictWordFile>()),
        ("", names_of::<f::TextReplacementRuleFile>()),
        ("", names_of::<f::NoteTemplateFile>()),
        ("", names_of::<f::AssetFile>()),
        ("", names_of::<f::ResourceFile>()),
        ("", names_of::<f::BinderFile>()),
        ("", names_of::<f::BinderItemFile>()),
        ("", names_of::<f::InlineContent>()),
        ("", names_of::<f::ProseRef>()),
        ("", names_of::<f::CommentFile>()),
        ("", names_of::<f::CommentReplyFile>()),
        ("", names_of::<f::FootnoteFile>()),
        ("", names_of::<f::TrashInfoFile>()),
        ("", names_of::<f::PaceFile>()),
        ("", names_of::<f::HolidayFile>()),
        ("", names_of::<f::MilestoneFile>()),
    ];
    let never: std::collections::BTreeSet<&str> = NEVER_ASKED.iter().map(|(f, _)| *f).collect();
    let mut asked = vec!["body".to_string(), "order".to_string()];
    for (group, fields) in &rows {
        for field in fields {
            if !never.contains(field) {
                asked.push(format!("{group}{field}"));
            }
        }
    }
    for what in &asked {
        assert_ne!(Field::named(what), Field::Other, "{what} has no word");
    }
    // Each list of choices a question names in words.
    use common::entities as e;
    let choices: Vec<(&str, Vec<String>)> = vec![
        (
            "role",
            names_of::<e::BinderItemRole>()
                .iter()
                .map(|n| n.to_string())
                .collect(),
        ),
        (
            "sub_role",
            names_of::<e::BinderItemSubRole>()
                .iter()
                .map(|n| n.to_string())
                .collect(),
        ),
        (
            "category",
            names_of::<e::StatusCategory>()
                .iter()
                .map(|n| n.to_string())
                .collect(),
        ),
        (
            "goal_unit",
            names_of::<e::GoalUnit>()
                .iter()
                .map(|n| n.to_string())
                .collect(),
        ),
        (
            "kind",
            names_of::<e::ResourceKind>()
                .iter()
                .map(|n| n.to_string())
                .collect(),
        ),
        (
            "kind",
            names_of::<e::CommentAnchorKind>()
                .iter()
                .map(|n| n.to_string())
                .collect(),
        ),
        (
            "kind",
            names_of::<e::MilestoneKind>()
                .iter()
                .map(|n| n.to_string())
                .collect(),
        ),
        // The file writes a quotation style by a name of its own: the
        // variant's, in lower case words joined by `_`.
        (
            "smart_punctuation.quote_style",
            names_of::<e::QuoteStyle>()
                .iter()
                .map(|n| snake(n))
                .collect(),
        ),
        (
            "export_style",
            skribisto_compiler::builtin_presets()
                .iter()
                .filter(|p| p.builtin)
                .map(|p| p.id.clone())
                .collect(),
        ),
    ];
    for (what, names) in &choices {
        assert!(names.len() > 1, "{what}");
        for name in names {
            let last = what.rsplit('.').next().unwrap_or(what);
            assert!(
                choice_word(last, name).is_some(),
                "the choice {name} of {what} has no word"
            );
        }
    }
    with_real_messages(|| {
        for (what, names) in &choices {
            for name in names {
                let shown = said_value(what, name);
                assert!(!shown.starts_with("copies-"), "{shown}");
            }
        }
    });
    with_real_messages(|| {
        let mut labels: Vec<String> = [
            Field::Title,
            Field::Subtitle,
            Field::Name,
            Field::Label,
            Field::Color,
            Field::Description,
            Field::Body,
            Field::Author,
            Field::Status,
            Field::Cover,
            Field::Favorite,
            Field::Exportable,
            Field::Numbering,
            Field::Goal,
            Field::Category,
            Field::Resolved,
            Field::Type,
            Field::Schedule,
            Field::TypingAids,
            Field::Replacement,
            Field::Word,
            Field::PictureDescription,
            Field::Location,
            Field::TagOptions,
            Field::ExportStyle,
            Field::Order,
            Field::InUse,
            Field::TargetDate,
            Field::TargetCount,
            Field::PictureFile,
            Field::Language,
            Field::Other,
        ]
        .into_iter()
        .map(|field| said(field.label()))
        .collect();
        for label in &labels {
            assert!(
                !label.starts_with("copies-") && !label.contains('_'),
                "{label}"
            );
        }
        labels.sort();
        labels.dedup();
        assert_eq!(labels.len(), 32, "each field has its own word");
    });
}

/// Files that cannot stand side by side are named, each side's under the
/// sentence that asks which to keep.
#[test]
fn files_that_cannot_be_kept_together_are_named() {
    with_real_messages(|| {
        let conflict = Conflict {
            key: "file/ext/a".into(),
            row_key: "file/ext/a".into(),
            kind: ConflictKind::named("clash"),
            what: "ext/a".into(),
            mine: "ext/a".into(),
            other: "ext/a/b, ext/a/c".into(),
            base: String::new(),
            default: None,
            allowed: vec![Answer::Mine, Answer::Other],
            measured: true,
        };
        let sentence = said(conflict.sentence());
        assert!(sentence.contains("cannot be kept together"), "{sentence}");
        let lines: Vec<String> = conflict.value_lines().into_iter().map(said).collect();
        assert_eq!(lines, ["This project: ext/a", "The copy: ext/a/b, ext/a/c"]);
    });
}

#[test]
fn what_the_merge_is_measured_against_is_said_for_each_base() {
    with_real_messages(|| {
        assert_eq!(
            said(base_line(&CopyMergeBase::Snapshot)),
            "Measured against the state the two had in common: what only one of them changed is kept without a question."
        );
        // With no common state for the whole project, what differs is asked; what one of
        // the two has alone is kept, and the writer is told what that means.
        let history = said(base_line(&CopyMergeBase::TextHistory));
        assert!(
            history.starts_with(
                "The last state the two had in common is no longer on record in full."
            )
        );
        let none = said(base_line(&CopyMergeBase::None));
        assert!(none.starts_with("Neither file records what the two had in common."));
        assert!(
            history.contains("is kept when nothing shows the other ever had it"),
            "{history}"
        );
        assert!(none.contains("What only one of them has is kept"), "{none}");
        for line in [&history, &none] {
            assert!(line.contains("You are asked about"), "{line}");
            assert!(
                line.contains("something you deleted may therefore come back"),
                "{line}"
            );
        }
    });
}

#[test]
fn a_plan_that_is_not_ready_says_why() {
    with_real_messages(|| {
        let name = "Novel (copy).skrib";
        assert!(analysis_refusal(&CopyMergeAnalysis::Ready, name, CopyNow::Here).is_none());
        let mut sentences = Vec::new();
        for outcome in [
            CopyMergeAnalysis::NothingToMerge,
            CopyMergeAnalysis::OtherUnreadable,
            CopyMergeAnalysis::OtherNeedsNewerVersion,
            CopyMergeAnalysis::DifferentProject,
            CopyMergeAnalysis::MineFolderNotWhole,
        ] {
            let sentence =
                said(analysis_refusal(&outcome, name, CopyNow::Here).expect("a refusal is worded"));
            assert!(!sentence.starts_with("copies-"), "{sentence}");
            if outcome == CopyMergeAnalysis::MineFolderNotWhole {
                assert!(sentence.starts_with("Nothing was written"), "{sentence}");
            }
            sentences.push(sentence);
        }
        assert_eq!(
            sentences[0],
            "The two no longer differ that way: one of them now holds everything the other does. Bring the copy in again."
        );
        sentences.sort();
        sentences.dedup();
        assert_eq!(sentences.len(), 5, "each outcome has its own sentence");
    });
}

#[test]
fn a_merge_that_wrote_nothing_says_so_for_each_way_it_ended() {
    with_real_messages(|| {
        let name = "Novel (copy).skrib";
        let ended = |outcome| CopyMergeResultDto {
            outcome,
            ..Default::default()
        };
        assert!(not_merged(&ended(CopyMergeOutcome::Merged), name, CopyNow::Here).is_none());
        let mut sentences = Vec::new();
        for outcome in [
            CopyMergeOutcome::PlanChanged,
            CopyMergeOutcome::Unanswered,
            CopyMergeOutcome::OtherUnreadable,
            CopyMergeOutcome::OtherNeedsNewerVersion,
            CopyMergeOutcome::DifferentProject,
            CopyMergeOutcome::TargetFolderNotWhole,
            CopyMergeOutcome::TargetMissing,
        ] {
            let sentence = said(not_merged(&ended(outcome), name, CopyNow::Here).expect("worded"));
            assert!(sentence.starts_with("Nothing was written"), "{sentence}");
            sentences.push(sentence);
        }
        sentences.sort();
        sentences.dedup();
        assert_eq!(sentences.len(), 7, "each outcome has its own sentence");
    });
}

/// The project's file was replaced by somebody else while the merge was being
/// written: when the file that was read exists only as the copy kept of it,
/// the writer is told where that copy is.
#[test]
fn the_writer_is_told_where_the_only_copy_of_their_file_is_kept() {
    with_real_messages(|| {
        let mut done = CopyMergeResultDto {
            outcome: CopyMergeOutcome::MineChanged,
            ..Default::default()
        };
        assert_eq!(
            said(not_merged(&done, "x", CopyNow::Here).unwrap()),
            "Nothing was brought together: your project's file changed meanwhile. Bring the copy in again."
        );
        let kept = "/home/tav/backups/set-aside/Novel (set aside 2026-08-07 120000).skrib";
        done.mine_aside_path = kept.to_string();
        let sentence = said(not_merged(&done, "x", CopyNow::Here).unwrap());
        assert!(sentence.contains(kept), "{sentence}");
        assert!(
            sentence.starts_with("Nothing was brought together"),
            "{sentence}"
        );
    });
}

#[test]
fn a_merge_that_was_written_says_where_the_two_versions_are_and_what_to_reread() {
    with_real_messages(|| {
        let mut done = CopyMergeResultDto {
            outcome: CopyMergeOutcome::Merged,
            mine_aside_path: "/b/mine.skrib".to_string(),
            other_aside_path: "/b/other.skrib".to_string(),
            ..Default::default()
        };
        let lines = |done: &CopyMergeResultDto, in_backups, reread: &[String]| -> Vec<String> {
            merged_details(done, in_backups, reread)
                .into_iter()
                .map(said)
                .collect()
        };
        // Nothing about comments when none moved, nothing to reread when no
        // text was answered Both.
        assert_eq!(
            lines(&done, true, &[]),
            ["The two versions from before are kept with your backups, in Work ▸ Backups…."]
        );
        // Kept beside the project, Backups does not list them: their paths.
        assert_eq!(
            lines(&done, false, &[]),
            ["The two versions from before are kept at /b/mine.skrib and /b/other.skrib."]
        );
        done.comments_moved = 1;
        done.comments_orphaned = 3;
        assert_eq!(
            lines(&done, true, &strings(&["The harbour", "The storm"]))[1..],
            [
                "1 comment was moved with its text.",
                "3 comments lost their place in the text and are kept without one.",
                "Reread “The harbour”, “The storm”: the copy's paragraphs were put after yours, unmarked.",
            ]
        );
    });
}

#[test]
fn an_answer_goes_by_the_name_the_commands_know() {
    for answer in [Answer::Mine, Answer::Other, Answer::Both] {
        assert_eq!(Answer::named(answer.name()), Some(answer));
    }
    assert_eq!(Answer::named(""), None);
}

/// `CurlyDouble` as `curly_double`.
fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// A value as a question shows it.
fn said_value(what: &str, value: &str) -> String {
    super::said(what, value)
}

/// A binder with no name, which the plan names by a mark of its place, is said
/// in the writer's language, alone or inside an item's name; other text is left
/// as it is.
#[test]
fn a_binder_with_no_name_is_said_in_the_writers_language() {
    use frontend::copy_management::merging::UNNAMED_BINDER_MARK as MARK;
    let binder = tr!(copies_merge_unnamed_binder(place = 2)).resolve_now();
    assert_eq!(super::spoken(&format!("{MARK}2{MARK}")), binder);
    assert_eq!(
        super::spoken(&format!("{MARK}2{MARK} 4")),
        format!("{binder} 4")
    );
    assert_eq!(super::spoken("Manuscript 4"), "Manuscript 4");
    assert!(!super::spoken(&format!("{MARK}2{MARK}")).contains(MARK));
    assert_eq!(
        super::spoken(&format!("{MARK}{MARK}")),
        tr!(untitled()).resolve_now()
    );
}

const NOTES: &str = "notes/0a/SceneText";
const COMMENT: &str = "notes/0a/SceneText/0f/removed";

/// [`plan`], with one more question: a comment of the first text, which this project
/// deleted and the copy still has.
fn plan_with_a_comment() -> CopyMergePlanDto {
    let mut plan = plan();
    plan.row_keys.push(NOTES.to_string());
    plan.row_kinds.push("note".to_string());
    plan.row_titles.push("The harbour".to_string());
    plan.row_classes.push("conflict".to_string());
    plan.conflict_keys.push(COMMENT.to_string());
    plan.conflict_row_keys.push(NOTES.to_string());
    plan.conflict_kinds.push("removed_vs_changed".to_string());
    plan.conflict_whats.push("Is it late enough?".to_string());
    plan.conflict_mine.push(String::new());
    plan.conflict_other.push("Is it late enough?".to_string());
    plan.conflict_base.push("Is it late enough?".to_string());
    plan.conflict_defaults.push("other".to_string());
    plan.conflict_allowed.push("mine,other".to_string());
    plan
}

/// A question about a comment names its text, and shows which comment it is. One
/// about a whole row, which its title already names, shows nothing more.
#[test]
fn a_question_about_a_comment_names_its_text_and_shows_the_comment() {
    with_real_messages(|| {
        let mut review = Review::of(&plan_with_a_comment(), "a", "b");
        let group = review
            .groups()
            .into_iter()
            .find(|g| g.row.key == NOTES)
            .unwrap();
        assert_eq!(said(group.row.label()), "Comment or footnote: The harbour");
        assert_eq!(group.conflicts.len(), 1);

        let shown: Vec<String> = review
            .conflict(COMMENT)
            .unwrap()
            .value_lines()
            .into_iter()
            .map(said)
            .collect();
        assert_eq!(
            shown,
            ["This project: (nothing)", "The copy: Is it late enough?"]
        );
        assert!(review.conflict(REMOVED).unwrap().value_lines().is_empty());

        // Kept until answered, and answered either way.
        assert_eq!(review.answer(COMMENT), Some(Answer::Other));
        review.set_answer(COMMENT, Answer::Mine);
        assert_eq!(review.answer(COMMENT), Some(Answer::Mine));
    });
}

/// "Changed" is said only of what was measured against the state the two had in common:
/// without it, all that is known is that one of the two no longer has the thing.
#[test]
fn what_one_side_removed_is_said_to_be_changed_only_when_that_is_known() {
    with_real_messages(|| {
        for (base, mine, other) in [
            (
                CopyMergeBase::Snapshot,
                "Removed in this project, changed in the copy.",
                "Changed in this project, removed in the copy.",
            ),
            (
                CopyMergeBase::TextHistory,
                "Removed in this project, still in the copy.",
                "Still in this project, removed in the copy.",
            ),
            (
                CopyMergeBase::None,
                "Removed in this project, still in the copy.",
                "Still in this project, removed in the copy.",
            ),
        ] {
            let mut plan = plan_with_a_comment();
            plan.base_kind = base;
            let review = Review::of(&plan, "a", "b");
            assert_eq!(said(review.conflict(COMMENT).unwrap().sentence()), mine);
            *plan.conflict_defaults.last_mut().unwrap() = "mine".to_string();
            let review = Review::of(&plan, "a", "b");
            assert_eq!(said(review.conflict(COMMENT).unwrap().sentence()), other);
        }
    });
}

/// An untitled scene or chapter, which a plan names by a mark of its number and its
/// language, is said as the binder says it, in the language of the book.
#[test]
fn an_untitled_scene_is_said_as_the_binder_says_it() {
    use frontend::copy_management::merging::UNNAMED_BINDER_MARK as MARK;
    with_real_messages(|| {
        for (mark, name) in [
            ("scene 2 fr-FR", "Scène 2"),
            ("scene 2 en-US", "Scene 2"),
            ("scene 0 en-US", "Scene"),
            ("chapter 3 fr-FR", "Chapitre 3"),
            ("chapter 0 fr-FR", "Chapitre"),
            // A project with no language is named in the interface's.
            ("scene 2 ", "Scene 2"),
        ] {
            assert_eq!(super::spoken(&format!("{MARK}{mark}{MARK}")), name);
            assert_eq!(
                super::spoken(&format!("« {MARK}{mark}{MARK} »")),
                format!("« {name} »")
            );
        }
        // One that only the copy has is said to be there.
        assert_eq!(
            super::spoken(&format!("{MARK}scene 3 fr-FR{MARK} ({MARK}copy{MARK})")),
            "Scène 3 (in the copy)"
        );
        // A name a later version may write is left as it is, not lost.
        let unknown = format!("{MARK}verse 2 fr-FR{MARK}");
        assert_eq!(super::spoken(&unknown), unknown);
    });
}
