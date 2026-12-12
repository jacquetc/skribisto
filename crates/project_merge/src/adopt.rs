// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Two files of one project that name nothing alike.
//!
//! A row is the same row in two files when both give it the same uid. A
//! project written before rows had uids is given them when it is first
//! opened, and each computer that opened its own copy of such a file gave its
//! own: the two files then hold the same binders and the same scenes under
//! different names, and a merge by uid would keep every one of them twice.
//!
//! [`pair`] is for that case only: no state on record in common, and not one
//! item uid shared. It gives a row of the copy the uid of the project's row
//! when the two stand for the same thing beyond doubt of place and name: a
//! binder of the same name, an item of the same title and kind in that
//! binder, each the only one so named on its side, standing under the same
//! parent (the top of the binder, or two parents paired already). A text is then compared
//! with the text of the item it was paired with, and since there is no common
//! version, two texts that differ are a question put to the writer, with both
//! shown: a wrong pairing cannot replace anything silently. What cannot be
//! paired stays a row of its own, as before.

use skrib_format::{BundledItem, WorkBundle};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

/// A name as two are compared: whatever its case, and whichever way its letters were
/// typed, since a title is stored as it was given; never two names a language tells
/// apart (`skribisto_model::text_form::pairing_key`), since two rows paired are one
/// for good.
fn name(text: &str) -> String {
    skribisto_model::text_form::pairing_key(text)
}

/// The values of `keys` that only one row has.
fn unique<K: Ord + Clone>(keys: impl Iterator<Item = K>) -> BTreeSet<K> {
    let mut count: BTreeMap<K, usize> = BTreeMap::new();
    for key in keys {
        *count.entry(key).or_default() += 1;
    }
    count
        .into_iter()
        .filter(|(_, n)| *n == 1)
        .map(|(key, _)| key)
        .collect()
}

/// For each item of a binder's list, the place of the item it stands under:
/// the nearest one before it with a smaller indent; `None` at the top.
fn parents(items: &[BundledItem]) -> Vec<Option<usize>> {
    let mut open: Vec<(i64, usize)> = Vec::new();
    items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            while open
                .last()
                .is_some_and(|(indent, _)| *indent >= it.item.indent)
            {
                open.pop();
            }
            let parent = open.last().map(|(_, at)| *at);
            open.push((it.item.indent, i));
            parent
        })
        .collect()
}

fn item_key(it: &BundledItem) -> (String, String, String) {
    (
        name(&it.item.title),
        format!("{:?}", it.item.role),
        format!("{:?}", it.item.sub_role),
    )
}

/// Whether the two files hold items and share no item uid.
pub(crate) fn nothing_alike(mine: &WorkBundle, other: &WorkBundle) -> bool {
    let uids = |b: &WorkBundle| -> BTreeSet<Uuid> {
        b.binders
            .iter()
            .flat_map(|bb| &bb.items)
            .map(|it| it.item.uid)
            .filter(|uid| !uid.is_nil())
            .collect()
    };
    let (m, o) = (uids(mine), uids(other));
    !m.is_empty() && !o.is_empty() && m.is_disjoint(&o)
}

