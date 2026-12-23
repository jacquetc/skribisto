// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `TipLine`: the tip, in the middle of the status bar.
//!
//! A thin view over [`crate::tips::TipsViewModel`]. Everything about *which*
//! tip, for how long and what it says is decided there; this file only draws
//! it, lends it what exists only in a window, and tells it when it is being
//! looked at.
//!
//! ## Where it sits
//!
//! In the bar's one flexible slot, the stretch between the word count and "Go
//! to…" that used to be a bare `Spacer`. `TipLine` always fills that slot,
//! tip or no tip, so the bar's two halves stand where they always stood and a
//! tip arriving moves nothing.
//!
//! ## What it shows
//!
//! A light bulb, the sentence, and up to three small buttons: **Show me**
//! (only for a tip that leads somewhere), **Next tip**, **Hide this tip**. The
//! sentence is one line and is cut with an ellipsis when the slot is short, so
//! the whole of it is also its own tooltip, and activating the light bulb
//! shows it in a message. The second door exists because a tooltip needs a
//! pointer: a writer at the keyboard could otherwise tab to the buttons of a
//! sentence they have no way to finish reading.
//!
//! ## When there is no room
//!
//! Below [`MIN_WIDTH`] the tip is not drawn at all. The controls in a status
//! bar are rigid, and a tip squeezed into less than its own buttons would paint
//! them over "Go to…" and the bell. A tip that waits for a wider window is a
//! smaller loss than a bar whose buttons overlap; Help ▸ Show a tip still
//! speaks it, and it appears as soon as there is room.
//!
//! ## What it does not do
//!
//! - It never takes the keyboard focus, and it does not move anything.
//! - It is not shown in a window on a backup file. That window is a read-only
//!   look at an old copy with a banner of its own, and half the tips would
//!   describe things it cannot do.
//! - It does not announce itself. The view-model does, once, when a tip
//!   appears; see `crate::tips::tips_vm`.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use teksilo::core::binding::BindingLevel;
use teksilo::core::shortcut::KeyStroke;
use teksilo::core::widget::WidgetPlacement;
use teksilo::core::widget_builder::HandlerSet;
use teksilo::i18n::localized;
use teksilo::prelude::*;
use teksilo::widgets::tooltip::attach_plain_tooltip;
use teksilo::widgets::{
    Expand, HStack, IconButton, IconButtonSize, Spacer, TextWidget, Toast, VStack,
};

use crate::intents::AppIntent;
use crate::tips::TipsViewModel;
use crate::tips::catalogue::{self, FollowUp, Keys};
use crate::tips::tips_vm::Hold;

/// The narrowest slot a tip is drawn in: its four controls, their gaps, and
/// enough of the sentence to be recognised as one.
pub(crate) const MIN_WIDTH: f32 = 280.0;

/// The id of the message the light bulb raises, so asking twice shows one.
const READ_TOAST_ID: &str = "tips.read";

/// The tip in the status bar, or empty space the same width.
pub struct TipLine {
    vm: TipsViewModel,
    /// Distraction-free mode is on in this window: the whole shell, this bar
    /// included, is put away, so the tip is not being shown.
    distraction_free: Signal<bool>,
    /// This window shows a backup file.
    backup_mode: Signal<bool>,
    /// This view's say in whether the tip is paused. Dropped with the view.
    hold: Hold,
    hovered: Signal<bool>,
    focused: Signal<bool>,
    /// Whether the slot is wide enough to draw a tip in. Written from layout,
    /// only when the answer changes.
    fits: Signal<bool>,
    row: Option<WidgetId>,
}

impl TipLine {
    pub fn new(
        vm: TipsViewModel,
        distraction_free: Signal<bool>,
        backup_mode: Signal<bool>,
    ) -> Self {
        let hold = vm.hold();
        Self {
            vm,
            distraction_free,
            backup_mode,
            hold,
            hovered: Signal::new(false),
            focused: Signal::new(false),
            fits: Signal::new(true),
            row: None,
        }
    }
}

impl std::fmt::Debug for TipLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TipLine").finish()
    }
}

/// Do what a tip's "Show me" promises.
fn follow(target: FollowUp, ctx: &mut EventContext) {
    match target {
        FollowUp::Help(topic) => crate::help::window::open_or_focus_help(ctx, Some(topic)),
        FollowUp::Settings(pane) => ctx.send_intent(AppIntent::OpenSettingsPage {
            page: pane.id().to_string(),
        }),
        FollowUp::Command(id) => ctx.send_intent(Intent::new(id)),
    }
}

