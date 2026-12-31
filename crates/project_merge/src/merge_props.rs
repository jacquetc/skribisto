// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The laws a merge keeps whatever the two files did, on generated edits of
//! one project.
//!
//! The project has two binders, a folder with scenes under it, a scene in
//! the trash, a footnote, a comment, a picture shown in a text and one worn
//! as a cover, two statuses, a tag that names a template, a stored file an
//! item links to, an item another refers to, and a carried file. Each side
//! then does what a writer does: rewrites, adds, removes, splits and moves
//! paragraphs, and puts back a version from the history; renames, adds,
//! removes, trashes, restores and moves items, across binders too; adds and
//! removes footnotes, comments, pictures, covers, statuses, tags, templates,
//! stored files and references; removes a binder or puts it in the trash;
//! reorders the statuses and the binders; and saves along the way, so that
//! its history holds versions it later left. Every edit leaves the file as
//! the application would: a footnote goes with its reference, a status, a
//! tag, a picture, a stored file or an item with what pointed at it, a trash
//! entry with its row.

use super::tests::{T0, item, project, run, saved, tag, uid};
use super::*;
use crate::plan::{BaseKind, Choice, ConflictKind, Notice, RowClass};
use proptest::prelude::*;
use skrib_format::lineage::state_fingerprint;
use skrib_format::{
    AssetFile, BinderStatusFile, BundledItem, CarriedFile, CommentFile, FootnoteFile,
    NoteTemplateFile, ResourceFile, TrashInfoFile, WorkBundle,
};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

const T1: &str = "2026-08-04T09:00:00+00:00";
const PICTURE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn paragraphs(text: &str) -> Vec<String> {
    text.split("\n\n")
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

fn joined(paragraphs: &[String]) -> String {
    if paragraphs.is_empty() {
        String::new()
    } else {
        format!("{}\n", paragraphs.join("\n\n"))
    }
}

/// The labels `text` cites, as the application writes them.
fn labels_in(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("[^") {
        rest = &rest[at + 2..];
        if let Some(end) = rest.find(']') {
            out.push(rest[..end].to_string());
        }
    }
    out
}

/// A paragraph without its footnote references: a merge may give one a new
/// label.
fn bare(paragraph: &str) -> String {
    let mut out = paragraph.to_string();
    for label in labels_in(paragraph) {
        out = out.replace(&format!("[^{label}]"), "");
    }
    out
}

fn picture(n: u64, hash: &str) -> AssetFile {
    AssetFile {
        file_id: n,
        created_at: T0.into(),
        updated_at: T0.into(),
        content_hash: hash.into(),
        file_name: format!("{}.png", &hash[..4]),
        mime_type: "image/png".into(),
        width: 10,
        height: 10,
        byte_size: 3,
        alt: String::new(),
        path: format!("assets/{hash}.png"),
    }
}

fn status(n: u64, name: &str) -> BinderStatusFile {
    BinderStatusFile {
        file_id: n,
        uid: uid(700 + n as u128),
        created_at: T0.into(),
        updated_at: T0.into(),
        name: name.into(),
        category: common::entities::StatusCategory::Planned,
        details: String::new(),
    }
}

pub(super) fn template(n: u64, name: &str) -> NoteTemplateFile {
    let uid = uid(8000 + n as u128);
    NoteTemplateFile {
        file_id: n,
        uid,
        created_at: T0.into(),
        updated_at: T0.into(),
        name: name.into(),
        starred: false,
        path: skrib_format::slug::note_template_relpath(uid, name),
    }
}

pub(super) fn stored(n: u64, name: &str) -> ResourceFile {
    let uid = uid(8500 + n as u128);
    ResourceFile {
        file_id: n,
        uid,
        created_at: T0.into(),
        updated_at: T0.into(),
        title: name.into(),
        description: String::new(),
        kind: common::entities::ResourceKind::StoredFile,
        location: String::new(),
        file_name: format!("{name}.pdf"),
        mime_type: "application/pdf".into(),
        byte_size: 4,
        content_hash: format!("{:064x}", n),
        width: 0,
        height: 0,
        path: skrib_format::slug::resource_relpath(uid, &format!("{name}.pdf")),
    }
}

fn comment_on(n: u128, body: &str, text: &str, quote: &str) -> Option<CommentFile> {
    let start = text.find(quote)?;
    let anchor = skribisto_model::comment_anchor::capture(
        text,
        text[..start].chars().count(),
        text[..start].chars().count() + quote.chars().count(),
        0,
    );
    Some(CommentFile {
        file_id: 0,
        uid: uid(3000 + n),
        created_at: T1.into(),
        updated_at: T1.into(),
        kind: common::entities::CommentAnchorKind::Range,
        author_name: "A. Writer".into(),
        author_initials: "AW".into(),
        body: body.into(),
        resolved: false,
        orphaned: false,
        orphan_reason: common::entities::CommentOrphanReason::NotOrphaned,
        range_start: anchor.start as u64,
        range_length: anchor.length as u64,
        quote_prefix: anchor.prefix,
        quote_exact: anchor.exact,
        quote_exact_truncated: anchor.exact_truncated,
        quote_suffix: anchor.suffix,
        block_ordinal_hint: 0,
        replies: Vec::new(),
    })
}

fn base() -> WorkBundle {
    let mut b = project();
    b.statuses = vec![status(1, "To do"), status(2, "Done")];
    for i in &mut b.binders[0].items {
        let n = i.item.file_id;
        for text in i.prose.values_mut() {
            *text = format!("B{n}a.\n\nB{n}b.\n\nB{n}c.\n");
        }
    }
    let mut old = item(10, "Old scene", 0, Some("B10a.\n\nB10b.\n"));
    old.item.activated = false;
    b.binders[0].items.push(old);
    b.trash_infos.push(TrashInfoFile {
        file_id: 1,
        created_at: T0.into(),
        updated_at: T0.into(),
        trashed_at: T0.into(),
        origin_binder_id: 1,
        trashed_binder: None,
        trashed_binder_item: Some(10),
    });
    let mut notes = b.binders[0].clone();
    notes.binder.file_id = 2;
    notes.binder.uid = uid(901);
    notes.binder.name = "Notes".into();
    notes.items = vec![
        item(7, "Note A", 0, Some("B7a.\n\nB7b.\n")),
        item(8, "Folder N", 0, None),
        item(9, "Note B", 1, Some("B9a.\n")),
    ];
    b.binders.push(notes);
    b.manifest.binder_order = vec![1, 2];
    // A status worn, a footnote, a comment, a picture shown.
    b.binders[0].items[1].item.status_id = Some(1);
    {
        let scene = &mut b.binders[0].items[2];
        let key = *scene.prose.keys().next().unwrap();
        scene
            .prose
            .insert(key, "B3a.\n\nB3b.[^fn1]\n\nB3c.\n".to_string());
        scene.footnotes.insert(
            key,
            vec![FootnoteFile {
                file_id: 0,
                uid: uid(4001),
                created_at: T0.into(),
                updated_at: T0.into(),
                label: "fn1".into(),
                body: "A note.".into(),
            }],
        );
    }
    {
        let scene = &mut b.binders[0].items[3];
        let key = *scene.prose.keys().next().unwrap();
        let text = scene.prose[&key].clone();
        scene
            .comments
            .insert(key, vec![comment_on(1, "Is it?", &text, "B4a").unwrap()]);
    }
    {
        let scene = &mut b.binders[0].items[4];
        let key = *scene.prose.keys().next().unwrap();
        scene.prose.insert(
            key,
            format!("B5a.\n\n![map](assets/{PICTURE}.png)\n\nB5c.\n"),
        );
    }
    b.assets.push(picture(1, PICTURE));
    b.asset_blobs
        .insert(PICTURE.into(), skrib_format::Blob::Bytes(vec![1, 2, 3]));
    // An item another refers to, a cover, a tag that names a template, a
    // stored file an item links to.
    b.binders[0].items[1].item.reference_ids = vec![4];
    b.binders[0].items[2].item.cover_id = Some(1);
    b.note_templates.push(template(1, "Character"));
    b.note_template_bodies.insert(1, "Name:\n".into());
    b.tags[0].note_template = Some(1);
    let map = stored(1, "Map");
    b.resource_blobs.insert(
        map.uid.hyphenated().to_string(),
        skrib_format::Blob::Bytes(vec![1, 2, 3, 4]),
    );
    b.resources.push(map);
    b.binders[0].items[3].item.resource_ids = vec![1];
    b
}

/// The moment of the save before the common state.
const EARLIER: &str = "2026-08-02T09:00:00+00:00";

/// A project and a copy written of it. Before the copy, every text read
/// otherwise once, and that save is in the history: a version both files
/// held before they parted.
fn start() -> (WorkBundle, WorkBundle) {
    let mut earlier = base();
    for i in earlier.binders.iter_mut().flat_map(|bb| &mut bb.items) {
        let n = i.item.file_id;
        let cited = i.prose.values().any(|t| t.contains("[^"));
        let shows = i.prose.values().any(|t| t.contains("assets/"));
        if !cited && !shows {
            for text in i.prose.values_mut() {
                *text = format!("E{n}a.\n\nE{n}b.\n");
            }
        }
    }
    let mut start = base();
    start.history = saved(earlier, EARLIER).history;
    let mut mine = saved(start, T0);
    let mut other = mine.clone();
    mine.lineage.mark_copied_out("the laptop", T0);
    let as_written = other.clone();
    other.lineage.share(&as_written, "the laptop", T0);
    (mine, other)
}

/// One thing a writer does: which, to what, and how.
type Edit = (u8, u8, u8);

/// One edit of [`edited`]'s, the kinds weighted so that what goes wrong
/// only when both sides touch the same few rows (a footnote each in one
/// text, a folder put in the trash while the other side works under it, a
/// row removed while the other side came to use it) comes up in the cases a
/// default run makes.
fn edit() -> impl Strategy<Value = Edit> {
    let op = prop_oneof![
        4 => 0u8..8,   // paragraphs
        1 => 8u8..10,  // titles
        2 => Just(10), // an item removed
        6 => 11u8..14, // the trash
        2 => 14u8..16, // an item added
        3 => 16u8..18, // an item moved
        1 => Just(18), // the first tag
        6 => 19u8..21, // footnotes
        6 => 21u8..24, // statuses
        1 => Just(24),
        4 => 25u8..27, // pictures
        1 => Just(27), // the carried file
        1 => Just(28), // comments
        1 => Just(29), // the binders' order
        2 => Just(30), // references
        2 => 31u8..33, // tags
        3 => Just(33), // covers
        2 => Just(34), // templates
        2 => 35u8..37, // stored files
        2 => 37u8..39, // binders
        3 => Just(39), // saves along the way
        3 => Just(40), // a version put back
        1 => Just(41), // the build before
    ];
    (op, any::<u8>(), any::<u8>())
}

/// An [`edit`], a comment or a footnote added or removed as often as anything else.
fn note_edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        1 => edit(),
        1 => (prop_oneof![19u8..21, Just(28)], any::<u8>(), any::<u8>()),
    ]
}

