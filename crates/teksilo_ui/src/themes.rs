// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Themes: the colours of the interface and of distraction-free mode.
//!
//! One library serves both. A [`ThemeSpec`] is a light or dark appearance and
//! up to twelve colours; [`derive`](derive::derive) works the rest out over the
//! running design language's own palette. Three settings each name a theme
//! from the library: the interface's light theme, its dark theme, and the
//! theme of distraction-free mode.
//!
//! | module | holds |
//! |---|---|
//! | [`spec`] | what a theme is |
//! | [`color`] | hex, OKLab, and the three moves of the derivation |
//! | [`mod@derive`] | from twelve colours to teksilo's palette |
//! | [`contrast`] | what a theme is told about its own colours |
//! | [`builtins`] | the themes the app ships |
//! | [`mod@format`] | a theme as text: export, import, the library's entries |
//! | [`paint`] | from a theme to the teksilo `Theme` of a window |
//!
//! [`ThemesViewModel`] holds the library and is what the rest of the app talks
//! to. The file behind it is [`crate::models::ThemesService`].

pub mod builtins;
pub mod color;
pub mod contrast;
pub mod derive;
pub mod format;
pub mod paint;
pub mod spec;
mod themes_vm;

pub use spec::{Appearance, Seed, Seeds, ThemeSpec};
pub use themes_vm::{
    ApplyThemes, Choice, ExportFailure, ImportFailure, ImportSummary, ThemesViewModel, unique_name,
};
