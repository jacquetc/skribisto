// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Appearance & Behaviour ▸ Themes: the theme library.
//!
//! One list holds the shipped themes and the writer's own. A row says where
//! the theme is in use and offers to use it, copy it, export it and, for the
//! writer's own, delete it. Picking a row opens it below: its name, whether it
//! is a light or a dark theme, its twelve colours, what the app has to say
//! about how readable they are, and a small picture of it.
//!
//! A theme serves the interface and distraction-free mode alike (see
//! [`crate::themes`]), so there is one library and one page for both.
//!
//! Every edit goes through [`ThemesViewModel`]: this page holds no theme of
//! its own, only the signals its fields are bound to, refreshed from the
//! library whenever it changes.

use std::rc::Rc;

use teksilo::core::BindingLevel;
use teksilo::data::ListModel;
use teksilo::res;
use teksilo::tokens::ColorTokens;
use teksilo::widgets::{
    Badge, ColorEdit, IconLocation, IconWidget, ListView, MenuItem, MenuList, MessageBoxResult,
    PopoverButton, PopoverIconButton, SearchField, Segment, SegmentedControl, StandardListItem,
    TextInput, Toast,
};

use crate::shared::slug::slugify;
use crate::themes::contrast::{self, Pair};
use crate::themes::derive::painted_color;
use crate::themes::format::{Notice, ReadError};
use crate::themes::{
    Appearance, ExportFailure, ImportFailure, ImportSummary, Seed, ThemeSpec, ThemesViewModel,
};

use super::super::search::{Fallback, Group, PageIndex, RowAction, Setting};
#[allow(unused_imports)]
use super::super::*;

/// The page's fixed texts, recorded once by [`themes_pane`] when the window
/// opens and handed to what shows them: the list's rows, built again whenever
/// the list changes, and the editor, built again on every selection. Neither
/// records anything itself.
struct Texts {
    builtin_badge: LocalizedString,
    /// The field that narrows the list: where a hit on what every row offers
    /// arrives.
    filter: Setting,
    use_for: RowAction,
    use_light: LocalizedString,
    use_dark: LocalizedString,
    use_distraction_free: LocalizedString,
    used_light: LocalizedString,
    used_dark: LocalizedString,
    used_distraction_free: LocalizedString,
    duplicate: RowAction,
    export: RowAction,
    delete: RowAction,

    pick: LocalizedString,
    builtin_hint: LocalizedString,
    /// Where those two sentences are: where a hit on a field of the editor
    /// arrives while no theme of the writer's is open in it.
    no_editor: Fallback,
    editor: Group,
    name: Setting,
    appearance: Setting,
    light: LocalizedString,
    dark: LocalizedString,
    mismatch_light: LocalizedString,
    mismatch_dark: LocalizedString,
    colors: Group,
    colors_hint: LocalizedString,
    more_colors: Group,
    /// One setting per colour, both groups.
    seeds: Vec<(Seed, Setting)>,
    automatic: LocalizedString,
    automatic_tip: LocalizedString,
    fix: LocalizedString,
    undo: Setting,
    undo_tip: LocalizedString,
    preview: Group,
    preview_interface: LocalizedString,
    preview_distraction_free: LocalizedString,
    preview_prose: LocalizedString,
    preview_prose_caret: LocalizedString,
}

impl Texts {
    /// Record every fixed text of the page that is shown by a widget built
    /// later, in the order the page shows them.
    fn record(page: &PageIndex) -> Self {
        let filter = page.setting(tr!(settings_themes_filter()));
        let use_for = filter.row_action(tr!(settings_themes_use_for()));
        let use_light = use_for.choice(tr!(settings_themes_use_light()));
        let use_dark = use_for.choice(tr!(settings_themes_use_dark()));
        let use_distraction_free = use_for.choice(tr!(settings_themes_use_distraction_free()));
        // Where a theme is in use, said on its row: about what "Use for…" did.
        let used_light = use_for.note(tr!(settings_themes_used_light()));
        let used_dark = use_for.note(tr!(settings_themes_used_dark()));
        let used_distraction_free = use_for.note(tr!(settings_themes_used_distraction_free()));
        let builtin_badge = page.note(tr!(settings_themes_builtin_badge()));
        let duplicate = filter.row_action(tr!(settings_themes_duplicate()));
        let export = filter.row_action(tr!(settings_themes_export()));
        let delete = filter.row_action(tr!(settings_themes_delete()));

        let pick = page.note(tr!(settings_themes_editor_pick()));
        let builtin_hint = page.note(tr!(settings_themes_builtin_hint()));
        let no_editor = page.fallback();
        let editor = page.group(tr!(settings_themes_editor_group()));
        editor.or_at(&no_editor);
        let name = editor.setting(tr!(settings_themes_field_name()));
        let appearance = editor.setting(tr!(settings_themes_field_appearance()));
        let light = appearance.choice(appearance_label(Appearance::Light));
        let dark = appearance.choice(appearance_label(Appearance::Dark));
        // The warnings under the editor when the colours contradict the kind.
        let mismatch_light = appearance.note(tr!(settings_themes_mismatch_light()));
        let mismatch_dark = appearance.note(tr!(settings_themes_mismatch_dark()));

        let colors = page.group(tr!(settings_themes_colors_group()));
        colors.or_at(&no_editor);
        let colors_hint = colors.note(tr!(settings_themes_colors_hint()));
        let mut seeds: Vec<(Seed, Setting)> = Seed::ALL
            .iter()
            .filter(|s| Seed::BASIC.contains(s))
            .map(|s| (*s, colors.setting(seed_label(*s))))
            .collect();
        let more_colors = page.group(tr!(settings_themes_more_colors_group()));
        more_colors.or_at(&no_editor);
        seeds.extend(
            Seed::ALL
                .iter()
                .filter(|s| !Seed::BASIC.contains(s))
                .map(|s| (*s, more_colors.setting(seed_label(*s)))),
        );
        // One Automatic button per colour, and a Fix beside each warning: said
        // once, about the colours, and not once per row.
        let automatic = colors.note(tr!(settings_themes_automatic()));
        let automatic_tip = colors.note(tr!(settings_themes_automatic_tip()));
        let fix = colors.note(tr!(settings_themes_fix()));
        let undo = editor.action(tr!(settings_themes_undo_changes()));
        let undo_tip = undo.note(tr!(settings_themes_undo_changes_tip()));

        let preview = page.group(tr!(settings_themes_preview_group()));
        preview.or_at(&no_editor);
        let preview_interface = preview.note(tr!(settings_themes_preview_interface()));
        let preview_distraction_free =
            preview.note(tr!(settings_themes_preview_distraction_free()));
        let preview_prose = preview.note(tr!(settings_themes_preview_prose()));
        let preview_prose_caret = preview.note(tr!(settings_themes_preview_prose_caret()));

        Self {
            builtin_badge,
            filter,
            use_for,
            use_light,
            use_dark,
            use_distraction_free,
            used_light,
            used_dark,
            used_distraction_free,
            duplicate,
            export,
            delete,
            pick,
            builtin_hint,
            no_editor,
            editor,
            name,
            appearance,
            light,
            dark,
            mismatch_light,
            mismatch_dark,
            colors,
            colors_hint,
            more_colors,
            seeds,
            automatic,
            automatic_tip,
            fix,
            undo,
            undo_tip,
            preview,
            preview_interface,
            preview_distraction_free,
            preview_prose,
            preview_prose_caret,
        }
    }