/// What a removal of the items `gone` takes with it, as the application
/// does: every reference to them, and their trash entries.
fn forget(b: &mut WorkBundle, gone: &[u64]) {
    for i in b.binders.iter_mut().flat_map(|bb| &mut bb.items) {
        for list in [
            &mut i.item.reference_ids,
            &mut i.item.point_of_view_ids,
            &mut i.item.book_ids,
        ] {
            list.retain(|id| !gone.contains(id));
        }
    }
    for t in &mut b.tags {
        if t.creates_in.is_some_and(|id| gone.contains(&id)) {
            t.creates_in = None;
        }
    }
    b.trash_infos
        .retain(|t| !t.trashed_binder_item.is_some_and(|i| gone.contains(&i)));
}

/// Whether the binder `bi` is in the trash.
fn binder_trashed(b: &WorkBundle, bi: usize) -> bool {
    !b.binders[bi].binder.activated
}

/// The moment of the `n`th save `who` makes before its last.
fn moment(who: u64, n: u64) -> String {
    format!("2026-08-03T1{who}:{:02}:00+00:00", n % 60)
}

fn all(b: &WorkBundle) -> Vec<Uuid> {
    b.binders
        .iter()
        .flat_map(|bb| bb.items.iter().map(|i| i.item.uid))
        .collect()
}

fn locate(b: &WorkBundle, u: Uuid) -> Option<(usize, usize)> {
    b.binders.iter().enumerate().find_map(|(bi, bb)| {
        bb.items
            .iter()
            .position(|i| i.item.uid == u)
            .map(|p| (bi, p))
    })
}

fn subtree(items: &[BundledItem], p: usize) -> usize {
    let indent = items[p].item.indent;
    let mut n = 1;
    while p + n < items.len() && items[p + n].item.indent > indent {
        n += 1;
    }
    n
}

/// Whether the row at `p` stands under a row that is in the trash.
fn under_trash(items: &[BundledItem], p: usize) -> bool {
    let mut indent = items[p].item.indent;
    for i in items[..p].iter().rev() {
        if i.item.indent < indent {
            if !i.item.activated {
                return true;
            }
            indent = i.item.indent;
        }
    }
    false
}

/// What goes with a paragraph that leaves a text: the footnotes it cited.
fn drop_notes(i: &mut BundledItem, gone: &str) {
    let labels = labels_in(gone);
    for notes in i.footnotes.values_mut() {
        notes.retain(|f| !labels.contains(&f.label));
    }
    i.footnotes.retain(|_, notes| !notes.is_empty());
}

/// `base` after `edits`, made on the side `who` (1 or 2: what it adds is its
/// own), saved.
fn edited(base: &WorkBundle, edits: &[Edit], who: u64) -> WorkBundle {
    edited_at(base, edits, who, T1)
}

