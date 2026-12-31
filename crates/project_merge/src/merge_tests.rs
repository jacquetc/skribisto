// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What a merge does to two files of one project, on bundles built by hand.
//!
//! Each test asks the question the merge exists to answer: which history
//! would make it lose something written, or bring back something removed.

use super::*;
use crate::carried::{CarriedBase, CarriedMerger, CarriedOutcome, CarriedVersions, Mergers};
use crate::plan::{Choice, ConflictKind, Notice, RowClass};
use common::entities::{
    BinderItemRole, BinderItemSubRole, CommentAnchorKind, CommentOrphanReason, ContentRole,
    StatusCategory,
};
use skrib_format::lineage::{self, Relation, state_fingerprint};
use skrib_format::{
    BinderFile, BinderItemFile, BinderStatusFile, BinderTagFile, BundledBinder, BundledItem,
    CarriedFile, CommentFile, ProjectManifest, ProseRef, ShapeTag, TrashInfoFile, WorkBundle,
    WorkFile,
};
use std::collections::BTreeMap;
use std::sync::Arc;
use uuid::Uuid;

pub(crate) const T0: &str = "2026-08-03T09:00:00+00:00";
const T1: &str = "2026-08-04T09:00:00+00:00";
const T2: &str = "2026-08-05T09:00:00+00:00";
const T3: &str = "2026-08-06T09:00:00+00:00";

fn at(t: &str) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339(t)
        .unwrap()
        .with_timezone(&chrono::Utc)
}

pub(crate) fn uid(n: u128) -> Uuid {
    Uuid::from_u128(0x5eed_0000_0000_0000_0000_0000_0000_0000 + n)
}

pub(crate) fn item(n: u64, title: &str, indent: i64, text: Option<&str>) -> BundledItem {
    let mut prose = BTreeMap::new();
    let mut prose_refs = Vec::new();
    if let Some(text) = text {
        prose.insert(n * 10, text.to_string());
        prose_refs.push(ProseRef {
            file_id: n * 10,
            uid: uid(1000 + n as u128),
            created_at: T0.into(),
            updated_at: T0.into(),
            activated: true,
            role: ContentRole::SceneText,
            path: skrib_format::prose_relpath(
                &skrib_format::binder_dir_name(0, "Manuscript"),
                &skrib_format::prose_file_name(uid(n as u128), title, &ContentRole::SceneText)
                    .unwrap(),
            ),
        });
    }
    BundledItem {
        item: BinderItemFile {
            file_id: n,
            uid: uid(n as u128),
            created_at: T0.into(),
            updated_at: T0.into(),
            title: title.into(),
            sub_title: String::new(),
            role: if text.is_some() {
                BinderItemRole::Item
            } else {
                BinderItemRole::Folder
            },
            sub_role: if text.is_some() {
                BinderItemSubRole::Scene
            } else {
                BinderItemSubRole::None
            },
            label: String::new(),
            activated: true,
            is_favorite: false,
            is_exportable: true,
            exclude_from_numbering: false,
            indent,
            word_count_goal: 0,
            char_count_goal: 0,
            dict_language: Vec::new(),
            aliases: Vec::new(),
            status_id: None,
            cover_id: None,
            resource_ids: Vec::new(),
            inline_contents: Vec::new(),
            prose_refs,
            reference_ids: Vec::new(),
            point_of_view_ids: Vec::new(),
            book_ids: Vec::new(),
            tag_ids: Vec::new(),
        },
        prose,
        comments: BTreeMap::new(),
        footnotes: BTreeMap::new(),
    }
}

pub(crate) fn tag(n: u64, name: &str) -> BinderTagFile {
    BinderTagFile {
        file_id: n,
        uid: uid(500 + n as u128),
        created_at: T0.into(),
        updated_at: T0.into(),
        name: name.into(),
        color: "#aa0000".into(),
        details: String::new(),
        discoverable: false,
        write_in_italics: false,
        creates_in: None,
        note_template: None,
    }
}

/// A project: a folder with three scenes under it, a scene after it, one
/// tag, one status, one carried file.
pub(crate) fn project() -> WorkBundle {
    let items = vec![
        item(1, "Part one", 0, None),
        item(
            2,
            "Arrival",
            1,
            Some("The train was late.\n\nNobody waited on the platform.\n"),
        ),
        item(
            3,
            "The house",
            1,
            Some("The key was under the third stone.\n"),
        ),
        item(4, "Night", 1, Some("She did not sleep.\n")),
        item(5, "Epilogue", 0, Some("Years later.\n")),
    ];
    let mut bundle = WorkBundle {
        manifest: ProjectManifest {
            format_version: skrib_format::FORMAT_VERSION,
            format_min_read_version: None,
            legacy_resource_dirs: Default::default(),
            shape: ShapeTag::Zip,
            work: WorkFile {
                file_id: 1,
                created_at: T0.into(),
                updated_at: T0.into(),
                title: "The novel".into(),
                author_name: "A. Writer".into(),
                dict_language: vec!["en-GB".into()],
                tag_ids: vec![1],
                dict_word_ids: Vec::new(),
                unique_id: "the-novel".into(),
                chapter_flat: false,
                text_replacement_rule_ids: Vec::new(),
                custom_replacement_rules_enabled: false,
                goal_unit: Default::default(),
                smart_punctuation: None,
                number_chapters: true,
                part_resets_chapter: false,
                export_style: String::new(),
            },
            binder_order: vec![1],
            kind: Default::default(),
            backup_of: None,
            backup_created_at: None,
        },
        tags: vec![tag(1, "Draft")],
        dict_words: Vec::new(),
        text_replacement_rules: Vec::new(),
        note_templates: Vec::new(),
        statuses: vec![BinderStatusFile {
            file_id: 1,
            uid: uid(700),
            created_at: T0.into(),
            updated_at: T0.into(),
            name: "To do".into(),
            category: StatusCategory::Planned,
            details: String::new(),
        }],
        assets: Vec::new(),
        note_template_bodies: BTreeMap::new(),
        asset_blobs: BTreeMap::new(),
        resources: Vec::new(),
        resource_blobs: BTreeMap::new(),
        trash_infos: Vec::new(),
        paces: Vec::new(),
        progress_snapshots: Vec::new(),
        orphan_comments: Vec::new(),
        orphan_footnotes: Vec::new(),
        history: Default::default(),
        lineage: Default::default(),
        binders: vec![BundledBinder {
            binder: BinderFile {
                file_id: 1,
                uid: uid(900),
                created_at: T0.into(),
                updated_at: T0.into(),
                name: "Manuscript".into(),
                activated: true,
                item_order: vec![1, 2, 3, 4, 5],
            },
            items,
        }],
        carried: BTreeMap::new(),
    };
    bundle.carried.insert(
        "pro/plan.ron".into(),
        CarriedFile::new(b"(steps: [])".to_vec()),
    );
    bundle
}

