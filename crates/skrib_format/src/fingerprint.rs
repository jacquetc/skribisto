// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A stable, content-only fingerprint of a [`WorkBundle`].
//!
//! Used for skip-if-unchanged: two backups of byte-identical *content* taken
//! seconds apart must fingerprint identically, so per-destination dedup can skip
//! the redundant write. All volatile-but-content-irrelevant fields (entity
//! `created_at`/`updated_at`/`trashed_at`, and any backup marker) are neutralised
//! before hashing. blake3 is chosen for speed + cross-run determinism (unlike
//! `std::hash::DefaultHasher`, whose algorithm is not a stability guarantee).
//!
//! The same goes for every `file_id`. It is the store's row id at the moment the
//! bundle was gathered, and a load hands out new ones: a row created in the middle
//! of the book has a high id until the project is closed, and a low one after it is
//! opened again. So each `file_id` is restated as the row's position among the rows
//! of its kind before hashing (see [`canonicalise_ids`]), and what identifies a row
//! across sessions in the hash is its `uid` and its place, never its id.

use std::collections::{BTreeMap, HashMap};

use super::bundle::*;

/// Content fingerprint (blake3 hex) of `bundle`, insensitive to timestamps and
/// to whether the bundle has been marked as a backup.
///
/// It hashes the *serialized* form, so a change to any field's on-disk shape changes every
/// project's fingerprint once. `dict_language` becoming a list (format v4) did exactly that:
/// the first open after upgrading takes one backup of every project even where nothing was
/// edited. That is a one-off and arguably honest — the content really did change shape — but
/// it is a visible behaviour change in the backup layer, so it belongs in the release notes
/// rather than surprising someone reading skip-if-unchanged.
///
/// Restating the `file_id`s as positions changed it once more, the same way: a hash
/// kept from before that change matches nothing, so the next backup of each project is
/// written whether or not the project was edited.
pub fn content_fingerprint(bundle: &WorkBundle) -> String {
    fingerprint_with(bundle, |_| {})
}

/// [`content_fingerprint`] of `bundle` as `also` leaves it: what else a caller
/// holds to be no part of the content (see [`crate::lineage::state_fingerprint`]).
pub(crate) fn fingerprint_with(bundle: &WorkBundle, also: impl FnOnce(&mut WorkBundle)) -> String {
    let b = content_of(bundle, also);
    // In-memory serialization of our own types does not realistically fail; the
    // Debug fallback stays deterministic (same stripped content) if it ever does,
    // so this never panics and never conflates different content.
    let repr = ron::ser::to_string(&b).unwrap_or_else(|_| format!("{b:?}"));
    blake3::hash(repr.as_bytes()).to_hex().to_string()
}

/// `bundle` as `also` leaves it, with everything that is no part of the content
/// taken out and every `file_id` restated: what a fingerprint is taken of.
pub(crate) fn content_of(bundle: &WorkBundle, also: impl FnOnce(&mut WorkBundle)) -> WorkBundle {
    let mut b = bundle.clone();
    also(&mut b);
    strip_volatile(&mut b);
    canonicalise_ids(&mut b);
    b
}

/// Zero every timestamp and backup marker so only content participates in the hash.
fn strip_volatile(b: &mut WorkBundle) {
    // Asset *bytes* are absent from the serialised form by construction
    // (`WorkBundle::asset_blobs` is `#[serde(skip)]`), so nothing has to be
    // stripped here for them — and nothing may be added that would include
    // them. Each asset's `content_hash` is in its metadata row, so the bytes
    // are still covered: two projects differing only in an image's content
    // fingerprint differently, without this function ever seeing a pixel.
    // Backup marker: a fingerprint must be identical whether or not the bundle was
    // already stamped (Layer 2 computes it before `mark_as_backup`, but be robust).
    b.manifest.kind = BundleKind::Regular;
    b.manifest.backup_of = None;
    b.manifest.backup_created_at = None;
    // The read floor is a pure function of content already hashed elsewhere in this very
    // bundle, so stripping it loses no signal. Leaving it in would mean every future
    // refinement of `compute_min_read_version`'s scoring — with not one word of prose
    // edited — re-triggers a full backup cascade on the next save of every project: a
    // repeatable version of the one-off `dict_language` churn documented above.
    b.manifest.format_min_read_version = None;

    let w = &mut b.manifest.work;
    w.created_at.clear();
    w.updated_at.clear();
    // Nested under the Work rather than a top-level vector, so this is an
    // `if let` where its neighbours below are loops. The seven settings
    // themselves are real content and stay — only the timestamps are volatile.
    if let Some(sp) = &mut w.smart_punctuation {
        sp.created_at.clear();
        sp.updated_at.clear();
    }

    // Metadata only (bytes are `#[serde(skip)]`, see `WorkBundle::asset_blobs`'s own
    // note above) — but the bookkeeping stamps are exactly as volatile as every other
    // entity's, and this loop was missing entirely: an asset's `updated_at` alone
    // ticking (e.g. a re-import that reuses the same `content_hash`) used to change
    // the fingerprint with nothing about the *content* having changed.
    for a in &mut b.assets {
        a.created_at.clear();
        a.updated_at.clear();
    }
    // A resource's bytes are as absent as an asset's (`resource_blobs` is skipped), and
    // its `content_hash` covers them; only its bookkeeping stamps are volatile.
    for r in &mut b.resources {
        r.created_at.clear();
        r.updated_at.clear();
    }
    for t in &mut b.tags {
        t.created_at.clear();
        t.updated_at.clear();
    }
    for d in &mut b.dict_words {
        d.created_at.clear();
        d.updated_at.clear();
    }
    for r in &mut b.text_replacement_rules {
        r.created_at.clear();
        r.updated_at.clear();
    }
    // The body is real content and stays; only the bookkeeping stamps go. Without this
    // arm every save would fingerprint differently even when nothing changed, and
    // backup dedup ("skip if identical to the last one") would never skip again.
    for t in &mut b.note_templates {
        t.created_at.clear();
        t.updated_at.clear();
    }
    for ti in &mut b.trash_infos {
        ti.created_at.clear();
        ti.updated_at.clear();
        ti.trashed_at.clear();
    }
    // Only the bookkeeping timestamps are volatile — a Pace's plan dates (start/end/
    // holiday/milestone dates) are CONTENT, so a changed deadline must change the
    // fingerprint (else skip-if-unchanged would drop a backup of a real edit).
    for p in &mut b.paces {
        p.created_at.clear();
        p.updated_at.clear();
        for h in &mut p.holidays {
            h.created_at.clear();
            h.updated_at.clear();
        }
        for ms in &mut p.milestones {
            ms.created_at.clear();
            ms.updated_at.clear();
        }
    }
    // `day` is NOT stripped — for a snapshot the day IS the content, so two different
    // days with the same total must not fingerprint identically (that would make backup
    // skip a genuinely changed day).
    for s in &mut b.progress_snapshots {
        s.created_at.clear();
        s.updated_at.clear();
    }
    // Comment bookkeeping timestamps are volatile; everything else about a comment
    // is content. Its BODY above all — but also `resolved` and the anchor payload,
    // since resolving a thread or re-anchoring it after an edit is a real change the
    // writer would expect a backup to capture. Miss these and skip-if-unchanged
    // silently drops a backup of genuine work.
    for c in &mut b.orphan_comments {
        strip_comment(c);
    }
    // The exact sibling of `orphan_comments` above, for the same reason: a footnote
    // whose annotated `Content` was purged moves to this bundle-root orphanage rather
    // than being dropped (see `WorkBundle::orphan_footnotes`'s own doc), and its
    // `created_at`/`updated_at` are bookkeeping, not content, like every other
    // timestamped row this function strips. This loop was the one omission in an
    // otherwise-exhaustive function: a footnote's `updated_at` alone advancing (an
    // edit that leaves label/body byte-identical, e.g. type-then-backspace) used to
    // fingerprint as a changed project and trigger a fully redundant backup.
    for f in &mut b.orphan_footnotes {
        strip_footnote(f);
    }
    for bb in &mut b.binders {
        bb.binder.created_at.clear();
        bb.binder.updated_at.clear();
        for it in &mut bb.items {
            it.item.created_at.clear();
            it.item.updated_at.clear();
            for ic in &mut it.item.inline_contents {
                ic.created_at.clear();
                ic.updated_at.clear();
            }
            for pr in &mut it.item.prose_refs {
                pr.created_at.clear();
                pr.updated_at.clear();
            }
            for list in it.comments.values_mut() {
                for c in list {
                    strip_comment(c);
                }
            }
            // `it.comments`'s exact sibling (line above) — same map shape, same
            // reason: anchored, not orphaned, so it lives per-item rather than at
            // the bundle root, but its timestamps are just as volatile.
            for list in it.footnotes.values_mut() {
                for f in list {
                    strip_footnote(f);
                }
            }
        }
    }
}

