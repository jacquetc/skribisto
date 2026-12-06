// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Settings ▸ Work ▸ **Text replacements** — the per-project custom lexicon
//! manager ("btw" → "by the way", "--" → "—"), gated behind a leading
//! per-project master switch (`Work.custom_replacement_rules_enabled`).
//!
//! Shaped like the tag palette pane next to it: a description, the master
//! switch, then — only while it is on — a prominent two-field add row, a
//! filter + live count + Import…/Export… toolbar, and a bordered list. Each
//! row edits one rule in place: trigger, replacement, an enabled toggle
//! (deactivate without deleting), and delete.
//!
//! Not a `teksu!` limitation: `ListView` parses and builds fine through the macro. This
//! stays a chained-builder module by convention, matching the tag palette and dictionary
//! panes beside it, not because of anything the DSL can't express.

use teksilo::core::styles::TextInputVariant;
use teksilo::data::SortFilterListModel;
use teksilo::prelude::*;
use teksilo::res;
use teksilo::tokens::{BorderRole, SurfaceRole};
use teksilo::widgets::{
    BuiltInIcons, Button, ButtonVariant, Center, Expand, FixedSize, FormLayout, HStack, IconButton,
    IconLocation, IconWidget, ListView, MaxSize, MinSize, Padding, Panel, SearchField, Spacer,
    Switcher, TextInput, TextWidget, Toast, Toggle, VStack, ValidationState,
};

use crate::app_ids::HasWorkId;
use crate::models::TextReplacementRuleRow;
use crate::settings::TextReplacementRulesViewModel;
use crate::settings::search::PageIndex;
use crate::toast_scope::ToastWorkExt;

const TRIGGER_COL: &str = "trigger";
const TRIGGER_FIELD_WIDTH: f32 = 140.0;
const FILTER_FIELD_MAX_WIDTH: f32 = 260.0;

fn add_glyph() -> IconWidget {
    (BuiltInIcons::defaults().add)().icon_size(15.0)
}
fn import_glyph() -> IconWidget {
    IconWidget::from_svg_icon(res!("assets/icons/settings/import.svg")).icon_size(15.0)
}
fn export_glyph() -> IconWidget {
    IconWidget::from_svg_icon(res!("assets/icons/settings/export.svg")).icon_size(15.0)
}

/// The fixed texts of everything below the master switch, recorded once by
/// [`text_replacements_pane`] and handed to the widgets that show them, some of
/// which build again (the rows) and must not record anything themselves.
#[derive(Clone)]
struct RuleTexts {
    trigger: LocalizedString,
    replacement: LocalizedString,
    add: LocalizedString,
    filter: LocalizedString,
    import: LocalizedString,
    export: LocalizedString,
    row_enabled: LocalizedString,
    empty: LocalizedString,
}

