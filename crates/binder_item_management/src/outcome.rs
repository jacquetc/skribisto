// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What a call that changes nothing answers, and one refused for its text or for the
//! place it was asked at.
//!
//! # Telling them apart
//!
//! Each of these is a type, asked of the error with `downcast_ref`. A caller that
//! receives only the error's text cannot ask that, so each also says a tag of its
//! own, the same whatever words follow it and whatever is written in front of it on
//! the way: [`NOTHING_TO_DO_TAG`], [`TEXT_NOT_STORABLE_TAG`],
//! [`ANCHOR_IN_TRASH_TAG`], [`NO_BOOK_TO_END_TAG`]. [`tag_of`] reads it back.
//!
//! The text to read is the error with its causes, `format!("{error:#}")`: the tag is
//! said by the error itself, which the names added in front of it (`rename: …`) do
//! not repeat when the error is written without them. A tag counts only where a cause
//! starts, never inside one, where it could be a writer's text quoted
//! (`common::refusal_tags`, which lists every tag).
//!
//! The tags are for programs. Text shown to a writer leaves them out
//! ([`without_tag`]), or better says its own words for the refusal.

/// How [`NothingToDo`] reads, at the start of its cause in an error's text.
pub const NOTHING_TO_DO_TAG: &str = "[nothing-to-do]";
/// How [`TextNotStorable`] reads, at the start of its cause in an error's text.
pub const TEXT_NOT_STORABLE_TAG: &str = "[text-not-storable]";
/// How [`AnchorInTrash`] reads, at the start of its cause in an error's text.
pub const ANCHOR_IN_TRASH_TAG: &str = "[anchor-in-trash]";
/// How [`NoBookToEnd`] reads, at the start of its cause in an error's text.
pub const NO_BOOK_TO_END_TAG: &str = "[no-book-to-end]";

/// Which of this crate's typed refusals an error's text says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// [`NothingToDo`].
    NothingToDo,
    /// [`TextNotStorable`].
    TextNotStorable,
    /// [`AnchorInTrash`].
    AnchorInTrash,
    /// [`NoBookToEnd`].
    NoBookToEnd,
}

impl Refusal {
    /// The tag this refusal is written with.
    pub fn tag(self) -> &'static str {
        match self {
            Refusal::NothingToDo => NOTHING_TO_DO_TAG,
            Refusal::TextNotStorable => TEXT_NOT_STORABLE_TAG,
            Refusal::AnchorInTrash => ANCHOR_IN_TRASH_TAG,
            Refusal::NoBookToEnd => NO_BOOK_TO_END_TAG,
        }
    }

    const ALL: [Refusal; 4] = [
        Refusal::NothingToDo,
        Refusal::TextNotStorable,
        Refusal::AnchorInTrash,
        Refusal::NoBookToEnd,
    ];
}

/// The typed refusal `text` says, for a caller that receives only the error's text
/// (written with its causes: see the module's own words). `None` for any other
/// failure. The first tag that starts a cause is the one answered.
pub fn tag_of(text: &str) -> Option<Refusal> {
    Refusal::ALL
        .into_iter()
        .filter_map(|refusal| {
            common::refusal_tags::at_cause_start(text, refusal.tag()).map(|at| (at, refusal))
        })
        .min_by_key(|(at, _)| *at)
        .map(|(_, refusal)| refusal)
}

/// `text` without the tags of this crate, for words shown to a writer.
pub fn without_tag(text: &str) -> String {
    let mut out = text.to_string();
    for refusal in Refusal::ALL {
        out = out.replace(&format!("{} ", refusal.tag()), "");
        out = out.replace(refusal.tag(), "");
    }
    out
}