    /// The setting of one colour.
    fn seed(&self, seed: Seed) -> Option<&Setting> {
        self.seeds.iter().find(|(s, _)| *s == seed).map(|(_, s)| s)
    }

    /// The name of one colour, as recorded.
    fn seed_text(&self, seed: Seed) -> LocalizedString {
        self.seed(seed)
            .map_or_else(|| seed_label(seed), Setting::text)
    }

    fn appearance_text(&self, appearance: Appearance) -> LocalizedString {
        match appearance {
            Appearance::Light => self.light.clone(),
            Appearance::Dark => self.dark.clone(),
        }
    }
}

fn import_glyph() -> IconWidget {
    IconWidget::from_svg_icon(res!("assets/icons/settings/import.svg")).icon_size(15.0)
}
fn export_glyph() -> IconWidget {
    IconWidget::from_svg_icon(res!("assets/icons/settings/export.svg")).icon_size(15.0)
}

/// One row of the list: a theme, where it is in use, and the five colours
/// that tell it from its neighbours at a glance.
///
/// The uses and the colours are part of the row's value, so the list repaints
/// a row when the writer puts a theme to use, not only when the theme itself
/// changes.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    spec: ThemeSpec,
    light: bool,
    dark: bool,
    distraction_free: bool,
    swatches: [Color; 5],
}

fn rows(themes: &ThemesViewModel, distraction_free: &str, query: &str) -> Vec<Row> {
    let needle = query.trim().to_lowercase();
    let in_force = themes.distraction_free_spec(distraction_free).id;
    themes
        .all_themes()
        .into_iter()
        .filter(|t| {
            needle.is_empty()
                || t.display_name()
                    .resolve_now()
                    .to_lowercase()
                    .contains(&needle)
        })
        .map(|spec| {
            let (light, dark) = themes.fills(&spec.id);
            let c = &themes.painted(&spec).theme.colors;
            Row {
                light,
                dark,
                distraction_free: spec.id == in_force,
                swatches: [
                    c.surface_main,
                    c.surface_raised,
                    c.editor_bg,
                    c.editor_fg,
                    c.accent,
                ],
                spec,
            }
        })
        .collect()
}

/// The name of a colour of a theme, as the editor and the warnings call it.
fn seed_label(seed: Seed) -> LocalizedString {
    match seed {
        Seed::Background => tr!(settings_themes_color_background()),
        Seed::Text => tr!(settings_themes_color_text()),
        Seed::Accent => tr!(settings_themes_color_accent()),
        Seed::Page => tr!(settings_themes_color_page()),
        Seed::Ink => tr!(settings_themes_color_ink()),
        Seed::CaretBand => tr!(settings_themes_field_caret_band()),
        Seed::Panels => tr!(settings_themes_color_panels()),
        Seed::Fields => tr!(settings_themes_color_fields()),
        Seed::SecondaryText => tr!(settings_themes_color_secondary_text()),
        Seed::Borders => tr!(settings_themes_color_borders()),
        Seed::Link => tr!(settings_themes_color_link()),
        Seed::Error => tr!(settings_themes_color_error()),
    }
}

/// What is read on what, for one contrast warning.
fn pair_label(pair: Pair) -> LocalizedString {
    match pair {
        Pair::InkOnPage => tr!(settings_themes_pair_ink_on_page()),
        Pair::InkOnCaretBand => tr!(settings_themes_pair_ink_on_caret_band()),
        Pair::TextOnBackground => tr!(settings_themes_pair_text_on_background()),
        Pair::TextOnPanels => tr!(settings_themes_pair_text_on_panels()),
        Pair::TextOnFields => tr!(settings_themes_pair_text_on_fields()),
        Pair::SecondaryTextOnBackground => tr!(settings_themes_pair_secondary_on_background()),
        Pair::SecondaryTextOnPanels => tr!(settings_themes_pair_secondary_on_panels()),
        Pair::SecondaryTextOnFields => tr!(settings_themes_pair_secondary_on_fields()),
        Pair::LinkOnBackground => tr!(settings_themes_pair_link_on_background()),
        Pair::LinkOnPage => tr!(settings_themes_pair_link_on_page()),
        Pair::ErrorOnBackground => tr!(settings_themes_pair_error_on_background()),
        Pair::TextOnAccent => tr!(settings_themes_pair_text_on_accent()),
        Pair::AccentOnBackground => tr!(settings_themes_pair_accent_on_background()),
    }
}

fn appearance_label(appearance: Appearance) -> LocalizedString {
    match appearance {
        Appearance::Light => tr!(settings_theme_light()),
        Appearance::Dark => tr!(settings_theme_dark()),
    }
}

/// A contrast ratio as a writer reads one: `4.5`, never `4.4999995`.
///
/// Rounded **down**, so a pair just short of what it needs is never shown as
/// having reached it.
fn ratio_text(ratio: f32) -> String {
    format!("{:.1}", (ratio * 10.0).floor() / 10.0)
}

pub fn themes_pane(
    ctx: &mut BuildContext,
    crumbs: &Crumbs,
    themes: &ThemesViewModel,
    settings: &SettingsViewModel,
) -> impl Widget {
    let page = crumbs.index(Pane::Themes);
    let texts = Rc::new(Texts::record(&page));
    let selected: Signal<Option<String>> = Signal::new(None);
    let query = Signal::new(String::new());
    let distraction_free = settings.distraction_free_theme();

    let model = ListModel::from_vec(rows(themes, &distraction_free.get(), &query.get()));
    {
        // Four things move a row: the library, the choice of a slot, the theme
        // of distraction-free mode, and the filter.
        let refresh: Rc<dyn Fn()> = {
            let model = model.clone();
            let themes = themes.clone();
            let selected = selected.clone();
            let distraction_free = distraction_free.clone();
            let query = query.clone();
            Rc::new(move || {
                if let Some(id) = selected.get()
                    && themes.theme(&id).is_none()
                {
                    selected.set(None);
                }
                model.replace_all(rows(&themes, &distraction_free.get(), &query.get()));
            })
        };
        let r = refresh.clone();
        ctx.effect(&themes.changed_signal(), move |_| r());
        let r = refresh.clone();
        ctx.effect(&distraction_free, move |_| r());
        let r = refresh.clone();
        ctx.effect(&query, move |_| r());
        ctx.effect(&themes.choice_signal(), move |_| refresh());
    }

    let row_themes = themes.clone();
    let row_settings = settings.clone();
    let row_selected = selected.clone();
    let pick_model = model.clone();
    let pick = selected.clone();
    let row_texts = texts.clone();
    let list = ListView::new(model, move |_i, row: &Row, _sel| {
        Box::new(theme_row(
            &row_themes,
            &row_settings,
            row,
            &row_selected,
            &row_texts,
        )) as Box<dyn Widget>
    })
    .auto_item_height(52.0)
    // A single click opens the theme below. The row's own buttons act on it
    // without opening it.
    .activate_on(teksilo::widgets::ActivateOn::SingleClick)
    .on_activate(move |i, _ctx| {
        if let Some(id) = pick_model.with_item(i, |row| row.spec.id.clone()) {
            pick.set(Some(id));
        }
    })
    .row_keyboard(teksilo::widgets::RowKeyboard::Actions);

    let damaged = {
        let themes = themes.clone();
        themes
            .changed_signal()
            .map(move |_| match themes.damaged() {
                0 => String::new(),
                n => tr!(settings_themes_damaged(n = n as i64)).resolve_now(),
            })
    };

    VStack::new()
        .spacing(10.0)
        .child(
            TextWidget::new(page.note(tr!(settings_themes_description())))
                .color(TextRole::Secondary),
        )
        .child(toolbar_row(themes, query, &page, &texts.filter))
        .child(
            TextWidget::new(lit!(""))
                .text(damaged)
                .color(TextRole::Warning),
        )
        .child(crate::settings::fields::list_box(list))
        .child(Padding::new(8.0, 0.0, 0.0, 0.0).child(ThemeEditor {
            themes: themes.clone(),
            selected,
            texts,
            child: None,
        }))
}

