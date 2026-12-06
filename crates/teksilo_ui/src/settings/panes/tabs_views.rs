// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Appearance & Behavior ▸ Tabs & views: how many tabs each side of the editor keeps,
//! and which view a container opens on.
//!
//! Under Appearance & Behavior rather than Editor, where both rows used to sit on the
//! Editor Behavior page: the Editor section is the writing surface, how it looks and what
//! it does as you type, and these two are about how the window manages what is open.

use teksilo::widgets::{ComboBox, Segment, SegmentedControl};

use crate::shared::TabLimit;

#[allow(unused_imports)]
use super::super::*;
use crate::DEFAULT_VIEW_LAST;

/// The container type a row of "Container views" is for, named as the binder names it.
fn view_slot_label(slot: ViewSlot) -> LocalizedString {
    match slot {
        ViewSlot::Book => tr!(create_book()),
        ViewSlot::Part => tr!(create_part()),
        ViewSlot::Chapter => tr!(create_chapter()),
        ViewSlot::Note => tr!(create_note_folder()),
        ViewSlot::Folder => tr!(create_folder()),
    }
}

/// What a type's choice offers: "last", then every view its bar can show, in bar order.
pub(in crate::settings) fn default_view_choices(slot: ViewSlot) -> Vec<String> {
    std::iter::once(DEFAULT_VIEW_LAST.to_string())
        .chain(slot.views().into_iter().map(|v| v.id))
        .collect()
}

/// The items of a type's choice when `stored` is what is stored: [`default_view_choices`],
/// and the stored id after them when the bar no longer offers it (an extension's view,
/// the extension since removed).
///
/// A combo box shows its placeholder for a value that is not one of its items, so
/// without it the choice still in force would read as a blank, and the fallback in
/// [`default_view_label`] would never be reached.
fn default_view_items(slot: ViewSlot, stored: Option<&str>) -> Vec<String> {
    let mut items = default_view_choices(slot);
    if let Some(id) = stored.filter(|id| !id.is_empty() && !items.iter().any(|item| item == id)) {
        items.push(id.to_string());
    }
    items
}

/// The choice for one type of container, over its stored setting.
fn default_view_combo(slot: ViewSlot, selected: Signal<Option<String>>) -> ComboBox<String> {
    let items = default_view_items(slot, selected.get().as_deref());
    ComboBox::from_items(items, selected, move |id: &String| {
        default_view_label(slot, id)
    })
}

/// The label of one choice: the sentinel's own, or the label the bar gives the view.
fn default_view_label(slot: ViewSlot, id: &str) -> LocalizedString {
    if id == DEFAULT_VIEW_LAST {
        return tr!(settings_default_view_last());
    }
    match slot.views().into_iter().find(|v| v.id == id) {
        Some(view) => (view.label)(),
        // A view that is no longer offered (an extension that was removed): its id is
        // the one honest name left.
        None => lit!(id.to_string()),
    }
}

/// Display name for each tab limit.
fn tab_limit_label(limit: TabLimit) -> LocalizedString {
    match limit {
        TabLimit::One => tr!(settings_tab_limit_one()),
        TabLimit::Five => tr!(settings_tab_limit_five()),
        TabLimit::All => tr!(settings_tab_limit_all()),
    }
}

/// What each limit does, as a per-segment tooltip, the same self-documenting shape as
/// the caret band's.
fn tab_limit_tip(limit: TabLimit) -> (&'static str, LocalizedString) {
    match limit {
        TabLimit::One => ("settings.tab_limit.one", tr!(settings_tab_limit_tip_one())),
        TabLimit::Five => (
            "settings.tab_limit.five",
            tr!(settings_tab_limit_tip_five()),
        ),
        TabLimit::All => ("settings.tab_limit.all", tr!(settings_tab_limit_tip_all())),
    }
}

