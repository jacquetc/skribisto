// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! One numbering for three bundles.
//!
//! A bundle names its rows by `file_id`, the number the store gave each row
//! when the bundle was gathered. Two files of one project number the same row
//! differently, so nothing in two bundles can be compared until both speak of
//! a row by the same number. [`rekey`] restates every `file_id` of a bundle,
//! and every reference to one, as the number an [`Ids`] table gives the row's
//! lasting identity: its uid, or what stands for one where the format has
//! none (a word, a trigger, a picture's hash, a text's item and kind).
//!
//! Every field that holds a `file_id` has to be restated here, as in
//! `skrib_format`'s fingerprint, which is the list this one follows.

use skrib_format::WorkBundle;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

/// The kinds of row something refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Tag,
    DictWord,
    Rule,
    Template,
    Status,
    Asset,
    Resource,
    Binder,
    Item,
    Content,
}

/// How replacement triggers are told apart in one merge: as the replacement engine
/// tells two rules apart (`skribisto_model::replacement`, which folds case for the
/// document's language), for every language the project is written in.
///
/// A trigger is folded the default way, or the Turkish and Azeri way, where `I` and
/// `ı` are one letter and `İ` and `i` another. A project holding languages of both
/// kinds unites two triggers only when both ways do: a rule kept twice is a pair the
/// writer can see, a rule made of two can never be parted.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct TriggerFold {
    /// Some language of the project folds the Turkish way.
    dotted_i: bool,
    /// Some language folds the default way, or the project names none.
    default: bool,
}

impl TriggerFold {
    /// The fold for the languages of `bundles`: every tag of the list each of their texts
    /// is read under, the item's own or, when it names none, its Work's
    /// (`skribisto_model::language::effective`, every tag of an entry still holding
    /// several by `all`), and the Work's own for what no item holds. The engine folds a
    /// text by the first of them; any of them may be first for some text, so each counts.
    /// A list naming no language is folded the default way.
    pub(crate) fn of(bundles: &[&WorkBundle]) -> Self {
        use skribisto_model::language::{all, effective};
        let mut fold = TriggerFold::default();
        let mut read = |list: &[String]| {
            let mut tags = all(list).peekable();
            if tags.peek().is_none() {
                fold.default = true;
            }
            for tag in tags {
                if skribisto_model::casing::uses_dotted_i(tag) {
                    fold.dotted_i = true;
                } else {
                    fold.default = true;
                }
            }
        };
        for b in bundles {
            let work = &b.manifest.work.dict_language;
            read(work);
            for bb in &b.binders {
                for it in &bb.items {
                    read(effective(&it.item.dict_language, work));
                }
            }
        }
        fold
    }

    /// The identity of a rule whose trigger is `trigger`.
    pub(crate) fn key(&self, trigger: &str) -> String {
        use skribisto_model::text_form::composed;
        let fold = |locale: &str| {
            composed(&skribisto_model::casing::fold_key(
                &composed(trigger.trim()),
                locale,
            ))
            .into_owned()
        };
        match (self.dotted_i, self.default) {
            (true, false) => fold("tr"),
            (true, true) => format!("{}\u{0}{}", fold(""), fold("tr")),
            (false, _) => fold(""),
        }
    }
}

/// The numbers given so far, by kind and identity.
#[derive(Debug, Default)]
pub(crate) struct Ids {
    /// How the triggers of this merge are told apart.
    pub(crate) triggers: TriggerFold,
    by_key: BTreeMap<(Kind, String), u64>,
    next: BTreeMap<Kind, u64>,
    /// The identity each number was given for.
    keys: BTreeMap<(Kind, u64), String>,
    /// A uid for each item and binder number: the row's own, or one made for
    /// a row that has none.
    uids: BTreeMap<(Kind, u64), Uuid>,
    /// How many bundles were restated: an item with no uid is an item of its
    /// own bundle only.
    bundles: u32,
}