/// The project saved at `when`: its history and its record say so.
pub(crate) fn saved(mut bundle: WorkBundle, when: &str) -> WorkBundle {
    for b in &mut bundle.binders {
        b.binder.item_order = b.items.iter().map(|i| i.item.file_id).collect();
    }
    skrib_format::history::record(&mut bundle, at(when));
    let state = state_fingerprint(&bundle);
    bundle.lineage.stamp(&state, when);
    bundle
}

/// A project and a copy written of it: the copy holds the snapshot of the
/// state both start from.
pub(crate) fn pair() -> (WorkBundle, WorkBundle) {
    let mut mine = saved(project(), T0);
    let mut other = mine.clone();
    mine.lineage.mark_copied_out("the laptop", T0);
    let as_written = other.clone();
    other.lineage.share(&as_written, "the laptop", T0);
    (mine, other)
}

pub(crate) fn it(bundle: &mut WorkBundle, n: u128) -> &mut BundledItem {
    bundle
        .binders
        .iter_mut()
        .flat_map(|b| b.items.iter_mut())
        .find(|i| i.item.uid == uid(n))
        .expect("the item")
}

pub(crate) fn text_of(bundle: &WorkBundle, n: u128) -> Option<String> {
    bundle
        .binders
        .iter()
        .flat_map(|b| &b.items)
        .find(|i| i.item.uid == uid(n))
        .and_then(|i| i.prose.values().next().cloned())
}

pub(crate) fn set_text(bundle: &mut WorkBundle, n: u128, text: &str) {
    let item = it(bundle, n);
    let key = *item.prose.keys().next().expect("a text");
    item.prose.insert(key, text.to_string());
}

fn titles(bundle: &WorkBundle) -> Vec<(String, i64)> {
    bundle
        .binders
        .iter()
        .flat_map(|b| &b.items)
        .map(|i| (i.item.title.clone(), i.item.indent))
        .collect()
}

pub(crate) fn run(mine: &WorkBundle, other: &WorkBundle, answers: &[(&str, Choice)]) -> Merged {
    let choices: BTreeMap<String, Choice> =
        answers.iter().map(|(k, c)| (k.to_string(), *c)).collect();
    merge(&Inputs {
        mine,
        other,
        choices: &choices,
        mergers: &Mergers::none(),
    })
}

fn text_key(n: u128) -> String {
    format!("text/{}/SceneText", uid(n).hyphenated())
}

fn item_key(n: u128) -> String {
    format!("item/{}", uid(n).hyphenated())
}

// ── Nothing to merge ─────────────────────────────────────────────────────────

#[test]
fn a_file_merged_with_itself_is_itself() {
    let (mine, _) = pair();
    let merged = run(&mine, &mine, &[]);
    assert!(merged.plan.rows.is_empty(), "{:?}", merged.plan.rows);
    assert_eq!(state_fingerprint(&merged.bundle), state_fingerprint(&mine));
}

#[test]
fn a_change_on_one_side_only_gives_that_side() {
    let (mine, other) = pair();
    let mut changed = other.clone();
    set_text(&mut changed, 3, "The key was gone.\n");
    it(&mut changed, 2).item.title = "Arrival at dusk".into();
    it(&mut changed, 4).item.tag_ids = vec![1];
    changed.binders[0].items.swap(2, 3);
    changed.binders[0]
        .items
        .push(item(6, "Afterword", 0, Some("Thanks.\n")));
    changed.carried.insert(
        "pro/plan.ron".into(),
        CarriedFile::new(b"(steps: [1])".to_vec()),
    );
    // A text's file is named after its item, as a save names it.
    it(&mut changed, 2).item.prose_refs[0].path = skrib_format::prose_relpath(
        &skrib_format::binder_dir_name(0, "Manuscript"),
        &skrib_format::prose_file_name(uid(2), "Arrival at dusk", &ContentRole::SceneText).unwrap(),
    );
    let changed = saved(changed, T1);

    let taken = run(&mine, &changed, &[]);
    assert!(taken.plan.unanswered().is_empty());
    assert_eq!(
        taken.plan.count(RowClass::Conflict),
        0,
        "{:?}",
        taken.plan.rows
    );
    assert_eq!(taken.plan.count(RowClass::Mine), 0, "{:?}", taken.plan.rows);
    assert_eq!(
        state_fingerprint(&taken.bundle),
        state_fingerprint(&changed)
    );

    let kept = run(&changed, &mine, &[]);
    assert_eq!(kept.plan.count(RowClass::Other), 0, "{:?}", kept.plan.rows);
    assert_eq!(state_fingerprint(&kept.bundle), state_fingerprint(&changed));
}

// ── Texts ────────────────────────────────────────────────────────────────────

#[test]
fn changes_to_different_texts_and_paragraphs_go_together() {
    let (mut mine, mut other) = pair();
    set_text(
        &mut mine,
        2,
        "The train was early.\n\nNobody waited on the platform.\n",
    );
    set_text(
        &mut other,
        2,
        "The train was late.\n\nA dog waited on the platform.\n",
    );
    set_text(&mut other, 4, "She slept at last.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert!(merged.plan.unanswered().is_empty());
    assert_eq!(
        text_of(&merged.bundle, 2).unwrap(),
        "The train was early.\n\nA dog waited on the platform.\n"
    );
    assert_eq!(text_of(&merged.bundle, 4).unwrap(), "She slept at last.\n");
    let class = |key: &str| {
        merged
            .plan
            .rows
            .iter()
            .find(|r| r.key == key)
            .map(|r| r.class)
    };
    assert_eq!(class(&text_key(2)), Some(RowClass::Merged));
    assert_eq!(class(&text_key(4)), Some(RowClass::Other));
    assert_eq!(
        merged.texts[&text_key(2)].base.as_deref(),
        text_of(&pair().0, 2).as_deref()
    );
}

#[test]
fn one_paragraph_changed_on_both_sides_is_asked_and_never_decided() {
    let (mut mine, mut other) = pair();
    set_text(&mut mine, 3, "The key was under the second stone.\n");
    set_text(&mut other, 3, "The key was in the letterbox.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));

    let asked = run(&mine, &other, &[]);
    let open = asked.plan.unanswered();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].kind, ConflictKind::Text);
    assert_eq!(open[0].default, None);
    assert_eq!(open[0].key, text_key(3));

    let kept = run(&mine, &other, &[(&text_key(3), Choice::Mine)]);
    assert!(kept.plan.unanswered().is_empty());
    assert_eq!(text_of(&kept.bundle, 3), text_of(&mine, 3));
    assert_eq!(kept.left_out.len(), 1);
    assert_eq!(Some(kept.left_out[0].text.clone()), text_of(&other, 3));

    let taken = run(&mine, &other, &[(&text_key(3), Choice::Other)]);
    assert_eq!(text_of(&taken.bundle, 3), text_of(&other, 3));
    assert_eq!(Some(taken.left_out[0].text.clone()), text_of(&mine, 3));

    let both = run(&mine, &other, &[(&text_key(3), Choice::Both)]);
    let text = text_of(&both.bundle, 3).unwrap();
    assert!(text.contains("second stone") && text.contains("letterbox"));
    assert!(both.left_out.is_empty());
    assert!(both.plan.notices.contains(&Notice::KeptBoth {
        item: "The house".into()
    }));

    // The same plan, whatever the answers.
    for other_plan in [&kept, &taken, &both] {
        assert_eq!(other_plan.plan.fingerprint, asked.plan.fingerprint);
    }
}