/// The position (from 1) of each row of one kind, keyed by its `file_id`.
///
/// Two rows sharing an id (a bundle written by hand) both take the first one's
/// position, which is what a reference to that id resolves to as well.
fn positions(ids: impl Iterator<Item = u64>) -> HashMap<u64, u64> {
    let mut map = HashMap::new();
    for (index, id) in ids.enumerate() {
        map.entry(id).or_insert(index as u64 + 1);
    }
    map
}

/// A list of references, restated. One naming no row of the bundle is left out, which
/// is how a load reads it too.
fn restate_all(ids: &mut Vec<u64>, map: &HashMap<u64, u64>) {
    *ids = ids.iter().filter_map(|id| map.get(id).copied()).collect();
}

/// One optional reference, restated; `None` when it names no row of the bundle.
fn restate(id: &mut Option<u64>, map: &HashMap<u64, u64>) {
    *id = id.and_then(|id| map.get(&id).copied());
}

/// A map keyed by `file_id`, keyed by position instead.
///
/// An entry whose key names no row keeps its content, so it still counts, under a key
/// past every position. Several such entries are ordered by what they hold, never by
/// the ids they came under: those are the store's, and the same bundle gathered from
/// another store would order them otherwise. Call it once the ids inside the values
/// are restated, for the same reason.
fn rekey<V: serde::Serialize>(by_id: &mut BTreeMap<u64, V>, map: &HashMap<u64, u64>) {
    let mut placed = BTreeMap::new();
    let mut unplaced = Vec::new();
    for (id, value) in std::mem::take(by_id) {
        match map.get(&id) {
            Some(position) => {
                placed.insert(*position, value);
            }
            None => unplaced.push((ron::to_string(&value).unwrap_or_default(), value)),
        }
    }
    unplaced.sort_by(|a, b| a.0.cmp(&b.0));
    // Counted down from the top, so no position is ever met.
    let first = u64::MAX - unplaced.len() as u64;
    for (index, (_, value)) in unplaced.into_iter().enumerate() {
        placed.insert(first + index as u64, value);
    }
    *by_id = placed;
}

