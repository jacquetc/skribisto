// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Where a new binder item lands: [`binder_ordering::placement`], re-exported under the
//! path every view-model already imports. The rules moved down so that
//! `binder_item_management::create_item` and `reindent` place and gate exactly as the
//! outline, the stream and the corkboard do; they are tested there.

pub use binder_ordering::placement::*;