/// The whole pane body. The caller wraps it in `pane_frame`.
pub(in crate::settings) fn text_replacements_pane(
    ctx: &mut BuildContext,
    page: &PageIndex,
    vm: &TextReplacementRulesViewModel,
) -> impl Widget {
    // What the page holds, said before any of it is built. Everything under the
    // master switch is shown only while it is on, so its texts are recorded against
    // the switch, which is always there: a hit then lands on something that exists.
    // The writer's own rules are not recorded: they are the project's data.
    let enable = page.setting(tr!(settings_text_repl_enable()));
    let texts = RuleTexts {
        trigger: enable.note(tr!(settings_text_repl_trigger_placeholder())),
        replacement: enable.note(tr!(settings_text_repl_replacement_placeholder())),
        add: enable.note(tr!(settings_text_repl_add())),
        filter: enable.note(tr!(settings_text_repl_filter())),
        import: enable.note(tr!(settings_text_repl_import())),
        export: enable.note(tr!(settings_text_repl_export())),
        row_enabled: enable.note(tr!(settings_text_repl_row_enabled())),
        empty: enable.note(tr!(settings_text_repl_empty())),
    };

    // The master switch is bridged to `Work.custom_replacement_rules_enabled` with the same
    // two-effect shape `work_structure_pane` uses for `chapter_mode`: one mirrors external
    // changes (an undo, a project switch) into the local toggle signal, the other pushes a
    // user toggle back through the write-and-persist call, which owns its own no-op guard.
    let enabled_source = vm.enabled_signal();
    let on: Signal<bool> = Signal::new(enabled_source.get());
    {
        let on = on.clone();
        ctx.effect(&enabled_source, move |v| {
            if on.get() != *v {
                on.set(*v);
            }
        });
    }
    {
        let vm = vm.clone();
        ctx.effect(&on, move |v| vm.set_enabled(*v));
    }

    // Bound by registry key (rather than the ad hoc `TooltipContent` this used to carry)
    // so the explanation cannot drift from the one `concept-text-replacement` gives
    // everywhere else, and so it cascades to `concept-smart-punctuation`.
    let toggle = Toggle::new(on.clone())
        .labelled_externally()
        .rich_tooltip(enable.concept(crate::tooltip_registry::CONCEPT_TEXT_REPLACEMENT));

    // Only the active body needs the `BuildContext` for its own effects, but `Switcher`
    // builds both children regardless of which is shown (the same shape every empty-state
    // Switcher here uses) — cheap for a settings-sized list. Off state is empty: the
    // toggle's tooltip already says what turning it on does.
    let content = Switcher::new(on.map(|v| usize::from(*v)))
        .child(Spacer::new())
        .child(active_body(ctx, vm, &texts));

    // Same FormLayout shell as the other Work override panes: master switch,
    // then the list body. The list itself stays a free-form VStack — FormLayout
    // is for labelled field pairs, not toolbars and bordered lists.
    FormLayout::new()
        .label(tr!(settings_page_text_replacements()))
        .label_gap(16.0)
        .row_spacing(14.0)
        .line(enable.label(), enable.control(toggle))
        .full_width(content)
}

/// The add row, toolbar and bordered list — everything that only makes sense
/// once the lexicon is active.
fn active_body(
    ctx: &mut BuildContext,
    vm: &TextReplacementRulesViewModel,
    texts: &RuleTexts,
) -> impl Widget {
    let filtered = SortFilterListModel::new(vm.list_model()).with_predicate(TRIGGER_COL, |text| {
        let needle = text.trim().to_lowercase();
        Box::new(move |row: &TextReplacementRuleRow| {
            needle.is_empty()
                || row.trigger.to_lowercase().contains(&needle)
                || row.replacement.to_lowercase().contains(&needle)
        })
    });
    let query = Signal::new(String::new());
    {
        // Pushed imperatively — `filters_signal` would `observe` a derived signal.
        let filter_view = filtered.clone();
        ctx.effect(&query, move |q| filter_view.set_filter(TRIGGER_COL, q));
    }

    let list_vm = vm.clone();
    let row_enabled = texts.row_enabled.clone();
    let list = ListView::from_source(
        filtered,
        move |_i, row: &TextReplacementRuleRow, _selected| {
            Box::new(RuleRowView {
                vm: list_vm.clone(),
                row: row.clone(),
                enabled_label: row_enabled.clone(),
                root_child: None,
            })
        },
    )
    .auto_item_height(46.0)
    // Each row is a small form: F2 (or Enter) goes into it, Tab moves among its
    // fields and Escape comes back to the list. A list is otherwise one Tab stop,
    // and the fields of a row were out of reach of the keyboard.
    .row_keyboard(teksilo::widgets::RowKeyboard::Actions);

    let empty_idx = {
        let vm = vm.clone();
        vm.changed_signal().map(move |_| usize::from(vm.is_empty()))
    };
    let list_card = Panel::new()
        .background(SurfaceRole::Content)
        .border_color(BorderRole::Default)
        .border_width(1.0)
        .corner_radius(8.0)
        .padding(0.0)
        .child(
            // The floor goes on the card, not the list: a `Switcher` reports its active
            // child's size, and a virtualised `ListView` given unbounded height inside the
            // pane's own scroll reports ~nothing.
            MinSize::new(0.0, crate::settings::fields::LIST_MIN_HEIGHT).child(
                Switcher::new(empty_idx)
                    .child(Expand::vertical().child(list))
                    .child(empty_state(texts.empty.clone())),
            ),
        );

    VStack::new()
        .spacing(16.0)
        .child(add_row(ctx, vm, texts))
        .child(toolbar_row(vm, query, texts))
        // `list_box`: the leftover height of the pane goes to the list, so one
        // scroll region replaces two. The floor it carries is the shared one — the
        // 300–320 px constants that used to live here were taller than the pane's
        // whole viewport, so the page scrolled at *minimum* content while the list
        // scrolled inside it.
        .child(crate::settings::fields::list_box(
            Expand::horizontal().child(list_card),
        ))
}