/// Restate every `file_id`, and every reference to one, as the row's position among
/// the rows of its kind, in the order the bundle lists them.
///
/// A `file_id` is the store's row id when the bundle was gathered. The store numbers
/// each kind of row on its own and a load numbers them anew, in the order of the
/// files, so the same project gathered before and after a close and a reopen carries
/// different ids wherever a row was created out of that order: an item added in the
/// middle of a binder, a tag made after the items that wear it. Nothing about the
/// book changed, and the fingerprint must not either.
///
/// Positions are content: moving a row changes them, and so does adding or removing
/// one. Rows nothing refers to (the Work, comments and their replies, footnotes,
/// trash records, pace plans with their holidays and milestones, progress snapshots)
/// get zero.
///
/// Every field holding a `file_id` has to be restated here, so every struct of the
/// bundle is taken apart field by field, with no `..`: a field added to one of them
/// does not compile until this function says what it is, an id or not.
/// `the_fingerprint_does_not_depend_on_file_ids` then holds each line to its job: its
/// fixture fills every id field, and with any one of the lines below removed it fails.
fn canonicalise_ids(b: &mut WorkBundle) {
    use crate::bundle::{
        AssetFile, BinderFile, BinderItemFile, BinderStatusFile, BinderTagFile, BundledBinder,
        BundledItem, CommentFile, CommentReplyFile, DictWordFile, FootnoteFile, HolidayFile,
        InlineContent, MilestoneFile, NoteTemplateFile, PaceFile, ProgressSnapshotFile,
        ProjectManifest, ProseRef, ResourceFile, TextReplacementRuleFile, TrashInfoFile,
    };

    let tags = positions(b.tags.iter().map(|t| t.file_id));
    let dict_words = positions(b.dict_words.iter().map(|d| d.file_id));
    let rules = positions(b.text_replacement_rules.iter().map(|r| r.file_id));
    let templates = positions(b.note_templates.iter().map(|t| t.file_id));
    let statuses = positions(b.statuses.iter().map(|s| s.file_id));
    let assets = positions(b.assets.iter().map(|a| a.file_id));
    let resources = positions(b.resources.iter().map(|r| r.file_id));
    let binders = positions(b.binders.iter().map(|bb| bb.binder.file_id));
    let items = positions(
        b.binders
            .iter()
            .flat_map(|bb| bb.items.iter().map(|it| it.item.file_id)),
    );
    let contents = positions(b.binders.iter().flat_map(|bb| {
        bb.items.iter().flat_map(|it| {
            it.item
                .inline_contents
                .iter()
                .map(|c| c.file_id)
                .chain(it.item.prose_refs.iter().map(|c| c.file_id))
        })
    }));
    let own = |id: &mut u64, map: &HashMap<u64, u64>| *id = map.get(id).copied().unwrap_or(0);
    fn comment_ids(c: &mut CommentFile) {
        let CommentFile {
            file_id,
            replies,
            uid: _,
            created_at: _,
            updated_at: _,
            kind: _,
            author_name: _,
            author_initials: _,
            body: _,
            resolved: _,
            orphaned: _,
            orphan_reason: _,
            range_start: _,
            range_length: _,
            quote_prefix: _,
            quote_exact: _,
            quote_exact_truncated: _,
            quote_suffix: _,
            block_ordinal_hint: _,
        } = c;
        *file_id = 0;
        for reply in replies {
            let CommentReplyFile {
                file_id,
                uid: _,
                created_at: _,
                updated_at: _,
                author_name: _,
                author_initials: _,
                body: _,
            } = reply;
            *file_id = 0;
        }
    }
    fn footnote_ids(f: &mut FootnoteFile) {
        let FootnoteFile {
            file_id,
            uid: _,
            created_at: _,
            updated_at: _,
            label: _,
            body: _,
        } = f;
        *file_id = 0;
    }

    let WorkBundle {
        manifest,
        tags: tag_rows,
        dict_words: dict_word_rows,
        text_replacement_rules,
        note_templates,
        statuses: status_rows,
        assets: asset_rows,
        note_template_bodies,
        resources: resource_rows,
        trash_infos,
        paces,
        progress_snapshots,
        orphan_comments,
        orphan_footnotes,
        binders: binder_rows,
        // Keyed by content hash or by path, and out of the fingerprint besides.
        asset_blobs: _,
        resource_blobs: _,
        history: _,
        // The record of states, out of the fingerprint as the history is: a
        // record that moves at every save would make every save a new content.
        lineage: _,
        carried: _,
    } = b;

    let ProjectManifest {
        work,
        binder_order,
        format_version: _,
        format_min_read_version: _,
        legacy_resource_dirs: _,
        shape: _,
        kind: _,
        backup_of: _,
        backup_created_at: _,
    } = manifest;
    restate_all(binder_order, &binders);
    {
        let WorkFile {
            file_id,
            tag_ids,
            dict_word_ids,
            text_replacement_rule_ids,
            created_at: _,
            updated_at: _,
            title: _,
            author_name: _,
            dict_language: _,
            unique_id: _,
            chapter_flat: _,
            custom_replacement_rules_enabled: _,
            goal_unit: _,
            smart_punctuation: _,
            number_chapters: _,
            part_resets_chapter: _,
            export_style: _,
        } = work;
        *file_id = 0;
        restate_all(tag_ids, &tags);
        restate_all(dict_word_ids, &dict_words);
        restate_all(text_replacement_rule_ids, &rules);
    }

    for tag in tag_rows {
        let BinderTagFile {
            file_id,
            creates_in,
            note_template,
            uid: _,
            created_at: _,
            updated_at: _,
            name: _,
            color: _,
            details: _,
            discoverable: _,
            write_in_italics: _,
        } = tag;
        own(file_id, &tags);
        restate(creates_in, &items);
        restate(note_template, &templates);
    }
    for word in dict_word_rows {
        let DictWordFile {
            file_id,
            created_at: _,
            updated_at: _,
            word: _,
        } = word;
        own(file_id, &dict_words);
    }
    for rule in text_replacement_rules {
        let TextReplacementRuleFile {
            file_id,
            created_at: _,
            updated_at: _,
            trigger: _,
            replacement: _,
            enabled: _,
        } = rule;
        own(file_id, &rules);
    }
    for template in note_templates {
        let NoteTemplateFile {
            file_id,
            uid: _,
            created_at: _,
            updated_at: _,
            name: _,
            starred: _,
            path: _,
        } = template;
        own(file_id, &templates);
    }
    rekey(note_template_bodies, &templates);
    for status in status_rows {
        let BinderStatusFile {
            file_id,
            uid: _,
            created_at: _,
            updated_at: _,
            name: _,
            category: _,
            details: _,
        } = status;
        own(file_id, &statuses);
    }
    for asset in asset_rows {
        let AssetFile {
            file_id,
            created_at: _,
            updated_at: _,
            content_hash: _,
            file_name: _,
            mime_type: _,
            width: _,
            height: _,
            byte_size: _,
            alt: _,
            path: _,
        } = asset;
        own(file_id, &assets);
    }
    for resource in resource_rows {
        let ResourceFile {
            file_id,
            uid: _,
            created_at: _,
            updated_at: _,
            title: _,
            description: _,
            kind: _,
            location: _,
            file_name: _,
            mime_type: _,
            byte_size: _,
            content_hash: _,
            width: _,
            height: _,
            path: _,
        } = resource;
        own(file_id, &resources);
    }
    for trash in trash_infos {
        let TrashInfoFile {
            file_id,
            origin_binder_id,
            trashed_binder,
            trashed_binder_item,
            created_at: _,
            updated_at: _,
            trashed_at: _,
        } = trash;
        *file_id = 0;
        // Zero is "no binder of origin"; a binder that is gone reads the same.
        *origin_binder_id = u64::try_from(*origin_binder_id)
            .ok()
            .and_then(|id| binders.get(&id))
            .map_or(0, |position| *position as i64);
        restate(trashed_binder, &binders);
        restate(trashed_binder_item, &items);
    }
    for pace in paces {
        let PaceFile {
            file_id,
            book_item,
            holidays,
            milestones,
            created_at: _,
            updated_at: _,
            start_date: _,
            end_date: _,
            weekday_mask: _,
            active: _,
        } = pace;
        *file_id = 0;
        restate(book_item, &items);
        for holiday in holidays {
            let HolidayFile {
                file_id,
                created_at: _,
                updated_at: _,
                label: _,
                start_date: _,
                end_date: _,
            } = holiday;
            *file_id = 0;
        }
        for milestone in milestones {
            let MilestoneFile {
                file_id,
                target_item,
                created_at: _,
                updated_at: _,
                label: _,
                target_date: _,
                target_word_count: _,
                kind: _,
            } = milestone;
            *file_id = 0;
            restate(target_item, &items);
        }
    }
    for snapshot in progress_snapshots {
        let ProgressSnapshotFile {
            file_id,
            book_item_ids,
            created_at: _,
            updated_at: _,
            day: _,
            total_word_count: _,
            total_char_count: _,
            // Parallel to `book_item_ids`: see below.
            book_word_counts: _,
            counting_rule: _,
            baseline_word_count: _,
            baseline_book_word_counts: _,
            joined,
        } = snapshot;
        *file_id = 0;
        // Not `restate_all`: `book_word_counts` runs parallel to this list, so a Book
        // that is gone keeps its place, as zero, rather than shifting the counts.
        for id in book_item_ids {
            *id = items.get(id).copied().unwrap_or(0);
        }
        // A part's Books likewise; its state is a name, not an id.
        for part in joined {
            let JoinedPart {
                state: _,
                words: _,
                book_item_ids,
                book_word_counts: _,
            } = part;
            for id in book_item_ids {
                *id = items.get(id).copied().unwrap_or(0);
            }
        }
    }
    orphan_comments.iter_mut().for_each(comment_ids);
    orphan_footnotes.iter_mut().for_each(footnote_ids);
    for bundled in binder_rows {
        let BundledBinder {
            binder,
            items: item_rows,
        } = bundled;
        let BinderFile {
            file_id,
            item_order,
            uid: _,
            created_at: _,
            updated_at: _,
            name: _,
            activated: _,
        } = binder;
        own(file_id, &binders);
        restate_all(item_order, &items);
        for bundled in item_rows {
            let BundledItem {
                item,
                prose,
                comments,
                footnotes,
            } = bundled;
            let BinderItemFile {
                file_id,
                status_id,
                cover_id,
                resource_ids,
                inline_contents,
                prose_refs,
                reference_ids,
                point_of_view_ids,
                book_ids,
                tag_ids,
                uid: _,
                created_at: _,
                updated_at: _,
                title: _,
                sub_title: _,
                role: _,
                sub_role: _,
                label: _,
                activated: _,
                is_favorite: _,
                is_exportable: _,
                exclude_from_numbering: _,
                indent: _,
                word_count_goal: _,
                char_count_goal: _,
                dict_language: _,
                aliases: _,
            } = item;
            own(file_id, &items);
            restate(status_id, &statuses);
            restate(cover_id, &assets);
            restate_all(resource_ids, &resources);
            restate_all(reference_ids, &items);
            restate_all(point_of_view_ids, &items);
            restate_all(book_ids, &items);
            restate_all(tag_ids, &tags);
            for inline in inline_contents {
                let InlineContent {
                    file_id,
                    uid: _,
                    created_at: _,
                    updated_at: _,
                    activated: _,
                    role: _,
                    text: _,
                } = inline;
                own(file_id, &contents);
            }
            for prose_ref in prose_refs {
                let ProseRef {
                    file_id,
                    uid: _,
                    created_at: _,
                    updated_at: _,
                    activated: _,
                    role: _,
                    path: _,
                } = prose_ref;
                own(file_id, &contents);
            }
            // The ids inside the values first: `rekey` orders by what they hold.
            comments.values_mut().flatten().for_each(comment_ids);
            footnotes.values_mut().flatten().for_each(footnote_ids);
            rekey(prose, &contents);
            rekey(comments, &contents);
            rekey(footnotes, &contents);
        }
    }
}

