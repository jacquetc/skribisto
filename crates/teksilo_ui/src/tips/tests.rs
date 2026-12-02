// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The view-model's behaviour, and the guards that keep the catalogue honest.
//!
//! The second half is the more important one. A tip is a sentence about the
//! application that nothing compiles: a renamed menu row, a command that lost
//! its id, a help page that was merged into another all leave the tip standing
//! and wrong. Each of those has a test here.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use teksilo::core::event::{Key, Modifiers};
use teksilo::core::shortcut::KeyStroke;
use teksilo::i18n::LocalizedString;
use teksilo::prelude::*;

use super::catalogue::{self, FollowUp, Keys, TipFacts};
use super::tips_vm::TipsViewModel;
use crate::models::tips_file::TipsService;
use crate::test_support::{temp_settings_store, with_real_messages, with_shipped_messages};

const DWELL: Duration = Duration::from_secs(60);
const DELAY: Duration = Duration::from_secs(8);

/// A chord for every command the catalogue names one of.
fn all_keys() -> Keys {
    Keys::from_bindings(
        catalogue::shortcut_commands()
            .into_iter()
            .map(|id| (id, KeyStroke::new(Key::F9, Modifiers::NONE))),
    )
}

/// A view-model with a store, every chord bound, and a fresh settings file.
fn vm() -> (TipsViewModel, teksilo::settings::SettingsStore) {
    let vm = TipsViewModel::with_timing(TipsService::in_memory_default(), DWELL, DELAY);
    let settings = temp_settings_store();
    vm.attach(all_keys(), settings.clone());
    (vm, settings)
}

fn silent(_: String) {}

fn shown(vm: &TipsViewModel) -> Option<&'static str> {
    vm.current().get().map(|s| s.key)
}

fn first_key() -> &'static str {
    catalogue::builtin_tips()[0].key
}

// ── The view-model ──────────────────────────────────────────────────────────

#[test]
fn nothing_is_shown_until_a_project_has_opened() {
    let (vm, _s) = vm();
    assert_eq!(vm.poll(Instant::now(), silent), None);
    assert_eq!(shown(&vm), None);
    assert!(!vm.visible().get());
    assert_eq!(vm.text().get(), "");
}

#[test]
fn the_startup_tip_waits_and_then_appears_and_is_said_once() {
    let (vm, _s) = vm();
    let t0 = Instant::now();
    vm.start_if_due(t0);
    assert_eq!(shown(&vm), None, "not in the instant the project opens");
    assert_eq!(
        vm.poll(t0 + Duration::from_secs(1), silent),
        Some(t0 + DELAY)
    );
    assert_eq!(shown(&vm), None);

    let mut heard = Vec::new();
    let next = vm.poll(t0 + DELAY, |text| heard.push(text));
    assert_eq!(shown(&vm), Some(first_key()));
    assert!(vm.visible().get());
    assert_eq!(
        next,
        Some(t0 + DELAY + DWELL),
        "wake when it is due to leave"
    );
    assert_eq!(heard.len(), 1);

    // Another window looking at the same clock a moment later says nothing.
    vm.poll(t0 + DELAY + Duration::from_secs(1), |text| heard.push(text));
    assert_eq!(heard.len(), 1);
}

#[test]
fn a_launch_shows_one_startup_tip_however_many_projects_open() {
    let (vm, _s) = vm();
    let t0 = Instant::now();
    vm.start_if_due(t0);
    vm.poll(t0 + DELAY, silent);
    vm.hide();
    // A second window, or a second project in the same one.
    vm.start_if_due(t0 + Duration::from_secs(120));
    assert_eq!(vm.poll(t0 + Duration::from_secs(600), silent), None);
    assert_eq!(shown(&vm), None);
}

#[test]
fn with_the_setting_off_no_startup_tip_comes_even_if_it_is_turned_on_later() {
    let (vm, settings) = vm();
    let enabled = settings.signal(crate::SHOW_TIPS_KEY, crate::SHOW_TIPS_DEFAULT);
    enabled.set(false);
    let t0 = Instant::now();
    vm.start_if_due(t0);
    enabled.set(true);
    vm.start_if_due(t0 + Duration::from_secs(1));
    assert_eq!(vm.poll(t0 + Duration::from_secs(600), silent), None);
    assert_eq!(shown(&vm), None, "the setting says at startup");
}