/// The prominent add row: trigger field, an arrow, the replacement field, and a filled button.
fn add_row(
    ctx: &mut BuildContext,
    vm: &TextReplacementRulesViewModel,
    texts: &RuleTexts,
) -> impl Widget {
    let trigger = Signal::new(String::new());
    let replacement = Signal::new(String::new());
    // Owned rather than derived: `.validation()` treats a bound signal as a shared *write*
    // target, and a `.map()` signal is lazy and read-only.
    let validation = Signal::new(ValidationState::None);

    {
        // Live as the writer types, not on commit — the same imperative-push shape the
        // filter and the tag-name warning use.
        let vm = vm.clone();
        let validation = validation.clone();
        ctx.effect(&trigger, move |typed| {
            validation.set(match vm.duplicate_trigger(typed, None) {
                Some(existing) => {
                    ValidationState::Warning(tr!(settings_text_repl_duplicate(trigger = existing)))
                }
                None => ValidationState::None,
            });
        });
    }

    // The keyboard goes back to the field after an add, ready for the next one.
    let back = crate::settings::FocusBack::default();
    let commit = {
        let vm = vm.clone();
        let trigger = trigger.clone();
        let replacement = replacement.clone();
        let validation = validation.clone();
        let back = back.clone();
        move |ctx: &mut EventContext| {
            let t = trigger.get().trim().to_string();
            if t.is_empty() {
                return;
            }
            // Only clear on a real add. The Add *button* is gated by `can_add`, but
            // Enter in either field is not gated by anything — so a writer who types
            // an existing trigger and hits Enter used to lose both fields with no
            // explanation. The inline warning is already on screen saying why; leaving
            // the text in place is what lets them act on it.
            if vm.create(&t, &replacement.get(), true).is_none() {
                return;
            }
            ctx.show_toast(
                Toast::info(tr!(settings_text_repl_added(trigger = t.clone())))
                    .scoped_id("text_repl.added", vm.work_id())
                    .target_work(vm.work_id()),
            );
            trigger.set(String::new());
            replacement.set(String::new());
            validation.set(ValidationState::None);
            back.focus(ctx);
        }
    };

    let trigger_field = {
        let commit = commit.clone();
        TextInput::new(trigger.clone())
            .label(texts.trigger.clone())
            .leading_slot(add_glyph().color(TextRole::Secondary))
            .placeholder(texts.trigger.clone())
            .validation(validation.clone())
            .on_submit_fn(move |ctx| commit(ctx))
    };
    let replacement_field = {
        let commit = commit.clone();
        TextInput::new(replacement.clone())
            .label(texts.replacement.clone())
            .placeholder(texts.replacement.clone())
            .on_submit_fn(move |ctx| commit(ctx))
    };

    let can_add = {
        let vm = vm.clone();
        trigger
            .zip(&vm.changed_signal())
            .map(move |(t, _)| vm.can_add(t))
    };
    let add_btn = Button::new(texts.add.clone())
        .variant(ButtonVariant::Filled)
        .enabled(can_add)
        .on_activate_fn(move |ctx| commit(ctx));

    HStack::new()
        .spacing(10.0)
        .child(
            FixedSize::new()
                .width(TRIGGER_FIELD_WIDTH)
                .child(crate::settings::FocusTarget::new(trigger_field, &back)),
        )
        .child(TextWidget::new(lit!("→")).color(TextRole::Secondary))
        .child(Expand::horizontal().child(replacement_field))
        .child(add_btn)
}

/// Filter + live count on the left, Import…/Export… pushed to the right.
fn toolbar_row(
    vm: &TextReplacementRulesViewModel,
    query: Signal<String>,
    texts: &RuleTexts,
) -> impl Widget {
    let count = {
        let vm = vm.clone();
        vm.changed_signal()
            .map(move |_| tr!(settings_text_repl_count(n = vm.rows().len() as i64)).resolve_now())
    };

    HStack::new()
        .spacing(10.0)
        .child(
            MaxSize::width(FILTER_FIELD_MAX_WIDTH).child(
                SearchField::new(query)
                    .label(texts.filter.clone())
                    .placeholder(texts.filter.clone()),
            ),
        )
        .child(
            TextWidget::new(lit!(""))
                .text(count)
                .color(TextRole::Secondary),
        )
        .child(Expand::horizontal().child(Spacer::new()))
        .child(import_button(vm, texts.import.clone()))
        .child(export_button(vm, texts.export.clone()))
}

