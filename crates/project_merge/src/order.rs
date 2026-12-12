// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Where every surviving item of the merged project stands: which binder, under which
//! parent, at which position, at which indent.
//!
//! A binder is a flat ordered list of items, each with an indent; the tree is implied (an
//! item's parent is the nearest preceding item with a lower indent). Another step has
//! already decided which binders and which items the merged project holds (`keep`); this
//! one only places them.
//!
//! # How it decides
//!
//! **Where an item hangs is one three-way scalar, its [`Place`].** Either "at the top level
//! of binder B" or "under item P". Binder and parent are merged together rather than as two
//! scalars: one side moving an item to another binder while the other side moves it under a
//! folder of the first binder would otherwise give it a parent in one binder and a binder
//! that is another. A place one side changed is followed; two different changes of the same
//! item are a [`MoveConflict`] (mine by default, the writer's answer in `choices`); the same
//! change on both sides is one change. A parent that is not kept is replaced, on every side
//! alike, by its nearest kept ancestor on that side, so an item whose folder was removed
//! re-attaches to the folder above it.
//!
//! **A child follows its parent.** Nothing is moved as a block: every item hangs from its
//! parent, and the lists are written out by walking the merged tree. A subtree moved to
//! another binder by one side therefore takes with it the children the other side added
//! inside it, and leaves behind a child the other side moved out of it.
//!
//! **Sibling order is three-way per parent.** For each side, the siblings that side moved
//! (or added) under a parent are the ones outside the longest run it kept in base's order
//! there. A sibling's position comes from mine when mine moved it, from the other side when
//! only the other side moved it, and from mine otherwise. Mine's positioned siblings keep
//! mine's order; each sibling positioned by the other side goes right after its nearest
//! earlier sibling on the other side, past any sibling mine itself moved or added at that
//! same spot: when both sides put something after the same sibling, mine's come first, then
//! the other's, each side's own order kept. Contradictory positions are never averaged:
//! every sibling is placed exactly once, by exactly one side.
//!
//! **Without a base**, mine's places and order are kept; the other side's items that mine
//! lacks go after their nearest earlier sibling on the other side, and each binder whose
//! common items stand differently on the two sides gets an [`OrderNotice::OrderKeptMine`].
//!
//! # The writing model's rules a merged order must keep
//!
//! Loading a project stores each binder's order and each item's indent as written, with no
//! healing, so any list loads; what can go wrong is how it *reads*. The book structure is a
//! state machine over each binder's flat stream, driven by the items' sub-roles and blind to
//! indents and folders: an opener of a book, a part or a chapter opens it, a book's end
//! marker closes everything, and the stream restarts at every binder's edge. Trashed rows
//! open nothing. So an interleaving of two consistent orders can make a scene read in a
//! chapter neither side had it in (mine adds a chapter after the last scene, the other adds
//! a scene after that same scene), or push a chapter past its book's end marker.
//!
//! The merged stream of each binder is read through that state machine (see [`ItemKind`],
//! which the caller derives from each item's sub-role with [`ItemKind::of`]). An item whose
//! book, part or chapter differs from where *every* side that had it in this binder read it
//! is a violation. The binder then keeps mine's order, the other side's items going after
//! their anchors ([`OrderNotice::ModelKeptMine`]); what still reads differently in that
//! order is named in [`OrderNotice::ReadingChanged`].
//!
//! The tree rules of the binder are kept by construction: the first item of every binder
//! is at indent 0, no indent is negative, an indent is never more than one deeper than the
//! item before it, and a subtree is contiguous. Indents are written as each item's depth in
//! the merged tree; an input that jumped by more than one level (which the binder's own
//! commands never produce) comes out with the same parents and the same order, at the
//! depth those parents give.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use common::entities::BinderItemSubRole;
use skribisto_model::SubRoleExt;
use uuid::Uuid;

use crate::Side;

/// What an item does to the writing model's reading of its binder's stream.
///
/// The book structure is read from the flat order of the items' sub-roles, never from
/// indents or folders, and a trashed row takes no part in it. The caller derives this
/// with [`ItemKind::of`] from the item's sub-role and whether it is live, using the
/// sub-role and trash state the merged project will hold for that item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ItemKind {
    /// Opens nothing and closes nothing: a scene, a note, a paratext, a plain folder, or
    /// any trashed row.
    #[default]
    Plain,
    /// Opens a book (`Book` or `BookBegin`): closes any open part and chapter.
    OpensBook,
    /// A book's end marker (`BookEnd`): closes the book and anything open in it.
    ClosesBook,
    /// Opens a part: closes any open chapter.
    OpensPart,
    /// Opens a chapter (`ChapterScene`, either encoding).
    OpensChapter,
}