#[test]
fn a_text_one_side_emptied_and_the_other_rewrote_is_asked() {
    let (mut mine, mut other) = pair();
    set_text(&mut mine, 4, "");
    set_text(&mut other, 4, "She did not sleep at all.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert_eq!(merged.plan.unanswered().len(), 1);
}

// ── Fields ───────────────────────────────────────────────────────────────────

#[test]
fn a_title_given_two_names_keeps_mine_and_says_so() {
    let (mut mine, mut other) = pair();
    it(&mut mine, 2).item.title = "Arriving".into();
    it(&mut other, 2).item.title = "The station".into();
    it(&mut other, 2).item.label = "night".into();
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    let (row, conflict) = merged.plan.conflicts().next().unwrap();
    assert_eq!(row.key, item_key(2));
    assert_eq!(conflict.kind, ConflictKind::Scalar);
    assert_eq!(
        (conflict.mine.as_str(), conflict.other.as_str()),
        ("Arriving", "The station")
    );
    assert_eq!(conflict.base, "Arrival");
    assert_eq!(conflict.chosen, Some(Choice::Mine));
    let mut out = merged.bundle;
    assert_eq!(it(&mut out, 2).item.title, "Arriving");
    assert_eq!(
        it(&mut out, 2).item.label,
        "night",
        "the change beside it is taken"
    );

    let key = conflict.key.clone();
    let mut out = run(&mine, &other, &[(&key, Choice::Other)]).bundle;
    assert_eq!(it(&mut out, 2).item.title, "The station");
}

#[test]
fn tags_are_a_set_and_a_tag_made_twice_under_one_name_is_one_tag() {
    let (mut mine, mut other) = pair();
    // Each makes a tag called "Rework", and wears it on another scene.
    let mut here = tag(2, "Rework");
    here.uid = uid(5001);
    mine.tags.push(here);
    it(&mut mine, 2).item.tag_ids = vec![1, 2];
    let mut there = tag(7, "Rework");
    there.uid = uid(5002);
    other.tags.push(there);
    it(&mut other, 3).item.tag_ids = vec![7];
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert_eq!(
        merged
            .bundle
            .tags
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["Draft", "Rework"]
    );
    let rework = merged.bundle.tags[1].file_id;
    assert_eq!(merged.bundle.tags[1].uid, uid(5001), "the project's tag");
    let mut out = merged.bundle.clone();
    assert!(it(&mut out, 2).item.tag_ids.contains(&rework));
    assert_eq!(it(&mut out, 3).item.tag_ids, vec![rework]);
    assert_eq!(
        merged.plan.count(RowClass::Conflict),
        0,
        "{:?}",
        merged.plan.rows
    );
}

/// The same for a tag whose name was typed with its accents apart on one side.
#[test]
fn a_tag_made_twice_under_one_name_typed_two_ways_is_one_tag() {
    let (mut mine, mut other) = pair();
    let mut here = tag(2, "R\u{e9}vision");
    here.uid = uid(5001);
    mine.tags.push(here);
    let mut there = tag(7, "Re\u{301}vision");
    there.uid = uid(5002);
    other.tags.push(there);
    it(&mut other, 3).item.tag_ids = vec![7];
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert_eq!(merged.bundle.tags.len(), 2, "{:?}", merged.bundle.tags);
    assert_eq!(merged.bundle.tags[1].uid, uid(5001), "the project's tag");
    let mut out = merged.bundle.clone();
    assert_eq!(
        it(&mut out, 3).item.tag_ids,
        vec![merged.bundle.tags[1].file_id]
    );
}

/// A dictionary word and a replacement rule each side added are one row when the
/// window holds them as one: a word whose letters were typed another way (its case
/// kept, since the dictionary matches case), a trigger whatever its case.
#[test]
fn a_word_and_a_rule_added_on_both_sides_alike_are_one_row() {
    let (mut mine, mut other) = pair();
    let word = |n: u64, word: &str| skrib_format::DictWordFile {
        file_id: n,
        created_at: T0.into(),
        updated_at: T0.into(),
        word: word.into(),
    };
    let rule = |n: u64, trigger: &str| skrib_format::TextReplacementRuleFile {
        file_id: n,
        created_at: T0.into(),
        updated_at: T0.into(),
        trigger: trigger.into(),
        replacement: "the".into(),
        enabled: true,
    };
    mine.dict_words = vec![word(1, "Cl\u{e9}ment"), word(2, "Paris")];
    other.dict_words = vec![word(5, "Cle\u{301}ment"), word(6, "paris")];
    mine.text_replacement_rules = vec![rule(1, "teh")];
    other.text_replacement_rules = vec![rule(4, "Teh")];
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    let mut words: Vec<&str> = merged
        .bundle
        .dict_words
        .iter()
        .map(|w| w.word.as_str())
        .collect();
    words.sort();
    assert_eq!(
        words,
        ["Cl\u{e9}ment", "Paris", "paris"],
        "one word typed two ways; two words of two cases"
    );
    assert_eq!(merged.bundle.text_replacement_rules.len(), 1);
}

/// Turkish tells `I` from `i`: a rule for `ii` and one for `II` are two rules to the
/// replacement engine of a Turkish project, and both are kept. In a project of other
/// languages they are one, as the engine has them.
#[test]
fn rules_whose_triggers_a_language_of_the_project_tells_apart_are_both_kept() {
    let rule = |n: u64, trigger: &str, replacement: &str| skrib_format::TextReplacementRuleFile {
        file_id: n,
        created_at: T0.into(),
        updated_at: T0.into(),
        trigger: trigger.into(),
        replacement: replacement.into(),
        enabled: true,
    };
    for (languages, kept) in [
        (vec!["tr-TR".to_string()], 2),
        (vec!["en-US".to_string(), "tr-TR".to_string()], 2),
        (vec!["en-US".to_string()], 1),
    ] {
        let (mut mine, mut other) = pair();
        for b in [&mut mine, &mut other] {
            b.manifest.work.dict_language = languages.clone();
        }
        mine.text_replacement_rules = vec![rule(1, "ii", "iyi")];
        other.text_replacement_rules = vec![rule(4, "II", "\u{130}Y\u{130}")];
        let (mine, other) = (saved(mine, T1), saved(other, T2));
        let merged = run(&mine, &other, &[]);
        assert_eq!(
            merged.bundle.text_replacement_rules.len(),
            kept,
            "{languages:?}"
        );
    }
}

/// The languages read as the texts are: a Work naming no language with one Turkish
/// item has texts folded both ways, so `ii` and `II` stay two rules; so has an entry
/// still holding several tags, one of them Turkish.
#[test]
fn triggers_are_told_apart_by_every_language_a_text_is_read_in() {
    let rule = |n: u64, trigger: &str| skrib_format::TextReplacementRuleFile {
        file_id: n,
        created_at: T0.into(),
        updated_at: T0.into(),
        trigger: trigger.into(),
        replacement: "x".into(),
        enabled: true,
    };
    let run_with = |work: Vec<String>, item: Vec<String>, triggers: [&str; 2]| {
        let (mut mine, mut other) = pair();
        for b in [&mut mine, &mut other] {
            b.manifest.work.dict_language = work.clone();
            b.binders[0].items[1].item.dict_language = item.clone();
        }
        mine.text_replacement_rules = vec![rule(1, triggers[0])];
        other.text_replacement_rules = vec![rule(4, triggers[1])];
        let (mine, other) = (saved(mine, T1), saved(other, T2));
        run(&mine, &other, &[]).bundle.text_replacement_rules.len()
    };
    // `II` and `ıı` are one trigger in Turkish, two in the texts of no language.
    assert_eq!(
        run_with(vec![], vec!["tr-TR".into()], ["II", "\u{131}\u{131}"]),
        2
    );
    // `ii` and `II` are one trigger in English, two in Turkish.
    assert_eq!(run_with(vec!["tr en-US".into()], vec![], ["ii", "II"]), 2);
    assert_eq!(run_with(vec!["en-US".into()], vec![], ["ii", "II"]), 1);
    assert_eq!(
        run_with(vec!["tr-TR".into()], vec![], ["II", "\u{131}\u{131}"]),
        1
    );
}

/// A tag made on each side under names that differ only by `I` and `i` is two tags:
/// one row made of two could never be parted, whatever language the names are in.
#[test]
fn tags_whose_names_differ_by_a_dotted_or_dotless_i_are_both_kept() {
    let (mut mine, mut other) = pair();
    let mut here = tag(2, "Ilk");
    here.uid = uid(5001);
    mine.tags.push(here);
    let mut there = tag(7, "ilk");
    there.uid = uid(5002);
    other.tags.push(there);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert_eq!(merged.bundle.tags.len(), 3, "{:?}", merged.bundle.tags);
}

#[test]
fn a_tag_removed_on_one_side_is_not_brought_back_by_the_other() {
    let (mut mine, other) = pair();
    it(&mut mine, 2).item.tag_ids = vec![1];
    // Both start with the tag on "Arrival".
    let mine = saved(mine, T0);
    let mut other = other;
    other = {
        let mut o = mine.clone();
        o.lineage = other.lineage.clone();
        let as_written = o.clone();
        let state = state_fingerprint(&o);
        o.lineage.stamp(&state, T0);
        o.lineage.share(&as_written, "the laptop", T0);
        o
    };
    let mut mine = mine;
    mine.tags.clear();
    it(&mut mine, 2).item.tag_ids.clear();
    mine.manifest.work.tag_ids.clear();
    set_text(&mut other, 4, "She slept.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert!(merged.bundle.tags.is_empty());
    let mut out = merged.bundle;
    assert!(it(&mut out, 2).item.tag_ids.is_empty());
    assert!(out.manifest.work.tag_ids.is_empty());
}

// ── Removed, trashed ─────────────────────────────────────────────────────────

fn remove(bundle: &mut WorkBundle, n: u128) {
    for b in &mut bundle.binders {
        b.items.retain(|i| i.item.uid != uid(n));
    }
}

#[test]
fn an_item_removed_on_one_side_stays_removed() {
    let (mut mine, mut other) = pair();
    remove(&mut mine, 4);
    set_text(
        &mut other,
        2,
        "The train never came.\n\nNobody waited on the platform.\n",
    );
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert!(merged.plan.unanswered().is_empty());
        assert_eq!(text_of(&merged.bundle, 4), None, "not brought back");
        assert_eq!(merged.plan.count(RowClass::Conflict), 0);
    }
}

#[test]
fn an_item_removed_on_one_side_and_rewritten_on_the_other_stays_until_the_writer_says() {
    let (mut mine, mut other) = pair();
    remove(&mut mine, 4);
    set_text(&mut other, 4, "She slept, and dreamt of the sea.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b, removes) in [
        (&mine, &other, Choice::Mine),
        (&other, &mine, Choice::Other),
    ] {
        let merged = run(a, b, &[]);
        let (_, conflict) = merged.plan.conflicts().next().unwrap();
        assert_eq!(conflict.kind, ConflictKind::RemovedVsChanged);
        assert_eq!(
            text_of(&merged.bundle, 4),
            text_of(&other, 4),
            "kept by default"
        );
        let key = conflict.key.clone();
        let gone = run(a, b, &[(&key, removes)]);
        assert_eq!(text_of(&gone.bundle, 4), None);
    }
}

#[test]
fn a_folder_removed_on_one_side_keeps_what_the_other_put_in_it() {
    let (mut mine, mut other) = pair();
    for n in [1, 2, 3, 4] {
        remove(&mut mine, n);
    }
    other.binders[0]
        .items
        .insert(4, item(6, "Dawn", 1, Some("Light at last.\n")));
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    // The new scene is kept, and its folder with it: the folder changed, by
    // what was put under it.
    assert_eq!(
        titles(&merged.bundle),
        [
            ("Part one".to_string(), 0),
            ("Dawn".to_string(), 1),
            ("Epilogue".to_string(), 0)
        ]
    );
    assert!(
        merged
            .plan
            .conflicts()
            .any(|(row, c)| row.key == item_key(1) && c.kind == ConflictKind::RemovedVsChanged)
    );
}

fn trash(bundle: &mut WorkBundle, n: u128) {
    let id = it(bundle, n).item.file_id;
    it(bundle, n).item.activated = false;
    bundle.trash_infos.push(TrashInfoFile {
        file_id: 90 + id,
        created_at: T1.into(),
        updated_at: T1.into(),
        trashed_at: T1.into(),
        origin_binder_id: 1,
        trashed_binder: None,
        trashed_binder_item: Some(id),
    });
}

#[test]
fn an_item_put_in_the_trash_on_one_side_goes_to_the_trash() {
    let (mut mine, mut other) = pair();
    trash(&mut mine, 4);
    it(&mut other, 2).item.title = "Arrival, late".into();
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b) in [(&mine, &other), (&other, &mine)] {
        let merged = run(a, b, &[]);
        assert_eq!(
            merged.plan.count(RowClass::Conflict),
            0,
            "{:?}",
            merged.plan.rows
        );
        let mut out = merged.bundle;
        assert!(!it(&mut out, 4).item.activated);
        assert_eq!(out.trash_infos.len(), 1);
        let night = it(&mut out, 4).item.file_id;
        assert_eq!(out.trash_infos[0].trashed_binder_item, Some(night));
    }
}

