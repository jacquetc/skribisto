// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The exchange dialog: one card whose content follows the stage of
//! [`ExchangeViewModel`].
//!
//! Thin: every control feeds the machine an [`Input`], and the card is rebuilt
//! when the stage changes (not when a step only reports progress, which is bound
//! in place, so the keyboard stays where it was).
//!
//! * **Closing ends the session.** The dialog is closed by its own controls; every
//!   way it goes, its window closing included, reaches [`Input::Dismissed`], which
//!   closes the session and asks a running step to stop.
//! * **Escape** ([`ExchangeViewModel::escape`]) asks a running step to stop (the
//!   dialog stays, saying so, until the step's final result), stops showing the
//!   code, goes back from the guest's fields, and closes elsewhere. Where the other
//!   device waits for an answer it does nothing: the answer is a button. Leaving an
//!   ending that holds a copy that came asks first.
//! * **Focus** opens on each screen's first choice ([`Screen::focus`]): *Show a
//!   code* at the start, the address field, *Refuse* before *Exchange*, *Don't
//!   send* before *Send*, *Compare and decide…* where a copy came, *Cancel* while
//!   a step runs. After a change of stage, the rebuilt card puts it on its first
//!   control, which is the same one.

use std::rc::Rc;

use teksilo::core::accesskit::{Live, Role};
use teksilo::core::binding::BindingLevel;
use teksilo::core::modal::{ModalCloseBehavior, ModalPresentation, ModalRequest};
use teksilo::core::styles::PanelVariant;
use teksilo::prelude::*;
use teksilo::widgets::{
    Button, ButtonVariant, Divider, Expand, FixedSize, FormLayout, HStack, Padding, Panel,
    ProgressBar, ScrollArea, Spacer, TextInput, TextWidget, VStack,
};

use super::ExchangeViewModel;
use super::state::{DecideNote, Ending, Input, Leave, Phase, Role as Side, Stage, Step};
use super::wording::{self, display_label, minutes};
use crate::shared::text::field_label;

/// The card's size.
pub(crate) const CARD_W: f32 = 640.0;
pub(crate) const CARD_H: f32 = 560.0;
const HEADER_H: f32 = 44.0;
const FOOTER_H: f32 = 52.0;

/// Show the exchange dialog of `vm` over the window, starting from the choice.
pub(crate) fn present(ctx: &mut EventContext, vm: ExchangeViewModel) {
    vm.reset(ctx);
    let closed = vm.clone();
    ctx.present_modal(
        ModalRequest::deferred(move |t| t.add(ExchangePanel::new(vm.clone())))
            .presentation(ModalPresentation::InTree)
            // Closed by its own controls and its own Escape (see the module doc).
            .close_behavior(ModalCloseBehavior::Manual)
            .title(tr!(exchange_title()))
            .size(CARD_W as u32, CARD_H as u32)
            .on_dismiss(Rc::new(move |_reason, c| closed.act(c, Input::Dismissed))),
    );
}

pub(crate) struct ExchangePanel {
    vm: ExchangeViewModel,
    root_child: Option<WidgetId>,
    focus: Option<WidgetId>,
}

impl ExchangePanel {
    pub(crate) fn new(vm: ExchangeViewModel) -> Self {
        Self {
            vm,
            root_child: None,
            focus: None,
        }
    }
}

impl std::fmt::Debug for ExchangePanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExchangePanel").finish()
    }
}

/// One screen of the card.
pub(crate) struct Screen {
    title: LocalizedString,
    body: VStack,
    /// The footer's buttons, leading first.
    buttons: Vec<Button>,
    /// Where the focus opens: a control of the body, or the first button when
    /// `None`. It is the screen's first control in Tab order either way.
    focus: Option<WidgetId>,
}

impl Widget for ExchangePanel {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let id = ctx.self_id();
        self.vm
            .screen()
            .bind_to(id, ctx.binding_registry(), BindingLevel::Rebuild);
        let stage = self.vm.screen().get();
        let screen = screen(&self.vm, &stage, ctx);

        let mut footer = HStack::new().spacing(8.0).child(Spacer::new());
        let mut first = None;
        for button in screen.buttons {
            let button = ctx.add(button);
            first.get_or_insert(button);
            footer = footer.child(button);
        }
        self.focus = screen.focus.or(first);