impl ItemKind {
    /// The kind of an item with this sub-role; always [`ItemKind::Plain`] when the item
    /// is trashed (`activated == false`), since a trashed row opens nothing.
    ///
    /// Built on `skribisto_model::SubRoleExt`, the same transition alphabet the compile
    /// stream and the numbering run on, so the merge reads a binder the way they do.
    pub fn of(sub_role: &BinderItemSubRole, activated: bool) -> Self {
        if !activated {
            ItemKind::Plain
        } else if sub_role.opens_book() {
            ItemKind::OpensBook
        } else if sub_role.closes_book() {
            ItemKind::ClosesBook
        } else if sub_role.opens_part() {
            ItemKind::OpensPart
        } else if sub_role.opens_chapter() {
            ItemKind::OpensChapter
        } else {
            ItemKind::Plain
        }
    }
}

/// One item at its place in a binder's flat list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    /// The item's durable identity.
    pub uid: Uuid,
    /// Its depth in the binder tree, as stored in a bundle (`BinderItemFile::indent`).
    pub indent: i64,
    /// What it does to the reading of the stream. In the outcome, the kind given for it in
    /// [`OrderInput::kinds`], else mine's, else the other side's.
    pub kind: ItemKind,
}

/// One binder's list.
///
/// In an input, an item that appears a second time on the same side (in this binder or
/// another) is ignored after its first appearance, and a binder listed twice is read once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinderList {
    /// The binder's durable identity.
    pub binder: Uuid,
    /// Its items, in order.
    pub items: Vec<Placed>,
}

/// Where an item hangs: at the top level of a binder, or under another item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Place {
    /// At the top level of this binder.
    Top {
        /// The binder.
        binder: Uuid,
    },
    /// Under this item (in whichever binder that item stands).
    Under {
        /// The parent item.
        parent: Uuid,
    },
}

/// A move both sides made differently, for the writer to see. The default is mine.
///
/// Every place is given as the merge reads it: a parent that is not kept already replaced
/// by its nearest kept ancestor on that side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveConflict {
    /// The item both sides moved.
    pub uid: Uuid,
    /// Where it hung in base; `None` when base did not have it.
    pub base: Option<Place>,
    /// Where mine put it.
    pub mine: Place,
    /// Where the other side put it.
    pub other: Place,
    /// The place the outcome follows: the writer's answer in [`OrderInput::choices`], or
    /// mine. An answer can still be overruled by [`OrderNotice::CycleRefused`].
    pub chosen: Side,
}

/// Something the writer is told and does not decide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderNotice {
    /// The two orders could not be reconciled against a base (there is none): mine was
    /// kept, the other side's new items put after their predecessors.
    OrderKeptMine {
        /// The binder whose common items stood differently on the two sides.
        binder: Uuid,
    },
    /// The merged order broke a rule of the writing model: mine was kept for this binder,
    /// the other side's new items put after their anchors.
    ModelKeptMine {
        /// The binder.
        binder: Uuid,
        /// The items the refused order would have put in a book, part or chapter that no
        /// side had them in.
        moved: Vec<Uuid>,
    },
    /// These items read in a book, part or chapter that no side had them in, and keeping
    /// mine's order could not avoid it (typically the other side's new items, placed after
    /// their anchors, behind a marker mine added at the same spot).
    ReadingChanged {
        /// The binder.
        binder: Uuid,
        /// The items, in binder order.
        items: Vec<Uuid>,
    },
    /// A parent change that would have put an item under its own descendant: the item
    /// stays where mine has it.
    CycleRefused {
        /// The item.
        uid: Uuid,
    },
    /// An item of `keep` with no home: neither side has it in one of the merged binders.
    /// It is put last at the top level of the first merged binder (dropped only when the
    /// merged project has no binder at all).
    NoBinder {
        /// The item.
        uid: Uuid,
    },
}

/// What [`merge_order`] works from.
pub struct OrderInput<'a> {
    /// The lists of the project both copies came from; `None` when it is unknown.
    pub base: Option<&'a [BinderList]>,
    /// The lists of the project the merge is made into.
    pub mine: &'a [BinderList],
    /// The lists of the copy brought in.
    pub other: &'a [BinderList],
    /// The binders of the merged project, in their merged order.
    pub binders: &'a [Uuid],
    /// The items of the merged project. Every one is in `mine` or in `other`.
    pub keep: &'a BTreeSet<Uuid>,
    /// The writer's answers to move conflicts; absent = the default (mine).
    pub choices: &'a BTreeMap<Uuid, Side>,
    /// The kind each kept item has in the merged project, when the caller merged a
    /// different sub-role or trash state than mine's; absent = mine's kind, else the other
    /// side's. May be empty.
    pub kinds: &'a BTreeMap<Uuid, ItemKind>,
}

