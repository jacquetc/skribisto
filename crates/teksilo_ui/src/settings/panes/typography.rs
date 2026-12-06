// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Editor ▸ Scene / Synopsis / Notes — one typography page per editor kind.
//!
//! All three are the *same* form over a different [`EditorTypography`] bundle, so the page
//! title is a parameter rather than three near-identical bodies.

use teksilo::widgets::{Segment, SegmentedControl};

use crate::settings::search::{Group, PageIndex, Setting};
use crate::shared::SynopsisInk;

#[allow(unused_imports)]
use super::super::*;

/// A `FontPicker` bound to a persisted typeface `Signal<String>` (bridged to
/// the picker's `Option<String>` selection; the effect mirrors external
/// changes — Reset — back into the picker). Self-populates from the shared
/// typesetter's real font database, including the bundled writing serifs, so
/// every offered name renders.
pub(in crate::settings) fn font_picker(
    ctx: &mut BuildContext,
    persisted: Signal<String>,
) -> impl Widget {
    let selection: Signal<Option<String>> = Signal::new(Some(persisted.get()));
    {
        let selection = selection.clone();
        ctx.effect(&persisted, move |p: &String| {
            if selection.get().as_deref() != Some(p.as_str()) {
                selection.set(Some(p.clone()));
            }
        });
    }
    let write_back = persisted.clone();
    // No `FixedSize::width` around it: this picker is only ever a `FormLayout`
    // field, and that layout places its field slot at `field_col_width`
    // unconditionally — a `FixedSize` there hands the slot's width straight back
    // out, so the 240 px it used to declare was never once honoured. See
    // `fields::slider_field` for the one place that is written down.
    FontPicker::new(selection)
        .placeholder(tr!(settings_field_typeface()))
        .on_select(move |f: &str, _ctx| write_back.set(f.to_string()))
}

/// Append the Typography group's rows to `form`, bound to `typo`'s live signals.
///
/// Extracted from [`typography_pane`] because the distraction-free page needs
/// the *same rows* under a page that also carries a column width and the
/// control-strip toggles, and the strip's quick-access popover needs them again
/// in a third place. `FormLayout` is a row-accumulating builder: this function
/// takes an existing `form: FormLayout` and returns it extended, and `teksu!`
/// has no form for that: every element it builds starts fresh from a type
/// path, never continues a value passed in. "Append to a form" is the shape
/// that composes here, not "return a widget".
///
/// `page` is the page the rows are recorded on for the settings search; the
/// quick-access popover passes `PageIndex::detached(..)`. The slider readouts
/// (percent, pixels) change at run time and are not recorded.
pub(crate) fn typography_rows(
    ctx: &mut BuildContext,
    form: FormLayout,
    typo: &EditorTypography,
    page: &PageIndex,
) -> FormLayout {
    let typography = page.group(tr!(settings_group_typography()));
    typography_rows_under(ctx, form, typo, &typography)
}

/// [`typography_rows`] under a Typography heading the page made itself, for the
/// page that puts a row of its own under the same heading.
pub(crate) fn typography_rows_under(
    ctx: &mut BuildContext,
    form: FormLayout,
    typo: &EditorTypography,
    typography: &Group,
) -> FormLayout {
    let typeface = typography.setting(tr!(settings_field_typeface()));
    typeface.also(tr!(settings_also_field_typeface()));
    let size = typography.setting(tr!(settings_field_size()));
    size.also(tr!(settings_also_field_text_size()));
    let line_height = typography.setting(tr!(settings_field_line_height()));
    line_height.also(tr!(settings_also_field_line_height()));
    let first_line_indent = typography.setting(tr!(settings_field_first_line_indent()));
    let spacing_before = typography.setting(tr!(settings_field_paragraph_spacing_before()));
    let spacing_after = typography.setting(tr!(settings_field_paragraph_spacing_after()));
    form.full_width(typography.header())
        .line(
            typeface.label(),
            typeface.control(font_picker(ctx, typo.font_family.clone())),
        )
        .line(
            size.label(),
            // Range from the bundle, not a literal: Ctrl+Wheel and Ctrl+= / Ctrl+−
            // step the same value, and a slider that offered a different span
            // would let a gesture reach a size this control cannot show — or
            // refuse one it can.
            size.control(slider_field(
                typo.size.clone(),
                typo.size_range.min,
                typo.size_range.max,
                typo.size_range.step,
                |v| crate::shared::units::percent(v as f64),
            )),
        )
        .line(
            line_height.label(),
            line_height.control(slider_field(
                typo.line_height.clone(),
                1.0,
                2.4,
                0.02,
                |v| format!("{v:.2}"),
            )),
        )
        .line(
            first_line_indent.label(),
            first_line_indent.control(slider_field(
                typo.first_line_indent.clone(),
                0.0,
                60.0,
                2.0,
                |v| crate::shared::units::pixels(v as f64),
            )),
        )
        .line(
            spacing_before.label(),
            spacing_before.control(slider_field(
                typo.para_spacing_before.clone(),
                0.0,
                40.0,
                2.0,
                |v| crate::shared::units::pixels(v as f64),
            )),
        )
        .line(
            spacing_after.label(),
            spacing_after.control(slider_field(
                typo.para_spacing_after.clone(),
                0.0,
                40.0,
                2.0,
                |v| crate::shared::units::pixels(v as f64),
            )),
        )
}