/// `caption` is the button's text, also the file dialog's title.
fn import_button(vm: &TextReplacementRulesViewModel, caption: LocalizedString) -> impl Widget {
    let vm = vm.clone();
    let title = caption.clone();
    Button::new(caption)
        .variant(ButtonVariant::Plain)
        .icon(import_glyph(), IconLocation::Leading)
        .on_activate_fn(move |ctx| {
            let vm = vm.clone();
            let req = crate::models::dialog_start_in(
                ctx,
                crate::models::FolderPurpose::DataInterchange,
                FileDialogRequest::pick_file()
                    .title(title.clone())
                    .add_filter(tr!(settings_text_repl_csv_filter()).resolve_now(), &["csv"]),
            );
            let _ = ctx.pick_file(req, move |res, c| {
                if let FileDialogResult::File(Some(path)) = res {
                    crate::models::remember_dialog_file(
                        c,
                        crate::models::FolderPurpose::DataInterchange,
                        &path,
                    );
                    match vm.import_from(&path) {
                        Ok(s) => {
                            c.show_toast(
                                Toast::info(tr!(settings_text_repl_imported(
                                    added = s.added as i64,
                                    skipped = (s.duplicates + s.malformed) as i64
                                )))
                                .scoped_id("text_repl.imported", vm.work_id())
                                .target_work(vm.work_id()),
                            );
                        }
                        Err(e) => {
                            c.show_toast(
                                Toast::info(lit!(format!("{e:#}")))
                                    .scoped_id("text_repl.error", vm.work_id())
                                    .target_work(vm.work_id()),
                            );
                        }
                    }
                }
            });
        })
}

/// `caption` is the button's text, also the file dialog's title.
fn export_button(vm: &TextReplacementRulesViewModel, caption: LocalizedString) -> impl Widget {
    let vm = vm.clone();
    let title = caption.clone();
    Button::new(caption)
        .variant(ButtonVariant::Plain)
        .icon(export_glyph(), IconLocation::Leading)
        .on_activate_fn(move |ctx| {
            let vm = vm.clone();
            let req = crate::models::dialog_start_in(
                ctx,
                crate::models::FolderPurpose::DataInterchange,
                FileDialogRequest::save_file()
                    .title(title.clone())
                    .default_file_name("text-replacements.csv".to_string())
                    .add_filter(tr!(settings_text_repl_csv_filter()).resolve_now(), &["csv"]),
            );
            let _ = ctx.save_file(req, move |res, c| {
                if let FileDialogResult::Saved(Some(mut path)) = res {
                    crate::models::remember_dialog_file(
                        c,
                        crate::models::FolderPurpose::DataInterchange,
                        &path,
                    );
                    if path.extension().and_then(|e| e.to_str()) != Some("csv") {
                        path.set_extension("csv");
                    }
                    match vm.export_to(&path) {
                        Ok(n) => {
                            c.show_toast(
                                Toast::info(tr!(settings_text_repl_exported(n = n as i64)))
                                    .scoped_id("text_repl.exported", vm.work_id())
                                    .target_work(vm.work_id()),
                            );
                        }
                        Err(e) => {
                            c.show_toast(
                                Toast::info(lit!(format!("{e:#}")))
                                    .scoped_id("text_repl.error", vm.work_id())
                                    .target_work(vm.work_id()),
                            );
                        }
                    }
                }
            });
        })
}

/// One lexicon row: trigger, an arrow, replacement, an enabled toggle, delete.
///
/// A real `Widget` rather than a plain builder function, for the same reason
/// `TagRowView` is: `Toggle` and `TextInput` both write only to their
/// signals, so persisting an edit means observing those signals from an
/// effect, and `ctx` is the only place effects can be installed.
struct RuleRowView {
    vm: TextReplacementRulesViewModel,
    row: TextReplacementRuleRow,
    /// The caption beside the row's switch, recorded by [`text_replacements_pane`].
    enabled_label: LocalizedString,
    root_child: Option<WidgetId>,
}

