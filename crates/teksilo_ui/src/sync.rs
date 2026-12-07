// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A project kept where a sync service copies it between two computers: what
//! Skribisto sees of that, and says.
//!
//! The guarantee is elsewhere: every save checks that the project on disk is
//! the one the session knows, and writes nothing otherwise
//! (`work_management::disk_baseline`, answered in `save::DiskChangedBanner`).
//! This feature is what is learned **between** saves:
//!
//! - [`SyncWatchViewModel`] looks at the project every few seconds, keeps a
//!   presence file beside it while it is open, and lists what a sync service
//!   left beside it;
//! - [`SyncNoticesBanner`] says it: open on another computer, another version
//!   kept beside the project, a project that may have been renamed;
//! - [`device`] is which computer this is, and [`local_state`] what this
//!   installation remembers of the copies it was asked about.
//!
//! Its settings page is `settings/panes/sync.rs`, like every settings page.

pub mod device;
pub mod local_state;
pub mod notices;
pub mod siblings;
pub mod sync_watch_vm;
pub mod trusted;

pub use notices::SyncNoticesBanner;
pub use sync_watch_vm::{
    FolderNow, OtherComputer, ProbeNews, Probed, SiblingNotice, SyncPrefs, SyncWatchViewModel,
    leave_all,
};
