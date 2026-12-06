// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Where a searchable text is on its page, and how the reader is taken there.
//!
//! An [`Anchor`] is made when a page records a setting or a heading
//! ([`super::search`]), long before anything is mounted. The widgets that show
//! that setting are wrapped here ([`Marked`] around the label, [`Control`]
//! around the field) and say where they are as they are built. A search hit
//! then *arrives*: the keyboard goes into the field, the page scrolls to the
//! label, and the label is tinted for a moment so the eye finds it.
//!
//! **Both wrappers are invisible to everything but this.** They add no inset,
//! pass the measure of their one child through untouched, and say nothing to
//! accessibility: `FormLayout` sizes its label column from each label's natural
//! width and names each field after its label by looking through a nameless
//! wrapper, and both would break on a wrapper that had a size or a name.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use teksilo::canvas::{Canvas, Rect};
use teksilo::core::accessibility::AccessNodeBuilder;
use teksilo::core::binding::BindingLevel;
use teksilo::core::widget::PaintContext;
use teksilo::i18n::LocalizedString;
use teksilo::prelude::*;
use teksilo::tokens::{CornerRadius, Easing};
use teksilo::widgets::{GroupHeader, TextWidget};

use super::search::{Fallback, Group, PageIndex, Setting};

/// Room kept around a setting scrolled into view, so it does not sit against
/// the edge of the pane.
const REVEAL_MARGIN: f32 = 24.0;

/// How long the tint takes to fade once a hit has arrived.
const TINT_FADE: Duration = Duration::from_millis(1600);

/// The tint at its strongest, as a share of the accent colour.
const TINT_ALPHA: f32 = 0.28;

/// How long an arrival waits for its setting to be built. Long enough for the
/// part of the page that holds it to be switched to and laid out; short enough
/// that a part the reader opens by hand a moment later does not take the
/// keyboard from them.
const ARRIVAL_WAIT: Duration = Duration::from_secs(2);

/// How far the tint reaches past the text it is behind, per side.
const TINT_BLEED: f32 = 4.0;

struct State {
    /// The field: where the keyboard goes.
    control: Cell<Option<WidgetId>>,
    /// The label or the heading: what is scrolled to and tinted.
    mark: Cell<Option<WidgetId>>,
    /// Bumped on arrival; the mark tints itself when it changes.
    flash: Signal<u32>,
    /// For a heading, which has no field of its own: the first setting under
    /// it, whose field takes the keyboard.
    lead: RefCell<Option<Anchor>>,
    /// What shows the part of the page this is in, for a setting that is not
    /// simply there: the second tab of an editor, say.
    shown_by: RefCell<Option<Rc<dyn Fn()>>>,
    /// Since when a reader is waiting to be taken here, for an arrival that
    /// came before anything of this was built.
    awaited: Cell<Option<Instant>>,
    /// Where to arrive while this is not on the page and nothing can show it:
    /// the sentence the page shows in its stead ("Select a style to edit it").
    instead: RefCell<Option<Anchor>>,
}

/// Where one setting, or one heading, is on its page. A cheap handle.
#[derive(Clone)]
pub(crate) struct Anchor(Rc<State>);

impl std::fmt::Debug for Anchor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Anchor")
            .field("control", &self.0.control.get())
            .field("mark", &self.0.mark.get())
            .finish()
    }
}

impl Anchor {
    pub(crate) fn new() -> Self {
        Self(Rc::new(State {
            control: Cell::new(None),
            mark: Cell::new(None),
            flash: Signal::new(0),
            lead: RefCell::new(None),
            shown_by: RefCell::new(None),
            awaited: Cell::new(None),
            instead: RefCell::new(None),
        }))
    }

    /// Say what shows the part of the page this is in. Run on every arrival,
    /// before anything else.
    pub(crate) fn shown_by(&self, show: Rc<dyn Fn()>) {
        *self.0.shown_by.borrow_mut() = Some(show);
    }

    /// What shows the part of the page this is in, if it said.
    pub(crate) fn shower(&self) -> Option<Rc<dyn Fn()>> {
        self.0.shown_by.borrow().clone()
    }

    /// Say where to arrive while this is not on the page: see
    /// [`Fallback`].
    pub(crate) fn or_at(&self, instead: &Anchor) {
        *self.0.instead.borrow_mut() = Some(instead.clone());
    }

    /// Where to arrive while this is not on the page, if it said.
    pub(crate) fn instead(&self) -> Option<Anchor> {
        self.0.instead.borrow().clone()
    }

    /// Make this setting the one a heading sends the keyboard to, if the
    /// heading has none yet: the first setting recorded under it.
    pub(crate) fn leads(&self, heading: &Anchor) {
        let mut lead = heading.0.lead.borrow_mut();
        if lead.is_none() {
            *lead = Some(self.clone());
        }
    }

