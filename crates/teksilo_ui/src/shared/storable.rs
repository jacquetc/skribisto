// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Djot on its way into the store, as a project can hold it.
//!
//! A load holds every piece of Djot a project stores to one check
//! (`skrib_format::djot_depth`): a row's text, a comment's body and each reply's, a
//! footnote's, a note template's. One piece past it and the project does not open. An
//! editor can hold more than that check accepts, and so can a text put together from
//! two stored ones, so each write of Djot that did not come out of the store unchanged
//! goes through [`body`] first: the rule a row's own text is stored by
//! (`skrib_format::convert::storable_djot`), which keeps every block a load accepts
//! as it is written and the others as their words.

/// A name, a title, a label or any other plain text a writer typed, as it is stored:
/// in NFC, so it is one sequence of characters whichever way its letters were typed
/// (`skribisto_model::text_form`). For text that is not Djot; Djot goes through
/// [`body`], which leaves code and raw markup as written.
pub(crate) fn typed(text: &str) -> String {
    skribisto_model::text_form::composed(text).into_owned()
}

/// `djot` as the project can hold it: unchanged when a load accepts it, and
/// otherwise with the blocks a load refuses written as their words alone.
///
/// `None`, with a line on stderr naming `what`, for the one text that rule cannot
/// store: nested past a thousand levels, where its words cannot be told from its
/// markers. Nothing is to be written then, and the row keeps what it held.
///
/// Either way the writer is told: the stores that go through here (a footnote, a
/// comment, a note template, a story-bible entry, the halves of a split, a text
/// joined onto another) have no window of their own to say it in, so the fact is
/// left here for the window to pick up on the change the store publishes
/// ([`take_notice`], read by `app::wiring::stored_plain`).
pub(crate) fn body(what: &str, djot: &str) -> Option<String> {
    match skrib_format::convert::storable_djot(djot.to_string()) {
        Ok(stored) => {
            if stored.flattened {
                eprintln!(
                    "{what}: part of the text is past what a project can hold as \
                     formatted text, so that part is stored as its words alone"
                );
                leave_notice(Notice::StoredPlain);
            }
            Some(stored.djot)
        }
        Err(e) => {
            eprintln!("{what}: not stored: {e}");
            leave_notice(Notice::NotStored);
            None
        }
    }
}

/// What [`body`] has to tell the writer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Notice {
    /// Part of a text was stored as its words alone.
    StoredPlain,
    /// A text could not be stored at all, and nothing was written.
    NotStored,
}

thread_local! {
    /// The notice waiting to be shown, on the UI thread, where every store through
    /// [`body`] is made. One at a time: the graver of two.
    static NOTICE: std::cell::Cell<Option<Notice>> = const { std::cell::Cell::new(None) };
}

thread_local! {
    /// Counts the texts refused outright: see [`show_refusals_in`].
    static REFUSALS: teksilo::prelude::Signal<u64> = teksilo::prelude::Signal::new(0);
}

fn leave_notice(notice: Notice) {
    NOTICE.with(|waiting| waiting.set(waiting.get().max(Some(notice))));
    // Nothing is written for a text refused outright, so no change of the store
    // will come to show this notice on: whoever shows refusals is told now.
    if notice == Notice::NotStored {
        REFUSALS.with(|refusals| refusals.set(refusals.get().wrapping_add(1)));
    }
}

/// Show in `registry` each text refused outright, as it is refused, addressed to
/// the Work of `ids`. The handle keeps it so; dropped, it stops.
///
/// A text stored as its words alone is shown on the change its store publishes
/// ([`show_waiting`]). A text not stored at all publishes none: a footnote's body,
/// a comment's, a template's or a story-bible entry's was refused with a notice
/// that waited for some other change of the project to be seen. The writes that
/// refuse are made by models with no window at hand, so the notice is queued
/// straight into the registry a window shows its toasts from.
pub(crate) fn show_refusals_in(
    registry: teksilo::widgets::ToastRegistry,
    ids: crate::app_ids::AppIds,
) -> teksilo::core::ObserverHandle {
    use crate::toast_scope::ToastWorkExt;
    REFUSALS.with(|refusals| {
        refusals.observe(move |_| {
            if let Some(notice) = take_notice() {
                // No callback rides on this toast, so there is none to run if the
                // registry has no room for it.
                let _ = registry.enqueue(notice_toast(notice).target_work(ids.work_id.get()));
            }
        })
    })
}

