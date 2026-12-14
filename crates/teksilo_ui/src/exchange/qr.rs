// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The code another device can read, drawn from the module matrix the backend
//! gives (`prepare_link`'s `qr_width` and `qr_modules`).
//!
//! A reader needs three things of it, and each is held by construction here:
//!
//! - **Dark on light, whatever the theme.** The colours are [`DARK`] and
//!   [`LIGHT`], never a theme role: many readers do not read a code drawn light
//!   on dark, and a dark theme would otherwise invert it.
//! - **A quiet zone.** [`QUIET`] light modules around the code, part of the
//!   widget, so no background behind it decides whether the code reads.
//! - **Crisp modules.** A module is a whole number of device pixels
//!   ([`module_px`]), and the code's corner sits on the device-pixel grid
//!   ([`snap`]): no module's edge falls inside a pixel, so none is blurred, and
//!   two dark modules side by side show no seam. Dark modules next to each other in
//!   a row are one rectangle ([`dark_runs`]).
//!
//! It is large enough to read from a screen: about [`TARGET_SIDE`] logical pixels
//! a side, and never under [`MIN_MODULE_PX`] device pixels a module.
//!
//! Its text alternative is the typed code, which opens the same session: the
//! dialog names it in the widget's accessible label.

use std::cell::Cell;

use teksilo::canvas::Canvas;
use teksilo::core::accessibility::AccessNodeBuilder;
use teksilo::core::accesskit::Role;
use teksilo::core::binding::BindingLevel;
use teksilo::prelude::*;

/// The light modules around the code, on each side (the QR standard's four).
pub(crate) const QUIET: usize = 4;
/// The colour of a dark module.
pub(crate) const DARK: Color = Color::BLACK;
/// The colour of a light module and of the quiet zone.
pub(crate) const LIGHT: Color = Color::WHITE;
/// The side the code is drawn at, in logical pixels, give or take a module.
pub(crate) const TARGET_SIDE: f32 = 264.0;
/// The fewest device pixels a module is drawn with.
pub(crate) const MIN_MODULE_PX: u32 = 4;

/// Modules a side, the quiet zone included.
pub(crate) fn modules_with_quiet(width: usize) -> usize {
    width + 2 * QUIET
}

/// Device pixels a module is drawn with: the most that keep the code within
/// [`TARGET_SIDE`] logical pixels at `scale` device pixels per logical pixel, and
/// at least [`MIN_MODULE_PX`].
pub(crate) fn module_px(width: usize, scale: f32) -> u32 {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let side = modules_with_quiet(width).max(1) as f32;
    let fits = (TARGET_SIDE * scale / side).floor() as u32;
    fits.max(MIN_MODULE_PX)
}

/// The side of the code, quiet zone included, in logical pixels.
pub(crate) fn side(width: usize, scale: f32) -> f32 {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    modules_with_quiet(width) as f32 * module_px(width, scale) as f32 / scale
}

/// `logical` moved to the device pixel it is closest to.
pub(crate) fn snap(logical: f32, scale: f32) -> f32 {
    (logical * scale).round() / scale
}

/// The dark modules, row by row: `(row, first column, how many)` for each run of
/// dark modules side by side. A matrix shorter than `width × width` is read as
/// far as it goes; a module past its end is light.
pub(crate) fn dark_runs(width: usize, modules: &[bool]) -> Vec<(usize, usize, usize)> {
    let mut runs = Vec::new();
    for row in 0..width {
        let mut col = 0;
        while col < width {
            let dark = |c: usize| modules.get(row * width + c).copied().unwrap_or(false);
            if dark(col) {
                let start = col;
                while col < width && dark(col) {
                    col += 1;
                }
                runs.push((row, start, col - start));
            } else {
                col += 1;
            }
        }
    }
    runs
}

/// Draw the code with its top-left corner at `origin` (moved onto the device
/// grid), at `scale` device pixels per logical pixel: the quiet zone and the light
/// modules as one light square, then each run of dark modules.
pub(crate) fn paint_code(
    canvas: &mut Canvas,
    origin: Point,
    scale: f32,
    width: usize,
    modules: &[bool],
) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let module = module_px(width, scale) as f32 / scale;
    let x0 = snap(origin.x, scale);
    let y0 = snap(origin.y, scale);
    let side = modules_with_quiet(width) as f32 * module;
    canvas.fill_rect(Rect::new(x0, y0, side, side), LIGHT);
    let inner = QUIET as f32 * module;
    for (row, col, len) in dark_runs(width, modules) {
        canvas.fill_rect(
            Rect::new(
                x0 + inner + col as f32 * module,
                y0 + inner + row as f32 * module,
                len as f32 * module,
                module,
            ),
            DARK,
        );
    }
}

/// The code, as a widget: a square of [`side`] logical pixels, read by assistive
/// technology as an image named by `label`.
pub(crate) struct QrCode {
    width: usize,
    modules: Vec<bool>,
    label: LocalizedString,
    /// The device scale the last layout was made at, for paint.
    scale: Cell<f32>,
}

