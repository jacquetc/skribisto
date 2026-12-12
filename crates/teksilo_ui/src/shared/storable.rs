// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Djot on its way into the store, as a project can hold it.
//!
//! A load holds every piece of Djot a project stores to one check
//! (`skrib_format::djot_depth`): a row's text, a comment's body and each reply's, a
//! footnote's, a note template's. One piece past it and the project does not open. An
//! editor can hold more than that check accepts, and so can a text put together from
//! two stored ones, so each write of Djot that did not come out of the store unchanged
//! goes through [`body`] first: the rule a row's own text is stored by
//! (`skrib_format::convert::storable_djot`), which keeps every block a load accepts
//! as it is written and the others as their words.

/// `djot` as the project can hold it: unchanged when a load accepts it, and
/// otherwise with the blocks a load refuses written as their words alone.
///
/// `None`, with a line on stderr naming `what`, for the one text that rule cannot
/// store: nested past a thousand levels, where its words cannot be told from its
/// markers. Nothing is to be written then, and the row keeps what it held.
pub(crate) fn body(what: &str, djot: &str) -> Option<String> {
    match skrib_format::convert::storable_djot(djot.to_string()) {
        Ok(stored) => {
            if stored.flattened {
                eprintln!(
                    "{what}: part of the text is past what a project can hold as \
                     formatted text, so that part is stored as its words alone"
                );
            }
            Some(stored.djot)
        }
        Err(e) => {
            eprintln!("{what}: not stored: {e}");
            None
        }
    }
}
