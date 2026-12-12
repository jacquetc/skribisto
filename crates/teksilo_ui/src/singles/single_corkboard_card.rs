// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `SingleCorkboardCard` — the **lazy, per-tile** half of a corkboard card.
//!
//! [`CorkboardCardsModel`](crate::models::CorkboardCardsModel) bakes the cheap
//! fields (title, label, type, child count) into every row. A leaf's **word count**
//! is the one expensive field resolved here, one handle per **realized** GridView
//! tile, so a 500-card board only ever pays for the ~viewport it shows. The
//! synopsis itself is *not* loaded here: every card now edits it in a live editor
//! over the shared [`OpenDoc`](crate::models::OpenDoc) the view-model holds open, so
//! there is exactly one document per item (card ⇄ expand modal ⇄ editor tab).
//!
//! Read-only, like [`SingleBinderItem`](crate::singles::SingleBinderItem). Two
//! `mod imp` variants share one surface. See [`crate::singles`].

#[cfg(not(feature = "mocks"))]
mod imp {
    use std::cell::Cell;
    use std::rc::Rc;

    use teksilo::prelude::*;

    use frontend::AppContext;
    use frontend::commands::{binder_item_commands, content_commands};
    use frontend::common::entities::ContentRole;
    use frontend::common::event::{DirectAccessEntity, EntityEvent, Event, Origin};

    use skribisto_model::counting::{self, CountingMethodSetting};

    struct Inner {
        ctx: Rc<AppContext>,
        method: Signal<CountingMethodSetting>,
        /// The Work the board shows, whose language an item naming none is counted by.
        work_id: Signal<Option<u64>>,
        item_id: Cell<u64>,
        /// The scene-prose content id, watched for a live word-count refresh.
        scene_id: Cell<Option<u64>>,
        /// `None` when the card carries no scene prose (a folder / note).
        word_count: Signal<Option<usize>>,
    }

    #[derive(Clone)]
    pub struct SingleCorkboardCard {
        inner: Rc<Inner>,
    }

    impl SingleCorkboardCard {
        pub fn new(
            ctx: Rc<AppContext>,
            method: Signal<CountingMethodSetting>,
            work_id: Signal<Option<u64>>,
        ) -> Self {
            Self {
                inner: Rc::new(Inner {
                    ctx,
                    method,
                    work_id,
                    item_id: Cell::new(0),
                    scene_id: Cell::new(None),
                    word_count: Signal::new(None),
                }),
            }
        }

        /// Point the handle at a card's item and load its word count.
        pub fn set_card(&self, item_id: u64) {
            self.inner.item_id.set(item_id);
            self.reload();
        }

        pub fn word_count(&self) -> Signal<Option<usize>> {
            self.inner.word_count.clone()
        }

        /// Refresh when this card's scene prose is edited elsewhere, or what it is
        /// counted by changes: the counting method, the item's language, the project's. Scoped to the tile's build (dropped when it scrolls out).
        pub fn wire(&self, ctx: &mut BuildContext) {
            let s = self.clone();
            ctx.subscribe_event(
                Origin::DirectAccess(DirectAccessEntity::Content(EntityEvent::Updated)),
                move |event: &Event| {
                    if let Some(id) = s.inner.scene_id.get()
                        && event.ids.contains(&id)
                    {
                        s.reload();
                    }
                },
            );
            // The count is by the item's language, or the project's when it names
            // none: a change of either is a change of the count.
            // Of this card's own Work only: every Work the backend holds publishes on
            // this origin, and a board of some hundred cards read all its counts again
            // for a change made to a Work it does not show.
            let s = self.clone();
            ctx.subscribe_event(
                Origin::DirectAccess(DirectAccessEntity::Work(EntityEvent::Updated)),
                move |event: &Event| {
                    if crate::singles::is_for_work(event, s.inner.work_id.get()) {
                        s.reload();
                    }
                },
            );
            let s = self.clone();
            ctx.subscribe_event(
                Origin::DirectAccess(DirectAccessEntity::BinderItem(EntityEvent::Updated)),
                move |event: &Event| {
                    if event.ids.contains(&s.inner.item_id.get()) {
                        s.reload();
                    }
                },
            );
            let s = self.clone();
            ctx.effect(&self.inner.method, move |_| s.reload());
        }