#[test]
fn an_item_put_in_the_trash_on_one_side_and_rewritten_on_the_other_stays_out() {
    let (mut mine, mut other) = pair();
    trash(&mut mine, 4);
    set_text(&mut other, 4, "She did not sleep, and wrote instead.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    for (a, b, trashes) in [
        (&mine, &other, Choice::Mine),
        (&other, &mine, Choice::Other),
    ] {
        let merged = run(a, b, &[]);
        let (_, conflict) = merged
            .plan
            .conflicts()
            .find(|(_, c)| c.kind == ConflictKind::TrashedVsEdited)
            .unwrap();
        let key = conflict.key.clone();
        let mut out = merged.bundle;
        assert!(
            it(&mut out, 4).item.activated,
            "out of the trash by default"
        );
        assert!(
            out.trash_infos.is_empty(),
            "and no entry left pointing at it"
        );
        assert_eq!(text_of(&out, 4), text_of(&other, 4));

        let mut out = run(a, b, &[(&key, trashes)]).bundle;
        assert!(!it(&mut out, 4).item.activated);
        assert_eq!(out.trash_infos.len(), 1);
        assert_eq!(
            text_of(&out, 4),
            text_of(&other, 4),
            "with the rewritten text"
        );
    }
}

#[test]
fn an_item_taken_out_of_the_trash_on_one_side_comes_out() {
    let (mut mine, _) = pair();
    trash(&mut mine, 4);
    let mine = saved(mine, T0);
    let mut other = mine.clone();
    let as_written = other.clone();
    other.lineage.share(&as_written, "the laptop", T0);
    it(&mut other, 4).item.activated = true;
    other.trash_infos.clear();
    let mut mine = mine;
    set_text(
        &mut mine,
        2,
        "The train was late again.\n\nNobody waited on the platform.\n",
    );
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let mut out = run(&mine, &other, &[]).bundle;
    assert!(it(&mut out, 4).item.activated);
    assert!(out.trash_infos.is_empty());
}

