// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! From a theme's few colours to the whole palette teksilo paints with.
//!
//! [`derive()`] starts from the running design language's light or dark palette
//! (the *stock*) and rewrites only what the theme's colours reach. Four rules
//! hold, and the tests at the bottom of this file pin each one.
//!
//! 1. **A theme that sets nothing changes nothing.** Every rule answers the
//!    stock colour when none of what it reads has moved, so there is no
//!    rounding to accumulate and no special case for the empty theme.
//! 2. **A colour the writer sets is painted as set.** The one exception is the
//!    floor of rule 4.
//! 3. **A colour worked out from theirs is never harder to read than the stock
//!    one was.** A derived text colour is brought to the contrast the stock
//!    pair had, or to WCAG's figure when the stock pair did better than that.
//!    The stock palettes miss some of WCAG's figures themselves (IntUI Light's
//!    accent is 2.3:1 on its window), and a theme that changes the accent must
//!    not have its borders repainted for it. Where one text has to be read on
//!    surfaces too far apart for any colour to manage (a mid-grey window with
//!    lighter panels and darker fields), it comes as close as a colour can.
//! 4. **The interface stays readable.** Interface text is kept at 3:1 at least
//!    against the window, the panels and the fields, even when the writer
//!    picked otherwise: with less, the Settings page that could undo the
//!    choice cannot be read. [`Derived::floored`] says when that happened. The
//!    page and its ink are the writer's own business and are only warned about
//!    (see [`contrast`](super::contrast)).
//!
//! ## The page
//!
//! The page is `editor_bg`, a token of its own, so a theme can make the page
//! differ from the lists and fields around it. The stock palettes do not all
//! agree with what Skribisto has always painted there, which is
//! `surface_content`, so the stock value of `editor_bg` is ignored: an unset
//! page is the fields' colour, under every design language.

use teksilo::tokens::{Color, ColorTokens};

use super::color::{blend_like, least_contrast, lift, offset, over, quantize, tint_like, to_oklab};
use super::spec::{Seed, Seeds};

/// WCAG 2.2 SC 1.4.3: body text against its background.
pub const TEXT_CONTRAST: f32 = 4.5;
/// WCAG 2.2 SC 1.4.11: a control's boundary, a focus ring, a caret.
pub const GRAPHIC_CONTRAST: f32 = 3.0;
/// What interface text is held to whatever the theme says (rule 4).
pub const INTERFACE_FLOOR: f32 = 3.0;

/// How far a caret band nobody chose moves the page toward the ink.
///
/// Toward the ink, so it lightens a dark page and darkens a light one with one
/// number. Small enough not to pass for a selection, large enough to be seen on
/// a page that is nearly white.
const DERIVED_BAND_MIX: f32 = 0.1;

/// The least alpha a text selection is thinned to when the ink cannot be read
/// through it. Below this the selection itself can no longer be seen.
const SELECTION_ALPHA_FLOOR: f32 = 0.15;

/// A derived palette, and what it had to overrule.
#[derive(Debug, Clone, PartialEq)]
pub struct Derived {
    pub colors: ColorTokens,
    /// The colours of the theme that are not painted as set, because the
    /// interface could not have been read (rule 4). Empty nearly always.
    pub floored: Vec<Seed>,
}

/// The colour a palette paints `seed` with: the one token each colour of a
/// theme stands for. What the editor shows for a colour the theme leaves to be
/// worked out, and what the stock value of a seed is.
pub fn painted_color(seed: Seed, c: &ColorTokens) -> Color {
    match seed {
        Seed::Background => c.surface_main,
        Seed::Text => c.text_primary,
        Seed::Accent => c.accent,
        Seed::Page => c.editor_bg,
        Seed::Ink => c.editor_fg,
        Seed::CaretBand => c.editor_current_line_bg,
        Seed::Panels => c.surface_raised,
        Seed::Fields => c.surface_content,
        Seed::SecondaryText => c.text_secondary,
        Seed::Borders => c.border,
        Seed::Link => c.text_link,
        Seed::Error => c.text_error,
    }
}

/// The stock palette as Skribisto uses it: the page is the fields' colour.
pub fn stock(base: &ColorTokens) -> ColorTokens {
    let mut colors = base.clone();
    colors.editor_bg = base.surface_content;
    // A caption on the page (see `shared::page::PAGE_CAPTION`) is the
    // interface's secondary text while the page is the fields' colour.
    colors.editor_gutter_fg = base.text_secondary;
    colors
}

/// A colour worked out from others, held to rule 3.
///
/// `changed` is whether anything it depends on moved. When nothing did, the
/// stock colour is the answer, exactly. Otherwise `candidate` is brought to
/// the contrast `stock_fg` had on `stock_bgs`, capped at `required`.
fn derived_fg(
    candidate: Color,
    changed: bool,
    stock_fg: Color,
    stock_bgs: &[Color],
    new_bgs: &[Color],
    required: f32,
) -> Color {
    if !changed {
        return stock_fg;
    }
    let target = required.min(least_contrast(stock_fg, stock_bgs));
    lift(candidate, new_bgs, target)
}

