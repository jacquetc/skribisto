// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What changes the manuscript's fingerprint, and what does not.

use super::*;
use crate::bundle::*;
use crate::fingerprint::tests::{bundle_with_every_id, renumber};
use crate::{SkribShape, read_bundle, write_bundle};
use std::collections::BTreeMap;

fn hash(b: &WorkBundle) -> String {
    let made = fingerprint(b);
    assert_eq!(made.method, METHOD);
    assert_eq!(made.hash.len(), 64);
    made.hash
}

/// A project with a row of every kind, in two languages.
fn project() -> WorkBundle {
    let mut b = bundle_with_every_id();
    b.manifest.work.dict_language = vec!["en-GB".into(), "fr-FR".into()];
    b
}

/// The fingerprint of the project in `tests/fixtures/named-state.skrib`, a file
/// written once and never again.
///
/// **If this fails, every fingerprint kept anywhere has become useless.** Make
/// the value what it was (see `crate::canon`), or raise [`METHOD`] and then, and
/// only then, change it below.
#[test]
fn the_fingerprint_is_the_same_on_every_build() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/named-state.skrib")
        .to_string_lossy()
        .into_owned();
    let read = read_bundle(&path).expect("the fixture reads");
    assert_eq!(METHOD, 1, "the value below is the first method's");
    assert_eq!(
        hash(&read),
        "80798a607d2e206dc82fdad84b07ce88884ba3a1d11121b8d1781ba76f586bf0"
    );
}

#[test]
fn two_methods_cannot_be_compared() {
    let one = fingerprint(&project());
    let mut later = one.clone();
    assert_eq!(one.same_manuscript(&later), Some(true));
    later.hash = "0".repeat(64);
    assert_eq!(one.same_manuscript(&later), Some(false));
    later.method += 1;
    assert_eq!(one.same_manuscript(&later), None);
}

/// The bundle as a later release defines it: every list of today, and new ones.
///
/// The fields of today are listed by hand; `a_later_release_...` fails if one is
/// missing here, since the digest is then another one.
#[derive(serde::Serialize)]
struct Later<'a> {
    manifest: &'a ProjectManifest,
    tags: &'a Vec<BinderTagFile>,
    dict_words: &'a Vec<DictWordFile>,
    text_replacement_rules: &'a Vec<TextReplacementRuleFile>,
    note_templates: &'a Vec<NoteTemplateFile>,
    statuses: &'a Vec<BinderStatusFile>,
    assets: &'a Vec<AssetFile>,
    note_template_bodies: &'a BTreeMap<u64, String>,
    resources: &'a Vec<ResourceFile>,
    trash_infos: &'a Vec<TrashInfoFile>,
    paces: &'a Vec<PaceFile>,
    progress_snapshots: &'a Vec<ProgressSnapshotFile>,
    orphan_comments: &'a Vec<CommentFile>,
    orphan_footnotes: &'a Vec<FootnoteFile>,
    binders: Vec<LaterBinder<'a>>,
    carried: &'a BTreeMap<String, CarriedFile>,
    maps: Vec<String>,
    motto: Option<String>,
    locked: bool,
}

/// A binder, with a field more in each.
#[derive(serde::Serialize)]
struct LaterBinder<'a> {
    binder: &'a BinderFile,
    items: &'a Vec<BundledItem>,
    folded: bool,
}

fn as_later<'a>(b: &'a WorkBundle, motto: Option<&str>) -> Later<'a> {
    Later {
        manifest: &b.manifest,
        tags: &b.tags,
        dict_words: &b.dict_words,
        text_replacement_rules: &b.text_replacement_rules,
        note_templates: &b.note_templates,
        statuses: &b.statuses,
        assets: &b.assets,
        note_template_bodies: &b.note_template_bodies,
        resources: &b.resources,
        trash_infos: &b.trash_infos,
        paces: &b.paces,
        progress_snapshots: &b.progress_snapshots,
        orphan_comments: &b.orphan_comments,
        orphan_footnotes: &b.orphan_footnotes,
        binders: b
            .binders
            .iter()
            .map(|bb| LaterBinder {
                binder: &bb.binder,
                items: &bb.items,
                folded: false,
            })
            .collect(),
        carried: &b.carried,
        maps: Vec::new(),
        motto: motto.map(str::to_string),
        locked: false,
    }
}

/// A release that adds fields and leaves them empty gives every project the
/// fingerprint it had. One that fills one in gives that project another.
#[test]
fn a_later_release_that_adds_an_empty_field_changes_nothing() {
    let b = project();
    let digest = |b: &WorkBundle| crate::canon::digest(b);
    assert_eq!(digest(&b), crate::canon::digest(&as_later(&b, None)));
    assert_ne!(digest(&b), crate::canon::digest(&as_later(&b, Some(""))));
}

