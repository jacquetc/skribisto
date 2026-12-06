// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The two backup ("Copies de secours") settings panes:
//!
//! - [`general_pane`] — the app-wide default policy (`Sec::BackupSync`).
//! - [`work_backup_pane`] — the open project's optional override (`Sec::Work`),
//!   with a "use the general backup settings" toggle, the "last backup"
//!   indicator / no-backups hint, and an "Open backups list" button.
//!
//! Both build a single [`FormLayout`] with the shared `group` helper and are
//! wrapped by the caller in the standard `pane_frame` (breadcrumb · rule ·
//! scroll), so they look and scroll exactly like every other settings pane.
//!
//! In the per-project pane the override controls are **shown but disabled** while
//! "use general settings" is on (not hidden) — the inherited values stay visible,
//! greyed out. Each control's `.enabled(..)` is bound to a signal that tracks the
//! inherit toggle; flipping it off enables them and materialises an override keyed
//! by the project uid.
//!
//! Because a `BackupPolicy` is a single struct (not per-field signals), each
//! control mirrors one field into a local signal and, on change, does a
//! read-modify-write of the *current* policy through the supplied `set` closure —
//! so concurrent field edits compose.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use teksilo::core::BindingLevel;
use teksilo::i18n::LocalizedString;
use teksilo::prelude::*;
use teksilo::widgets::tooltip::TooltipContent;
use teksilo::widgets::{
    Button, ButtonVariant, Divider, Expand, FixedSize, FormLayout, HStack, IconButton, Segment,
    SegmentedControl, Spacer, SpinBox, Switcher, TextWidget, Toggle, VStack,
};

use crate::backup::{BackupSettingsViewModel, is_destination_available};
use crate::models::{BackupPolicy, RetentionMode, uid_is_usable};
use crate::settings::field_label;
use crate::settings::search::{PageIndex, Setting};

type Get = Rc<dyn Fn() -> BackupPolicy>;
type Set = Rc<dyn Fn(BackupPolicy)>;

/// The general (app-wide default) backup policy pane — a single `FormLayout`,
/// always editable. The caller wraps it in `pane_frame`.
pub(in crate::settings) fn general_pane(
    ctx: &mut BuildContext,
    page: &PageIndex,
    vm: &BackupSettingsViewModel,
) -> impl Widget {
    // What the page holds, said before any of it is built. The folder's path and
    // what it holds are not recorded: they are the machine's, not the page's.
    let location = page.group(tr!(settings_backup_default_location()));
    let reveal = location.action(tr!(settings_backup_reveal_root()));
    let measuring = location.note(tr!(settings_backup_usage_measuring()));
    let empty = location.note(tr!(settings_backup_usage_empty()));
    let get: Get = {
        let vm = vm.clone();
        Rc::new(move || vm.general())
    };
    let set: Set = {
        let vm = vm.clone();
        Rc::new(move |p| vm.set_general(p))
    };
    let always_on = Signal::new(true);
    // Measure the app's backup root now: this pane is the one place a writer can
    // find out where their history lives and how much of it there is, now that it
    // no longer piles up visibly beside the project.
    vm.refresh_root_usage(ctx.app_state::<AsyncRuntimeHandle>().cloned());
    add_policy_rows(
        FormLayout::new()
            .label(tr!(settings_page_backup()))
            .label_gap(16.0)
            .row_spacing(14.0)
            .full_width(location.header())
            .full_width(DefaultLocationRow::new(vm, reveal, measuring, empty)),
        ctx,
        page,
        get,
        set,
        always_on,
    )
}