impl Ids {
    /// The number of the row of `kind` whose identity is `key`, given now if
    /// it had none.
    pub(crate) fn of(&mut self, kind: Kind, key: &str) -> u64 {
        if let Some(id) = self.by_key.get(&(kind, key.to_string())) {
            return *id;
        }
        let next = self.next.entry(kind).or_insert(0);
        *next += 1;
        let id = *next;
        self.by_key.insert((kind, key.to_string()), id);
        self.keys.insert((kind, id), key.to_string());
        id
    }

    /// The number `key` has, if it has one.
    pub(crate) fn known(&self, kind: Kind, key: &str) -> Option<u64> {
        self.by_key.get(&(kind, key.to_string())).copied()
    }

    /// Make `key` another name of the row numbered `id`.
    pub(crate) fn alias(&mut self, kind: Kind, key: &str, id: u64) {
        self.by_key.insert((kind, key.to_string()), id);
    }

    /// The identity `id` was given for: what a row key shows.
    pub(crate) fn key(&self, kind: Kind, id: u64) -> String {
        self.keys
            .get(&(kind, id))
            .cloned()
            .unwrap_or_else(|| id.to_string())
    }

    /// The uid that stands for the item or binder numbered `id`.
    pub(crate) fn uid(&self, kind: Kind, id: u64) -> Uuid {
        self.uids
            .get(&(kind, id))
            .copied()
            .unwrap_or_else(|| made_uid(kind, id))
    }

    /// The number of the item or binder that `uid` stands for.
    pub(crate) fn of_uid(&self, kind: Kind, uid: Uuid) -> Option<u64> {
        self.uids
            .iter()
            .find(|((k, _), u)| *k == kind && **u == uid)
            .map(|((_, id), _)| *id)
    }
}

/// A uid for a row that has none, from its number: the same in every run, and
/// never a uid a project gives (those are random).
fn made_uid(kind: Kind, id: u64) -> Uuid {
    Uuid::from_u128(((kind as u128 + 1) << 96) | id as u128)
}

/// The identity of a row with a uid: the uid, or `fallback` for a row written
/// before its kind had one.
fn uid_key(uid: Uuid, fallback: impl FnOnce() -> String) -> String {
    if uid.is_nil() {
        fallback()
    } else {
        format!("u:{}", uid.hyphenated())
    }
}

/// A map from the bundle's own `file_id`s to the table's numbers, for one
/// kind. Two rows with one identity (a bundle written by hand) are kept
/// apart: the second is given an identity of its own.
fn number(
    ids: &mut Ids,
    kind: Kind,
    rows: impl Iterator<Item = (u64, String)>,
) -> BTreeMap<u64, u64> {
    let mut seen: BTreeSet<u64> = BTreeSet::new();
    let mut map = BTreeMap::new();
    for (file_id, key) in rows {
        let mut id = ids.of(kind, &key);
        let mut again = 1u32;
        while !seen.insert(id) {
            again += 1;
            id = ids.of(kind, &format!("{key}#{again}"));
        }
        map.entry(file_id).or_insert(id);
    }
    map
}

fn restate_all(list: &mut Vec<u64>, map: &BTreeMap<u64, u64>) {
    *list = list.iter().filter_map(|id| map.get(id).copied()).collect();
}

fn restate(id: &mut Option<u64>, map: &BTreeMap<u64, u64>) {
    *id = id.and_then(|id| map.get(&id).copied());
}

fn rekey_map<V>(by_id: &mut BTreeMap<u64, V>, map: &BTreeMap<u64, u64>) {
    *by_id = std::mem::take(by_id)
        .into_iter()
        .filter_map(|(id, value)| Some((*map.get(&id)?, value)))
        .collect();
}

/// The identity of a tag or a status by its name, for rows made alike on two
/// computers: whatever its case, and whichever way its letters were typed
/// (`skribisto_model::text_form::pairing_key`), since a name is stored as it was
/// given; never two names a language tells apart, since two rows made one stay one.
pub(crate) fn name_key(name: &str) -> String {
    format!("n:{}", skribisto_model::text_form::pairing_key(name))
}

/// What [`rekey`] is told about the bundle it restates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Which {
    /// The state both files left, or the project the merge is made into.
    First,
    /// The copy brought in, restated after the project: a tag or a status it
    /// made under a name the project also made one under is the project's.
    Other,
}