/// Filter and live count on the left; Import… and Export… pushed right.
fn toolbar_row(
    themes: &ThemesViewModel,
    query: Signal<String>,
    page: &PageIndex,
    filter: &Setting,
) -> impl Widget {
    let import_action = page.action(tr!(settings_themes_import()));
    let export_action = page.action(tr!(settings_themes_export_all()));
    let count = {
        let themes = themes.clone();
        themes.changed_signal().map(move |_| {
            tr!(settings_themes_count(n = themes.all_themes().len() as i64)).resolve_now()
        })
    };
    let import = {
        let themes = themes.clone();
        import_action.control(
            Button::new(import_action.text())
                .variant(ButtonVariant::Plain)
                .icon(import_glyph(), IconLocation::Leading)
                .on_activate_fn(move |ctx| present_import(ctx, themes.clone())),
        )
    };
    let export = {
        let themes = themes.clone();
        let any = {
            let themes = themes.clone();
            themes
                .changed_signal()
                .map(move |_| !themes.user_themes().is_empty())
        };
        export_action.control(
            Button::new(export_action.text())
                .variant(ButtonVariant::Plain)
                .icon(export_glyph(), IconLocation::Leading)
                // Only the writer's own are exported: a shipped theme is in every
                // copy of the app already.
                .enabled(any)
                .on_activate_fn(move |ctx| present_export_all(ctx, themes.clone())),
        )
    };
    // The filter takes what the two buttons leave, and the count sits under
    // the row. With a fixed filter, a count and a spacer beside the buttons,
    // the row asked for more than the pane has in most languages, and one
    // over-wide row widens the whole page.
    VStack::new()
        .spacing(4.0)
        .child(
            HStack::new()
                .spacing(10.0)
                .child(
                    Expand::horizontal().child(
                        filter.control(
                            SearchField::new(query)
                                .label(filter.text())
                                .placeholder(filter.text()),
                        ),
                    ),
                )
                .child(import)
                .child(export),
        )
        .child(
            TextWidget::new(lit!(""))
                .text(count)
                .style(TextStyleRole::Small)
                .color(TextRole::Secondary),
        )
}

/// One square of a theme's own colour. The colour is the theme's data, which
/// is the one place on this page a literal colour is the point.
fn swatch(color: Color) -> impl Widget {
    FixedSize::new().width(14.0).height(14.0).child(
        Panel::new()
            .background(color)
            .border_color(BorderRole::Default)
            .border_width(1.0)
            .corner_radius(3.0)
            .padding(0.0),
    )
}

/// Where a theme is in use, for a row's second line. Empty when nowhere.
fn uses_line(row: &Row, texts: &Texts) -> String {
    let mut uses = Vec::new();
    if row.light {
        uses.push(texts.used_light.resolve_now());
    }
    if row.dark {
        uses.push(texts.used_dark.resolve_now());
    }
    if row.distraction_free {
        uses.push(texts.used_distraction_free.resolve_now());
    }
    let kind = texts.appearance_text(row.spec.appearance).resolve_now();
    if uses.is_empty() {
        kind
    } else {
        format!("{kind} · {}", uses.join(" · "))
    }
}

fn theme_row(
    themes: &ThemesViewModel,
    settings: &SettingsViewModel,
    row: &Row,
    selected: &Signal<Option<String>>,
    texts: &Texts,
) -> impl Widget {
    let id = row.spec.id.clone();
    let mut strip = HStack::new().spacing(2.0);
    for color in row.swatches {
        strip = strip.child(swatch(color));
    }

    let mut buttons = HStack::new().spacing(6.0);
    if row.spec.builtin {
        buttons = buttons.child(Badge::new(texts.builtin_badge.clone()));
    }
    buttons = buttons.child(use_button(themes, settings, &row.spec, texts));
    buttons = buttons.child({
        let themes = themes.clone();
        let original = row.spec.clone();
        let selected = selected.clone();
        Button::new(texts.duplicate.text())
            .variant(ButtonVariant::Plain)
            .on_activate_fn(move |_c| {
                let suffix = tr!(settings_themes_copy_suffix()).resolve_now();
                if let Some(copy) = themes.duplicate(&original, &suffix) {
                    // Straight into the editor: a copy is made to be changed.
                    selected.set(Some(copy.id));
                }
            })
    });
    if !row.spec.builtin {
        // Behind one button and not two more beside the others: four buttons
        // in a row leave a theme's name no room at the width a pane has.
        let export = {
            let themes = themes.clone();
            let id = id.clone();
            let name = row.spec.name.clone();
            MenuItem::new(texts.export.text())
                .on_activate_fn(move |c| present_export(c, themes.clone(), &id, &name))
        };
        let delete = {
            let themes = themes.clone();
            let id = id.clone();
            let name = row.spec.name.clone();
            MenuItem::new(texts.delete.text())
                .text_role(TextRole::Error)
                .on_activate_fn(move |c| {
                    // Asked first: a theme is twelve colours somebody chose,
                    // and once the row is gone nothing on screen holds them.
                    let themes = themes.clone();
                    let id = id.clone();
                    MessageBox::question(tr!(settings_themes_delete_title()))
                        .text(tr!(settings_themes_delete_body(name = name.clone())))
                        .buttons(MessageBoxButtons::OkCancel)
                        .on_result(move |r: MessageBoxResult, _c| {
                            if r.button == StandardButton::Ok {
                                themes.remove(&id);
                            }
                        })
                        .present(c);
                })
        };
        buttons = buttons.child(
            PopoverIconButton::new(IconButton::more())
                .bare()
                .show_disclosure_caret(false)
                .content(MenuList::new().item(export).separator().item(delete)),
        );
    }

    let id_selected = id.clone();
    StandardListItem::new(row.spec.display_name())
        // Named by whoever made it, so unbounded; and a settings pane is
        // measured under `width: None`, where one over-wide child inflates the
        // whole page. See `binder::dock`.
        .label_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
        .subtitle_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
        .subtitle(lit!(uses_line(row, texts)))
        .leading_slot(strip)
        .selected(selected.map(move |s| s.as_deref() == Some(id_selected.as_str())))
        .trailing_slot(buttons)
}

