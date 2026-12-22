// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The day a merged project is written on, started again from the merged text.
//!
//! Two files of one project brought together (`copy_management`, `project_merge`)
//! keep one row a day of the progress history. A day only one side counted keeps that
//! side's row. A day both counted since their common state, when the files' records
//! prove that state the only latest one and what it showed is at hand (its snapshot, or
//! a part of either row), shows this project's figure plus the copy's less the common
//! state's: exact when the words the two changed that day are different words (the same
//! words written on both sides count twice, the same words taken out on both sides come
//! off twice: a count cannot tell). Otherwise it keeps this project's row, the merge
//! says so, and the file's record names the day as lacking words, so that no later
//! merge counts from it as if it held them (`project_merge`, its progress rows;
//! `Notice::DayKeptMine`; `skrib_format::lineage::ShortDay`). So the words the copy
//! brings in are on the days they were written, or on none: never on another day.
//! Without more, the first record after the merge would count them again: if this
//! project's row for today is the count taken last, today is measured from where it
//! started, and the merged text holds the copy's words on top of it.
//!
//! So the merge writes today's row itself, at the moment it writes everything
//! else, counted on the merged text, by the rule every record is counted by
//! (`count_words`), and measured from it: today keeps its figure as it stands (below
//! nothing included, for a day whose words were taken out past its start), and goes on
//! from the merged total (`record_progress_snapshot_uc::Start::Count`). Words written
//! here earlier today stay counted; the words brought in are not counted as today's.
//! The row is stamped after every row of the history that stays, as every record is,
//! so it is the count taken last. Nothing new is kept in the file: it is one more row.
//! When today is a day the merge joined, the row keeps what it was joined from (its
//! `joined` parts), as every record of a day keeps them.
//!
//! Hand-written, not generated.

use crate::RecordProgressSnapshotDto;
use crate::use_cases::count_words_uc::count_gathered;
use crate::use_cases::record_progress_snapshot_uc::{
    SnapshotReads, SnapshotRows, Start, record_from,
};
use anyhow::{Context, Result};
use chrono::{DateTime, NaiveDate, Utc};
use common::entities::{Footnote, ProgressSnapshot, WorkInfo};
use common::types::EntityId;
use skrib_format::{
    BinderWithItems, FootnoteWithContent, Gathered, ItemWithContents, JoinedPart, LoadedWork,
    ProgressSnapshotFile, WorkBundle,
};
use std::cell::RefCell;

/// The one Work and WorkInfo of the rows [`start_day_again`] records into.
const WORK: EntityId = 1;

/// Record `day`, a calendar day of the writer's, on the text `bundle` holds, as
/// the day a merge is written on (see the module docs): today's rows replaced by
/// one counted on that text, measured from it, stamped after every row.
///
/// Fails only when the bundle does not read as a project, or a row's dates do not
/// read: nothing is changed then.
pub fn start_day_again(bundle: &mut WorkBundle, day: NaiveDate) -> Result<()> {
    let counted = count_gathered(&gathered(&loaded(bundle)?));
    let rows = Rows::of(&bundle.progress_snapshots)?;
    let day = day
        .and_hms_opt(0, 0, 0)
        .context("midnight of the day")?
        .and_utc();
    record_from(
        &rows,
        &RecordProgressSnapshotDto {
            work_id: WORK,
            day,
            total_word_count: counted.total_word_count,
            total_char_count: counted.total_char_count,
            book_item_ids: counted.book_item_ids,
            book_word_counts: counted.book_word_counts,
        },
        Start::Count,
    )?;
    bundle.progress_snapshots = rows.into_files(&bundle.progress_snapshots);
    Ok(())
}

/// `bundle` as a load reads it, without its stored files, pictures, history and
/// lineage, which a count does not read and which may be large.
fn loaded(bundle: &mut WorkBundle) -> Result<LoadedWork> {
    let asset_blobs = std::mem::take(&mut bundle.asset_blobs);
    let resource_blobs = std::mem::take(&mut bundle.resource_blobs);
    let history = std::mem::take(&mut bundle.history);
    let lineage = std::mem::take(&mut bundle.lineage);
    let light = bundle.clone();
    bundle.asset_blobs = asset_blobs;
    bundle.resource_blobs = resource_blobs;
    bundle.history = history;
    bundle.lineage = lineage;
    skrib_format::bundle_to_loaded(light, "").context("reading the merged project to count it")
}

/// What a count reads of `loaded`: the Work, every binder's items in order with
/// their texts, and the footnotes with the text they are anchored in. The Work's,
/// binders', items' and texts' ids are the file's, as `loaded` has them, so the Books
/// a count names are the file's items. A footnote has no file id in `loaded`: each is
/// numbered here from 1, an id nothing reads, since a count finds a footnote's item
/// by the text it is anchored in (`content`, a file id).
fn gathered(loaded: &LoadedWork) -> Gathered {
    let binders = loaded
        .binders
        .iter()
        .map(|b| BinderWithItems {
            binder: b.binder.clone(),
            items: b
                .items
                .iter()
                .map(|i| ItemWithContents {
                    item: i.item.clone(),
                    contents: i.contents.clone(),
                })
                .collect(),
        })
        .collect();
    let footnotes = loaded
        .footnotes
        .iter()
        .zip(1..)
        .map(|(f, id)| FootnoteWithContent {
            footnote: Footnote {
                id,
                created_at: f.created_at,
                updated_at: f.updated_at,
                uid: f.uid,
                content: f.content,
                label: f.label.clone(),
                body: f.body.clone(),
            },
        })
        .collect();
    Gathered {
        work: loaded.work.clone(),
        tags: Vec::new(),
        dict_words: Vec::new(),
        text_replacement_rules: Vec::new(),
        note_templates: Vec::new(),
        statuses: Vec::new(),
        assets: Vec::new(),
        resources: Vec::new(),
        smart_punctuation: None,
        trash_infos: Vec::new(),
        paces: Vec::new(),
        progress_snapshots: Vec::new(),
        comments: Vec::new(),
        footnotes,
        binders,
        work_info: None,
    }
}