impl std::fmt::Debug for RuleRowView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuleRowView")
            .field("trigger", &self.row.trigger)
            .finish()
    }
}

impl Widget for RuleRowView {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let id = self.row.id;

        // Trigger, with the duplicate warning live as it is typed.
        let trigger = Signal::new(self.row.trigger.clone());
        let validation = Signal::new(ValidationState::None);
        {
            let vm = self.vm.clone();
            let validation = validation.clone();
            ctx.effect(&trigger, move |typed| {
                // `Some(id)` excludes this row — a rule never collides with itself.
                validation.set(match vm.duplicate_trigger(typed, Some(id)) {
                    Some(existing) => ValidationState::Warning(tr!(settings_text_repl_duplicate(
                        trigger = existing
                    ))),
                    None => ValidationState::None,
                });
            });
        }
        // Both fields commit on Enter **and when editing finishes**, for the same reason as
        // `TagRowView`'s name field: nothing about a bare inline field says it must be
        // confirmed, so tabbing away or closing Settings must not silently discard it.
        // Each commit compares against the model first so an unmodified pass through the
        // field doesn't push a no-op undo step.
        let trigger_field = {
            let vm = self.vm.clone();
            let sig = trigger.clone();
            let commit = move || {
                let typed = sig.get();
                let current = vm
                    .rows()
                    .into_iter()
                    .find(|r| r.id == id)
                    .map(|r| r.trigger);
                if current.as_deref() == Some(typed.as_str()) {
                    return;
                }
                // Blank or already taken: the view-model refuses it (two rules on one
                // trigger is incoherent, not merely untidy). Put the stored trigger back
                // in the field rather than leaving the rejected text sitting there — an
                // inline field that keeps showing what was NOT saved is how a writer ends
                // up believing a rule exists under a trigger it does not.
                if !vm.set_trigger(id, &typed)
                    && let Some(stored) = current
                {
                    sig.set(stored);
                }
            };
            let on_commit = commit.clone();
            TextInput::new(trigger.clone())
                .label(tr!(settings_text_repl_trigger_placeholder()))
                .variant(TextInputVariant::Bare)
                .validation(validation)
                .on_submit_fn(move |_c| commit())
                .on_commit_fn(move |_c| on_commit())
        };

        let replacement = Signal::new(self.row.replacement.clone());
        let replacement_field = {
            let vm = self.vm.clone();
            let sig = replacement.clone();
            let commit = move || {
                let typed = sig.get();
                let current = vm
                    .rows()
                    .into_iter()
                    .find(|r| r.id == id)
                    .map(|r| r.replacement);
                // Blank IS meaningful here — it makes the rule delete the trigger outright.
                if current.as_deref() != Some(typed.as_str()) {
                    vm.set_replacement(id, &typed);
                }
            };
            let on_commit = commit.clone();
            TextInput::new(replacement.clone())
                .label(tr!(settings_text_repl_replacement_placeholder()))
                .variant(TextInputVariant::Bare)
                .on_submit_fn(move |_c| commit())
                .on_commit_fn(move |_c| on_commit())
        };

        // The toggle writes only to its signal, so the write-back rides an effect, guarded
        // against echoing its own write back in on the next refresh.
        let enabled = Signal::new(self.row.enabled);
        {
            let vm = self.vm.clone();
            ctx.effect(&enabled, move |on| {
                let current = vm
                    .rows()
                    .into_iter()
                    .find(|r| r.id == id)
                    .map(|r| r.enabled);
                if current != Some(*on) {
                    vm.set_rule_enabled(id, *on);
                }
            });
        }
        // `.label(..)`, not `.tooltip(..)`: a tooltip is not an accessible name, and
        // `Toggle` asserts on a nameless switch — a screen reader would otherwise
        // announce bare "switch" for every row. It crashed the pane outright the
        // first time a rule existed to render.
        let toggle = Toggle::new(enabled).label(self.enabled_label.clone());

        let delete = {
            let vm = self.vm.clone();
            let trigger_label = self.row.trigger.clone();
            IconButton::clear()
                .embedded()
                .tooltip(tr!(settings_text_repl_delete(
                    trigger = trigger_label.clone()
                )))
                .on_activate_fn(move |c| {
                    vm.delete(&[id]);
                    c.show_toast(
                        Toast::info(tr!(settings_text_repl_deleted(
                            trigger = trigger_label.clone()
                        )))
                        .scoped_id("text_repl.deleted", vm.work_id())
                        .target_work(vm.work_id()),
                    );
                })
        };