        let title = screen.title.clone();
        let vm = self.vm.clone();
        let card = FixedSize::new().width(CARD_W).height(CARD_H).child(
            Panel::new()
                .variant(PanelVariant::Raised)
                .corner_radius(10.0)
                .padding(0.0)
                .child(
                    VStack::new()
                        .spacing(0.0)
                        .child(
                            Expand::horizontal().child(
                                FixedSize::new().height(HEADER_H).child(
                                    Padding::symmetric(8.0, 18.0).child(
                                        TextWidget::new(screen.title)
                                            .style(TextStyleRole::BodyBold)
                                            .color(TextRole::Primary)
                                            .access_role(Role::Heading),
                                    ),
                                ),
                            ),
                        )
                        .child(Expand::horizontal().child(Divider::new()))
                        .child(
                            Expand::vertical().child(
                                ScrollArea::new()
                                    .child(Padding::symmetric(16.0, 20.0).child(screen.body)),
                            ),
                        )
                        .child(Expand::horizontal().child(Divider::new()))
                        .child(
                            Expand::horizontal().child(
                                FixedSize::new()
                                    .height(FOOTER_H)
                                    .child(Padding::symmetric(10.0, 18.0).child(footer)),
                            ),
                        ),
                ),
        );
        let root = ctx.add(card.access_label(title).on_key(move |ev, c| match ev {
            WidgetEvent::KeyDown {
                key: Key::Escape, ..
            } => {
                vm.escape(c);
                EventResponse::Handled
            }
            _ => EventResponse::Ignored,
        }));
        self.root_child = Some(root);
        vec![root]
    }

    fn initial_focus_hint(&self) -> Option<WidgetId> {
        self.focus
    }

    /// Announce the dialog by its title: `present_modal` does not wrap a
    /// hand-drawn panel in a container that would.
    fn accessibility(&self, builder: &mut teksilo::core::accessibility::AccessNodeBuilder) {
        builder.set_role(Role::Dialog);
        builder.set_name(tr!(exchange_title()).resolve_now());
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

/// A paragraph.
fn text(text: impl Into<LocalizedString>) -> TextWidget {
    TextWidget::new(text)
        .style(TextStyleRole::Body)
        .color(TextRole::Primary)
}

/// A paragraph that says more.
fn note(text: impl Into<LocalizedString>) -> TextWidget {
    TextWidget::new(text)
        .style(TextStyleRole::Small)
        .color(TextRole::Secondary)
}

/// A paragraph a screen reader reads out when it changes.
fn status(text: impl Into<LocalizedString>) -> impl Widget + 'static {
    TextWidget::new(text)
        .style(TextStyleRole::Body)
        .color(TextRole::Primary)
        .access_live(Live::Polite)
}

fn act(vm: &ExchangeViewModel, label: LocalizedString, input: Input, filled: bool) -> Button {
    let vm = vm.clone();
    Button::new(label)
        .variant(if filled {
            ButtonVariant::Filled
        } else {
            ButtonVariant::Plain
        })
        .on_activate_fn(move |c| vm.act(c, input.clone()))
}