/// "Default location" row: the resolved path, what it currently holds, and a way
/// to open it in the file manager.
///
/// The Reveal button is the deliberate replacement for the one real advantage the
/// old beside-the-project default had — a writer looking for their work *outside*
/// the app could always find it. Keep it prominent.
///
/// A widget rather than a plain builder because the usage summary is a **translated
/// string with runtime arguments**: `tr!(key(count = …))` resolves eagerly, so the
/// only way to keep it correct as the measurement lands is to rebuild the label.
/// Same shape, and same reason, as `statusbar::WordCountIndicator`.
///
/// Its fixed texts are recorded by [`general_pane`] and handed over: this
/// widget builds again, and a build records nothing.
struct DefaultLocationRow {
    root: String,
    usage: Signal<Option<crate::backup_paths::RootUsage>>,
    /// The Reveal button.
    reveal: Setting,
    /// The summary while the folder is being measured.
    measuring: LocalizedString,
    /// The summary when the folder holds nothing.
    empty: LocalizedString,
    root_child: Option<WidgetId>,
}

impl DefaultLocationRow {
    fn new(
        vm: &BackupSettingsViewModel,
        reveal: Setting,
        measuring: LocalizedString,
        empty: LocalizedString,
    ) -> Self {
        Self {
            root: crate::backup_paths::backup_root_string(),
            usage: vm.root_usage(),
            reveal,
            measuring,
            empty,
            root_child: None,
        }
    }
}

impl std::fmt::Debug for DefaultLocationRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DefaultLocationRow").finish()
    }
}

impl Widget for DefaultLocationRow {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let sid = ctx.self_id();
        let reg = ctx.binding_registry();
        self.usage.bind_to(sid, reg, BindingLevel::Rebuild);

        let summary = match self.usage.get() {
            None => self.measuring.clone(),
            Some(u) if u.count == 0 => self.empty.clone(),
            // Says how far back the cover reaches, not just how much disk it
            // costs. Most writers open these surfaces two or three times a year;
            // between those times, a sentence that answers "am I covered, and
            // since when" is most of what the feature is worth to them.
            Some(u) if u.oldest.is_empty() => tr!(settings_backup_usage(
                count = u.count as i64,
                size = crate::backup_paths::human_bytes(u.bytes)
            )),
            Some(u) => tr!(settings_backup_usage_since(
                count = u.count as i64,
                size = crate::backup_paths::human_bytes(u.bytes),
                oldest = u.oldest.clone()
            )),
        };
        let reveal_target = self.root.clone();
        let reveal = self.reveal.control(
            Button::new(self.reveal.text())
                .variant(ButtonVariant::Ghost)
                .on_activate_fn(move |_c| {
                    // Made at launch, but a writer can delete it between
                    // then and now, and a button that names a folder must
                    // open one. Idempotent either way.
                    crate::backup_paths::ensure_backup_root();
                    crate::backup::BackupsListViewModel::reveal_folder(&reveal_target)
                }),
        );
        let id = teksu!(ctx => VStack {
                spacing: 6.0
                TextWidget(lit!(self.root.clone())) {
                    color: TextRole::Secondary
                    single_line
                }
                HStack {
                    spacing: 12.0
                    TextWidget(summary) {
                        color: TextRole::Secondary
                    }
                    Spacer
                    // Built above: a button wrapped in its search anchor is an
                    // expression, not an element.
                    #{ reveal }
                }
            }
        );
        self.root_child = Some(id);
        vec![id]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root_child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }
}