/// [`edited`], the last save made at `when`.
fn edited_at(base: &WorkBundle, edits: &[Edit], who: u64, when: &str) -> WorkBundle {
    let mut b = base.clone();
    let mut counter = 0u64;
    for (op, x, y) in edits.iter().copied() {
        let (x, y) = (x as usize, y as usize);
        let uids = all(&b);
        if uids.is_empty() {
            break;
        }
        let u = uids[x % uids.len()];
        let (bi, p) = locate(&b, u).unwrap();
        let has_text = !b.binders[bi].items[p].prose.is_empty();
        counter += 1;
        let fresh = format!("W{who}n{counter}.");
        match op {
            0..=7 if has_text => {
                let i = &mut b.binders[bi].items[p];
                let key = *i.prose.keys().next().unwrap();
                let mut ps = paragraphs(&i.prose[&key]);
                match op {
                    0..=2 if !ps.is_empty() => {
                        let k = y % ps.len();
                        let old = std::mem::replace(&mut ps[k], fresh);
                        drop_notes(i, &old);
                    }
                    3 => ps.insert(y % (ps.len() + 1), fresh),
                    4 => ps.push(fresh),
                    5 if ps.len() > 1 => {
                        let old = ps.remove(y % ps.len());
                        drop_notes(i, &old);
                    }
                    6 if !ps.is_empty() => {
                        let k = y % ps.len();
                        let old = std::mem::replace(&mut ps[k], fresh);
                        drop_notes(i, &old);
                        ps.insert(k + 1, format!("W{who}n{counter}b."));
                    }
                    7 if ps.len() > 1 => {
                        let moved = ps.remove(y % ps.len());
                        ps.insert((y / 7) % (ps.len() + 1), moved);
                    }
                    _ => {}
                }
                i.prose.insert(key, joined(&ps));
            }
            8 | 9 => b.binders[bi].items[p].item.title = format!("T{who}-{}", y % 3),
            10 => {
                let n = subtree(&b.binders[bi].items, p);
                let ids: Vec<u64> = b.binders[bi].items[p..p + n]
                    .iter()
                    .map(|i| i.item.file_id)
                    .collect();
                b.binders[bi].items.drain(p..p + n);
                forget(&mut b, &ids);
            }
            11 | 12 => {
                if b.binders[bi].items[p].item.activated && !binder_trashed(&b, bi) {
                    let n = subtree(&b.binders[bi].items, p);
                    let ids: Vec<u64> = b.binders[bi].items[p..p + n]
                        .iter()
                        .map(|i| i.item.file_id)
                        .collect();
                    for i in &mut b.binders[bi].items[p..p + n] {
                        i.item.activated = false;
                    }
                    // One entry for what went in together.
                    b.trash_infos
                        .retain(|t| !t.trashed_binder_item.is_some_and(|i| ids.contains(&i)));
                    let id = ids[0];
                    b.trash_infos.push(TrashInfoFile {
                        file_id: 900 + id,
                        created_at: T1.into(),
                        updated_at: T1.into(),
                        trashed_at: T1.into(),
                        origin_binder_id: b.binders[bi].binder.file_id as i64,
                        trashed_binder: None,
                        trashed_binder_item: Some(id),
                    });
                }
            }
            13 => {
                let id = b.binders[bi].items[p].item.file_id;
                let is_root = b
                    .trash_infos
                    .iter()
                    .any(|t| t.trashed_binder_item == Some(id));
                if is_root && !under_trash(&b.binders[bi].items, p) && !binder_trashed(&b, bi) {
                    let n = subtree(&b.binders[bi].items, p);
                    for i in &mut b.binders[bi].items[p..p + n] {
                        i.item.activated = true;
                    }
                    b.trash_infos.retain(|t| t.trashed_binder_item != Some(id));
                }
            }
            14 | 15 => {
                let trashed = binder_trashed(&b, bi);
                let items = &mut b.binders[bi].items;
                if items[p].item.activated && !under_trash(items, p) && !trashed {
                    let n = 100 * who + counter;
                    let mut new = item(n, &format!("New {who}.{counter}"), 0, Some("x\n"));
                    // Numbers of this side's own: a file never has one twice, though
                    // edited by one side and then by the other.
                    new.item.file_id = 500 + n;
                    let (_, _) = new.prose.pop_first().unwrap();
                    new.item.prose_refs[0].file_id = 5000 + n;
                    new.prose.insert(5000 + n, format!("W{who}n{counter}.\n"));
                    // Under a folder, or after the row and what is under it.
                    let is_folder = items[p].prose.is_empty();
                    if is_folder && y % 2 == 0 {
                        new.item.indent = items[p].item.indent + 1;
                        items.insert(p + 1, new);
                    } else {
                        new.item.indent = items[p].item.indent;
                        let after = p + subtree(items, p);
                        items.insert(after, new);
                    }
                }
            }
            16 | 17 => {
                let n = subtree(&b.binders[bi].items, p);
                let whole = b.binders[bi].items[p..p + n]
                    .iter()
                    .all(|i| i.item.activated);
                let to = y % b.binders.len();
                if whole
                    && !under_trash(&b.binders[bi].items, p)
                    && !binder_trashed(&b, bi)
                    && !binder_trashed(&b, to)
                {
                    let mut block: Vec<BundledItem> = b.binders[bi].items.drain(p..p + n).collect();
                    let from = block[0].item.indent;
                    let items = &mut b.binders[to].items;
                    let (at, indent) = if items.is_empty() || y % 3 == 0 {
                        (items.len(), 0)
                    } else {
                        let q = (y / 3) % items.len();
                        let live = items[q].item.activated && !under_trash(items, q);
                        if !live {
                            (items.len(), 0)
                        } else if items[q].prose.is_empty() && y % 2 == 0 {
                            (q + 1, items[q].item.indent + 1)
                        } else {
                            (q + subtree(items, q), items[q].item.indent)
                        }
                    };
                    for i in &mut block {
                        i.item.indent = i.item.indent - from + indent;
                    }
                    for (k, i) in block.into_iter().enumerate() {
                        items.insert(at + k, i);
                    }
                }
            }
            18 => {
                let tags = &mut b.binders[bi].items[p].item.tag_ids;
                if tags.is_empty() && !b.tags.is_empty() {
                    tags.push(b.tags[0].file_id);
                } else {
                    tags.clear();
                }
            }
            19 | 20 if has_text => {
                // A footnote, under the label the application gives next.
                let highest = b
                    .binders
                    .iter()
                    .flat_map(|bb| &bb.items)
                    .flat_map(|i| i.footnotes.values().flatten())
                    .filter_map(|f| f.label.trim_start_matches("fn").parse::<u64>().ok())
                    .max()
                    .unwrap_or(0);
                let label = format!("fn{}", highest + 1);
                let i = &mut b.binders[bi].items[p];
                let key = *i.prose.keys().next().unwrap();
                let mut ps = paragraphs(&i.prose[&key]);
                if !ps.is_empty() {
                    let k = y % ps.len();
                    if !ps[k].starts_with("![") {
                        ps[k] = format!("{}[^{label}]", ps[k]);
                        i.prose.insert(key, joined(&ps));
                        i.footnotes.entry(key).or_default().push(FootnoteFile {
                            file_id: 0,
                            uid: uid(40_000 + 1000 * who as u128 + counter as u128),
                            created_at: T1.into(),
                            updated_at: T1.into(),
                            label,
                            body: format!("Note {who}.{counter}."),
                        });
                    }
                }
            }
            21 => {
                let wear = match y % 3 {
                    0 => None,
                    k => b.statuses.get(k - 1).map(|s| s.file_id),
                };
                b.binders[bi].items[p].item.status_id = wear;
            }
            22 => {
                if !b.statuses.is_empty() {
                    let gone = b.statuses.remove(y % b.statuses.len()).file_id;
                    for i in b.binders.iter_mut().flat_map(|bb| &mut bb.items) {
                        if i.item.status_id == Some(gone) {
                            i.item.status_id = None;
                        }
                    }
                }
            }
            23 => {
                let n = 10 * who + counter;
                let mut new = status(100 + n, &format!("S{who}-{counter}"));
                new.uid = uid(7000 + 100 * who as u128 + counter as u128);
                b.statuses.push(new);
            }
            24 => b.statuses.reverse(),
            25 if has_text => {
                // A picture the project has, or one of this side's own,
                // shown in this text.
                let hash = match b.assets.first() {
                    Some(first) if y % 2 == 0 => first.content_hash.clone(),
                    _ => {
                        let hash = format!("{:064x}", 0xb000 + 100 * who + counter);
                        b.assets.push(picture(100 * who + counter, &hash));
                        b.asset_blobs
                            .insert(hash.clone(), skrib_format::Blob::Bytes(vec![who as u8]));
                        hash
                    }
                };
                let i = &mut b.binders[bi].items[p];
                let key = *i.prose.keys().next().unwrap();
                let mut ps = paragraphs(&i.prose[&key]);
                ps.push(format!("![p](assets/{hash}.png)"));
                i.prose.insert(key, joined(&ps));
            }
            26 => {
                // The first picture goes, out of every text that shows it.
                if !b.assets.is_empty() {
                    let gone = b.assets.remove(0);
                    let hash = gone.content_hash;
                    b.asset_blobs.remove(&hash);
                    for i in b.binders.iter_mut().flat_map(|bb| &mut bb.items) {
                        if i.item.cover_id == Some(gone.file_id) {
                            i.item.cover_id = None;
                        }
                        for text in i.prose.values_mut() {
                            let ps: Vec<String> = paragraphs(text)
                                .into_iter()
                                .filter(|p| !p.contains(&hash))
                                .collect();
                            if !ps.is_empty() {
                                *text = joined(&ps);
                            } else {
                                *text = "Emptied.\n".to_string();
                            }
                        }
                    }
                }
            }
            27 => {
                if y % 3 == 0 {
                    b.carried.clear();
                } else {
                    b.carried.insert(
                        "pro/plan.ron".into(),
                        CarriedFile::new(format!("(steps: [{who}, {y}])").into_bytes()),
                    );
                }
            }
            28 if has_text => {
                let i = &mut b.binders[bi].items[p];
                let key = *i.prose.keys().next().unwrap();
                let text = i.prose[&key].clone();
                let first = paragraphs(&text).into_iter().next().unwrap_or_default();
                let quote: String = bare(&first).chars().take(4).collect();
                if !quote.is_empty()
                    && !first.starts_with("![")
                    && let Some(c) = comment_on(
                        100 * who as u128 + counter as u128,
                        &format!("Comment {who}.{counter}"),
                        &text,
                        &quote,
                    )
                {
                    i.comments.entry(key).or_default().push(c);
                }
            }
            29 => {
                b.binders.reverse();
                b.manifest.binder_order.reverse();
            }
            30 => {
                // A reference to another item, or none any more.
                let target = uids[y % uids.len()];
                let to = b
                    .binders
                    .iter()
                    .flat_map(|bb| &bb.items)
                    .find(|i| i.item.uid == target)
                    .map(|i| i.item.file_id);
                let refs = &mut b.binders[bi].items[p].item.reference_ids;
                match to {
                    Some(to) if target != u && !refs.contains(&to) => refs.push(to),
                    _ => refs.clear(),
                }
            }
            31 => {
                // A tag goes, from everything that wore it.
                if !b.tags.is_empty() {
                    let gone = b.tags.remove(y % b.tags.len()).file_id;
                    b.manifest.work.tag_ids.retain(|t| *t != gone);
                    for i in b.binders.iter_mut().flat_map(|bb| &mut bb.items) {
                        i.item.tag_ids.retain(|t| *t != gone);
                    }
                }
            }
            32 => {
                // A tag of this side's own, under a name both sides may give,
                // worn by this item.
                let id = 300 + 10 * who + counter;
                let mut new = tag(id, &format!("Shared {}", y % 2));
                new.uid = uid(7500 + 100 * who as u128 + counter as u128);
                if !b.tags.iter().any(|t| t.name == new.name) {
                    b.manifest.work.tag_ids.push(id);
                    b.tags.push(new);
                    b.binders[bi].items[p].item.tag_ids.push(id);
                }
            }
            33 => {
                // A cover, or none.
                b.binders[bi].items[p].item.cover_id = if y % 2 == 0 && !b.assets.is_empty() {
                    Some(b.assets[(y / 2) % b.assets.len()].file_id)
                } else {
                    None
                };
            }
            34 => {
                if y % 2 == 0 {
                    // A template of this side's own, named by the first tag.
                    let id = 200 + 10 * who + counter;
                    let mut new = template(id, &format!("Template {who}.{counter}"));
                    new.uid = uid(8100 + 100 * who as u128 + counter as u128);
                    new.path = skrib_format::slug::note_template_relpath(new.uid, &new.name);
                    b.note_template_bodies
                        .insert(id, format!("Made by {who}.\n"));
                    b.note_templates.push(new);
                    if let Some(t) = b.tags.first_mut() {
                        t.note_template = Some(id);
                    }
                } else if !b.note_templates.is_empty() {
                    let gone = b.note_templates.remove(0).file_id;
                    b.note_template_bodies.remove(&gone);
                    for t in &mut b.tags {
                        if t.note_template == Some(gone) {
                            t.note_template = None;
                        }
                    }
                }
            }
            35 => {
                // A stored file of this side's own, linked from this item.
                let id = 600 + 10 * who + counter;
                let mut new = stored(id, &format!("File {who}.{counter}"));
                new.uid = uid(8600 + 100 * who as u128 + counter as u128);
                new.path = skrib_format::slug::resource_relpath(new.uid, &new.file_name);
                b.resource_blobs.insert(
                    new.uid.hyphenated().to_string(),
                    skrib_format::Blob::Bytes(vec![who as u8]),
                );
                b.resources.push(new);
                b.binders[bi].items[p].item.resource_ids.push(id);
            }
            36 => {
                if !b.resources.is_empty() {
                    let gone = b.resources.remove(y % b.resources.len());
                    b.resource_blobs.remove(&gone.uid.hyphenated().to_string());
                    for i in b.binders.iter_mut().flat_map(|bb| &mut bb.items) {
                        i.item.resource_ids.retain(|r| *r != gone.file_id);
                    }
                }
            }
            37 => {
                // A binder goes, with everything in it.
                if b.binders.len() > 1 {
                    let gone = b.binders.remove(y % b.binders.len());
                    let ids: Vec<u64> = gone.items.iter().map(|i| i.item.file_id).collect();
                    forget(&mut b, &ids);
                    b.trash_infos
                        .retain(|t| t.trashed_binder != Some(gone.binder.file_id));
                }
            }
            38 => {
                // A binder goes to the trash, or comes out of it.
                let binder = &mut b.binders[bi];
                let id = binder.binder.file_id;
                if binder.binder.activated {
                    binder.binder.activated = false;
                    let ids: Vec<u64> = binder.items.iter().map(|i| i.item.file_id).collect();
                    for i in &mut binder.items {
                        i.item.activated = false;
                    }
                    b.trash_infos
                        .retain(|t| !t.trashed_binder_item.is_some_and(|i| ids.contains(&i)));
                    b.trash_infos.push(TrashInfoFile {
                        file_id: 950 + id,
                        created_at: T1.into(),
                        updated_at: T1.into(),
                        trashed_at: T1.into(),
                        origin_binder_id: id as i64,
                        trashed_binder: Some(id),
                        trashed_binder_item: None,
                    });
                } else if b
                    .trash_infos
                    .iter()
                    .any(|t| t.trashed_binder == Some(id) && t.trashed_binder_item.is_none())
                {
                    binder.binder.activated = true;
                    for i in &mut binder.items {
                        i.item.activated = true;
                    }
                    b.trash_infos.retain(|t| t.trashed_binder != Some(id));
                }
            }
            39 => {
                // A save along the way: what was written so far is in the
                // history, at a moment of this side's own.
                b = saved(b, &moment(who, counter));
            }
            41 => {
                // Saved last by the build before this one.
                b.manifest.format_version = skrib_format::FORMAT_VERSION - 1;
            }
            40 if has_text => {
                // A version of this text put back from the history, when
                // what it cites and shows is still there.
                let i = &b.binders[bi].items[p];
                let key = *i.prose.keys().next().unwrap();
                let versions: Vec<&String> = b
                    .history
                    .entries
                    .iter()
                    .filter(|e| e.item_uid == u && !e.another_line)
                    .filter_map(|e| b.history.blobs.get(&e.hash))
                    .collect();
                if !versions.is_empty() {
                    let text = versions[y % versions.len()].clone();
                    let notes: BTreeSet<&str> = i
                        .footnotes
                        .get(&key)
                        .into_iter()
                        .flatten()
                        .map(|f| f.label.as_str())
                        .collect();
                    let shown = super::pictures_in(&text)
                        .all(|hash| b.assets.iter().any(|a| a.content_hash == hash));
                    if shown && labels_in(&text).iter().all(|l| notes.contains(l.as_str())) {
                        b.binders[bi].items[p].prose.insert(key, text);
                    }
                }
            }
            _ => {}
        }
    }
    // What a save writes: an item's text file is named after it, in the
    // folder of its binder.
    for (index, binder) in b.binders.iter_mut().enumerate() {
        let dir = skrib_format::binder_dir_name(index, &binder.binder.name);
        for i in &mut binder.items {
            let (uid, title) = (i.item.uid, i.item.title.clone());
            for r in &mut i.item.prose_refs {
                r.path = skrib_format::prose_relpath(
                    &dir,
                    &skrib_format::prose_file_name(uid, &title, &r.role).unwrap(),
                );
            }
        }
    }
    b.manifest.binder_order = b.binders.iter().map(|bb| bb.binder.file_id).collect();
    saved(b, when)
}