/// What [`merge_order`] decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderOutcome {
    /// One list per binder of `binders`, in that order. Every uid of `keep` appears exactly
    /// once across all lists; nothing else appears. Each list starts at indent 0, never
    /// goes below it, and never goes more than one level deeper from one item to the next.
    pub binders: Vec<BinderList>,
    /// The items both sides moved to different places, in uid order.
    pub conflicts: Vec<MoveConflict>,
    /// What the writer is told.
    pub notices: Vec<OrderNotice>,
}

/// Merge where every kept item stands. See the module documentation for the rules.
///
/// Deterministic: the same input always gives the same outcome. Total: it never panics,
/// whatever the input. When `binders` is empty nothing can be placed, and every kept item
/// is reported with [`OrderNotice::NoBinder`].
pub fn merge_order(input: &OrderInput<'_>) -> OrderOutcome {
    let cx = Ctx::new(input);
    let mut notices = Vec::new();
    let mut conflicts = Vec::new();

    let mut locs = cx.locations(&mut conflicts, &mut notices);
    cx.refuse_cycles(&mut locs, &mut notices);
    let siblings = cx.sibling_orders(&locs);

    let mut written: HashSet<Uuid> = HashSet::new();
    let mut lists = Vec::with_capacity(input.binders.len());
    let mut seen_binders = HashSet::new();
    for &binder in input.binders {
        if !seen_binders.insert(binder) {
            lists.push(BinderList {
                binder,
                items: Vec::new(),
            });
            continue;
        }
        if cx.base.is_none() && cx.stands_differently(binder) {
            notices.push(OrderNotice::OrderKeptMine { binder });
        }
        let merged = emit(binder, &siblings, |u| cx.kind(u));
        let items = cx.hold_to_model(binder, merged, &locs, &mut notices);
        written.extend(items.iter().map(|p| p.uid));
        lists.push(BinderList { binder, items });
    }

    // Every placed item hangs, through its parents, from the top of a merged binder once
    // cycles are refused, so this finds nothing. It is kept so that a fault here could
    // only ever misplace an item, never lose one.
    let stray: Vec<Uuid> = locs
        .keys()
        .copied()
        .filter(|u| !written.contains(u))
        .collect();
    debug_assert!(stray.is_empty(), "unreached items: {stray:?}");
    if let Some(first) = lists.first_mut() {
        for uid in stray {
            first.items.push(Placed {
                uid,
                indent: 0,
                kind: cx.kind(uid),
            });
        }
    }

    let outcome = OrderOutcome {
        binders: lists,
        conflicts,
        notices,
    };
    debug_assert!(
        outcome_faults(input, &outcome).is_empty(),
        "order merge broke its own invariants: {:?}",
        outcome_faults(input, &outcome)
    );
    outcome
}

/// Which side an item's place was taken from, which decides where its position comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum From {
    /// Mine's place (unchanged by the other side, changed by mine, or chosen).
    Mine,
    /// The other side's place.
    Other,
    /// Both sides have it at the same place.
    Both,
    /// Neither side has it in a merged binder.
    Homeless,
}

/// One item as one side has it.
#[derive(Debug, Clone, Copy)]
struct Row {
    binder: Uuid,
    parent: Option<Uuid>,
    /// Position in that side's whole stream, binder after binder.
    index: usize,
    kind: ItemKind,
}

/// How an item reads in its binder's stream: the book, part and chapter it sits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Reading {
    book: Option<Uuid>,
    part: Option<Uuid>,
    chapter: Option<Uuid>,
}

/// One side's lists, as a tree.
struct View {
    rows: HashMap<Uuid, Row>,
    /// Every item, in stream order.
    order: Vec<Uuid>,
    /// Every binder's items, in order.
    lists: Vec<(Uuid, Vec<Uuid>)>,
}

impl View {
    fn new(lists: &[BinderList]) -> Self {
        let mut rows = HashMap::new();
        let mut order = Vec::new();
        let mut out_lists = Vec::new();
        let mut seen_binders = HashSet::new();
        for list in lists {
            if !seen_binders.insert(list.binder) {
                continue;
            }
            // The chain of items open above the current one: the parent is the nearest
            // one with a lower indent.
            let mut open: Vec<(i64, Uuid)> = Vec::new();
            let mut ids = Vec::new();
            for p in &list.items {
                if rows.contains_key(&p.uid) {
                    continue;
                }
                while open.last().is_some_and(|&(indent, _)| indent >= p.indent) {
                    open.pop();
                }
                let parent = open.last().map(|&(_, u)| u);
                rows.insert(
                    p.uid,
                    Row {
                        binder: list.binder,
                        parent,
                        index: order.len(),
                        kind: p.kind,
                    },
                );
                order.push(p.uid);
                ids.push(p.uid);
                open.push((p.indent, p.uid));
            }
            out_lists.push((list.binder, ids));
        }
        View {
            rows,
            order,
            lists: out_lists,
        }
    }