        let body = Padding::symmetric(6.0, 12.0).child(
            HStack::new()
                .spacing(8.0)
                .child(
                    FixedSize::new()
                        .width(TRIGGER_FIELD_WIDTH)
                        .child(trigger_field),
                )
                .child(TextWidget::new(lit!("→")).color(TextRole::Secondary))
                .child(Expand::horizontal().child(replacement_field))
                .child(toggle)
                .child(delete),
        );
        // A list row is named after its first named control unless it names itself, and
        // here that is the shorthand field, labelled "Shorthand" in every row: a screen
        // reader moving down the list heard the same word on every rule. The row is the
        // rule, so it says the rule, in the words the page's own description uses.
        let name = tr!(settings_text_repl_row_name(
            trigger = self.row.trigger.clone(),
            replacement = self.row.replacement.clone()
        ));
        let root = ctx.add(body.access_label(name));
        self.root_child = Some(root);
        vec![root]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root_child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }

    fn children(&self) -> Vec<WidgetId> {
        self.root_child.into_iter().collect()
    }
}

/// Shown instead of an empty bordered box, which reads as broken.
fn empty_state(text: LocalizedString) -> impl Widget {
    Center::new().child(
        VStack::new().spacing(4.0).child(
            TextWidget::new(text)
                .style(TextStyleRole::Small)
                .color(TextRole::Secondary),
        ),
    )
}

/// Headless layout tests for the pane and its rows.
///
/// `Toggle::accessibility` asserts on a switch with no accessible name — a real crash a
/// `.tooltip(..)`-only enable switch shipped, invisible to every non-building test. A11y
/// assertions and layout panics only fire when a widget is actually mounted and laid out,
/// so mount them.
#[cfg(all(test, feature = "mocks"))]
mod tests {
    use std::rc::Rc;

    use frontend::AppContext;
    use teksilo::prelude::SizeProposal;

    use super::*;
    use crate::app_ids::AppIds;
    use crate::models::TextReplacementRuleListModel;
    use crate::singles::SingleWork;

    fn vm(enabled: bool) -> (Rc<AppContext>, TextReplacementRulesViewModel) {
        let ctx = Rc::new(AppContext::new());
        let work = SingleWork::new(ctx.clone());
        work.set_custom_replacement_rules_enabled(enabled);
        let ids = AppIds::new();
        let vm = TextReplacementRulesViewModel::new(
            TextReplacementRuleListModel::new(ctx.clone(), ids.clone()),
            work,
            ids,
        );
        (ctx, vm)
    }

    /// A row must mount and lay out. This is the test that fails — by panicking
    /// inside `Toggle` — if the enable switch ever loses its accessible label
    /// again.
    #[test]
    fn a_rule_row_mounts_and_lays_out() {
        let (ctx, vm) = vm(true);
        let row = vm
            .rows()
            .into_iter()
            .next()
            .expect("the mock lexicon ships rules");
        let mut tree = crate::test_support::tree_with_settings(&ctx);
        tree.add(RuleRowView {
            vm: vm.clone(),
            row,
            enabled_label: tr!(settings_text_repl_row_enabled()),
            root_child: None,
        });
        tree.layout(SizeProposal::exact(crate::settings::fields::PANE_W, 46.0));
        // The assertion lives in `Toggle::accessibility`, which only runs when
        // the AccessKit tree is built — laying out alone would not reach it.
        tree.sync_accessibility();
    }

    /// Every row, not just the first: the mock lexicon carries an enabled rule, a
    /// caseless one and a disabled one, and a row's own state feeds its widgets.
    #[test]
    fn every_rule_row_mounts() {
        let (ctx, vm) = vm(true);
        for row in vm.rows() {
            let mut tree = crate::test_support::tree_with_settings(&ctx);
            tree.add(RuleRowView {
                vm: vm.clone(),
                row: row.clone(),
                enabled_label: tr!(settings_text_repl_row_enabled()),
                root_child: None,
            });
            tree.layout(SizeProposal::exact(crate::settings::fields::PANE_W, 46.0));
            tree.sync_accessibility();
        }
    }