/// One item as a file holds it, with where it stands.
#[derive(Debug, Clone, PartialEq)]
struct Held {
    title: String,
    text: Option<String>,
    tags: BTreeSet<u64>,
    status: Option<u64>,
    live: bool,
    binder: Uuid,
    parent: Option<Uuid>,
    children: BTreeSet<Uuid>,
    whole: BundledItem,
}

fn held(b: &WorkBundle) -> BTreeMap<Uuid, Held> {
    let mut out: BTreeMap<Uuid, Held> = BTreeMap::new();
    for bb in &b.binders {
        let mut open: Vec<(i64, Uuid)> = Vec::new();
        for i in &bb.items {
            while open.last().is_some_and(|o| o.0 >= i.item.indent) {
                open.pop();
            }
            let parent = open.last().map(|o| o.1);
            if let Some(parent) = parent {
                out.get_mut(&parent).unwrap().children.insert(i.item.uid);
            }
            open.push((i.item.indent, i.item.uid));
            let mut whole = i.clone();
            // Not what the item is: its numbers, and where it stands.
            whole.item.file_id = 0;
            whole.item.indent = 0;
            whole.item.tag_ids.clear();
            whole.item.status_id = None;
            for r in &mut whole.item.prose_refs {
                r.path.clear();
            }
            out.insert(
                i.item.uid,
                Held {
                    title: i.item.title.clone(),
                    text: i.prose.values().next().cloned(),
                    tags: i.item.tag_ids.iter().copied().collect(),
                    status: i.item.status_id,
                    live: i.item.activated,
                    binder: bb.binder.uid,
                    parent,
                    children: BTreeSet::new(),
                    whole,
                },
            );
        }
    }
    out
}

/// What a project holds, whatever the order of its items.
fn contents(b: &WorkBundle) -> BTreeMap<Uuid, (String, Option<String>, usize, bool)> {
    held(b)
        .into_iter()
        .map(|(id, h)| (id, (h.title, h.text, h.tags.len(), h.live)))
        .collect()
}

/// The answers that take the defaults, and `text` for every text.
fn answered(mine: &WorkBundle, other: &WorkBundle, text: Choice) -> Merged {
    let asked = run(mine, other, &[]);
    let answers: Vec<(String, Choice)> = asked
        .plan
        .conflicts()
        .map(|(_, c)| {
            let answer = if c.kind == ConflictKind::Text {
                text
            } else {
                c.default.unwrap_or(Choice::Mine)
            };
            (c.key.clone(), answer)
        })
        .collect();
    let answers: Vec<(&str, Choice)> = answers.iter().map(|(k, c)| (k.as_str(), *c)).collect();
    let merged = run(mine, other, &answers);
    // The questions are the ones the writer was shown: an answer raises no
    // new one, and takes none away.
    let seen: BTreeSet<&str> = answers.iter().map(|(k, _)| *k).collect();
    let now: BTreeSet<&str> = merged
        .plan
        .conflicts()
        .map(|(_, c)| c.key.as_str())
        .collect();
    assert_eq!(now, seen, "the questions changed with the answers");
    assert_eq!(merged.plan.fingerprint, asked.plan.fingerprint);
    merged
}