    /// Where this side has `uid`, its parent replaced by its nearest kept ancestor.
    fn place(&self, uid: Uuid, keep: &BTreeSet<Uuid>) -> Option<Place> {
        let row = self.rows.get(&uid)?;
        let mut up = row.parent;
        while let Some(parent) = up {
            if keep.contains(&parent) {
                return Some(Place::Under { parent });
            }
            up = self.rows.get(&parent).and_then(|r| r.parent);
        }
        Some(Place::Top { binder: row.binder })
    }

    /// The kept items under each place on this side, in this side's order.
    fn children(&self, keep: &BTreeSet<Uuid>) -> HashMap<Place, Vec<Uuid>> {
        let mut out: HashMap<Place, Vec<Uuid>> = HashMap::new();
        for &uid in &self.order {
            if !keep.contains(&uid) {
                continue;
            }
            if let Some(place) = self.place(uid, keep) {
                out.entry(place).or_default().push(uid);
            }
        }
        out
    }

    /// How each item read on this side, with the binder it read in.
    fn readings(&self) -> HashMap<Uuid, (Uuid, Reading)> {
        let mut out = HashMap::new();
        for (binder, ids) in &self.lists {
            let stream = ids.iter().map(|u| {
                let kind = self.rows.get(u).map(|r| r.kind).unwrap_or_default();
                (*u, kind)
            });
            for (uid, reading) in read_stream(stream) {
                out.insert(uid, (*binder, reading));
            }
        }
        out
    }
}

/// Everything the merge reads, prepared once.
struct Ctx<'a> {
    keep: &'a BTreeSet<Uuid>,
    choices: &'a BTreeMap<Uuid, Side>,
    kinds: &'a BTreeMap<Uuid, ItemKind>,
    binders: &'a [Uuid],
    binder_set: HashSet<Uuid>,
    base: Option<View>,
    mine: View,
    other: View,
    mine_readings: HashMap<Uuid, (Uuid, Reading)>,
    other_readings: HashMap<Uuid, (Uuid, Reading)>,
}

impl<'a> Ctx<'a> {
    fn new(input: &OrderInput<'a>) -> Self {
        let mine = View::new(input.mine);
        let other = View::new(input.other);
        Ctx {
            keep: input.keep,
            choices: input.choices,
            kinds: input.kinds,
            binders: input.binders,
            binder_set: input.binders.iter().copied().collect(),
            base: input.base.map(View::new),
            mine_readings: mine.readings(),
            other_readings: other.readings(),
            mine,
            other,
        }
    }

    /// A place an item can be written at: under a kept item, or at the top of a merged
    /// binder.
    fn valid(&self, place: &Place) -> bool {
        match place {
            Place::Top { binder } => self.binder_set.contains(binder),
            Place::Under { .. } => true,
        }
    }

    fn mine_place(&self, uid: Uuid) -> Option<Place> {
        self.mine.place(uid, self.keep).filter(|p| self.valid(p))
    }

    fn other_place(&self, uid: Uuid) -> Option<Place> {
        self.other.place(uid, self.keep).filter(|p| self.valid(p))
    }

    /// The merged kind of an item.
    fn kind(&self, uid: Uuid) -> ItemKind {
        self.kinds
            .get(&uid)
            .copied()
            .or_else(|| self.mine.rows.get(&uid).map(|r| r.kind))
            .or_else(|| self.other.rows.get(&uid).map(|r| r.kind))
            .unwrap_or_default()
    }

