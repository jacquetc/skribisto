// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The colour arithmetic a theme is built with: a strict hex reader, OKLab, and
//! the three moves the derivation makes ([`offset`], [`blend_like`], [`lift`]).
//!
//! OKLab rather than RGB because the moves are about *how light a colour looks*.
//! Teksilo's own `lighten` and `darken` mix toward white and black in sRGB,
//! which shifts hue and saturation with the lightness, so a surface family
//! re-anchored that way drifts toward grey. In OKLab a change of `l` alone
//! keeps the hue the writer picked.
//!
//! Every colour this module returns is rounded to eight bits per channel, so
//! what is painted is exactly what the hex shown beside it says.

use teksilo::tokens::Color;

/// Read `#rrggbb` or `#rrggbbaa` (the `#` is optional, case does not matter).
///
/// Strict where `Color::from_hex` is lenient: that one answers black for
/// anything it cannot read, and black is a colour a writer may have meant. A
/// file holding `"#12"` is a file with a mistake in it and is told so.
pub fn parse_hex(text: &str) -> Option<Color> {
    let body = text.trim();
    let body = body.strip_prefix('#').unwrap_or(body);
    if !(body.len() == 6 || body.len() == 8) || !body.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(Color::from_hex(body))
}

/// `#rrggbb`, or `#rrggbbaa` for a colour that is not opaque. Lower case.
pub fn to_hex(color: Color) -> String {
    color.to_hex_lower(color.a() < 1.0)
}

/// `color` rounded to eight bits per channel.
pub fn quantize(color: Color) -> Color {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() / 255.0;
    Color::from_rgba(q(color.r()), q(color.g()), q(color.b()), q(color.a()))
}

/// `top` as the eye sees it over an opaque `under`.
pub fn over(top: Color, under: Color) -> Color {
    let a = top.a().clamp(0.0, 1.0);
    let ch = |t: f32, u: f32| t * a + u * (1.0 - a);
    Color::from_rgb(
        ch(top.r(), under.r()),
        ch(top.g(), under.g()),
        ch(top.b(), under.b()),
    )
}

/// The lowest contrast `fg` has against any of `against`. `f32::INFINITY` for
/// an empty list, so "clears every surface" holds for no surfaces.
pub fn least_contrast(fg: Color, against: &[Color]) -> f32 {
    against
        .iter()
        .map(|bg| fg.contrast_ratio(*bg))
        .fold(f32::INFINITY, f32::min)
}

/// A colour in OKLab (Björn Ottosson, 2020): `l` is perceived lightness from 0
/// to 1, `a` and `b` the green-red and blue-yellow axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_gamma(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

pub fn to_oklab(color: Color) -> Oklab {
    let (r, g, b) = (
        to_linear(color.r()),
        to_linear(color.g()),
        to_linear(color.b()),
    );
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    Oklab {
        l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    }
}

