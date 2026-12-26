// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! How a refusal is told in the text of an error, and the one list of the tags that
//! tell them.
//!
//! A typed refusal is a type, asked of the error with `downcast_ref`. A caller that
//! receives only the error's text cannot ask that, so the error also says a tag: a name
//! in square brackets, the same whatever words follow it and whatever names the layers
//! on the way write in front of it (`rename: `, `set_prose: item 4: `).
//!
//! # Where a tag counts
//!
//! A tag counts only where a cause of the error starts: at the start of the text, or
//! right after the `": "` that the layers and `{error:#}` put between causes. Text a
//! writer typed can hold anything, a tag's spelling included, and an error may quote
//! such text (a title, a folder's name, a path); one said in the middle of a cause is
//! not a tag. The first tag at the start of a cause is the error's, and the only one
//! answered ([`at_cause_start`]): the refusal's own cause comes before any text it
//! quotes, and a path said after its tag may spell another.
//!
//! Two kinds of tag are read differently, by where they are said. The tags of the
//! binder and of prose are said by an error that callers name on the way
//! (`rename: [nothing-to-do] …`), so they are read where a cause starts. The tags of
//! the copies are the error's own text, by construction (`copy_management::copies`),
//! and a synchronous use case of the copies is called through `frontend::commands`
//! with no name written in front of its error. They are read at the very start of the
//! text and nowhere else ([`opens`], [`path_after`]), so no words quoted after them,
//! nor in front of them by a caller, are ever taken for one.
//!
//! A long operation that fails reports that text, with nothing in front of it, in
//! three places, and only there: the `error` of its final event (its `detail` is the
//! same text with the causes after it, `{error:#}`), the text of
//! `OperationStatus::Failed`, and the `reason` of `OperationError::Failed`
//! (`crate::long_operation`; its `detail` is the text with the causes). The error a
//! typed `get_<use_case>_result` returns is not one of them: a caller names it on the
//! way (`getting replace_with_copy result: operation failed: [copies-no-place]`), and
//! no tag opens its text. A caller that polls downcasts that error to
//! `OperationError` and, for `Failed`, reads the tag from `reason`.
//!
//! A refusal about a path says the tag, a space, then the path written as a JSON
//! string: in double quotes, with `"`, `\` and control characters escaped
//! ([`with_path`]). A path can hold any character, a closing bracket and `": "`
//! included, so it is neither put inside the brackets nor left bare: written so, it
//! ends where its closing quote does, and the causes that follow it when the error is
//! written with them (`{error:#}`, `[tag] "path": cause`) are never read as part of
//! it. What led to the refusal is the error's cause, so the error's own text
//! (`{error}`) and the text with its causes read alike ([`path_after`]).
//!
//! # The tags
//!
//! Every tag, and where it is said:
//!
//! - `binder_item_management::outcome`: `[nothing-to-do]`, `[text-not-storable]`,
//!   `[anchor-in-trash]`, `[no-book-to-end]`.
//! - `prose_management::outcome`: `[stale-prose revision=<revision>]`.
//! - `copy_management::copies`, each followed by a path: `[copies-cancelled]` (no
//!   path), `[copies-kept-at]`, `[copies-incoming-kept-at]`, `[copies-same-file]`,
//!   `[copies-busy]`,
//!   `[copies-in-doubt]`, `[copies-cannot-swap]`, `[copies-inside-project]` (also of
//!   a presence file's project path, `copy_management::staged`),
//!   `[copies-keep-failed]`, `[copies-not-on-this-computer]`,
//!   `[copies-project-unreadable]`, `[copies-set-aside-failed]` (followed by the
//!   folder versions are set aside in), `[copies-not-written]`,
//!   `[copies-scratch-failed]` (followed by the folder scratch folders are made in;
//!   also said by `copy_management::staged` when it cannot copy what it looks at),
//!   `[copies-too-large]` (said by `copy_management::staged` of a copy larger than a
//!   project is read up to),
//!   `[copies-cancelled-after-recovery]`, `[copies-cancelled-after-recovery-kept-at]`;
//!   and what a caller sent
//!   that cannot be acted on: `[copies-no-place]` (no path), `[copies-unpaired-answers]`
//!   (no path), `[copies-not-an-answer]` (followed by the conflict's key),
//!   `[copies-not-a-device-id]` (followed by what was given; said by
//!   `copy_management::staged` of a presence file). And `[copies-doubtful]`, followed by
//!   the reasons as JSON, of a copy whose tags or other links may be wrong.
//! - `copy_management::use_cases::write_shared_copy_uc`, each followed by a path or by
//!   nothing: `[shared-copy-target-changed]`, `[shared-copy-onto-project]`,
//!   `[shared-copy-onto-folder]`, `[shared-copy-not-saved]`, `[shared-copy-of-backup]`,
//!   `[shared-copy-source-not-saved]`, `[shared-copy-not-written]`,
//!   `[shared-copy-no-folder]` (followed by the folder that is not there).
//! - `link_management::linking`, the steps of an exchange with another device, read
//!   as the copies' tags are (they open the text). Followed by nothing:
//!   `[link-cancelled]`, `[link-cancelled-after-sent]`, `[link-receipt-unconfirmed]`,
//!   `[link-handshake-refused]`, `[link-too-many-connections]`,
//!   `[link-ended-without-result]`, `[link-local-error]`, `[link-session-closed]`, `[link-too-many-attempts]`,
//!   `[link-expired]`, `[link-wrong-code]`, `[link-timed-out]`, `[link-peer-gone]`,
//!   `[link-frame-too-large]`, `[link-transfer-damaged]`,
//!   `[link-unexpected-message]`, `[link-no-private-address]`, `[link-not-a-code]`
//!   (a code is never quoted), `[link-other-version]`, `[link-copy-too-large]`,
//!   `[link-no-allowed-address]`, `[link-peer-declined]` (the other device's writer
//!   chose not to go on), `[link-unanswered]` (a writer did not answer in the time
//!   the other side waits).
//!   Followed by an address: `[link-unreachable]` (no answer at all: the network, or
//!   the permission to use it; never a wrong code), `[link-not-private-address]`,
//!   `[link-not-an-address]` (the entry of `allowed_addresses` as given).
//!   Followed by a path: `[link-copy-unreadable]`, `[link-copy-changed]`, `[link-other-project]`,
//!   `[link-state-unreadable]`.
//!   Followed by a session id: `[link-no-session]`, `[link-busy]` (the session
//!   already open), `[link-not-confirmed]`, `[link-wrong-step]`. Followed by the
//!   name of the field: `[link-no-place]`.
//!
//! Four refusals outside this convention keep their own form, a name and a colon
//! in front of a path, and their own readers: `save-as-target-changed:`,
//! `save-as-folder-holds-files:` and `save-as-name-kept-for-list:`
//! (`work_management::use_cases::save_as_uc`), and `zip-too-large:`
//! (`skrib_format::zip_io`).
//!
//! The tags are for programs. Text shown to a writer says its own words for each
//! refusal, and may show what led to it ([`reason_after`], read from the error with
//! its causes, which a failed long operation sends as its `detail`).
//!
//! Hand-written, not generated.