    /// The field the keyboard goes into: this anchor's own, or its lead's.
    fn control(&self) -> Option<WidgetId> {
        self.0.control.get().or_else(|| {
            self.0
                .lead
                .borrow()
                .as_ref()
                .and_then(|lead| lead.0.control.get())
        })
    }

    /// Whether any widget of this anchor has been built: before that there is
    /// nowhere to arrive, and the page is entered at its top.
    pub(crate) fn is_mounted(&self) -> bool {
        self.0.mark.get().is_some() || self.control().is_some()
    }

    /// Take the reader here: keyboard into the field, the label in view and
    /// tinted.
    ///
    /// The page may be parked, or being switched to by the very handler that
    /// calls this. Both requests wait for the layout that wakes it. A field
    /// that is disabled takes no focus, which is why the scroll is asked for on
    /// its own and not left to the focus.
    ///
    /// The setting may also not be built at all yet: it is in a part of the
    /// page that [`shown_by`](Self::shown_by) has just switched to. Then the
    /// arrival is kept, and made by the first of its widgets to be built.
    ///
    /// And it may not be there to be shown at all: the field of an editor
    /// that edits nothing yet. Then the reader is shown the sentence the page
    /// has in its stead, if the setting named one. Nothing is awaited that
    /// nothing was asked to show: a part the reader opens by hand a moment
    /// later must not take the keyboard from them.
    pub(crate) fn arrive(&self, ctx: &mut EventContext) {
        let show = self.shower();
        let asked = show.is_some();
        if let Some(show) = show {
            show();
        }
        if self.is_mounted() {
            self.land(ctx);
            return;
        }
        if asked {
            self.0.awaited.set(Some(Instant::now()));
        }
        if let Some(instead) = self.instead()
            && instead.is_mounted()
        {
            instead.land(ctx);
        }
    }

    fn land(&self, ctx: &mut EventContext) {
        self.0.awaited.set(None);
        let control = self.control();
        if let Some(control) = control {
            ctx.request_focus_into(control);
        }
        if let Some(mark) = self.0.mark.get().or(control) {
            ctx.ensure_widget_visible_with_margin(mark, REVEAL_MARGIN);
        }
        self.0.flash.set(self.0.flash.get().wrapping_add(1));
    }

    /// Called by this anchor's widgets as they are built: make the arrival that
    /// was waiting for them, once they are mounted.
    fn built(&self, ctx: &mut BuildContext) {
        let waiting = |anchor: &Anchor| {
            anchor
                .0
                .awaited
                .get()
                .is_some_and(|since| since.elapsed() <= ARRIVAL_WAIT)
        };
        if !waiting(self) {
            // Too late, or nobody asked: either way nothing is owed.
            self.0.awaited.set(None);
            return;
        }
        let anchor = self.clone();
        ctx.run_after_mount(move |ctx| {
            // The label and the field both come through here; the first one
            // makes the arrival for both.
            if waiting(&anchor) {
                anchor.land(ctx);
            }
        });
    }

    #[cfg(test)]
    pub(crate) fn control_id(&self) -> Option<WidgetId> {
        self.control()
    }

    #[cfg(test)]
    pub(crate) fn mark_id(&self) -> Option<WidgetId> {
        self.0.mark.get()
    }
}

// ── The label, or the heading ────────────────────────────────────────────────

/// Wraps a label or a heading: says where it is, and tints it when a search hit
/// arrives.
pub struct Marked {
    pending: Option<Box<dyn Widget>>,
    child: Option<WidgetId>,
    anchor: Anchor,
    /// This widget's own id, which is what the anchor holds as its mark.
    id: Option<WidgetId>,
    /// 1 on arrival, fading to 0.
    tint: Option<Signal<f32>>,
}

/// A label that is taken down takes its place with it: an anchor that kept the
/// id of a widget that is gone would send an arrival nowhere, and would not
/// wait for the label built in its stead. The id is compared first, because
/// the label that replaces this one may be built before this one goes.
impl Drop for Marked {
    fn drop(&mut self) {
        if self.id.is_some() && self.anchor.0.mark.get() == self.id {
            self.anchor.0.mark.set(None);
        }
    }
}

impl Marked {
    pub(crate) fn new(child: impl Widget + 'static, anchor: &Anchor) -> Self {
        Self {
            pending: Some(Box::new(child)),
            child: None,
            anchor: anchor.clone(),
            id: None,
            tint: None,
        }
    }
}

impl std::fmt::Debug for Marked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Marked").finish()
    }
}

impl Widget for Marked {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        if let Some(child) = self.pending.take() {
            self.child = Some(ctx.add_boxed(child));
        }
        let id = ctx.self_id();
        self.id = Some(id);
        self.anchor.0.mark.set(Some(id));
        self.anchor.built(ctx);