    /// Rule 2: every kept item's place, as a three-way scalar.
    fn locations(
        &self,
        conflicts: &mut Vec<MoveConflict>,
        notices: &mut Vec<OrderNotice>,
    ) -> BTreeMap<Uuid, (Place, From)> {
        let mut locs = BTreeMap::new();
        for &uid in self.keep {
            let chosen = match (self.mine_place(uid), self.other_place(uid)) {
                (Some(m), Some(o)) if m == o => (m, From::Both),
                (Some(m), Some(o)) => match &self.base {
                    // No base to say who moved: mine stands (the binder's notice says so).
                    None => (m, From::Mine),
                    Some(base) => {
                        let b = base.place(uid, self.keep);
                        if b == Some(m) {
                            (o, From::Other)
                        } else if b == Some(o) {
                            (m, From::Mine)
                        } else {
                            let side = self.choices.get(&uid).copied().unwrap_or(Side::Mine);
                            conflicts.push(MoveConflict {
                                uid,
                                base: b,
                                mine: m,
                                other: o,
                                chosen: side,
                            });
                            match side {
                                Side::Mine => (m, From::Mine),
                                Side::Other => (o, From::Other),
                            }
                        }
                    }
                },
                (Some(m), None) => (m, From::Mine),
                (None, Some(o)) => (o, From::Other),
                (None, None) => {
                    notices.push(OrderNotice::NoBinder { uid });
                    match self.binders.first() {
                        Some(&binder) => (Place::Top { binder }, From::Homeless),
                        None => continue,
                    }
                }
            };
            locs.insert(uid, chosen);
        }
        locs
    }

    /// Rule 2, cycles: an item the other side's place would put under its own descendant
    /// goes back to mine's place.
    ///
    /// Mine's places alone form a tree, and so do the other side's; a cycle mixes both, so
    /// it always holds an item that took the other side's place where mine had another one.
    /// The earliest such item in mine's stream is sent back, and the search repeats.
    fn refuse_cycles(
        &self,
        locs: &mut BTreeMap<Uuid, (Place, From)>,
        notices: &mut Vec<OrderNotice>,
    ) {
        while let Some(cycle) = find_cycle(locs) {
            let victim = cycle
                .iter()
                .copied()
                .filter(|u| locs.get(u).is_some_and(|(_, from)| *from == From::Other))
                .filter_map(|u| {
                    let index = self.mine.rows.get(&u)?.index;
                    Some((index, u, self.mine_place(u)?))
                })
                .min();
            if let Some((_, uid, place)) = victim {
                locs.insert(uid, (place, From::Mine));
                notices.push(OrderNotice::CycleRefused { uid });
                continue;
            }
            // Not reachable by the argument above; kept so that the loop always ends. The
            // smallest uid of the cycle goes to the top of its binder.
            let Some(uid) = cycle.iter().copied().min() else {
                break;
            };
            let home = [self.mine.rows.get(&uid), self.other.rows.get(&uid)]
                .into_iter()
                .flatten()
                .map(|r| r.binder)
                .find(|b| self.binder_set.contains(b))
                .or_else(|| self.binders.first().copied());
            match home {
                Some(binder) => {
                    locs.insert(uid, (Place::Top { binder }, From::Homeless));
                }
                None => {
                    locs.remove(&uid);
                }
            }
            notices.push(OrderNotice::CycleRefused { uid });
        }
    }

    /// Rules 3 and 4: the order of the siblings under every place.
    fn sibling_orders(&self, locs: &BTreeMap<Uuid, (Place, From)>) -> HashMap<Place, Vec<Uuid>> {
        let mut members: HashMap<Place, Vec<Uuid>> = HashMap::new();
        for (&uid, (place, _)) in locs {
            members.entry(*place).or_default().push(uid);
        }
        let mine_children = self.mine.children(self.keep);
        let other_children = self.other.children(self.keep);
        let base_children = self.base.as_ref().map(|b| b.children(self.keep));
        let none: Vec<Uuid> = Vec::new();

        let mut out = HashMap::new();
        for (place, items) in members {
            let mine_list = mine_children.get(&place).unwrap_or(&none);
            let other_list = other_children.get(&place).unwrap_or(&none);
            let (moved_mine, moved_other) = match &base_children {
                Some(base) => {
                    let base_list = base.get(&place).unwrap_or(&none);
                    (moved(base_list, mine_list), moved(base_list, other_list))
                }
                None => (HashSet::new(), HashSet::new()),
            };
            let from_mine = |u: Uuid| -> Option<usize> {
                let index = self.mine.rows.get(&u)?.index;
                match locs.get(&u)?.1 {
                    From::Mine => Some(index),
                    From::Both
                        if self.base.is_none()
                            || moved_mine.contains(&u)
                            || !moved_other.contains(&u) =>
                    {
                        Some(index)
                    }
                    From::Both | From::Other | From::Homeless => None,
                }
            };
            let order = arrange(&items, from_mine, other_list, |u| moved_mine.contains(&u));
            out.insert(place, order);
        }
        out
    }

