// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The name picker's popup: a search field over the story bible's names, under the caret.
//!
//! [`NamePickerHost`] has no size and draws nothing. It holds the popup's content parked
//! until the first open (`add_deferred`, set dormant, gated on the view-model's `open`),
//! and hands the view-model the function that shows it as an overlay at a point: the
//! shape the drop menu of `resources::text_drop` takes, the one an overlay menu in this
//! app has to take for its content to be there when it opens.
//!
//! ## Keys
//!
//! Focus goes into the search field and stays there. Down and Up move the highlight
//! through the list without leaving the field (handled on the panel, which the field's
//! keys bubble to, as in the Go to popup); Enter inserts the highlighted name; Escape
//! closes through the overlay's own dismissal, which puts the text's selection back and
//! gives it the keyboard. A click on a row inserts that row. A click anywhere else closes
//! the popup and leaves the focus where the click put it.
//!
//! ## What a screen reader hears
//!
//! The field is named. The panel is a dialog named after the command. Each row's name is
//! its name and its description says whose alias it is and that it is written in
//! italics. Because the keyboard never leaves the field, the line under the list is a live
//! region (how many names match and the first, or why there are none) and each arrow
//! announces the row it reached, as in the Go to popup.

use std::cell::Cell;
use std::rc::Rc;

use teksilo::core::accesskit::{Live, Role};
use teksilo::core::overlay::{DismissBehavior, DismissReason, OverlayPlacement, OverlayRequest};
use teksilo::core::widget::WidgetPlacement;
use teksilo::prelude::*;
use teksilo::widgets::rich_text::EditorHandle;
use teksilo::widgets::{
    ActivateOn, Expand, FixedSize, ListView, MinSize, Padding, Panel, ScrollBarMode, SearchField,
    StandardListItem, TextWidget, VStack,
};

use skribisto_model::name_choices::NameChoice;

use super::NamePickerViewModel;

/// Wide enough for a ship's full name and the entry an alias belongs to.
const POPUP_WIDTH: f32 = 320.0;
/// A dozen rows; a longer story bible scrolls rather than covering the page.
const LIST_HEIGHT: f32 = 240.0;

/// Holds the popup and shows it when the view-model asks. Mounted once per window.
pub struct NamePickerHost {
    vm: NamePickerViewModel,
    panel: Option<WidgetId>,
}

impl NamePickerHost {
    pub fn new(vm: NamePickerViewModel) -> Self {
        Self { vm, panel: None }
    }
}

impl std::fmt::Debug for NamePickerHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NamePickerHost").finish_non_exhaustive()
    }
}

impl Widget for NamePickerHost {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let open = self.vm.open_signal();
        let panel_id = Rc::new(Cell::new(None));
        let panel = ctx.add_deferred(
            open.clone(),
            NamePickerPanel {
                vm: self.vm.clone(),
                panel_id: panel_id.clone(),
                root: None,
            },
        );
        ctx.set_dormant(panel);
        ctx.visible_when(panel, open);
        panel_id.set(Some(panel));
        self.panel = Some(panel);

        let anchor = ctx.self_id();
        let vm = self.vm.clone();
        self.vm
            .set_presenter(Rc::new(move |c: &mut EventContext, at: Point| {
                c.materialize_now(panel);
                c.activate(panel);
                let vm = vm.clone();
                c.show_overlay(
                    OverlayRequest::new(
                        panel,
                        anchor,
                        OverlayPlacement::AtPointer(at),
                        DismissBehavior::EscapeOrClickOutside,
                    )
                    .on_dismiss(Rc::new(move |reason, c| match reason {
                        // Back to the text as it was, with the keyboard.
                        DismissReason::Escape => {
                            if let Some(handle) = vm.cancel() {
                                handle.focus(c);
                            }
                        }
                        // The click put the focus and the caret where it landed.
                        DismissReason::OutsidePress => vm.abandon(),
                        // Closed by the app (a name inserted already took the text, and
                        // this finds nothing), or with another overlay: the selection
                        // goes back, the focus is left to whoever closed it.
                        _ => {
                            vm.cancel();
                        }
                    })),
                );
                c.request_focus_into(panel);
            }));
        vec![panel]
    }

    fn layout_response(&self, proposal: SizeProposal, _ctx: &LayoutContext) -> LayoutResponse {
        proposal.resolve(0.0, 0.0).into()
    }

    fn place_children(
        &self,
        _bounds: Rect,
        _proposal: SizeProposal,
        children: &mut [WidgetPlacement],
        _ctx: &LayoutContext,
    ) {
        // The popup's bounds are the overlay manager's.
        for child in children.iter_mut() {
            child.size = Size::ZERO;
        }
    }

    fn children(&self) -> Vec<WidgetId> {
        self.panel.into_iter().collect()
    }
}