        let tint = ctx.animated_signal(0.0);
        tint.bind_to(id, ctx.binding_registry(), BindingLevel::RepaintOnly);
        self.tint = Some(tint.clone());
        // A fade of colour, not a movement, and one that ends: it plays under
        // reduced motion too, where it is the only thing that says which of a
        // page's twenty labels was found.
        ctx.effect(&self.anchor.0.flash, move |_| {
            tint.set(1.0);
            tint.animate_to(0.0, TINT_FADE, Easing::EaseIn);
        });

        self.child.into_iter().collect()
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }

    fn paint(&self, bounds: Rect, canvas: &mut Canvas, ctx: &PaintContext) {
        let strength = self.tint.as_ref().map_or(0.0, Signal::get);
        if strength <= 0.0 {
            return;
        }
        canvas.fill_rounded_rect(
            Rect::new(
                bounds.x - TINT_BLEED,
                bounds.y - TINT_BLEED / 2.0,
                bounds.width + 2.0 * TINT_BLEED,
                bounds.height + TINT_BLEED,
            ),
            CornerRadius::uniform(4.0),
            ctx.theme
                .colors
                .accent
                .with_alpha(TINT_ALPHA * strength.clamp(0.0, 1.0)),
        );
    }

    fn accessibility(&self, _builder: &mut AccessNodeBuilder) {
        // Paint and a position, nothing to say: the child names itself.
    }

    fn children(&self) -> Vec<WidgetId> {
        self.child.into_iter().collect()
    }
}

// ── The field ────────────────────────────────────────────────────────────────

/// Wraps a setting's field and says where it is, so a search hit can put the
/// keyboard in it.
pub struct Control {
    pending: Option<Box<dyn Widget>>,
    child: Option<WidgetId>,
    anchor: Anchor,
}

/// Like [`Marked`]: a field that is taken down is no longer where the keyboard
/// goes.
impl Drop for Control {
    fn drop(&mut self) {
        if self.child.is_some() && self.anchor.0.control.get() == self.child {
            self.anchor.0.control.set(None);
        }
    }
}

impl Control {
    pub(crate) fn new(field: impl Widget + 'static, anchor: &Anchor) -> Self {
        Self {
            pending: Some(Box::new(field)),
            child: None,
            anchor: anchor.clone(),
        }
    }
}

impl std::fmt::Debug for Control {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Control").finish()
    }
}

impl Widget for Control {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        if let Some(field) = self.pending.take() {
            self.child = Some(ctx.add_boxed(field));
        }
        self.anchor.0.control.set(self.child);
        self.anchor.built(ctx);
        self.child.into_iter().collect()
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }

    fn accessibility(&self, _builder: &mut AccessNodeBuilder) {
        // A position, nothing to say: the field names itself.
    }

    fn children(&self) -> Vec<WidgetId> {
        self.child.into_iter().collect()
    }
}

// ── The settings window's vocabulary, recorded ───────────────────────────────
//
// The widget half of `search::{PageIndex, Group, Setting}`: each call here shows
// a text and, through the handle it is called on, has already recorded it.

impl Fallback {
    /// Wrap the sentence the page shows in the part's stead, so an arrival can
    /// bring it into view and tint it.
    pub fn mark(&self, sentence: impl Widget + 'static) -> Marked {
        Marked::new(sentence, self.anchor())
    }
}

impl PageIndex {
    /// A dimmed line about the page as a whole, recorded.
    pub fn hint(&self, text: LocalizedString) -> TextWidget {
        super::hint(self.note(text))
    }
}

impl Group {
    /// The heading itself.
    pub fn header(&self) -> Marked {
        Marked::new(super::group(self.text()), self.anchor())
    }

    /// The heading itself, for a page that dresses its own (`RichTip` around
    /// it, say): `dress` is handed the plain header.
    pub fn header_with<W: Widget + 'static>(&self, dress: impl FnOnce(GroupHeader) -> W) -> Marked {
        Marked::new(dress(super::group(self.text())), self.anchor())
    }

    /// The control that sits straight under the heading, with no label of its
    /// own: where the keyboard lands when a hit on the heading, or on one of its
    /// [`choice`](Group::choice)s, arrives. Without one, the keyboard goes to
    /// the first setting under the heading.
    pub fn control(&self, field: impl Widget + 'static) -> Control {
        Control::new(field, self.anchor())
    }

    /// A dimmed line about the group as a whole, recorded.
    pub fn hint(&self, text: LocalizedString) -> TextWidget {
        super::hint(self.note(text))
    }
}

impl Setting {
    /// The setting's label, for the label column of a form.
    pub fn label(&self) -> Marked {
        Marked::new(super::field_label(self.text()), self.anchor())
    }

    /// The setting's field. Wrap the whole field, once: it is where the
    /// keyboard lands when a search hit arrives.
    pub fn control(&self, field: impl Widget + 'static) -> Control {
        Control::new(field, self.anchor())
    }

    /// A dimmed line explaining the setting, recorded.
    pub fn hint(&self, text: LocalizedString) -> TextWidget {
        super::hint(self.note(text))
    }
}