impl TipLine {
    /// Hand the view-model this window's chords, now and whenever one of them
    /// is rebound, and its settings store.
    fn lend_window_facts(&self, ctx: &mut BuildContext) {
        let settings = ctx.settings().clone();
        let bindings: Rc<std::cell::RefCell<HashMap<&'static str, Option<KeyStroke>>>> =
            Rc::new(std::cell::RefCell::new(HashMap::new()));
        let publish = {
            let vm = self.vm.clone();
            let bindings = bindings.clone();
            Rc::new(move || {
                let keys = Keys::from_bindings(
                    bindings
                        .borrow()
                        .iter()
                        .filter_map(|(id, chord)| chord.map(|c| (*id, c))),
                );
                vm.attach(keys, settings.clone());
            })
        };
        for id in catalogue::shortcut_commands() {
            // Per command, not the registry's one version signal: that one
            // moves on every registration in the window, and this only cares
            // about the handful of commands a tip names.
            let chord = ctx.effective_shortcut_signal(id);
            bindings.borrow_mut().insert(id, chord.get());
            let (bindings, publish, source) = (bindings.clone(), publish.clone(), chord.clone());
            ctx.effect(&chord, move |_| {
                bindings.borrow_mut().insert(id, source.get());
                publish();
            });
        }
        publish();
    }

    /// Drive the tip's clock from this window, and keep the view-model told
    /// whether the tip is being looked at here.
    fn drive_clock(&self, ctx: &mut BuildContext) {
        let wake = ctx.wake_at_handle();
        let announcer = ctx.announcer_handle();
        // One look at the clock: show or remove what is due, and ask for the
        // window to wake when the next thing is.
        let look = {
            let vm = self.vm.clone();
            Rc::new(move || {
                let speak = |text: String| announcer.announce(text);
                if let Some(at) = vm.poll(Instant::now(), speak) {
                    crate::shared::wake::request(&wake, at);
                }
            })
        };
        {
            let look = look.clone();
            let tick = ctx.frame_tick();
            ctx.effect(&tick, move |_| look());
        }

        // Held while the pointer is on the tip, while the keyboard focus is on
        // one of its buttons, and while distraction-free mode has the bar put
        // away. Keyboard focus only: a button that keeps the focus after a
        // click would otherwise hold the tip for as long as nobody clicks
        // elsewhere.
        let focus_visible = ctx.focus_visible();
        let update_hold = {
            let hold = self.hold.clone();
            let (hovered, focused, away) = (
                self.hovered.clone(),
                self.focused.clone(),
                self.distraction_free.clone(),
            );
            let focus_visible = focus_visible.clone();
            let look = look.clone();
            Rc::new(move || {
                // Settle the time that has passed under the old answer before
                // the new one takes effect, then let the clock re-arm.
                look();
                hold.set(hovered.get() || (focused.get() && focus_visible.get()) || away.get());
                look();
            })
        };
        for signal in [
            &self.hovered,
            &self.focused,
            &self.distraction_free,
            &focus_visible,
        ] {
            let update_hold = update_hold.clone();
            ctx.effect(signal, move |_| update_hold());
        }
        update_hold();

        // The startup tip is governed by its setting while it is on screen
        // too: turning tips off is a request to stop being shown them, now.
        // Only on the change, so a tip the writer asked for with the setting
        // already off is left alone.
        let enabled = ctx
            .settings()
            .signal(crate::SHOW_TIPS_KEY, crate::SHOW_TIPS_DEFAULT);
        let was_enabled = Rc::new(Cell::new(enabled.get()));
        {
            let vm = self.vm.clone();
            let source = enabled.clone();
            ctx.effect(&enabled, move |_| {
                let now_enabled = source.get();
                if was_enabled.replace(now_enabled) && !now_enabled {
                    vm.hide();
                }
            });
        }
    }