    /// Hosts the pane so it can be mounted: `text_replacements_pane` needs a
    /// `&mut BuildContext`, which only exists inside a `Widget::build`.
    struct PaneHost {
        vm: Option<TextReplacementRulesViewModel>,
        root_child: Option<WidgetId>,
    }

    impl std::fmt::Debug for PaneHost {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("PaneHost").finish()
        }
    }

    impl Widget for PaneHost {
        fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
            let vm = self.vm.take().expect("built once");
            let page = PageIndex::detached(crate::settings::Pane::WorkTextReplacements);
            let body = text_replacements_pane(ctx, &page, &vm);
            let root = ctx.add(body);
            self.root_child = Some(root);
            vec![root]
        }

        fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
            self.root_child
                .and_then(|id| ctx.child_size(id, proposal))
                .map(LayoutResponse::from)
                .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
        }

        fn children(&self) -> Vec<WidgetId> {
            self.root_child.into_iter().collect()
        }
    }

    /// Mount the pane and return how many text inputs the accessibility tree
    /// exposes — the add row contributes two (trigger + replacement), so this is
    /// a direct read of whether the master switch actually gated the body.
    fn mount_pane_inputs(enabled: bool) -> usize {
        use teksilo::core::accesskit::Role;
        let (ctx, vm) = vm(enabled);
        let mut tree = crate::test_support::tree_with_settings(&ctx);
        tree.add(PaneHost {
            vm: Some(vm),
            root_child: None,
        });
        tree.layout(SizeProposal::exact(crate::settings::fields::PANE_W, 520.0));
        let update = tree.sync_accessibility();
        update
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::TextInput)
            .count()
    }

    fn mount_pane(enabled: bool) {
        let _ = mount_pane_inputs(enabled);
    }

    /// Flipping the switch on an ALREADY-MOUNTED pane must re-gate the body.
    ///
    /// The build-time test above passes even when the `Switcher` is stuck,
    /// because it mounts a fresh pane per state. This is the path a writer takes:
    /// open the pane, click the switch, and expect the add row to appear or go
    /// away under them.
    #[test]
    fn flipping_the_master_switch_re_gates_a_mounted_pane() {
        use teksilo::core::accesskit::Role;
        let (ctx, vm) = vm(true);
        let mut tree = crate::test_support::tree_with_settings(&ctx);
        tree.add(PaneHost {
            vm: Some(vm.clone()),
            root_child: None,
        });
        tree.layout(SizeProposal::exact(crate::settings::fields::PANE_W, 520.0));

        let inputs = |tree: &mut teksilo::core::widget_tree::WidgetTree| {
            tree.sync_accessibility()
                .nodes
                .iter()
                .filter(|(_, n)| n.role() == Role::TextInput)
                .count()
        };
        assert!(
            inputs(&mut tree) >= 2,
            "starts on, so the add row is present"
        );

        vm.set_enabled(false);
        tree.layout(SizeProposal::exact(crate::settings::fields::PANE_W, 520.0));
        assert_eq!(
            inputs(&mut tree),
            0,
            "switching off must take the add row away, not leave it editable"
        );

        vm.set_enabled(true);
        tree.layout(SizeProposal::exact(crate::settings::fields::PANE_W, 520.0));
        assert!(
            inputs(&mut tree) >= 2,
            "switching back on must bring the add row back"
        );
    }

    /// The master switch must actually gate the body, in BOTH directions. The
    /// `Switcher` is driven by a mapped signal off the toggle, and a stuck one
    /// would leave the add row and the list on screen for a project that has the
    /// feature switched off — offering edits to a lexicon that will never fire.
    #[test]
    fn the_master_switch_gates_the_add_row() {
        assert_eq!(
            mount_pane_inputs(false),
            0,
            "switched off, the pane must show only the hint — no add row"
        );
        assert!(
            mount_pane_inputs(true) >= 2,
            "switched on, the add row's trigger and replacement fields must be present"
        );
    }

    /// The whole pane, switched on — the add row, the toolbar and a populated
    /// list, which is the state a writer actually sees.
    #[test]
    fn the_pane_mounts_with_the_switch_on() {
        mount_pane(true);
    }

    /// And switched off, where the `Switcher` shows the explanatory hint instead.
    #[test]
    fn the_pane_mounts_with_the_switch_off() {
        mount_pane(false);
    }
}