impl QrCode {
    pub(crate) fn new(width: usize, modules: Vec<bool>, label: LocalizedString) -> Self {
        Self {
            width,
            modules,
            label,
            scale: Cell::new(1.0),
        }
    }
}

impl std::fmt::Debug for QrCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The modules hold the session's secret: never printed.
        f.debug_struct("QrCode")
            .field("width", &self.width)
            .finish_non_exhaustive()
    }
}

impl Widget for QrCode {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        // The size is in whole device pixels a module: a window moved to a screen
        // of another scale lays the code out again.
        let id = ctx.self_id();
        ctx.device_scale_signal()
            .bind_to(id, ctx.binding_registry(), BindingLevel::Relayout);
        Vec::new()
    }

    fn layout_response(&self, _proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.scale.set(ctx.scale_factor);
        let side = side(self.width, ctx.scale_factor);
        Size::new(side, side).into()
    }

    fn paint(&self, bounds: Rect, canvas: &mut Canvas, _ctx: &PaintContext) {
        // Not the theme's colours: see the module doc.
        paint_code(
            canvas,
            Point::new(bounds.x, bounds.y),
            self.scale.get(),
            self.width,
            &self.modules,
        );
    }

    fn accessibility(&self, builder: &mut AccessNodeBuilder) {
        builder.set_role(Role::Image);
        builder.set_name(self.label.resolve_now());
    }

    fn children(&self) -> Vec<WidgetId> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of the code in device pixels, `true` for dark, as the rectangles
    /// `paint_code` draws cover it: each pixel takes the colour of the last
    /// rectangle that covers its centre, as a rasterizer does.
    fn raster(canvas: Canvas, scale: f32, side_px: usize) -> Vec<Vec<Option<bool>>> {
        let frame = canvas.into_render_frame();
        let mut pixels = vec![vec![None; side_px]; side_px];
        for d in &frame.decorations {
            let [x, y, w, h] = d.rect;
            let dark = d.color == DARK.to_array();
            assert!(
                dark || d.color == LIGHT.to_array(),
                "a colour that is neither: {:?}",
                d.color
            );
            for (py, row) in pixels.iter_mut().enumerate() {
                for (px, pixel) in row.iter_mut().enumerate() {
                    let (cx, cy) = ((px as f32 + 0.5) / scale, (py as f32 + 0.5) / scale);
                    if cx >= x && cx < x + w && cy >= y && cy < y + h {
                        *pixel = Some(dark);
                    }
                }
            }
        }
        pixels
    }

    /// A matrix like a real code: the backend's QR code of a payload.
    fn matrix() -> (usize, Vec<bool>) {
        let qr = device_link::qr::QrMatrix::of(
            "skribisto-link:1?a=192.168.1.20&p=41234&k=ABCDEFGHIJKLMNOPQRSTUVWXYZ234567ABCDEFGHIJKLMNOPQRST&n=Desk",
        )
        .expect("a payload encodes");
        (qr.width, qr.modules)
    }

    /// Every module is a square of whole device pixels in the right colour, the
    /// quiet zone is light all round, and nothing is drawn outside the code, at
    /// the scales screens have.
    #[test]
    fn every_module_is_whole_device_pixels_of_its_colour_with_a_light_quiet_zone() {
        let (width, modules) = matrix();
        for scale in [1.0_f32, 1.25, 1.5, 2.0, 3.0] {
            let n = module_px(width, scale) as usize;
            assert!(n >= MIN_MODULE_PX as usize);
            let side_px = modules_with_quiet(width) * n;
            // An origin off the device grid is moved onto the nearest device
            // pixel: 0.3 of a pixel back to 0, 0.7 of a pixel on to 1. Without
            // that, every module's edge would fall inside a pixel.
            for (offset, origin_px) in [(0.3_f32, 0_usize), (0.7, 1)] {
                let mut canvas = Canvas::new();
                let at = offset / scale;
                paint_code(&mut canvas, Point::new(at, at), scale, width, &modules);
                let pixels = raster(canvas, scale, side_px + 2);
                let code = origin_px..origin_px + side_px;
                for (py, row) in pixels.iter().enumerate() {
                    for (px, pixel) in row.iter().enumerate() {
                        if !code.contains(&px) || !code.contains(&py) {
                            assert_eq!(*pixel, None, "drawn outside the code at {scale}, {offset}");
                            continue;
                        }
                        let (mx, my) = ((px - origin_px) / n, (py - origin_px) / n);
                        let expected = if mx < QUIET
                            || my < QUIET
                            || mx >= QUIET + width
                            || my >= QUIET + width
                        {
                            false
                        } else {
                            modules[(my - QUIET) * width + (mx - QUIET)]
                        };
                        assert_eq!(
                            *pixel,
                            Some(expected),
                            "pixel ({px}, {py}), module ({mx}, {my}), scale {scale}, offset {offset}"
                        );
                    }
                }
            }
        }
    }

    /// Every rectangle drawn starts and ends on a whole device pixel, wherever
    /// the widget lies and whatever the scale: no edge falls inside a pixel, so
    /// no module is blurred and no seam shows between two dark ones.
    #[test]
    fn every_edge_is_on_a_whole_device_pixel() {
        let (width, modules) = matrix();
        for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            for origin in [0.0_f32, 0.3, 10.45, 101.77] {
                let mut canvas = Canvas::new();
                paint_code(
                    &mut canvas,
                    Point::new(origin, origin * 2.0),
                    scale,
                    width,
                    &modules,
                );
                let frame = canvas.into_render_frame();
                assert!(!frame.decorations.is_empty());
                for d in &frame.decorations {
                    let [x, y, w, h] = d.rect;
                    for edge in [x, y, x + w, y + h] {
                        let device = edge * scale;
                        assert!(
                            (device - device.round()).abs() < 1e-3,
                            "an edge at {device} device px, scale {scale}, origin {origin}"
                        );
                    }
                }
            }
        }
    }

    /// The quiet zone is the standard's four modules a side, whatever the code:
    /// the first and last four rows and columns of modules are light.
    #[test]
    fn the_quiet_zone_is_four_light_modules_all_round() {
        let (width, modules) = matrix();
        let n = module_px(width, 1.0) as usize;
        let side_px = (width + 8) * n;
        let mut canvas = Canvas::new();
        paint_code(&mut canvas, Point::new(0.0, 0.0), 1.0, width, &modules);
        let pixels = raster(canvas, 1.0, side_px);
        for (py, row) in pixels.iter().enumerate() {
            for (px, pixel) in row.iter().enumerate() {
                let in_quiet =
                    px < 4 * n || py < 4 * n || px >= side_px - 4 * n || py >= side_px - 4 * n;
                if in_quiet {
                    assert_eq!(*pixel, Some(false), "({px}, {py})");
                }
            }
        }
        // And the code itself starts right after it: its finder pattern's corner.
        assert_eq!(pixels[4 * n][4 * n], Some(true));
    }

    /// The code is about the side aimed at, and its edges are on whole device
    /// pixels.
    #[test]
    fn the_code_is_large_enough_to_read_and_on_the_device_grid() {
        let (width, _) = matrix();
        for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            let side = side(width, scale);
            let module = module_px(width, scale) as f32 / scale;
            assert!(side <= TARGET_SIDE + 0.001, "{side} at {scale}");
            assert!(side > TARGET_SIDE - module * modules_with_quiet(width) as f32 / 4.0);
            let device = side * scale;
            assert!(
                (device - device.round()).abs() < 1e-3,
                "{device} at {scale}"
            );
        }
        // A large code on a small target still gets its least module.
        assert_eq!(module_px(177, 1.0), MIN_MODULE_PX);
        // A scale that is not one is read as one.
        assert_eq!(module_px(width, 0.0), module_px(width, 1.0));
        assert_eq!(module_px(width, f32::NAN), module_px(width, 1.0));
    }

    /// Runs join dark modules side by side in a row, and nothing else.
    #[test]
    fn dark_modules_side_by_side_are_one_run() {
        let modules = [
            true, true, false, //
            false, true, true, //
            true, false, true, //
        ];
        assert_eq!(
            dark_runs(3, &modules),
            vec![(0, 0, 2), (1, 1, 2), (2, 0, 1), (2, 2, 1)]
        );
        // A matrix cut short is light past its end.
        assert_eq!(dark_runs(2, &[true]), vec![(0, 0, 1)]);
    }

    /// The colours are the code's own, whatever the theme: the widget drawn under
    /// a light theme and under a dark one paints the same rectangles, black on
    /// white.
    #[test]
    fn the_colours_do_not_follow_the_theme() {
        let (width, modules) = matrix();
        let code = QrCode::new(width, modules, LocalizedString::literal("code"));
        let bounds = Rect::new(10.0, 20.0, 300.0, 300.0);
        let mut painted = Vec::new();
        for theme in [
            teksilo::prelude::intui::light(),
            teksilo::prelude::intui::dark(),
        ] {
            let ctx = PaintContext {
                theme: &theme,
                scale_factor: 1.0,
                text_scale: 1.0,
                layout_direction: Default::default(),
                effective_enabled: true,
                prefers_high_contrast: false,
                prefers_reduced_motion: false,
                prefers_large_text: false,
                window_active: true,
                clip_bounds: None,
                content_language: None,
            };
            let mut canvas = Canvas::new();
            code.paint(bounds, &mut canvas, &ctx);
            let frame = canvas.into_render_frame();
            let rects: Vec<_> = frame
                .decorations
                .iter()
                .map(|d| (d.rect, d.color))
                .collect();
            assert!(
                rects
                    .iter()
                    .all(|(_, c)| *c == DARK.to_array() || *c == LIGHT.to_array())
            );
            assert_eq!(rects[0].1, LIGHT.to_array(), "the light square comes first");
            painted.push(rects);
        }
        assert_eq!(painted[0], painted[1]);
    }
}