/// Leave the notice a refused merge or split asks for: `NotStored` when the backend
/// turned it down for the text it would have stored (`TextNotStorable`), nothing for
/// any other failure. Returns the error as it came.
pub(crate) fn note_refusal(error: anyhow::Error) -> anyhow::Error {
    if error
        .downcast_ref::<frontend::binder_item_management::TextNotStorable>()
        .is_some()
    {
        leave_notice(Notice::NotStored);
    }
    error
}

/// The formatting a banner warned about is gone from the document too: it was read
/// again from the row, which holds that part as its words alone (after a merge, a
/// split, an undo of one). Said once, like a text stored that way.
pub(crate) fn formatting_lost() {
    leave_notice(Notice::StoredPlain);
}

/// The notice left since the last call, if any: taken by the one that shows it.
///
/// A text joined on an undo or a redo is stored by the backend, with nobody to hand
/// the fact to when part of it had to be stored as its words alone
/// (`common::prose_keep::take_flattened_join`). It is read here with the rest, so
/// that join is told like any other text stored that way, on the change it publishes.
pub(crate) fn take_notice() -> Option<Notice> {
    let joined = frontend::common::prose_keep::take_flattened_join().then_some(Notice::StoredPlain);
    NOTICE.with(std::cell::Cell::take).max(joined)
}

/// Show the notice waiting, if one is, addressed to the Work of `ids`. Called on the
/// change a store publishes (`app::wiring::stored_plain`), and by a caller whose
/// refusal publishes none (a split or a merge that stored nothing).
pub(crate) fn show_waiting(ids: &crate::app_ids::AppIds, c: &mut teksilo::prelude::EventContext) {
    use crate::toast_scope::ToastWorkExt;
    use teksilo::widgets::EventContextToastExt;
    if let Some(notice) = take_notice() {
        c.show_toast(notice_toast(notice).target_work(ids.work_id.get()));
    }
}