/// Linear sRGB of `lab`, which may lie outside 0..1.
fn linear_of(lab: Oklab) -> [f32; 3] {
    let l = (lab.l + 0.396_337_78 * lab.a + 0.215_803_76 * lab.b).powi(3);
    let m = (lab.l - 0.105_561_346 * lab.a - 0.063_854_17 * lab.b).powi(3);
    let s = (lab.l - 0.089_484_18 * lab.a - 1.291_485_5 * lab.b).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

fn in_gamut(rgb: [f32; 3]) -> bool {
    const SLACK: f32 = 0.5 / 255.0;
    rgb.iter().all(|c| (-SLACK..=1.0 + SLACK).contains(c))
}

/// The opaque colour nearest `lab` that a screen can show, rounded to eight
/// bits. Out of gamut, the lightness is kept and the colour is brought toward
/// grey until it fits: a colour that keeps its lightness keeps its contrast.
pub fn from_oklab(lab: Oklab) -> Color {
    let lab = Oklab {
        l: lab.l.clamp(0.0, 1.0),
        ..lab
    };
    let at = |k: f32| {
        linear_of(Oklab {
            l: lab.l,
            a: lab.a * k,
            b: lab.b * k,
        })
    };
    let mut rgb = at(1.0);
    if !in_gamut(rgb) {
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        for _ in 0..20 {
            let mid = (low + high) / 2.0;
            if in_gamut(at(mid)) {
                low = mid;
            } else {
                high = mid;
            }
        }
        rgb = at(low);
    }
    quantize(Color::from_rgb(
        to_gamma(rgb[0].clamp(0.0, 1.0)),
        to_gamma(rgb[1].clamp(0.0, 1.0)),
        to_gamma(rgb[2].clamp(0.0, 1.0)),
    ))
}

/// `token` moved as its anchor moved: it keeps, around `to`, the place it had
/// around `from`.
///
/// This is how a family of surfaces follows the one colour a writer picks: a
/// hovered row a little lighter than the stock background stays a little
/// lighter than theirs. Two cases answer `token` untouched. An anchor that did
/// not move, so a theme that sets nothing changes nothing. And a translucent
/// token, which is a veil over whatever is under it and already follows.
pub fn offset(token: Color, from: Color, to: Color) -> Color {
    if from == to || token.a() < 1.0 {
        return token;
    }
    let (t, f, n) = (to_oklab(token), to_oklab(from), to_oklab(to));
    from_oklab(Oklab {
        l: n.l + (t.l - f.l),
        a: n.a + (t.a - f.a),
        b: n.b + (t.b - f.b),
    })
}

/// [`offset`] for a translucent token too: the colour moves, the alpha stays.
pub fn offset_keeping_alpha(token: Color, from: Color, to: Color) -> Color {
    if from == to {
        return token;
    }
    let moved = offset(
        token.with_alpha(1.0),
        from.with_alpha(1.0),
        to.with_alpha(1.0),
    );
    quantize(moved.with_alpha(token.a()))
}

/// `token` rebuilt between two new ends the way it sat between the old ones.
///
/// For a colour that is a mixture: a selected row is the surface with some
/// accent in it, disabled text is the surface with some text in it. The share
/// of `base_b` in `token` is measured in OKLab and applied to the new pair;
/// what the mixture does not explain (a selected row that is also a shade
/// darker) is carried over as it is.
pub fn blend_like(token: Color, base_a: Color, base_b: Color, new_a: Color, new_b: Color) -> Color {
    if base_a == new_a && base_b == new_b {
        return token;
    }
    if token.a() < 1.0 {
        return offset_keeping_alpha(token, base_b, new_b);
    }
    let (t, a, b) = (to_oklab(token), to_oklab(base_a), to_oklab(base_b));
    let (na, nb) = (to_oklab(new_a), to_oklab(new_b));
    let d = [b.l - a.l, b.a - a.a, b.b - a.b];
    let v = [t.l - a.l, t.a - a.a, t.b - a.b];
    let len2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    let share = if len2 > 1e-9 {
        ((v[0] * d[0] + v[1] * d[1] + v[2] * d[2]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let rest = [
        v[0] - share * d[0],
        v[1] - share * d[1],
        v[2] - share * d[2],
    ];
    from_oklab(Oklab {
        l: na.l + share * (nb.l - na.l) + rest[0],
        a: na.a + share * (nb.a - na.a) + rest[1],
        b: na.b + share * (nb.b - na.b) + rest[2],
    })
}

/// A token of the accent's hue, a selected row for one, given the new
/// accent's hue.
///
/// [`blend_like`] reads such a token as so much accent mixed into the surface.
/// The stock palettes do not build theirs that way: a selected row is a dark
/// shade of the accent's hue, darker than the surface and nowhere near the
/// line from the surface to a light accent. Read as a mixture it had almost no
/// accent in it, and a theme with an orange accent kept teal selections.
///
/// So the hue is what is carried over. The token keeps its lightness as it sat
/// against the surface, takes the new accent's hue, and its colourfulness
/// follows the accent's (a grey accent gives a grey selection). A token that
/// is not of the accent's hue, or has none, goes through [`blend_like`].
pub fn tint_like(
    token: Color,
    base_surface: Color,
    base_accent: Color,
    new_surface: Color,
    new_accent: Color,
) -> Color {
    if base_surface == new_surface && base_accent == new_accent {
        return token;
    }
    /// Below this chroma a colour has no hue to speak of.
    const NEUTRAL: f32 = 0.012;
    /// How far, in radians, a token's hue may sit from the accent's and still
    /// be a shade of it.
    const SAME_HUE: f32 = 0.9;
    let chroma = |c: Oklab| (c.a * c.a + c.b * c.b).sqrt();
    let (t, was) = (to_oklab(token), to_oklab(base_accent));
    let (tc, bc) = (chroma(t), chroma(was));
    let turn = {
        let d = (t.b.atan2(t.a) - was.b.atan2(was.a)).abs();
        d.min(std::f32::consts::TAU - d)
    };
    if token.a() < 1.0 || tc < NEUTRAL || bc < NEUTRAL || turn > SAME_HUE {
        return blend_like(token, base_surface, base_accent, new_surface, new_accent);
    }
    let (bs, ns, na) = (
        to_oklab(base_surface),
        to_oklab(new_surface),
        to_oklab(new_accent),
    );
    let nc = chroma(na);
    let c = tc * (nc / bc).min(1.5);
    let (ua, ub) = if nc < 1e-6 {
        (0.0, 0.0)
    } else {
        (na.a / nc, na.b / nc)
    };
    from_oklab(Oklab {
        l: (ns.l + (t.l - bs.l)).clamp(0.0, 1.0),
        a: c * ua,
        b: c * ub,
    })
}

/// The colour nearest `fg`, of the same hue, that reaches `target` contrast
/// against every colour of `against`.
///
/// `fg` itself when it already does. Otherwise the lightness is walked both
/// ways and the nearest that clears the target wins, so a colour is moved as
/// little as it takes and may cross to the other side of a surface when that
/// is the shorter way. When no lightness clears the target (surfaces at both
/// ends of the scale), the answer is the one that comes closest.
pub fn lift(fg: Color, against: &[Color], target: f32) -> Color {
    let fg = fg.with_alpha(1.0);
    if against.is_empty() || least_contrast(fg, against) >= target {
        return fg;
    }
    let lab = to_oklab(fg);
    let mut nearest: Option<(f32, Color)> = None;
    let mut best: (f32, Color) = (least_contrast(fg, against), fg);
    for step in 0..=255u16 {
        let l = f32::from(step) / 255.0;
        let candidate = from_oklab(Oklab { l, ..lab });
        let reached = least_contrast(candidate, against);
        if reached > best.0 {
            best = (reached, candidate);
        }
        if reached >= target {
            let distance = (l - lab.l).abs();
            if nearest.as_ref().is_none_or(|(d, _)| distance < *d) {
                nearest = Some((distance, candidate));
            }
        }
    }
    nearest.map_or(best.1, |(_, c)| c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Color {
        parse_hex(s).unwrap_or(Color::BLACK)
    }

    #[test]
    fn hex_is_read_strictly() {
        assert_eq!(parse_hex("#313131"), Some(Color::from_hex("#313131")));
        assert_eq!(parse_hex("B56C17"), Some(Color::from_hex("#b56c17")));
        assert_eq!(parse_hex(" #b56c1780 "), Some(Color::from_hex("#b56c1780")));
        for bad in [
            "", "#", "#12", "#12345", "#1234567", "#gggggg", "éé1", "#ééé", "red",
        ] {
            assert_eq!(parse_hex(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn hex_round_trips_and_shows_alpha_only_when_there_is_some() {
        assert_eq!(to_hex(hex("#B56C17")), "#b56c17");
        assert_eq!(to_hex(hex("#b56c1780")), "#b56c1780");
        for s in ["#000000", "#ffffff", "#6e6e6e", "#0fb5cc", "#12345678"] {
            assert_eq!(to_hex(hex(s)), s);
        }
    }

    #[test]
    fn oklab_round_trips_every_sampled_colour() {
        for r in (0..=255).step_by(17) {
            for g in (0..=255).step_by(17) {
                for b in (0..=255).step_by(17) {
                    let c = Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
                    assert_eq!(to_hex(from_oklab(to_oklab(c))), to_hex(c));
                }
            }
        }
    }

    #[test]
    fn oklab_knows_black_white_and_grey() {
        assert!(to_oklab(Color::BLACK).l.abs() < 1e-3);
        assert!((to_oklab(Color::WHITE).l - 1.0).abs() < 1e-3);
        let grey = to_oklab(hex("#777777"));
        assert!(grey.a.abs() < 1e-3 && grey.b.abs() < 1e-3);
    }

    #[test]
    fn an_offset_with_an_unmoved_anchor_is_the_token_itself() {
        let token = hex("#3c3f41");
        assert_eq!(offset(token, hex("#2b2d30"), hex("#2b2d30")), token);
    }

    #[test]
    fn an_offset_keeps_the_step_between_token_and_anchor() {
        // A surface a little lighter than its anchor stays a little lighter.
        let moved = offset(hex("#3c3f41"), hex("#2b2d30"), hex("#313131"));
        let step = to_oklab(hex("#3c3f41")).l - to_oklab(hex("#2b2d30")).l;
        let got = to_oklab(moved).l - to_oklab(hex("#313131")).l;
        assert!((step - got).abs() < 0.01, "{step} vs {got}");
    }

    #[test]
    fn a_translucent_token_is_left_alone_by_offset() {
        let veil = hex("#ffffff20");
        assert_eq!(offset(veil, hex("#000000"), hex("#ffffff")), veil);
        let moved = offset_keeping_alpha(hex("#0fb5cc40"), hex("#0fb5cc"), hex("#b56c17"));
        assert_eq!(to_hex(moved), "#b56c1740");
    }

    #[test]
    fn a_blend_keeps_its_share_of_the_second_colour() {
        let (a, b) = (hex("#202020"), hex("#0fb5cc"));
        let token = from_oklab({
            let (x, y) = (to_oklab(a), to_oklab(b));
            Oklab {
                l: x.l + 0.25 * (y.l - x.l),
                a: x.a + 0.25 * (y.a - x.a),
                b: x.b + 0.25 * (y.b - x.b),
            }
        });
        assert_eq!(blend_like(token, a, b, a, b), token);
        // Onto a new pair: a quarter of the way from the new surface to the
        // new accent, so warmer than the surface and nowhere near teal.
        let moved = blend_like(token, a, b, hex("#313131"), hex("#b56c17"));
        assert!(moved.r() > moved.b(), "{}", to_hex(moved));
        // Ends that changed nothing between them give the ends back.
        assert_eq!(
            to_hex(blend_like(a, a, b, hex("#313131"), hex("#b56c17"))),
            "#313131"
        );
    }

    #[test]
    fn a_lift_reaches_its_target_and_moves_no_more_than_it_must() {
        let page = hex("#6e6e6e");
        let lifted = lift(hex("#e2e2e2"), &[page], 4.5);
        assert!(lifted.contrast_ratio(page) >= 4.5);
        // The first grey that clears 4.5 on this page is #f1f1f1.
        assert_eq!(to_hex(lifted), "#f1f1f1");
        // Already readable: untouched.
        assert_eq!(lift(hex("#ffffff"), &[page], 4.5), hex("#ffffff"));
    }

    #[test]
    fn a_lift_keeps_the_hue() {
        let lifted = lift(hex("#b56c17"), &[hex("#313131")], 4.5);
        assert!(lifted.contrast_ratio(hex("#313131")) >= 4.5);
        assert!(
            lifted.r() > lifted.g() && lifted.g() > lifted.b(),
            "{}",
            to_hex(lifted)
        );
    }

    #[test]
    fn a_lift_may_cross_to_the_other_side() {
        // Dark grey text on a dark surface has nowhere darker to go.
        let lifted = lift(hex("#202020"), &[hex("#101010")], 4.5);
        assert!(lifted.contrast_ratio(hex("#101010")) >= 4.5);
        assert!(lifted.relative_luminance() > hex("#101010").relative_luminance());
    }

    #[test]
    fn a_lift_that_cannot_reach_its_target_comes_as_close_as_it_can() {
        // Nothing is 7:1 from both black and white; the best is the crossover.
        let lifted = lift(hex("#000000"), &[Color::BLACK, Color::WHITE], 7.0);
        let reached = least_contrast(lifted, &[Color::BLACK, Color::WHITE]);
        assert!(reached > 4.4 && reached < 4.7, "{reached}");
    }

    #[test]
    fn every_colour_can_be_made_readable_on_any_one_surface() {
        // The guarantee the derivation leans on: black and white cross at
        // 4.58:1, so 4.5 is always within reach of a single surface.
        for v in (0..=255).step_by(5) {
            let surface = Color::from_rgb(v as f32 / 255.0, v as f32 / 255.0, v as f32 / 255.0);
            for fg in ["#b56c17", "#0fb5cc", "#777777", "#ff0000"] {
                let lifted = lift(hex(fg), &[surface], 4.5);
                assert!(
                    lifted.contrast_ratio(surface) >= 4.5,
                    "{fg} on {}",
                    to_hex(surface)
                );
            }
        }
    }

    #[test]
    fn compositing_a_veil_gives_what_the_eye_sees() {
        assert_eq!(
            to_hex(quantize(over(hex("#00000080"), hex("#ffffff")))),
            "#7f7f7f"
        );
        assert_eq!(over(hex("#123456"), hex("#ffffff")), hex("#123456"));
    }
}