        fn reload(&self) {
            let item_id = self.inner.item_id.get();
            if item_id == 0 {
                return;
            }
            let Some(dto) = binder_item_commands::get_binder_item(&self.inner.ctx, &item_id)
                .ok()
                .flatten()
            else {
                self.clear();
                return;
            };
            // One batch read of the item's content rows — no editor is built.
            let contents: Vec<_> =
                content_commands::get_content_multi(&self.inner.ctx, &dto.contents)
                    .unwrap_or_default()
                    .into_iter()
                    .flatten()
                    .collect();
            let scene = contents.iter().find(|c| c.role == ContentRole::SceneText);

            self.inner.scene_id.set(scene.map(|c| c.id));

            let words = scene.map(|c| {
                // By the item's language, or the Work's when it names none: the one
                // rule every count follows.
                let work_language = self
                    .inner
                    .work_id
                    .get()
                    .map(|work| crate::models::work_language_tags(&self.inner.ctx, work))
                    .unwrap_or_default();
                let method = counting::item_method(
                    self.inner.method.get(),
                    &dto.dict_language,
                    &work_language,
                );
                // Content-addressed cache: re-realizing a tile is a cache hit.
                counting::cached_count(&c.data, method).words
            });
            self.inner.word_count.set(words);
        }

        fn clear(&self) {
            self.inner.scene_id.set(None);
            self.inner.word_count.set(None);
        }
    }
}

#[cfg(feature = "mocks")]
mod imp {
    use std::rc::Rc;

    use teksilo::prelude::*;

    use frontend::AppContext;
    use skribisto_model::counting::CountingMethodSetting;

    #[derive(Clone)]
    pub struct SingleCorkboardCard {
        word_count: Signal<Option<usize>>,
    }

    impl SingleCorkboardCard {
        pub fn new(
            _ctx: Rc<AppContext>,
            _method: Signal<CountingMethodSetting>,
            _work_id: Signal<Option<u64>>,
        ) -> Self {
            Self {
                word_count: Signal::new(None),
            }
        }

        pub fn set_card(&self, item_id: u64) {
            // Deterministic fabricated counts so the mock board reads naturally. The
            // synopsis text itself is fabricated by the mock `OpenDocsStore` when the
            // card opens the shared doc.
            let words = match item_id {
                201 => Some(1204),
                202 => Some(640),
                203 => Some(1510),
                302 => Some(980),
                _ => None,
            };
            self.word_count.set(words);
        }

        pub fn word_count(&self) -> Signal<Option<usize>> {
            self.word_count.clone()
        }

        pub fn wire(&self, _ctx: &mut BuildContext) {}
    }
}

pub use imp::SingleCorkboardCard;

#[cfg(all(test, not(feature = "mocks")))]
mod tests {
    use teksilo::prelude::*;

    use super::SingleCorkboardCard;

    /// Hosts one card's handle the way a tile does: wired in its build.
    struct Host(SingleCorkboardCard);
    impl std::fmt::Debug for Host {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("Host").finish()
        }
    }
    impl Widget for Host {
        fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
            self.0.wire(ctx);
            Vec::new()
        }

        fn layout_response(&self, proposal: SizeProposal, _: &LayoutContext) -> LayoutResponse {
            proposal.resolve(0.0, 0.0).into()
        }
    }

    /// A card's count is by its item's language, or the project's when the item names
    /// none, so it follows a change of either. It followed the prose and the counting
    /// method only, and kept the count of the language it was first read under.
    #[test]
    fn a_cards_count_follows_the_language_it_is_counted_by() {
        use frontend::commands::binder_item_commands;

        // Two words by the Unicode rule, eleven where each character is one.
        let (ctx, work, item) =
            crate::test_support::scene_in_a_work(&["en"], "カタカナ コンピューター");
        let card = SingleCorkboardCard::new(
            ctx.clone(),
            Signal::new(Default::default()),
            Signal::new(Some(work)),
        );
        card.set_card(item);
        let words = card.word_count();
        assert_eq!(words.get(), Some(2));

        let (mut tree, events) = crate::test_support::tree_with_delivered_events(&ctx);
        tree.add(Host(card));
        tree.layout(teksilo::canvas::SizeProposal::exact(200.0, 200.0));

        crate::test_support::set_work_language(&ctx, work, &["ja-JP"]);
        assert!(
            events.deliver_until(&tree, || words.get() == Some(11)),
            "still {:?} after the project became Japanese",
            words.get()
        );

        // The item names its own language: that one counts, whatever the project's.
        let dto = binder_item_commands::get_binder_item(&ctx, &item)
            .unwrap()
            .unwrap();
        let mut update: frontend::direct_access::UpdateBinderItemDto = dto.into();
        update.dict_language = vec!["en".into()];
        binder_item_commands::update_binder_item(&ctx, None, &update).unwrap();
        assert!(
            events.deliver_until(&tree, || words.get() == Some(2)),
            "still {:?} after the scene became English",
            words.get()
        );
    }
}
