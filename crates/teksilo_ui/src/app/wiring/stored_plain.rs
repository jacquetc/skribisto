// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Telling the writer that a text was not stored as written.
//!
//! A text an editor holds can be more than a project can hold (see
//! `crate::shared::storable`). An item's own text says so in a banner above its
//! editor. The other stores have no such place: a footnote, a comment or a reply, a
//! note template, a story-bible entry, the halves of a split, a text joined onto
//! another. Each is written by a model that shows nothing, so `storable::body` leaves
//! a notice, and it is shown here, on the change that store publishes.
//!
//! A text that could not be stored at all changes nothing, so there is no change
//! to show its notice on: that one is shown as it is refused
//! (`storable::show_refusals_in`).
//!
//! One notice is waiting at most, and the first window to see a change takes it. It
//! is addressed to the Work of that window, which every window onto the same project
//! shares.

use teksilo::prelude::*;

use frontend::common::event::{DirectAccessEntity, EntityEvent, Event, Origin};

use crate::app_ids::AppIds;
use crate::shared::storable;

pub(in crate::app) fn install(ctx: &mut BuildContext, ids: &AppIds) {
    // A text not stored at all publishes no change to show its notice on: it is
    // shown as it is refused.
    if let Some(registry) = ctx.app_state::<teksilo::widgets::ToastRegistry>().cloned() {
        ctx.own_handle(storable::show_refusals_in(registry, ids.clone()));
    }
    let entities: [fn(EntityEvent) -> DirectAccessEntity; 5] = [
        DirectAccessEntity::Content,
        DirectAccessEntity::Footnote,
        DirectAccessEntity::Comment,
        DirectAccessEntity::CommentReply,
        DirectAccessEntity::NoteTemplate,
    ];
    for entity in entities {
        for event in [EntityEvent::Created, EntityEvent::Updated] {
            let ids = ids.clone();
            ctx.subscribe_event_with_ctx(
                Origin::DirectAccess(entity(event)),
                move |_e: &Event, c| storable::show_waiting(&ids, c),
            );
        }
    }
}