/// The screen of `stage`.
pub(crate) fn screen(vm: &ExchangeViewModel, stage: &Stage, ctx: &mut BuildContext) -> Screen {
    match stage {
        Stage::Start => start(vm, ctx),
        // The dialog is on its way out, and nothing chosen here would be taken:
        // nothing is offered for as long as it is still drawn. Once the copy
        // has gone to its comparison, the card stays the comparing one.
        Stage::Closed => closed(),
        Stage::HandedOver { ending } => comparing(ending),
        Stage::Readying { run } => running(vm, Side::Host, None, run.step),
        Stage::ShowingCode { shown, tried, .. } => showing(vm, shown, *tried),
        Stage::Asking { peer, unsent } => asking(vm, peer, unsent.as_deref()),
        Stage::Hosting { peer, run } => running(vm, Side::Host, Some(&peer.label), run.step),
        Stage::Deciding {
            peer,
            relation,
            merged,
            note,
            ..
        } => deciding(vm, &peer.label, relation, *merged, note.as_ref()),
        Stage::Merging { peer, .. } => Screen {
            title: tr!(exchange_decide_title(peer = display_label(&peer.label))),
            body: VStack::new()
                .spacing(12.0)
                .child(status(tr!(exchange_merging(
                    peer = display_label(&peer.label)
                ))))
                .child(ProgressBar::indeterminate())
                .child(note(tr!(exchange_merging_note()))),
            buttons: Vec::new(),
            focus: None,
        },
        Stage::Reloading { peer, .. } => Screen {
            title: tr!(exchange_decide_title(peer = display_label(&peer.label))),
            body: VStack::new()
                .spacing(12.0)
                .child(status(tr!(exchange_reloading())))
                .child(ProgressBar::indeterminate())
                .child(note(tr!(exchange_ended_merged()))),
            buttons: vec![act(
                vm,
                tr!(exchange_send_nothing()),
                Input::SendNothing,
                false,
            )],
            focus: None,
        },
        Stage::Replying {
            peer,
            run,
            with_result,
            ..
        } => {
            let mut screen = running(vm, Side::Host, Some(&peer.label), run.step);
            if run.step == Step::Reply && !with_result {
                screen.title = tr!(exchange_replying_nothing_title(
                    peer = display_label(&peer.label)
                ));
            }
            screen
        }
        Stage::Entering { address, code } => entering(vm, address, code, ctx),
        Stage::Checking => Screen {
            title: tr!(exchange_entering_title()),
            body: VStack::new()
                .spacing(12.0)
                .child(status(tr!(exchange_checking())))
                .child(ProgressBar::indeterminate()),
            buttons: Vec::new(),
            focus: None,
        },
        Stage::Joining { run, peer } => running(
            vm,
            Side::Guest,
            peer.as_ref().map(|p| p.label.as_str()),
            run.step,
        ),
        Stage::Confirming { peer, unsent } => confirming(vm, peer, unsent.as_deref()),
        Stage::Ended(ending) => ended(vm, ending),
        Stage::Comparing { ending } => comparing(ending),
        Stage::ConfirmLeave { ending, then } => confirm_leave(vm, ending, *then),
    }
}

/// The card of a dialog that was closed, until it is taken away: its title, and
/// nothing to choose.
fn closed() -> Screen {
    Screen {
        title: tr!(exchange_title()),
        body: VStack::new(),
        buttons: Vec::new(),
        focus: None,
    }
}

fn start(vm: &ExchangeViewModel, ctx: &mut BuildContext) -> Screen {
    let devices = vm.clone();
    let show = ctx.add(act(vm, tr!(exchange_show_code()), Input::ShowCode, true));
    Screen {
        title: tr!(exchange_title()),
        body: VStack::new()
            .spacing(14.0)
            .child(text(tr!(exchange_start_intro())))
            .child(note(tr!(exchange_start_network())))
            .child(
                VStack::new()
                    .spacing(4.0)
                    .child(show)
                    .child(note(tr!(exchange_show_code_hint()))),
            )
            .child(
                VStack::new()
                    .spacing(4.0)
                    .child(act(vm, tr!(exchange_enter_code()), Input::EnterCode, false))
                    .child(note(tr!(exchange_enter_code_hint()))),
            ),
        buttons: vec![
            Button::new(tr!(exchange_devices_button()))
                .variant(ButtonVariant::Plain)
                .on_activate_fn(move |c| super::devices::present(c, devices.clone())),
            act(vm, tr!(exchange_close()), Input::Close, false),
        ],
        focus: Some(show),
    }
}