/// The per-project override pane. A "use general settings" toggle sits above the
/// same control set; when it is on, the controls are **disabled (not hidden)** and
/// display the inherited values. Toggling it off writes an override keyed by uid.
pub(in crate::settings) fn work_backup_pane(
    ctx: &mut BuildContext,
    page: &PageIndex,
    vm: &BackupSettingsViewModel,
    uid: String,
    path: String,
    title: String,
    work_id: Option<u64>,
) -> impl Widget {
    // What the page holds, said before any of it is built. The date of the last
    // backup is not recorded: it changes with every backup.
    let none_hint = page.note(tr!(settings_backup_none_hint()));
    let never = page.note(tr!(settings_backup_last_never()));
    let inherit_setting = page.setting(tr!(settings_backup_inherit()));
    let open_list_action = page.action(tr!(settings_backup_open_list()));

    let usable = uid_is_usable(&uid);
    let has_override = vm.has_override(&uid);
    // `inherit == true` ⇒ no override (use general). Toggling writes/clears it.
    let inherit = Signal::new(!has_override);
    {
        let vm = vm.clone();
        let uid = uid.clone();
        let path = path.clone();
        let title = title.clone();
        ctx.effect(&inherit, move |inherited| {
            // Never key an override by an unusable (empty) uid.
            if !usable {
                return;
            }
            if *inherited {
                vm.clear_override(&uid);
            } else if !vm.has_override(&uid) {
                // Seed the new override from the currently-effective policy.
                let seed = vm.effective_for(&uid);
                vm.set_override(&uid, &path, &title, seed);
            }
        });
    }

    // `enabled == !inherit`: the controls are live only when overriding. A plain
    // mutable signal (not derived) so it drives every control's `.enabled(..)`.
    let enabled = Signal::new(has_override && usable);
    {
        let enabled = enabled.clone();
        ctx.effect(&inherit, move |inherited| {
            enabled.set(!*inherited && usable)
        });
    }

    let get: Get = {
        let vm = vm.clone();
        let uid = uid.clone();
        Rc::new(move || vm.effective_for(&uid))
    };
    let set: Set = {
        let vm = vm.clone();
        let uid = uid.clone();
        let path = path.clone();
        let title = title.clone();
        Rc::new(move |p| {
            if uid_is_usable(&uid) {
                vm.set_override(&uid, &path, &title, p);
            }
        })
    };

    // "Last backup" indicator / no-backups hint (computed when the pane opens).
    let status = {
        let last = vm.last_backup_label(&uid);
        let off = vm.effective_for(&uid).is_effectively_off();
        match (last, off) {
            (_, true) => none_hint,
            (Some(dt), _) => tr!(settings_backup_last(date = dt)),
            (None, _) => never,
        }
    };

    let open_list = {
        let vm = vm.clone();
        let uid = uid.clone();
        let path = path.clone();
        Button::new(open_list_action.text()).on_activate_fn(move |c| {
            let dirs = vm.effective_for(&uid).destinations;
            let (uid, path) = (uid.clone(), path.clone());
            c.present_modal(
                teksilo::core::modal::ModalRequest::deferred(move |t| {
                    t.add(crate::backup::list_panel::BackupsListPanel::new(
                        uid.clone(),
                        path.clone(),
                        dirs.clone(),
                        work_id,
                    ))
                })
                .presentation(teksilo::core::modal::ModalPresentation::InTree)
                .title(tr!(backups_title()))
                .size(700, 540)
                .close_behavior(teksilo::core::modal::ModalCloseBehavior::EscapeOrClickOutside),
            );
        })
    };

    // One FormLayout: status + the (always-enabled) inherit toggle, then the same
    // control rows as the general pane — each gated on `enabled` — then the button.
    let form = FormLayout::new()
        .label(tr!(settings_page_work_backup()))
        .label_gap(16.0)
        .row_spacing(14.0)
        .full_width(
            TextWidget::new(status)
                .style(TextStyleRole::Small)
                .color(TextRole::Secondary),
        )
        .line(
            inherit_setting.label(),
            inherit_setting.control(Toggle::new(inherit).labelled_externally()),
        )
        .full_width(Divider::new());
    add_policy_rows(form, ctx, page, get, set, enabled)
        .full_width(Divider::new())
        .full_width(open_list_action.control(open_list))
}