/// Whether `token` is one of `anchor`'s family in the stock palette: near
/// enough to it to be the same colour at another strength.
///
/// What decides if a focus ring or a link follows the accent. IntUI draws both
/// in its accent, so a new accent recolours them. Fluent's focus ring is black
/// or white whatever the accent is, and must stay so.
fn follows(token: Color, anchor: Color) -> bool {
    const NEAR: f32 = 0.2;
    let (t, a) = (to_oklab(token), to_oklab(anchor));
    let d = [(t.l - a.l), (t.a - a.a), (t.b - a.b)];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() < NEAR
}

/// The text that goes on a filled control, when the fill changed.
///
/// The stock text when it still reads at [`TEXT_CONTRAST`]; otherwise black
/// or white, whichever the fill carries better, unless the stock text beats
/// both.
fn on_fill(stock_text: Color, stock_fill: Color, fill: Color) -> Color {
    if stock_fill == fill || stock_text.contrast_ratio(fill) >= TEXT_CONTRAST {
        return stock_text;
    }
    let extreme = fill.with_alpha(1.0).best_contrast_text();
    if extreme.contrast_ratio(fill) > stock_text.contrast_ratio(fill) {
        extreme
    } else {
        stock_text
    }
}

/// Build the palette of a theme whose colours are `seeds`, over `base`, the
/// design language's own palette for the theme's appearance.
pub fn derive(seeds: &Seeds, base: &ColorTokens) -> Derived {
    let b = stock(base);
    let mut c = b.clone();
    let mut floored = Vec::new();

    // ── What the twelve colours come to, set or worked out ──────────────
    let background = seeds.get(Seed::Background).unwrap_or(b.surface_main);
    let panels = seeds
        .get(Seed::Panels)
        .unwrap_or_else(|| offset(b.surface_raised, b.surface_main, background));
    let fields = seeds
        .get(Seed::Fields)
        .unwrap_or_else(|| offset(b.surface_content, b.surface_main, background));
    let page = seeds.get(Seed::Page).unwrap_or(fields);
    let borders = seeds
        .get(Seed::Borders)
        .unwrap_or_else(|| offset(b.border, b.surface_main, background));
    let accent = seeds.get(Seed::Accent).unwrap_or(b.accent);

    let stock_surfaces = [b.surface_main, b.surface_raised, b.surface_content];
    let surfaces = [background, panels, fields];
    let surfaces_moved = surfaces != stock_surfaces;
    let background_moved = background != b.surface_main;
    let page_moved = page != b.editor_bg;
    let accent_moved = accent != b.accent;

    // Interface text: as set down to the floor, or the stock text kept as
    // readable on these surfaces as it was on the stock ones.
    let mut interface_text =
        |seed: Seed, stock_text: Color, candidate: Color, moved: bool| match seeds.get(seed) {
            Some(chosen) => {
                let kept = lift(chosen, &surfaces, INTERFACE_FLOOR);
                if kept != chosen {
                    floored.push(seed);
                }
                kept
            }
            None => derived_fg(
                candidate,
                moved,
                stock_text,
                &stock_surfaces,
                &surfaces,
                TEXT_CONTRAST,
            ),
        };
    let text = interface_text(Seed::Text, b.text_primary, b.text_primary, surfaces_moved);
    let text_moved = text != b.text_primary;
    let secondary = interface_text(
        Seed::SecondaryText,
        b.text_secondary,
        offset(b.text_secondary, b.text_primary, text),
        surfaces_moved || text_moved,
    );

    // The ink follows the interface text when that was changed and the ink was
    // not set: a writer who picks one text colour means all of the text.
    let ink = seeds.get(Seed::Ink).unwrap_or_else(|| {
        let candidate = if text_moved { text } else { b.editor_fg };
        derived_fg(
            candidate,
            page_moved || text_moved,
            b.editor_fg,
            &[b.editor_bg],
            &[page],
            TEXT_CONTRAST,
        )
    });
    let ink_moved = ink != b.editor_fg;

    // A link is read on the window and on the page, so it answers to both.
    let link = seeds.get(Seed::Link).unwrap_or_else(|| {
        let with_accent = accent_moved && follows(b.text_link, b.accent);
        let candidate = if with_accent {
            offset(b.text_link, b.accent, accent)
        } else {
            b.text_link
        };
        derived_fg(
            candidate,
            with_accent || background_moved || page_moved,
            b.text_link,
            &[b.surface_main, b.editor_bg],
            &[background, page],
            TEXT_CONTRAST,
        )
    });
    let link_moved = link != b.text_link;

    let error = seeds.get(Seed::Error).unwrap_or_else(|| {
        derived_fg(
            b.text_error,
            background_moved,
            b.text_error,
            &[b.surface_main],
            &[background],
            TEXT_CONTRAST,
        )
    });
    let error_moved = error != b.text_error;

    let caret_band = seeds.get(Seed::CaretBand).unwrap_or_else(|| {
        if page_moved || ink_moved {
            quantize(page.mix(ink, DERIVED_BAND_MIX))
        } else {
            b.editor_current_line_bg
        }
    });

    // ── Surfaces ────────────────────────────────────────────────────────
    c.surface_main = background;
    c.surface_raised = panels;
    c.surface_content = fields;
    let with_background = |token: Color| offset(token, b.surface_main, background);
    c.surface_sunken = with_background(b.surface_sunken);
    c.surface_hover = with_background(b.surface_hover);
    c.surface_pressed = with_background(b.surface_pressed);
    c.surface_alt_row = with_background(b.surface_alt_row);
    c.surface_disabled = with_background(b.surface_disabled);
    c.surface_container = with_background(b.surface_container);
    c.surface_container_raised = with_background(b.surface_container_raised);
    c.surface_container_sunken = with_background(b.surface_container_sunken);
    c.surface_error_container = with_background(b.surface_error_container);
    c.scrollbar_track = with_background(b.scrollbar_track);
    c.scrollbar_track_hover = with_background(b.scrollbar_track_hover);
    c.scrollbar_thumb = with_background(b.scrollbar_thumb);
    c.scrollbar_thumb_hover = with_background(b.scrollbar_thumb_hover);
    c.scrollbar_thumb_pressed = with_background(b.scrollbar_thumb_pressed);
    c.status_info_bg = with_background(b.status_info_bg);
    c.status_success_bg = with_background(b.status_success_bg);
    c.status_warning_bg = with_background(b.status_warning_bg);
    c.status_error_bg = with_background(b.status_error_bg);

    // The surface with some accent in it.
    let tinted = |token: Color| tint_like(token, b.surface_main, b.accent, background, accent);
    c.surface_selected = tinted(b.surface_selected);
    c.surface_selected_inactive = tinted(b.surface_selected_inactive);
    c.accent_subtle_bg = tinted(b.accent_subtle_bg);
    c.accent_disabled = tinted(b.accent_disabled);

    // ── Text ────────────────────────────────────────────────────────────
    c.text_primary = text;
    c.text_secondary = secondary;
    c.text_disabled = blend_like(
        b.text_disabled,
        b.surface_main,
        b.text_primary,
        background,
        text,
    );
    c.text_link = link;
    c.text_link_hover = offset(b.text_link_hover, b.text_link, link);
    c.text_link_visited = derived_fg(
        offset(b.text_link_visited, b.text_link, link),
        link_moved || background_moved,
        b.text_link_visited,
        &[b.surface_main],
        &[background],
        TEXT_CONTRAST,
    );
    c.text_error = error;
    let on_background = |stock_fg: Color, required: f32| {
        derived_fg(
            stock_fg,
            background_moved,
            stock_fg,
            &[b.surface_main],
            &[background],
            required,
        )
    };
    c.text_warning = on_background(b.text_warning, TEXT_CONTRAST);
    c.text_success = on_background(b.text_success, TEXT_CONTRAST);

    // ── Accent ──────────────────────────────────────────────────────────
    c.accent = accent;
    c.accent_hover = offset(b.accent_hover, b.accent, accent);
    c.accent_pressed = offset(b.accent_pressed, b.accent, accent);
    c.text_on_accent = on_fill(b.text_on_accent, b.accent, accent);
    let ring = |stock_ring: Color, from: Color, to: Color, moved: bool| {
        let with_anchor = moved && follows(stock_ring, from);
        let candidate = if with_anchor {
            offset(stock_ring, from, to)
        } else {
            stock_ring
        };
        derived_fg(
            candidate,
            with_anchor || background_moved,
            stock_ring,
            &[b.surface_main],
            &[background],
            GRAPHIC_CONTRAST,
        )
    };
    c.border_focused = ring(b.border_focused, b.accent, accent, accent_moved);
    c.focus_ring = ring(b.focus_ring, b.accent, accent, accent_moved);

    // ── Borders ─────────────────────────────────────────────────────────
    c.border = borders;
    c.border_strong = offset(b.border_strong, b.border, borders);
    c.border_disabled = offset(b.border_disabled, b.border, borders);
    c.divider = offset(b.divider, b.border, borders);
    c.divider_strong = offset(b.divider_strong, b.border, borders);
    c.border_error = ring(b.border_error, b.text_error, error, error_moved);
    c.focus_ring_error = ring(b.focus_ring_error, b.text_error, error, error_moved);
    c.border_warning = on_background(b.border_warning, GRAPHIC_CONTRAST);

    // ── Status ──────────────────────────────────────────────────────────
    // Each status text is read on its own tinted background, which is a veil
    // over the window in some palettes.
    let on_status = |stock_fg: Color, candidate: Color, stock_bg: Color, bg: Color, moved: bool| {
        derived_fg(
            candidate,
            moved || background_moved,
            stock_fg,
            &[over(stock_bg, b.surface_main)],
            &[over(bg, background)],
            TEXT_CONTRAST,
        )
    };
    c.status_info_fg = on_status(
        b.status_info_fg,
        b.status_info_fg,
        b.status_info_bg,
        c.status_info_bg,
        false,
    );
    c.status_success_fg = on_status(
        b.status_success_fg,
        b.status_success_fg,
        b.status_success_bg,
        c.status_success_bg,
        false,
    );
    c.status_warning_fg = on_status(
        b.status_warning_fg,
        b.status_warning_fg,
        b.status_warning_bg,
        c.status_warning_bg,
        false,
    );
    c.status_error_fg = on_status(
        b.status_error_fg,
        offset(b.status_error_fg, b.text_error, error),
        b.status_error_bg,
        c.status_error_bg,
        error_moved,
    );
    c.text_on_error = on_fill(b.text_on_error, b.status_error_fg, c.status_error_fg);
    c.text_on_error_container = on_status(
        b.text_on_error_container,
        b.text_on_error_container,
        b.surface_error_container,
        c.surface_error_container,
        false,
    );

    // ── The page ────────────────────────────────────────────────────────
    c.editor_bg = page;
    c.editor_fg = ink;
    c.editor_caret = if ink_moved {
        ink
    } else {
        derived_fg(
            b.editor_caret,
            page_moved,
            b.editor_caret,
            &[b.editor_bg],
            &[page],
            GRAPHIC_CONTRAST,
        )
    };
    c.editor_current_line_bg = caret_band;
    // A caption on the page: a heading above the prose, an empty page's one
    // line. It is read on the page and nowhere else, so it follows the ink
    // and answers to the page, where the interface's secondary text answers
    // to the window, the panels and the fields and may not be readable here
    // at all (a light grey on a mid-grey page).
    let page_ink_moved = page_moved || ink_moved;
    c.editor_gutter_fg = derived_fg(
        if page_ink_moved {
            blend_like(b.editor_gutter_fg, b.editor_bg, b.editor_fg, page, ink)
        } else {
            secondary
        },
        page_ink_moved || secondary != b.text_secondary,
        b.editor_gutter_fg,
        &[b.editor_bg],
        &[page],
        TEXT_CONTRAST,
    );
    c.editor_code_block_bg = offset(b.editor_code_block_bg, b.editor_bg, page);
    c.editor_code_block_fg = derived_fg(
        offset(b.editor_code_block_fg, b.editor_fg, ink),
        ink_moved || page_moved,
        b.editor_code_block_fg,
        &[over(b.editor_code_block_bg, b.editor_bg)],
        &[over(c.editor_code_block_bg, page)],
        TEXT_CONTRAST,
    );

    // ── Selected text ───────────────────────────────────────────────────
    // In a field it lies on the fields' colour, in the manuscript on the page.
    c.selection_bg_active = blend_like(
        b.selection_bg_active,
        b.surface_content,
        b.accent,
        fields,
        accent,
    );
    c.selection_bg_inactive = offset(b.selection_bg_inactive, b.surface_content, fields);
    c.editor_selection_bg = selection_on_page(&b, page, ink, accent);

    Derived { colors: c, floored }
}

