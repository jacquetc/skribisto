// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! *Devices exchanged with*: the devices this computer remembers, and forgetting
//! one (`list_paired_devices`, `forget_paired_device`).
//!
//! A device is remembered by its key once an exchange with it was agreed. A
//! remembered device is named as known when it comes again; a forgotten one is
//! asked about as a first-time device. The list is read when the dialog opens
//! and again after each forget: it is a reading, not a live view.

use teksilo::core::accesskit::{Live, Role};
use teksilo::core::binding::BindingLevel;
use teksilo::core::modal::{ModalCloseBehavior, ModalPresentation, ModalRequest};
use teksilo::core::styles::PanelVariant;
use teksilo::prelude::*;
use teksilo::widgets::{
    Button, ButtonVariant, Divider, Expand, FixedSize, HStack, Padding, Panel, ScrollArea, Spacer,
    TextWidget, VStack,
};

use frontend::commands::link_management_commands as links;
use frontend::link_management::{
    ForgetPairedDeviceDto, ForgetPairedDeviceOutcome, ListPairedDevicesDto,
};

use super::ExchangeViewModel;
use super::state::Step;
use super::wording;

const CARD_W: f32 = 520.0;
const CARD_H: f32 = 440.0;
const HEADER_H: f32 = 44.0;
const FOOTER_H: f32 = 52.0;

/// One device remembered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Device {
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) first: String,
    pub(crate) last: String,
}

/// What the dialog shows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Listing {
    Devices(Vec<Device>),
    /// The list could not be read: the error.
    Failed(String),
}

/// What the last forget said, shown above the list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Forgot {
    Nothing,
    Forgotten(String),
    NotKnown(String),
    Failed(String),
}

/// The devices remembered, read now.
pub(crate) fn read(vm: &ExchangeViewModel) -> Listing {
    let Some(state_dir) = vm.state_dir() else {
        return Listing::Failed(frontend::common::refusal_tags::with_path(
            frontend::link_management::NO_PLACE_TAG,
            "state_dir",
        ));
    };
    match links::list_paired_devices(
        &vm.app_ctx(),
        &ListPairedDevicesDto {
            state_dir: state_dir.to_string_lossy().into_owned(),
        },
    ) {
        Ok(list) => Listing::Devices(
            list.keys
                .iter()
                .enumerate()
                .map(|(i, key)| Device {
                    key: key.clone(),
                    label: list.labels.get(i).cloned().unwrap_or_default(),
                    first: list.first_paired_at.get(i).cloned().unwrap_or_default(),
                    last: list.last_seen_at.get(i).cloned().unwrap_or_default(),
                })
                .collect(),
        ),
        Err(e) => Listing::Failed(e.to_string()),
    }
}

/// Forget the device `device`; what is said of it.
pub(crate) fn forget(vm: &ExchangeViewModel, device: &Device) -> Forgot {
    let Some(state_dir) = vm.state_dir() else {
        return Forgot::Failed(frontend::common::refusal_tags::with_path(
            frontend::link_management::NO_PLACE_TAG,
            "state_dir",
        ));
    };
    match links::forget_paired_device(
        &vm.app_ctx(),
        &ForgetPairedDeviceDto {
            state_dir: state_dir.to_string_lossy().into_owned(),
            key: device.key.clone(),
        },
    ) {
        Ok(done) if done.outcome == ForgetPairedDeviceOutcome::Forgotten => {
            Forgot::Forgotten(device.label.clone())
        }
        Ok(_) => Forgot::NotKnown(device.label.clone()),
        Err(e) => Forgot::Failed(e.to_string()),
    }
}

/// Show the devices remembered over the window.
pub(crate) fn present(ctx: &mut EventContext, vm: ExchangeViewModel) {
    let listing = Signal::new(read(&vm));
    let forgot = Signal::new(Forgot::Nothing);
    ctx.present_modal(
        ModalRequest::deferred(move |t| {
            t.add(DevicesPanel {
                vm: vm.clone(),
                listing: listing.clone(),
                forgot: forgot.clone(),
                root_child: None,
                close_button: None,
            })
        })
        .presentation(ModalPresentation::InTree)
        .close_behavior(ModalCloseBehavior::EscapeKey)
        .title(tr!(exchange_devices_title()))
        .size(CARD_W as u32, CARD_H as u32),
    );
}

pub(crate) struct DevicesPanel {
    vm: ExchangeViewModel,
    listing: Signal<Listing>,
    forgot: Signal<Forgot>,
    root_child: Option<WidgetId>,
    close_button: Option<WidgetId>,
}

impl std::fmt::Debug for DevicesPanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DevicesPanel").finish()
    }
}