/// Append the shared policy controls (triggers, destinations, retention, dedup) to
/// `form`, each wired to read-modify-write the policy via `set` and gated on
/// `enabled` (always `true` for the general pane). Kept as one FormLayout — no
/// nested forms — so every row shares the pane's label column and full width.
///
/// Its texts are recorded into `page`, the page it is added to.
fn add_policy_rows(
    form: FormLayout,
    ctx: &mut BuildContext,
    page: &PageIndex,
    get: Get,
    set: Set,
    enabled: Signal<bool>,
) -> FormLayout {
    let p0 = get();

    // What the rows hold, said before any of them is built.
    let triggers = page.group(tr!(settings_backup_triggers()));
    let on_close_s = triggers.setting(tr!(settings_backup_on_close()));
    let on_open_s = triggers.setting(tr!(settings_backup_on_open()));
    let periodic_s = triggers.setting(tr!(settings_backup_periodic()));
    let interval_s = triggers.setting(tr!(settings_backup_interval_length()));
    let destinations = page.group(tr!(settings_backup_destinations()));
    let dest_texts = DestinationTexts {
        add: destinations.action(tr!(settings_backup_dest_add())),
        refresh: destinations.action(tr!(settings_backup_dest_refresh())),
        none: destinations.note(tr!(settings_backup_dest_none())),
        remove: destinations.note(tr!(settings_backup_dest_remove())),
    };
    let retention = page.group(tr!(settings_backup_retention()));
    // The tiered-or-keep-N choice has no label of its own: the heading above it
    // is its label. Recorded as a setting of the page by that same text, so the
    // two are one row in the results, and its values and its tooltips are
    // recorded against it. So are the labels of the counts below it, which only
    // one of its two values shows: a search for one lands on the choice that
    // brings it up.
    let mode_s = page.setting(retention.text());
    let gfs_hourly = mode_s.note(tr!(settings_backup_gfs_hourly()));
    let gfs_daily = mode_s.note(tr!(settings_backup_gfs_daily()));
    let gfs_weekly = mode_s.note(tr!(settings_backup_gfs_weekly()));
    let gfs_monthly = mode_s.note(tr!(settings_backup_gfs_monthly()));
    let keep_n_label = mode_s.note(tr!(settings_backup_keep_n()));
    let min_keep_s = retention.setting(tr!(settings_backup_min_keep()));
    let dedup_s = retention.setting(tr!(settings_backup_dedup()));

    // ── Triggers ──
    let on_close = bool_field(ctx, &get, &set, p0.on_close, |p, v| p.on_close = v);
    let on_open = bool_field(ctx, &get, &set, p0.on_open, |p, v| p.on_open = v);
    let interval_on = bool_field(ctx, &get, &set, p0.interval_enabled, |p, v| {
        p.interval_enabled = v
    });
    let interval_hours = int_field(ctx, &get, &set, p0.interval_hours as i64, |p, v| {
        p.interval_hours = v.clamp(1, 168) as u32
    });

    // ── Retention ──
    let retention_mode = Signal::new(match p0.retention_mode {
        RetentionMode::Tiered => 0usize,
        RetentionMode::KeepLastN => 1usize,
    });
    {
        let get = get.clone();
        let set = set.clone();
        ctx.effect(&retention_mode, move |m| {
            let mut p = get();
            p.retention_mode = if *m == 1 {
                RetentionMode::KeepLastN
            } else {
                RetentionMode::Tiered
            };
            set(p);
        });
    }
    // The tiered-vs-keep-N explanation, shown as a rich tooltip on each segment
    // (short summary + a "more" disclosure) so the choice is self-documenting.
    // The summary is the segment's own name, so it is recorded once, as the value.
    let tiered = mode_s.choice(tr!(settings_backup_retention_tiered()));
    let keep_last = mode_s.choice(tr!(settings_backup_retention_keep_n()));
    let more = mode_s.note(tr!(settings_backup_retention_tip_more()));
    let tiered_tip =
        TooltipContent::new("backup-retention-tiered", tiered.clone()).with_more(more.clone());
    let keepn_tip =
        TooltipContent::new("backup-retention-keepn", keep_last.clone()).with_more(more);
    let mode_control = SegmentedControl::indexed(retention_mode.clone())
        .segment(Segment::new(tiered).rich_tooltip_content(tiered_tip))
        .segment(Segment::new(keep_last).rich_tooltip_content(keepn_tip))
        .enabled(enabled.clone());

    let keep_n = int_field(ctx, &get, &set, p0.keep_last_n as i64, |p, v| {
        p.keep_last_n = v.max(1) as u32
    });
    let gfs_h = int_field(ctx, &get, &set, p0.gfs_hourly as i64, |p, v| {
        p.gfs_hourly = v.max(0) as u32
    });
    let gfs_d = int_field(ctx, &get, &set, p0.gfs_daily as i64, |p, v| {
        p.gfs_daily = v.max(0) as u32
    });
    let gfs_w = int_field(ctx, &get, &set, p0.gfs_weekly as i64, |p, v| {
        p.gfs_weekly = v.max(0) as u32
    });
    let gfs_m = int_field(ctx, &get, &set, p0.gfs_monthly as i64, |p, v| {
        p.gfs_monthly = v.max(0) as u32
    });
    // T1-1: floor of 1, matching `keep_last_n` — a policy must never be able to
    // express "keep zero backups" through the UI (defence in depth; the actual
    // floor is now enforced unconditionally in `skrib_format::retention`).
    let min_keep = int_field(ctx, &get, &set, p0.min_keep as i64, |p, v| {
        p.min_keep = v.max(1) as u32
    });

    // Keep-N vs GFS params, switched on the selected mode. Nested `FormLayout`
    // (not hand-rolled HStacks): label column auto-sizes from the text, and the
    // spin cells stay left-aligned — a plain `.line()` on the *outer* form would
    // collapse under the Switcher's hug-width proposal, but a nested form
    // measures its own labels and is fine.
    let gfs = FormLayout::new()
        .label_gap(12.0)
        .row_spacing(8.0)
        .line(field_label(gfs_hourly), spin_cell(gfs_h, 0, 168, &enabled))
        .line(field_label(gfs_daily), spin_cell(gfs_d, 0, 60, &enabled))
        .line(field_label(gfs_weekly), spin_cell(gfs_w, 0, 52, &enabled))
        .line(field_label(gfs_monthly), spin_cell(gfs_m, 0, 120, &enabled));
    let keepn = FormLayout::new().label_gap(12.0).row_spacing(8.0).line(
        field_label(keep_n_label),
        spin_cell(keep_n, 1, 999, &enabled),
    );
    let retention_params = Switcher::new(retention_mode.map(|m| *m))
        .child(gfs)
        .child(keepn);

    // ── Dedup ──
    let dedup = bool_field(ctx, &get, &set, p0.skip_if_unchanged, |p, v| {
        p.skip_if_unchanged = v
    });

    form
        // Triggers
        .full_width(triggers.header_with(|header| {
            crate::widgets::tip::RichTip::new(
                triggers.concept(crate::tooltip_registry::CONCEPT_BACKUP),
                header,
            )
        }))
        .line(
            on_close_s.label(),
            on_close_s.control(
                Toggle::new(on_close)
                    .labelled_externally()
                    .enabled(enabled.clone()),
            ),
        )
        .line(
            on_open_s.label(),
            on_open_s.control(
                Toggle::new(on_open)
                    .labelled_externally()
                    .enabled(enabled.clone()),
            ),
        )
        // The interval trigger, then its length: two lines of the one label column.
        // The switch used to be the spin box's row label, which read as one phrase
        // to the eye, put the switch on the other side from every other one in the
        // window, and named the spin box after the switch.
        .line(
            periodic_s.label(),
            periodic_s.control(
                Toggle::new(interval_on)
                    .labelled_externally()
                    .enabled(enabled.clone()),
            ),
        )
        .line(
            interval_s.label(),
            interval_s.control(
                FixedSize::new().width(120.0).child(
                    SpinBox::new(interval_hours, 1i64, 168)
                        .suffix(" h")
                        .enabled(enabled.clone()),
                ),
            ),
        )
        // Destinations
        .full_width(destinations.header())
        .full_width(DestinationsEditor::new(
            get.clone(),
            set.clone(),
            enabled.clone(),
            dest_texts,
        ))
        // Retention
        .full_width(retention.header())
        .full_width(mode_s.control(mode_control))
        .full_width(retention_params)
        .line(
            min_keep_s.label(),
            min_keep_s.control(spin_cell(min_keep, 1, 99, &enabled)),
        )
        .line(
            dedup_s.label(),
            dedup_s.control(Toggle::new(dedup).labelled_externally().enabled(enabled)),
        )
}