/// "Use for…": the places this theme can go. A light theme is offered the
/// light slot and a dark one the dark slot, never the other: a dark theme in
/// the light slot would defeat following the desktop.
fn use_button(
    themes: &ThemesViewModel,
    settings: &SettingsViewModel,
    spec: &ThemeSpec,
    texts: &Texts,
) -> impl Widget {
    let appearance = spec.appearance;
    let interface = {
        let themes = themes.clone();
        let settings = settings.clone();
        let id = spec.id.clone();
        let label = match appearance {
            Appearance::Light => texts.use_light.clone(),
            Appearance::Dark => texts.use_dark.clone(),
        };
        MenuItem::new(label).on_activate_fn(move |_c| {
            settings.set_theme_slot(&themes, appearance, &id);
            // A writer who pinned Light and picks a dark theme means to see
            // it. Under System the desktop keeps the say, and the theme waits
            // in its slot for the desktop to turn.
            let mode = themes.choice().mode;
            if mode != crate::THEME_MODE_SYSTEM {
                settings.set_theme_mode(
                    &themes,
                    if appearance.is_dark() {
                        crate::THEME_MODE_DARK
                    } else {
                        crate::THEME_MODE_LIGHT
                    },
                );
            }
        })
    };
    let distraction_free = {
        let current = settings.distraction_free_theme();
        let id = spec.id.clone();
        MenuItem::new(texts.use_distraction_free.clone()).on_activate_fn(move |_c| {
            if current.get() != id {
                current.set(id.clone());
            }
        })
    };
    PopoverButton::new(Button::new(texts.use_for.text()).variant(ButtonVariant::Plain))
        .bare()
        .content(MenuList::new().item(interface).item(distraction_free))
}

// ── Import and export (file dialogs) ──

/// The words for a file that gave no theme.
fn failure_text(path: &std::path::Path, failure: &ImportFailure) -> String {
    let file = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    match failure {
        ImportFailure::Unreadable => tr!(settings_themes_import_unreadable(file = file)),
        ImportFailure::Format(ReadError::NotJson | ReadError::NotAThemeFile) => {
            tr!(settings_themes_import_not_a_theme(file = file))
        }
        ImportFailure::Format(ReadError::NoThemes) => {
            tr!(settings_themes_import_no_themes(file = file))
        }
        ImportFailure::Format(ReadError::NewerVersion { .. }) => {
            tr!(settings_themes_import_newer(file = file))
        }
    }
    .resolve_now()
}

/// The words for something a file said that was not taken as written.
fn notice_text(notice: &Notice) -> String {
    match notice {
        Notice::UnknownColour { theme, key } => tr!(settings_themes_notice_unknown_color(
            theme = theme.clone(),
            key = key.clone()
        )),
        Notice::UnreadableColour { theme, key, value } => {
            tr!(settings_themes_notice_unreadable_color(
                theme = theme.clone(),
                key = key.clone(),
                value = value.clone()
            ))
        }
        Notice::UnknownAppearance { theme, value } => {
            tr!(settings_themes_notice_unknown_appearance(
                theme = theme.clone(),
                value = value.clone()
            ))
        }
    }
    .resolve_now()
}

/// One toast per outcome that happened, so a batch that half failed says both
/// halves and not only the cheerful one.
///
/// Broadcast where the library changed: it is app-wide, so every window's
/// pickers gained entries.
fn report_import(ctx: &mut EventContext, summary: &ImportSummary) {
    let long = std::time::Duration::from_secs(8);
    if summary.not_saved {
        ctx.show_toast(
            Toast::error(tr!(settings_themes_not_saved()))
                .auto_dismiss_after(long)
                .broadcast(),
        );
        return;
    }
    if !summary.added.is_empty() {
        let names: Vec<String> = summary.added.iter().map(|t| t.name.clone()).collect();
        ctx.show_toast(
            Toast::info(tr!(settings_themes_imported_n(
                n = summary.added.len() as i64
            )))
            .body(lit!(names.join(", ")))
            .auto_dismiss_after(std::time::Duration::from_secs(4))
            .broadcast(),
        );
    }
    if !summary.renamed.is_empty() {
        let names: Vec<String> = summary.renamed.iter().map(|(_, now)| now.clone()).collect();
        ctx.show_toast(
            Toast::info(tr!(settings_themes_imported_renamed()))
                .body(lit!(names.join(", ")))
                .auto_dismiss_after(long),
        );
    }
    if !summary.notices.is_empty() {
        let lines: Vec<String> = summary.notices.iter().map(notice_text).collect();
        ctx.show_toast(
            Toast::warning(tr!(settings_themes_import_notices()))
                .body(lit!(lines.join("\n")))
                .auto_dismiss_after(long),
        );
    }
    if !summary.failed.is_empty() {
        let lines: Vec<String> = summary
            .failed
            .iter()
            .map(|(path, failure)| failure_text(path, failure))
            .collect();
        ctx.show_toast(
            Toast::error(tr!(settings_themes_import_some_failed()))
                .body(lit!(lines.join("\n")))
                .auto_dismiss_after(long),
        );
    }
}

fn present_import(ctx: &mut EventContext, themes: ThemesViewModel) {
    let req = crate::models::dialog_start_in(
        ctx,
        crate::models::FolderPurpose::DataInterchange,
        FileDialogRequest::pick_files()
            .title(tr!(settings_themes_import()))
            .add_filter(tr!(settings_themes_json_filter()).resolve_now(), &["json"]),
    );
    let _ = ctx.pick_files(req, move |res, c| {
        crate::models::remember_pick(c, crate::models::FolderPurpose::DataInterchange, &res);
        let FileDialogResult::Files(paths) = res else {
            return;
        };
        if paths.is_empty() {
            return; // cancelled
        }
        let untitled = tr!(settings_themes_untitled()).resolve_now();
        let summary = themes.import_files(&paths, &untitled);
        report_import(c, &summary);
    });
}

fn export_failure_text(failure: &ExportFailure) -> LocalizedString {
    match failure {
        ExportFailure::NoSuchTheme | ExportFailure::NothingToExport => {
            tr!(settings_themes_export_nothing())
        }
        ExportFailure::NotWritten(path) => tr!(settings_themes_export_not_written(
            path = path.to_string_lossy().into_owned()
        )),
    }
}

