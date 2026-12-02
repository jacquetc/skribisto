// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Tips: one short sentence about the application, shown in the status bar when
//! a project opens, and on request from the Help menu.
//!
//! ## What the feature promises
//!
//! - **One tip per launch.** The first project window of the process shows one;
//!   a second window, or a second project, does not start another. A writer who
//!   never quits sees one tip, which is the point: this is a whisper at the
//!   door, not a ticker.
//! - **It leaves by itself** after [`TIP_DWELL`], counted only while the tip can
//!   actually be read (see [`clock`]).
//! - **It never repeats until it has to.** [`rotation`] shows the tips in the
//!   catalogue's own order, each once, and only then starts again with the one
//!   shown longest ago.
//! - **It never says something false.** A tip names a key by asking the window
//!   what that command is bound to *now* ([`catalogue::Keys`]), so a rebound chord is shown
//!   as rebound and a Mac is shown ⌘. A tip whose command has no key at all, or
//!   whose advice the writer has already followed, is passed over
//!   ([`catalogue::TipSpec::text`], [`catalogue::TipSpec::shown_when`]).
//!
//! ## The four parts
//!
//! - [`catalogue`]: what the tips are. Data, in a curated order.
//! - [`rotation`]: which one is next. Pure.
//! - [`clock`]: how long it has left. Pure, the clock is passed in.
//! - [`tips_vm`]: the one state every window shows, a process global for the
//!   reason `crate::updates::update_vm` gives for its own.
//!
//! The view is `crate::statusbar::tip_line`.
//!
//! ## Why there is no registry for tips from outside this workspace
//!
//! The catalogue is shaped like `crate::help`'s topics on purpose, so adding
//! one is a small change. It is not added now because nothing would call it: a
//! slot with no consumer is an interface nobody has tested.

use std::time::Duration;

pub mod catalogue;
pub mod clock;
pub mod rotation;
pub mod tips_vm;

#[cfg(test)]
mod tests;

pub use tips_vm::{TipsViewModel, view_model};

/// How long a tip stays, counted while it is readable.
pub const TIP_DWELL: Duration = Duration::from_secs(60);

/// How long after a project has opened the startup tip waits before appearing.
///
/// Opening a project is already the busiest moment the window has: the pace
/// summary may open, a missing dictionary or an unsigned comment may raise a
/// message, a screen reader is reading the window's name. A tip that arrived in
/// the same instant would be one voice among four. It waits for them.
pub const STARTUP_DELAY: Duration = Duration::from_secs(8);