/// Fixed-width spin cell used as the field half of a `FormLayout::line`.
fn spin_cell(value: Signal<i64>, min: i64, max: i64, enabled: &Signal<bool>) -> impl Widget {
    FixedSize::new()
        .width(120.0)
        .child(SpinBox::new(value, min, max).enabled(enabled.clone()))
}

/// A bool field mirrored into a signal that writes back through `set`.
fn bool_field(
    ctx: &mut BuildContext,
    get: &Get,
    set: &Set,
    initial: bool,
    apply: fn(&mut BackupPolicy, bool),
) -> Signal<bool> {
    let sig = Signal::new(initial);
    let get = get.clone();
    let set = set.clone();
    ctx.effect(&sig, move |v| {
        let mut p = get();
        apply(&mut p, *v);
        set(p);
    });
    sig
}

/// An integer field mirrored into a signal that writes back through `set`.
fn int_field(
    ctx: &mut BuildContext,
    get: &Get,
    set: &Set,
    initial: i64,
    apply: fn(&mut BackupPolicy, i64),
) -> Signal<i64> {
    let sig = Signal::new(initial);
    let get = get.clone();
    let set = set.clone();
    ctx.effect(&sig, move |v| {
        let mut p = get();
        apply(&mut p, *v);
        set(p);
    });
    sig
}