/// Where `tag` ends in `text`, when it is the error's tag: the first tag that starts a
/// cause (at the start of the text, or right after `": "`). `None` when the first tag
/// is another, or when no cause starts with one. A tag that only follows the first,
/// in a path or in words quoted after it, is never the error's.
pub fn at_cause_start(text: &str, tag: &str) -> Option<usize> {
    let first = cause_starts(text).find(|&at| starts_a_tag(&text[at..]))?;
    text[first..].starts_with(tag).then_some(first + tag.len())
}

/// Where the causes of `text` start: its start, and right after each `": "`.
fn cause_starts(text: &str) -> impl Iterator<Item = usize> + '_ {
    std::iter::once(0).chain(text.match_indices(": ").map(|(at, _)| at + 2))
}

/// Whether `text` starts with what a tag looks like: `[`, a name of lower-case letters
/// and hyphens, then `]` or a space.
fn starts_a_tag(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('[') else {
        return false;
    };
    let name = rest
        .find(|c: char| !(c.is_ascii_lowercase() || c == '-'))
        .unwrap_or(rest.len());
    name > 0 && matches!(rest[name..].chars().next(), Some(']' | ' '))
}

/// The text of a refusal told by `tag` about `path`: the tag, a space and the path
/// as a JSON string, which nothing after it can be read into.
pub fn with_path(tag: &str, path: &str) -> String {
    let quoted = serde_json::to_string(path).unwrap_or_else(|_| format!("{path:?}"));
    format!("{tag} {quoted}")
}

/// Whether `text` is the refusal told by `tag`: one of the copies' tags, which are the
/// error's own text and so open it (see the module note). The tag is followed by the
/// end of the text, a space or the `:` of a cause.
pub fn opens(text: &str, tag: &str) -> bool {
    text.strip_prefix(tag)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', ':']))
}