#[test]
fn a_project_opened_before_any_status_bar_exists_leaves_the_tip_for_later() {
    // No view has lent a settings store: nothing could draw a tip, so the
    // launch's one chance must not be spent.
    let vm = TipsViewModel::with_timing(TipsService::in_memory_default(), DWELL, DELAY);
    let t0 = Instant::now();
    vm.start_if_due(t0);
    vm.attach(all_keys(), temp_settings_store());
    vm.start_if_due(t0);
    vm.poll(t0 + DELAY, silent);
    assert_eq!(shown(&vm), Some(first_key()));
}

#[test]
fn a_tip_leaves_by_itself_when_its_time_is_up() {
    let (vm, _s) = vm();
    let t0 = Instant::now();
    vm.show_another(t0, silent);
    assert!(vm.visible().get());
    assert_eq!(
        vm.poll(t0 + Duration::from_secs(59), silent),
        Some(t0 + DWELL)
    );
    assert_eq!(vm.poll(t0 + DWELL, silent), None);
    assert_eq!(shown(&vm), None);
    assert!(!vm.visible().get());
    assert_eq!(vm.text().get(), "");
}

#[test]
fn a_tip_being_looked_at_does_not_run_out() {
    let (vm, _s) = vm();
    let hold = vm.hold();
    let t0 = Instant::now();
    vm.show_another(t0, silent);
    // Ten seconds in, the pointer comes to rest on it.
    vm.poll(t0 + Duration::from_secs(10), silent);
    hold.set(true);
    assert_eq!(vm.poll(t0 + Duration::from_secs(10), silent), None);
    assert_eq!(vm.poll(t0 + Duration::from_secs(900), silent), None);
    assert!(vm.visible().get(), "still there a quarter of an hour later");
    // It leaves: fifty seconds remain, from now.
    vm.poll(t0 + Duration::from_secs(900), silent);
    hold.set(false);
    assert_eq!(
        vm.poll(t0 + Duration::from_secs(900), silent),
        Some(t0 + Duration::from_secs(950))
    );
}

#[test]
fn a_view_that_goes_away_while_holding_the_tip_does_not_hold_it_for_good() {
    let (vm, _s) = vm();
    let t0 = Instant::now();
    vm.show_another(t0, silent);
    {
        let hold = vm.hold();
        hold.set(true);
        assert_eq!(vm.poll(t0 + Duration::from_secs(5), silent), None);
        // The window closes with the pointer on the tip.
    }
    assert!(vm.poll(t0 + Duration::from_secs(6), silent).is_some());
    assert_eq!(vm.poll(t0 + Duration::from_secs(600), silent), None);
    assert!(!vm.visible().get());
}

#[test]
fn next_shows_a_different_tip_with_its_full_time_and_says_it() {
    let (vm, _s) = vm();
    let t0 = Instant::now();
    vm.show_another(t0, silent);
    let first = vm.current().get().expect("a tip");
    let mut heard = Vec::new();
    vm.show_another(t0 + Duration::from_secs(50), |text| heard.push(text));
    let second = vm.current().get().expect("another tip");
    assert_ne!(second.key, first.key);
    assert_eq!(second.seq, first.seq + 1);
    assert_eq!(heard.len(), 1);
    assert_eq!(
        vm.poll(t0 + Duration::from_secs(50), silent),
        Some(t0 + Duration::from_secs(50) + DWELL),
        "a minute from when it appeared, not from the first tip"
    );
}

#[test]
fn tips_already_shown_are_remembered_across_launches() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("tips.toml");
    let first = {
        let vm = TipsViewModel::new(TipsService::open_at(path.clone()).expect("open"));
        vm.attach(all_keys(), temp_settings_store());
        vm.show_another(Instant::now(), silent);
        shown(&vm).expect("a tip")
    };
    // The next launch.
    let vm = TipsViewModel::new(TipsService::open_at(path).expect("reopen"));
    vm.attach(all_keys(), temp_settings_store());
    vm.show_another(Instant::now(), silent);
    let second = shown(&vm).expect("a tip");
    assert_ne!(second, first);
    assert_eq!(second, catalogue::builtin_tips()[1].key);
}

#[test]
fn asking_for_a_tip_overtakes_a_startup_tip_still_waiting() {
    let (vm, _s) = vm();
    let t0 = Instant::now();
    vm.start_if_due(t0);
    vm.show_another(t0 + Duration::from_secs(2), silent);
    let asked = vm.current().get().expect("the tip asked for");
    // The moment the startup tip would have appeared: no second one arrives.
    vm.poll(t0 + DELAY, silent);
    assert_eq!(vm.current().get(), Some(asked));
}