// ── Destinations editor ──────────────────────────────────────────────────────

/// A reactive list of destination folders with per-row availability badges,
/// Remove, an "Add folder…" picker, and a "Refresh" availability re-check. Its
/// buttons honour `enabled` so it dims with the rest in the inherited pane.
///
/// **T2-3.** `is_destination_available` is a blocking `fs::metadata` call, so it
/// must never run inline in `build()` — an unplugged/unmounted or hung network
/// destination would stall the whole settings pane on every rebuild. Instead the
/// badges are driven from `availability` (a cache filled off-thread via the
/// main-thread async executor) and `build()` only ever reads that cache; a
/// change to the destination *set* kicks one background re-check (guarded by
/// `last_checked` so the rebuild the check's own completion triggers doesn't
/// re-spawn another one).
struct DestinationsEditor {
    get: Get,
    set: Set,
    enabled: Signal<bool>,
    /// Its fixed texts, recorded by the page function: this widget builds again
    /// on every change, and a build records nothing.
    texts: DestinationTexts,
    /// Bumped on add/remove/refresh/availability-landed so the row list rebuilds.
    epoch: Signal<u64>,
    /// Last-known availability per destination path. `None` (missing key) means
    /// "not checked yet" — rendered as a neutral badge rather than guessing.
    availability: Rc<RefCell<HashMap<String, bool>>>,
    /// The destination set the last background check was kicked off for, so an
    /// unchanged rebuild (e.g. the one the check's own completion causes) does
    /// not spawn a redundant check.
    last_checked: Rc<RefCell<Option<Vec<String>>>>,
    /// The main-thread async executor, fetched once from `app_state`. `None`
    /// only if `install_async()` was somehow not called at startup — falls back
    /// to a synchronous (but still off the hot `build()` common path once
    /// cached) check rather than leaving every badge unknown forever.
    async_rt: Option<AsyncRuntimeHandle>,
    root_child: Option<WidgetId>,
}