    fn build_row(&self, ctx: &mut BuildContext) -> WidgetId {
        let text = self.vm.text();
        let sentence = ctx.add(
            TextWidget::new(lit!(""))
                .text(text.clone())
                .single_line()
                .style(TextStyleRole::Small)
                .color(TextRole::Secondary),
        );
        // The whole sentence, for when the bar has cut it. Always attached:
        // nothing tells a widget its own text was cut, and a tooltip that
        // repeats a sentence already readable costs nothing.
        let whole = {
            let source = text.clone();
            localized(move || source.get()).also_observing(&text)
        };
        let delay = ctx.theme().motion.tooltip_delay;
        attach_plain_tooltip(ctx, sentence, whole, delay);

        // The line of text at its own height, in the middle of the row's. A
        // text given the whole height draws at the top of it, a few pixels
        // above the icons on either side.
        let centred = ctx.add(teksu!(
            VStack {
                Spacer::new()
                #{ sentence }
                Spacer::new()
            }
        ));

        let read_text = text.clone();
        let show_vm = self.vm.clone();
        let next_vm = self.vm.clone();
        let hide_vm = self.vm.clone();
        let leads = self.vm.has_follow_up();

        let row = ctx.add(teksu!(
            HStack {
                spacing: 4.0
                IconButton::new(crate::icons::tips::bulb()) {
                    size: IconButtonSize::Compact
                    tooltip: tr!(tips_read())
                    on_activate_fn: move |c| {
                        let sentence = read_text.get();
                        if !sentence.is_empty() {
                            c.show_toast(Toast::info(lit!(sentence)).id(READ_TOAST_ID));
                        }
                    }
                }
                Expand {
                    child: centred
                }
                IconButton::new(crate::icons::tips::show()) {
                    size: IconButtonSize::Compact
                    tooltip: tr!(tips_show_me())
                    on_activate_fn: move |c| {
                        if let Some(target) = show_vm.follow_up() {
                            follow(target, c);
                        }
                    }
                    visible_when: leads
                }
                IconButton::new(crate::icons::tips::another()) {
                    size: IconButtonSize::Compact
                    tooltip: tr!(tips_next())
                    on_activate_fn: move |c| {
                        let mut spoken = None;
                        next_vm.show_another(Instant::now(), |text| spoken = Some(text));
                        if let Some(text) = spoken {
                            c.announce(text);
                        }
                    }
                }
                IconButton::new(crate::icons::tips::hide()) {
                    size: IconButtonSize::Compact
                    tooltip: tr!(tips_hide())
                    on_activate_fn: move |_| hide_vm.hide()
                }
            }
        ));
        // On the row itself. Both signals are true for a *descendant* of the
        // node they are bound to, which is every part of the tip a pointer or
        // the focus can be on.
        ctx.apply_handlers(
            row,
            HandlerSet::new()
                .hover_within(self.hovered.clone())
                .focus_within(self.focused.clone()),
        );
        ctx.visible_when(row, self.fits.clone());
        row
    }
}

impl Widget for TipLine {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let sid = ctx.self_id();
        let reg = ctx.binding_registry();
        // Structural: the row exists only while a tip does. "Next tip" changes
        // the sentence through its own signal and does not come through here,
        // so the button that was pressed keeps the focus.
        self.vm.visible().bind_to(sid, reg, BindingLevel::Rebuild);
        self.backup_mode.bind_to(sid, reg, BindingLevel::Rebuild);

        self.lend_window_facts(ctx);
        self.drive_clock(ctx);