/// The manuscript's selection colour, with the ink still readable through it.
///
/// Rule 3 applied to a background instead of a text: when the page, the ink or
/// the accent moved, the ink must read on the selection as well as the stock
/// ink did on the stock one. An opaque selection is moved away from the ink; a
/// translucent one is thinned until the page under it carries the text.
fn selection_on_page(b: &ColorTokens, page: Color, ink: Color, accent: Color) -> Color {
    let stock_selection = b.editor_selection_bg;
    if page == b.editor_bg && ink == b.editor_fg && accent == b.accent {
        return stock_selection;
    }
    let selection = blend_like(stock_selection, b.editor_bg, b.accent, page, accent);
    let target = TEXT_CONTRAST.min(
        b.editor_fg
            .contrast_ratio(over(stock_selection, b.editor_bg)),
    );
    if ink.contrast_ratio(over(selection, page)) >= target {
        return selection;
    }
    if selection.a() >= 1.0 {
        return lift(selection, &[ink], target);
    }
    let mut alpha = selection.a();
    while alpha > SELECTION_ALPHA_FLOOR {
        alpha = (alpha - 0.05).max(SELECTION_ALPHA_FLOOR);
        let thinner = quantize(selection.with_alpha(alpha));
        if ink.contrast_ratio(over(thinner, page)) >= target {
            return thinner;
        }
    }
    quantize(selection.with_alpha(SELECTION_ALPHA_FLOOR))
}