/// The fixed texts of [`DestinationsEditor`]. The folders it lists are the
/// writer's and are not recorded.
struct DestinationTexts {
    /// The "Add folder…" button, also the folder picker's title.
    add: Setting,
    /// The "Refresh" button.
    refresh: Setting,
    /// The line shown when no folder is set.
    none: LocalizedString,
    /// Each folder's remove button's tooltip.
    remove: LocalizedString,
}

impl DestinationsEditor {
    fn new(get: Get, set: Set, enabled: Signal<bool>, texts: DestinationTexts) -> Self {
        Self {
            get,
            set,
            enabled,
            texts,
            epoch: Signal::new(0),
            availability: Rc::new(RefCell::new(HashMap::new())),
            last_checked: Rc::new(RefCell::new(None)),
            async_rt: None,
            root_child: None,
        }
    }

    /// Kick a background availability re-check for `dests` unless that exact
    /// set was already the target of the last check.
    fn refresh_availability(&self, dests: Vec<String>) {
        if self.last_checked.borrow().as_ref() == Some(&dests) {
            return;
        }
        *self.last_checked.borrow_mut() = Some(dests.clone());
        let availability = self.availability.clone();
        let epoch = self.epoch.clone();
        match &self.async_rt {
            Some(rt) => {
                rt.spawn_local(async move {
                    let checked = spawn_blocking(move || {
                        dests
                            .into_iter()
                            .map(|d| {
                                let ok = is_destination_available(&d);
                                (d, ok)
                            })
                            .collect::<Vec<_>>()
                    })
                    .await
                    .unwrap_or_default();
                    {
                        let mut map = availability.borrow_mut();
                        map.clear();
                        map.extend(checked);
                    }
                    epoch.set(epoch.get().wrapping_add(1));
                })
                .detach();
            }
            None => {
                let mut map = availability.borrow_mut();
                map.clear();
                for d in &dests {
                    map.insert(d.clone(), is_destination_available(d));
                }
            }
        }
    }
}

impl std::fmt::Debug for DestinationsEditor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DestinationsEditor").finish()
    }
}

impl Widget for DestinationsEditor {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        self.epoch.bind_to(
            ctx.self_id(),
            ctx.binding_registry(),
            teksilo::core::BindingLevel::Rebuild,
        );
        if self.async_rt.is_none() {
            self.async_rt = ctx.app_state::<AsyncRuntimeHandle>().cloned();
        }

        let dests = (self.get)().destinations;
        // T2-3: kick (or skip, if unchanged since the last check) a background
        // availability re-check rather than calling `is_destination_available`
        // inline below for every row on every rebuild.
        self.refresh_availability(dests.clone());

        let mut col = VStack::new().spacing(6.0);

        if dests.is_empty() {
            col = col.child(
                TextWidget::new(self.texts.none.clone())
                    .style(TextStyleRole::Small)
                    .color(TextRole::Secondary),
            );
        }
        for (i, d) in dests.iter().enumerate() {
            // `None` (not checked yet) renders as a neutral badge rather than
            // guessing available/unavailable.
            let badge = match self.availability.borrow().get(d) {
                Some(true) => TextWidget::new(lit!("✓".to_string())).color(TextRole::Success),
                Some(false) => TextWidget::new(lit!("✗".to_string())).color(TextRole::Error),
                None => TextWidget::new(lit!("…".to_string())).color(TextRole::Secondary),
            };
            let get = self.get.clone();
            let set = self.set.clone();
            let epoch = self.epoch.clone();
            let idx = i;
            let row = HStack::new()
                .spacing(8.0)
                .child(FixedSize::new().width(16.0).child(badge))
                .child(
                    Expand::horizontal().child(
                        TextWidget::new(lit!(d.clone()))
                            .style(TextStyleRole::Small)
                            .single_line(),
                    ),
                )
                .child(
                    IconButton::clear()
                        .tooltip(self.texts.remove.clone())
                        .enabled(self.enabled.clone())
                        .on_activate_fn(move |_c| {
                            let mut p = get();
                            if idx < p.destinations.len() {
                                p.destinations.remove(idx);
                            }
                            set(p);
                            let e = &epoch;
                            e.set(e.get().wrapping_add(1));
                        }),
                );
            col = col.child(row);
        }