/// The host's codes: the code another device can read, and beside it the
/// addresses and the code to type, which are also its text alternative.
fn showing(vm: &ExchangeViewModel, shown: &super::state::Shown, tried: bool) -> Screen {
    let first_address = shown.addresses.first().cloned().unwrap_or_default();
    let alternative = tr!(exchange_code_alternative(
        code = shown.typed_code.clone(),
        address = first_address
    ));
    let mut addresses = VStack::new().spacing(2.0);
    for address in &shown.addresses {
        addresses = addresses.child(
            TextWidget::new(lit!(address.clone()))
                .style(TextStyleRole::BodyBold)
                .color(TextRole::Primary),
        );
    }
    let typed = VStack::new()
        .spacing(10.0)
        .child(field_label(tr!(exchange_addresses_label())))
        .child(addresses)
        .child(field_label(tr!(exchange_typed_code_label())))
        .child(
            TextWidget::new(lit!(shown.typed_code.clone()))
                .style(TextStyleRole::BodyBold)
                .color(TextRole::Primary)
                .access_label(tr!(exchange_typed_code_spoken(
                    code = spoken_code(&shown.typed_code)
                ))),
        )
        .child(note(tr!(exchange_typed_code_hint())));
    let mut body = VStack::new()
        .spacing(14.0)
        .child(text(tr!(exchange_showing_intro())))
        .child(
            HStack::new()
                .spacing(20.0)
                .child(super::qr::QrCode::new(
                    shown.width,
                    shown.modules.clone(),
                    alternative,
                ))
                .child(Expand::horizontal().child(typed)),
        )
        .child(status(waiting_for_device(vm)));
    if tried {
        body = body.child(status(tr!(exchange_other_version_tried())));
    }
    Screen {
        title: tr!(exchange_showing_title()),
        body: body
            .child(note(tr!(exchange_showing_limits(
                minutes = minutes(frontend::link_management::LISTEN_FOR)
            ))))
            .child(note(tr!(exchange_showing_firewall()))),
        buttons: vec![act(vm, tr!(exchange_stop()), Input::Stop, false)],
        focus: None,
    }
}

/// What the host's wait says, as its step reports it: waiting for a device, or a
/// device in whose writer decides whether to send its copy.
fn waiting_for_device(vm: &ExchangeViewModel) -> LocalizedString {
    let progress = vm.progress();
    let read = progress.clone();
    localized(move || {
        let (phase, _, _) = read.get();
        if phase == Phase::PeerDeciding {
            tr!(exchange_peer_deciding()).resolve_now()
        } else {
            tr!(exchange_waiting_for_device()).resolve_now()
        }
    })
    .also_observing(&progress)
}

/// The guest reached the host `peer`: who it is, and the question. `unsent`: a yes
/// already given sent nothing, with this error; the host still waits.
fn confirming(vm: &ExchangeViewModel, peer: &super::state::Peer, unsent: Option<&str>) -> Screen {
    let label = display_label(&peer.label);
    let known = if !peer.known {
        tr!(exchange_host_first_time(peer = label.clone()))
    } else if peer.known_as.is_empty() {
        tr!(exchange_host_known(peer = label.clone()))
    } else {
        tr!(exchange_host_known_as(known_as = peer.known_as.clone()))
    };
    let mut body = VStack::new().spacing(14.0);
    if let Some(error) = unsent {
        let (said, reason) = wording::failure(Step::Join, error, error);
        body = body.child(status(said));
        if let Some(reason) = reason {
            body = body.child(note(lit!(reason)));
        }
        body = body.child(status(tr!(exchange_confirming_unsent(
            peer = label.clone()
        ))));
    }
    Screen {
        title: tr!(exchange_confirming_title(peer = label.clone())),
        body: body
            .child(status(tr!(exchange_confirming_question(
                peer = label.clone()
            ))))
            .child(text(known))
            .child(note(tr!(exchange_confirming_nothing_sent(
                peer = label.clone()
            ))))
            .child(note(tr!(exchange_confirming_limit(
                peer = label,
                minutes = minutes(frontend::link_management::GUEST_CONFIRM_LIMIT)
            )))),
        // Don't send first: an Enter pressed too early sends nothing.
        buttons: vec![
            act(vm, tr!(exchange_dont_send()), Input::DontSend, false),
            act(vm, tr!(exchange_send()), Input::Send, true),
        ],
        focus: None,
    }
}

