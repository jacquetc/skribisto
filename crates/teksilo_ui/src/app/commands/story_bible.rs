// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The story bible's two commands in the text.
//!
//! "Add as note": the editor context-menu submenu that files the current selection
//! into the story bible under one chosen tag. The menu mounts at the arena root, so
//! it can only reach a **global** action; this is that action.
//!
//! The submenu is built in [`crate::tabs::shared::editor`] and ordered by
//! [`crate::story_bible::capture`]; everything that happens after the writer picks a
//! tag is [`crate::story_bible::capture_flow`]. Nothing is created here.
//!
//! "Insert a name": opens [`crate::story_bible::name_picker`] at the caret. A shortcut
//! with **no default key**: the owner chooses one in Settings ▸ Keymap, and the chord a
//! writer would reach for first, Ctrl+Space, switches the input method on Linux and
//! macOS. It is offered while a caret is in a text the story bible's names go into (see
//! [`FormatViewModel::name_target`](crate::format::FormatViewModel::name_target)), and
//! it is in the command palette, which lists the registered shortcuts.

use teksilo::prelude::*;

use crate::intents::AppIntent;
use crate::shared::shortcut_group::{ShortcutGroup, ShortcutGroupExt};
use crate::story_bible::capture_flow::{self, CaptureDeps};
use crate::story_bible::name_picker::INSERT_NAME;

use super::CommandDeps;

/// Register the Insert a name shortcut, live while `enabled`. Filed under Document, beside
/// Insert footnote, and bound to nothing until the writer binds it.
pub(super) fn register_insert_name_shortcut(ctx: &mut BuildContext, enabled: Signal<bool>) {
    ctx.register_shortcut_global(
        Shortcut::new(INSERT_NAME)
            .group(ShortcutGroup::Document)
            .name(tr!(shortcut_name_story_bible_insert_name()))
            .enabled_when(enabled)
            .build(),
    );
}

pub(super) fn register(ctx: &mut BuildContext, deps: &CommandDeps) {
    register_insert_name_shortcut(ctx, deps.format.can_insert_name());
    {
        let format = deps.format.clone();
        let index = deps.session.mention_index.clone();
        let picker = deps.name_picker.clone();
        ctx.register_action_global(Action::new(INSERT_NAME).on_invoke(move |_i, c| {
            // The text a context menu parked, else the one with the caret. None in a
            // scratchpad or a trashed item's text, where the shortcut is off anyway.
            let Some(handle) = format.name_target() else {
                return;
            };
            picker.open(
                c,
                &handle,
                index.discoverable_table(),
                index.italic_names().current(),
            );
        }));
    }
    let capture_deps = CaptureDeps {
        app_ctx: deps.app_ctx.clone(),
        ids: deps.ids.clone(),
        tags: deps.session.tags.clone(),
        templates: deps.session.note_templates.clone(),
        editors: deps.editors.clone(),
        capture: ctx
            .app_state::<crate::models::NoteCaptureService>()
            .cloned(),
    };
    ctx.register_action_global(
        Action::new("story_bible.add_as_note").on_invoke(move |i, c| {
            if let Some(AppIntent::AddAsNote {
                item_id,
                selected_text,
                tag_id,
                selection,
            }) = AppIntent::from_intent(i)
            {
                capture_flow::capture(
                    &capture_deps,
                    *item_id,
                    selected_text,
                    *tag_id,
                    selection.clone(),
                    c,
                );
            }
        }),
    );
}

#[cfg(test)]
mod tests {
    use teksilo::core::widget::{LayoutResponse, WidgetPlacement};
    use teksilo::core::widget_tree::WidgetTree;
    use teksilo::widgets::{ShortcutSettings, VStack};

    use super::*;

    /// Registers the shortcut the way `App` does, above the Keymap page's list.
    struct Host {
        root: Option<WidgetId>,
    }

    impl std::fmt::Debug for Host {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Host")
        }
    }

    impl Widget for Host {
        fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
            register_insert_name_shortcut(ctx, Signal::new(true));
            let root = ctx.add(VStack::new().child(ShortcutSettings::new()));
            self.root = Some(root);
            vec![root]
        }

        fn layout_response(&self, proposal: SizeProposal, _ctx: &LayoutContext) -> LayoutResponse {
            Size::new(
                proposal.width.unwrap_or(900.0),
                proposal.height.unwrap_or(2000.0),
            )
            .into()
        }

        fn place_children(
            &self,
            bounds: Rect,
            _proposal: SizeProposal,
            children: &mut [WidgetPlacement],
            _ctx: &LayoutContext,
        ) {
            for child in children {
                child.origin = Point::new(bounds.x, bounds.y);
                child.size = Size::new(bounds.width, bounds.height);
            }
        }
    }

    /// The command is a shortcut with no key of its own, so the writer's own choice is
    /// the only binding it gets; it is filed under Document and listed on the Keymap
    /// page, where that choice is made.
    #[test]
    fn insert_a_name_is_a_shortcut_with_no_default_key_listed_in_the_keymap() {
        crate::test_support::with_real_messages(|| {
            let mut tree = WidgetTree::new();
            tree.add(Host { root: None });
            tree.layout(SizeProposal::exact(900.0, 2000.0));

            {
                let registry = tree.shortcut_registry();
                let shortcut = registry
                    .get_default(INSERT_NAME)
                    .expect("the shortcut is registered");
                assert_eq!(
                    shortcut.declared_keystrokes(),
                    (None, None),
                    "no default key"
                );
                assert_eq!(shortcut.category, Some(ShortcutGroup::Document.key()));
            }
            // The row's chord control, which a reader hears as the command and its key.
            assert!(
                tree.find_by_label("Insert a name from the story bible: no shortcut")
                    .is_some(),
                "the Keymap list shows it by name, with no key"
            );
        });
    }
}