/// Bridge the stored tab limit to the `SegmentedControl`'s `usize`, and return the
/// index signal: two guarded effects, the caret band's shape, whose `!=` guards stop
/// the two signals writing each other back and forth for ever.
fn bridge_tab_limit(ctx: &mut BuildContext, limit: Signal<TabLimit>) -> Signal<usize> {
    let index: Signal<usize> = Signal::new(limit.get().to_index());
    {
        let index = index.clone();
        ctx.effect(&limit, move |l: &TabLimit| {
            let i = l.to_index();
            if index.get() != i {
                index.set(i);
            }
        });
    }
    {
        ctx.effect(&index, move |i| {
            let l = TabLimit::from_index(*i);
            if limit.get() != l {
                limit.set(l);
            }
        });
    }
    index
}

/// Appearance & Behavior ▸ Tabs & views: the tab limit and the container-view memory.
pub(in crate::settings) fn tabs_views_pane(
    ctx: &mut BuildContext,
    crumbs: &Crumbs,
    vm: &SettingsViewModel,
) -> impl Widget {
    let page = crumbs.index(Pane::TabsViews);
    let tabs = page.group(tr!(settings_group_tabs()));
    let tab_limit = tabs.setting(tr!(settings_tab_limit()));
    let container_views = page.group(tr!(settings_group_container_views()));

    let tab_limit_control = TabLimit::all().into_iter().fold(
        SegmentedControl::indexed(bridge_tab_limit(ctx, vm.tab_limit())),
        |control, l| {
            let (key, text) = tab_limit_tip(l);
            control.segment(
                Segment::new(tab_limit.choice(tab_limit_label(l)))
                    .rich_tooltip_content(tab_limit.tip(key, text)),
            )
        },
    );

    let form = FormLayout::new()
        .label(tr!(settings_page_tabs_views()))
        .label_gap(16.0)
        .row_spacing(14.0)
        // How many tabs a pane keeps. Applied when a tab opens, never on the change
        // itself, which the hint says, since nothing visible happens on the click.
        .full_width(tabs.header())
        .line(tab_limit.label(), tab_limit.control(tab_limit_control))
        .full_width(tab_limit.hint(tr!(settings_hint_tab_limit())))
        .full_width(container_views.header())
        .full_width(container_views.hint(tr!(settings_default_view_hint())));
    // One choice per type of container, each offering "Last view used" and then the
    // views that type's bar can show, taken from the list the bars are built from.
    let form = ViewSlot::ALL.into_iter().fold(form, |form, slot| {
        let setting = container_views.setting(view_slot_label(slot));
        // A combo box keeps its items to itself until it is opened, so they are
        // recorded here, off the same list and label function it is given. A view
        // kept only from a removed extension is not a fixed text and is left out.
        setting.choices(
            default_view_choices(slot)
                .iter()
                .map(|id| default_view_label(slot, id)),
        );
        form.line(
            setting.label(),
            setting.control(default_view_combo(slot, vm.default_view(slot))),
        )
    });

    pane_frame(crumbs.of(Pane::TabsViews), form)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;
    use teksilo::core::widget_tree::WidgetTree;
    use teksilo::core::{LayoutContext, LayoutResponse, Widget, WidgetId};

    /// Hosts [`bridge_tab_limit`] in a real `BuildContext` and hands the index signal
    /// back, so a test can act as the `SegmentedControl` does.
    struct TabLimitHost {
        limit: Signal<TabLimit>,
        out: Rc<std::cell::RefCell<Option<Signal<usize>>>>,
    }
    impl std::fmt::Debug for TabLimitHost {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("TabLimitHost").finish()
        }
    }
    impl Widget for TabLimitHost {
        fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
            *self.out.borrow_mut() = Some(bridge_tab_limit(ctx, self.limit.clone()));
            Vec::new()
        }
        fn layout_response(&self, proposal: SizeProposal, _ctx: &LayoutContext) -> LayoutResponse {
            proposal.resolve(0.0, 0.0).into()
        }
    }

    /// Picking a segment writes the stored limit, and a limit written elsewhere (Reset)
    /// moves the control.
    #[test]
    fn the_tab_limit_round_trips_through_the_control() {
        let limit = Signal::new(TabLimit::All);
        let out = Rc::new(std::cell::RefCell::new(None));
        let mut tree = WidgetTree::new();
        tree.add(TabLimitHost {
            limit: limit.clone(),
            out: out.clone(),
        });
        tree.layout(SizeProposal::exact(100.0, 100.0));
        let index: Signal<usize> = out.borrow().clone().expect("the bridge was built");
        assert_eq!(index.get(), 2, "All is the third segment");

        index.set(0);
        assert_eq!(limit.get(), TabLimit::One);
        index.set(1);
        assert_eq!(limit.get(), TabLimit::Five);

        limit.set(TabLimit::All); // written from outside the control, as Reset does
        assert_eq!(index.get(), 2, "the control must follow the setting");
        drop(tree);
    }

    /// Each type's choice starts with "Last view used" as a real item, then lists the
    /// views of its bar, from the one list the bars are built from.
    #[test]
    fn each_choice_offers_last_view_used_then_the_bar_views_in_order() {
        for slot in ViewSlot::ALL {
            let choices = default_view_choices(slot);
            assert_eq!(choices[0], DEFAULT_VIEW_LAST, "{slot:?}");
            let bar: Vec<String> = slot.views().into_iter().map(|v| v.id).collect();
            assert_eq!(&choices[1..], bar.as_slice(), "{slot:?}");
            assert!(
                default_view_label(slot, DEFAULT_VIEW_LAST).resolve_now() != DEFAULT_VIEW_LAST,
                "the sentinel is shown by its label, never as the raw word"
            );
        }
    }

    /// The text a mounted combo shows, read off its accessibility tree.
    fn shown_by(combo: ComboBox<String>) -> Vec<String> {
        let mut tree = WidgetTree::new();
        tree.add(combo);
        tree.layout(SizeProposal::exact(300.0, 40.0));
        tree.sync_accessibility()
            .nodes
            .iter()
            .flat_map(|(_, n)| [n.label(), n.value()])
            .flatten()
            .map(str::to_string)
            .collect()
    }

    /// A choice made for an extension's view the app no longer offers is shown by its id
    /// rather than as a blank: a combo shows its placeholder for a value that is not one
    /// of its items, so the stored id is one.
    #[test]
    fn a_choice_no_longer_offered_is_shown_by_its_id() {
        let stored = Signal::new(Some("ext.gone".to_string()));
        let shown = shown_by(default_view_combo(ViewSlot::Book, stored.clone()));
        assert!(
            shown.iter().any(|text| text == "ext.gone"),
            "the combo must show the stored id: {shown:?}"
        );
        assert_eq!(stored.get().as_deref(), Some("ext.gone"), "and keep it");

        // An id the bar offers is not listed twice, and an empty value adds nothing.
        let offered = default_view_choices(ViewSlot::Book);
        assert_eq!(
            default_view_items(ViewSlot::Book, Some(&offered[1])),
            offered
        );
        assert_eq!(default_view_items(ViewSlot::Book, Some("")), offered);
        assert_eq!(
            default_view_items(ViewSlot::Book, Some("ext.gone"))
                .last()
                .map(String::as_str),
            Some("ext.gone")
        );
    }

    /// The hint above the choices names every type that has one, the note folder
    /// included, in every shipped language, in the words that language's binder uses
    /// for it.
    #[test]
    fn the_hint_names_the_note_folder_in_every_language() {
        fn value(file: &str, key: &str) -> Option<String> {
            let prefix = format!("{key} =");
            file.lines()
                .find_map(|line| line.strip_prefix(&prefix))
                .map(|v| v.trim().to_lowercase())
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
        let mut seen = 0;
        for entry in std::fs::read_dir(&root).expect("the locales folder") {
            let dir = entry.expect("a locale").path();
            let Ok(file) = std::fs::read_to_string(dir.join("main.ftl")) else {
                continue;
            };
            let hint = value(&file, "settings-default-view-hint").expect("the hint");
            let name = value(&file, "create-note-folder").expect("the type's name");
            for word in name.split_whitespace() {
                assert!(
                    hint.contains(word),
                    "{}: the hint does not name the note folder ({name}): {hint}",
                    dir.display()
                );
            }
            seen += 1;
        }
        assert_eq!(seen, 24, "every shipped language was read");
    }
}