/// A moment the backend recorded (RFC 3339), in the writer's own time.
fn moment(rfc3339: &str) -> String {
    crate::shared::stamps::iso_stamp_from_rfc3339(rfc3339).unwrap_or_else(|| "–".to_string())
}

fn small(text: impl Into<LocalizedString>, color: TextRole) -> TextWidget {
    TextWidget::new(text)
        .style(TextStyleRole::Small)
        .color(color)
}

impl Widget for DevicesPanel {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let id = ctx.self_id();
        self.listing
            .bind_to(id, ctx.binding_registry(), BindingLevel::Rebuild);
        self.forgot
            .bind_to(id, ctx.binding_registry(), BindingLevel::Rebuild);

        let mut body = VStack::new()
            .spacing(12.0)
            .child(small(tr!(exchange_devices_intro()), TextRole::Secondary));
        let forgot = match self.forgot.get() {
            Forgot::Nothing => None,
            Forgot::Forgotten(label) => Some(tr!(exchange_devices_forgotten(
                device = wording::display_label(&label)
            ))),
            Forgot::NotKnown(label) => Some(tr!(exchange_devices_not_known(
                device = wording::display_label(&label)
            ))),
            Forgot::Failed(error) => Some(wording::failure(Step::Forget, &error, "").0),
        };
        if let Some(forgot) = forgot {
            body = body.child(
                TextWidget::new(forgot)
                    .style(TextStyleRole::Body)
                    .color(TextRole::Primary)
                    .access_live(Live::Polite),
            );
        }
        match self.listing.get() {
            Listing::Failed(error) => {
                body = body.child(
                    TextWidget::new(wording::failure(Step::List, &error, "").0)
                        .style(TextStyleRole::Body)
                        .color(TextRole::Primary),
                );
            }
            Listing::Devices(devices) if devices.is_empty() => {
                body = body.child(small(tr!(exchange_devices_none()), TextRole::Primary));
            }
            Listing::Devices(devices) => {
                for device in devices {
                    let label = wording::display_label(&device.label);
                    let (vm, listing, forgot) =
                        (self.vm.clone(), self.listing.clone(), self.forgot.clone());
                    let row_device = device.clone();
                    body = body.child(
                        HStack::new()
                            .spacing(12.0)
                            .child(
                                Expand::horizontal().child(
                                    VStack::new()
                                        .spacing(2.0)
                                        .child(
                                            TextWidget::new(lit!(label.clone()))
                                                .style(TextStyleRole::BodyBold)
                                                .color(TextRole::Primary),
                                        )
                                        .child(small(
                                            tr!(exchange_devices_dates(
                                                first = moment(&device.first),
                                                last = moment(&device.last)
                                            )),
                                            TextRole::Secondary,
                                        )),
                                ),
                            )
                            .child(
                                Button::new(tr!(exchange_devices_forget()))
                                    .variant(ButtonVariant::Plain)
                                    .on_activate_fn(move |_| {
                                        forgot.set(forget(&vm, &row_device));
                                        listing.set(read(&vm));
                                    })
                                    .access_label(tr!(exchange_devices_forget_named(
                                        device = label
                                    ))),
                            ),
                    );
                }
            }
        }

        let close_button = ctx.add(
            Button::new(tr!(exchange_close()))
                .variant(ButtonVariant::Filled)
                .on_activate_fn(|c| c.dismiss_modal()),
        );
        self.close_button = Some(close_button);
        let root = ctx.add(
            FixedSize::new()
                .width(CARD_W)
                .height(CARD_H)
                .child(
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
                                                TextWidget::new(tr!(exchange_devices_title()))
                                                    .style(TextStyleRole::BodyBold)
                                                    .color(TextRole::Primary),
                                            ),
                                        ),
                                    ),
                                )
                                .child(Expand::horizontal().child(Divider::new()))
                                .child(
                                    Expand::vertical().child(
                                        ScrollArea::new()
                                            .child(Padding::symmetric(16.0, 20.0).child(body)),
                                    ),
                                )
                                .child(Expand::horizontal().child(Divider::new()))
                                .child(Expand::horizontal().child(
                                    FixedSize::new().height(FOOTER_H).child(
                                        Padding::symmetric(10.0, 18.0).child(
                                            HStack::new().child(Spacer::new()).child(close_button),
                                        ),
                                    ),
                                )),
                        ),
                )
                // Named, as the exchange dialog's card is: the dialog's content is
                // read under it.
                .access_label(tr!(exchange_devices_title())),
        );
        self.root_child = Some(root);
        vec![root]
    }

    fn initial_focus_hint(&self) -> Option<WidgetId> {
        self.close_button
    }

    fn accessibility(&self, builder: &mut teksilo::core::accessibility::AccessNodeBuilder) {
        builder.set_role(Role::Dialog);
        builder.set_name(tr!(exchange_devices_title()).resolve_now());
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