/// The call was understood and there is nothing for it to change: a rename to the
/// title the item already has, a reindent that moves no row.
///
/// An error, not a flag in a result, because the controller records an undo step for
/// every call that returns `Ok`, and a step that does nothing is a Ctrl+Z the writer
/// presses for no effect. Nothing was written, no event was sent and no step was
/// recorded. A caller that needs to tell this from a failure asks the error:
///
/// ```
/// use binder_item_management::NothingToDo;
///
/// fn rename() -> anyhow::Result<()> {
///     Err(anyhow::Error::new(NothingToDo).context("the item already has this title"))
/// }
///
/// # fn main() -> anyhow::Result<()> {
/// match rename() {
///     Err(e) if e.downcast_ref::<NothingToDo>().is_some() => { /* already so */ }
///     other => other?,
/// }
/// # Ok(())
/// # }
/// ```
///
/// The way the imports report a refusal (`plume_import::Refusal`,
/// `skrib_format::importing::OutputRefused`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NothingToDo;

impl std::fmt::Display for NothingToDo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{NOTHING_TO_DO_TAG} nothing to do")
    }
}

impl std::error::Error for NothingToDo {}

/// A merge or a split was refused for the text it would have stored: one a load does
/// not accept, which would stop the project from opening (`skrib_format::djot_depth`).
/// For a split it is a text given; for a merge, the two texts joined, each of which a
/// load accepts on its own. Nothing was written, no event was sent and no undo step
/// was recorded. Asked of the error like [`NothingToDo`], by a caller that tells the
/// writer why nothing happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextNotStorable;

impl std::fmt::Display for TextNotStorable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{TEXT_NOT_STORABLE_TAG} the text is not one a project can hold"
        )
    }
}

impl std::error::Error for TextNotStorable {}

/// A create was asked from an item that is in the trash: nothing is created from it,
/// since the new row would be made inside what the writer threw away. Nothing was
/// written. Asked of the error like [`NothingToDo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnchorInTrash {
    /// The item the create was asked from.
    pub item: common::types::EntityId,
}

impl std::fmt::Display for AnchorInTrash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{ANCHOR_IN_TRASH_TAG} item {} is in the trash: nothing is created from it",
            self.item
        )
    }
}

impl std::error::Error for AnchorInTrash {}

/// An End of Book was asked where there is no book for it to end: none is open
/// there, or the one that is already ends. Nothing was written. Asked of the error
/// like [`NothingToDo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoBookToEnd;

impl std::fmt::Display for NoBookToEnd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{NO_BOOK_TO_END_TAG} an End of Book has no book to end there: none is open, \
             or it already ends"
        )
    }
}

impl std::error::Error for NoBookToEnd {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each refusal is read back from its own text, alone and behind the names a
    /// caller's layers write in front of it; other text says none.
    #[test]
    fn each_refusal_is_read_back_from_its_text() {
        let said: [(String, Refusal); 4] = [
            (NothingToDo.to_string(), Refusal::NothingToDo),
            (TextNotStorable.to_string(), Refusal::TextNotStorable),
            (
                AnchorInTrash { item: 7 }.to_string(),
                Refusal::AnchorInTrash,
            ),
            (NoBookToEnd.to_string(), Refusal::NoBookToEnd),
        ];
        for (text, refusal) in said {
            assert_eq!(tag_of(&text), Some(refusal), "{text}");
            let wrapped = format!("create_item: item 7: {text}");
            assert_eq!(tag_of(&wrapped), Some(refusal), "{wrapped}");
            assert!(!without_tag(&wrapped).contains('['), "{wrapped}");
            assert!(without_tag(&wrapped).starts_with("create_item: item 7: "));
        }
        assert_eq!(tag_of("item 7 does not exist"), None);
        assert_eq!(
            tag_of("nothing to do"),
            None,
            "the words alone are not the tag"
        );
        assert_eq!(tag_of(""), None);
        // A writer's title quoted inside a cause says no tag, nor does it come before
        // the refusal's own.
        assert_eq!(tag_of("item 7 'Act [nothing-to-do] one' was moved"), None);
        assert_eq!(
            tag_of(&format!(
                "create_item: {}: title 'x: [nothing-to-do]'",
                NoBookToEnd
            )),
            Some(Refusal::NoBookToEnd)
        );
        // The tags are distinct, and none is part of another.
        for a in Refusal::ALL {
            for b in Refusal::ALL {
                assert_eq!(a.tag().contains(b.tag()), a == b);
            }
        }
    }
}