        // Add + Refresh buttons.
        let add = {
            let get = self.get.clone();
            let set = self.set.clone();
            let epoch = self.epoch.clone();
            let title = self.texts.add.text();
            Button::new(self.texts.add.text())
                .enabled(self.enabled.clone())
                .on_activate_fn(move |c| {
                    let get = get.clone();
                    let set = set.clone();
                    let epoch = epoch.clone();
                    let req = crate::models::dialog_start_in(
                        c,
                        crate::models::FolderPurpose::BackupDestination,
                        FileDialogRequest::pick_folder().title(title.clone()),
                    );
                    let _ = c.pick_folder(req, move |res, _c| {
                        if let FileDialogResult::Folder(Some(path)) = res {
                            crate::models::remember_dialog_dir(
                                _c,
                                crate::models::FolderPurpose::BackupDestination,
                                &path,
                            );
                            let p_str = path.to_string_lossy().into_owned();
                            let mut p = get();
                            if !p.destinations.contains(&p_str) {
                                p.destinations.push(p_str);
                            }
                            set(p);
                            let e = &epoch;
                            e.set(e.get().wrapping_add(1));
                        }
                    });
                })
        };
        let refresh = {
            let epoch = self.epoch.clone();
            let last_checked = self.last_checked.clone();
            Button::new(self.texts.refresh.text())
                .variant(ButtonVariant::Plain)
                .enabled(self.enabled.clone())
                .on_activate_fn(move |_c| {
                    // Force a re-check even if the destination set itself
                    // hasn't changed (e.g. a drive was just plugged in).
                    *last_checked.borrow_mut() = None;
                    let e = &epoch;
                    e.set(e.get().wrapping_add(1));
                })
        };
        col = col.child(
            HStack::new()
                .spacing(8.0)
                .child(self.texts.add.control(add))
                .child(self.texts.refresh.control(refresh)),
        );

        let id = ctx.add(col);
        self.root_child = Some(id);
        vec![id]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root_child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup_paths::RootUsage;
    use teksilo::core::widget_tree::WidgetTree;

    fn row_with(usage: Option<RootUsage>) -> DefaultLocationRow {
        let page = PageIndex::detached(crate::settings::Pane::Backup);
        DefaultLocationRow {
            root: "/data/backups".to_string(),
            usage: Signal::new(usage),
            reveal: page.action(tr!(settings_backup_reveal_root())),
            measuring: tr!(settings_backup_usage_measuring()),
            empty: tr!(settings_backup_usage_empty()),
            root_child: None,
        }
    }

    /// The row lays out in all three states — measuring, empty, and populated.
    ///
    /// The populated case is the one worth pinning: its label goes through
    /// `tr!(key(count = …, size = …))`, and a Fluent key whose arguments do not
    /// match its selector resolves to an error placeholder rather than failing to
    /// compile, so only building it proves the plural form is actually wired.
    #[test]
    fn the_default_location_row_lays_out_in_every_usage_state() {
        for usage in [
            None,
            Some(RootUsage::default()),
            // One backup, and no date resolvable from it — the row must still
            // say something rather than "oldest ".
            Some(RootUsage {
                count: 1,
                bytes: 900,
                oldest: String::new(),
            }),
            Some(RootUsage {
                count: 47,
                bytes: 327_000_000,
                oldest: "2026-03-14".to_string(),
            }),
        ] {
            let mut tree = WidgetTree::new();
            let id = tree.add_boxed(Box::new(row_with(usage.clone())));
            tree.layout(SizeProposal::exact(520.0, 200.0));
            assert!(
                tree.bounds(id).width > 0.0,
                "the default-location row laid out to zero width for {usage:?}",
            );
        }
    }
}