// ── Places ───────────────────────────────────────────────────────────────────

#[test]
fn an_item_moved_to_two_places_keeps_mine_and_the_writer_can_take_the_other() {
    let (mut mine, mut other) = pair();
    // Mine: "Night" to the top level, after the epilogue.
    let night = mine.binders[0].items.remove(3);
    mine.binders[0].items.push(BundledItem {
        item: BinderItemFile {
            indent: 0,
            ..night.item
        },
        ..night
    });
    // The other: "Night" under the epilogue.
    let night = other.binders[0].items.remove(3);
    other.binders[0].items.push(night);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    let moved: Vec<_> = merged
        .plan
        .conflicts()
        .filter(|(_, c)| c.kind == ConflictKind::Moved)
        .collect();
    // Two places under two parents: a conflict. (Two positions under one
    // parent are not: the order module gives mine's.)
    assert_eq!(moved.len(), 1, "{:?}", merged.plan.rows);
    assert_eq!(moved[0].1.chosen, Some(Choice::Mine));
    assert_eq!(
        titles(&merged.bundle).last().unwrap(),
        &("Night".to_string(), 0)
    );
    let key = moved[0].1.key.clone();
    let taken = run(&mine, &other, &[(&key, Choice::Other)]);
    assert_eq!(
        &titles(&taken.bundle)[3..],
        [("Epilogue".to_string(), 0), ("Night".to_string(), 1)]
    );
    // Once, wherever it is.
    for bundle in [&merged.bundle, &taken.bundle] {
        assert_eq!(
            titles(bundle).iter().filter(|(t, _)| t == "Night").count(),
            1
        );
    }
}

#[test]
fn items_added_on_both_sides_are_all_there_once() {
    let (mut mine, mut other) = pair();
    mine.binders[0]
        .items
        .insert(2, item(6, "The road", 1, Some("Dust.\n")));
    other.binders[0]
        .items
        .insert(2, item(6, "The inn", 1, Some("Smoke.\n")));
    // Two files number their new rows alike; they are two rows.
    it(&mut other, 6).item.uid = uid(60);
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert_eq!(
        titles(&merged.bundle)
            .iter()
            .map(|(t, _)| t.as_str())
            .collect::<Vec<_>>(),
        [
            "Part one",
            "Arrival",
            "The road",
            "The inn",
            "The house",
            "Night",
            "Epilogue"
        ]
    );
    let paths: Vec<String> = merged
        .bundle
        .binders
        .iter()
        .flat_map(|b| &b.items)
        .flat_map(|i| i.item.prose_refs.iter().map(|r| r.path.clone()))
        .collect();
    let unique: std::collections::BTreeSet<&String> = paths.iter().collect();
    assert_eq!(unique.len(), paths.len(), "each text has its own file");
}

// ── Comments ─────────────────────────────────────────────────────────────────

fn comment(n: u128, body: &str, text: &str, quote: &str) -> CommentFile {
    let start = text.find(quote).expect("the words");
    let anchor = skribisto_model::comment_anchor::capture(
        text,
        text[..start].chars().count(),
        text[..start].chars().count() + quote.chars().count(),
        0,
    );
    CommentFile {
        file_id: 0,
        uid: uid(3000 + n),
        created_at: T1.into(),
        updated_at: T1.into(),
        kind: CommentAnchorKind::Range,
        author_name: "A. Writer".into(),
        author_initials: "AW".into(),
        body: body.into(),
        resolved: false,
        orphaned: false,
        orphan_reason: CommentOrphanReason::NotOrphaned,
        range_start: anchor.start as u64,
        range_length: anchor.length as u64,
        quote_prefix: anchor.prefix,
        quote_exact: anchor.exact,
        quote_exact_truncated: anchor.exact_truncated,
        quote_suffix: anchor.suffix,
        block_ordinal_hint: 0,
        replies: Vec::new(),
    }
}