/// One reference an item holds, named so that two files can be compared: a
/// status, a stored file or an item by its uid, a tag by its name (a tag made
/// on both sides under one name is one tag), a picture by its hash.
type Worn = (&'static str, String);

/// The references each item of `b` holds, by the item's uid.
fn worn(b: &WorkBundle) -> BTreeMap<Uuid, BTreeSet<Worn>> {
    let status: BTreeMap<u64, String> = b
        .statuses
        .iter()
        .map(|s| (s.file_id, s.uid.to_string()))
        .collect();
    let tag: BTreeMap<u64, String> = b
        .tags
        .iter()
        .map(|t| (t.file_id, t.name.to_lowercase()))
        .collect();
    let picture: BTreeMap<u64, String> = b
        .assets
        .iter()
        .map(|a| (a.file_id, a.content_hash.clone()))
        .collect();
    let resource: BTreeMap<u64, String> = b
        .resources
        .iter()
        .map(|r| (r.file_id, r.uid.to_string()))
        .collect();
    let item: BTreeMap<u64, String> = b
        .binders
        .iter()
        .flat_map(|bb| &bb.items)
        .map(|i| (i.item.file_id, i.item.uid.to_string()))
        .collect();
    let name = |map: &BTreeMap<u64, String>, id: &u64| {
        map.get(id).cloned().unwrap_or_else(|| format!("#{id}"))
    };
    b.binders
        .iter()
        .flat_map(|bb| &bb.items)
        .map(|i| {
            let it = &i.item;
            let mut out: BTreeSet<Worn> = BTreeSet::new();
            out.extend(it.status_id.iter().map(|id| ("status", name(&status, id))));
            out.extend(it.cover_id.iter().map(|id| ("picture", name(&picture, id))));
            out.extend(it.tag_ids.iter().map(|id| ("tag", name(&tag, id))));
            out.extend(
                it.resource_ids
                    .iter()
                    .map(|id| ("resource", name(&resource, id))),
            );
            out.extend(it.reference_ids.iter().map(|id| ("item", name(&item, id))));
            (it.uid, out)
        })
        .collect()
}

/// Whether `b` still has the row `r` names.
fn has_row(b: &WorkBundle, r: &Worn) -> bool {
    let (kind, id) = (r.0, r.1.as_str());
    match kind {
        "status" => b.statuses.iter().any(|s| s.uid.to_string() == id),
        "picture" => b.assets.iter().any(|a| a.content_hash == id),
        "tag" => b.tags.iter().any(|t| t.name.to_lowercase() == id),
        "resource" => b.resources.iter().any(|x| x.uid.to_string() == id),
        _ => b
            .binders
            .iter()
            .flat_map(|bb| &bb.items)
            .any(|i| i.item.uid.to_string() == id),
    }
}

/// What a conflict about removing the row `r` is called: its kind, and the
/// row's name as the plan shows it.
fn removal_asked(merged: &Merged, sides: [&WorkBundle; 2], r: &Worn) -> bool {
    let named: BTreeSet<String> = sides
        .iter()
        .flat_map(|b| -> Vec<String> {
            match r.0 {
                "status" => b
                    .statuses
                    .iter()
                    .filter(|s| s.uid.to_string() == r.1)
                    .map(|s| s.name.clone())
                    .collect(),
                "picture" => b
                    .assets
                    .iter()
                    .filter(|a| a.content_hash == r.1)
                    .map(|a| a.file_name.clone())
                    .collect(),
                "tag" => b
                    .tags
                    .iter()
                    .filter(|t| t.name.to_lowercase() == r.1)
                    .map(|t| t.name.clone())
                    .collect(),
                "resource" => b
                    .resources
                    .iter()
                    .filter(|x| x.uid.to_string() == r.1)
                    .map(|x| x.title.clone())
                    .collect(),
                _ => b
                    .binders
                    .iter()
                    .flat_map(|bb| &bb.items)
                    .filter(|i| i.item.uid.to_string() == r.1)
                    .map(|i| i.item.title.clone())
                    .collect(),
            }
        })
        .collect();
    merged
        .plan
        .conflicts()
        .any(|(_, c)| c.kind == ConflictKind::RemovedVsChanged && named.contains(&c.what))
}

/// No reference is lost without the writer being told: a reference an item
/// holds in one file, which neither file took off since the common state
/// (`was`) and no question about the item settled, is in the merged item,
/// or the row it points at is gone and the plan says the item lost it. A
/// reference one side put on since is lost only with the row, and only when
/// the writer was asked about removing that row.
fn references_kept_or_told(
    merged: &Merged,
    was: Option<&WorkBundle>,
    mine: &WorkBundle,
    other: &WorkBundle,
) -> Result<(), TestCaseError> {
    let b = &merged.bundle;
    let now = worn(b);
    let (wa, wb) = (worn(mine), worn(other));
    let wbase = was.map(worn);
    let empty = BTreeSet::new();
    // Items paired by title take the project's uids: a reference the copy
    // held to one of them names it by the uid it had there.
    let paired = merged
        .plan
        .notices
        .iter()
        .any(|n| matches!(n, Notice::PairedByTitle { .. }));
    for i in b.binders.iter().flat_map(|bb| &bb.items) {
        let u = i.item.uid;
        let held = now.get(&u).unwrap_or(&empty);
        let prefix = format!("item/{}/", u.hyphenated());
        let item_asked = merged
            .plan
            .conflicts()
            .any(|(_, c)| c.key.starts_with(&prefix) && c.kind != ConflictKind::RemovedVsChanged);
        for (side, there) in [(&wa, &wb), (&wb, &wa)] {
            for r in side.get(&u).into_iter().flatten() {
                if held.contains(r) || item_asked || (paired && r.0 == "item") {
                    continue;
                }
                let base_held = wbase
                    .as_ref()
                    .and_then(|w| w.get(&u))
                    .is_some_and(|w| w.contains(r));
                let taken_off = base_held
                    && [side, there]
                        .into_iter()
                        .any(|w| w.get(&u).is_some_and(|w| !w.contains(r)));
                if taken_off {
                    continue;
                }
                prop_assert!(
                    !has_row(b, r),
                    "{} lost {r:?}, which is still in the project",
                    i.item.title
                );
                prop_assert!(
                    merged.plan.notices.iter().any(
                        |n| matches!(n, Notice::ReferenceDropped { item } if *item == i.item.title)
                    ),
                    "{} lost {r:?} and nobody was told",
                    i.item.title
                );
                if !base_held {
                    prop_assert!(
                        removal_asked(merged, [mine, other], r),
                        "{} lost {r:?}, which one side put on, without a question",
                        i.item.title
                    );
                }
            }
        }
    }
    Ok(())
}

/// An answer to remove a row is followed: the row is not in the merged
/// project. A picture a merged text shows is the one exception: it stays.
fn removals_followed(merged: &Merged) -> Result<(), TestCaseError> {
    let b = &merged.bundle;
    let shown: BTreeSet<&str> = b
        .binders
        .iter()
        .flat_map(|bb| &bb.items)
        .flat_map(|i| i.prose.values())
        .flat_map(|t| super::pictures_in(t))
        .collect();
    for (_, c) in merged.plan.conflicts() {
        if c.kind != ConflictKind::RemovedVsChanged || c.chosen.is_none() || c.chosen == c.default {
            continue;
        }
        let parts: Vec<&str> = c.key.split('/').collect();
        let [kind, id, "removed"] = parts.as_slice() else {
            continue;
        };
        let still = match *kind {
            "item" => b
                .binders
                .iter()
                .flat_map(|bb| &bb.items)
                .any(|i| i.item.uid.hyphenated().to_string() == *id),
            "status" => b.statuses.iter().any(|s| s.name == c.what),
            "tag" => b.tags.iter().any(|t| t.name == c.what),
            "asset" => b.assets.iter().any(|a| a.content_hash == *id) && !shown.contains(id),
            "resource" => b
                .resources
                .iter()
                .any(|r| r.title == c.what || r.file_name == c.what),
            "template" => b.note_templates.iter().any(|t| t.name == c.what),
            // The one binder left, holding what the answers keep: with it
            // gone, they would have nowhere to stand.
            "binder" => {
                b.binders.iter().any(|bb| bb.binder.name == c.what)
                    && !(b.binders.len() == 1 && !b.binders[0].items.is_empty())
            }
            _ => false,
        };
        prop_assert!(!still, "{} was answered to go and is still there", c.key);
    }
    Ok(())
}

/// Every comment, reply and footnote of `b`, on a text or detached, by its identity.
fn notes_of(b: &WorkBundle) -> BTreeSet<String> {
    let comments = crate::notes::rows::<CommentFile>(b).map(|(_, c)| c.uid);
    let footnotes = crate::notes::rows::<FootnoteFile>(b).map(|(_, f)| f.uid);
    let replies = replies_of(b).into_iter();
    comments
        .map(|uid| format!("comment/{uid}"))
        .chain(footnotes.map(|uid| format!("footnote/{uid}")))
        .chain(replies.map(|(comment, reply)| format!("reply/{comment}/{reply}")))
        .collect()
}

/// What every merged project is, whatever was merged: a file the application
/// reads, in which nothing points at nothing, nothing lost a reference
/// unasked or untold, and every answer to remove a row was followed. `was`
/// is the state both files left, when there is one.
fn sound(
    merged: &Merged,
    was: Option<&WorkBundle>,
    mine: &WorkBundle,
    other: &WorkBundle,
) -> Result<(), TestCaseError> {
    let b = &merged.bundle;
    // Written by this build, in its own format, whatever wrote the two.
    prop_assert_eq!(b.manifest.format_version, skrib_format::FORMAT_VERSION);
    prop_assert_eq!(b.manifest.format_min_read_version, None);
    let items: Vec<&BundledItem> = b.binders.iter().flat_map(|bb| &bb.items).collect();
    // Every item once, under one number and one path.
    let uids: BTreeSet<Uuid> = items.iter().map(|i| i.item.uid).collect();
    prop_assert_eq!(uids.len(), items.len(), "an item twice");
    let numbers: BTreeSet<u64> = items.iter().map(|i| i.item.file_id).collect();
    prop_assert_eq!(numbers.len(), items.len(), "a number twice");
    let paths: Vec<&String> = items
        .iter()
        .flat_map(|i| i.item.prose_refs.iter().map(|r| &r.path))
        .collect();
    prop_assert_eq!(
        paths.iter().collect::<BTreeSet<_>>().len(),
        paths.len(),
        "a path twice"
    );
    // Every picture a text shows is there, with its bytes. (What an item
    // wears or points at is held to its row by the merge's last step, which
    // drops a reference to a row that is gone: whether that was told is
    // `references_kept_or_told`'s question.)
    references_kept_or_told(merged, was, mine, other)?;
    removals_followed(merged)?;
    let pictures: BTreeSet<&str> = b.assets.iter().map(|a| a.content_hash.as_str()).collect();
    for i in &items {
        for (key, text) in &i.prose {
            for hash in super::pictures_in(text) {
                prop_assert!(
                    pictures.contains(hash),
                    "{} shows a picture that is gone",
                    i.item.title
                );
                prop_assert!(b.asset_blobs.contains_key(hash), "a picture with no bytes");
            }
            // One footnote a label, and one for every reference.
            let notes: Vec<&str> = i
                .footnotes
                .get(key)
                .into_iter()
                .flatten()
                .map(|f| f.label.as_str())
                .collect();
            prop_assert_eq!(
                notes.iter().collect::<BTreeSet<_>>().len(),
                notes.len(),
                "two footnotes under one label in {}",
                &i.item.title
            );
            for label in labels_in(text) {
                prop_assert!(
                    notes.contains(&label.as_str()),
                    "{} cites [^{}], which has no footnote",
                    i.item.title,
                    label
                );
            }
        }
    }
    // The trash is whole: every row in it under an entry, none out of it
    // under one that is in.
    let roots: BTreeSet<u64> = b
        .trash_infos
        .iter()
        .filter_map(|t| t.trashed_binder_item)
        .collect();
    for root in &roots {
        prop_assert!(numbers.contains(root), "a trash entry for no item");
    }
    let trashed_binders: BTreeSet<u64> = b
        .trash_infos
        .iter()
        .filter(|t| t.trashed_binder_item.is_none())
        .filter_map(|t| t.trashed_binder)
        .collect();
    for bb in &b.binders {
        prop_assert_eq!(
            !bb.binder.activated,
            trashed_binders.contains(&bb.binder.file_id),
            "binder {} is in the trash under no entry, or out of it under one",
            &bb.binder.name
        );
        let whole = trashed_binders.contains(&bb.binder.file_id);
        let mut open: Vec<(i64, bool, bool)> = Vec::new();
        for i in &bb.items {
            while open.last().is_some_and(|o| o.0 >= i.item.indent) {
                open.pop();
            }
            let above = open.last().copied();
            prop_assert!(
                !(whole && i.item.activated),
                "{} is out of the trash in a binder that is in it",
                i.item.title
            );
            let covered = whole || roots.contains(&i.item.file_id) || above.is_some_and(|a| a.2);
            prop_assert!(
                i.item.activated || covered,
                "{} is in the trash under no entry",
                i.item.title
            );
            prop_assert!(
                !(i.item.activated && above.is_some_and(|a| !a.1)),
                "{} is out of the trash under a row that is in it",
                i.item.title
            );
            prop_assert!(!(i.item.activated && roots.contains(&i.item.file_id)));
            open.push((i.item.indent, i.item.activated, covered));
        }
    }
    // It is written, and read back as it was merged.
    if merged.plan.unanswered().is_empty() {
        let mut sealed = merged.clone();
        let when = chrono::DateTime::parse_from_rfc3339("2026-08-09T09:00:00+00:00")
            .unwrap()
            .with_timezone(&chrono::Utc);
        crate::seal(&mut sealed, mine, other, when);
        let dir = tempfile::tempdir().unwrap();
        let path = dir
            .path()
            .join("merged.skrib")
            .to_string_lossy()
            .into_owned();
        skrib_format::write_bundle(&path, skrib_format::SkribShape::ZipFile, &sealed.bundle)
            .map_err(|e| TestCaseError::fail(format!("the merged project is not written: {e}")))?;
        let back = skrib_format::read_bundle(&path)
            .map_err(|e| TestCaseError::fail(format!("the merged project is not read: {e}")))?;
        prop_assert_eq!(
            state_fingerprint(&back),
            state_fingerprint(&sealed.bundle),
            "read back as another state"
        );
    }
    Ok(())
}

/// The paragraphs `side` holds in the item `id` that the common state did
/// not: what it wrote.
fn written(side: &Held, was: Option<&Held>) -> Vec<String> {
    let old: BTreeSet<String> = was
        .and_then(|w| w.text.as_deref())
        .map(|t| paragraphs(t).iter().map(|p| bare(p)).collect())
        .unwrap_or_default();
    side.text
        .as_deref()
        .map(paragraphs)
        .unwrap_or_default()
        .into_iter()
        .map(|p| bare(&p))
        .filter(|p| !old.contains(p))
        .collect()
}

/// Edits on the first items of the first binder only, of the kinds two
/// sides collide on: the same text rewritten, a footnote taken out with its
/// paragraph, an item put in the trash, taken out of it, removed, moved or
/// given a new item under it.
fn close_edit() -> impl Strategy<Value = Edit> {
    let op = prop_oneof![
        4 => 0u8..8,
        3 => Just(10),
        4 => Just(11),
        4 => Just(13),
        2 => Just(14),
        2 => Just(16),
        3 => 19u8..21,
        1 => 21u8..23,
        1 => Just(26),
        1 => Just(30),
        1 => Just(33),
        1 => Just(38),
        1 => Just(39),
        1 => Just(40),
    ];
    (op, 0u8..5, any::<u8>())
}

/// Nothing either file wrote is lost without a conflict saying so, and what
/// only one side did is done.
fn nothing_lost(mine_edits: &[Edit], other_edits: &[Edit]) -> Result<(), TestCaseError> {
    let (mine, other) = start();
    let was = held(&mine);
    let (a, b) = (edited(&mine, mine_edits, 1), edited(&other, other_edits, 2));
    let (ha, hb) = (held(&a), held(&b));

    // Both kept for every text: not one paragraph either side wrote is
    // missing from the item it was written in.
    let both = answered(&a, &b, Choice::Both);
    prop_assert!(both.plan.unanswered().is_empty());
    sound(&both, Some(&mine), &a, &b)?;
    let now = held(&both.bundle);
    for side in [&ha, &hb] {
        for (id, h) in side {
            let wrote = written(h, was.get(id));
            if wrote.is_empty() {
                continue;
            }
            let Some(merged) = now.get(id) else {
                return Err(TestCaseError::fail(format!(
                    "{} ({id}), which one side wrote in, is gone",
                    h.title
                )));
            };
            let has: BTreeSet<String> = merged
                .text
                .as_deref()
                .map(paragraphs)
                .unwrap_or_default()
                .iter()
                .map(|p| bare(p))
                .collect();
            for p in wrote {
                prop_assert!(has.contains(&p), "{p:?} of {} is lost", h.title);
            }
        }
    }

    // One side kept for every text: what is missing is the other side's,
    // in a text that was asked about, and it is in what the merge sets
    // aside for the history.
    for (answer, loser) in [(Choice::Mine, &hb), (Choice::Other, &ha)] {
        let one = answered(&a, &b, answer);
        sound(&one, Some(&mine), &a, &b)?;
        let now = held(&one.bundle);
        let asked: BTreeSet<String> = one
            .plan
            .conflicts()
            .filter(|(_, c)| c.kind == ConflictKind::Text)
            .map(|(_, c)| c.key.clone())
            .collect();
        for (side, losing) in [
            (&ha, std::ptr::eq(loser, &ha)),
            (&hb, std::ptr::eq(loser, &hb)),
        ] {
            for (id, h) in side {
                let wrote = written(h, was.get(id));
                if wrote.is_empty() {
                    continue;
                }
                let Some(merged) = now.get(id) else {
                    return Err(TestCaseError::fail(format!(
                        "{} ({id}), which one side wrote in, is gone",
                        h.title
                    )));
                };
                let has: BTreeSet<String> = merged
                    .text
                    .as_deref()
                    .map(paragraphs)
                    .unwrap_or_default()
                    .iter()
                    .map(|p| bare(p))
                    .collect();
                let key = format!("text/{}/SceneText", id.hyphenated());
                let set_aside: BTreeSet<String> = one
                    .left_out
                    .iter()
                    .filter(|l| l.item_uid == *id)
                    .flat_map(|l| paragraphs(&l.text))
                    .map(|p| bare(&p))
                    .collect();
                for p in wrote {
                    if has.contains(&p) {
                        continue;
                    }
                    prop_assert!(
                        losing && asked.contains(&key),
                        "{p:?} of {} is lost and nothing asked about it",
                        h.title
                    );
                    prop_assert!(set_aside.contains(&p), "{p:?} is in no history");
                }
            }
        }
    }

    // What only one side did to an item is done.
    let merged = answered(&a, &b, Choice::Both);
    // Unless the two came to one state since they parted, both making the same
    // changes: no file holds that state, so whether a side that reads as it did at the
    // parting did nothing, or undid a change both had made, is unknown. What differs
    // is then asked, and nothing one side has out of the trash goes by itself.
    let unknown_since = merged.plan.base != BaseKind::Snapshot;
    let now = held(&merged.bundle);
    // An item that went into the trash with what it stands in, or came out
    // of it, is named by a notice: only that item, never the rest.
    let carried = |title: &str| {
        merged.plan.notices.iter().any(|n| match n {
            Notice::TrashedWith { item } | Notice::OutOfTrash { item } => item == title,
            _ => false,
        })
    };
    for (id, m) in &now {
        let (Some(x), Some(y), Some(w)) = (ha.get(id), hb.get(id), was.get(id)) else {
            continue;
        };
        prop_assert!(m.title == x.title || m.title == y.title);
        if unknown_since {
            let key = format!("item/{}/title", id.hyphenated());
            prop_assert_eq!(
                x.title != y.title,
                merged.plan.conflicts().any(|(_, c)| c.key == key),
                "the title of {}",
                &m.title
            );
        } else if x.title == w.title {
            prop_assert_eq!(&m.title, &y.title);
        } else if y.title == w.title {
            prop_assert_eq!(&m.title, &x.title);
        }
        // A tag is worn when one put it on and neither took it off; and when one
        // still wears it that may have put it on again.
        let worn = !m.tags.is_empty();
        let expected = match (w.tags.is_empty(), x.tags.is_empty(), y.tags.is_empty()) {
            (_, a, b) if unknown_since => !(a && b),
            (true, a, b) => !(a && b),
            (false, a, b) => !(a || b),
        };
        prop_assert_eq!(worn, expected, "the tag of {}", &m.title);
        if x.live && y.live && !carried(&m.title) {
            prop_assert!(m.live, "{} went to the trash by itself", m.title);
        }
    }

    // An item one side removed is back exactly when the other changed
    // it since: that is asked, and the answer the defaults give keeps
    // it. Put in the trash is no such change (both wanted it out of
    // sight); taken out of it, moved, written in, given a new item
    // under it, or newly pointed at by another item is.
    let (wa, wb, wwas) = (worn(&a), worn(&b), worn(&mine));
    for (side, across, worn_across) in [(&ha, &hb, &wb), (&hb, &ha, &wa)] {
        for (id, w) in &was {
            if side.contains_key(id) {
                continue;
            }
            let Some(there) = across.get(id) else {
                continue;
            };
            let mut a_item = there.whole.clone();
            a_item.item.activated = w.whole.item.activated;
            let pointed_at = worn_across.iter().any(|(u, refs)| {
                refs.contains(&("item", id.to_string()))
                    && !wwas
                        .get(u)
                        .is_some_and(|r| r.contains(&("item", id.to_string())))
            });
            let changed = a_item != w.whole
                || (&there.tags, there.status) != (&w.tags, w.status)
                || (there.binder, there.parent) != (w.binder, w.parent)
                || there.children.iter().any(|c| !was.contains_key(c))
                || (there.live && !w.live)
                || pointed_at
                || (unknown_since && there.live);
            if changed {
                prop_assert!(
                    now.contains_key(id),
                    "{}, changed on one side, was removed unasked",
                    w.title
                );
                let key = format!("item/{}/removed", id.hyphenated());
                prop_assert!(
                    merged.plan.conflicts().any(|(_, c)| c.key == key),
                    "{}, removed on one side and changed on the other, was not asked about",
                    w.title
                );
            } else {
                prop_assert!(!now.contains_key(id), "{} was removed and is back", w.title);
            }
        }
    }
    Ok(())
}

/// Whatever is answered, no answer raises or takes away a question, and the
/// merged project is sound.
fn answers_hold(
    mine_edits: &[Edit],
    other_edits: &[Edit],
    picks: &[u8],
    no_base: bool,
) -> Result<(), TestCaseError> {
    let (mine, other) = start();
    let (mut a, mut b) = (edited(&mine, mine_edits, 1), edited(&other, other_edits, 2));
    if no_base {
        for file in [&mut a, &mut b] {
            file.lineage = Default::default();
            file.history = Default::default();
        }
    }
    let asked = run(&a, &b, &[]);
    let answers: Vec<(String, Choice)> = asked
        .plan
        .conflicts()
        .enumerate()
        .map(|(n, (_, c))| {
            let pick = picks[n % picks.len()] as usize;
            (c.key.clone(), c.allowed[pick % c.allowed.len()])
        })
        .collect();
    let given: Vec<(&str, Choice)> = answers.iter().map(|(k, c)| (k.as_str(), *c)).collect();
    let merged = run(&a, &b, &given);
    prop_assert_eq!(&merged.plan.fingerprint, &asked.plan.fingerprint);
    let shown: BTreeSet<&str> = given.iter().map(|(k, _)| *k).collect();
    for (_, c) in merged.plan.conflicts() {
        prop_assert!(shown.contains(c.key.as_str()), "{} was never shown", c.key);
        prop_assert!(c.chosen.is_some(), "{} is answered and still open", c.key);
    }
    // And an answer takes no question away.
    let now: BTreeSet<&str> = merged
        .plan
        .conflicts()
        .map(|(_, c)| c.key.as_str())
        .collect();
    prop_assert_eq!(now, shown, "the questions changed with the answers");
    // Whatever was answered, the merged project is one the application
    // reads, with nothing pointing at nothing.
    sound(&merged, (!no_base).then_some(&mine), &a, &b)?;
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// One side puts a whole binder in the trash; the other works in it
    /// (rewrites the scene the trash was put on, and whatever else). With
    /// the answers a merge suggests, nothing the other side touched there
    /// leaves the book; answered to put the binder in the trash, nothing in
    /// it stays out.
    #[test]
    fn a_binder_put_in_the_trash_takes_nothing_the_other_side_touched_unasked(
        at in any::<u8>(),
        more in prop::collection::vec(edit(), 0..6),
        trash_in_mine in any::<bool>(),
    ) {
        let (mine, other) = start();
        let target = all(&mine)[at as usize % all(&mine).len()];
        let Some((bi, _)) = locate(&mine, target) else {
            return Ok(());
        };
        let binder = mine.binders[bi].binder.uid;
        let trash: Vec<Edit> = vec![(38, at, 0)];
        let mut work: Vec<Edit> = vec![(4, at, 0)];
        work.extend(more);
        let (a, b) = if trash_in_mine {
            (edited(&mine, &trash, 1), edited(&other, &work, 2))
        } else {
            (edited(&mine, &work, 1), edited(&other, &trash, 2))
        };
        let (trashing, working) = if trash_in_mine { (&a, &b) } else { (&b, &a) };
        let trashed = trashing
            .binders
            .iter()
            .any(|bb| bb.binder.uid == binder && !bb.binder.activated);
        let Some(worked) = working.binders.iter().find(|bb| bb.binder.uid == binder) else {
            return Ok(());
        };
        if !trashed || !worked.binder.activated {
            return Ok(());
        }
        let before = held(&mine);
        let theirs = held(working);
        // What the side working there has in the binder, in the book, and
        // changed or added since the two parted.
        let touched: Vec<Uuid> = worked
            .items
            .iter()
            .map(|i| i.item.uid)
            .filter(|u| {
                theirs.get(u).is_some_and(|h| {
                    h.live
                        && before
                            .get(u)
                            .is_none_or(|w| !w.live || w.text != h.text || w.title != h.title)
                })
            })
            .collect();
        prop_assume!(!touched.is_empty());
        let asked = run(&a, &b, &[]);
        let key = format!("binder/{}/trashed", binder.hyphenated());
        prop_assert!(
            asked.plan.conflicts().any(|(_, c)| c.key == key),
            "not asked: {:?}", asked.plan.rows
        );
        let now = held(&asked.bundle);
        for u in &touched {
            prop_assert!(
                now.get(u).is_some_and(|h| h.live),
                "{u} left the book with the binder, unasked"
            );
        }
        // Kept out of the trash, the binder keeps every row the side working
        // there has in the book: none is left in the trash under no entry.
        let kept_out = asked
            .bundle
            .binders
            .iter()
            .find(|bb| bb.binder.uid == binder)
            .is_some_and(|bb| bb.binder.activated);
        prop_assert!(kept_out);
        for i in &worked.items {
            if theirs.get(&i.item.uid).is_some_and(|h| h.live) && now.contains_key(&i.item.uid) {
                prop_assert!(
                    now.get(&i.item.uid).is_some_and(|h| h.live),
                    "{} stayed in the trash in a binder kept out of it", i.item.title
                );
            }
        }
        let to_trash = if trash_in_mine { Choice::Mine } else { Choice::Other };
        let gone = run(&a, &b, &[(key.as_str(), to_trash)]);
        if let Some(bb) = gone.bundle.binders.iter().find(|bb| bb.binder.uid == binder) {
            prop_assert!(!bb.binder.activated);
            prop_assert!(bb.items.iter().all(|i| !i.item.activated));
        }
    }

    #[test]
    fn two_files_that_made_the_same_changes_merge_to_those_changes(
        edits in prop::collection::vec(edit(), 0..7),
    ) {
        let (mine, other) = start();
        let (a, b) = (edited(&mine, &edits, 1), edited(&other, &edits, 1));
        let merged = run(&a, &b, &[]);
        prop_assert!(merged.plan.unanswered().is_empty(), "{:?}", merged.plan.rows);
        prop_assert_eq!(merged.plan.count(RowClass::Conflict), 0);
        prop_assert_eq!(state_fingerprint(&merged.bundle), state_fingerprint(&a));
        sound(&merged, Some(&mine), &a, &b)?;
    }

    #[test]
    fn a_file_merged_with_the_state_both_left_is_that_file(
        edits in prop::collection::vec(edit(), 0..7),
    ) {
        let (mine, other) = start();
        let a = edited(&mine, &edits, 1);
        let kept = run(&a, &other, &[]);
        prop_assert_eq!(kept.plan.count(RowClass::Conflict), 0, "{:?}", kept.plan.rows);
        prop_assert_eq!(kept.plan.count(RowClass::Other), 0, "{:?}", kept.plan.rows);
        prop_assert_eq!(state_fingerprint(&kept.bundle), state_fingerprint(&a));

        let b = edited(&other, &edits, 2);
        let taken = run(&mine, &b, &[]);
        prop_assert_eq!(taken.plan.count(RowClass::Conflict), 0, "{:?}", taken.plan.rows);
        prop_assert_eq!(taken.plan.count(RowClass::Mine), 0, "{:?}", taken.plan.rows);
        prop_assert_eq!(state_fingerprint(&taken.bundle), state_fingerprint(&b));
        sound(&taken, Some(&mine), &mine, &b)?;
    }

    #[test]
    fn which_file_is_mine_changes_only_what_a_conflict_decides(
        mine_edits in prop::collection::vec(edit(), 0..6),
        other_edits in prop::collection::vec(edit(), 0..6),
    ) {
        let (mine, other) = start();
        let (a, b) = (edited(&mine, &mine_edits, 1), edited(&other, &other_edits, 2));
        let (ab, ba) = (run(&a, &b, &[]), run(&b, &a, &[]));
        let keys = |m: &Merged| -> BTreeSet<String> {
            m.plan.conflicts().map(|(_, c)| c.key.clone()).collect()
        };
        prop_assert_eq!(keys(&ab), keys(&ba));
        // A footnote given a new label is given it on the copy's side.
        let relabelled = ab
            .plan
            .notices
            .iter()
            .any(|n| matches!(n, Notice::FootnoteRelabelled { .. }));
        if keys(&ab).is_empty() && !relabelled {
            prop_assert_eq!(contents(&ab.bundle), contents(&ba.bundle));
        }
    }

    #[test]
    fn nothing_either_file_wrote_is_lost_without_a_conflict_saying_so(
        mine_edits in prop::collection::vec(edit(), 0..6),
        other_edits in prop::collection::vec(edit(), 0..6),
    ) {
        nothing_lost(&mine_edits, &other_edits)?;
    }

    #[test]
    fn nothing_is_lost_when_both_sides_work_on_the_same_few_items(
        mine_edits in prop::collection::vec(close_edit(), 1..7),
        other_edits in prop::collection::vec(close_edit(), 1..7),
    ) {
        nothing_lost(&mine_edits, &other_edits)?;
    }

    #[test]
    fn no_answer_raises_a_question_that_was_not_shown(
        mine_edits in prop::collection::vec(edit(), 0..6),
        other_edits in prop::collection::vec(edit(), 0..6),
        picks in prop::collection::vec(any::<u8>(), 24),
        no_base in any::<bool>(),
    ) {
        answers_hold(&mine_edits, &other_edits, &picks, no_base)?;
    }

    #[test]
    fn no_answer_about_the_same_few_items_raises_or_drops_a_question(
        mine_edits in prop::collection::vec(close_edit(), 1..7),
        other_edits in prop::collection::vec(close_edit(), 1..7),
        picks in prop::collection::vec(any::<u8>(), 24),
    ) {
        answers_hold(&mine_edits, &other_edits, &picks, false)?;
    }

    /// Both make the same changes, then each its own. A comment or a footnote both had
    /// and one deleted since is asked about and stays until answered; nothing else among
    /// the notes is, and what one added is there.
    #[test]
    fn a_note_one_side_deleted_after_the_same_changes_is_asked_about(
        shared in prop::collection::vec(edit(), 1..4),
        mine_edits in prop::collection::vec(note_edit(), 0..6),
        other_edits in prop::collection::vec(note_edit(), 0..6),
    ) {
        let (mine, other) = start();
        let (a, b) = (edited(&mine, &shared, 1), edited(&other, &shared, 1));
        // What both had where they parted is in that state's snapshot. What the same
        // changes added is in no file's: nothing then says that both had it.
        let (on_record, off_record) = (notes_of(&mine), notes_of(&a));
        let a = edited_at(&a, &mine_edits, 2, "2026-08-05T09:00:00+00:00");
        let b = edited_at(&b, &other_edits, 3, "2026-08-05T10:00:00+00:00");
        let merged = run(&a, &b, &[]);
        if merged.plan.base != BaseKind::TextHistory {
            return Ok(());
        }
        let (in_a, in_b, now) = (notes_of(&a), notes_of(&b), notes_of(&merged.bundle));
        // The notes of an item one of the two deleted go as that item does.
        let in_both: BTreeSet<Uuid> = {
            let there: BTreeSet<Uuid> = all(&b).into_iter().collect();
            all(&a).into_iter().filter(|u| there.contains(u)).collect()
        };
        let of_these: BTreeSet<String> = [&a, &b]
            .into_iter()
            .flat_map(|file| {
                let mut file = file.clone();
                for bb in &mut file.binders {
                    bb.items.retain(|i| in_both.contains(&i.item.uid));
                }
                notes_of(&file)
            })
            .collect();
        let questions: Vec<&str> = merged.plan.conflicts().map(|(_, c)| &*c.key).collect();
        for note in of_these {
            let one_has_it = in_a.contains(&note) != in_b.contains(&note);
            let id = note.rsplit('/').next().unwrap_or_default();
            let asked = questions
                .iter()
                .filter(|key| key.starts_with("notes/") && key.ends_with(&format!("{id}/removed")))
                .count();
            if on_record.contains(&note) || !off_record.contains(&note) {
                prop_assert_eq!(
                    asked,
                    usize::from(one_has_it && on_record.contains(&note)),
                    "{}: {:?}", note, questions
                );
            }
            prop_assert!(now.contains(&note), "{note} is gone: {questions:?}");
        }
        // Each answered to be removed is gone, with its marks, whatever is kept of the
        // texts, and the questions are the same.
        let removal = |c: &Conflict| c.key.starts_with("notes/") && c.key.ends_with("/removed");
        let answers: Vec<(&str, Choice)> = merged
            .plan
            .conflicts()
            .map(|(_, c)| match c.default {
                None => (&*c.key, Choice::Both),
                Some(Choice::Mine) if removal(c) => (&*c.key, Choice::Other),
                Some(_) if removal(c) => (&*c.key, Choice::Mine),
                Some(default) => (&*c.key, default),
            })
            .collect();
        let answered = run(&a, &b, &answers);
        let still: Vec<&str> = answered.plan.conflicts().map(|(_, c)| &*c.key).collect();
        prop_assert_eq!(&still, &questions);
        let left = notes_of(&answered.bundle);
        for (_, c) in merged.plan.conflicts().filter(|(_, c)| removal(c)) {
            let id = c.key.rsplit('/').nth(1).unwrap_or_default();
            prop_assert!(!left.iter().any(|note| note.ends_with(id)), "{} is left", c.key);
        }
        sound(&answered, Some(&mine), &a, &b)?;
    }

    #[test]
    fn a_change_one_side_made_and_undid_is_not_made_again(
        shared in prop::collection::vec(edit(), 1..6),
        other_edits in prop::collection::vec(edit(), 0..5),
    ) {
        let (mine, other) = start();
        // Both files make the same changes. The project saves them, then
        // puts every text it had in common back as it was, with its notes.
        let made = edited_at(&mine, &shared, 1, T1);
        let mut undone = made.clone();
        let before = held(&mine);
        for i in undone.binders.iter_mut().flat_map(|bb| &mut bb.items) {
            if let Some(w) = before.get(&i.item.uid) {
                i.prose = w.whole.prose.clone();
                i.footnotes = w.whole.footnotes.clone();
                i.comments = w.whole.comments.clone();
                i.item.prose_refs = w.whole.item.prose_refs.clone();
            }
        }
        let undone = saved(undone, "2026-08-04T12:00:00+00:00");
        // The copy makes the same changes in a save of its own, which also
        // gives the project another title: the two saves are of two
        // different states, as two computers' saves are. Then it makes some
        // changes of its own.
        let mut retitled = other.clone();
        retitled.manifest.work.title = "Retitled there".into();
        let theirs = edited_at(&retitled, &shared, 1, "2026-08-04T08:00:00+00:00");
        let theirs = edited_at(&theirs, &other_edits, 2, "2026-08-05T09:00:00+00:00");
        // The project's history also keeps the copy's versions, as recorded
        // on another line: the project's file was found holding the copy's
        // and written over (`HistoryEntry::another_line`).
        let mut undone = undone;
        for e in &theirs.history.entries {
            if !undone.history.entries.iter().any(|x| (&x.at, x.item_uid, &x.hash) == (&e.at, e.item_uid, &e.hash)) {
                let mut kept = e.clone();
                kept.another_line = true;
                undone.history.entries.push(kept);
                if let Some(text) = theirs.history.blobs.get(&e.hash) {
                    undone.history.blobs.insert(e.hash.clone(), text.clone());
                }
            }
        }
        let (hm, ht) = (held(&made), held(&theirs));
        for (a, b) in [(&undone, &theirs), (&theirs, &undone)] {
            let merged = run(a, b, &[]);
            // Brought together, a version the copy recorded is of the
            // merged file's own past, wherever the project's log had it.
            let mut sealed = answered(a, b, Choice::Both);
            let when = chrono::DateTime::parse_from_rfc3339("2026-08-09T09:00:00+00:00")
                .unwrap()
                .with_timezone(&chrono::Utc);
            crate::seal(&mut sealed, a, b, when);
            for e in theirs.history.entries.iter().filter(|e| !e.another_line) {
                let marked = sealed.bundle.history.entries.iter().any(|x| {
                    (&x.at, x.item_uid, &x.hash) == (&e.at, e.item_uid, &e.hash) && x.another_line
                });
                prop_assert!(!marked, "a version the copy recorded is kept as another line's");
            }
            let now = held(&merged.bundle);
            for (id, w) in &before {
                let (Some(m), Some(t), Some(n)) = (hm.get(id), ht.get(id), now.get(id)) else {
                    continue;
                };
                // The text the copy holds is the one the project wrote and
                // left: the project's going back is the change.
                if m.text != w.text && t.text == m.text {
                    // Its footnote may have a new label, when the copy gave the old one
                    // to another.
                    let said = |text: &Option<String>| {
                        text.as_deref().map(|t| (bare(t), labels_in(t).len()))
                    };
                    prop_assert_eq!(
                        said(&n.text), said(&w.text),
                        "{}: a change the project undid is made again", &w.title
                    );
                }
            }
        }
    }

    #[test]
    fn a_merge_merged_again_with_either_file_changes_nothing(
        mine_edits in prop::collection::vec(edit(), 0..5),
        other_edits in prop::collection::vec(edit(), 0..5),
    ) {
        let (mine, other) = start();
        let (a, b) = (edited(&mine, &mine_edits, 1), edited(&other, &other_edits, 2));
        let mut merged = answered(&a, &b, Choice::Both);
        let when = chrono::DateTime::parse_from_rfc3339("2026-08-09T09:00:00+00:00")
            .unwrap()
            .with_timezone(&chrono::Utc);
        crate::seal(&mut merged, &a, &b, when);
        let both = merged.bundle;
        for source in [&a, &b] {
            let again = run(&both, source, &[]);
            prop_assert_eq!(again.plan.count(RowClass::Conflict), 0, "{:?}", again.plan.rows);
            prop_assert_eq!(state_fingerprint(&again.bundle), state_fingerprint(&both));
        }
    }

    #[test]
    fn with_nothing_in_common_nothing_either_file_holds_is_removed(
        mine_edits in prop::collection::vec(edit(), 0..6),
        other_edits in prop::collection::vec(edit(), 0..6),
    ) {
        let (mine, other) = start();
        let (mut a, mut b) = (edited(&mine, &mine_edits, 1), edited(&other, &other_edits, 2));
        for file in [&mut a, &mut b] {
            file.lineage = Default::default();
            file.history = Default::default();
        }
        let merged = answered(&a, &b, Choice::Both);
        prop_assert_eq!(merged.plan.base, BaseKind::None);
        sound(&merged, None, &a, &b)?;
        let out = &merged.bundle;
        let now = held(out);
        let notes = |file: &WorkBundle| -> BTreeSet<Uuid> {
            file.binders
                .iter()
                .flat_map(|bb| &bb.items)
                .flat_map(|i| i.footnotes.values().flatten())
                .chain(&file.orphan_footnotes)
                .map(|f| f.uid)
                .collect()
        };
        let comments = |file: &WorkBundle| -> BTreeSet<Uuid> {
            file.binders
                .iter()
                .flat_map(|bb| &bb.items)
                .flat_map(|i| i.comments.values().flatten())
                .chain(&file.orphan_comments)
                .map(|c| c.uid)
                .collect()
        };
        for file in [&a, &b] {
            for (id, h) in held(file) {
                prop_assert!(now.contains_key(&id), "{} is gone", h.title);
            }
            for s in &file.statuses {
                prop_assert!(out.statuses.iter().any(|x| x.uid == s.uid), "{} is gone", s.name);
            }
            // A tag made on both sides under one name is one tag.
            for t in &file.tags {
                let kept = out.tags.iter().any(|x| {
                    x.uid == t.uid || x.name.to_lowercase() == t.name.to_lowercase()
                });
                prop_assert!(kept, "the tag {} is gone", t.name);
            }
            for p in &file.assets {
                prop_assert!(out.assets.iter().any(|x| x.content_hash == p.content_hash));
            }
            for path in file.carried.keys() {
                prop_assert!(out.carried.contains_key(path), "{path} is gone");
            }
            prop_assert!(notes(file).is_subset(&notes(out)), "a footnote is gone");
            prop_assert!(comments(file).is_subset(&comments(out)), "a comment is gone");
            for bb in &file.binders {
                prop_assert!(out.binders.iter().any(|x| x.binder.uid == bb.binder.uid));
            }
        }
        // With nothing to say who changed what, a field only one file gave
        // a value has that value: an empty one is no answer to keep.
        let (ia, ib) = (held(&a), held(&b));
        for (id, m) in &now {
            let (Some(x), Some(y)) = (ia.get(id), ib.get(id)) else {
                continue;
            };
            if x.status.is_some() != y.status.is_some() {
                prop_assert!(m.status.is_some(), "{} lost the status one file gave it", m.title);
            }
            let cover = |h: &Held| h.whole.item.cover_id.is_some();
            if cover(x) != cover(y) {
                prop_assert!(cover(m), "{} lost the cover one file gave it", m.title);
            }
        }
    }

    #[test]
    fn two_files_whose_rows_were_named_apart_hold_each_item_once(
        mine_edits in prop::collection::vec(edit(), 0..6),
        other_edits in prop::collection::vec(edit(), 0..6),
    ) {
        let (mine, other) = start();
        let (mut a, mut b) = (edited(&mine, &mine_edits, 1), edited(&other, &other_edits, 2));
        for file in [&mut a, &mut b] {
            file.lineage = Default::default();
            file.history = Default::default();
        }
        // The other computer gave every binder and item a uid of its own,
        // as one does to a file written before rows had them.
        for (n, bb) in b.binders.iter_mut().enumerate() {
            bb.binder.uid = uid(90_000 + n as u128);
            for (k, i) in bb.items.iter_mut().enumerate() {
                i.item.uid = uid(91_000 + 100 * n as u128 + k as u128);
            }
        }
        let merged = answered(&a, &b, Choice::Both);
        prop_assert_eq!(merged.plan.base, BaseKind::None);
        sound(&merged, None, &a, &b)?;
        // An item one title names, alone in its binder on each side and
        // standing under a parent that is so too (or at the top on both
        // sides), is one item in the merged project. One that stands under
        // another parent on each side is two items, and stays two.
        type Named = (String, Vec<(String, String)>);
        let names = |file: &WorkBundle| -> BTreeMap<Named, usize> {
            let mut out: BTreeMap<Named, usize> = BTreeMap::new();
            for bb in &file.binders {
                let mut open: Vec<(i64, (String, String))> = Vec::new();
                for i in &bb.items {
                    while open.last().is_some_and(|(indent, _)| *indent >= i.item.indent) {
                        open.pop();
                    }
                    let me = (
                        i.item.title.trim().to_lowercase(),
                        format!("{:?}{:?}", i.item.role, i.item.sub_role),
                    );
                    let mut path: Vec<(String, String)> =
                        open.iter().map(|(_, k)| k.clone()).collect();
                    path.push(me.clone());
                    open.push((i.item.indent, me.clone()));
                    if !me.0.is_empty() {
                        *out.entry((bb.binder.name.to_lowercase(), path)).or_default() += 1;
                    }
                }
            }
            out
        };
        let binder_once = |file: &WorkBundle, name: &str| {
            file.binders.iter().filter(|bb| bb.binder.name.to_lowercase() == name).count() == 1
        };
        let (na, nb, nm) = (names(&a), names(&b), names(&merged.bundle));
        // How many items of the binder have each title and kind, wherever
        // they stand.
        let titled = |names: &BTreeMap<Named, usize>| -> BTreeMap<(String, (String, String)), usize> {
            let mut out = BTreeMap::new();
            for ((binder, path), n) in names {
                if let Some(me) = path.last() {
                    *out.entry((binder.clone(), me.clone())).or_default() += n;
                }
            }
            out
        };
        let (ta, tb) = (titled(&na), titled(&nb));
        // Every item on the way down is the only one of its title and kind
        // in the binder, on both sides, and stands where the other does.
        let alone = |key: &Named| {
            (1..=key.1.len()).all(|n| {
                let prefix = (key.0.clone(), key.1[..n].to_vec());
                let title = (key.0.clone(), key.1[n - 1].clone());
                na.get(&prefix) == Some(&1)
                    && nb.get(&prefix) == Some(&1)
                    && ta.get(&title) == Some(&1)
                    && tb.get(&title) == Some(&1)
            })
        };
        for key in na.keys() {
            if alone(key) && binder_once(&a, &key.0) && binder_once(&b, &key.0) {
                prop_assert_eq!(nm.get(key), Some(&1), "{:?} is in the merged project twice", key);
            }
        }
    }
}

/// Each file removed the binder the other kept, and the copy changed items
/// in the one the project removed. Answered so that every binder goes while
/// some of those items stay, the items are not lost with the binders: the
/// binder they stand in stays with them. And whatever the answers, working
/// out the questions about places finds every item a place.
#[test]
fn items_kept_while_every_binder_is_answered_away_are_not_lost() {
    let (mine, other) = start();
    let a = edited(&mine, &[(37, 0, 2)], 1);
    let b = edited(&other, &[(0, 20, 0), (37, 0, 215), (30, 156, 27)], 2);
    let asked = run(&a, &b, &[]);
    let keys: Vec<String> = asked.plan.conflicts().map(|(_, c)| c.key.clone()).collect();
    let binder = keys
        .iter()
        .find(|k| k.starts_with("binder/"))
        .expect("the removed binder is asked about")
        .clone();
    for item_answer in [Choice::Mine, Choice::Other] {
        let given: Vec<(&str, Choice)> = keys
            .iter()
            .map(|k| {
                let answer = if *k == binder {
                    Choice::Mine
                } else {
                    item_answer
                };
                (k.as_str(), answer)
            })
            .collect();
        let merged = run(&a, &b, &given);
        let kept: BTreeSet<Uuid> = given
            .iter()
            .filter(|(k, c)| k.starts_with("item/") && *c == Choice::Other)
            .filter_map(|(k, _)| k.split('/').nth(1)?.parse().ok())
            .collect();
        let held: BTreeSet<Uuid> = merged
            .bundle
            .binders
            .iter()
            .flat_map(|bb| &bb.items)
            .map(|i| i.item.uid)
            .collect();
        for uid in &kept {
            assert!(held.contains(uid), "{uid}, kept by its answer, is lost");
        }
    }
}