/// The popup's content: field, list, and the line that says what the list holds.
struct NamePickerPanel {
    vm: NamePickerViewModel,
    /// The content's own id in the host, to close it by identity.
    panel_id: Rc<Cell<Option<WidgetId>>>,
    root: Option<WidgetId>,
}

impl std::fmt::Debug for NamePickerPanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NamePickerPanel").finish_non_exhaustive()
    }
}

/// A row of the list: the name, and under it whose alias it is or that it is written in
/// italics.
fn row_item(row: &NameChoice, selected: bool) -> Box<dyn Widget> {
    let mut item = StandardListItem::new(lit!(row.name.clone()))
        .label_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
        .selected(selected);
    let Some(detail) = NamePickerViewModel::detail(row) else {
        return Box::new(item);
    };
    // The option a screen reader lands on takes its name from the row and nothing of
    // its subtitle, so the name it reads carries the detail too.
    let spoken = tr!(name_picker_row_label(
        name = row.name.clone(),
        detail = detail.resolve_now()
    ));
    item = item
        .subtitle(detail)
        .subtitle_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing));
    Box::new(item.access_label(spoken))
}

impl Widget for NamePickerPanel {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let vm = self.vm.clone();
        // A name went in: close the popup and give the text the keyboard back. The
        // explicit focus is what stands, whichever control had it when the popup opened.
        let finish = {
            let panel_id = self.panel_id.clone();
            Rc::new(
                move |c: &mut EventContext, inserted: Option<EditorHandle>| {
                    let Some(handle) = inserted else {
                        return;
                    };
                    if let Some(id) = panel_id.get() {
                        c.dismiss_overlay_by_content(id);
                    }
                    handle.focus(c);
                },
            )
        };

        let field = {
            let (vm, finish) = (vm.clone(), finish.clone());
            SearchField::new(vm.query())
                .label(tr!(name_picker_field()))
                .placeholder(tr!(name_picker_placeholder()))
                .on_submit_fn(move |c| finish(c, vm.insert_current()))
        };

        let list = {
            let (vm_click, finish) = (vm.clone(), finish.clone());
            ListView::new(vm.rows(), |_i, row: &NameChoice, selected| {
                row_item(row, selected)
            })
            .selection(vm.selection())
            .auto_item_height(40.0)
            .scroll_bar_style(ScrollBarMode::Overlay)
            .activate_on(ActivateOn::SingleClick)
            .on_activate(move |index, c| finish(c, vm_click.insert_at(index)))
        };
        let list_handle = list.handle();

        let status = TextWidget::new(lit!(""))
            .text(vm.results())
            .style(TextStyleRole::Small)
            .color(TextRole::Secondary)
            .access_live(Live::Polite);

        // Down and Up move the highlight while the keyboard stays in the field.
        let step = {
            let vm = vm.clone();
            move |delta: isize, c: &mut EventContext| {
                c.announce(vm.step_and_describe(delta));
                if let Some(index) = vm.highlighted() {
                    list_handle.ensure_index_visible(index);
                }
            }
        };
        let has_names = vm.has_names();

        let root = teksu!(ctx => FixedSize {
            width: POPUP_WIDTH
            Panel {
                access_role: Role::Dialog
                access_label: tr!(name_picker_title())
                on_key: move |ev, c| match ev {
                    WidgetEvent::KeyDown { key: Key::ArrowDown, .. } => {
                        step(1, c);
                        EventResponse::Handled
                    }
                    WidgetEvent::KeyDown { key: Key::ArrowUp, .. } => {
                        step(-1, c);
                        EventResponse::Handled
                    }
                    _ => EventResponse::Ignored,
                }
                Padding::symmetric(8.0, 8.0) {
                    VStack {
                        spacing: 6.0
                        child: field
                        MinSize::new(POPUP_WIDTH - 16.0, LIST_HEIGHT) {
                            visible_when: has_names
                            Expand::new() {
                                child: list
                            }
                        }
                        child: status
                    }
                }
            }
        });
        self.root = Some(root);
        vec![root]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }
}
