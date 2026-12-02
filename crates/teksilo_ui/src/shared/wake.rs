// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! One door for asking a window to wake at a given instant.
//!
//! `ctx.wake_at_handle()` hands out **one cell per window**: the single deadline
//! the event loop sleeps until. Every timer in that window shares it: the
//! autosave debounce, the interval backup, the writing-session clock, the save
//! spinner, the search debounce, the status bar's tip.
//!
//! Writing the cell with a plain `set` therefore replaces whatever another timer
//! asked for, and when the replacement is the *later* instant the earlier timer
//! is not woken. The call sites all did that. Read from the code, and not
//! reproduced in a running window: on every frame tick the autosave effect asked
//! for a wake 1.5 s out, and the interval-backup effect, registered after it,
//! overwrote that with its own deadline hours away. With no other event to wake
//! the window in that second and a half, the save would wait for the next one.
//!
//! [`request`](crate::shared::wake::request) keeps the earlier of the two. The
//! cost of being wrong in that direction is one wake that finds nothing due,
//! after which each timer asks again for its own deadline. Nothing in this crate
//! should write the cell any other way.
//!
//! teksilo merges the same way inside `WidgetTree::request_wake_at`, which a
//! frame-tick effect cannot reach in 0.30.2, the version this crate is pinned
//! to. The release after it has `teksilo::core::wake::request_wake_at`, taking
//! the cell: the body below then becomes a call to it and no call site changes.

use std::cell::Cell;
use std::time::Instant;

/// Ask for the window to wake at `at`, unless it is already due to wake sooner.
pub(crate) fn request(wake: &Cell<Option<Instant>>, at: Instant) {
    let merged = match wake.get() {
        Some(existing) if existing <= at => existing,
        _ => at,
    };
    wake.set(Some(merged));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn an_empty_cell_takes_the_deadline() {
        let wake = Cell::new(None);
        let at = Instant::now() + Duration::from_secs(60);
        request(&wake, at);
        assert_eq!(wake.get(), Some(at));
    }

    #[test]
    fn a_later_request_does_not_push_an_earlier_one_back() {
        // The autosave and interval-backup interleaving from the module docs: the
        // debounce asks first, the backup timer second, and the debounce must
        // still be the instant the window wakes at.
        let wake = Cell::new(None);
        let now = Instant::now();
        let autosave = now + Duration::from_millis(1500);
        let backup = now + Duration::from_secs(2 * 60 * 60);
        request(&wake, autosave);
        request(&wake, backup);
        assert_eq!(wake.get(), Some(autosave));
    }

    #[test]
    fn an_earlier_request_replaces_a_later_one() {
        let wake = Cell::new(None);
        let now = Instant::now();
        let backup = now + Duration::from_secs(2 * 60 * 60);
        let autosave = now + Duration::from_millis(1500);
        request(&wake, backup);
        request(&wake, autosave);
        assert_eq!(wake.get(), Some(autosave));
    }
}