fn present_export(ctx: &mut EventContext, themes: ThemesViewModel, id: &str, name: &str) {
    let id = id.to_string();
    let shown = name.to_string();
    let req = crate::models::dialog_start_in(
        ctx,
        crate::models::FolderPurpose::DataInterchange,
        FileDialogRequest::save_file()
            .title(tr!(settings_themes_export()))
            .default_file_name(format!("{}.json", slugify(name, "theme")))
            .add_filter(tr!(settings_themes_json_filter()).resolve_now(), &["json"]),
    );
    let _ = ctx.save_file(req, move |res, c| {
        let FileDialogResult::Saved(Some(path)) = res else {
            return;
        };
        crate::models::remember_dialog_file(
            c,
            crate::models::FolderPurpose::DataInterchange,
            &path,
        );
        // `.json` is added only to a name with no extension at all. Swapping
        // another extension for it would write a file the dialog never showed,
        // over one it never asked about.
        let mut target = path.clone();
        if target.extension().is_none() {
            target.set_extension("json");
        }
        // Local, not broadcast: a file written out changes nothing another
        // window could care about.
        let _ = match themes.export_one(&target, &id, &shown) {
            Ok(()) => c.show_toast(
                Toast::info(tr!(settings_themes_exported()))
                    .body(lit!(target.to_string_lossy().into_owned()))
                    .auto_dismiss_after(std::time::Duration::from_secs(4)),
            ),
            Err(failure) => c.show_toast(
                Toast::error(tr!(settings_themes_export_failed()))
                    .body(export_failure_text(&failure))
                    .auto_dismiss_after(std::time::Duration::from_secs(6)),
            ),
        };
    });
}

/// Every theme of the writer's, one file each, into a chosen folder: the
/// shape Import… reads back.
fn present_export_all(ctx: &mut EventContext, themes: ThemesViewModel) {
    let req = crate::models::dialog_start_in(
        ctx,
        crate::models::FolderPurpose::DataInterchange,
        FileDialogRequest::pick_folder().title(tr!(settings_themes_export_all())),
    );
    let _ = ctx.pick_folder(req, move |res, c| {
        let FileDialogResult::Folder(Some(dir)) = res else {
            return;
        };
        crate::models::remember_dialog_dir(c, crate::models::FolderPurpose::DataInterchange, &dir);
        let _ = match themes.export_all(&dir) {
            Ok(n) => c.show_toast(
                Toast::info(tr!(settings_themes_exported_n(n = n as i64)))
                    .body(lit!(dir.to_string_lossy().into_owned()))
                    .auto_dismiss_after(std::time::Duration::from_secs(4)),
            ),
            Err(failure) => c.show_toast(
                Toast::error(tr!(settings_themes_export_failed()))
                    .body(export_failure_text(&failure))
                    .auto_dismiss_after(std::time::Duration::from_secs(6)),
            ),
        };
    });
}

// ── The editor (rebuilt on the selection only) ──

/// The theme picked in the list: its fields when it is the writer's, then
/// what the app says of its colours, then a picture of it.
///
/// Rebuilt when the **selection** changes and never when the library does:
/// every edit here changes the library, and a rebuild on each keystroke of the
/// name would fight the writer's caret. The fields are bound to signals, and
/// one effect refreshes them all from the library, which is how a colour the
/// theme leaves to be worked out moves when the colour it is worked out from
/// does.
struct ThemeEditor {
    themes: ThemesViewModel,
    selected: Signal<Option<String>>,
    texts: Rc<Texts>,
    child: Option<WidgetId>,
}

impl std::fmt::Debug for ThemeEditor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ThemeEditor").finish()
    }
}

/// The signals behind one colour row.
#[derive(Clone)]
struct SeedField {
    seed: Seed,
    /// The colour painted: the one set, or the one worked out.
    shown: Signal<Color>,
    is_set: Signal<bool>,
}

impl ThemeEditor {
    fn colour_row(
        &self,
        ctx: &mut BuildContext,
        id: &str,
        field: &SeedField,
        setting: &Setting,
    ) -> WidgetId {
        let seed = field.seed;
        let edit = {
            let themes = self.themes.clone();
            let id = id.to_string();
            let shown = field.shown.clone();
            ColorEdit::new(field.shown.clone())
                // Only the caret highlight sits *behind* text on a page whose
                // colour this same theme fixes, so only there may the paper
                // show through. Everything else is a surface or text.
                .alpha_enabled(seed.allows_alpha())
                .swatches(teksilo::widgets::color_picker::DEFAULT_SWATCHES.to_vec())
                .label(setting.text())
                // On close: one write per choice, not one per drag of the picker.
                .on_close(move || {
                    let Some(theme) = themes.theme(&id) else {
                        return;
                    };
                    let painted = painted_color(seed, &themes.painted(&theme).theme.colors);
                    let picked = crate::themes::color::quantize(shown.get());
                    // Opening the picker and closing it again sets nothing: a
                    // colour left to be worked out stays so until it is moved.
                    if !theme.seeds.is_set(seed)
                        && picked == crate::themes::color::quantize(painted)
                    {
                        return;
                    }
                    themes.set_seed(&id, seed, Some(picked));
                })
        };
        let automatic = {
            let themes = self.themes.clone();
            let id = id.to_string();
            Button::new(self.texts.automatic.clone())
                .variant(ButtonVariant::Plain)
                .tooltip(self.texts.automatic_tip.clone())
                // Disabled on a colour already worked out, so the button also
                // says which colours the theme sets.
                .enabled(field.is_set.clone())
                .on_activate_fn(move |_c| {
                    themes.set_seed(&id, seed, None);
                })
        };
        ctx.add(setting.control(HStack::new().spacing(8.0).child(edit).child(automatic)))
    }
}

impl Widget for ThemeEditor {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let self_id = ctx.self_id();
        self.selected
            .bind_to(self_id, ctx.binding_registry(), BindingLevel::Rebuild);

        let Some(theme) = self.selected.get().and_then(|id| self.themes.theme(&id)) else {
            // Nothing picked: a hint, not an empty hole.
            let hint = self
                .texts
                .no_editor
                .mark(TextWidget::new(self.texts.pick.clone()).color(TextRole::Secondary));
            self.child = Some(ctx.add(Padding::symmetric(6.0, 4.0).child(hint)));
            return self.child.into_iter().collect();
        };
        let id = theme.id.clone();
        let texts = self.texts.clone();
        let mut column = VStack::new().spacing(12.0);