    /// Rule 7: do the items both sides have stand differently in `binder` (another parent,
    /// another binder, or another relative order)?
    fn stands_differently(&self, binder: Uuid) -> bool {
        let common: Vec<Uuid> = self
            .keep
            .iter()
            .copied()
            .filter(|u| {
                let m = self.mine.rows.get(u).map(|r| r.binder);
                let o = self.other.rows.get(u).map(|r| r.binder);
                m.is_some() && o.is_some() && (m == Some(binder) || o == Some(binder))
            })
            .collect();
        if common
            .iter()
            .any(|&u| self.mine.place(u, self.keep) != self.other.place(u, self.keep))
        {
            return true;
        }
        let in_order = |view: &View| -> Vec<Uuid> {
            let mut ids: Vec<(usize, Uuid)> = common
                .iter()
                .filter_map(|u| view.rows.get(u).map(|r| (r.index, *u)))
                .collect();
            ids.sort_unstable();
            ids.into_iter().map(|(_, u)| u).collect()
        };
        in_order(&self.mine) != in_order(&self.other)
    }

    /// The items of `list` (binder `binder`) that read in a book, part or chapter that no
    /// side that had them in this binder read them in.
    fn misread(&self, binder: Uuid, list: &[Placed]) -> Vec<Uuid> {
        let present: HashSet<Uuid> = list.iter().map(|p| p.uid).collect();
        let mut out = Vec::new();
        for (uid, reading) in read_stream(list.iter().map(|p| (p.uid, p.kind))) {
            let mut seen = false;
            let mut agrees = false;
            for side in [&self.mine_readings, &self.other_readings] {
                if let Some((side_binder, side_reading)) = side.get(&uid)
                    && *side_binder == binder
                {
                    seen = true;
                    agrees |= reads_alike(&reading, side_reading, &present);
                }
            }
            if seen && !agrees {
                out.push(uid);
            }
        }
        out
    }

    /// Rule 8: hold the merged list of `binder` to the writing model, falling back to
    /// mine's order for it when it misreads.
    fn hold_to_model(
        &self,
        binder: Uuid,
        merged: Vec<Placed>,
        locs: &BTreeMap<Uuid, (Place, From)>,
        notices: &mut Vec<OrderNotice>,
    ) -> Vec<Placed> {
        let bad = self.misread(binder, &merged);
        if bad.is_empty() {
            return merged;
        }
        let kept = self.mine_kept(binder, &merged, locs);
        if kept == merged {
            notices.push(OrderNotice::ReadingChanged { binder, items: bad });
            return merged;
        }
        let still = self.misread(binder, &kept);
        notices.push(OrderNotice::ModelKeptMine { binder, moved: bad });
        if !still.is_empty() {
            notices.push(OrderNotice::ReadingChanged {
                binder,
                items: still,
            });
        }
        kept
    }

    /// The same items as `merged`, in mine's order for this binder: every item mine has in
    /// it, under a parent that is still here or at the top, hangs where mine has it, in
    /// mine's order; every other item keeps its merged parent and goes after its nearest
    /// earlier sibling in the merged order.
    fn mine_kept(
        &self,
        binder: Uuid,
        merged: &[Placed],
        locs: &BTreeMap<Uuid, (Place, From)>,
    ) -> Vec<Placed> {
        let present: HashSet<Uuid> = merged.iter().map(|p| p.uid).collect();
        let top = Place::Top { binder };
        let mut place_of: HashMap<Uuid, (Place, Option<usize>)> = HashMap::new();
        let mut members: HashMap<Place, Vec<Uuid>> = HashMap::new();
        for p in merged {
            let uid = p.uid;
            let entry = match self.mine.rows.get(&uid) {
                // Where mine has it, when that place is here: at the top, or
                // under its own parent. An item whose parent mine has went
                // elsewhere keeps its merged place, which is one a side has
                // it in; hung under a further ancestor, it would stand where
                // neither side put it.
                Some(row)
                    if row.binder == binder
                        && row.parent.is_none_or(|parent| present.contains(&parent)) =>
                {
                    let place = match row.parent {
                        Some(parent) => Place::Under { parent },
                        None => top,
                    };
                    (place, Some(row.index))
                }
                _ => {
                    let place = match locs.get(&uid) {
                        Some((Place::Under { parent }, _)) if present.contains(parent) => {
                            Place::Under { parent: *parent }
                        }
                        _ => top,
                    };
                    (place, None)
                }
            };
            place_of.insert(uid, entry);
            members.entry(entry.0).or_default().push(uid);
        }
        let mut siblings = HashMap::new();
        for (place, items) in members {
            let order = arrange(
                &items,
                |u| place_of.get(&u).and_then(|e| e.1),
                &items,
                |_| false,
            );
            siblings.insert(place, order);
        }
        let mut out = emit(binder, &siblings, |u| self.kind(u));
        // Mine's ancestors are mine's own items, and every other item hangs from an item
        // above it in the merged order, so every item is reached; this keeps the binder's
        // item set whole should that ever fail.
        let reached: HashSet<Uuid> = out.iter().map(|p| p.uid).collect();
        for p in merged {
            debug_assert!(reached.contains(&p.uid), "mine's order lost {}", p.uid);
            if !reached.contains(&p.uid) {
                out.push(Placed { indent: 0, ..*p });
            }
        }
        out
    }
}