/// Each of these is no change to the manuscript.
#[test]
fn what_is_no_part_of_the_manuscript_changes_nothing() {
    let plain = project();
    let named = hash(&plain);
    let same = |what: &str, change: &dyn Fn(&mut WorkBundle)| {
        let mut b = plain.clone();
        change(&mut b);
        assert_ne!(b, plain, "{what} must really change the bundle");
        assert_eq!(hash(&b), named, "{what}");
    };
    same("a carried file", &|b| {
        b.carried.insert(
            "extension/data.ron".into(),
            CarriedFile::new(b"()".to_vec()),
        );
    });
    same("a folder that holds a carried file", &|b| {
        b.manifest
            .legacy_resource_dirs
            .insert(uuid::Uuid::from_u128(9));
    });
    same("no progress row at all", &|b| b.progress_snapshots.clear());
    same("another day's progress row", &|b| {
        let mut row = b.progress_snapshots[0].clone();
        row.file_id += 1;
        row.day = "2026-01-03T00:00:00Z".into();
        b.progress_snapshots.push(row);
    });
    same("today's figure", &|b| {
        b.progress_snapshots[0].total_word_count += 40
    });
    same("the shape it is stored in", &|b| {
        b.manifest.shape = match b.manifest.shape {
            ShapeTag::Zip => ShapeTag::Folder,
            ShapeTag::Folder => ShapeTag::Zip,
        }
    });
    same("the version of the format", &|b| {
        b.manifest.format_version += 7;
        b.manifest.format_min_read_version = Some(3);
    });
    same("being a backup", &|b| {
        b.manifest.kind = BundleKind::Backup;
        b.manifest.backup_of = Some("/home/me/Novel.skrib".into());
    });
    same("a moment", &|b| {
        b.manifest.work.updated_at = "2027-01-01T00:00:00Z".into();
        b.binders[0].items[0].item.updated_at = "2027-01-01T00:00:00Z".into();
    });
    same("the ids of a load", &|b| {
        renumber(b, |kind, id| 1_000_000 * kind - id)
    });
    same("the history and the record of states", &|b| {
        crate::history::record(b, chrono::Utc::now());
        b.lineage.stamp(&"0".repeat(32), "2027-01-01T00:00:00Z");
    });
    same(
        "the bytes of a picture, whose digest is what counts",
        &|b| {
            b.asset_blobs
                .insert("0".repeat(64), crate::Blob::Bytes(vec![1, 2, 3]));
        },
    );
}

/// Saved in either shape, with a carried file in a folder the format could take
/// for one of its own, and read back: the same manuscript, twice over.
#[test]
fn a_save_and_a_reading_back_change_nothing() {
    for shape in [SkribShape::ZipFile, SkribShape::ExplodedFolder] {
        let dir = tempfile::tempdir().unwrap();
        let mut b = crate::tests::build_bundle(ShapeTag::Zip);
        b.manifest.work.dict_language = vec!["en-GB".into(), "fr-FR".into()];
        b.carried.insert(
            format!("resources/{}/data.bin", uuid::Uuid::from_u128(9)),
            CarriedFile::new(vec![7]),
        );
        let named = hash(&b);
        for round in 0..2 {
            let path = dir.path().join(format!("Novel{round}.skrib"));
            let path = path.to_str().unwrap();
            write_bundle(path, shape, &b).unwrap();
            b = read_bundle(path).unwrap();
            assert!(!b.manifest.legacy_resource_dirs.is_empty(), "{shape:?}");
            assert_eq!(hash(&b), named, "{shape:?}, round {round}");
        }
    }
}