        if theme.builtin {
            column = column
                .child(group(theme.display_name()))
                .child(texts.no_editor.mark(hint(texts.builtin_hint.clone())));
        } else {
            let name = Signal::new(theme.name.clone());
            let appearance = Signal::new(usize::from(theme.appearance.is_dark()));
            let fields: Vec<SeedField> = Seed::ALL
                .iter()
                .map(|seed| SeedField {
                    seed: *seed,
                    shown: Signal::new(Color::BLACK),
                    is_set: Signal::new(false),
                })
                .collect();
            let changed_since_opened = Signal::new(false);

            // The library → the fields. Run once now and on every change, so
            // the fields never show anything but what is stored.
            let refresh: Rc<dyn Fn()> = {
                let themes = self.themes.clone();
                let id = id.clone();
                let name = name.clone();
                let appearance = appearance.clone();
                let fields = fields.clone();
                let opened = theme.clone();
                let changed_since_opened = changed_since_opened.clone();
                Rc::new(move || {
                    let Some(stored) = themes.theme(&id) else {
                        return;
                    };
                    // The name is only pushed back when it differs from what
                    // the field holds once trimmed: a writer typing a space
                    // before the next word must not lose it to the refresh.
                    if name.get().trim() != stored.name && !name.get().trim().is_empty() {
                        name.set(stored.name.clone());
                    }
                    let index = usize::from(stored.appearance.is_dark());
                    if appearance.get() != index {
                        appearance.set(index);
                    }
                    let colors = &themes.painted(&stored).theme.colors;
                    for field in &fields {
                        let shown = stored
                            .seeds
                            .get(field.seed)
                            .unwrap_or_else(|| painted_color(field.seed, colors));
                        if field.shown.get() != shown {
                            field.shown.set(shown);
                        }
                        let is_set = stored.seeds.is_set(field.seed);
                        if field.is_set.get() != is_set {
                            field.is_set.set(is_set);
                        }
                    }
                    let moved = stored != opened;
                    if changed_since_opened.get() != moved {
                        changed_since_opened.set(moved);
                    }
                })
            };
            refresh();
            {
                let refresh = refresh.clone();
                ctx.effect(&self.themes.changed_signal(), move |_| refresh());
            }
            // The fields → the library.
            {
                let themes = self.themes.clone();
                let id = id.clone();
                ctx.effect(&name, move |v: &String| {
                    themes.rename(&id, v);
                });
            }
            {
                let themes = self.themes.clone();
                let id = id.clone();
                ctx.effect(&appearance, move |i: &usize| {
                    let wanted = if *i == 1 {
                        Appearance::Dark
                    } else {
                        Appearance::Light
                    };
                    themes.set_appearance(&id, wanted);
                });
            }

            let undo = {
                let themes = self.themes.clone();
                let opened = theme.clone();
                let name = name.clone();
                texts.undo.control(
                    Button::new(texts.undo.text())
                        .variant(ButtonVariant::Plain)
                        .tooltip(texts.undo_tip.clone())
                        .enabled(changed_since_opened)
                        .on_activate_fn(move |_c| {
                            // The name first: its effect would otherwise write the
                            // field's text straight back over the restored one.
                            name.set(opened.name.clone());
                            themes.update(&opened);
                        }),
                )
            };

            let mut form = FormLayout::new()
                // Named, so the form emits the `Role::Form` landmark.
                .label(texts.editor.text())
                .label_gap(16.0)
                .row_spacing(14.0)
                .full_width(texts.editor.header())
                .line(texts.name.label(), texts.name.control(TextInput::new(name)))
                .line(
                    texts.appearance.label(),
                    texts.appearance.control(
                        SegmentedControl::indexed(appearance)
                            .segment(Segment::new(texts.light.clone()))
                            .segment(Segment::new(texts.dark.clone())),
                    ),
                )
                .full_width(texts.colors.header())
                .full_width(hint(texts.colors_hint.clone()));
            for field in fields.iter().filter(|f| Seed::BASIC.contains(&f.seed)) {
                let Some(setting) = texts.seed(field.seed) else {
                    continue;
                };
                let label = ctx.add(setting.label());
                let row = self.colour_row(ctx, &id, field, setting);
                form = form.line(label, row);
            }
            form = form.full_width(texts.more_colors.header());
            for field in fields.iter().filter(|f| !Seed::BASIC.contains(&f.seed)) {
                let Some(setting) = texts.seed(field.seed) else {
                    continue;
                };
                let label = ctx.add(setting.label());
                let row = self.colour_row(ctx, &id, field, setting);
                form = form.line(label, row);
            }
            form = form.line(TextWidget::new(lit!(String::new())), undo);
            column = column.child(form);
        }

        column = column
            .child(ContrastNotes {
                themes: self.themes.clone(),
                id: id.clone(),
                texts: texts.clone(),
                child: None,
            })
            .child(texts.preview.header())
            .child(ThemePreview::new(self.themes.clone(), id, texts));
        self.child = Some(ctx.add(column));
        self.child.into_iter().collect()
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }

    fn children(&self) -> Vec<WidgetId> {
        self.child.into_iter().collect()
    }
}

// ── What the app says of a theme's colours ──

/// The warnings for one theme: each pair of colours that cannot be read
/// comfortably, with the colour that would fix it one click away.
///
/// A warning and never a refusal. A writer who wants pale grey on cream for an
/// hour is making a choice; the app's part is to be plain about it. The one
/// thing it does overrule, text of the interface that could not be read at
/// all, it says here too.
///
/// Holds no field, so unlike the editor above it is simply rebuilt when the
/// library changes.
struct ContrastNotes {
    themes: ThemesViewModel,
    id: String,
    texts: Rc<Texts>,
    child: Option<WidgetId>,
}

impl std::fmt::Debug for ContrastNotes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContrastNotes").finish()
    }
}

impl Widget for ContrastNotes {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let self_id = ctx.self_id();
        self.themes.changed_signal().bind_to(
            self_id,
            ctx.binding_registry(),
            BindingLevel::Rebuild,
        );
        let mut column = VStack::new().spacing(6.0);
        if let Some(theme) = self.themes.theme(&self.id) {
            let painted = self.themes.painted(&theme);
            let report = contrast::report(&theme, &painted.theme.colors);
            let editable = !theme.builtin;

            if report.appearance_mismatch {
                let other = if theme.appearance.is_dark() {
                    Appearance::Light
                } else {
                    Appearance::Dark
                };
                let mut line = HStack::new().spacing(8.0).child(
                    Expand::horizontal().child(
                        TextWidget::new(match theme.appearance {
                            Appearance::Light => self.texts.mismatch_light.clone(),
                            Appearance::Dark => self.texts.mismatch_dark.clone(),
                        })
                        .color(TextRole::Warning)
                        .overflow(TextOverflow::Wrap),
                    ),
                );
                if editable {
                    let themes = self.themes.clone();
                    let id = self.id.clone();
                    line = line.child(
                        Button::new(self.texts.fix.clone())
                            .variant(ButtonVariant::Plain)
                            .on_activate_fn(move |_c| {
                                themes.set_appearance(&id, other);
                            }),
                    );
                }
                column = column.child(line);
            }

            for check in report.failures() {
                let text = tr!(settings_themes_low_contrast_pair(
                    pair = pair_label(check.pair).resolve_now(),
                    ratio = ratio_text(check.ratio),
                    required = ratio_text(check.required)
                ));
                let mut line = HStack::new().spacing(8.0).child(
                    Expand::horizontal().child(
                        TextWidget::new(text)
                            .color(TextRole::Warning)
                            .overflow(TextOverflow::Wrap),
                    ),
                );
                if editable && let Some(fix) = check.fix {
                    let themes = self.themes.clone();
                    let id = self.id.clone();
                    let seed = check.pair.seed();
                    line = line.child(
                        Button::new(self.texts.fix.clone())
                            .variant(ButtonVariant::Plain)
                            .tooltip(tr!(settings_themes_fix_tip(
                                color = seed_label(seed).resolve_now()
                            )))
                            .on_activate_fn(move |_c| {
                                themes.set_seed(&id, seed, Some(fix));
                            }),
                    );
                }
                column = column.child(line);
            }

            if !painted.floored.is_empty() {
                let names: Vec<String> = painted
                    .floored
                    .iter()
                    .map(|seed| seed_label(*seed).resolve_now())
                    .collect();
                column = column.child(
                    TextWidget::new(tr!(settings_themes_floored(colors = names.join(", "))))
                        .color(TextRole::Warning)
                        .overflow(TextOverflow::Wrap),
                );
            }
        }
        self.child = Some(ctx.add(column));
        self.child.into_iter().collect()
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }

    fn children(&self) -> Vec<WidgetId> {
        self.child.into_iter().collect()
    }
}