#[test]
fn hiding_forgets_a_startup_tip_that_had_not_appeared_yet() {
    let (vm, _s) = vm();
    let t0 = Instant::now();
    vm.start_if_due(t0);
    vm.hide();
    assert_eq!(vm.poll(t0 + DELAY, silent), None);
    assert_eq!(shown(&vm), None);
}

#[test]
fn a_tip_whose_command_has_no_key_is_passed_over() {
    let tips = catalogue::builtin_tips();
    let needs_a_key = tips
        .iter()
        .find(|t| !t.shortcuts.is_empty())
        .expect("some tip names a chord");
    let vm = TipsViewModel::with_timing(TipsService::in_memory_default(), DWELL, DELAY);
    // Every chord unbound, as a writer who cleared them all would have it.
    vm.attach(Keys::default(), temp_settings_store());
    let now = Instant::now();
    for _ in 0..tips.len() {
        vm.show_another(now, silent);
        let key = shown(&vm).expect("some tip needs no chord");
        assert_ne!(key, needs_a_key.key);
        let spec = catalogue::tip(key).expect("in the catalogue");
        assert!(spec.shortcuts.is_empty(), "{key} names a chord it cannot");
    }
}

#[test]
fn a_tip_whose_advice_was_already_followed_is_passed_over() {
    let (vm, settings) = vm();
    settings.signal(crate::AUTOSAVE_KEY, false).set(true);
    settings
        .signal(crate::USER_NAME_KEY, String::new())
        .set("Ada".to_string());
    let now = Instant::now();
    for _ in 0..catalogue::builtin_tips().len() {
        vm.show_another(now, silent);
        let key = shown(&vm).expect("a tip");
        assert_ne!(key, "autosave-off", "autosave is on");
        assert_ne!(key, "user-name", "a name is set");
    }
}

#[test]
fn a_rebound_key_reaches_a_tip_already_on_screen() {
    with_real_messages(|| {
        let vm = TipsViewModel::with_timing(TipsService::in_memory_default(), DWELL, DELAY);
        let settings = temp_settings_store();
        let palette = |key| {
            Keys::from_bindings([("app.command_palette", KeyStroke::new(key, Modifiers::NONE))])
        };
        vm.attach(palette(Key::F2), settings.clone());
        let now = Instant::now();
        while shown(&vm) != Some("command-palette") {
            vm.show_another(now, silent);
        }
        let before = vm.text().get();
        assert!(before.contains("F2"), "{before}");
        // Settings ▸ Keymap: the palette moves to F4 while the tip is showing.
        vm.attach(palette(Key::F4), settings);
        let after = vm.text().get();
        assert!(after.contains("F4") && !after.contains("F2"), "{after}");
    });
}

#[test]
fn the_show_me_flag_follows_the_tip() {
    let (vm, _s) = vm();
    let now = Instant::now();
    for _ in 0..catalogue::builtin_tips().len() {
        vm.show_another(now, silent);
        let key = shown(&vm).expect("a tip");
        let spec = catalogue::tip(key).expect("in the catalogue");
        assert_eq!(vm.has_follow_up().get(), spec.follow_up.is_some(), "{key}");
        assert_eq!(vm.follow_up(), spec.follow_up, "{key}");
    }
    vm.hide();
    assert!(!vm.has_follow_up().get());
    assert_eq!(vm.follow_up(), None);
}

// ── The catalogue ───────────────────────────────────────────────────────────

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every `.rs` file under `src/`, as one string each.
fn sources() -> Vec<String> {
    fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs")
                && let Ok(text) = std::fs::read_to_string(&path)
            {
                out.push(text);
            }
        }
    }
    let mut out = Vec::new();
    walk(&crate_dir().join("src"), &mut out);
    out
}

fn shipped_locales() -> Vec<&'static str> {
    crate::startup::app_locales()
        .iter()
        .map(|(tag, _)| *tag)
        .collect()
}

#[test]
fn every_tip_key_is_unique_and_plainly_spelled() {
    let mut seen = std::collections::BTreeSet::new();
    for tip in catalogue::builtin_tips() {
        assert!(seen.insert(tip.key), "tip key '{}' appears twice", tip.key);
        assert!(
            tip.key.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
            "tip key '{}' is persisted: lower-case letters and hyphens only",
            tip.key
        );
    }
}

#[test]
fn a_tip_names_exactly_the_chords_it_declares() {
    // `shortcuts` is what the view reads from the window. A chord the sentence
    // asks for and the list omits would never be found, and the tip never shown.
    for tip in catalogue::builtin_tips() {
        let declared = Keys::from_bindings(
            tip.shortcuts
                .iter()
                .map(|id| (*id, KeyStroke::new(Key::F9, Modifiers::NONE))),
        );
        assert!(
            (tip.text)(&declared).is_some(),
            "tip '{}' asks for a chord its `shortcuts` list does not name",
            tip.key
        );
        assert_eq!(
            (tip.text)(&Keys::default()).is_none(),
            !tip.shortcuts.is_empty(),
            "tip '{}' lists a command whose chord its sentence never uses",
            tip.key
        );
    }
}