#[test]
fn a_comment_follows_its_words_into_the_merged_text_or_is_kept_detached() {
    let (mut mine, mut other) = pair();
    // The other comments on "platform" and on "late"; mine puts a paragraph
    // in front and rewrites the sentence that said "late".
    let plain = "The train was late.\nNobody waited on the platform.";
    let key = *it(&mut other, 2).prose.keys().next().unwrap();
    it(&mut other, 2).comments.insert(
        key,
        vec![
            comment(1, "Which platform?", plain, "platform"),
            comment(2, "How late?", plain, "late"),
        ],
    );
    set_text(
        &mut mine,
        2,
        "It was raining.\n\nThe train did not come.\n\nNobody waited on the platform.\n",
    );
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    assert!(
        merged.plan.unanswered().is_empty(),
        "{:?}",
        merged.plan.rows
    );
    let mut out = merged.bundle.clone();
    let comments: Vec<CommentFile> = it(&mut out, 2).comments.values().next().unwrap().clone();
    assert_eq!(comments.len(), 2, "neither is dropped");
    let on_platform = comments
        .iter()
        .find(|c| c.body == "Which platform?")
        .unwrap();
    assert!(!on_platform.orphaned);
    let text = "It was raining.\nThe train did not come.\nNobody waited on the platform.";
    let start = text.find("platform").unwrap();
    assert_eq!(
        on_platform.range_start as usize,
        text[..start].chars().count()
    );
    let on_late = comments.iter().find(|c| c.body == "How late?").unwrap();
    assert!(on_late.orphaned);
    assert_eq!(on_late.orphan_reason, CommentOrphanReason::TextNotFound);
    assert_eq!((merged.comments_moved, merged.comments_orphaned), (1, 1));
    assert!(merged.plan.notices.contains(&Notice::CommentDetached {
        item: "Arrival".into()
    }));
}

// ── Carried files ────────────────────────────────────────────────────────────

fn carry(bundle: &mut WorkBundle, bytes: &[u8]) {
    bundle
        .carried
        .insert("pro/plan.ron".into(), CarriedFile::new(bytes.to_vec()));
}

#[test]
fn a_carried_file_both_changed_keeps_mine_and_names_the_file() {
    let (mut mine, mut other) = pair();
    carry(&mut mine, b"(steps: [1])");
    carry(&mut other, b"(steps: [2])");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let merged = run(&mine, &other, &[]);
    let (row, conflict) = merged.plan.conflicts().next().unwrap();
    assert_eq!(row.title, "pro/plan.ron");
    assert_eq!(conflict.kind, ConflictKind::Bytes);
    assert_eq!(conflict.key, "file/pro/plan.ron");
    assert_eq!(merged.bundle.carried["pro/plan.ron"].bytes, b"(steps: [1])");
    let taken = run(&mine, &other, &[("file/pro/plan.ron", Choice::Other)]);
    assert_eq!(taken.bundle.carried["pro/plan.ron"].bytes, b"(steps: [2])");
}

/// A merger its owner would register: the two lists of steps as one.
struct Steps;

impl CarriedMerger for Steps {
    fn merge(&self, v: &CarriedVersions<'_>) -> CarriedOutcome {
        assert_eq!(v.path, "pro/plan.ron");
        // Both changed it, so neither still has the common version.
        assert!(matches!(v.base, CarriedBase::Digest(_)));
        let text = |b: Option<&[u8]>| String::from_utf8(b.unwrap().to_vec()).unwrap();
        let (mine, other) = (text(v.mine), text(v.other));
        if mine.contains("never") || other.contains("never") {
            return CarriedOutcome::Conflict;
        }
        CarriedOutcome::Merged(Some(format!("{mine}+{other}").into_bytes()))
    }
}

#[test]
fn the_owner_of_a_carried_file_merges_it() {
    let (mut mine, mut other) = pair();
    carry(&mut mine, b"(steps: [1])");
    carry(&mut other, b"(steps: [2])");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let mut mergers = Mergers::none();
    mergers.register("pro/", Arc::new(Steps));
    let choices = BTreeMap::new();
    let merged = merge(&Inputs {
        mine: &mine,
        other: &other,
        choices: &choices,
        mergers: &mergers,
    });
    assert_eq!(merged.plan.count(RowClass::Conflict), 0);
    assert_eq!(merged.plan.count(RowClass::Merged), 1);
    let file = &merged.bundle.carried["pro/plan.ron"];
    assert_eq!(file.bytes, b"(steps: [1])+(steps: [2])");
    assert_eq!(file.digest, CarriedFile::new(file.bytes.clone()).digest);

    // A merger that cannot bring two versions together says so, and the
    // writer is asked as if there were none.
    let mut never = mine.clone();
    carry(&mut never, b"never");
    let never = saved(never, T3);
    let asked = merge(&Inputs {
        mine: &never,
        other: &other,
        choices: &choices,
        mergers: &mergers,
    });
    assert_eq!(
        asked.plan.conflicts().next().unwrap().1.kind,
        ConflictKind::Bytes
    );
    assert_eq!(asked.bundle.carried["pro/plan.ron"].bytes, b"never");

    // The longest prefix answers.
    struct Other;
    impl CarriedMerger for Other {
        fn merge(&self, _: &CarriedVersions<'_>) -> CarriedOutcome {
            CarriedOutcome::Merged(None)
        }
    }
    mergers.register("pro/plan.ron", Arc::new(Other));
    let gone = merge(&Inputs {
        mine: &mine,
        other: &other,
        choices: &choices,
        mergers: &mergers,
    });
    assert!(gone.bundle.carried.is_empty());
}

#[test]
fn a_carried_file_one_side_changed_is_taken_without_asking_anyone() {
    let (mine, mut other) = pair();
    carry(&mut other, b"(steps: [2])");
    other
        .carried
        .insert("pro/new.ron".into(), CarriedFile::new(b"()".to_vec()));
    let other = saved(other, T1);
    struct Unasked;
    impl CarriedMerger for Unasked {
        fn merge(&self, _: &CarriedVersions<'_>) -> CarriedOutcome {
            panic!("one side changed: there is nothing to merge")
        }
    }
    let mut mergers = Mergers::none();
    mergers.register("pro/", Arc::new(Unasked));
    let choices = BTreeMap::new();
    let merged = merge(&Inputs {
        mine: &mine,
        other: &other,
        choices: &choices,
        mergers: &mergers,
    });
    assert_eq!(merged.bundle.carried["pro/plan.ron"].bytes, b"(steps: [2])");
    assert!(merged.bundle.carried.contains_key("pro/new.ron"));
}

