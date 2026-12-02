// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Every row that is created is dated.
//!
//! Every entity has a `created_at` and an `updated_at`, and nearly every caller that
//! creates one builds its DTO with `..Default::default()`, which leaves both at
//! 1970-01-01. The row was then saved as made on that day, and anything that asked "what
//! did I add last" had nothing to go by.
//!
//! So the date is a property of the creation boundary, not of each call site: the four
//! generic create use cases (`direct_access::use_cases::create` and `create_orphan`),
//! which every entity controller goes through, call [`dated_now`] on what they are
//! handed. Their entity type must be [`Dated`], so an entity added later cannot be left
//! out: it does not compile until it is in the list below.
//!
//! - A date the caller supplied is kept: an import's, a row made again with its first
//!   date.
//! - An empty one becomes now, and `updated_at` is never before `created_at`.
//! - Redo creates the rows the first run made, so they keep the date of that run.
//! - **Loading a project does not come through here** (it writes through its unit of
//!   work), so a row saved with the empty date keeps it. Nothing knows when it was made,
//!   and "now" would be a lie told again at each opening. Readers treat the empty date
//!   as no date; see [`is_unset`].
//!
//! Hand-written, not generated.

use chrono::{DateTime, Utc};

/// A row with the two dates every entity carries.
pub trait Dated {
    fn created_at(&self) -> DateTime<Utc>;
    fn updated_at(&self) -> DateTime<Utc>;
    fn set_created_at(&mut self, at: DateTime<Utc>);
    fn set_updated_at(&mut self, at: DateTime<Utc>);
}

/// Whether `stamp` is the empty date, the default a caller leaves when it gives none.
pub fn is_unset(stamp: DateTime<Utc>) -> bool {
    stamp == DateTime::<Utc>::default()
}

/// `entities` as they are to be created: each with no date of its own made at `now`.
pub fn dated_at<E: Dated + Clone>(entities: &[E], now: DateTime<Utc>) -> Vec<E> {
    entities
        .iter()
        .cloned()
        .map(|mut e| {
            if is_unset(e.created_at()) {
                e.set_created_at(now);
            }
            if is_unset(e.updated_at()) || e.updated_at() < e.created_at() {
                e.set_updated_at(e.created_at());
            }
            e
        })
        .collect()
}

/// [`dated_at`] this moment.
pub fn dated_now<E: Dated + Clone>(entities: &[E]) -> Vec<E> {
    dated_at(entities, Utc::now())
}

macro_rules! dated {
    ($($entity:ident),+ $(,)?) => {$(
        impl Dated for crate::entities::$entity {
            fn created_at(&self) -> DateTime<Utc> {
                self.created_at
            }
            fn updated_at(&self) -> DateTime<Utc> {
                self.updated_at
            }
            fn set_created_at(&mut self, at: DateTime<Utc>) {
                self.created_at = at;
            }
            fn set_updated_at(&mut self, at: DateTime<Utc>) {
                self.updated_at = at;
            }
        }
    )+};
}

dated!(
    Root,
    System,
    WorkInfo,
    ProgressSnapshot,
    Search,
    SearchResult,
    RecentWork,
    Work,
    SmartPunctuation,
    TrashInfo,
    Pace,
    Holiday,
    Milestone,
    Comment,
    Footnote,
    CommentReply,
    Binder,
    BinderItem,
    BinderTag,
    BinderStatus,
    Content,
    DictWord,
    TextReplacementRule,
    NoteTemplate,
    Asset,
    Resource,
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::BinderItem;
    use chrono::TimeZone;

    fn day(n: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, n, 12, 0, 0)
            .single()
            .unwrap_or_default()
    }

    #[test]
    fn a_row_with_no_date_is_made_now() {
        let made = dated_at(&[BinderItem::default()], day(5));
        assert_eq!(made[0].created_at, day(5));
        assert_eq!(made[0].updated_at, day(5));
    }

    #[test]
    fn a_date_the_caller_gave_is_kept() {
        let imported = BinderItem {
            created_at: day(2),
            updated_at: day(3),
            ..Default::default()
        };
        let made = dated_at(&[imported], day(5));
        assert_eq!((made[0].created_at, made[0].updated_at), (day(2), day(3)));
    }

    /// Only the first date given: the row was not changed before it was made.
    #[test]
    fn a_row_is_never_updated_before_it_was_made() {
        let only_made = BinderItem {
            created_at: day(2),
            ..Default::default()
        };
        assert_eq!(dated_at(&[only_made], day(5))[0].updated_at, day(2));
        let only_updated = BinderItem {
            updated_at: day(3),
            ..Default::default()
        };
        let made = dated_at(&[only_updated], day(5));
        assert_eq!((made[0].created_at, made[0].updated_at), (day(5), day(5)));
    }
}