/// The path a refusal told by `tag` is about: the JSON string that follows the tag
/// opening the text ([`opens`]), the spaces after the tag skipped. Whatever follows the
/// string (the causes of `{error:#}`) is not read. `None` when the text is not that
/// refusal, or when no string follows the tag.
pub fn path_after(text: &str, tag: &str) -> Option<String> {
    if !opens(text, tag) {
        return None;
    }
    let rest = text[tag.len()..].trim_start_matches(' ');
    serde_json::Deserializer::from_str(rest)
        .into_iter::<String>()
        .next()?
        .ok()
}

/// What led to the refusal told by `tag`, from the text of the error with its causes
/// (`{error:#}`): what follows the path, after the `": "` that opens its first cause.
/// `None` when the text is not that refusal, or says nothing after the path.
pub fn reason_after(text: &str, tag: &str) -> Option<String> {
    if !opens(text, tag) {
        return None;
    }
    let rest = text[tag.len()..].trim_start_matches(' ');
    let mut strings = serde_json::Deserializer::from_str(rest).into_iter::<String>();
    let rest = match strings.next() {
        Some(Ok(_)) => &rest[strings.byte_offset()..],
        // A tag with no path: its causes follow it.
        _ => rest,
    };
    let reason = rest.strip_prefix(": ")?.trim();
    (!reason.is_empty()).then(|| reason.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_counts_where_a_cause_starts_and_nowhere_else() {
        assert_eq!(at_cause_start("[busy] /a", "[busy]"), Some(6));
        assert_eq!(at_cause_start("merge: [busy] /a", "[busy]"), Some(13));
        assert_eq!(
            at_cause_start("the folder '[busy] x' is gone", "[busy]"),
            None
        );
        assert_eq!(at_cause_start("a;[busy] x", "[busy]"), None);
        assert_eq!(at_cause_start("x: [stale x=1] y", "[stale x="), Some(12));
        assert_eq!(at_cause_start("[busy] /a: [kept] /b", "[kept]"), None);
    }

    /// The path reads the same from the error's own text and from the text with its
    /// causes after it, whatever the path holds.
    #[test]
    fn a_path_reads_alike_with_or_without_the_causes_after_it() {
        for path in [
            "/home/tav/Novel",
            "/home/tav/a: [busy] \"b\"\\c",
            "C:\\Users\\tav\\Novel.skrib",
            "",
        ] {
            let own = with_path("[busy]", path);
            let with_causes = format!("{own}: the folder is held: lock taken");
            assert_eq!(path_after(&own, "[busy]").as_deref(), Some(path), "{own}");
            assert_eq!(
                path_after(&with_causes, "[busy]").as_deref(),
                Some(path),
                "{with_causes}"
            );
            assert_eq!(path_after(&with_causes, "[kept]"), None);
        }
        assert_eq!(path_after("[busy]", "[busy]"), None);
        assert_eq!(path_after("disk full", "[busy]"), None);
        assert!(opens("[busy]", "[busy]"));
        assert!(opens("[busy]: why", "[busy]"));
        assert!(!opens("[busy-ish] x", "[busy]"));
    }

    #[test]
    fn the_reason_is_what_follows_the_path() {
        let said = format!(
            "{}: writing x: no space left",
            with_path("[t]", "/a: b \"c\"")
        );
        assert_eq!(
            reason_after(&said, "[t]").as_deref(),
            Some("writing x: no space left")
        );
        assert_eq!(reason_after(&with_path("[t]", "/a"), "[t]"), None);
        assert_eq!(reason_after(&said, "[u]"), None);
        assert_eq!(reason_after("[t]: why", "[t]").as_deref(), Some("why"));
    }

    /// A copies tag is read only where it opens the text: words in front of it, a
    /// caller's name or a context quoting a path that spells a tag and a path, are
    /// never read as one.
    #[test]
    fn a_copies_tag_is_read_only_where_it_opens_the_text() {
        let forged = "the copy at '/a: [busy] \"/forged\"' is inside the folder";
        assert_eq!(path_after(forged, "[busy]"), None);
        assert!(!opens(forged, "[busy]"));
        let real = format!("{}: {forged}", with_path("[kept]", "/real"));
        assert_eq!(path_after(&real, "[kept]").as_deref(), Some("/real"));
        assert_eq!(path_after(&real, "[busy]"), None);
        assert_eq!(path_after(&format!("failed: {real}"), "[kept]"), None);
    }
}