/// The rows of a file's history as a record reads and writes them: the n-th row of
/// the file has the id n + 1, a row made by the record the next free one.
struct Rows {
    rows: RefCell<Vec<ProgressSnapshot>>,
    ids: RefCell<Vec<EntityId>>,
}

impl Rows {
    fn of(files: &[ProgressSnapshotFile]) -> Result<Self> {
        let at = |s: &str| -> Result<DateTime<Utc>> {
            Ok(DateTime::parse_from_rfc3339(s)
                .with_context(|| format!("reading the date '{s}' of a progress row"))?
                .with_timezone(&Utc))
        };
        let rows = files
            .iter()
            .zip(1..)
            .map(|(f, id)| {
                let mut row = ProgressSnapshot {
                    id,
                    created_at: at(&f.created_at)?,
                    updated_at: at(&f.updated_at)?,
                    day: at(&f.day)?,
                    total_word_count: f.total_word_count,
                    total_char_count: f.total_char_count,
                    book_item_ids: f.book_item_ids.clone(),
                    book_word_counts: f.book_word_counts.clone(),
                    counting_rule: f.counting_rule,
                    baseline_word_count: f.baseline_word_count,
                    baseline_book_word_counts: f.baseline_book_word_counts.clone(),
                    ..Default::default()
                };
                JoinedPart::onto_row(&f.joined, &mut row);
                Ok(row)
            })
            .collect::<Result<Vec<_>>>()?;
        let ids = rows.iter().map(|r| r.id).collect();
        Ok(Rows {
            rows: RefCell::new(rows),
            ids: RefCell::new(ids),
        })
    }

    /// The rows the history holds now, in its order, as the file writes them. A row
    /// that was in `before` keeps its file id; a new one takes the next free one.
    fn into_files(self, before: &[ProgressSnapshotFile]) -> Vec<ProgressSnapshotFile> {
        let rows = self.rows.into_inner();
        let mut next = before.iter().map(|f| f.file_id).max().unwrap_or(0);
        self.ids
            .into_inner()
            .into_iter()
            .filter_map(|id| rows.iter().find(|r| r.id == id))
            .map(|r| {
                let file_id = usize::try_from(r.id - 1)
                    .ok()
                    .and_then(|n| before.get(n))
                    .map(|f| f.file_id)
                    .unwrap_or_else(|| {
                        next += 1;
                        next
                    });
                ProgressSnapshotFile {
                    file_id,
                    created_at: r.created_at.to_rfc3339(),
                    updated_at: r.updated_at.to_rfc3339(),
                    day: r.day.to_rfc3339(),
                    total_word_count: r.total_word_count,
                    total_char_count: r.total_char_count,
                    book_item_ids: r.book_item_ids.clone(),
                    book_word_counts: r.book_word_counts.clone(),
                    counting_rule: r.counting_rule,
                    baseline_word_count: r.baseline_word_count,
                    baseline_book_word_counts: r.baseline_book_word_counts.clone(),
                    joined: JoinedPart::of_row(r),
                }
            })
            .collect()
    }
}

impl SnapshotReads for Rows {
    fn all_work_info(&self) -> Result<Vec<WorkInfo>> {
        Ok(vec![WorkInfo {
            id: WORK,
            work: Some(WORK),
            ..Default::default()
        }])
    }
    fn snapshot_ids(&self, _work_info: &EntityId) -> Result<Vec<EntityId>> {
        Ok(self.ids.borrow().clone())
    }
    fn snapshots(&self, ids: &[EntityId]) -> Result<Vec<Option<ProgressSnapshot>>> {
        let rows = self.rows.borrow();
        Ok(ids
            .iter()
            .map(|id| rows.iter().find(|r| r.id == *id).cloned())
            .collect())
    }
}

impl SnapshotRows for Rows {
    fn create_snapshot(&self, row: &ProgressSnapshot) -> Result<ProgressSnapshot> {
        let mut rows = self.rows.borrow_mut();
        let id = rows.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        let created = ProgressSnapshot { id, ..row.clone() };
        rows.push(created.clone());
        Ok(created)
    }
    fn set_snapshot_ids(&self, _work_info: &EntityId, ids: &[EntityId]) -> Result<()> {
        *self.ids.borrow_mut() = ids.to_vec();
        Ok(())
    }
    fn remove_snapshots(&self, ids: &[EntityId]) -> Result<()> {
        self.rows.borrow_mut().retain(|r| !ids.contains(&r.id));
        Ok(())
    }
    fn update_snapshot(&self, row: &ProgressSnapshot) -> Result<()> {
        if let Some(r) = self.rows.borrow_mut().iter_mut().find(|r| r.id == row.id) {
            *r = row.clone();
        }
        Ok(())
    }
}