/// One segment of the synopsis's "Text color" choice, with the tooltip that says
/// what it does.
fn synopsis_ink_segment(setting: &Setting, ink: SynopsisInk) -> Segment {
    let (label, key, tip) = match ink {
        SynopsisInk::Normal => (
            tr!(settings_synopsis_ink_normal()),
            "settings.synopsis_ink.normal",
            tr!(settings_synopsis_ink_tip_normal()),
        ),
        SynopsisInk::Dimmed => (
            tr!(settings_synopsis_ink_dimmed()),
            "settings.synopsis_ink.dimmed",
            tr!(settings_synopsis_ink_tip_dimmed()),
        ),
    };
    Segment::new(setting.choice(label)).rich_tooltip_content(setting.tip(key, tip))
}

/// Normal / Dimmed, bound to the synopsis's stored ink.
fn synopsis_ink_control(
    ctx: &mut BuildContext,
    setting: &Setting,
    ink: Signal<SynopsisInk>,
) -> SegmentedControl {
    let segments = SynopsisInk::all()
        .into_iter()
        .map(|choice| (choice, synopsis_ink_segment(setting, choice)))
        .collect();
    super::appearance::choice_control(ctx, ink, segments)
}

/// One per-editor-type typography page (Scene / Synopsis / Notes): [`typography_rows`]
/// under its own page heading, the synopsis's text color on the one page whose bundle
/// carries it, then the switch that starts a new text of this kind justified.
/// Distraction-free and Corkboard append the same typography rows into pages of their
/// own alongside other fields, but neither of the other two: they dress texts whose
/// kind already has a switch (see `EditorTypography::justify_new_text`), and they are
/// never dimmed (see `EditorTypography::ink`).
pub(in crate::settings) fn typography_pane(
    ctx: &mut BuildContext,
    crumbs: &Crumbs,
    pane: Pane,
    typo: &EditorTypography,
) -> impl Widget {
    let page = crumbs.index(pane);
    let form = FormLayout::new()
        .label(pane.label())
        .label_gap(16.0)
        .row_spacing(14.0);
    let typography = page.group(tr!(settings_group_typography()));
    let mut form = typography_rows_under(ctx, form, typo, &typography);
    // In the Typography group, under the rows it sits beside: like them it only
    // dresses the editor, and writes nothing into the text.
    if let Some(ink) = &typo.ink {
        let synopsis_ink = typography.setting(tr!(settings_synopsis_ink()));
        form = form.line(
            synopsis_ink.label(),
            synopsis_ink.control(synopsis_ink_control(ctx, &synopsis_ink, ink.clone())),
        );
    }
    let new_text = page.group(tr!(settings_group_new_text()));
    let justify = new_text.setting(tr!(settings_justify_new_text()));
    let form = form
        // A group of its own: every row above only dresses the editor, while this
        // one writes an alignment into the text.
        .full_width(new_text.header())
        .line(
            justify.label(),
            justify.control(
                Toggle::new(typo.justify_new_text.clone())
                    .labelled_externally()
                    .rich_tooltip_content(justify.tip(
                        "settings.justify_new_text",
                        tr!(settings_justify_new_text_tip()),
                    )),
            ),
        );
    pane_frame(crumbs.of(pane), form)
}