/// Restate every `file_id` of `b`, and every reference to one, in `ids`'s
/// numbering. A reference to a row the bundle does not hold is dropped, which
/// is how a load reads it too. Rows nothing refers to (comments, footnotes,
/// trash records, plans, daily counts) keep whatever number they had: the
/// merge gives them new ones at the end.
///
/// `unify` lists, for [`Which::Other`], the tag and status numbers a name may
/// be unified onto: those the project holds and the common state did not.
pub(crate) fn rekey(
    b: &mut WorkBundle,
    ids: &mut Ids,
    which: Which,
    unify: &BTreeMap<(Kind, String), u64>,
) {
    ids.bundles += 1;
    let bundle = ids.bundles;
    // Named rows first, so that a name can be unified before anything refers
    // to it.
    let named = |ids: &mut Ids, kind: Kind, rows: Vec<(u64, Uuid, String)>| {
        let own: BTreeSet<String> = rows
            .iter()
            .map(|(_, uid, name)| uid_key(*uid, || name_key(name)))
            .collect();
        if which == Which::Other {
            for (_, uid, name) in &rows {
                let key = uid_key(*uid, || name_key(name));
                // New here under a name the project gave a row of its own,
                // which this file does not have: one row, not two.
                if ids.known(kind, &key).is_none()
                    && let Some(theirs) = unify.get(&(kind, name_key(name)))
                    && !own.contains(&ids.key(kind, *theirs))
                {
                    ids.alias(kind, &key, *theirs);
                }
            }
        }
        number(
            ids,
            kind,
            rows.into_iter()
                .map(|(id, uid, name)| (id, uid_key(uid, || name_key(&name)))),
        )
    };
    let tags = named(
        ids,
        Kind::Tag,
        b.tags
            .iter()
            .map(|t| (t.file_id, t.uid, t.name.clone()))
            .collect(),
    );
    let statuses = named(
        ids,
        Kind::Status,
        b.statuses
            .iter()
            .map(|s| (s.file_id, s.uid, s.name.clone()))
            .collect(),
    );
    let templates = number(
        ids,
        Kind::Template,
        b.note_templates
            .iter()
            .map(|t| (t.file_id, uid_key(t.uid, || name_key(&t.name)))),
    );
    // A word is one row by its letters, whichever way they were typed, its case kept
    // (the dictionary matches case); a trigger as the replacement engine tells rules
    // apart for the project's languages (`TriggerFold`).
    let dict_words = number(
        ids,
        Kind::DictWord,
        b.dict_words.iter().map(|d| {
            (
                d.file_id,
                skribisto_model::text_form::composed(&d.word).into_owned(),
            )
        }),
    );
    let triggers = ids.triggers;
    let rules = number(
        ids,
        Kind::Rule,
        b.text_replacement_rules
            .iter()
            .map(|r| (r.file_id, triggers.key(&r.trigger))),
    );
    let assets = number(
        ids,
        Kind::Asset,
        b.assets.iter().map(|a| (a.file_id, a.content_hash.clone())),
    );
    let resources = number(
        ids,
        Kind::Resource,
        b.resources
            .iter()
            .map(|r| (r.file_id, uid_key(r.uid, || format!("f:{}", r.file_name)))),
    );
    let binders = number(
        ids,
        Kind::Binder,
        b.binders.iter().map(|bb| {
            (
                bb.binder.file_id,
                uid_key(bb.binder.uid, || name_key(&bb.binder.name)),
            )
        }),
    );
    for bb in &b.binders {
        if let Some(id) = binders.get(&bb.binder.file_id)
            && !bb.binder.uid.is_nil()
        {
            ids.uids.entry((Kind::Binder, *id)).or_insert(bb.binder.uid);
        }
    }
    let items = number(
        ids,
        Kind::Item,
        b.binders.iter().enumerate().flat_map(|(binder, bb)| {
            bb.items.iter().enumerate().map(move |(index, it)| {
                (
                    it.item.file_id,
                    // An item with no uid: no file read from disk has one
                    // (reading gives every item a uid), so this is a bundle
                    // made by hand. Nothing says which item of another
                    // bundle it is: it is one of this bundle alone.
                    uid_key(it.item.uid, || format!("x:{bundle}:{binder}:{index}")),
                )
            })
        }),
    );
    for it in b.binders.iter().flat_map(|bb| &bb.items) {
        if let Some(id) = items.get(&it.item.file_id)
            && !it.item.uid.is_nil()
        {
            ids.uids.entry((Kind::Item, *id)).or_insert(it.item.uid);
        }
    }
    let contents = number(
        ids,
        Kind::Content,
        b.binders.iter().flat_map(|bb| &bb.items).flat_map(|it| {
            let item = items.get(&it.item.file_id).copied().unwrap_or(0);
            it.item
                .inline_contents
                .iter()
                .map(|c| (c.file_id, &c.role))
                .chain(it.item.prose_refs.iter().map(|c| (c.file_id, &c.role)))
                .map(move |(id, role)| (id, format!("{item}:{role:?}")))
                .collect::<Vec<_>>()
        }),
    );
    let own = |id: &mut u64, map: &BTreeMap<u64, u64>| *id = map.get(id).copied().unwrap_or(0);

    let m = &mut b.manifest;
    restate_all(&mut m.binder_order, &binders);
    m.work.file_id = 0;
    restate_all(&mut m.work.tag_ids, &tags);
    restate_all(&mut m.work.dict_word_ids, &dict_words);
    restate_all(&mut m.work.text_replacement_rule_ids, &rules);

    for t in &mut b.tags {
        own(&mut t.file_id, &tags);
        restate(&mut t.creates_in, &items);
        restate(&mut t.note_template, &templates);
    }
    for d in &mut b.dict_words {
        own(&mut d.file_id, &dict_words);
    }
    for r in &mut b.text_replacement_rules {
        own(&mut r.file_id, &rules);
    }
    for t in &mut b.note_templates {
        own(&mut t.file_id, &templates);
    }
    rekey_map(&mut b.note_template_bodies, &templates);
    for s in &mut b.statuses {
        own(&mut s.file_id, &statuses);
    }
    for a in &mut b.assets {
        own(&mut a.file_id, &assets);
    }
    for r in &mut b.resources {
        own(&mut r.file_id, &resources);
    }
    for ti in &mut b.trash_infos {
        ti.origin_binder_id = u64::try_from(ti.origin_binder_id)
            .ok()
            .and_then(|id| binders.get(&id))
            .map_or(0, |id| *id as i64);
        restate(&mut ti.trashed_binder, &binders);
        restate(&mut ti.trashed_binder_item, &items);
    }
    for p in &mut b.paces {
        restate(&mut p.book_item, &items);
        for ms in &mut p.milestones {
            restate(&mut ms.target_item, &items);
        }
    }
    for s in &mut b.progress_snapshots {
        // The counts run beside this list: a book that is gone keeps its
        // place, as zero.
        for id in &mut s.book_item_ids {
            *id = items.get(id).copied().unwrap_or(0);
        }
        // A part's Books likewise: a part of a Book that is gone is then read by
        // nobody (`merge::part_lines_up`).
        for part in &mut s.joined {
            for id in &mut part.book_item_ids {
                *id = items.get(id).copied().unwrap_or(0);
            }
        }
    }
    for bb in &mut b.binders {
        own(&mut bb.binder.file_id, &binders);
        restate_all(&mut bb.binder.item_order, &items);
        for it in &mut bb.items {
            let item = &mut it.item;
            own(&mut item.file_id, &items);
            restate(&mut item.status_id, &statuses);
            restate(&mut item.cover_id, &assets);
            restate_all(&mut item.resource_ids, &resources);
            restate_all(&mut item.reference_ids, &items);
            restate_all(&mut item.point_of_view_ids, &items);
            restate_all(&mut item.book_ids, &items);
            restate_all(&mut item.tag_ids, &tags);
            for ic in &mut item.inline_contents {
                own(&mut ic.file_id, &contents);
            }
            for pr in &mut item.prose_refs {
                own(&mut pr.file_id, &contents);
            }
            rekey_map(&mut it.prose, &contents);
            rekey_map(&mut it.comments, &contents);
            rekey_map(&mut it.footnotes, &contents);
        }
    }
}