/// A cycle of `Under` places, if any, as the items on it.
fn find_cycle(locs: &BTreeMap<Uuid, (Place, From)>) -> Option<Vec<Uuid>> {
    // 1: on the walk in progress; 2: known to reach the top of a binder or a dead end.
    let mut state: HashMap<Uuid, u8> = HashMap::new();
    for &start in locs.keys() {
        if state.contains_key(&start) {
            continue;
        }
        let mut path = Vec::new();
        let mut cur = Some(start);
        while let Some(uid) = cur {
            match state.get(&uid) {
                Some(2) => break,
                Some(_) => {
                    let at = path.iter().position(|u| *u == uid).unwrap_or(0);
                    return Some(path[at..].to_vec());
                }
                None => {}
            }
            state.insert(uid, 1);
            path.push(uid);
            cur = match locs.get(&uid) {
                Some((Place::Under { parent }, _)) => Some(*parent),
                _ => None,
            };
        }
        for uid in path {
            state.insert(uid, 2);
        }
    }
    None
}

/// The items of `side` that this side moved or added relative to `base`: those outside
/// one longest run of `side` that keeps base's order.
fn moved(base: &[Uuid], side: &[Uuid]) -> HashSet<Uuid> {
    let base_pos: HashMap<Uuid, usize> = base.iter().enumerate().map(|(i, u)| (*u, i)).collect();
    let common: Vec<(Uuid, usize)> = side
        .iter()
        .filter_map(|u| base_pos.get(u).map(|p| (*u, *p)))
        .collect();
    let positions: Vec<usize> = common.iter().map(|(_, p)| *p).collect();
    let stayed: HashSet<Uuid> = longest_increasing(&positions)
        .into_iter()
        .filter_map(|i| common.get(i).map(|(u, _)| *u))
        .collect();
    side.iter()
        .copied()
        .filter(|u| !stayed.contains(u))
        .collect()
}

/// Indices into `seq` of one longest strictly increasing subsequence (patience sorting,
/// so a binder of thousands of siblings costs n log n, not n squared). Deterministic.
fn longest_increasing(seq: &[usize]) -> Vec<usize> {
    let mut tails: Vec<usize> = Vec::new();
    let mut back: Vec<Option<usize>> = vec![None; seq.len()];
    for (i, &value) in seq.iter().enumerate() {
        let k = tails.partition_point(|&t| seq.get(t).is_some_and(|&v| v < value));
        if k > 0 {
            back[i] = tails.get(k - 1).copied();
        }
        if k == tails.len() {
            tails.push(i);
        } else {
            tails[k] = i;
        }
    }
    let mut out = Vec::new();
    let mut cur = tails.last().copied();
    while let Some(i) = cur {
        out.push(i);
        cur = back.get(i).copied().flatten();
    }
    out.reverse();
    out
}

/// One parent's children in order.
///
/// `skeleton` gives the items whose position is mine's, with mine's rank: they keep mine's
/// order. Every other item of `members` that `guide` (the other side's order) holds goes
/// right after its nearest earlier member in `guide`, or first; past any skeleton item
/// right there that `eager` says mine moved or added, so mine's come first at a shared
/// spot. Members in neither go last, in uid order.
fn arrange(
    members: &[Uuid],
    skeleton: impl Fn(Uuid) -> Option<usize>,
    guide: &[Uuid],
    eager: impl Fn(Uuid) -> bool,
) -> Vec<Uuid> {
    let member_set: HashSet<Uuid> = members.iter().copied().collect();
    let mut ranked: Vec<(usize, Uuid)> = members
        .iter()
        .filter_map(|&u| skeleton(u).map(|r| (r, u)))
        .collect();
    ranked.sort_unstable();
    let mut seq: Vec<Uuid> = ranked.into_iter().map(|(_, u)| u).collect();
    let in_skeleton: HashSet<Uuid> = seq.iter().copied().collect();
    let mut placed = in_skeleton.clone();

    let mut anchor: Option<Uuid> = None;
    for &uid in guide {
        if !member_set.contains(&uid) {
            continue;
        }
        if !placed.contains(&uid) {
            let mut at = anchor
                .and_then(|a| seq.iter().position(|x| *x == a))
                .map_or(0, |p| p + 1);
            while seq
                .get(at)
                .is_some_and(|x| in_skeleton.contains(x) && eager(*x))
            {
                at += 1;
            }
            seq.insert(at, uid);
            placed.insert(uid);
        }
        anchor = Some(uid);
    }

    let mut rest: Vec<Uuid> = members
        .iter()
        .copied()
        .filter(|u| !placed.contains(u))
        .collect();
    rest.sort_unstable();
    seq.extend(rest);
    seq
}