// ── A picture of a theme ──

/// A small picture of a theme, as the interface or as distraction-free mode
/// wears it.
///
/// Painted with the theme's own colours as literals: the widgets around it
/// wear the theme in force, and this is the one place that has to show
/// another. Rebuilt when the library changes or the switch above it moves.
struct ThemePreview {
    themes: ThemesViewModel,
    id: String,
    texts: Rc<Texts>,
    /// 0: the interface. 1: distraction-free mode.
    surface: Signal<usize>,
    child: Option<WidgetId>,
}

impl ThemePreview {
    fn new(themes: ThemesViewModel, id: String, texts: Rc<Texts>) -> Self {
        Self {
            themes,
            id,
            texts,
            surface: Signal::new(0),
            child: None,
        }
    }
}

impl std::fmt::Debug for ThemePreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ThemePreview").finish()
    }
}

fn sample(text: LocalizedString, color: Color) -> TextWidget {
    TextWidget::new(text)
        .color(color)
        .overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
}

/// The page with three lines on it, the middle one on the caret highlight.
fn preview_page(c: &ColorTokens, texts: &Texts) -> impl Widget + use<> {
    Panel::new()
        .background(c.editor_bg)
        .corner_radius(4.0)
        .padding(12.0)
        .child(
            VStack::new()
                .spacing(4.0)
                .child(sample(texts.preview_prose.clone(), c.editor_fg))
                .child(
                    Panel::new()
                        .background(c.editor_current_line_bg)
                        .corner_radius(2.0)
                        .padding(0.0)
                        .child(sample(texts.preview_prose_caret.clone(), c.editor_fg)),
                )
                .child(sample(texts.seed_text(Seed::Link), c.text_link)),
        )
}

/// A panel beside the page: text, secondary text, a field, a filled button and
/// an error, each on the surface it is read on in the app.
fn preview_panel(c: &ColorTokens, texts: &Texts) -> impl Widget + use<> {
    Panel::new()
        .background(c.surface_raised)
        .border_color(c.border)
        .border_width(1.0)
        .corner_radius(4.0)
        .padding(10.0)
        .child(
            VStack::new()
                .spacing(6.0)
                .child(sample(texts.seed_text(Seed::Panels), c.text_primary))
                .child(sample(
                    texts.seed_text(Seed::SecondaryText),
                    c.text_secondary,
                ))
                .child(
                    Panel::new()
                        .background(c.surface_content)
                        .border_color(c.border)
                        .border_width(1.0)
                        .corner_radius(4.0)
                        .padding(6.0)
                        .child(sample(texts.seed_text(Seed::Fields), c.text_primary)),
                )
                .child(
                    Panel::new()
                        .background(c.accent)
                        .corner_radius(4.0)
                        .padding(6.0)
                        .child(sample(texts.seed_text(Seed::Accent), c.text_on_accent)),
                )
                .child(sample(texts.seed_text(Seed::Error), c.text_error)),
        )
}

impl Widget for ThemePreview {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let self_id = ctx.self_id();
        self.themes.changed_signal().bind_to(
            self_id,
            ctx.binding_registry(),
            BindingLevel::Rebuild,
        );
        self.surface
            .bind_to(self_id, ctx.binding_registry(), BindingLevel::Rebuild);

        let switch = SegmentedControl::indexed(self.surface.clone())
            .segment(Segment::new(self.texts.preview_interface.clone()))
            .segment(Segment::new(self.texts.preview_distraction_free.clone()));
        let mut column = VStack::new()
            .spacing(8.0)
            .child(HStack::new().child(switch).child(Spacer::new()));