fn strip_comment(c: &mut crate::bundle::CommentFile) {
    c.created_at.clear();
    c.updated_at.clear();
    for r in &mut c.replies {
        r.created_at.clear();
        r.updated_at.clear();
    }
}

fn strip_footnote(f: &mut crate::bundle::FootnoteFile) {
    f.created_at.clear();
    f.updated_at.clear();
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn minimal_bundle(title: &str, updated: &str) -> WorkBundle {
        WorkBundle {
            statuses: Vec::new(),
            assets: Vec::new(),
            asset_blobs: Default::default(),
            resources: Vec::new(),
            resource_blobs: Default::default(),
            manifest: ProjectManifest {
                format_version: FORMAT_VERSION,
                format_min_read_version: None,
                legacy_resource_dirs: Default::default(),
                shape: ShapeTag::Zip,
                work: WorkFile {
                    goal_unit: Default::default(),
                    file_id: 1,
                    created_at: "2020-01-01T00:00:00Z".into(),
                    updated_at: updated.into(),
                    title: title.into(),
                    author_name: "A".into(),
                    dict_language: vec!["en".to_string()],
                    tag_ids: vec![],
                    dict_word_ids: vec![],
                    unique_id: "uid-1".into(),
                    chapter_flat: false,
                    text_replacement_rule_ids: vec![],
                    custom_replacement_rules_enabled: false,
                    smart_punctuation: None,
                    number_chapters: true,
                    part_resets_chapter: false,
                    export_style: String::new(),
                },
                binder_order: vec![],
                kind: BundleKind::Regular,
                backup_of: None,
                backup_created_at: None,
            },
            tags: vec![],
            dict_words: vec![],
            note_templates: vec![],
            note_template_bodies: Default::default(),
            text_replacement_rules: vec![],
            trash_infos: vec![],
            paces: vec![],
            progress_snapshots: vec![],
            orphan_comments: vec![],
            orphan_footnotes: Vec::new(),
            history: Default::default(),
            lineage: Default::default(),
            binders: vec![],
            carried: Default::default(),
        }
    }

    /// The history log must be invisible to the fingerprint.
    ///
    /// This is the load-bearing guard on the whole feature's cost. The log grows on
    /// every save; if it reached the hash, every save would change the fingerprint,
    /// `skip_if_unchanged` would never skip again, and every close would write a
    /// full backup of a project nobody had edited. `strip_volatile`'s own comment
    /// states the rule for `asset_blobs` — *"nothing may be added that would include
    /// them"* — and this asserts the newer field obeys it.
    #[test]
    fn the_history_log_never_reaches_the_fingerprint() {
        use crate::history::{HistoryEntry, HistoryLog};

        let plain = minimal_bundle("Novel", "2026-08-07T10:00:00Z");
        let baseline = content_fingerprint(&plain);

        let mut with_history = minimal_bundle("Novel", "2026-08-07T10:00:00Z");
        with_history.history = HistoryLog {
            entries: vec![HistoryEntry {
                at: "2026-08-07T09:00:00Z".into(),
                item_uid: uuid::Uuid::from_u128(7),
                role: common::entities::ContentRole::SceneText,
                hash: "deadbeef".into(),
                bytes: 8,
                thinned_away: 0,
                another_line: false,
            }],
            blobs: [("deadbeef".to_string(), "some past prose".to_string())]
                .into_iter()
                .collect(),
        };

        assert_eq!(
            content_fingerprint(&with_history),
            baseline,
            "a bundle that only differs by its history log must fingerprint identically, \
             or skip-if-unchanged stops skipping and every close writes a full backup",
        );
    }

    /// Every `file_id` of `b`, and every reference to one, sent through `f`, each kind
    /// of row with a salt of its own, as a store that numbers its tables apart does.
    pub(crate) fn renumber(b: &mut WorkBundle, f: impl Fn(u64, u64) -> u64) {
        const WORK: u64 = 1;
        const TAG: u64 = 2;
        const WORD: u64 = 3;
        const RULE: u64 = 4;
        const TEMPLATE: u64 = 5;
        const STATUS: u64 = 6;
        const ASSET: u64 = 7;
        const RESOURCE: u64 = 8;
        const TRASH: u64 = 9;
        const PACE: u64 = 10;
        const SNAPSHOT: u64 = 11;
        const BINDER: u64 = 12;
        const ITEM: u64 = 13;
        const CONTENT: u64 = 14;
        const COMMENT: u64 = 15;
        const FOOTNOTE: u64 = 16;
        let one = |id: &mut u64, kind: u64| *id = f(kind, *id);
        let all = |ids: &mut Vec<u64>, kind: u64| ids.iter_mut().for_each(|id| *id = f(kind, *id));
        let opt = |id: &mut Option<u64>, kind: u64| *id = id.map(|id| f(kind, id));
        fn keys<V>(m: &mut BTreeMap<u64, V>, f: impl Fn(u64) -> u64) {
            *m = std::mem::take(m)
                .into_iter()
                .map(|(k, v)| (f(k), v))
                .collect();
        }
        let comment = |c: &mut CommentFile| {
            one(&mut c.file_id, COMMENT);
            for r in &mut c.replies {
                one(&mut r.file_id, COMMENT + 100);
            }
        };

        one(&mut b.manifest.work.file_id, WORK);
        all(&mut b.manifest.binder_order, BINDER);
        all(&mut b.manifest.work.tag_ids, TAG);
        all(&mut b.manifest.work.dict_word_ids, WORD);
        all(&mut b.manifest.work.text_replacement_rule_ids, RULE);
        for t in &mut b.tags {
            one(&mut t.file_id, TAG);
            opt(&mut t.creates_in, ITEM);
            opt(&mut t.note_template, TEMPLATE);
        }
        b.dict_words
            .iter_mut()
            .for_each(|d| one(&mut d.file_id, WORD));
        b.text_replacement_rules
            .iter_mut()
            .for_each(|r| one(&mut r.file_id, RULE));
        b.note_templates
            .iter_mut()
            .for_each(|t| one(&mut t.file_id, TEMPLATE));
        keys(&mut b.note_template_bodies, |k| f(TEMPLATE, k));
        b.statuses
            .iter_mut()
            .for_each(|s| one(&mut s.file_id, STATUS));
        b.assets.iter_mut().for_each(|a| one(&mut a.file_id, ASSET));
        b.resources
            .iter_mut()
            .for_each(|r| one(&mut r.file_id, RESOURCE));
        for ti in &mut b.trash_infos {
            one(&mut ti.file_id, TRASH);
            if ti.origin_binder_id != 0 {
                ti.origin_binder_id = f(BINDER, ti.origin_binder_id as u64) as i64;
            }
            opt(&mut ti.trashed_binder, BINDER);
            opt(&mut ti.trashed_binder_item, ITEM);
        }
        for p in &mut b.paces {
            one(&mut p.file_id, PACE);
            opt(&mut p.book_item, ITEM);
            for h in &mut p.holidays {
                one(&mut h.file_id, PACE + 100);
            }
            for ms in &mut p.milestones {
                one(&mut ms.file_id, PACE + 200);
                opt(&mut ms.target_item, ITEM);
            }
        }
        for s in &mut b.progress_snapshots {
            one(&mut s.file_id, SNAPSHOT);
            all(&mut s.book_item_ids, ITEM);
            for part in &mut s.joined {
                all(&mut part.book_item_ids, ITEM);
            }
        }
        b.orphan_comments.iter_mut().for_each(comment);
        b.orphan_footnotes
            .iter_mut()
            .for_each(|n| one(&mut n.file_id, FOOTNOTE));
        for bb in &mut b.binders {
            one(&mut bb.binder.file_id, BINDER);
            all(&mut bb.binder.item_order, ITEM);
            for it in &mut bb.items {
                let item = &mut it.item;
                one(&mut item.file_id, ITEM);
                opt(&mut item.status_id, STATUS);
                opt(&mut item.cover_id, ASSET);
                all(&mut item.resource_ids, RESOURCE);
                all(&mut item.reference_ids, ITEM);
                all(&mut item.point_of_view_ids, ITEM);
                all(&mut item.book_ids, ITEM);
                all(&mut item.tag_ids, TAG);
                item.inline_contents
                    .iter_mut()
                    .for_each(|c| one(&mut c.file_id, CONTENT));
                item.prose_refs
                    .iter_mut()
                    .for_each(|c| one(&mut c.file_id, CONTENT));
                keys(&mut it.prose, |k| f(CONTENT, k));
                keys(&mut it.comments, |k| f(CONTENT, k));
                keys(&mut it.footnotes, |k| f(CONTENT, k));
                it.comments.values_mut().flatten().for_each(comment);
                it.footnotes
                    .values_mut()
                    .flatten()
                    .for_each(|n| one(&mut n.file_id, FOOTNOTE));
            }
        }
    }

    /// The shared fixture with a row of every kind that has a `file_id`, and every
    /// field that holds one filled: what the fixture lacks is added here. A field left
    /// empty would let the line that restates it be removed unnoticed.
    pub(crate) fn bundle_with_every_id() -> WorkBundle {
        let mut b = crate::tests::build_bundle(ShapeTag::Folder);
        let stamp = || "2026-01-02T03:04:05Z".to_string();
        let ids: Vec<u64> = b
            .binders
            .iter()
            .flat_map(|bb| bb.items.iter().map(|it| it.item.file_id))
            .collect();
        assert!(ids.len() >= 3, "the fixture needs three items");
        let (first, second, third) = (ids[0], ids[1], ids[2]);
        let binder = b.binders[0].binder.file_id;
        let template = b.note_templates.first().expect("a template").file_id;
        if b.statuses.is_empty() {
            b.statuses.push(BinderStatusFile {
                file_id: 4001,
                uid: uuid::Uuid::from_u128(4001),
                created_at: stamp(),
                updated_at: stamp(),
                name: "Draft".into(),
                category: Default::default(),
                details: String::new(),
            });
        }
        let status = b.statuses[0].file_id;
        if b.assets.is_empty() {
            b.assets.push(AssetFile {
                file_id: 4011,
                created_at: stamp(),
                updated_at: stamp(),
                content_hash: "c0ffee".into(),
                file_name: "cover.png".into(),
                mime_type: "image/png".into(),
                width: 4,
                height: 3,
                byte_size: 12,
                alt: String::new(),
                path: "assets/c0ffee.png".into(),
            });
        }
        let asset = b.assets[0].file_id;
        let resource = b.resources.first().expect("a resource").file_id;
        let tag = b.tags.first().expect("a tag").file_id;
        let comment = |id: u64| CommentFile {
            file_id: id,
            uid: uuid::Uuid::from_u128(id as u128),
            created_at: stamp(),
            updated_at: stamp(),
            kind: common::entities::CommentAnchorKind::Range,
            author_name: "Jane".into(),
            author_initials: "J".into(),
            body: format!("remark {id}"),
            resolved: false,
            orphaned: false,
            orphan_reason: Default::default(),
            range_start: 1,
            range_length: 2,
            quote_prefix: String::new(),
            quote_exact: "ab".into(),
            quote_exact_truncated: false,
            quote_suffix: String::new(),
            block_ordinal_hint: 0,
            replies: vec![CommentReplyFile {
                file_id: id + 1,
                uid: uuid::Uuid::from_u128(id as u128 + 1),
                created_at: stamp(),
                updated_at: stamp(),
                author_name: "Joe".into(),
                author_initials: "J".into(),
                body: format!("answer {id}"),
            }],
        };
        let footnote = |id: u64| FootnoteFile {
            file_id: id,
            uid: uuid::Uuid::from_u128(id as u128),
            created_at: stamp(),
            updated_at: stamp(),
            label: format!("fn{id}"),
            body: format!("note {id}"),
        };

        b.text_replacement_rules = vec![TextReplacementRuleFile {
            file_id: 4101,
            created_at: stamp(),
            updated_at: stamp(),
            trigger: "(c)".into(),
            replacement: "©".into(),
            enabled: true,
        }];
        b.manifest.work.text_replacement_rule_ids = vec![4101];
        if b.manifest.work.tag_ids.is_empty() {
            b.manifest.work.tag_ids = b.tags.iter().map(|t| t.file_id).collect();
        }
        if b.manifest.work.dict_word_ids.is_empty() {
            b.manifest.work.dict_word_ids = b.dict_words.iter().map(|d| d.file_id).collect();
        }
        b.tags[0].creates_in = Some(second);
        b.tags[0].note_template = Some(template);
        b.trash_infos = vec![TrashInfoFile {
            file_id: 4201,
            created_at: stamp(),
            updated_at: stamp(),
            trashed_at: stamp(),
            origin_binder_id: binder as i64,
            trashed_binder: Some(binder),
            trashed_binder_item: Some(third),
        }];
        b.paces = vec![PaceFile {
            file_id: 4301,
            created_at: stamp(),
            updated_at: stamp(),
            book_item: Some(first),
            start_date: "2026-01-01".into(),
            end_date: "2026-06-01".into(),
            weekday_mask: 31,
            active: true,
            holidays: vec![HolidayFile {
                file_id: 4311,
                created_at: stamp(),
                updated_at: stamp(),
                label: "Away".into(),
                start_date: "2026-02-01".into(),
                end_date: None,
            }],
            milestones: vec![MilestoneFile {
                file_id: 4321,
                created_at: stamp(),
                updated_at: stamp(),
                label: "Draft".into(),
                target_item: Some(second),
                target_date: "2026-03-01".into(),
                target_word_count: Some(1000),
                kind: Default::default(),
            }],
        }];
        b.progress_snapshots = vec![ProgressSnapshotFile {
            file_id: 4401,
            created_at: stamp(),
            updated_at: stamp(),
            day: "2026-01-02T00:00:00Z".into(),
            total_word_count: 10,
            total_char_count: Some(50),
            book_item_ids: vec![first, second],
            book_word_counts: vec![4, 6],
            counting_rule: 2,
            baseline_word_count: Some(9),
            baseline_book_word_counts: vec![3, 6],
            joined: vec![JoinedPart {
                state: "0123456789abcdef0123456789abcdef".into(),
                words: 7,
                book_item_ids: vec![second, first],
                book_word_counts: vec![5, 2],
            }],
        }];
        b.orphan_comments = vec![comment(4501)];
        b.orphan_footnotes = vec![footnote(4601)];

        let item = b
            .binders
            .iter_mut()
            .flat_map(|bb| bb.items.iter_mut())
            .find(|it| it.prose.len() > 1)
            .expect("an item with several prose rows");
        let content = *item.prose.keys().next().expect("a prose row");
        item.item.status_id = Some(status);
        item.item.cover_id = Some(asset);
        item.item.resource_ids = vec![resource];
        item.item.reference_ids = vec![second];
        item.item.point_of_view_ids = vec![third];
        item.item.book_ids = vec![first];
        item.item.tag_ids = vec![tag];
        if item.item.inline_contents.is_empty() {
            item.item.inline_contents = vec![InlineContent {
                file_id: 4701,
                uid: uuid::Uuid::from_u128(4701),
                created_at: stamp(),
                updated_at: stamp(),
                activated: true,
                role: common::entities::ContentRole::ChapterTitle,
                text: "One".into(),
            }];
        }
        item.comments.insert(content, vec![comment(4801)]);
        item.footnotes.insert(content, vec![footnote(4901)]);
        b
    }

    /// What each field of the bundle holds, by the field's path (names only: a list's
    /// positions and a map's keys are left out, a map's keys being filed under
    /// `path{}`): every value met under it, as written in JSON.
    ///
    /// Read from the bundle as serialised, so a field added to any of its structs is
    /// here without a line of this module naming it.
    fn leaves(b: &WorkBundle) -> BTreeMap<String, Vec<String>> {
        fn walk(v: &serde_json::Value, path: &str, out: &mut BTreeMap<String, Vec<String>>) {
            use serde_json::Value;
            let mut leaf = |path: &str, text: String| {
                out.entry(path.to_string()).or_default().push(text);
            };
            match v {
                Value::Array(items) if items.is_empty() => leaf(path, "[]".into()),
                Value::Array(items) => items.iter().for_each(|item| walk(item, path, out)),
                Value::Object(fields) if fields.is_empty() => leaf(path, "{}".into()),
                Value::Object(fields) if fields.keys().all(|k| k.parse::<u64>().is_ok()) => {
                    for (key, value) in fields {
                        out.entry(format!("{path}{{}}"))
                            .or_default()
                            .push(key.clone());
                        walk(value, path, out);
                    }
                }
                Value::Object(fields) => {
                    for (name, value) in fields {
                        let below = if path.is_empty() {
                            name.clone()
                        } else {
                            format!("{path}.{name}")
                        };
                        walk(value, &below, out);
                    }
                }
                other => leaf(path, other.to_string()),
            }
        }
        let mut out = BTreeMap::new();
        let json = serde_json::to_value(b).expect("a bundle is written as JSON");
        walk(&json, "", &mut out);
        out.values_mut().for_each(|values| values.sort());
        out
    }

    /// Whether a value written in JSON could be a `file_id`, or the place of one left
    /// empty: a whole number, `null`, an empty list or an empty map.
    fn could_hold_an_id(text: &str) -> bool {
        matches!(text, "null" | "[]" | "{}") || text.parse::<i128>().is_ok()
    }

    /// Every field that could hold a `file_id` and holds none, by its path in
    /// [`leaves`]. A field added to the bundle that is a whole number, an `Option` or
    /// a list, and is not an id, is named here; one that is an id is restated by
    /// `canonicalise_ids` and sent through [`renumber`] instead. Named in neither, it
    /// fails `every_field_that_could_hold_an_id_is_accounted_for`, which is what keeps
    /// a new id from being bound as `_` in `canonicalise_ids` with every test green.
    const HOLDS_NO_ID: &[&str] = &[
        "assets.byte_size",
        "assets.height",
        "assets.width",
        "binders.items.comments.block_ordinal_hint",
        "binders.items.comments.range_length",
        "binders.items.comments.range_start",
        "binders.items.item.aliases",
        "binders.items.item.char_count_goal",
        "binders.items.item.indent",
        "binders.items.item.word_count_goal",
        "carried",
        "manifest.backup_created_at",
        "manifest.backup_of",
        "manifest.format_min_read_version",
        "manifest.format_version",
        "orphan_comments.block_ordinal_hint",
        "orphan_comments.range_length",
        "orphan_comments.range_start",
        "paces.holidays.end_date",
        "paces.milestones.target_word_count",
        "paces.weekday_mask",
        "progress_snapshots.baseline_book_word_counts",
        "progress_snapshots.baseline_word_count",
        "progress_snapshots.book_word_counts",
        "progress_snapshots.counting_rule",
        "progress_snapshots.joined.book_word_counts",
        "progress_snapshots.joined.words",
        "progress_snapshots.total_char_count",
        "progress_snapshots.total_word_count",
        "resources.byte_size",
        "resources.height",
        "resources.width",
        // Lists and maps of rows, empty for some item of the fixture: the ids are in
        // the rows, and a map's keys under `path{}`.
        "binders.items.comments",
        "binders.items.comments.replies",
        "binders.items.footnotes",
        "binders.items.item.inline_contents",
        "binders.items.item.prose_refs",
        "binders.items.prose",
    ];

    /// The fields [`renumber`] changes and no other: read off the bundle, not listed.
    fn renumbered_fields() -> Vec<String> {
        let a = bundle_with_every_id();
        let mut b = a.clone();
        renumber(&mut b, |kind, id| 1_000_000 * kind - id);
        let (before, after) = (leaves(&a), leaves(&b));
        assert_eq!(
            before.keys().collect::<Vec<_>>(),
            after.keys().collect::<Vec<_>>(),
            "a renumbering adds and removes no field"
        );
        before
            .iter()
            .filter(|(path, values)| after[*path] != **values)
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// A field that could hold a `file_id` is either one [`renumber`] changes, and so
    /// one the test below proves `canonicalise_ids` restates, or one named in
    /// [`HOLDS_NO_ID`]. A field added to a struct of the bundle and bound as `_` in
    /// `canonicalise_ids` therefore fails here until somebody says which it is.
    #[test]
    fn every_field_that_could_hold_an_id_is_accounted_for() {
        let renumbered = renumbered_fields();
        let unaccounted: Vec<String> = leaves(&bundle_with_every_id())
            .into_iter()
            .filter(|(_, values)| values.iter().any(|v| could_hold_an_id(v)))
            .map(|(path, _)| path)
            .filter(|path| !renumbered.contains(path) && !HOLDS_NO_ID.contains(&path.as_str()))
            .collect();
        assert!(
            unaccounted.is_empty(),
            "neither renumbered as an id nor named in HOLDS_NO_ID: {unaccounted:#?}"
        );
        let stale: Vec<&&str> = HOLDS_NO_ID
            .iter()
            .filter(|path| !leaves(&bundle_with_every_id()).contains_key(**path))
            .collect();
        assert!(
            stale.is_empty(),
            "HOLDS_NO_ID names fields the bundle lacks: {stale:#?}"
        );
        let both: Vec<&String> = renumbered
            .iter()
            .filter(|path| HOLDS_NO_ID.contains(&path.as_str()))
            .collect();
        assert!(
            both.is_empty(),
            "renumbered, yet named as holding no id: {both:#?}"
        );
    }

    /// Every field [`renumber`] changes holds an id somewhere in the fixture: a
    /// `None` or an empty list would let the line of `canonicalise_ids` that restates
    /// that place be removed unnoticed.
    fn assert_every_id_field_is_set(b: &WorkBundle) {
        let leaves = leaves(b);
        for path in renumbered_fields() {
            let values = &leaves[&path];
            assert!(
                values
                    .iter()
                    .any(|v| v.parse::<u64>().is_ok_and(|id| id != 0)),
                "`{path}` holds no id in the fixture: {values:?}"
            );
        }
    }

    /// A project gathered from the store before a close and after the reopen carries
    /// other ids for the same rows, in another order, and is the same project.
    ///
    /// Each line of `canonicalise_ids` is needed for this to pass: with any one of
    /// them removed (each was, in turn, when this was written) the two hashes differ.
    #[test]
    fn the_fingerprint_does_not_depend_on_file_ids() {
        let a = bundle_with_every_id();
        assert_every_id_field_is_set(&a);
        let mut b = a.clone();
        // Reversed, so two rows of a kind swap their order by id, and salted by kind.
        renumber(&mut b, |kind, id| 1_000_000 * kind - id);
        assert_ne!(a, b, "the renumbering must really change the bundle");
        assert_eq!(
            content_fingerprint(&a),
            content_fingerprint(&b),
            "the same rows under other ids are the same project"
        );
    }

    /// Text kept under a key that names no row of its item still counts, and by what
    /// it says: two such entries used to be ordered by the ids they came under, so the
    /// same bundle from another store hashed otherwise.
    #[test]
    fn entries_no_row_names_are_ordered_by_what_they_hold() {
        let with = |first: u64, second: u64| {
            let mut b = crate::tests::build_bundle(ShapeTag::Folder);
            let item = &mut b.binders[0].items[0];
            item.prose.insert(first, "stray one".into());
            item.prose.insert(second, "stray two".into());
            b
        };
        let base = content_fingerprint(&crate::tests::build_bundle(ShapeTag::Folder));
        let one = content_fingerprint(&with(900_001, 900_002));
        assert_eq!(
            one,
            content_fingerprint(&with(900_002, 900_001)),
            "the ids the strays came under are the store's, not the book's"
        );
        assert_ne!(one, base, "and what they hold still counts");
    }

    /// The other half: what a reference points at is content. Handing an item's prose
    /// to its neighbour, or its tag to another tag, has to move the fingerprint even
    /// though every id in the bundle is restated before hashing.
    #[test]
    fn what_a_file_id_points_at_still_reaches_the_fingerprint() {
        let a = crate::tests::build_bundle(ShapeTag::Folder);
        let base = content_fingerprint(&a);

        // Two items of one binder trade places.
        let mut moved = a.clone();
        let binder = moved
            .binders
            .iter_mut()
            .find(|bb| bb.items.len() > 1)
            .expect("a binder with two items");
        binder.items.swap(0, 1);
        assert_ne!(content_fingerprint(&moved), base, "a moved item is an edit");

        // An item wears another tag.
        assert!(a.tags.len() > 1, "the fixture needs two tags");
        let mut retagged = a.clone();
        let item = retagged
            .binders
            .iter_mut()
            .flat_map(|bb| bb.items.iter_mut())
            .find(|it| it.item.tag_ids.len() == 1)
            .expect("an item with one tag");
        let worn = item.item.tag_ids[0];
        item.item.tag_ids[0] = a
            .tags
            .iter()
            .map(|t| t.file_id)
            .find(|id| *id != worn)
            .expect("another tag");
        assert_ne!(
            content_fingerprint(&retagged),
            base,
            "another tag is an edit"
        );

        // Two prose rows of one item trade their text.
        let mut swapped = a.clone();
        let item = swapped
            .binders
            .iter_mut()
            .flat_map(|bb| bb.items.iter_mut())
            .find(|it| {
                let texts: Vec<&String> = it.prose.values().collect();
                texts.len() > 1 && texts[0] != texts[1]
            })
            .expect("an item with two different prose rows");
        let keys: Vec<u64> = item.prose.keys().copied().collect();
        let first = item.prose[&keys[0]].clone();
        let second = item.prose[&keys[1]].clone();
        item.prose.insert(keys[0], second);
        item.prose.insert(keys[1], first);
        assert_ne!(
            content_fingerprint(&swapped),
            base,
            "traded prose is an edit"
        );
    }

    #[test]
    fn same_content_different_timestamps_and_marker_fingerprints_equally() {
        let a = minimal_bundle("Novel", "2026-01-01T10:00:00Z");
        let mut b = minimal_bundle("Novel", "2026-02-02T22:22:22Z");
        // Marking b as a backup must not change the fingerprint.
        b.manifest.kind = BundleKind::Backup;
        b.manifest.backup_of = Some("/x.skrib".into());
        b.manifest.backup_created_at = Some("2026-02-02T22:22:22Z".into());
        assert_eq!(content_fingerprint(&a), content_fingerprint(&b));
    }

    #[test]
    fn different_content_fingerprints_differently() {
        let a = minimal_bundle("Novel", "2026-01-01T10:00:00Z");
        let b = minimal_bundle("Different Title", "2026-01-01T10:00:00Z");
        assert_ne!(content_fingerprint(&a), content_fingerprint(&b));
    }

    fn footnote(updated: &str, label: &str, body: &str) -> FootnoteFile {
        FootnoteFile {
            file_id: 1,
            uid: common::uid::fixture_uid(1),
            created_at: "2020-01-01T00:00:00Z".into(),
            updated_at: updated.into(),
            label: label.into(),
            body: body.into(),
        }
    }

    fn asset(updated: &str, hash: &str) -> AssetFile {
        AssetFile {
            file_id: 1,
            created_at: "2020-01-01T00:00:00Z".into(),
            updated_at: updated.into(),
            content_hash: hash.into(),
            file_name: "cover.png".into(),
            mime_type: "image/png".into(),
            width: 100,
            height: 100,
            byte_size: 1234,
            alt: String::new(),
            path: "assets/abc123.png".into(),
        }
    }

    /// One item carrying a single anchored footnote, keyed under content `file_id`
    /// 42 — the shape `strip_volatile`'s `it.footnotes` loop walks.
    fn item_with_footnote(footnote: FootnoteFile) -> BundledItem {
        BundledItem {
            item: BinderItemFile {
                status_id: None,
                cover_id: None,
                resource_ids: Vec::new(),
                file_id: 10,
                uid: uuid::Uuid::nil(),
                created_at: "2020-01-01T00:00:00Z".into(),
                updated_at: "2020-01-01T00:00:00Z".into(),
                title: "Scene".into(),
                sub_title: String::new(),
                role: common::entities::BinderItemRole::Item,
                sub_role: common::entities::BinderItemSubRole::Scene,
                label: String::new(),
                activated: true,
                is_favorite: false,
                is_exportable: true,
                exclude_from_numbering: false,
                indent: 0,
                word_count_goal: 0,
                char_count_goal: 0,
                dict_language: vec![],
                aliases: vec![],
                inline_contents: vec![],
                prose_refs: vec![],
                reference_ids: vec![],
                point_of_view_ids: vec![],
                book_ids: vec![],
                tag_ids: vec![],
            },
            prose: BTreeMap::new(),
            comments: BTreeMap::new(),
            footnotes: BTreeMap::from([(42u64, vec![footnote])]),
        }
    }

    /// **Regression for the gap this module's own doc names**: a footnote's
    /// `updated_at` moving alone — orphaned, anchored, and an asset's, all three
    /// shapes `strip_volatile` touches — must not change the fingerprint.
    #[test]
    fn a_footnotes_or_assets_timestamp_alone_does_not_change_the_fingerprint() {
        let mut a = minimal_bundle("Novel", "2026-01-01T10:00:00Z");
        a.orphan_footnotes = vec![footnote("2026-01-01T10:00:00Z", "fn1", "An orphaned note.")];
        a.assets = vec![asset("2026-01-01T10:00:00Z", "abc123")];
        a.binders = vec![BundledBinder {
            binder: BinderFile {
                file_id: 1,
                uid: uuid::Uuid::nil(),
                created_at: "2020-01-01T00:00:00Z".into(),
                updated_at: "2020-01-01T00:00:00Z".into(),
                name: "Manuscript".into(),
                activated: true,
                item_order: vec![10],
            },
            items: vec![item_with_footnote(footnote(
                "2026-01-01T10:00:00Z",
                "fn2",
                "An anchored note.",
            ))],
        }];

        let mut b = a.clone();
        // Every timestamp this test cares about moves — none of the content does.
        b.orphan_footnotes[0].updated_at = "2026-06-15T00:00:00Z".into();
        b.assets[0].updated_at = "2026-06-15T00:00:00Z".into();
        b.binders[0].items[0].footnotes.get_mut(&42).unwrap()[0].updated_at =
            "2026-06-15T00:00:00Z".into();

        assert_eq!(
            content_fingerprint(&a),
            content_fingerprint(&b),
            "a bookkeeping timestamp alone must not change the fingerprint \
             (backup_now's skip-if-unchanged gate would otherwise misfire)"
        );
    }

    /// The positive control for the test above: an orphaned note's actual words
    /// changing DOES have to move the fingerprint, or a real edit would be silently
    /// skipped by the same gate.
    #[test]
    fn a_footnotes_body_changing_does_change_the_fingerprint() {
        let mut a = minimal_bundle("Novel", "2026-01-01T10:00:00Z");
        a.orphan_footnotes = vec![footnote("2026-01-01T10:00:00Z", "fn1", "Original words.")];

        let mut b = a.clone();
        b.orphan_footnotes[0].body = "Rewritten words.".into();

        assert_ne!(content_fingerprint(&a), content_fingerprint(&b));
    }
}