/// Every kind of change to the manuscript gives another fingerprint, and no two
/// of them the same one.
#[test]
fn every_kind_of_change_to_the_manuscript_changes_it() {
    fn item(b: &mut WorkBundle) -> &mut BundledItem {
        b.binders
            .iter_mut()
            .flat_map(|bb| bb.items.iter_mut())
            .find(|it| it.prose.len() > 1)
            .expect("an item with several texts")
    }
    fn first_text(b: &mut WorkBundle) -> &mut String {
        item(b).prose.values_mut().next().unwrap()
    }
    fn comment(b: &mut WorkBundle) -> &mut CommentFile {
        &mut item(b).comments.values_mut().next().unwrap()[0]
    }
    fn footnote(b: &mut WorkBundle) -> &mut FootnoteFile {
        &mut item(b).footnotes.values_mut().next().unwrap()[0]
    }
    type Change = (&'static str, fn(&mut WorkBundle));
    let changes: &[Change] = &[
        // The texts.
        ("a letter", |b| first_text(b).push('x')),
        ("a letter in another text", |b| {
            item(b).prose.values_mut().nth(1).unwrap().push('x')
        }),
        ("a text emptied", |b| first_text(b).clear()),
        ("two texts trading places", |b| {
            let mut texts = item(b).prose.values_mut();
            let (one, two) = (texts.next().unwrap(), texts.next().unwrap());
            std::mem::swap(one, two);
        }),
        ("a title inside the text", |b| {
            item(b).item.inline_contents[0].text.push('x')
        }),
        // The binder.
        ("an item's title", |b| item(b).item.title.push('x')),
        ("its subtitle", |b| item(b).item.sub_title.push('x')),
        ("its label", |b| item(b).item.label.push('x')),
        ("its level", |b| item(b).item.indent += 1),
        ("its language", |b| {
            item(b).item.dict_language = vec!["de-DE".into()]
        }),
        ("its other names", |b| {
            item(b).item.aliases.push("Em".into())
        }),
        ("its goal", |b| item(b).item.word_count_goal += 1),
        ("its place in exports", |b| {
            item(b).item.is_exportable ^= true
        }),
        ("a favorite", |b| item(b).item.is_favorite ^= true),
        ("its status taken off", |b| item(b).item.status_id = None),
        ("its cover taken off", |b| item(b).item.cover_id = None),
        ("its tags taken off", |b| item(b).item.tag_ids.clear()),
        ("its files taken off", |b| item(b).item.resource_ids.clear()),
        ("its point of view", |b| {
            item(b).item.point_of_view_ids.clear()
        }),
        ("what it refers to", |b| item(b).item.reference_ids.clear()),
        ("two items trading places", |b| {
            let binder = &mut b.binders[0];
            binder.items.swap(0, 1);
            binder.binder.item_order.swap(0, 1);
        }),
        ("an item removed", |b| {
            let gone = b.binders[0].items.pop().unwrap();
            b.binders[0]
                .binder
                .item_order
                .retain(|id| *id != gone.item.file_id);
        }),
        ("an item in the trash", |b| item(b).item.activated ^= true),
        ("a record of the trash", |b| b.trash_infos.clear()),
        ("a binder's name", |b| b.binders[0].binder.name.push('x')),
        // Notes on the text.
        ("a comment", |b| comment(b).body.push('x')),
        ("a comment resolved", |b| comment(b).resolved ^= true),
        ("a reply", |b| comment(b).replies[0].body.push('x')),
        ("a comment moved", |b| comment(b).range_start += 1),
        ("a footnote", |b| footnote(b).body.push('x')),
        ("a comment with no place", |b| {
            b.orphan_comments[0].body.push('x')
        }),
        ("a footnote with no place", |b| {
            b.orphan_footnotes[0].body.push('x')
        }),
        // Pictures and files.
        ("a picture", |b| {
            b.assets[0].content_hash = "f00d".into();
        }),
        ("a picture's description", |b| {
            b.assets[0].alt = "A map".into()
        }),
        ("a picture removed", |b| b.assets.clear()),
        ("a stored file", |b| {
            b.resources[0].content_hash = "f00d".into()
        }),
        ("a file's title", |b| b.resources[0].title.push('x')),
        ("where a link leads", |b| b.resources[0].location.push('x')),
        // The lists.
        ("a tag", |b| b.tags[0].name.push('x')),
        ("a tag's color", |b| b.tags[0].color = "#010203".into()),
        ("a status", |b| b.statuses[0].name.push('x')),
        ("a word of the dictionary", |b| {
            b.dict_words[0].word.push('x')
        }),
        ("a replacement rule", |b| {
            b.text_replacement_rules[0].replacement.push('x')
        }),
        ("a rule switched off", |b| {
            b.text_replacement_rules[0].enabled ^= true
        }),
        ("a template's name", |b| b.note_templates[0].name.push('x')),
        ("a template's text", |b| {
            b.note_template_bodies
                .values_mut()
                .next()
                .unwrap()
                .push('x')
        }),
        // The writing plan is the writer's, unlike the history of what was written.
        ("a deadline", |b| b.paces[0].end_date = "2026-07-01".into()),
        ("a day off", |b| b.paces[0].holidays.clear()),
        ("a milestone", |b| b.paces[0].milestones[0].label.push('x')),
        // The project's own settings.
        ("the title of the project", |b| {
            b.manifest.work.title.push('x')
        }),
        ("the author", |b| b.manifest.work.author_name.push('x')),
        ("its first language", |b| {
            b.manifest.work.dict_language[0] = "en-US".into()
        }),
        ("its second language", |b| {
            b.manifest.work.dict_language[1] = "fr-CA".into()
        }),
        ("one language less", |b| {
            b.manifest.work.dict_language.pop();
        }),
        ("chapter numbers", |b| {
            b.manifest.work.number_chapters ^= true
        }),
        ("numbers starting again", |b| {
            b.manifest.work.part_resets_chapter ^= true
        }),
        ("the unit of the goals", |b| {
            use common::entities::GoalUnit::{Characters, Words};
            let unit = &mut b.manifest.work.goal_unit;
            *unit = if *unit == Words { Characters } else { Words }
        }),
        ("the look of exports", |b| {
            b.manifest.work.export_style.push('x')
        }),
        ("the rules switched on", |b| {
            b.manifest.work.custom_replacement_rules_enabled ^= true
        }),
        ("the punctuation of the project", |b| {
            b.manifest.work.smart_punctuation.as_mut().unwrap().dashes ^= true
        }),
        ("another project", |b| b.manifest.work.unique_id.push('x')),
    ];
    let plain = project();
    let mut seen = BTreeMap::from([(hash(&plain), "nothing")]);
    for (what, change) in changes {
        let mut b = plain.clone();
        change(&mut b);
        if let Some(as_well) = seen.insert(hash(&b), what) {
            panic!("{what} gives the fingerprint of {as_well}");
        }
    }
    assert_eq!(seen.len(), changes.len() + 1);
}
