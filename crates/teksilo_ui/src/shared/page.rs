// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The page: the sheet of paper the manuscript is written on, and the ink it is
//! written in.
//!
//! Not a view-model (it owns no state): the one place that says which theme tokens
//! are the page and which are the interface, so a writer who sets a cream page sees
//! every manuscript surface cream and no settings field or list.
//!
//! The page is teksilo's `editor_bg` ([`PAGE`]) and the ink `editor_fg` ([`INK`]).
//! They are tokens of their own, apart from the fields' `surface_content` and the
//! interface's `text_primary`, so a theme can set them apart (see
//! [`themes::derive`](crate::themes)). The stock themes put the page on the fields'
//! colour, so on those nothing painted through here looks any different.
//!
//! **What is page.** The body of an editor tab on a segment that shows the
//! manuscript's own text (`segments::is_manuscript_segment`), the writing column, a
//! synopsis box, and the read-only views of a manuscript's text: a version
//! comparison, the Timeline's pages, the document importer's comparison, the search
//! preview band and an entry's text in the story bible modal.
//!
//! **What is not.** Fields, lists and every settings surface; the docks' chrome; the
//! selected editor tab, a corkboard card and a Help topic, which are built of
//! interface widgets and stay on the interface's surfaces; a comment card, which has
//! its own palette worked out *against* the page
//! ([`CommentPalette::for_surface`](crate::comments::CommentPalette::for_surface)).
//!
//! **Text on the page is never the interface's.** `TextRole::Primary` and
//! `TextRole::Secondary` are kept readable on the window, the panels and the
//! fields, and nothing says they read on the page: a theme may put a light grey
//! caption on a mid-grey sheet. Whatever is written straight on the page takes
//! [`INK`], or [`PAGE_CAPTION`] where the interface would use a secondary or a
//! disabled colour. A control with a fill of its own (a field, a button, a chip)
//! is on its fill, not on the page, and keeps the interface's roles.
//!
//! **Colours captured once go stale.** A theme change repaints the tree without
//! rebuilding it, so a colour read from `ctx.theme()` at build and handed to
//! something that keeps it (a highlight layer on a document, a palette) stays the
//! old one. [`on_theme_colors`] runs a closure now and again on every theme change.

use teksilo::prelude::{BuildContext, SurfaceRole, TextRole};
use teksilo::text_document::{Color as DocColor, HighlightFormat};
use teksilo::tokens::{Color, ColorTokens};

/// The surface the manuscript is written on.
pub const PAGE: SurfaceRole = SurfaceRole::EditorBg;

/// The colour the manuscript is written in, on [`PAGE`].
///
/// A `RichTextEditor` that is given no `text_color` already paints with it, so
/// most editors need not name it.
pub const INK: TextRole = TextRole::EditorFg;

/// A quieter line written straight on [`PAGE`]: the heading above the prose, an
/// empty page's one sentence, a total under a title.
///
/// Teksilo's `editor_gutter_fg`, which the framework reads only for a code
/// editor's line numbers. `themes::derive` works it out from the page and the
/// ink and holds it readable on the page; on a theme that sets no page it is
/// the interface's secondary text exactly.
pub const PAGE_CAPTION: TextRole = TextRole::EditorGutterFg;

/// The page's colour in `colors`.
pub fn page(colors: &ColorTokens) -> Color {
    PAGE.resolve(colors)
}

/// The ink's colour in `colors`.
pub fn ink(colors: &ColorTokens) -> Color {
    INK.resolve(colors)
}

/// Run `f` with the theme's colours now, and again every time the theme changes.
///
/// For a colour handed to something that keeps it rather than resolving a role at
/// every paint: a highlight layer, a palette, a squiggle. The repeat is scoped to
/// this build, like any `ctx.effect`, so a rebuild replaces it rather than adding a
/// second one.
pub fn on_theme_colors(ctx: &mut BuildContext, f: impl Fn(&ColorTokens) + 'static) {
    f(&ctx.theme().colors);
    let theme = ctx.theme_signal();
    ctx.effect(&theme, move |t| f(&t.colors));
}

/// A theme colour (components 0..1) as a document colour (0..255), alpha kept.
pub fn doc_color(c: Color) -> DocColor {
    let to_u8 = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    DocColor::rgba(to_u8(c.r()), to_u8(c.g()), to_u8(c.b()), to_u8(c.a()))
}

/// The two formats a find session paints its matches in: the current one solid in
/// the accent with on-accent text, the others in the subtle accent tint, which keeps
/// the ink.
///
/// One definition for the find banner and the search preview band, which draw the
/// same search over the same prose.
pub fn find_formats(colors: &ColorTokens) -> (HighlightFormat, HighlightFormat) {
    let current = HighlightFormat {
        background_color: Some(doc_color(SurfaceRole::Accent.resolve(colors))),
        foreground_color: Some(doc_color(TextRole::OnAccent.resolve(colors))),
        ..Default::default()
    };
    let other = HighlightFormat {
        background_color: Some(doc_color(SurfaceRole::AccentSubtle.resolve(colors))),
        ..Default::default()
    };
    (current, other)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A palette whose page is not its fields and whose ink is not its text, as in
    /// Space Opera, where the page is lighter than the fields and the window.
    pub(crate) fn split_colors() -> ColorTokens {
        let mut c = ColorTokens::dark_default();
        c.surface_main = Color::from_hex("#313131");
        c.surface_content = Color::from_hex("#525252");
        c.editor_bg = Color::from_hex("#6e6e6e");
        c.text_primary = Color::from_hex("#f0f0f0");
        c.editor_fg = Color::from_hex("#ffe0b0");
        c
    }

    #[test]
    fn the_page_is_editor_bg_and_the_ink_editor_fg_not_the_fields() {
        let c = split_colors();
        assert_eq!(page(&c), c.editor_bg);
        assert_ne!(page(&c), c.surface_content);
        assert_eq!(ink(&c), c.editor_fg);
        assert_ne!(ink(&c), c.text_primary);
    }

    #[test]
    fn the_find_formats_follow_the_colours_they_are_given() {
        let light = ColorTokens::light_default();
        let mut moved = light.clone();
        moved.accent = Color::from_hex("#aa3300");
        assert_ne!(find_formats(&light).0, find_formats(&moved).0);
        assert_eq!(
            find_formats(&moved).0.background_color,
            Some(doc_color(moved.accent))
        );
    }

    #[test]
    fn a_document_colour_keeps_its_alpha() {
        let c = Color::from_hex("#336699").with_alpha(0.5);
        let d = doc_color(c);
        assert_eq!(d, DocColor::rgba(0x33, 0x66, 0x99, 128));
    }
}