// ── No common state ──────────────────────────────────────────────────────────

#[test]
fn with_nothing_in_common_everything_is_kept_and_every_difference_asked() {
    let mut mine = project();
    let mut other = project();
    set_text(&mut mine, 3, "Mine.\n");
    set_text(&mut other, 3, "Other.\n");
    remove(&mut other, 4);
    other.binders[0]
        .items
        .push(item(6, "Afterword", 0, Some("Thanks.\n")));
    it(&mut other, 2).item.title = "The station".into();
    let merged = run(&mine, &other, &[]);
    assert!(merged.plan.notices.contains(&Notice::NoCommonState));
    assert_eq!(merged.plan.base, BaseKind::None);
    assert_eq!(merged.plan.unanswered().len(), 1, "the text");
    // Nothing is taken for removed, and nothing added is lost.
    let all: Vec<String> = titles(&merged.bundle).into_iter().map(|(t, _)| t).collect();
    for title in ["Night", "Afterword", "Arrival"] {
        assert!(all.iter().any(|t| t == title), "{title}: {all:?}");
    }
    assert!(
        merged
            .plan
            .conflicts()
            .any(|(_, c)| c.kind == ConflictKind::Scalar && c.other == "The station")
    );
}

// ── The merged file ──────────────────────────────────────────────────────────

fn sealed(
    mine: &WorkBundle,
    other: &WorkBundle,
    answers: &[(&str, Choice)],
    when: &str,
) -> WorkBundle {
    let mut merged = run(mine, other, answers);
    assert!(merged.plan.unanswered().is_empty());
    seal(&mut merged, mine, other, at(when));
    merged.bundle
}

fn relation(a: &WorkBundle, b: &WorkBundle) -> Relation {
    let (fa, fb) = (state_fingerprint(a), state_fingerprint(b));
    lineage::relate(&lineage::Copy::of(a, &fa), &lineage::Copy::of(b, &fb)).relation
}