/// The toast that says `notice`.
pub(crate) fn notice_toast(notice: Notice) -> teksilo::widgets::Toast {
    use teksilo::prelude::tr;
    use teksilo::widgets::Toast;
    match notice {
        Notice::StoredPlain => Toast::warning(tr!(stored_plain_banner_title())),
        Notice::NotStored => Toast::warning(tr!(stored_not_at_all())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body stored as its words alone, and one not stored at all, each leave a
    /// notice for the window; a body stored as written leaves none.
    #[test]
    fn a_body_not_stored_as_written_leaves_a_notice() {
        let _ = take_notice();
        assert_eq!(
            body("test", "A *plain* body.").as_deref(),
            Some("A *plain* body.")
        );
        assert_eq!(take_notice(), None);

        let deep = format!("{}Deep words.\n", "> ".repeat(150));
        let stored = body("test", &deep).expect("stored as its words");
        skrib_format::djot_depth::check(&stored).expect("a load accepts it");
        assert!(stored.contains("Deep words."));
        assert_eq!(take_notice(), Some(Notice::StoredPlain));
        assert_eq!(take_notice(), None, "said once");

        let past_any_rule = format!("{}Lost?\n", "> ".repeat(1200));
        assert_eq!(body("test", &past_any_rule), None);
        assert_eq!(take_notice(), Some(Notice::NotStored));
    }

    /// A text refused outright is shown as it is refused, with no change of the
    /// store to show it on; a text stored as its words alone waits for that change.
    #[test]
    fn a_text_not_stored_at_all_is_shown_at_once() {
        use teksilo::widgets::{ToastInstallOptions, ToastRegistry};
        let _ = take_notice();
        let registry = ToastRegistry::new(ToastInstallOptions {
            archive: None,
            ..ToastInstallOptions::default()
        });
        let shown = show_refusals_in(registry.clone(), crate::app_ids::AppIds::new());

        let deep = format!("{}Deep words.\n", "> ".repeat(150));
        assert!(body("test", &deep).is_some());
        assert_eq!(registry.live_count(), 0, "shown on the change it publishes");
        assert_eq!(take_notice(), Some(Notice::StoredPlain));

        let past_any_rule = format!("{}Lost?\n", "> ".repeat(1200));
        assert_eq!(body("test", &past_any_rule), None);
        assert_eq!(registry.live_count(), 1, "shown where nothing is written");
        assert_eq!(take_notice(), None, "and said once");

        drop(shown);
        assert_eq!(body("test", &past_any_rule), None);
        assert_eq!(registry.live_count(), 1);
        assert_eq!(take_notice(), Some(Notice::NotStored));
    }

    /// A join made on an undo or a redo that had to be stored as its words leaves the
    /// notice a text stored that way leaves, once; a join stored as written none.
    #[cfg(not(feature = "mocks"))]
    #[test]
    fn a_join_stored_as_its_words_on_an_undo_leaves_a_notice() {
        use frontend::commands::undo_redo_commands;
        use frontend::common::entities::ContentRole;
        use frontend::direct_access::CreateContentDto;

        let _ = take_notice();
        for (pad, since, told) in [
            ("Kept.".to_string(), "Typed since.".to_string(), None),
            (
                // Sixty lists one inside the other, and sixty more that the indent
                // puts, after the blank line of the join, inside the last of those.
                format!("{}pad", "- ".repeat(60)),
                format!("{}{}since", " ".repeat(120), "- ".repeat(60)),
                Some(Notice::StoredPlain),
            ),
        ] {
            let (ctx, work_id, first) = crate::test_support::scene_in_a_work(&["en-US"], "First.");
            let stack = Some(undo_redo_commands::create_new_stack(&ctx));
            let binder = frontend::commands::work_commands::get_work_relationship(
                &ctx,
                &work_id,
                &frontend::common::direct_access::work::WorkRelationshipField::Binders,
            )
            .unwrap()[0];
            let second = frontend::commands::binder_item_commands::create_binder_item(
                &ctx,
                None,
                &frontend::direct_access::CreateBinderItemDto {
                    status: None,
                    title: "Second".into(),
                    role: frontend::common::entities::BinderItemRole::Item,
                    sub_role: frontend::common::entities::BinderItemSubRole::Scene,
                    activated: true,
                    ..Default::default()
                },
                binder,
                -1,
            )
            .unwrap()
            .id;
            let row = |item: u64, role: ContentRole, data: &str| {
                frontend::commands::content_commands::create_content(
                    &ctx,
                    None,
                    &CreateContentDto {
                        created_at: chrono::Utc::now(),
                        updated_at: chrono::Utc::now(),
                        uid: uuid::Uuid::new_v4(),
                        activated: true,
                        role,
                        data: data.to_string(),
                    },
                    item,
                    -1,
                )
                .unwrap();
            };
            row(second, ContentRole::SceneText, "Second.");
            row(second, ContentRole::ScratchpadText, &pad);
            frontend::commands::binder_item_management_commands::merge_two_scenes(
                &ctx,
                stack,
                &frontend::binder_item_management::MergeTwoScenesDto {
                    work_id,
                    target_id: first,
                    source_id: second,
                },
            )
            .expect("merge");
            undo_redo_commands::undo(&ctx, stack).expect("undo");
            // Typed into the first scene's own scratchpad while the merge is undone.
            row(first, ContentRole::ScratchpadText, &since);
            assert_eq!(take_notice(), None, "nothing joined yet");
            undo_redo_commands::redo(&ctx, stack).expect("redo");
            assert_eq!(take_notice(), told, "{pad:.20}");
            assert_eq!(take_notice(), None, "said once");
        }
    }

    /// A merge or a split refused for its text leaves the notice that says so, as the
    /// error reaches a caller through the layers that add to it; any other failure
    /// leaves none.
    #[test]
    fn a_refusal_for_the_text_leaves_a_notice_and_another_failure_none() {
        use frontend::binder_item_management::TextNotStorable;
        let _ = take_notice();
        let for_the_text = anyhow::Error::new(TextNotStorable)
            .context("merge_two_scenes: nothing is merged")
            .context("merge_two_scenes");
        let _ = note_refusal(for_the_text);
        assert_eq!(take_notice(), Some(Notice::NotStored));

        let _ = note_refusal(anyhow::anyhow!("target and source are not adjacent"));
        assert_eq!(take_notice(), None);
    }

    /// Plain typed text is stored composed, whichever way it came: Latin accents,
    /// stacked marks, Hangul letters; and a text already composed is left as it is.
    #[test]
    fn plain_typed_text_is_stored_in_nfc() {
        assert_eq!(typed("e\u{301}te\u{301}"), "\u{e9}t\u{e9}");
        assert_eq!(typed("Vie\u{323}\u{302}t"), "Vi\u{1ec7}t");
        assert_eq!(typed("\u{1112}\u{1161}\u{11ab}"), "\u{d55c}");
        assert_eq!(typed("\u{e9}t\u{e9}"), "\u{e9}t\u{e9}");
    }
}
