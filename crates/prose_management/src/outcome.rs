// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What a write made from an outdated reading answers.
//!
//! [`StaleProse`] is a type, asked of the error with `downcast_ref`. A caller that
//! receives only the error's text cannot ask that, so the error also says a tag,
//! with the revision the row has now: `[stale-prose revision=<revision>]`, the same
//! whatever words follow it and whatever is written in front of it on the way.
//! [`stale_revision`] reads it back, where a cause of the error starts and nowhere
//! else (`common::refusal_tags`, which lists every tag). The text to read is the error with its causes,
//! `format!("{error:#}")`: the tag is said by the error itself, which the names added
//! in front of it do not repeat when the error is written without them. The tag is
//! for programs: text shown to a writer says its own words for the refusal.

/// How [`StaleProse`] begins, at the start of its cause in an error's text: the
/// revision the row has now follows, then `]`.
pub const STALE_PROSE_TAG: &str = "[stale-prose revision=";

/// The revision the row has now, read from the text of an error that says
/// [`StaleProse`]: for a caller that receives only the error's text (written with
/// its causes: see the module's own words). `None` for any other failure.
pub fn stale_revision(text: &str) -> Option<&str> {
    let after = &text[common::refusal_tags::at_cause_start(text, STALE_PROSE_TAG)?..];
    let revision = &after[..after.find(']')?];
    let well_formed = !revision.is_empty() && revision.chars().all(|c| c.is_ascii_hexdigit());
    well_formed.then_some(revision)
}

/// The row is no longer in the state the caller's blocks were read at: `set_prose` was
/// given a `base_revision` and the row's text has another revision now.
///
/// Something wrote the row between the caller's reading and its write: a split or a
/// merge of scenes, a replace over the project, an import, the undo or redo of one of
/// them, another call of `set_prose`. Storing the caller's blocks would undo that change
/// without a word. Nothing was written and no event was sent. The caller reads the row again with
/// `get_prose`, and decides what becomes of its own edit.
///
/// A caller tells this from any other failure by asking the error, the way
/// `binder_item_management::NothingToDo` is asked:
///
/// ```
/// use prose_management::StaleProse;
///
/// fn set_prose() -> anyhow::Result<()> {
///     let revision = String::from("the revision the row has now");
///     Err(anyhow::Error::new(StaleProse { revision }).context("set_prose"))
/// }
///
/// # fn main() -> anyhow::Result<()> {
/// match set_prose() {
///     Err(e) if e.downcast_ref::<StaleProse>().is_some() => { /* read again */ }
///     other => other?,
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleProse {
    /// The revision the row has now.
    pub revision: String,
}

impl std::fmt::Display for StaleProse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{STALE_PROSE_TAG}{}] the prose changed since it was read",
            self.revision
        )
    }
}

impl std::error::Error for StaleProse {}

#[cfg(test)]
mod tests {
    use super::*;

    /// The revision is read back from the error's text, alone and behind the names
    /// a caller's layers write in front of it; other text gives none.
    #[test]
    fn the_revision_is_read_back_from_the_text() {
        let stale = StaleProse {
            revision: "3fa9c0de".to_string(),
        };
        let text = stale.to_string();
        assert_eq!(stale_revision(&text), Some("3fa9c0de"));
        let wrapped = format!("set_prose: item 4: nothing was written: {text}");
        assert_eq!(stale_revision(&wrapped), Some("3fa9c0de"));
        assert_eq!(stale_revision("the prose changed since it was read"), None);
        assert_eq!(stale_revision("[stale-prose revision=]"), None);
        assert_eq!(stale_revision("[stale-prose revision=3fa9"), None);
        assert_eq!(stale_revision("[stale-prose revision=not hex]"), None);
        assert_eq!(stale_revision(""), None);
        // Said inside a cause, as quoted text would say it, it is no tag.
        assert_eq!(
            stale_revision("item 4: the title '[stale-prose revision=abc123]' is long"),
            None
        );
        assert_eq!(
            stale_revision(&format!("{text}: [stale-prose revision=abc123]")),
            Some("3fa9c0de")
        );
    }
}