/// Rewrite `colors` for the distraction-free surface.
///
/// There the manuscript floats as a card on the theme's background, and what
/// sits on the card (the title field, a caption, the find banner) is written
/// in roles that elsewhere mean a field and interface text. On the card they
/// must mean the page and the ink, or a caption would be set in the window's
/// text colour on the manuscript's paper.
///
/// Not everything on the surface is on the card: the strip's buttons and a
/// container's segmented bar sit on the theme's background and are written in
/// the same role. So the ink is kept as it is when it reads on the background
/// too, and otherwise moved, as little as it takes, to where it reads on both
/// (a light page in a dark window gives a mid grey). The prose itself is
/// painted in `editor_fg` and is not touched.
pub fn project_distraction_free(colors: &mut ColorTokens) {
    let (page, ink) = (colors.editor_bg, colors.editor_fg);
    colors.text_primary = lift(ink, &[page, colors.surface_main], INTERFACE_FLOOR);
    colors.text_secondary = lift(
        colors.text_secondary,
        &[page, colors.surface_main],
        INTERFACE_FLOOR,
    );
    colors.surface_content = page;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::AppStyle;
    use crate::themes::color::{parse_hex, to_hex};

    fn hex(s: &str) -> Color {
        parse_hex(s).unwrap_or(Color::BLACK)
    }

    /// Every stock palette the app can run under, light then dark.
    fn stocks() -> Vec<(String, ColorTokens)> {
        let mut out = Vec::new();
        for style in AppStyle::ALL {
            out.push((format!("{} light", style.name()), style.light().colors));
            out.push((format!("{} dark", style.name()), style.dark().colors));
        }
        out
    }

    /// The stock value a seed stands for.
    fn stock_of(seed: Seed, b: &ColorTokens) -> Color {
        painted_color(seed, b)
    }

    /// The token a seed is painted through.
    fn painted(seed: Seed, c: &ColorTokens) -> Color {
        painted_color(seed, c)
    }

    fn space_opera() -> Seeds {
        Seeds::default()
            .with(Seed::Background, hex("#313131"))
            .with(Seed::Page, hex("#6e6e6e"))
            .with(Seed::Ink, hex("#f1f1f1"))
            .with(Seed::Text, hex("#e2e2e2"))
            .with(Seed::SecondaryText, hex("#c5c5c5"))
            .with(Seed::Accent, hex("#b56c17"))
            .with(Seed::Panels, hex("#4a4842"))
            .with(Seed::Fields, hex("#525252"))
            .with(Seed::Borders, hex("#9a9996"))
    }

    /// A selected row is a shade of the accent, whatever the accent: an orange
    /// accent over teal selections reads as two themes at once.
    #[test]
    fn a_selected_row_takes_the_hue_of_the_accent() {
        let hue = |c: Color| {
            let lab = to_oklab(c);
            lab.b.atan2(lab.a)
        };
        let apart = |a: Color, b: Color| {
            let d = (hue(a) - hue(b)).abs();
            d.min(std::f32::consts::TAU - d)
        };
        for (name, base) in stocks() {
            let c = derive(&space_opera(), &base).colors;
            for (token, stock, now) in [
                ("selected", base.surface_selected, c.surface_selected),
                (
                    "selected, unfocused",
                    base.surface_selected_inactive,
                    c.surface_selected_inactive,
                ),
            ] {
                let lab = to_oklab(stock);
                let coloured = (lab.a * lab.a + lab.b * lab.b).sqrt() > 0.012;
                if stock.a() < 1.0 || !coloured || apart(stock, base.accent) > 0.9 {
                    continue; // a veil or a grey: nothing of the accent to carry
                }
                assert!(
                    apart(now, c.accent) < 0.2,
                    "{name}: {token} is {} beside an accent of {}",
                    to_hex(now),
                    to_hex(c.accent)
                );
            }
        }
    }

    /// The caption on the page reads on the page, whatever the interface's
    /// secondary text does: on Space Opera's mid-grey page that text is under
    /// 3:1, and it was what the headings above the prose were written in.
    #[test]
    fn a_caption_on_the_page_reads_on_the_page() {
        for (name, base) in stocks() {
            let b = stock(&base);
            let kept = TEXT_CONTRAST.min(b.editor_gutter_fg.contrast_ratio(b.editor_bg));
            let c = derive(&space_opera(), &base).colors;
            let got = c.editor_gutter_fg.contrast_ratio(c.editor_bg);
            assert!(
                got >= kept - 0.05,
                "{name}: {got:.2}:1, the stock had {kept:.2}"
            );
        }
    }

    /// In distraction-free mode the strip and a segmented bar are on the
    /// background and written in the ink's role.
    #[test]
    fn distraction_free_text_reads_on_the_card_and_around_it() {
        for (name, base) in stocks() {
            let seeds = Seeds::default()
                .with(Seed::Background, hex("#202020"))
                .with(Seed::Page, hex("#fdfdfb"))
                .with(Seed::Ink, hex("#1f1f1d"));
            let mut c = derive(&seeds, &base).colors;
            project_distraction_free(&mut c);
            for (what, text) in [("text", c.text_primary), ("secondary", c.text_secondary)] {
                for (on, surface) in [("page", c.editor_bg), ("background", c.surface_main)] {
                    let got = text.contrast_ratio(surface);
                    assert!(
                        got >= INTERFACE_FLOOR - 0.05,
                        "{name}: {what} on the {on} is {got:.2}:1"
                    );
                }
            }
            assert_eq!(
                c.editor_fg,
                hex("#1f1f1d"),
                "{name}: the prose keeps its ink"
            );
            // And a theme whose ink already reads on both keeps it.
            let mut plain = derive(&space_opera(), &base).colors;
            let ink = plain.editor_fg;
            project_distraction_free(&mut plain);
            assert_eq!(plain.text_primary, ink, "{name}");
        }
    }

    // Rule 1.
    #[test]
    fn a_theme_that_sets_nothing_is_the_stock_palette() {
        for (name, base) in stocks() {
            let derived = derive(&Seeds::default(), &base);
            assert!(derived.colors == stock(&base), "{name}");
            assert!(derived.floored.is_empty(), "{name}");
        }
    }

    #[test]
    fn the_stock_page_is_the_fields_colour_under_every_style() {
        for (name, base) in stocks() {
            let b = stock(&base);
            assert_eq!(b.editor_bg, base.surface_content, "{name}");
            assert_eq!(b.editor_gutter_fg, base.text_secondary, "{name}");
            // And nothing else of the stock palette is touched.
            let mut expected = base.clone();
            expected.editor_bg = base.surface_content;
            expected.editor_gutter_fg = base.text_secondary;
            assert!(b == expected, "{name}");
        }
    }

    // Rule 1, the sharper half: setting a colour to what it already was
    // changes nothing either, so no rule fires on a seed being merely present.
    #[test]
    fn setting_a_colour_to_its_stock_value_changes_nothing() {
        for (name, base) in stocks() {
            let b = stock(&base);
            for seed in Seed::ALL {
                let value = stock_of(seed, &b);
                if value.a() < 1.0 && !seed.allows_alpha() {
                    // The seed would be stored opaque, which is a change.
                    continue;
                }
                let seeds = Seeds::default().with(seed, value);
                if seeds.get(seed) != Some(value) {
                    // A stock colour that is not on the eight-bit grid.
                    continue;
                }
                assert!(derive(&seeds, &base).colors == b, "{name}: {seed:?}");
            }
        }
    }

    // Rule 2.
    #[test]
    fn a_colour_that_is_set_is_painted_as_set() {
        let seeds = space_opera()
            .with(Seed::Link, hex("#ffd7a8"))
            .with(Seed::Error, hex("#ff8080"))
            .with(Seed::CaretBand, hex("#ffffff20"));
        for (name, base) in stocks() {
            let derived = derive(&seeds, &base);
            assert!(derived.floored.is_empty(), "{name}: {:?}", derived.floored);
            for (seed, color) in seeds.iter() {
                assert_eq!(painted(seed, &derived.colors), color, "{name}: {seed:?}");
            }
        }
    }

    // Rule 3.
    #[test]
    fn what_is_worked_out_reads_no_worse_than_the_stock_palette_did() {
        // No mid-grey here: with lighter panels and darker fields around
        // it, no text colour reads on all three, and the rule says so.
        let backgrounds = [
            "#313131", "#101010", "#fdfdfb", "#f5ead6", "#0b2a3c", "#dfe8f5",
        ];
        for (name, base) in stocks() {
            let b = stock(&base);
            for bg in backgrounds {
                for accent in [None, Some("#b56c17"), Some("#8bcecb"), Some("#ff00aa")] {
                    let mut seeds = Seeds::default().with(Seed::Background, hex(bg));
                    if let Some(a) = accent {
                        seeds.set(Seed::Accent, Some(hex(a)));
                    }
                    let c = derive(&seeds, &base).colors;
                    let at = format!("{name}, background {bg}, accent {accent:?}");
                    let held = |fg: Color, on: &[Color], s_fg: Color, s_on: &[Color], need: f32| {
                        // A hair of slack for the eight-bit rounding of a
                        // surface that was itself worked out.
                        least_contrast(fg, on) + 0.01 >= need.min(least_contrast(s_fg, s_on))
                    };
                    let surfaces = [c.surface_main, c.surface_raised, c.surface_content];
                    let s_surfaces = [b.surface_main, b.surface_raised, b.surface_content];
                    assert!(
                        held(c.text_primary, &surfaces, b.text_primary, &s_surfaces, 4.5),
                        "text, {at}"
                    );
                    assert!(
                        held(
                            c.text_secondary,
                            &surfaces,
                            b.text_secondary,
                            &s_surfaces,
                            4.5
                        ),
                        "secondary text, {at}"
                    );
                    assert!(
                        held(
                            c.editor_fg,
                            &[c.editor_bg],
                            b.editor_fg,
                            &[b.editor_bg],
                            4.5
                        ),
                        "ink, {at}"
                    );
                    assert!(
                        held(
                            c.text_link,
                            &[c.surface_main, c.editor_bg],
                            b.text_link,
                            &[b.surface_main, b.editor_bg],
                            4.5
                        ),
                        "link, {at}"
                    );
                    assert!(
                        held(
                            c.text_error,
                            &[c.surface_main],
                            b.text_error,
                            &[b.surface_main],
                            4.5
                        ),
                        "error, {at}"
                    );
                    assert!(
                        held(
                            c.focus_ring,
                            &[c.surface_main],
                            b.focus_ring,
                            &[b.surface_main],
                            3.0
                        ),
                        "focus ring, {at}"
                    );
                    assert!(
                        held(
                            c.editor_fg,
                            &[over(c.editor_selection_bg, c.editor_bg)],
                            b.editor_fg,
                            &[over(b.editor_selection_bg, b.editor_bg)],
                            4.5
                        ),
                        "ink on the selection, {at}"
                    );
                    assert!(
                        held(
                            c.editor_code_block_fg,
                            &[over(c.editor_code_block_bg, c.editor_bg)],
                            b.editor_code_block_fg,
                            &[over(b.editor_code_block_bg, b.editor_bg)],
                            4.5
                        ),
                        "code block, {at}"
                    );
                    assert!(
                        c.text_on_accent.contrast_ratio(c.accent) + 0.01
                            >= 4.5_f32.min(b.text_on_accent.contrast_ratio(b.accent)),
                        "text on accent, {at}"
                    );
                }
            }
        }
    }

    // Rule 4.
    #[test]
    fn interface_text_nobody_could_read_is_floored_and_reported() {
        let seeds = Seeds::default()
            .with(Seed::Background, hex("#313131"))
            .with(Seed::Text, hex("#3a3a3a"))
            .with(Seed::SecondaryText, hex("#333333"));
        for (name, base) in stocks() {
            let derived = derive(&seeds, &base);
            assert_eq!(
                derived.floored,
                vec![Seed::Text, Seed::SecondaryText],
                "{name}"
            );
            let c = &derived.colors;
            let surfaces = [c.surface_main, c.surface_raised, c.surface_content];
            assert!(least_contrast(c.text_primary, &surfaces) >= 3.0, "{name}");
            assert!(least_contrast(c.text_secondary, &surfaces) >= 3.0, "{name}");
        }
    }

    #[test]
    fn the_page_and_its_ink_are_never_floored() {
        let seeds = Seeds::default()
            .with(Seed::Page, hex("#6e6e6e"))
            .with(Seed::Ink, hex("#707070"));
        let base = AppStyle::IntUi.dark().colors;
        let derived = derive(&seeds, &base);
        assert!(derived.floored.is_empty());
        assert_eq!(derived.colors.editor_fg, hex("#707070"));
    }

    #[test]
    fn a_page_of_its_own_leaves_the_fields_alone() {
        let seeds = Seeds::default().with(Seed::Page, hex("#6e6e6e"));
        for (name, base) in stocks() {
            let c = derive(&seeds, &base).colors;
            assert_eq!(c.editor_bg, hex("#6e6e6e"), "{name}");
            assert_eq!(c.surface_content, base.surface_content, "{name}");
            assert!(c.editor_fg.contrast_ratio(c.editor_bg) >= 4.5, "{name}");
        }
    }

    #[test]
    fn an_unset_page_follows_the_fields() {
        let seeds = Seeds::default().with(Seed::Fields, hex("#525252"));
        let c = derive(&seeds, &AppStyle::IntUi.dark().colors).colors;
        assert_eq!(c.editor_bg, hex("#525252"));
    }

    #[test]
    fn a_ring_follows_the_accent_only_where_the_stock_one_did() {
        assert!(follows(
            Color::from_hex("#19bdd4"),
            Color::from_hex("#0fb5cc")
        ));
        assert!(!follows(Color::BLACK, Color::from_hex("#0fb5cc")));
        assert!(!follows(Color::WHITE, Color::from_hex("#0fb5cc")));
        let intui = AppStyle::IntUi.dark().colors;
        assert!(follows(intui.focus_ring, intui.accent));
    }

    #[test]
    fn one_text_colour_reaches_the_manuscript_too() {
        let seeds = Seeds::default().with(Seed::Text, hex("#ffe0b0"));
        let base = AppStyle::IntUi.dark().colors;
        let c = derive(&seeds, &base).colors;
        assert_eq!(c.editor_fg, hex("#ffe0b0"));
        assert_eq!(c.editor_caret, hex("#ffe0b0"));
        // Secondary text takes the hue with it.
        assert!(c.text_secondary.r() > c.text_secondary.b());
    }

    #[test]
    fn the_accent_recolours_what_is_selected_and_what_is_focused() {
        let seeds = Seeds::default().with(Seed::Accent, hex("#b56c17"));
        for (name, base) in stocks() {
            let c = derive(&seeds, &base).colors;
            assert_eq!(c.accent, hex("#b56c17"), "{name}");
            let mut family = vec![("hover", c.accent_hover), ("pressed", c.accent_pressed)];
            // A ring or a link follows the accent where the stock palette
            // draws it in the accent, and only there.
            if follows(base.focus_ring, base.accent) {
                family.push(("focus ring", c.focus_ring));
            } else {
                assert_eq!(c.focus_ring, base.focus_ring, "{name}");
            }
            if follows(base.text_link, base.accent) {
                family.push(("link", c.text_link));
            }
            for (what, token) in family {
                if token.a() < 1.0 {
                    continue;
                }
                assert!(
                    token.r() > token.b(),
                    "{name}: {what} kept the stock hue, {}",
                    to_hex(token)
                );
            }
            // Nothing that is not the accent's moved.
            assert_eq!(c.surface_main, base.surface_main, "{name}");
            assert_eq!(c.text_primary, base.text_primary, "{name}");
            assert_eq!(c.border, base.border, "{name}");
        }
    }

    #[test]
    fn text_on_the_accent_is_the_one_it_carries_best() {
        // White on this orange is 4.1:1, black 5.1:1.
        let seeds = Seeds::default().with(Seed::Accent, hex("#b56c17"));
        let c = derive(&seeds, &AppStyle::IntUi.dark().colors).colors;
        assert!(c.text_on_accent.contrast_ratio(c.accent) >= 4.5);
    }

    #[test]
    fn a_background_carries_its_family_with_it() {
        let seeds = Seeds::default().with(Seed::Background, hex("#2a1f14"));
        for (name, base) in stocks() {
            if !base.surface_main.best_contrast_text().eq(&Color::WHITE) {
                continue; // a dark background belongs on a dark palette
            }
            let c = derive(&seeds, &base).colors;
            for (what, token) in [
                ("panels", c.surface_raised),
                ("fields", c.surface_content),
                ("hover", c.surface_hover),
                ("border", c.border),
            ] {
                if token.a() < 1.0 {
                    continue;
                }
                assert!(
                    token.r() >= token.b(),
                    "{name}: {what} did not take the warm hue, {}",
                    to_hex(token)
                );
            }
        }
    }

    #[test]
    fn a_caret_band_nobody_chose_is_a_tint_of_the_page() {
        let seeds = Seeds::default()
            .with(Seed::Page, hex("#1e2126"))
            .with(Seed::Ink, hex("#dfe3e8"));
        let c = derive(&seeds, &AppStyle::IntUi.dark().colors).colors;
        let band = over(c.editor_current_line_bg, c.editor_bg);
        assert_ne!(band, c.editor_bg);
        assert!(band.relative_luminance() > c.editor_bg.relative_luminance());
        assert!(c.editor_fg.contrast_ratio(band) >= 4.5);
    }

    #[test]
    fn space_opera_is_readable_under_every_style() {
        for (name, base) in stocks() {
            if !base.surface_main.best_contrast_text().eq(&Color::WHITE) {
                continue;
            }
            let derived = derive(&space_opera(), &base);
            let c = &derived.colors;
            assert!(derived.floored.is_empty(), "{name}");
            assert!(c.editor_fg.contrast_ratio(c.editor_bg) >= 4.5, "{name}");
            let surfaces = [c.surface_main, c.surface_raised, c.surface_content];
            assert!(least_contrast(c.text_primary, &surfaces) >= 4.5, "{name}");
            assert!(least_contrast(c.text_secondary, &surfaces) >= 4.5, "{name}");
            assert!(
                least_contrast(c.text_link, &[c.surface_main, c.editor_bg]) >= 4.5,
                "{name}: link {}",
                to_hex(c.text_link)
            );
        }
    }

    #[test]
    fn the_distraction_free_card_speaks_in_page_and_ink() {
        let mut c = derive(&space_opera(), &AppStyle::IntUi.dark().colors).colors;
        project_distraction_free(&mut c);
        assert_eq!(c.surface_content, hex("#6e6e6e"));
        assert_eq!(c.text_primary, hex("#f1f1f1"));
        assert_eq!(c.surface_main, hex("#313131"));
        // The strip's readouts and the item name sit on the page here: the
        // secondary text is moved just far enough to be read on it (2.9:1 as
        // set), and no further.
        assert!(c.text_secondary.contrast_ratio(c.surface_content) >= INTERFACE_FLOOR - 0.05);
        assert!(c.text_secondary.contrast_ratio(hex("#c5c5c5")) < 1.05);
    }
}