#[test]
fn every_chord_a_tip_names_belongs_to_a_registered_command() {
    let sources = sources();
    for id in catalogue::shortcut_commands() {
        let needles = [
            format!("Shortcut::new(\"{id}\")"),
            // The panel commands and the formatting marks are registered from a
            // table, each row naming its id once.
            format!("intent: \"{id}\""),
            format!("\"{id}\","),
        ];
        assert!(
            sources
                .iter()
                .any(|text| needles.iter().any(|n| text.contains(n))),
            "no shortcut is registered under '{id}', which a tip names the chord of"
        );
    }
}

#[test]
fn every_show_me_leads_somewhere_that_exists() {
    let sources = sources();
    let pages = crate::settings::tree_spec(true, &[]);
    for tip in catalogue::builtin_tips() {
        match tip.follow_up {
            None => {}
            Some(FollowUp::Help(topic)) => assert!(
                crate::help::topic(topic).is_some(),
                "tip '{}' leads to help topic '{topic}', which does not exist",
                tip.key
            ),
            Some(FollowUp::Settings(pane)) => assert!(
                crate::settings::pane_is_placed(&pages, pane),
                "tip '{}' leads to a settings page the tree does not place",
                tip.key
            ),
            Some(FollowUp::Command(id)) => {
                let needles = [
                    format!("Action::new(\"{id}\")"),
                    format!("intent: \"{id}\""),
                ];
                assert!(
                    sources
                        .iter()
                        .any(|text| needles.iter().any(|n| text.contains(n))),
                    "tip '{}' leads to command '{id}', which nothing registers",
                    tip.key
                );
            }
        }
    }
}

/// The `tip-…` message ids in a locale's `tips.ftl`.
fn tip_messages(locale: &str) -> Vec<String> {
    let path = crate_dir().join("locales").join(locale).join("tips.ftl");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} could not be read: {e}", path.display()));
    text.lines()
        .filter_map(|line| line.split_once(" = "))
        .map(|(id, _)| id.to_string())
        .filter(|id| id.starts_with("tip-"))
        .collect()
}

#[test]
fn the_catalogue_and_the_messages_name_the_same_tips() {
    let in_catalogue: std::collections::BTreeSet<String> = catalogue::builtin_tips()
        .iter()
        .map(|t| format!("tip-{}", t.key))
        .collect();
    let in_file: std::collections::BTreeSet<String> = tip_messages(crate::help::SOURCE_LOCALE)
        .into_iter()
        .collect();
    assert_eq!(
        in_catalogue, in_file,
        "every tip has a `tip-<key>` message, and every such message is a tip"
    );
}

/// The longest a sentence may be, in any language, with its chords filled in.
/// Not a budget to write up to: the bar cuts what does not fit, and this only
/// catches a paragraph that was put where a sentence belongs.
const LONGEST_TIP: usize = 230;

#[test]
fn every_tip_reads_as_one_clean_sentence_in_every_language() {
    for locale in shipped_locales() {
        with_shipped_messages(locale, || {
            let keys = all_keys();
            for tip in catalogue::builtin_tips() {
                let text = (tip.text)(&keys)
                    .map(|s| s.resolve_now())
                    .unwrap_or_default();
                let id = format!("tip-{}", tip.key);
                assert!(
                    !text.is_empty() && text != id,
                    "{locale}: {id} has no message"
                );
                assert!(
                    !text.contains('{') && !text.contains('}'),
                    "{locale}: {id} left a placeholder unresolved: {text}"
                );
                assert!(
                    !text.contains('\u{2014}') && !text.contains('\u{2013}'),
                    "{locale}: {id} uses a dash as punctuation: {text}"
                );
                assert!(
                    !shows_a_mnemonic(&text),
                    "{locale}: {id} shows a menu mnemonic: {text}"
                );
                assert!(!text.contains('\n'), "{locale}: {id} is more than one line");
                let length = text.chars().count();
                assert!(
                    length <= LONGEST_TIP,
                    "{locale}: {id} is {length} characters, over {LONGEST_TIP}: {text}"
                );
            }
        });
    }
}