        self.row = if self.vm.visible().get() && !self.backup_mode.get() {
            Some(self.build_row(ctx))
        } else {
            // Nothing is under the pointer or the focus any more. A flag left
            // up from the row that has just gone would hold the next tip.
            self.hovered.set(false);
            self.focused.set(false);
            None
        };
        self.row.into_iter().collect()
    }

    /// The whole slot, whatever is in it: the bar's flexible middle is this
    /// widget's to fill, and reporting the row's own width would let a tip
    /// move the items on either side of it.
    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        let height = self
            .row
            .and_then(|id| ctx.child_size(id, proposal))
            .map_or(0.0, |size| size.height);
        let width = proposal.width.unwrap_or(0.0);
        Size::new(width, height).into()
    }

    fn place_children(
        &self,
        bounds: Rect,
        _proposal: SizeProposal,
        children: &mut [WidgetPlacement],
        _ctx: &LayoutContext,
    ) {
        // Decided here because only layout knows how wide the slot came out:
        // it is what is left after every other item in the bar. The answer
        // depends on the slot alone, never on the row, so writing it cannot
        // feed back into itself.
        let fits = bounds.width >= MIN_WIDTH;
        if self.fits.get() != fits {
            self.fits.set(fits);
        }
        for child in children.iter_mut() {
            child.origin = Point::new(bounds.x, bounds.y);
            child.size = bounds.size();
        }
    }

    fn children(&self) -> Vec<WidgetId> {
        self.row.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::any::{Any, TypeId};
    use std::time::Duration;

    use frontend::AppContext;
    use teksilo::core::event::{Key, Modifiers};
    use teksilo::core::widget_tree::WidgetTree;
    use teksilo::settings::SettingsStore;
    use teksilo::widgets::{FixedSize, ToastInstallOptions, ToastRegistry};

    use crate::models::tips_file::TipsService;
    use crate::test_support::{
        click, first_of_type, temp_settings_store, tree_with_events_and_state, with_real_messages,
    };

    const SIDE: f32 = 150.0;
    const BAR_HEIGHT: f32 = 28.0;

    /// A status bar in miniature: something rigid on the left, the tip's slot,
    /// something rigid on the right. What matters about the real bar is all
    /// here: the tip gets what the rigid items leave.
    struct Bar {
        tree: WidgetTree,
        vm: TipsViewModel,
        settings: SettingsStore,
        toasts: ToastRegistry,
        line: WidgetId,
        left: WidgetId,
        right: WidgetId,
        width: f32,
        distraction_free: Signal<bool>,
        backup_mode: Signal<bool>,
    }

    impl Bar {
        fn new(width: f32, dwell: Duration) -> Self {
            Self::with(width, dwell, |_| {})
        }

        /// `before` runs on the tree before the tip line is built, for a test
        /// that needs something registered in the window first.
        fn with(width: f32, dwell: Duration, before: impl FnOnce(&mut WidgetTree)) -> Self {
            let vm =
                TipsViewModel::with_timing(TipsService::in_memory_default(), dwell, Duration::ZERO);
            let settings = temp_settings_store();
            let toasts = ToastRegistry::new(ToastInstallOptions {
                archive: None,
                ..ToastInstallOptions::default()
            });
            let mut state: HashMap<TypeId, Box<dyn Any>> = HashMap::new();
            state.insert(TypeId::of::<SettingsStore>(), Box::new(settings.clone()));
            state.insert(TypeId::of::<ToastRegistry>(), Box::new(toasts.clone()));
            let mut tree = tree_with_events_and_state(&Rc::new(AppContext::new()), state);
            tree.set_theme(teksilo::presets::intui::light());
            before(&mut tree);

            let distraction_free = Signal::new(false);
            let backup_mode = Signal::new(false);
            let side = |tree: &mut WidgetTree| {
                tree.add(
                    FixedSize::new()
                        .width(SIDE)
                        .height(BAR_HEIGHT)
                        .child(Spacer::new()),
                )
            };
            let left = side(&mut tree);
            let right = side(&mut tree);
            let line = tree.add(TipLine::new(
                vm.clone(),
                distraction_free.clone(),
                backup_mode.clone(),
            ));
            let slot = tree.add(Expand::new().child(line));
            tree.add(HStack::new().child(left).child(slot).child(right));
            let mut bar = Self {
                tree,
                vm,
                settings,
                toasts,
                line,
                left,
                right,
                width,
                distraction_free,
                backup_mode,
            };
            bar.settle();
            bar
        }

        fn settle(&mut self) {
            let size = SizeProposal::exact(self.width, BAR_HEIGHT);
            for _ in 0..3 {
                self.tree.layout(size);
                self.tree.tick_animations(Duration::from_millis(400));
                self.tree.layout(size);
                let _ = self.tree.sync_accessibility();
            }
        }

        /// A frame, as the window's loop would draw one.
        fn frame(&mut self) {
            let tick = self.tree.frame_tick();
            tick.set(tick.get() + 0.016);
            self.settle();
        }

        fn show(&mut self) {
            self.vm.show_another(Instant::now(), |_| {});
            self.settle();
        }

        fn key(&self) -> Option<&'static str> {
            self.vm.current().get().map(|s| s.key)
        }

        /// A button of the tip, by the name a screen reader gives it: its
        /// tooltip, resolved the way the button resolved it.
        fn button(&self, which: Which) -> Option<WidgetId> {
            self.tree.find_by_label(&which.label())
        }

        fn press(&mut self, which: Which) {
            let id = self
                .button(which)
                .unwrap_or_else(|| panic!("no {which:?} button on screen"));
            click(&mut self.tree, id);
            self.settle();
        }

        fn sentence(&self) -> Option<WidgetId> {
            first_of_type(&self.tree, self.line, "TextWidget").filter(|id| self.tree.is_active(*id))
        }

        fn drawn(&self) -> bool {
            self.button(Which::Next).is_some()
        }

        fn heard_since(&self, mark: u64) -> Vec<String> {
            self.tree
                .announcements_since(mark)
                .into_iter()
                .map(|a| a.text)
                .collect()
        }

        fn mark(&self) -> u64 {
            self.tree.announcements_since(0).last().map_or(0, |a| a.seq)
        }
    }

    #[derive(Debug, Clone, Copy)]
    enum Which {
        Read,
        ShowMe,
        Next,
        Hide,
    }

    impl Which {
        fn label(self) -> String {
            match self {
                Which::Read => tr!(tips_read()),
                Which::ShowMe => tr!(tips_show_me()),
                Which::Next => tr!(tips_next()),
                Which::Hide => tr!(tips_hide()),
            }
            .resolve_now()
        }
    }

    const LONG: Duration = Duration::from_secs(60);
    /// A life long enough for a slow computer to draw the tip within it, and a
    /// wait that outlasts it.
    const SHORT: Duration = Duration::from_millis(800);
    const PAST_IT: Duration = Duration::from_millis(1000);
    const WIDE: f32 = 1200.0;

    #[test]
    fn with_no_tip_the_slot_is_empty_and_still_fills_the_bar() {
        let bar = Bar::new(WIDE, LONG);
        assert!(!bar.drawn());
        assert!(bar.tree.children(bar.line).is_empty());
        assert_eq!(bar.tree.bounds(bar.line).width, WIDE - 2.0 * SIDE);
    }

    #[test]
    fn a_tip_arriving_moves_nothing_else_in_the_bar() {
        let mut bar = Bar::new(WIDE, LONG);
        let before = (bar.tree.bounds(bar.left), bar.tree.bounds(bar.right));
        bar.show();
        assert!(bar.drawn());
        assert!(bar.sentence().is_some());
        assert_eq!(
            (bar.tree.bounds(bar.left), bar.tree.bounds(bar.right)),
            before
        );
        assert_eq!(bar.tree.bounds(bar.line).width, WIDE - 2.0 * SIDE);
        let row = bar.tree.children(bar.line)[0];
        let (slot, row) = (bar.tree.bounds(bar.line), bar.tree.bounds(row));
        assert!(
            row.x >= slot.x && row.x + row.width <= slot.x + slot.width + 0.5,
            "the tip stays inside its slot: {row:?} in {slot:?}"
        );
    }

    #[test]
    fn every_control_of_the_tip_stays_inside_the_slot_in_a_narrow_window() {
        // Just wide enough to be drawn: the sentence gives way, the buttons do
        // not spill over what stands to the right.
        let mut bar = Bar::new(2.0 * SIDE + MIN_WIDTH, LONG);
        bar.show();
        assert!(bar.drawn());
        let slot = bar.tree.bounds(bar.line);
        for label in [Which::Read, Which::Next, Which::Hide] {
            let id = bar.button(label).expect("drawn");
            let b = bar.tree.bounds(id);
            assert!(
                b.x >= slot.x - 0.5 && b.x + b.width <= slot.x + slot.width + 0.5,
                "{label:?} at {b:?} leaves the slot {slot:?}"
            );
        }
    }

    #[test]
    fn a_slot_too_narrow_draws_no_tip_and_a_wider_window_brings_it_back() {
        let mut bar = Bar::new(2.0 * SIDE + MIN_WIDTH - 40.0, LONG);
        bar.show();
        assert!(bar.key().is_some(), "the tip exists");
        assert!(!bar.drawn(), "but there is no room to draw it");
        assert!(bar.sentence().is_none());

        bar.width = WIDE;
        bar.settle();
        assert!(bar.drawn());

        bar.width = 2.0 * SIDE + 100.0;
        bar.settle();
        assert!(!bar.drawn());
    }

    #[test]
    fn next_changes_the_sentence_keeps_the_button_and_says_the_new_tip() {
        let mut bar = Bar::new(WIDE, LONG);
        bar.show();
        let first = bar.key();
        let next = bar.button(Which::Next);
        let sentence = bar.sentence().expect("a sentence");
        let said = bar.tree.text_content(sentence);
        let mark = bar.mark();

        bar.press(Which::Next);
        assert_ne!(bar.key(), first);
        assert_eq!(
            bar.button(Which::Next),
            next,
            "the button pressed is the same widget afterwards, so it keeps the focus"
        );
        assert_ne!(bar.tree.text_content(sentence), said);
        let heard = bar.heard_since(mark);
        assert_eq!(heard.len(), 1, "{heard:?}");
    }

    #[test]
    fn the_sentence_sits_on_the_same_line_as_the_buttons() {
        let mut bar = Bar::new(WIDE, LONG);
        bar.show();
        let middle = |r: Rect| r.y + r.height / 2.0;
        let sentence = bar.tree.bounds(bar.sentence().expect("a sentence"));
        let button = bar.tree.bounds(bar.button(Which::Next).expect("drawn"));
        assert!(
            (middle(sentence) - middle(button)).abs() <= 1.0,
            "sentence {sentence:?} against button {button:?}"
        );
        assert!(
            sentence.height < BAR_HEIGHT,
            "the sentence is its own height, not the bar's: {sentence:?}"
        );
    }

    #[test]
    fn hide_removes_the_tip() {
        let mut bar = Bar::new(WIDE, LONG);
        bar.show();
        bar.press(Which::Hide);
        assert_eq!(bar.key(), None);
        assert!(!bar.drawn());
        assert!(bar.tree.children(bar.line).is_empty());
    }

    #[test]
    fn show_me_is_offered_only_by_a_tip_that_leads_somewhere() {
        let mut bar = Bar::new(WIDE, LONG);
        let (mut with, mut without) = (false, false);
        for _ in 0..catalogue::builtin_tips().len() {
            bar.show();
            let Some(key) = bar.key() else { break };
            let leads = catalogue::tip(key).is_some_and(|t| t.follow_up.is_some());
            assert_eq!(bar.button(Which::ShowMe).is_some(), leads, "{key}");
            with |= leads;
            without |= !leads;
        }
        assert!(with && without, "both kinds were met");
    }

    #[test]
    fn the_whole_sentence_is_its_own_tooltip() {
        let mut bar = Bar::new(WIDE, LONG);
        bar.show();
        let sentence = bar.sentence().expect("a sentence");
        assert!(bar.tree.tooltip_content_within(sentence).is_some());
    }

    #[test]
    fn the_light_bulb_shows_the_sentence_in_a_message_and_only_one() {
        let mut bar = Bar::new(WIDE, LONG);
        bar.show();
        assert_eq!(bar.toasts.live_count(), 0);
        bar.press(Which::Read);
        assert_eq!(bar.toasts.live_count(), 1);
        bar.press(Which::Read);
        assert_eq!(bar.toasts.live_count(), 1, "asked twice, shown once");
    }

    #[test]
    fn a_frame_after_its_time_is_up_takes_the_tip_away() {
        let mut bar = Bar::new(WIDE, SHORT);
        bar.show();
        assert!(bar.drawn());
        assert!(
            bar.tree.wake_at_handle().get().is_some(),
            "the window is asked to wake when the tip is due to leave"
        );
        std::thread::sleep(PAST_IT);
        bar.frame();
        assert_eq!(bar.key(), None);
        assert!(!bar.drawn());
    }

    #[test]
    fn a_startup_tip_appears_on_a_later_frame_and_is_said() {
        let mut bar = Bar::new(WIDE, LONG);
        let mark = bar.mark();
        // The project has loaded. The delay is zero in this fixture.
        bar.vm.start_if_due(Instant::now());
        assert!(!bar.drawn(), "nothing until the window next draws");
        bar.frame();
        assert!(bar.drawn());
        assert_eq!(bar.heard_since(mark).len(), 1);
        bar.frame();
        assert_eq!(bar.heard_since(mark).len(), 1, "once");
    }

    #[test]
    fn the_pointer_resting_on_the_tip_keeps_it() {
        let mut bar = Bar::new(WIDE, SHORT);
        bar.show();
        let sentence = bar.sentence().expect("a sentence");
        bar.tree.pointer_move(bar.tree.bounds(sentence).center());
        bar.settle();
        std::thread::sleep(PAST_IT);
        bar.frame();
        assert!(bar.drawn(), "still being read");

        // It moves away: what was left of the minute runs from here.
        bar.tree.pointer_move(bar.tree.bounds(bar.left).center());
        bar.settle();
        assert!(bar.drawn());
        std::thread::sleep(PAST_IT);
        bar.frame();
        assert!(!bar.drawn());
    }

    #[test]
    fn distraction_free_mode_keeps_the_tip_for_when_the_bar_is_back() {
        let mut bar = Bar::new(WIDE, SHORT);
        bar.show();
        bar.distraction_free.set(true);
        bar.settle();
        std::thread::sleep(PAST_IT);
        bar.frame();
        assert!(bar.key().is_some(), "it did not run out unseen");
        bar.distraction_free.set(false);
        bar.settle();
        std::thread::sleep(PAST_IT);
        bar.frame();
        assert_eq!(bar.key(), None);
    }

    #[test]
    fn a_window_on_a_backup_file_shows_no_tip() {
        let mut bar = Bar::new(WIDE, LONG);
        bar.backup_mode.set(true);
        bar.show();
        assert!(bar.key().is_some());
        assert!(!bar.drawn());
        bar.backup_mode.set(false);
        bar.settle();
        assert!(bar.drawn());
    }

    #[test]
    fn turning_tips_off_takes_the_one_on_screen_away() {
        let mut bar = Bar::new(WIDE, LONG);
        bar.show();
        let enabled = bar
            .settings
            .signal(crate::SHOW_TIPS_KEY, crate::SHOW_TIPS_DEFAULT);
        enabled.set(false);
        bar.settle();
        assert!(!bar.drawn());
        // Asked for by hand with the setting off: it stays.
        bar.show();
        assert!(bar.drawn());
        bar.frame();
        assert!(bar.drawn());
    }

    #[test]
    fn a_window_that_closes_with_the_pointer_on_the_tip_does_not_keep_it_for_good() {
        let mut bar = Bar::new(WIDE, SHORT);
        bar.show();
        let sentence = bar.sentence().expect("a sentence");
        bar.tree.pointer_move(bar.tree.bounds(sentence).center());
        bar.settle();
        let vm = bar.vm.clone();
        drop(bar);
        // Another window's next look finds nobody holding it, and counts from
        // there: the time it was held is not charged after the fact.
        assert!(vm.poll(Instant::now(), |_| {}).is_some());
        std::thread::sleep(PAST_IT);
        assert_eq!(vm.poll(Instant::now(), |_| {}), None);
        assert!(!vm.visible().get());
    }

    /// Registers the command palette's shortcut the way the app does, so the
    /// tip line has a real chord to read from the window.
    #[derive(Debug)]
    struct Registers(KeyStroke);

    impl Widget for Registers {
        fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
            ctx.register_shortcut_global(
                Shortcut::new("app.command_palette")
                    .name(lit!("Command palette"))
                    .primary(self.0)
                    .build(),
            );
            Vec::new()
        }
        fn layout_response(&self, _p: SizeProposal, _ctx: &LayoutContext) -> LayoutResponse {
            Size::new(0.0, 0.0).into()
        }
    }

    #[test]
    fn a_tip_names_the_chord_this_window_really_has() {
        with_real_messages(|| {
            let mut bar = Bar::with(WIDE, LONG, |tree| {
                tree.add(Registers(KeyStroke::new(Key::F2, Modifiers::NONE)));
            });
            for _ in 0..catalogue::builtin_tips().len() {
                bar.show();
                if bar.key() == Some("command-palette") {
                    break;
                }
            }
            assert_eq!(bar.key(), Some("command-palette"));
            let sentence = bar.sentence().expect("a sentence");
            let text = bar.tree.text_content(sentence).unwrap_or_default();
            assert!(text.contains("F2"), "{text}");
        });
    }

    #[test]
    fn a_tip_about_a_command_with_no_key_in_this_window_is_never_shown() {
        // Nothing registers a shortcut in this tree.
        let mut bar = Bar::new(WIDE, LONG);
        for _ in 0..catalogue::builtin_tips().len() {
            bar.show();
            let key = bar.key().expect("a tip");
            assert!(
                catalogue::tip(key).is_some_and(|t| t.shortcuts.is_empty()),
                "{key} names a chord this window does not have"
            );
        }
    }
}