/// The typed code, character by character, as a screen reader should spell it.
pub(crate) fn spoken_code(code: &str) -> String {
    code.split('-')
        .map(|group| {
            group
                .chars()
                .map(|c| c.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A device came: who it is, and the question. `unsent`: a yes already given
/// sent nothing, with this error; the device still waits.
fn asking(vm: &ExchangeViewModel, peer: &super::state::Peer, unsent: Option<&str>) -> Screen {
    let label = display_label(&peer.label);
    let known = if !peer.known {
        tr!(exchange_peer_first_time(peer = label.clone()))
    } else if peer.known_as.is_empty() {
        tr!(exchange_peer_known(peer = label.clone()))
    } else {
        tr!(exchange_peer_known_as(known_as = peer.known_as.clone()))
    };
    let mut body = VStack::new().spacing(14.0);
    if let Some(error) = unsent {
        let (said, reason) = wording::failure(Step::Serve, error, error);
        body = body.child(status(said));
        if let Some(reason) = reason {
            body = body.child(note(lit!(reason)));
        }
        body = body.child(status(tr!(exchange_asking_unsent(peer = label.clone()))));
    }
    Screen {
        title: tr!(exchange_asking_title(peer = label.clone())),
        body: body
            .child(status(tr!(exchange_asking_question(peer = label.clone()))))
            .child(text(known))
            .child(note(tr!(exchange_asking_nothing_sent())))
            .child(note(tr!(exchange_asking_limit(
                peer = label.clone(),
                minutes = minutes(frontend::link_management::CONFIRM_LIMIT)
            ))))
            .child(note(tr!(exchange_asking_unknown(peer = label)))),
        // Refuse first: an Enter pressed too early sends nothing.
        buttons: vec![
            act(vm, tr!(exchange_refuse()), Input::No, false),
            act(vm, tr!(exchange_accept()), Input::Yes, true),
        ],
        focus: None,
    }
}

/// A step running: what it does, its progress, and Cancel, which is a request.
fn running(vm: &ExchangeViewModel, side: Side, peer: Option<&str>, step: Step) -> Screen {
    let progress = vm.progress();
    let peer_name = peer.map(display_label).unwrap_or_default();
    let title = match (side, step) {
        (_, Step::WriteOffer | Step::WriteMine) => tr!(exchange_writing_title()),
        (_, Step::WriteResult) => tr!(exchange_writing_result_title(peer = peer_name.clone())),
        (_, Step::Reply) => tr!(exchange_replying_title(peer = peer_name.clone())),
        (Side::Host, _) => tr!(exchange_hosting_title(peer = peer_name.clone())),
        (Side::Guest, Step::Reach) => tr!(exchange_reaching_title()),
        (Side::Guest, _) if !peer_name.is_empty() => {
            tr!(exchange_joining_title_named(peer = peer_name.clone()))
        }
        (Side::Guest, _) => tr!(exchange_joining_title()),
    };
    let doing = {
        let read = progress.clone();
        let peer_name = peer_name.clone();
        localized(move || {
            let (phase, _, cancel) = read.get();
            if cancel {
                return tr!(exchange_cancelling()).resolve_now();
            }
            phase_said(side, step, phase, &peer_name).resolve_now()
        })
        .also_observing(&progress)
    };
    let fraction = progress.map(|(_, percent, _)| (percent / 100.0).clamp(0.0, 1.0));
    let may_cancel = progress.map(|(_, _, cancel)| !cancel);
    let mut body = VStack::new()
        .spacing(12.0)
        .child(status(doing))
        .child(ProgressBar::new(0.0).value(fraction));
    if side == Side::Guest {
        body = body.child(note(joining_limits()));
    } else if step == Step::Serve {
        body = body.child(note(tr!(exchange_hosting_limit(
            minutes = minutes(frontend::link_management::REVIEW_LIMIT)
        ))));
    }
    body = body.child(note(tr!(exchange_cancel_is_a_request())));
    let vm = vm.clone();
    Screen {
        title,
        body,
        buttons: vec![
            Button::new(tr!(exchange_cancel()))
                .variant(ButtonVariant::Plain)
                .enabled(may_cancel)
                .on_activate_fn(move |c| vm.act(c, Input::Cancel)),
        ],
        focus: None,
    }
}

/// How long the guest's exchange may wait, from the host's limits: its first
/// answer comes within the time the host's writer has to say yes
/// (`frontend::link_management::CONFIRM_LIMIT`), and the exchange stays open on the host for
/// `frontend::link_management::REVIEW_LIMIT` after that yes.
pub(crate) fn joining_limits() -> LocalizedString {
    tr!(exchange_joining_limits(
        first = minutes(frontend::link_management::CONFIRM_LIMIT),
        minutes = minutes(frontend::link_management::REVIEW_LIMIT)
    ))
}

/// The copy that came is with the comparison, which saves this project first.
fn comparing(ending: &Ending) -> Screen {
    let peer = display_label(&ending.peer().map(|p| p.label.clone()).unwrap_or_default());
    Screen {
        title: tr!(exchange_comparing_title(peer = peer.clone())),
        body: VStack::new()
            .spacing(14.0)
            .child(status(tr!(exchange_comparing_text(peer = peer)))),
        buttons: Vec::new(),
        focus: None,
    }
}

/// What a running step is doing, as it reports it.
pub(crate) fn phase_said(side: Side, step: Step, phase: Phase, peer: &str) -> LocalizedString {
    match (step, phase) {
        (Step::WriteOffer | Step::WriteMine | Step::WriteResult, _) => {
            tr!(exchange_phase_writing())
        }
        (Step::Reply, Phase::Sending) => {
            tr!(exchange_phase_sending_result(peer = peer.to_string()))
        }
        (Step::Reach, _) => tr!(exchange_phase_reaching()),
        (_, Phase::Starting) => tr!(exchange_phase_starting()),
        (_, Phase::Waiting) => match side {
            Side::Host => tr!(exchange_phase_waiting_host(peer = peer.to_string())),
            Side::Guest if !peer.is_empty() => {
                tr!(exchange_phase_waiting_guest_named(peer = peer.to_string()))
            }
            Side::Guest => tr!(exchange_phase_waiting_guest()),
        },
        (_, Phase::PeerDeciding) => tr!(exchange_peer_deciding()),
        (_, Phase::Sending) => tr!(exchange_phase_sending()),
        (_, Phase::Receiving) => tr!(exchange_phase_receiving()),
        (_, Phase::Comparing) => tr!(exchange_phase_comparing()),
    }
}

/// Both changed: the other device waits for what the writer decides.
fn deciding(
    vm: &ExchangeViewModel,
    peer: &str,
    relation: &frontend::link_management::LinkRelation,
    merged: bool,
    decide_note: Option<&DecideNote>,
) -> Screen {
    let label = display_label(peer);
    let said = if merged {
        tr!(exchange_decide_merged(peer = label.clone()))
    } else if *relation == frontend::link_management::LinkRelation::NoCommonState {
        tr!(exchange_decide_no_common(peer = label.clone()))
    } else {
        tr!(exchange_decide_both(peer = label.clone()))
    };
    let mut body = VStack::new().spacing(14.0).child(status(said));
    if !merged {
        body = body.child(text(tr!(exchange_decide_choices(peer = label.clone()))));
    }
    match decide_note {
        Some(DecideNote::MergedNotShown) => {
            body = body.child(status(tr!(exchange_decide_merged_not_shown())));
        }
        Some(DecideNote::ResultNotWritten { error }) => {
            body = body
                .child(status(tr!(exchange_decide_result_not_written(
                    peer = label.clone()
                ))))
                .child(note(wording::failure(Step::WriteResult, error, "").0));
        }
        Some(DecideNote::ResultCancelled) => {
            body = body.child(status(tr!(exchange_decide_result_cancelled(
                peer = label.clone()
            ))));
        }
        Some(DecideNote::ResultNotSent { error }) => {
            let (said, reason) = wording::failure(Step::Reply, error, error);
            body = body.child(status(said));
            if let Some(reason) = reason {
                body = body.child(note(lit!(reason)));
            }
            body = body.child(status(tr!(exchange_decide_result_not_sent(
                peer = label.clone()
            ))));
        }
        Some(DecideNote::NotCompared { why }) => {
            body = body
                .child(status(tr!(exchange_decide_not_compared(
                    peer = label.clone()
                ))))
                .child(note(lit!(why.clone())));
        }
        None => {}
    }
    body = body
        .child(note(tr!(exchange_decide_limit(
            minutes = minutes(frontend::link_management::REVIEW_LIMIT)
        ))))
        .child(note(tr!(exchange_decide_unknown(peer = label.clone()))));
    let not_shown = matches!(decide_note, Some(DecideNote::MergedNotShown));
    let mut buttons = Vec::new();
    if merged && !not_shown {
        // After a merge: the merged project goes, or nothing; never a comparison
        // against the project that already holds the merge.
        buttons.push(act(
            vm,
            tr!(exchange_send_merged()),
            Input::SendMerged,
            true,
        ));
    } else if !merged {
        buttons.push(act(
            vm,
            tr!(exchange_compare_and_decide()),
            Input::CompareReceived,
            true,
        ));
    }
    buttons.push(act(
        vm,
        tr!(exchange_send_nothing()),
        Input::SendNothing,
        false,
    ));
    Screen {
        title: tr!(exchange_decide_title(peer = label)),
        body,
        buttons,
        focus: None,
    }
}

/// The guest's fields. Enter in either connects, as *Connect* does.
fn entering(vm: &ExchangeViewModel, address: &str, code: &str, ctx: &mut BuildContext) -> Screen {
    let address = Signal::new(address.to_string());
    let code = Signal::new(code.to_string());
    let connect_now = {
        let (vm, address, code) = (vm.clone(), address.clone(), code.clone());
        Rc::new(move |c: &mut EventContext| {
            vm.act(
                c,
                Input::Connect {
                    address: address.get(),
                    code: code.get(),
                },
            )
        })
    };
    let address_field = {
        let connect_now = connect_now.clone();
        ctx.add(
            TextInput::new(address.clone())
                .placeholder(tr!(exchange_address_placeholder()))
                .on_submit_fn(move |c| connect_now(c))
                .access_label(tr!(exchange_address_label())),
        )
    };
    let code_field = {
        let connect_now = connect_now.clone();
        TextInput::new(code.clone())
            .placeholder(tr!(exchange_code_placeholder()))
            .on_submit_fn(move |c| connect_now(c))
            .access_label(tr!(exchange_code_label()))
    };
    let form = FormLayout::new()
        .label_gap(12.0)
        .row_spacing(12.0)
        .line(field_label(tr!(exchange_address_label())), address_field)
        .line(field_label(tr!(exchange_code_label())), code_field);
    let ready = address
        .zip(&code)
        .map(|(a, c)| super::state::may_connect(a, c));
    let connect = Button::new(tr!(exchange_connect()))
        .variant(ButtonVariant::Filled)
        .enabled(ready)
        .on_activate_fn(move |c| connect_now(c));
    Screen {
        title: tr!(exchange_entering_title()),
        body: VStack::new()
            .spacing(14.0)
            .child(text(tr!(exchange_entering_intro())))
            .child(form)
            .child(note(tr!(exchange_entering_paste())))
            .child(note(tr!(exchange_entering_network()))),
        buttons: vec![act(vm, tr!(exchange_back()), Input::Back, false), connect],
        focus: Some(address_field),
    }
}

/// How the exchange ended, and what can follow. Where a copy came, acting on it
/// comes first.
fn ended(vm: &ExchangeViewModel, ending: &Ending) -> Screen {
    let peer = ending.peer().map(|p| p.label.clone()).unwrap_or_default();
    let (title, said, reason) = ending_said(ending);
    let mut body = VStack::new().spacing(14.0);
    match vm.ended_note() {
        Some(gone) if gone == super::state::COPY_GONE => {
            body = body.child(status(tr!(exchange_compare_copy_gone(
                peer = display_label(&peer)
            ))));
        }
        Some(why) => {
            body = body
                .child(status(tr!(exchange_ended_not_compared(
                    peer = display_label(&peer)
                ))))
                .child(note(lit!(why)));
        }
        None => {}
    }
    if ending.merged() {
        body = body.child(status(tr!(exchange_ended_merged())));
    }
    body = body.child(status(said));
    if let Some(reason) = reason {
        body = body.child(note(lit!(reason)));
    }
    if let Some(size) = ending.incoming_size() {
        body = body.child(note(tr!(exchange_incoming_size(
            peer = display_label(&peer),
            size = crate::shared::units::byte_size(size)
        ))));
    }
    if let Ending::Refused { taken: true, .. } = ending {
        body = body.child(status(tr!(exchange_ended_taken())));
    }
    let comparing = ending.incoming().is_some();
    if comparing {
        body = body.child(note(tr!(exchange_ended_compare_hint(
            peer = display_label(&peer)
        ))));
    }
    let mut buttons = Vec::new();
    if comparing {
        buttons.push(act(
            vm,
            tr!(exchange_compare_and_decide()),
            Input::CompareReceived,
            true,
        ));
    }
    if offers_again(ending) {
        buttons.push(match ending.role() {
            Side::Host => act(vm, tr!(exchange_show_new_code()), Input::Again, false),
            Side::Guest => act(vm, tr!(exchange_try_again()), Input::Again, false),
        });
    }
    buttons.push(act(vm, tr!(exchange_close()), Input::Close, !comparing));
    Screen {
        title,
        body,
        buttons,
        focus: None,
    }
}

/// Leaving an ending that holds a copy that came: what leaving it means.
fn confirm_leave(vm: &ExchangeViewModel, ending: &Ending, then: Leave) -> Screen {
    let peer = display_label(&ending.peer().map(|p| p.label.clone()).unwrap_or_default());
    Screen {
        title: tr!(exchange_leave_title(peer = peer.clone())),
        body: VStack::new()
            .spacing(14.0)
            .child(status(tr!(exchange_leave_text(peer = peer)))),
        buttons: vec![
            act(
                vm,
                tr!(exchange_compare_and_decide()),
                Input::CompareReceived,
                true,
            ),
            act(vm, tr!(exchange_back()), Input::Back, false),
            act(
                vm,
                match then {
                    Leave::Close => tr!(exchange_leave_close()),
                    Leave::Again => tr!(exchange_leave_again()),
                },
                Input::Leave,
                false,
            ),
        ],
        focus: None,
    }
}

/// Whether an ending offers to start again: a refusal, a cancel, a no.
pub(crate) fn offers_again(ending: &Ending) -> bool {
    match ending {
        Ending::Refused { .. }
        | Ending::Cancelled { .. }
        | Ending::Declined { .. }
        | Ending::Withheld { .. } => true,
        Ending::Joined { outcome, .. } => {
            *outcome == frontend::link_management::JoinLinkOutcome::Declined
        }
        Ending::Served { .. } | Ending::Replied { .. } => false,
    }
}

/// The title of an ending, its sentence, and the reason under it.
pub(crate) fn ending_said(ending: &Ending) -> (LocalizedString, LocalizedString, Option<String>) {
    let peer = ending
        .peer()
        .map(|p| display_label(&p.label))
        .unwrap_or_default();
    match ending {
        Ending::Served {
            outcome,
            relation,
            peer: p,
            ..
        } => (
            tr!(exchange_ended_title(peer = peer)),
            wording::served(outcome, relation).said(&p.label),
            None,
        ),
        Ending::Replied {
            outcome,
            peer: p,
            merged,
            ..
        } => (
            tr!(exchange_ended_title(peer = peer)),
            wording::replied(outcome, *merged).said(&p.label),
            None,
        ),
        Ending::Joined {
            outcome,
            relation,
            peer: p,
            ..
        } => (
            tr!(exchange_ended_title(peer = peer)),
            wording::joined(outcome, relation).said(&p.label),
            None,
        ),
        Ending::Refused {
            step,
            error,
            detail,
            ..
        } => {
            let (said, reason) = wording::failure(*step, error, detail);
            (tr!(exchange_stopped_title()), said, reason)
        }
        Ending::Cancelled { step, .. } => (
            tr!(exchange_cancelled_title()),
            wording::cancelled(*step).said(""),
            None,
        ),
        Ending::Declined { peer: p } => (
            tr!(exchange_declined_title()),
            tr!(exchange_declined(peer = display_label(&p.label))),
            None,
        ),
        Ending::Withheld { peer: p, told } => (
            tr!(exchange_withheld_title()),
            match told {
                Some(true) => tr!(exchange_withheld(peer = display_label(&p.label))),
                Some(false) => tr!(exchange_withheld_untold(peer = display_label(&p.label))),
                None => tr!(exchange_withheld_saying(peer = display_label(&p.label))),
            },
            None,
        ),
    }
}
