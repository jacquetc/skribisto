// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Layer A — reactive **single-entity** handles (`SingleX`).
//!
//! A *single* mirrors Qleany's C++ `SingleWork`: it holds one entity by id,
//! exposes that entity's fields as reactive `Signal`s (plus
//! [`LoadingStatus`]/`error_message`/`dirty`), **auto-refreshes** from the
//! backend when the entity's `Updated` event fires, and writes edits back via
//! `save()`. Singles sit beside [`models`](crate::models) (which adapt
//! *collections*); together they are the reactive read/write surface the
//! view-models and widgets bind to instead of ad-hoc `get_*` command calls.
//!
//! Each single lives in its own file holding BOTH a real and a mock definition of
//! the same-named type, behind two `#[cfg]`-gated `mod imp` blocks with identical
//! public signatures, then `pub use imp::Name` — so **no `#[cfg]` ever leaks into
//! consuming code**. Parity is enforced by building both feature modes. This is
//! the reference shape for a future Qleany generator (it also generates the C++
//! singles today).
//!
//! Singles point at the ids held in [`AppIds`](crate::app_ids) and are re-pointed
//! on each `LoadWork`; their event subscriptions are installed once from a
//! long-lived widget's `build` via `wire(ctx)` (see `App::build`).

mod single_asset;
mod single_binder;
mod single_binder_item;
mod single_content;
mod single_corkboard_card;
mod single_dict_word;
mod single_milestone;
mod single_smart_punctuation;
mod single_work;
mod single_work_info;

pub use single_asset::SingleAsset;
pub use single_binder::SingleBinder;
pub use single_binder_item::SingleBinderItem;
pub use single_content::SingleContent;
#[cfg(feature = "mocks")]
pub use single_content::mock_content_id;
pub use single_corkboard_card::SingleCorkboardCard;
pub use single_dict_word::SingleDictWord;
pub use single_milestone::SingleMilestone;
pub use single_smart_punctuation::SingleSmartPunctuation;
pub use single_work::SingleWork;
pub use single_work_info::SingleWorkInfo;

/// Whether a `Work` event is about `work_id`, the Work a card belongs to. An event
/// that names no id is about every Work; a card with no Work answers to none.
pub(crate) fn is_for_work(event: &frontend::common::event::Event, work_id: Option<u64>) -> bool {
    match work_id {
        Some(id) => event.ids.is_empty() || event.ids.contains(&id),
        None => false,
    }
}

/// Loading lifecycle of a single, mirroring the C++ `SingleWork::LoadingStatus`.
///
/// `Loading`/`Error` are only reached on the real backend path; the `allow`
/// keeps the mock build (which stays `Loaded`) warning-free.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LoadingStatus {
    /// No id set, or the entity was removed.
    #[default]
    Unloaded,
    /// A fetch is in flight.
    Loading,
    /// Data is current.
    Loaded,
    /// The last fetch or save failed (see `error_message`).
    Error,
}

#[cfg(test)]
mod tests {
    use super::is_for_work;
    use frontend::common::event::{DirectAccessEntity, EntityEvent, Event, Origin};

    fn work_updated(ids: &[u64]) -> Event {
        Event {
            origin: Origin::DirectAccess(DirectAccessEntity::Work(EntityEvent::Updated)),
            ids: ids.to_vec(),
            data: None,
        }
    }

    #[test]
    fn a_card_answers_to_its_own_work_only() {
        assert!(is_for_work(&work_updated(&[7]), Some(7)));
        assert!(is_for_work(&work_updated(&[3, 7]), Some(7)));
        assert!(
            !is_for_work(&work_updated(&[3]), Some(7)),
            "a change to another Work"
        );
        assert!(
            is_for_work(&work_updated(&[]), Some(7)),
            "an event naming no id is about all"
        );
        assert!(
            !is_for_work(&work_updated(&[7]), None),
            "a card with no Work"
        );
    }
}