/// Write one binder's list by walking the merged tree from its top level; each item's
/// indent is its depth.
fn emit(
    binder: Uuid,
    siblings: &HashMap<Place, Vec<Uuid>>,
    kind: impl Fn(Uuid) -> ItemKind,
) -> Vec<Placed> {
    let mut out = Vec::new();
    let mut visited: HashSet<Uuid> = HashSet::new();
    let mut stack: Vec<(Uuid, i64)> = Vec::new();
    if let Some(top) = siblings.get(&Place::Top { binder }) {
        stack.extend(top.iter().rev().map(|u| (*u, 0)));
    }
    while let Some((uid, depth)) = stack.pop() {
        if !visited.insert(uid) {
            continue;
        }
        out.push(Placed {
            uid,
            indent: depth,
            kind: kind(uid),
        });
        if let Some(children) = siblings.get(&Place::Under { parent: uid }) {
            stack.extend(children.iter().rev().map(|u| (*u, depth + 1)));
        }
    }
    out
}

/// Read a binder's stream through the writing model's state machine: the book, part and
/// chapter each item sits in. An opener sits in what it opens; a book's end marker sits in
/// the book it closes, and nothing after it is in that book.
fn read_stream(stream: impl Iterator<Item = (Uuid, ItemKind)>) -> Vec<(Uuid, Reading)> {
    let mut open = Reading::default();
    let mut out = Vec::new();
    for (uid, kind) in stream {
        match kind {
            ItemKind::OpensBook => {
                open = Reading {
                    book: Some(uid),
                    part: None,
                    chapter: None,
                };
                out.push((uid, open));
            }
            ItemKind::ClosesBook => {
                out.push((
                    uid,
                    Reading {
                        book: open.book,
                        part: None,
                        chapter: None,
                    },
                ));
                open = Reading::default();
            }
            ItemKind::OpensPart => {
                open.part = Some(uid);
                open.chapter = None;
                out.push((uid, open));
            }
            ItemKind::OpensChapter => {
                open.chapter = Some(uid);
                out.push((uid, open));
            }
            ItemKind::Plain => out.push((uid, open)),
        }
    }
    out
}

/// Does `merged` read as `side` did? A container the side named that is no longer in this
/// binder says nothing either way; any other difference counts.
fn reads_alike(merged: &Reading, side: &Reading, present: &HashSet<Uuid>) -> bool {
    [
        (merged.book, side.book),
        (merged.part, side.part),
        (merged.chapter, side.chapter),
    ]
    .into_iter()
    .all(|(m, s)| match s {
        None => m.is_none(),
        Some(head) => !present.contains(&head) || m == Some(head),
    })
}

/// Every way `outcome` breaks the invariants [`merge_order`] promises, in words; empty
/// when it keeps them all.
fn outcome_faults(input: &OrderInput<'_>, outcome: &OrderOutcome) -> Vec<String> {
    let mut faults = Vec::new();
    let listed: Vec<Uuid> = outcome.binders.iter().map(|b| b.binder).collect();
    if listed != input.binders {
        faults.push(format!("binders {listed:?} instead of {:?}", input.binders));
    }
    let mut count: BTreeMap<Uuid, usize> = BTreeMap::new();
    for list in &outcome.binders {
        let mut prev: Option<i64> = None;
        for p in &list.items {
            *count.entry(p.uid).or_default() += 1;
            if p.indent < 0 {
                faults.push(format!("{} at negative indent {}", p.uid, p.indent));
            }
            match prev {
                None if p.indent != 0 => faults.push(format!(
                    "binder {} starts at indent {}",
                    list.binder, p.indent
                )),
                Some(before) if p.indent > before + 1 => faults.push(format!(
                    "{} jumps from indent {before} to {}",
                    p.uid, p.indent
                )),
                _ => {}
            }
            prev = Some(p.indent);
        }
    }
    for (uid, n) in &count {
        if *n > 1 {
            faults.push(format!("{uid} appears {n} times"));
        }
        if !input.keep.contains(uid) {
            faults.push(format!("{uid} is not kept"));
        }
    }
    if !input.binders.is_empty() {
        for uid in input.keep {
            if !count.contains_key(uid) {
                faults.push(format!("{uid} is lost"));
            }
        }
    }
    faults
}

#[cfg(test)]
#[path = "order_tests.rs"]
mod tests;