#[test]
fn both_files_are_earlier_states_of_the_merged_one_and_its_history_holds_both() {
    let (mut mine, mut other) = pair();
    set_text(&mut mine, 3, "The key was under the second stone.\n");
    set_text(&mut other, 3, "The key was in the letterbox.\n");
    set_text(&mut other, 4, "She slept.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let both = sealed(&mine, &other, &[(&text_key(3), Choice::Mine)], T3);
    assert_eq!(relation(&both, &mine), Relation::MineIsNewer);
    assert_eq!(relation(&both, &other), Relation::MineIsNewer);
    assert_eq!(relation(&mine, &both), Relation::OtherIsNewer);
    assert_eq!(relation(&other, &both), Relation::OtherIsNewer);
    // The text the writer did not keep is a version of that scene.
    let left = lineage::text_hash("The key was in the letterbox.\n");
    assert!(
        both.history
            .entries
            .iter()
            .any(|e| e.item_uid == uid(3) && e.hash == left)
    );
    assert!(both.history.blobs.contains_key(&left));
    // Every version either file had is still there.
    for source in [&mine, &other] {
        for e in &source.history.entries {
            assert!(
                both.history
                    .entries
                    .iter()
                    .any(|x| (x.item_uid, &x.hash, &x.at) == (e.item_uid, &e.hash, &e.at))
            );
        }
    }
}

#[test]
fn a_copy_that_goes_on_after_the_merge_is_merged_over_the_state_it_was_merged_at() {
    let (mut mine, mut other) = pair();
    set_text(
        &mut mine,
        2,
        "The train was early.\n\nNobody waited on the platform.\n",
    );
    set_text(&mut other, 4, "She slept.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T1));
    let both = sealed(&mine, &other, &[], T2);

    // The copy was not replaced: it goes on from what it had, and undoes
    // its own change.
    let mut later = other.clone();
    set_text(&mut later, 4, "She did not sleep.\n");
    set_text(&mut later, 5, "Many years later.\n");
    let later = saved(later, T3);
    assert_eq!(relation(&both, &later), Relation::BothChanged);
    let again = run(&both, &later, &[]);
    assert_eq!(again.plan.base, BaseKind::Snapshot);
    assert!(again.plan.unanswered().is_empty(), "{:?}", again.plan.rows);
    // What it undid stays undone, what the project changed stays changed.
    assert_eq!(text_of(&again.bundle, 4).unwrap(), "She did not sleep.\n");
    assert_eq!(text_of(&again.bundle, 5).unwrap(), "Many years later.\n");
    assert_eq!(text_of(&again.bundle, 2), text_of(&mine, 2));
}

#[test]
fn the_same_two_files_merged_on_each_computer_merge_again_without_a_word() {
    let (mut mine, mut other) = pair();
    set_text(
        &mut mine,
        2,
        "The train was early.\n\nNobody waited on the platform.\n",
    );
    set_text(&mut other, 4, "She slept.\n");
    it(&mut other, 5).item.title = "After".into();
    let (mine, other) = (saved(mine, T1), saved(other, T1));
    let here = sealed(&mine, &other, &[], T2);
    let there = sealed(&other, &mine, &[], T3);
    assert_eq!(state_fingerprint(&here), state_fingerprint(&there));
    assert_eq!(relation(&here, &there), Relation::Identical);

    // Decided differently on each: both changed, since one of the two
    // sources, whose snapshot one of them holds.
    let (mut a, mut b) = pair();
    set_text(&mut a, 3, "The key was under the second stone.\n");
    set_text(&mut b, 3, "The key was in the letterbox.\n");
    let (a, b) = (saved(a, T1), saved(b, T1));
    let here = sealed(&a, &b, &[(&text_key(3), Choice::Mine)], T2);
    let there = sealed(&b, &a, &[(&text_key(3), Choice::Mine)], T3);
    assert_eq!(relation(&here, &there), Relation::BothChanged);
    let again = run(&here, &there, &[]);
    assert_eq!(again.plan.base, BaseKind::Snapshot);
    // The one disagreement is the one the writer answered two ways.
    assert_eq!(again.plan.unanswered().len(), 1);
}

#[test]
fn a_merged_file_is_written_and_read_back_as_it_was_merged() {
    let (mut mine, mut other) = pair();
    set_text(
        &mut mine,
        2,
        "The train was early.\n\nNobody waited on the platform.\n",
    );
    other.binders[0]
        .items
        .insert(2, item(6, "The inn", 1, Some("Smoke.\n")));
    it(&mut other, 6).item.uid = uid(60);
    let key = *it(&mut other, 3).prose.keys().next().unwrap();
    it(&mut other, 3).comments.insert(
        key,
        vec![comment(
            1,
            "Which stone?",
            "The key was under the third stone.",
            "third stone",
        )],
    );
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let both = sealed(&mine, &other, &[], T3);
    let dir = tempfile::tempdir().unwrap();
    for (name, shape) in [
        ("merged.skrib", skrib_format::SkribShape::ZipFile),
        ("merged-folder", skrib_format::SkribShape::ExplodedFolder),
    ] {
        let path = dir.path().join(name).to_string_lossy().into_owned();
        skrib_format::write_bundle(&path, shape, &both).unwrap();
        let back = skrib_format::read_bundle(&path).unwrap();
        assert_eq!(state_fingerprint(&back), state_fingerprint(&both), "{name}");
        assert_eq!(
            back.history.entries.len(),
            both.history.entries.len(),
            "{name}"
        );
        assert_eq!(relation(&back, &other), Relation::MineIsNewer, "{name}");
        assert!(back.lineage.snapshot(&state_fingerprint(&other)).is_some());
    }
}

/// The place a plan names an untitled item by, counted among what the writer
/// sees in `bundle`'s binder (in use, not in the trash).
fn seen_place(bundle: &WorkBundle, n: u128) -> usize {
    bundle.binders[0]
        .items
        .iter()
        .filter(|i| i.item.activated)
        .position(|i| i.item.uid == uid(n))
        .unwrap()
        + 1
}

/// A note with no title is named alike by every row, question and notice of a
/// plan: by its binder and its place among the rows the writer sees in the
/// merged project, a row in the trash before it not counted.
#[test]
fn an_untitled_note_is_named_alike_everywhere_by_its_place_in_what_the_writer_sees() {
    let (mut mine, mut other) = pair();
    for b in [&mut mine, &mut other] {
        it(b, 3).item.title = String::new();
        it(b, 3).item.sub_role = BinderItemSubRole::Note;
    }
    trash(&mut mine, 2);
    trash(&mut other, 2);
    set_text(&mut mine, 3, "The key was under the second stone.\n");
    set_text(&mut other, 3, "The key was in the letterbox.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));

    let both = run(&mine, &other, &[(&text_key(3), Choice::Both)]);
    let named = format!("Manuscript {}", seen_place(&both.bundle, 3));
    assert_eq!(
        seen_place(&both.bundle, 3),
        2,
        "the row in the trash is not counted"
    );
    assert!(
        both.plan.notices.contains(&Notice::KeptBoth {
            item: named.clone()
        }),
        "{:?}",
        both.plan.notices
    );
    let row = both
        .plan
        .rows
        .iter()
        .find(|r| r.key == text_key(3))
        .expect("the text's row");
    assert_eq!(row.title, named, "the row and the notice say the same");
    let asked = run(&mine, &other, &[]);
    let question = asked
        .plan
        .conflicts()
        .find(|(_, c)| c.key == text_key(3))
        .map(|(_, c)| c.what.clone());
    assert!(
        question.is_none_or(|what| !what.contains('\u{0}')),
        "no question carries a name unresolved"
    );
    for n in &both.plan.notices {
        assert!(!format!("{n:?}").contains("\\u{0}"), "{n:?}");
    }
}

/// An item untitled on this side and titled on the other is named by the title.
#[test]
fn an_item_untitled_here_is_named_by_the_title_the_other_gives_it() {
    let (mut mine, mut other) = pair();
    it(&mut mine, 3).item.title = String::new();
    set_text(&mut mine, 3, "The key was under the second stone.\n");
    set_text(&mut other, 3, "The key was in the letterbox.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let both = run(&mine, &other, &[(&text_key(3), Choice::Both)]);
    let title = other
        .binders
        .iter()
        .flat_map(|b| &b.items)
        .find(|i| i.item.uid == uid(3))
        .map(|i| i.item.title.clone())
        .unwrap();
    assert!(!title.is_empty());
    assert!(
        both.plan
            .notices
            .contains(&Notice::KeptBoth { item: title }),
        "{:?}",
        both.plan.notices
    );
}

/// A binder with no name anywhere is named by a mark of its place, which the
/// window words; never by a bare number or nothing.
#[test]
fn a_binder_with_no_name_is_named_by_a_mark_of_its_place() {
    let naming = super::Naming::of({
        let mut b = project();
        b.binders[0].binder.name = String::new();
        let b: &'static WorkBundle = Box::leak(Box::new(b));
        [b, b, b]
    });
    let said = naming.said(&super::binder_token(uid(900)));
    assert_eq!(said, format!("{0}1{0}", super::UNNAMED_BINDER_MARK));
    assert_eq!(naming.said("plain words"), "plain words");
}

/// A writer's text that spells a token, or the window's mark, is never read as
/// one: the plan says it with those characters replaced, and names nothing by it.
#[test]
fn a_title_spelling_a_token_is_never_read_as_one() {
    let (mut mine, mut other) = pair();
    let forged = format!("\u{0}i{}\u{0} and \u{1}2\u{1}", uid(3).hyphenated());
    for b in [&mut mine, &mut other] {
        it(b, 3).item.title = String::new();
        it(b, 4).item.title = forged.clone();
    }
    set_text(&mut mine, 4, "Mine.\n");
    set_text(&mut other, 4, "Theirs.\n");
    let (mine, other) = (saved(mine, T1), saved(other, T2));
    let both = run(&mine, &other, &[(&text_key(4), Choice::Both)]);
    let said: Vec<String> = both
        .plan
        .notices
        .iter()
        .map(|n| format!("{n:?}"))
        .chain(both.plan.rows.iter().map(|r| r.title.clone()))
        .collect();
    for text in &said {
        assert!(
            !text.contains('\u{0}') && !text.contains('\u{1}'),
            "{text:?}"
        );
        assert!(
            !text.contains("Manuscript"),
            "nothing named by a forged token: {text:?}"
        );
    }
    assert!(
        both.plan.rows.iter().any(|r| r.title.contains(" and ")),
        "the title is still said: {said:?}"
    );
}

/// An item or a binder no file holds is named by a mark the window words as
/// untitled, never by a raw token.
#[test]
fn a_name_no_file_holds_is_marked_untitled() {
    let b: &'static WorkBundle = Box::leak(Box::new(project()));
    let naming = super::Naming::of([b, b, b]);
    let unknown = Uuid::from_u128(0xdead);
    let mark = super::UNNAMED_BINDER_MARK;
    assert_eq!(
        naming.said(&super::item_token(unknown)),
        format!("{mark}{mark}")
    );
    assert_eq!(
        naming.said(&super::binder_token(unknown)),
        format!("{mark}{mark}")
    );
}