/// Whether an `&` in `text` is glued to the character after it, the way a menu
/// label marks its mnemonic. "Backup & Sync" is a page's real name and passes.
fn shows_a_mnemonic(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' && chars.peek().is_some_and(|next| !next.is_whitespace()) {
            return true;
        }
    }
    false
}

/// A label as a sentence quotes it: without the `&` that marks its mnemonic,
/// and without the bracketed mnemonic some languages append (`(&N)`).
fn without_mnemonic(label: &str) -> String {
    let mut out = String::new();
    let mut rest = label;
    while let Some(open) = rest.find("(&") {
        let tail = &rest[open..];
        match tail.find(')') {
            Some(close) if close <= 4 => {
                out.push_str(rest[..open].trim_end());
                rest = &tail[close + 1..];
            }
            _ => break,
        }
    }
    out.push_str(rest);
    out.replace('&', "")
}

/// The menu rows a tip spells out, because a reference to a message that
/// carries a mnemonic would print the ampersand.
fn quoted_labels() -> Vec<(&'static str, Vec<LocalizedString>)> {
    vec![
        ("convert-to", vec![tr!(ctx_promote())]),
        ("add-as-note", vec![tr!(ctx_add_as_note())]),
        ("backup-now", vec![tr!(menu_work()), tr!(menu_backup())]),
        ("picture-external", vec![tr!(image_menu_open_externally())]),
        ("unnumber", vec![tr!(ctx_unnumber())]),
        (
            "pin-tab",
            vec![tr!(ctx_tab_close_others()), tr!(ctx_tab_close_all())],
        ),
        ("import-here", vec![tr!(ctx_import_here())]),
        ("open-beside", vec![tr!(ctx_open_to_side())]),
        (
            "save-as-template",
            vec![tr!(menu_save_as_template()), tr!(menu_document())],
        ),
        ("book-stands", vec![tr!(menu_work())]),
        ("show-a-tip", vec![tr!(menu_help()), tr!(menu_help_tip())]),
        ("panels", vec![tr!(menu_view()), tr!(menu_panels())]),
        ("move-tab-window", vec![tr!(ctx_tab_move_to_new_window())]),
    ]
}

#[test]
fn a_menu_row_a_tip_spells_out_is_spelled_as_the_menu_spells_it() {
    for locale in shipped_locales() {
        with_shipped_messages(locale, || {
            let keys = all_keys();
            for (key, labels) in quoted_labels() {
                let tip =
                    catalogue::tip(key).unwrap_or_else(|| panic!("'{key}' is not a tip any more"));
                let text = (tip.text)(&keys)
                    .map(|s| s.resolve_now())
                    .unwrap_or_default();
                for label in labels {
                    let label = without_mnemonic(&label.resolve_now());
                    assert!(
                        text.contains(&label),
                        "{locale}: tip-{key} should name \u{201c}{label}\u{201d} exactly as the menu does: {text}"
                    );
                }
            }
        });
    }
}

#[test]
fn the_mnemonic_is_taken_out_of_a_label_both_ways() {
    assert_eq!(without_mnemonic("Close &others"), "Close others");
    assert_eq!(without_mnemonic("ファイル(&F)"), "ファイル");
    assert_eq!(without_mnemonic("保存 (&S)…"), "保存…");
    assert_eq!(without_mnemonic("Plain"), "Plain");
    assert!(shows_a_mnemonic("Show a &tip"));
    assert!(shows_a_mnemonic("ヘルプ(&H)"));
    assert!(!shows_a_mnemonic("Backup & Sync"));
}

#[test]
fn a_condition_hides_a_tip_only_when_it_holds() {
    let fresh = TipFacts::default();
    let tip = |key| catalogue::tip(key).expect("in the catalogue");
    assert!((tip("autosave-off").shown_when)(&fresh));
    assert!(!(tip("autosave-off").shown_when)(&TipFacts {
        autosave: true,
        ..fresh
    }));
    assert!((tip("user-name").shown_when)(&fresh));
    assert!(!(tip("user-name").shown_when)(&TipFacts {
        user_name_set: true,
        ..fresh
    }));
    assert!((tip("suggest-names").shown_when)(&fresh));
    assert!(!(tip("suggest-names").shown_when)(&TipFacts {
        suggest_names: true,
        ..fresh
    }));
    // The French spacing is only news to someone writing in French without it.
    assert!(!(tip("french-spacing").shown_when)(&fresh));
    let french = TipFacts {
        french: true,
        ..fresh
    };
    assert!((tip("french-spacing").shown_when)(&french));
    assert!(!(tip("french-spacing").shown_when)(&TipFacts {
        french_spacing: true,
        ..french
    }));
}