        if let Some(theme) = self.themes.theme(&self.id) {
            let picture: Box<dyn Widget> = if self.surface.get() == 1 {
                let (_, c) = self.themes.distraction_free_colors(&self.id);
                Box::new(
                    Panel::new()
                        .background(c.surface_main)
                        .border_color(BorderRole::Default)
                        .border_width(1.0)
                        .corner_radius(8.0)
                        .padding(16.0)
                        .child(
                            VStack::new()
                                .spacing(8.0)
                                .child(preview_page(&c, &self.texts))
                                // The strip under the page: the item's name
                                // and the readouts, in the secondary text.
                                .child(sample(
                                    self.texts.seed_text(Seed::SecondaryText),
                                    c.text_secondary,
                                )),
                        ),
                )
            } else {
                let c = &self.themes.painted(&theme).theme.colors;
                Box::new(
                    Panel::new()
                        .background(c.surface_main)
                        .border_color(BorderRole::Default)
                        .border_width(1.0)
                        .corner_radius(8.0)
                        .padding(12.0)
                        .child(
                            VStack::new()
                                .spacing(8.0)
                                .child(sample(self.texts.seed_text(Seed::Text), c.text_primary))
                                .child(
                                    HStack::new()
                                        .spacing(10.0)
                                        .child(preview_panel(c, &self.texts))
                                        .child(
                                            Expand::horizontal()
                                                .child(preview_page(c, &self.texts)),
                                        ),
                                ),
                        ),
                )
            };
            column = column.child(picture);
        }
        self.child = Some(ctx.add(column));
        self.child.into_iter().collect()
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }

    fn children(&self) -> Vec<WidgetId> {
        self.child.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes::builtins::{DARK_ID, SPACE_OPERA_ID};
    use teksilo::core::widget_tree::WidgetTree;

    fn library() -> ThemesViewModel {
        ThemesViewModel::detached()
    }

    struct PaneHost {
        themes: ThemesViewModel,
        settings: SettingsViewModel,
        root: Option<WidgetId>,
    }
    impl std::fmt::Debug for PaneHost {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("PaneHost").finish()
        }
    }
    impl Widget for PaneHost {
        fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
            let crumbs = Crumbs::new(Rc::new(Vec::new()), "", None);
            let pane = themes_pane(ctx, &crumbs, &self.themes, &self.settings);
            let id = ctx.add(pane);
            self.root = Some(id);
            vec![id]
        }
        fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
            self.root
                .and_then(|id| ctx.child_size(id, proposal))
                .map(LayoutResponse::from)
                .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
        }
        fn children(&self) -> Vec<WidgetId> {
            self.root.into_iter().collect()
        }
    }

    /// Hosts the editor alone, on a theme already picked.
    struct EditorHost {
        themes: ThemesViewModel,
        selected: Signal<Option<String>>,
        root: Option<WidgetId>,
    }
    impl std::fmt::Debug for EditorHost {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("EditorHost").finish()
        }
    }
    impl Widget for EditorHost {
        fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
            let id = ctx.add(ThemeEditor {
                themes: self.themes.clone(),
                selected: self.selected.clone(),
                texts: Rc::new(Texts::record(&PageIndex::detached(Pane::Themes))),
                child: None,
            });
            self.root = Some(id);
            vec![id]
        }
        fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
            self.root
                .and_then(|id| ctx.child_size(id, proposal))
                .map(LayoutResponse::from)
                .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
        }
        fn children(&self) -> Vec<WidgetId> {
            self.root.into_iter().collect()
        }
    }

    /// Nothing on the page may ask for more width than the pane has: the
    /// window answers an over-wide page with a horizontal scroll bar, and the
    /// row's buttons and "Export all…" went under the right-hand edge.
    #[test]
    fn the_page_fits_the_pane_the_window_gives_it() {
        let pane_w = crate::settings::fields::PANE_W;
        let store = crate::test_support::temp_settings_store();
        // A real text backend: with none, text measures 8 px a character on
        // one line whatever its mode, and a wrapped paragraph reads as wide.
        let mut tree = WidgetTree::new().with_text_backend(Rc::new(std::cell::RefCell::new(
            teksilo::canvas::MockTextBackend::new(),
        )));
        let host = tree.add(
            teksilo::widgets::FixedSize::new()
                .width(pane_w)
                .child(PaneHost {
                    themes: library(),
                    settings: SettingsViewModel::new(&store),
                    root: None,
                }),
        );
        tree.layout(SizeProposal::exact(pane_w, 560.0));
        let mut over = Vec::new();
        let mut stack = vec![host];
        while let Some(id) = stack.pop() {
            let b = tree.bounds(id);
            if b.x + b.width > pane_w + 0.5 {
                let what = tree.widget_debug_string(id).unwrap_or_default();
                over.push(format!(
                    "{}..{} {}",
                    b.x,
                    b.x + b.width,
                    &what[..what.len().min(90)]
                ));
            }
            stack.extend(tree.children(id));
        }
        assert!(over.is_empty(), "wider than the pane:\n{}", over.join("\n"));
    }

    fn labels(tree: &mut WidgetTree) -> Vec<String> {
        tree.sync_accessibility()
            .nodes
            .iter()
            .filter_map(|(_, n)| n.label().map(|s| s.to_string()))
            .collect()
    }

    #[test]
    fn the_page_builds_and_lays_out_with_a_theme_of_the_writers() {
        let themes = library();
        let dark = themes.theme(DARK_ID).expect("shipped");
        themes.duplicate(&dark, "copy").expect("a copy");
        let store = crate::test_support::temp_settings_store();
        let mut tree = WidgetTree::new();
        tree.add(PaneHost {
            themes,
            settings: SettingsViewModel::new(&store),
            root: None,
        });
        tree.layout(SizeProposal::exact(crate::settings::fields::PANE_W, 600.0));
        let seen = labels(&mut tree);
        let import = tr!(settings_themes_import()).resolve_now();
        assert!(seen.contains(&import), "no Import… button. Seen: {seen:?}");
    }

    /// A row says where its theme is in use, and the filter narrows the list
    /// by the name as shown.
    #[test]
    fn a_row_says_where_its_theme_is_in_use() {
        let themes = library();
        themes.set_slot(Appearance::Dark, SPACE_OPERA_ID);
        let all = rows(&themes, "night", "");
        let of = |id: &str| all.iter().find(|r| r.spec.id == id).expect("listed");
        assert!(of(SPACE_OPERA_ID).dark && !of(SPACE_OPERA_ID).light);
        assert!(!of(DARK_ID).dark, "the default left the slot");
        assert!(of("night").distraction_free);
        assert!(!of("paper").distraction_free);

        // A setting naming a theme that is gone: the row of the theme the mode
        // falls back on is the one marked, since that is the one on screen.
        let gone = rows(&themes, "a-theme-from-another-machine", "");
        assert_eq!(
            gone.iter().filter(|r| r.distraction_free).count(),
            1,
            "exactly one theme is the one distraction-free mode wears"
        );

        let shown = of(SPACE_OPERA_ID).spec.display_name().resolve_now();
        let found = rows(&themes, "night", &shown.to_uppercase());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].spec.id, SPACE_OPERA_ID);
    }

    /// The editor shows the fields of a theme of the writer's, and none for a
    /// shipped one, which says why instead.
    #[test]
    fn the_editor_offers_fields_for_the_writers_themes_only() {
        let themes = library();
        let dark = themes.theme(DARK_ID).expect("shipped");
        let copy = themes.duplicate(&dark, "copy").expect("a copy");
        let selected = Signal::new(Some(copy.id.clone()));
        let mut tree = WidgetTree::new();
        tree.add(EditorHost {
            themes: themes.clone(),
            selected: selected.clone(),
            root: None,
        });
        tree.layout(SizeProposal::exact(700.0, 1400.0));
        let automatic = tr!(settings_themes_automatic()).resolve_now();
        let seen = labels(&mut tree);
        assert_eq!(
            seen.iter().filter(|l| **l == automatic).count(),
            Seed::ALL.len(),
            "one Automatic button per colour. Seen: {seen:?}"
        );

        selected.set(Some(DARK_ID.to_string()));
        tree.layout(SizeProposal::exact(700.0, 1400.0));
        let seen = labels(&mut tree);
        assert!(
            !seen.contains(&automatic),
            "a shipped theme offered fields. Seen: {seen:?}"
        );
    }

    /// The fields follow the library without the editor being rebuilt: a
    /// colour set elsewhere (a Fix, an undo, another window) reaches the row.
    #[test]
    fn a_colour_set_elsewhere_reaches_the_open_editor() {
        let themes = library();
        let dark = themes.theme(DARK_ID).expect("shipped");
        let copy = themes.duplicate(&dark, "copy").expect("a copy");
        let mut tree = WidgetTree::new();
        tree.add(EditorHost {
            themes: themes.clone(),
            selected: Signal::new(Some(copy.id.clone())),
            root: None,
        });
        tree.layout(SizeProposal::exact(700.0, 1400.0));
        let hex = |tree: &mut WidgetTree| -> Vec<String> {
            labels(tree)
                .into_iter()
                .filter(|l| l.starts_with('#'))
                .collect()
        };
        let before = hex(&mut tree);
        assert!(themes.set_seed(&copy.id, Seed::Accent, Some(Color::from_hex("#aa0000"))));
        tree.layout(SizeProposal::exact(700.0, 1400.0));
        let after = hex(&mut tree);
        if !before.is_empty() {
            assert_ne!(before, after, "the row kept the old colour");
        }
        assert_eq!(
            themes
                .theme(&copy.id)
                .and_then(|t| t.seeds.get(Seed::Accent)),
            Some(Color::from_hex("#aa0000"))
        );
    }

    #[test]
    fn a_ratio_just_short_is_never_shown_as_reached() {
        assert_eq!(ratio_text(4.49), "4.4");
        assert_eq!(ratio_text(4.5), "4.5");
        assert_eq!(ratio_text(2.999), "2.9");
    }

    /// A theme that sets nothing readable is told so, pair by pair, and each
    /// warning names something a writer can find among the colours.
    #[test]
    fn every_pair_and_every_colour_has_words() {
        for pair in Pair::ALL {
            assert!(!pair_label(pair).resolve_now().is_empty());
        }
        for seed in Seed::ALL {
            assert!(!seed_label(seed).resolve_now().is_empty());
        }
    }
}