/// Give the rows of `other` the uids of the rows of `mine` they stand for.
/// Returns the titles of the items paired, binder by binder, in their order.
pub(crate) fn pair(mine: &WorkBundle, other: &mut WorkBundle) -> Vec<String> {
    let mut paired: Vec<String> = Vec::new();
    let binder_names = |b: &WorkBundle| unique(b.binders.iter().map(|bb| name(&bb.binder.name)));
    let (mn, on) = (binder_names(mine), binder_names(other));
    for theirs in &mut other.binders {
        let key = name(&theirs.binder.name);
        if !mn.contains(&key) || !on.contains(&key) {
            continue;
        }
        let Some(ours) = mine.binders.iter().find(|bb| name(&bb.binder.name) == key) else {
            continue;
        };
        theirs.binder.uid = ours.binder.uid;
        let titled = |items: &[BundledItem]| {
            unique(
                items
                    .iter()
                    .filter(|it| !it.item.title.trim().is_empty())
                    .map(item_key),
            )
        };
        let (mt, ot) = (titled(&ours.items), titled(&theirs.items));
        let (our_parents, their_parents) = (parents(&ours.items), parents(&theirs.items));
        for at in 0..theirs.items.len() {
            let key = item_key(&theirs.items[at]);
            if !mt.contains(&key) || !ot.contains(&key) {
                continue;
            }
            let Some(found) = ours.items.iter().position(|x| item_key(x) == key) else {
                continue;
            };
            let same = &ours.items[found];
            // Only under the same parent: the top of the binder on both
            // sides, or two parents already paired. Two items of one title
            // standing in different places are two items, and paired they
            // would be merged into one and the other lost.
            let their_parent = their_parents[at].map(|p| theirs.items[p].item.uid);
            let our_parent = our_parents[found].map(|p| ours.items[p].item.uid);
            if their_parent != our_parent {
                continue;
            }
            let it = &mut theirs.items[at];
            it.item.uid = same.item.uid;
            paired.push(same.item.title.clone());
            // What hangs on a text of the item: the comment made at the same
            // moment with the same words, the footnote under the same label.
            for pr in &it.item.prose_refs {
                let Some(theirs_ref) = same.item.prose_refs.iter().find(|x| x.role == pr.role)
                else {
                    continue;
                };
                // Only what one of each side so names: two comments with the
                // same words made at the same moment, or two footnotes under
                // one label, are not told apart, and given one uid they would
                // be merged into one and the other lost.
                if let (Some(list), Some(ours)) = (
                    it.comments.get_mut(&pr.file_id),
                    same.comments.get(&theirs_ref.file_id),
                ) {
                    let said =
                        |c: &skrib_format::CommentFile| (c.created_at.clone(), c.body.clone());
                    let (ou, tu) = (unique(ours.iter().map(said)), unique(list.iter().map(said)));
                    for c in list.iter_mut() {
                        let key = said(c);
                        if !ou.contains(&key) || !tu.contains(&key) {
                            continue;
                        }
                        if let Some(same) = ours.iter().find(|x| said(x) == key) {
                            c.uid = same.uid;
                        }
                    }
                }
                if let (Some(list), Some(ours)) = (
                    it.footnotes.get_mut(&pr.file_id),
                    same.footnotes.get(&theirs_ref.file_id),
                ) {
                    let (ou, tu) = (
                        unique(ours.iter().map(|f| f.label.clone())),
                        unique(list.iter().map(|f| f.label.clone())),
                    );
                    for f in list.iter_mut() {
                        if !ou.contains(&f.label) || !tu.contains(&f.label) {
                            continue;
                        }
                        if let Some(same) = ours.iter().find(|x| x.label == f.label) {
                            f.uid = same.uid;
                        }
                    }
                }
            }
        }
    }
    let template_names = |b: &WorkBundle| unique(b.note_templates.iter().map(|t| name(&t.name)));
    let (mn, on) = (template_names(mine), template_names(other));
    for t in &mut other.note_templates {
        let key = name(&t.name);
        if mn.contains(&key)
            && on.contains(&key)
            && let Some(same) = mine.note_templates.iter().find(|x| name(&x.name) == key)
        {
            t.uid = same.uid;
        }
    }
    let resource_keys = |b: &WorkBundle| {
        unique(b.resources.iter().map(|r| {
            (
                r.file_name.clone(),
                r.content_hash.clone(),
                r.location.clone(),
            )
        }))
    };
    let (mk, ok) = (resource_keys(mine), resource_keys(other));
    for r in &mut other.resources {
        let key = (
            r.file_name.clone(),
            r.content_hash.clone(),
            r.location.clone(),
        );
        if mk.contains(&key)
            && ok.contains(&key)
            && let Some(same) = mine
                .resources
                .iter()
                .find(|x| (&x.file_name, &x.content_hash, &x.location) == (&key.0, &key.1, &key.2))
        {
            let old = r.uid.hyphenated().to_string();
            r.uid = same.uid;
            if let Some(blob) = other.resource_blobs.remove(&old) {
                other
                    .resource_blobs
                    .insert(r.uid.hyphenated().to_string(), blob);
            }
        }
    }
    paired
}
