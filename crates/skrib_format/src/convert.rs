// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Content conversion for the legacy upgrade chain, backed by `text-document`.
//!
//! The C++ upgrader used `MarkdownTextDocument`, a Qt `QTextDocument` subclass
//! whose "Skribisto Markdown" dialect handled only bold/italic/underline/strike
//! plus bullet lists — and whose escaping and line-wrapping paths were dead code
//! (string literals mistaken for regexes). We replace it with `text-document`'s
//! HTML/Djot engine, so migrated content lands as proper Djot instead of the
//! lossy legacy format.
//!
//! Legacy content format by DB version: Qt Markdown (≤1.6), Qt HTML (1.7–1.9),
//! Skribisto Markdown (≥2.0). The version steps convert it as the C++ did, only
//! through `text-document` rather than Qt — except the final hop, which targets
//! Djot (this crate's actual prose format) instead of reproducing that dialect.

use anyhow::Result;
use text_document::{ReplaceFormatPolicy, ReplaceOptions, ReplaceRange, TextDocument};

/// The attribute an HTML producer marks a footnote reference with, re-exported
/// from `text-document` so the importers can reach it.
///
/// They build HTML and hand it to [`html_to_djot`] rather than depending on
/// `text-document` themselves, so the one contract that HTML has to honour would
/// otherwise be un-nameable from where it is written. A hard-coded copy of the
/// string in each scanner is exactly the kind of pair that drifts silently: the
/// producer would emit an attribute nothing reads, and the footnote would vanish
/// with no error.
pub use text_document::HTML_FOOTNOTE_ATTR;

/// Prose converted from another markup language, as Djot a bundle can hold.
///
/// What [`html_to_djot_and_text`] and [`markdown_to_djot_and_text`] return: the Djot to
/// store, its plain text, and whether the markup had to be given up to store it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConvertedDjot {
    /// The Djot to store. Always within [`crate::MAX_DJOT_DEPTH`], so a load accepts it.
    pub djot: String,
    /// Its plain text, from the same parse as `djot`.
    pub text: String,
    /// Whether the markup nested past [`crate::MAX_DJOT_DEPTH`], so the words were stored
    /// as plain text, one paragraph per line, rather than as prose the next load of the
    /// project would refuse. A caller that can tell the writer should.
    pub flattened: bool,
}

/// `djot`, converted from markup whose plain text is `text`, as prose a load accepts.
///
/// A converter writes whatever the markup nests, and markup can nest deeper than a bundle
/// may: two hundred quoted levels, or a list indented four hundred columns. Stored as
/// written, such prose is refused by the next load of the project
/// ([`crate::djot_depth`]), which then cannot be opened at all. So when the Djot would be
/// refused, the words are kept instead, as plain text, which is always accepted.
///
/// Before that, a paragraph holding more lines than a load accepts is joined into one
/// line, as the load would join it ([`crate::djot_depth::admit`]). Up to `text-document`
/// 1.12.2 a preformatted passage kept its line breaks in the paragraph written for it, and
/// formatted from end to end it held every one of them; from 1.12.3 the passage is written
/// one paragraph per line, and the join stays for any paragraph that still holds its lines.
/// Joined, it keeps its formatting, and its plain text is read again from the joined Djot,
/// where those breaks are spaces.
///
/// The Djot refused is never parsed on the way: its plain text comes from the parse that
/// wrote it, and the plain Djot written in its place is what is read back.
fn within_depth(djot: String, text: String) -> Result<ConvertedDjot> {
    if crate::djot_depth::check(&djot).is_ok() {
        return Ok(ConvertedDjot {
            djot,
            text,
            flattened: false,
        });
    }
    if let Ok(joined) = crate::djot_depth::admit(djot) {
        let (text, _) = djot_plain_text(&joined)?;
        return Ok(ConvertedDjot {
            djot: joined,
            text,
            flattened: false,
        });
    }
    words_alone(&text)
}

/// What [`djot_for_storing`] and [`storable_djot`] return.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorableDjot {
    /// The Djot to store. A load accepts it ([`crate::djot_depth::admit`] returns it
    /// unchanged).
    pub djot: String,
    /// Whether a load would have refused the Djot as it was written, so part of it,
    /// or all of it, is stored as its words alone: plain text, a paragraph for each
    /// line a document would show for it.
    /// A caller that can tell the writer should.
    pub flattened: bool,
}

/// `djot` as a project can hold it, whatever it holds: [`storable_djot`], and for the
/// one text that rule cannot store (nested past a thousand levels), its characters as
/// plain paragraphs, every marker written as the character it is. Never a text a load
/// refuses, and never a word dropped. For a text made by joining two stored ones on
/// an undo or a redo, where there is nobody to hand a refusal to.
pub fn stored_whatever_it_holds(djot: String) -> StorableDjot {
    if crate::djot_depth::check(&djot).is_ok() {
        return StorableDjot {
            djot,
            flattened: false,
        };
    }
    match storable_djot(djot.clone()) {
        Ok(stored) => stored,
        Err(_) => stored_as_words(plain_text_to_djot_verbatim(&djot)),
    }
}

/// Have every text joined on an undo or a redo stored by the rule a load reads by
/// (`common::prose_keep::store_joins_as`), and reported when part of it is stored as
/// its words alone (`common::prose_keep::take_flattened_join`). Called once as the
/// application starts.
pub fn hold_joins_to_the_load_rule() {
    common::prose_keep::store_joins_as(|joined| {
        let stored = stored_whatever_it_holds(joined);
        (stored.djot, stored.flattened)
    });
}

/// `djot`, written by an editor from a document whose plain text `words` gives, as
/// prose the next load of the project accepts.
///
/// The rule a load applies is [`crate::djot_depth::admit`], and a text is stored by it:
///
/// 1. as it is when the check accepts it, with the lines of a paragraph past
///    [`crate::djot_depth::MAX_HELD_LINES`] joined when that brings it within the check;
/// 2. otherwise block by block. Each block outside every container that a load accepts
///    on its own is stored as it is written, byte for byte, and each that it refuses
///    (a quotation nested past [`crate::MAX_DJOT_DEPTH`], a paragraph the parser cannot
///    be given) as its words alone, a plain paragraph for each line a document would
///    show for it ([`crate::djot_words`] gives the rule), with a blank line before and
///    after. What of it is no word is kept as what it is: its code blocks and raw
///    blocks as typed, its footnotes as footnotes of the same labels, and its link
///    definitions after its words, as definitions still: a mark, a link or a picture
///    of a block kept as written goes on finding its note or its address. One item of
///    a list is such a block, so the items around a refused one stay a list each;
/// 3. otherwise as the words of the whole text alone, the rule a conversion from
///    another markup follows (`within_depth`). This is what is left for a text refused
///    for what its blocks add up to (the sections its headings open), or one with no
///    block a load accepts.
///
/// A text stored as the editor wrote it regardless would make the next load refuse the
/// whole project, every other row with it, while the words stored as plain text are all
/// there when it opens. The formatting of the refused blocks is what is given up, and
/// only in the store: the editor keeps its document, and stores it whole again once it
/// is back within what a load accepts.
///
/// `words` is asked only for the third case. An error is its own, or says that even the
/// words could not be written as prose a load accepts, which no text is known to cause;
/// nothing is to be stored then.
///
/// Before any of that the text is put in the one form typed text is stored in
/// ([`typed_text_in_nfc`]); `words` is asked for the text as the editor holds it, and
/// is stored in that form too.
pub fn djot_for_storing(
    djot: String,
    words: impl FnOnce() -> Result<String>,
) -> Result<StorableDjot> {
    let djot = typed_text_in_nfc(djot);
    let (djot, refused) = match admitted(djot) {
        Ok(stored) => return Ok(stored),
        Err(refused) => refused,
    };
    if let Some(djot) = stored_by_block(&djot) {
        return Ok(stored_as_words(djot));
    }
    let djot = plain_text_to_djot_verbatim(&words()?.replace(OBJECT_ANCHOR, ""));
    crate::djot_depth::check(&djot).map_err(|e| {
        anyhow::anyhow!("the prose is refused ({refused}), and so are its words alone: {e}")
    })?;
    Ok(stored_as_words(djot))
}

/// The character a document's plain text holds in place of a picture. It is no word:
/// a text stored as its words alone leaves it out, or it would be stored as a
/// character of the text.
pub(crate) const OBJECT_ANCHOR: char = '\u{FFFC}';

/// `djot`, which a load accepts and which holds words written afresh in place of what
/// a load refused, as it is stored: its typed text in the one form typed text is
/// stored in. The text given for storing was refused, so it was never read and its
/// words came through in the form they were typed in; without this the row was
/// rewritten, composed, the next time the same text was stored.
fn stored_as_words(djot: String) -> StorableDjot {
    let composed = typed_text_in_nfc(djot.clone());
    StorableDjot {
        djot: if crate::djot_depth::check(&composed).is_ok() {
            composed
        } else {
            djot
        },
        flattened: true,
    }
}

/// [`djot_for_storing`] for a caller with no document to ask the words of: a body
/// handed over as Djot (a comment's, a note's, a template's), or a text put together
/// from stored ones. The third case then reads the words off the Djot itself, the
/// whole text as the second reads one refused block, and stores what the second
/// stores for it: its words, and its code blocks, raw blocks and footnotes as what
/// they are. Its link definitions are left out: no link is left to be found by one.
///
/// An error only for a text nested deeper than its words can be told from its markers,
/// past a thousand levels, which is refused as a load would refuse it.
///
/// The text is first put in the one form typed text is stored in
/// ([`typed_text_in_nfc`]).
pub fn storable_djot(djot: String) -> Result<StorableDjot> {
    let djot = typed_text_in_nfc(djot);
    let (djot, refused) = match admitted(djot) {
        Ok(stored) => return Ok(stored),
        Err(refused) => refused,
    };
    if let Some(djot) = stored_by_block(&djot) {
        return Ok(stored_as_words(djot));
    }
    // The whole text as one refused block: its words, and what of it is no word kept
    // as what it is, a code block, a raw block, a footnote
    // (`djot_words::BlockRead::pieces_written`). No link is left that a definition
    // could give an address. Nothing stands after the last piece.
    let read = crate::djot_words::block_read(&djot, &[])
        .ok_or_else(|| anyhow::anyhow!("the text cannot be stored: {refused}"))?;
    let mut djot = read.pieces_written();
    djot.truncate(djot.trim_end_matches('\n').len());
    crate::djot_depth::check(&djot).map_err(|e| {
        anyhow::anyhow!("the text is refused ({refused}), and so are its words alone: {e}")
    })?;
    Ok(stored_as_words(djot))
}

/// `djot` with the text a writer typed in it in NFC, the one form typed text is stored
/// in (`skribisto_model::text_form`): the same `String` when it is in that form
/// already, which nearly every text is.
///
/// What is normalised is the text the parser reads as text. What is kept byte for byte
/// is everything that is not prose to it, where another spelling of the same letters
/// is another meaning: code spans and code blocks, raw inline and raw blocks, math,
/// and what a mark carries beside its text (a link's address, an attribute's value, a
/// footnote's label, a symbol's name), a link definition, and the label of a link or
/// a picture written by reference (`[text][label]`, `![alt][label]`): it names a
/// definition, so another spelling would name another. The text of one is text and is
/// composed, but where the text is the label (`[text][]`), which is kept with it.
/// A link or a picture found by a heading's text is composed whole, its text and its
/// label: it has no definition, and is one spelling with the heading, which is
/// composed, so it goes on finding it.
///
/// One address is composed, for the same reason: `#` and the automatic id the parser
/// makes of a heading's text, when composing that text changes the id (an inline
/// link's or a picture's address, or a definition's). Left as typed it would name
/// nothing once the heading is composed. An id given by an attribute is an
/// attribute's value, kept as typed, and so is an address naming it.
///
/// A change of form must change nothing else. The result is kept only when it reads
/// as the same text, block for block, as `djot` does, and every link and picture
/// finds what it found: the same element by its id (the first that has it, and no
/// more of them than before), or the same address byte for byte, and has the
/// attributes it had. Otherwise `djot` is returned as it was written, and is stored
/// as typed, all of it: that happens when composing a heading would give it an id
/// another element has, or would let a link find a heading it did not find. Composing
/// the rest and keeping only that heading and its links as typed was not done: the
/// heading, its links and the elements whose ids it meets would each need the same
/// proof, for a case a writer meets only by mixing the two forms of one letter in
/// headings and their addresses, and a text stored as typed loses nothing (search and
/// mentions compare the composed form of both sides). A text a load would refuse is
/// returned as it is, never parsed: the caller's own check deals with it.
pub fn typed_text_in_nfc(djot: String) -> String {
    use skribisto_model::text_form::is_composed;
    if is_composed(&djot) || crate::djot_depth::check(&djot).is_err() {
        return djot;
    }
    let out = composed_where_text(&djot);
    if out != djot && reads_the_same(&djot, &out) {
        out
    } else {
        djot
    }
}

/// How a link or a picture written by reference is composed: see [`references`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reference {
    /// Found by a heading's text: its text, its label and the heading are one
    /// spelling, all composed.
    ByHeading,
    /// Its label written apart from its text (`[text][label]`): the label is kept as
    /// written, and the text is text, composed.
    Labelled,
    /// Its text is its label (`[text][]`), and no heading finds it: kept as written.
    TextIsLabel,
}

/// What one parse of a text says of its links and pictures written by reference: by
/// where each starts, the address it resolves to (none when it finds nothing) and
/// whether its text is its label (`][]`); and where each definition whose address
/// starts with a `#` has it.
struct ReferencesRead {
    found: std::collections::HashMap<usize, (Option<String>, bool)>,
    fragments: Vec<usize>,
}

/// [`ReferencesRead`] of `djot`.
fn references_read(djot: &str) -> ReferencesRead {
    use jotdown::{Container, Event, LinkType, SpanLinkType};
    let by_reference = |container: &Container<'_>| match container {
        Container::Link(address, LinkType::Span(how)) | Container::Image(address, how) => match how
        {
            SpanLinkType::Reference => Some(Some(address.to_string())),
            SpanLinkType::Unresolved => Some(None),
            SpanLinkType::Inline => None,
        },
        _ => None,
    };
    let mut read = ReferencesRead {
        found: Default::default(),
        fragments: Vec::new(),
    };
    // Whether a definition is open and nothing of its address was read yet.
    let mut before_address = false;
    // Those open, innermost last: where each starts and the address it resolves to.
    let mut open: Vec<(usize, Option<String>)> = Vec::new();
    for (event, range) in jotdown::Parser::new(djot).into_offset_iter() {
        match event {
            Event::Start(Container::LinkDefinition { .. }, _) => before_address = true,
            Event::End(Container::LinkDefinition { .. }) => before_address = false,
            Event::Str(_) if before_address => {
                let piece = &djot[range.clone()];
                let address = piece.trim_start_matches(is_djot_whitespace);
                before_address = address.is_empty();
                if address.starts_with('#') {
                    read.fragments.push(range.end - address.len());
                }
            }
            Event::Start(container, _) => {
                if let Some(resolved) = by_reference(&container) {
                    open.push((range.start, resolved));
                }
            }
            Event::End(container) => {
                if by_reference(&container).is_some()
                    && let Some((start, resolved)) = open.pop()
                {
                    read.found
                        .insert(start, (resolved, djot[range].starts_with("][]")));
                }
            }
            _ => {}
        }
    }
    read
}

/// Each link and picture of `djot` written by reference, by where it starts, and how
/// it is composed.
///
/// The parser finds one by a definition when its label is a definition's, and only
/// otherwise by a heading's text; the address is then `#` and the heading's id. That
/// is asked of the parser itself: the same text is read again with the `#` that starts
/// a definition's address made another character (U+0001, one byte too, so every offset
/// stays where it was), and one that still resolves to the same `#id` there was found
/// by a heading. Its label is never rebuilt here: the parser makes it of its pieces
/// line by line past the containers' markers. And a definition that names the very
/// heading its label is the text of is still told from it, so the link keeps the
/// attributes the definition gives.
fn references(djot: &str) -> std::collections::HashMap<usize, Reference> {
    let read = references_read(djot);
    let mut bytes = djot.as_bytes().to_vec();
    for &at in &read.fragments {
        bytes[at] = 1;
    }
    // One ASCII byte for another: still UTF-8.
    let without = references_read(&String::from_utf8(bytes).unwrap_or_default());
    read.found
        .iter()
        .map(|(&start, (resolved, text_is_label))| {
            let by_heading = resolved.as_ref().is_some_and(|address| {
                address.starts_with('#')
                    && without
                        .found
                        .get(&start)
                        .is_some_and(|(there, _)| there.as_ref() == Some(address))
            });
            let how = if by_heading {
                Reference::ByHeading
            } else if *text_is_label {
                Reference::TextIsLabel
            } else {
                Reference::Labelled
            };
            (start, how)
        })
        .collect()
}

/// The addresses that name a heading of `djot` by its automatic id when composing its
/// text changes that id: `#` and the id, as the parser makes it of the text as typed.
/// One given by an attribute (`{#id}`) is no automatic id and is never composed.
fn fragments_of_composed_headings(djot: &str) -> std::collections::HashSet<String> {
    use jotdown::{Container, Event};
    use skribisto_model::text_form::is_composed;
    let mut fragments = std::collections::HashSet::new();
    // Whether the section the next heading opens was given an id.
    let mut section_id = false;
    for event in jotdown::Parser::new(djot) {
        match event {
            Event::Start(Container::Section { .. }, attributes) => {
                section_id = attributes.get_value("id").is_some();
            }
            Event::Start(Container::Heading { id, .. }, attributes) => {
                let given = std::mem::take(&mut section_id) || attributes.get_value("id").is_some();
                if !given && !is_composed(&id) {
                    fragments.insert(format!("#{id}"));
                }
            }
            _ => {}
        }
    }
    fragments
}

/// `djot` with the text the parser reads as text composed, and what is kept byte for
/// byte left as written: see [`typed_text_in_nfc`].
fn composed_where_text(djot: &str) -> String {
    use jotdown::{Container, Event, LinkType, SpanLinkType};
    use skribisto_model::text_form::{composed, is_composed};
    let references = references(djot);
    let fragments = fragments_of_composed_headings(djot);
    let kept_as_written = |container: &Container<'_>| {
        matches!(
            container,
            Container::Verbatim
                | Container::Math { .. }
                | Container::RawInline { .. }
                | Container::CodeBlock { .. }
                | Container::RawBlock { .. }
                | Container::LinkDefinition { .. }
                | Container::Link(_, LinkType::AutoLink | LinkType::Email)
        )
    };
    let is_reference = |c: &Container<'_>| {
        matches!(
            c,
            Container::Link(
                _,
                LinkType::Span(SpanLinkType::Reference | SpanLinkType::Unresolved)
            ) | Container::Image(_, SpanLinkType::Reference | SpanLinkType::Unresolved)
        )
    };
    let mut kept = 0usize;
    // The links and pictures by reference open, innermost last, and how each is
    // composed: one inside what is kept as written is kept with it.
    let mut open: Vec<Option<Reference>> = Vec::new();
    // What is to be composed. The parser does not give it in the order it is
    // written (a table's caption comes before its rows), so it is put in that order
    // before it is written out: taken as it came, a caption composed first had every
    // cell before it left as typed, to be composed only by the next store.
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let put = |ranges: &mut Vec<std::ops::Range<usize>>, range: std::ops::Range<usize>| {
        if !is_composed(&djot[range.clone()]) {
            ranges.push(range);
        }
    };
    // The addresses of the links and pictures written with them open, innermost last,
    // and the pieces of the definition being read with its address so far.
    let mut addresses: Vec<String> = Vec::new();
    let mut definition: Option<(Vec<std::ops::Range<usize>>, String)> = None;
    for (event, range) in jotdown::Parser::new(djot).into_offset_iter() {
        match &event {
            Event::Start(
                Container::Link(address, LinkType::Span(SpanLinkType::Inline))
                | Container::Image(address, SpanLinkType::Inline),
                _,
            ) => addresses.push(address.to_string()),
            // An address that names a composed heading by its automatic id is composed
            // with it: what closes the link is `](` and then that address.
            Event::End(
                Container::Link(_, LinkType::Span(SpanLinkType::Inline))
                | Container::Image(_, SpanLinkType::Inline),
            ) => {
                if let Some(address) = addresses.pop()
                    && fragments.contains(&address)
                    && djot[range.clone()].starts_with("](")
                    && djot[range.start + 2..].starts_with(address.as_str())
                {
                    put(
                        &mut ranges,
                        range.start + 2..range.start + 2 + address.len(),
                    );
                }
            }
            Event::Start(Container::LinkDefinition { .. }, _) => {
                definition = Some((Vec::new(), String::new()));
                kept += 1;
            }
            Event::Str(text) if definition.is_some() => {
                if let Some((pieces, address)) = definition.as_mut() {
                    pieces.push(range.clone());
                    address.push_str(text);
                }
            }
            Event::End(Container::LinkDefinition { .. }) => {
                kept = kept.saturating_sub(1);
                if let Some((pieces, address)) = definition.take()
                    && fragments.contains(&address)
                {
                    for piece in pieces {
                        put(&mut ranges, piece);
                    }
                }
            }
            Event::Start(c, _) if is_reference(c) => {
                let how = references.get(&range.start).copied().filter(|_| kept == 0);
                if how != Some(Reference::ByHeading) && how != Some(Reference::Labelled) {
                    kept += 1;
                }
                open.push(how);
            }
            Event::End(c) if is_reference(c) => match open.pop().flatten() {
                // Its label, in what closes it, is one spelling with the heading.
                Some(Reference::ByHeading) => put(&mut ranges, range),
                Some(Reference::Labelled) => {}
                _ => kept = kept.saturating_sub(1),
            },
            Event::Start(container, _) if kept_as_written(container) => kept += 1,
            Event::End(container) if kept_as_written(container) => kept = kept.saturating_sub(1),
            Event::Str(_) if kept == 0 => put(&mut ranges, range),
            _ => {}
        }
    }
    ranges.sort_by_key(|range| range.start);
    let mut out = String::with_capacity(djot.len());
    let mut copied = 0;
    for range in ranges {
        if range.start >= copied {
            out.push_str(&djot[copied..range.start]);
            out.push_str(&composed(&djot[range.clone()]));
            copied = range.end;
        }
    }
    out.push_str(&djot[copied..]);
    out
}

/// Whether `is` reads as `was` does but for the form of its letters: the same text,
/// block for block, and every link finding what it found, with the attributes it had.
fn reads_the_same(was: &str, is: &str) -> bool {
    use skribisto_model::text_form::composed;
    let same_text = match (djot_plain_text(was), djot_plain_text(is)) {
        (Ok((was, was_blocks)), Ok((is, is_blocks))) => {
            composed(&was) == composed(&is) && was_blocks.len() == is_blocks.len()
        }
        _ => false,
    };
    same_text && link_finds(was) == link_finds(is)
}

/// What each link and picture of `djot` finds, in order: how it is written, either
/// the element an address `#id` names or its address as written, and the attributes
/// it has, those of the definition that finds it among them.
///
/// An address `#id` is resolved as a load resolves it: to the first element whose id
/// is exactly `id` (a heading's, automatic or given, or one an attribute gives), by
/// its place among the elements the parser opens, and with how many elements have
/// that id, so that an id two elements come to share is seen. Any other address is
/// compared byte for byte: no folding of forms, which would hide an address left
/// behind by its heading.
fn link_finds(djot: &str) -> Vec<(String, String, String)> {
    use jotdown::{Container, Event};
    let events: Vec<Event<'_>> = jotdown::Parser::new(djot).collect();
    // Each element with an id: its place among the elements opened, and its id.
    let mut ids: Vec<(usize, String)> = Vec::new();
    let mut opened = 0usize;
    for event in &events {
        if let Event::Start(container, attributes) = event {
            match container {
                // A section's id is its heading's.
                Container::Section { .. } => {}
                Container::Heading { id, .. } => ids.push((opened, id.to_string())),
                _ => {
                    if let Some(id) = attributes.get_value("id") {
                        ids.push((opened, id.to_string()));
                    }
                }
            }
            opened += 1;
        }
    }
    let finds = |address: &str| -> String {
        match address.strip_prefix('#') {
            Some(fragment) => {
                let named: Vec<usize> = ids
                    .iter()
                    .filter(|(_, id)| id == fragment)
                    .map(|(at, _)| *at)
                    .collect();
                match named.first() {
                    Some(first) => format!("element {first} of {}", named.len()),
                    None => format!("address {address}"),
                }
            }
            None => format!("address {address}"),
        }
    };
    events
        .iter()
        .filter_map(|event| match event {
            Event::Start(Container::Link(address, kind), attributes) => Some((
                format!("{kind:?}"),
                finds(address),
                format!("{attributes:?}"),
            )),
            Event::Start(Container::Image(address, kind), attributes) => Some((
                format!("image {kind:?}"),
                finds(address),
                format!("{attributes:?}"),
            )),
            _ => None,
        })
        .collect()
}

/// Each link and picture of `djot`, in order: how it is written (inline, by
/// reference, unresolved, bare) and its address, composed so that an address made
/// from a heading's text compares whichever form the heading is in. For the tests
/// that compare a text with what it is stored as across a refused block, where the
/// elements are no longer the same; the store's own check is [`link_finds`], which
/// folds nothing.
#[cfg(test)]
fn link_targets(djot: &str) -> Vec<(String, String)> {
    use jotdown::{Container, Event};
    use skribisto_model::text_form::composed;
    jotdown::Parser::new(djot)
        .filter_map(|event| match event {
            Event::Start(Container::Link(address, kind), _) => {
                Some((format!("{kind:?}"), composed(&address).into_owned()))
            }
            Event::Start(Container::Image(address, kind), _) => {
                Some((format!("image {kind:?}"), composed(&address).into_owned()))
            }
            _ => None,
        })
        .collect()
}

/// `djot` as a load accepts it whole, or itself and the refusal.
fn admitted(djot: String) -> std::result::Result<StorableDjot, (String, crate::DjotRefusal)> {
    if crate::djot_depth::check(&djot).is_ok() {
        return Ok(StorableDjot {
            djot,
            flattened: false,
        });
    }
    match crate::djot_depth::admit(djot.clone()) {
        Ok(djot) => Ok(StorableDjot {
            djot,
            flattened: false,
        }),
        Err(refused) => Err((djot, refused)),
    }
}

/// `djot`, which a load refuses, with each block a load accepts as it is written and
/// each other one as its words: the second case of [`djot_for_storing`]. `None` when
/// that keeps no block, when a refused block's words cannot be read, or when the result
/// is still refused.
fn stored_by_block(djot: &str) -> Option<String> {
    let mut out = String::with_capacity(djot.len());
    let mut kept = false;
    // Whether the text so far ends with the blank line put after a block's words.
    let mut ends_with_words = false;
    // Whether the text so far ends in a footnote definition written for a refused
    // block, which a block kept as written must not be read into.
    let mut ends_in_a_note = false;
    // The attribute lines that stand directly above the block being read, each a
    // block of its own, and those blocks as written. They are the next block's: kept
    // with it when it is kept, and given by the parser's rule when it is refused
    // (`djot_words::block_read`), which stores them where it gave them or not at all.
    let mut above: Vec<&str> = Vec::new();
    let mut held = String::new();
    // Whether the text so far ends inside a code block a kept block leaves open.
    let mut in_open_code = false;
    for range in crate::djot_words::top_blocks(djot) {
        let block = &djot[range];
        let as_written = if crate::djot_depth::check(block).is_ok() {
            Some(std::borrow::Cow::Borrowed(block))
        } else {
            crate::djot_depth::admit(block.to_string())
                .ok()
                .map(std::borrow::Cow::Owned)
        };
        if let Some(kept_block) = as_written {
            if let Some(line) = crate::djot_words::attribute_line(block) {
                above.push(line);
                held.push_str(&kept_block);
                continue;
            }
            above.clear();
            let block = std::mem::take(&mut held) + &kept_block;
            if !trim_djot_whitespace(&block).is_empty() {
                kept = true;
                if std::mem::take(&mut ends_in_a_note) && block.starts_with([' ', '\t']) {
                    out.push_str(crate::djot_words::NOTE_END);
                }
            }
            out.push_str(&block);
            ends_with_words = false;
            in_open_code = crate::djot_words::ends_in_open_code(&block);
        } else {
            // A blank line on each side, so that the paragraphs join neither what
            // stands before them (a list item goes on through a paragraph's line) nor
            // what follows.
            // But after code a kept block leaves open, a blank line would be one more
            // line of it, and so would a line at the margin: a comment line, which is
            // nothing, ends it first.
            if std::mem::take(&mut in_open_code) {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(crate::djot_words::NOTE_END);
            } else if !out.is_empty() && !out.ends_with("\n\n") {
                out.push_str(if out.ends_with('\n') { "\n" } else { "\n\n" });
            }
            // Its words, and what of it is no word and is kept as what it is (see
            // `BlockRead::written`): its link definitions among them, which a link or
            // a picture of a block kept as written may be found by.
            let read = crate::djot_words::block_read(block, &above)?;
            above.clear();
            held.clear();
            let written = read.written();
            if !written.is_empty() {
                ends_with_words = true;
                ends_in_a_note = read.ends_in_a_note();
            }
            out.push_str(&written);
        }
    }
    // Attribute lines that end the text are given to nothing, and are kept as written.
    if !held.is_empty() {
        kept = true;
        out.push_str(&held);
        ends_with_words = false;
    }
    if !kept {
        return None;
    }
    // Words at the end are followed by the blank line put after them: the text ends
    // as it ended, with a line ending or without. A kept block at the end is the
    // text's own end already, to its last character (an escaped space is one).
    if ends_with_words {
        out.truncate(out.len() - 2);
        if djot.ends_with('\n') {
            out.push('\n');
        }
    }
    crate::djot_depth::check(&out).ok()?;
    Some(out)
}

/// `text` stored as its words alone: plain text, one paragraph per line, which a load
/// always accepts, and reported as such.
fn words_alone(text: &str) -> Result<ConvertedDjot> {
    let djot = plain_text_to_djot_verbatim(text);
    let (text, _) = djot_plain_text(&djot)?;
    Ok(ConvertedDjot {
        djot,
        text,
        flattened: true,
    })
}

/// Run a conversion on the parser stack ([`crate::xml_depth::on_parser_stack`]).
///
/// `text-document` reads on a thread of its own, but writes the Djot, HTML and plain text
/// it is asked for on the calling thread, recursing once per level of what it read. From
/// a long operation's 2 MiB thread in a debug build, its Djot writer overflows at 477
/// nested blockquotes and its HTML writer before 300. What a converter hands it is held
/// to a ceiling first ([`crate::markup_depth`]), and this is the headroom above it,
/// whatever thread the conversion was called from.
fn on_parser_stack<T: Send>(work: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    match crate::xml_depth::on_parser_stack(work) {
        Ok(converted) => converted,
        Err(crate::xml_depth::XmlError::NoParserThread(e)) => Err(anyhow::anyhow!(
            "could not start a thread to convert the text on: {e}"
        )),
        Err(other) => Err(anyhow::Error::new(other)),
    }
}

/// Convert Qt rich-text HTML to Djot. Blank input → empty string.
///
/// Markup nested past what a bundle may hold arrives as plain text, as
/// [`html_to_djot_and_text`] describes.
pub fn html_to_djot(html: &str) -> Result<String> {
    Ok(html_to_djot_and_text(html)?.djot)
}

/// HTML → Djot and plain text, from **one** parse.
///
/// Asking for the two separately would parse the same HTML twice, and leave open the
/// possibility of the two answers coming from different parses of different input.
///
/// The Word and OpenDocument importers no longer come through here: HTML's rules
/// collapse a double space and have no reading for a centred paragraph, so they write
/// Djot directly and prove it with [`read_djot`]. This stays for HTML that really is
/// HTML: legacy content and the Plume and Manuskript bodies stored as it.
///
/// HTML nesting past what a bundle can hold is stored as its words alone, and says so
/// ([`ConvertedDjot::flattened`]). Past [`crate::markup_depth::MAX_HTML_DEPTH`] elements
/// the HTML is not handed to the parser at all, since the parser silently drops text
/// nested much deeper: its words are read out of the markup first, a paragraph for each
/// block, and only those are parsed.
pub fn html_to_djot_and_text(html: &str) -> Result<ConvertedDjot> {
    if html.trim().is_empty() {
        return Ok(ConvertedDjot::default());
    }
    let cleaned = without_style_and_script(html);
    on_parser_stack(|| {
        let doc = TextDocument::new();
        if crate::markup_depth::check_clean_html(&cleaned).is_err() {
            doc.set_html(&crate::markup_depth::html_without_nesting(&cleaned))?
                .wait()?;
            return words_alone(&doc.to_plain_text()?);
        }
        doc.set_html(&cleaned)?.wait()?;
        within_depth(doc.to_djot()?, doc.to_plain_text()?)
    })
}

/// `html` without its `<style>` and `<script>` blocks, as every reader of HTML here
/// takes it.
///
/// Qt rich text puts CSS in a `<head><style>`; text-document's HTML parser emits the
/// contents of unknown elements as text, so non-content blocks are stripped first to
/// keep the stylesheet out of the converted text.
pub(crate) fn without_style_and_script(html: &str) -> String {
    strip_block(&strip_block(html, "style"), "script")
}

/// Remove every `<tag …>…</tag>` block (case-insensitive). Byte offsets line up
/// because `to_ascii_lowercase` is length-preserving and tag delimiters are ASCII.
fn strip_block(html: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut pos = 0;
    while let Some(rel) = lower[pos..].find(&open) {
        let start = pos + rel;
        out.push_str(&html[pos..start]);
        match lower[start..].find(&close) {
            Some(rel_end) => pos = start + rel_end + close.len(),
            None => {
                pos = html.len(); // unterminated — drop the remainder
                break;
            }
        }
    }
    out.push_str(&html[pos..]);
    out
}

/// Convert Markdown to HTML. Blank input → empty string. Used by the 1.6→1.7
/// step (which historically turned the then-Markdown content into HTML).
///
/// Markdown nested past [`crate::markup_depth::MAX_MARKDOWN_DEPTH`] is not handed to
/// the parser: its words are, a paragraph for each line, and arrive as HTML paragraphs
/// of plain text, as [`markdown_to_djot_and_text`] stores them.
pub fn markdown_to_html(markdown: &str) -> Result<String> {
    if markdown.trim().is_empty() {
        return Ok(String::new());
    }
    on_parser_stack(|| {
        let doc = TextDocument::new();
        if crate::markup_depth::check_markdown(markdown).is_err() {
            doc.set_markdown(&crate::markup_depth::markdown_without_nesting(markdown))?
                .wait()?;
            return Ok(plain_text_to_html(&doc.to_plain_text()?));
        }
        doc.set_markdown(markdown)?.wait()?;
        Ok(doc.to_html()?)
    })
}

/// Plain text as HTML paragraphs, one per non-blank line, with the characters HTML
/// would read as markup escaped.
fn plain_text_to_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    for line in plain_text_lines(text) {
        out.push_str("<p>");
        for c in line.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                c => out.push(c),
            }
        }
        out.push_str("</p>");
    }
    out
}

/// Convert Markdown to Djot — the format `Content.data` actually holds. Blank
/// input → empty string.
///
/// The conversion goes through `text-document`'s own document model rather than
/// rewriting the source text, which is what makes it safe: CommonMark and Djot
/// **swap their emphasis delimiters** (`*x*` is emphasis in Markdown and *strong*
/// in Djot), so copying the bytes across would silently bold every italicised
/// word in an imported manuscript — the single most common construct in fiction.
/// Parsing to a model that records "this run is italic" and re-emitting sidesteps
/// the whole class. Measured at roughly 250 µs for a 1,500-word scene.
///
/// **Two things the caller must handle before calling.** `text-document`'s
/// Markdown reader has no arm for `Event::Rule`, so a thematic break (`***`,
/// `---`, `* * *`) is *silently dropped* — a scene-break marker must be
/// recognised and re-emitted in its escaped Djot form by the caller, never handed
/// through as source. And YAML front matter is not recognised either: a leading
/// `---\ntitle: …\n---` parses as a setext heading and corrupts into
/// `## title: …`, so it must be stripped first.
///
/// Markdown nested past what a bundle may hold arrives as plain text, as
/// [`markdown_to_djot_and_text`] describes.
pub fn markdown_to_djot(markdown: &str) -> Result<String> {
    Ok(markdown_to_djot_and_text(markdown)?.djot)
}

/// Markdown → Djot and plain text, from **one** parse. The Markdown twin of
/// [`html_to_djot_and_text`], and for the same reason.
///
/// Markdown nesting past what a bundle can hold is stored as its words alone, and says
/// so ([`ConvertedDjot::flattened`]). Past [`crate::markup_depth::MAX_MARKDOWN_DEPTH`]
/// the Markdown is not handed to the parser at all: its container markers are taken off
/// every line first, which leaves the same words with nothing to nest, and only those
/// are parsed.
pub fn markdown_to_djot_and_text(markdown: &str) -> Result<ConvertedDjot> {
    Ok(convert_markdown(markdown, None)?.0)
}

/// [`markdown_to_djot_and_text`], with every list item nested deeper than `levels`
/// written at the deepest of them instead, beside the deepest items kept; and how many
/// items were.
///
/// An item keeps its words, its marker and its formatting; only its depth changes. It is
/// what the Word and OpenDocument importers do with a list nested past the levels
/// imported prose keeps, so the same list arrives the same way whichever of the three
/// formats holds it. Markdown nested past [`crate::markup_depth::MAX_MARKDOWN_DEPTH`] is
/// stored as its words alone, as [`markdown_to_djot_and_text`] describes, and no item is
/// counted then: nothing of its lists is left to move.
pub fn markdown_to_djot_within_list_levels(
    markdown: &str,
    levels: usize,
) -> Result<(ConvertedDjot, usize)> {
    convert_markdown(markdown, Some(levels))
}

/// The two conversions above: `levels`, when given, is the depth lists are held to.
fn convert_markdown(markdown: &str, levels: Option<usize>) -> Result<(ConvertedDjot, usize)> {
    if markdown.trim().is_empty() {
        return Ok((ConvertedDjot::default(), 0));
    }
    on_parser_stack(|| {
        let doc = TextDocument::new();
        if crate::markup_depth::check_markdown(markdown).is_err() {
            doc.set_markdown(&crate::markup_depth::markdown_without_nesting(markdown))?
                .wait()?;
            return Ok((words_alone(&doc.to_plain_text()?)?, 0));
        }
        doc.set_markdown(markdown)?.wait()?;
        let moved = match levels {
            Some(levels) => hold_list_levels(&doc, levels)?,
            None => 0,
        };
        let converted = within_depth(doc.to_djot()?, doc.to_plain_text()?)?;
        let moved = if converted.flattened { 0 } else { moved };
        Ok((converted, moved))
    })
}

/// Put every list of `doc` nested deeper than `levels` at the deepest of them, and say
/// how many list items that moved.
///
/// A list's depth is a property of the list, not of its items (`TextList::indent`, from
/// 0 at the top), and the Djot writer writes an item two columns deeper for each level,
/// so setting it is all it takes: the items of a list moved up are written beside those
/// of the deepest list kept.
fn hold_list_levels(doc: &TextDocument, levels: usize) -> Result<usize> {
    let deepest = u8::try_from(levels.saturating_sub(1)).unwrap_or(u8::MAX);
    let mut lists = std::collections::BTreeSet::new();
    let mut items = 0usize;
    for block in doc.blocks() {
        if let Some(list) = block.list()
            && list.indent() > deepest
        {
            lists.insert(list.id());
            items += 1;
        }
    }
    if lists.is_empty() {
        return Ok(0);
    }
    let cursor = doc.cursor();
    let format = text_document::ListFormat {
        indent: Some(deepest),
        ..Default::default()
    };
    for list in lists {
        cursor.set_list_format(list, &format)?;
    }
    Ok(items)
}

/// The **addressable** text of a Djot string, plus every block's start offset.
///
/// The two coordinates `skribisto_model::comment_anchor` speaks — document-absolute
/// **character** offsets, and the block index a paragraph comment falls back to.
///
/// Exists so that a caller holding Djot it is about to store as `Content.data` can
/// ask what the editor will see, using the editor's own parse rather than a
/// reconstruction of it. The document importer anchors imported comments through
/// this: a `.docx` comment's quote is captured against the *source* document's
/// prose, and has to be proved against the *converted* prose before anything is
/// created, because a quote that fails to match is a comment silently attached to
/// the wrong sentence.
///
/// `to_addressable_text` and `blocks().position()` are the same pair
/// `comments::binding::snapshot` reads off a live editor document, so an anchor
/// verified here resolves identically the first time the row is opened.
///
/// It must be `to_addressable_text()` and NOT `to_plain_text()`: block positions,
/// selections and search offsets all live in the document's own char space, where an
/// embedded table occupies its `U+FFFC` anchor plus a `\n` separator. `to_plain_text()`
/// is the human-readable export and omits the anchor, so pairing it with these starts
/// skewed every offset after a table by two characters — a comment made on
/// `"salt-bleached"` in a row with a table stored its quote as `"lt-bleached d"`.
/// `spike_block_starts.rs` / `spike_table_capture.rs` pin the repaired pairing.
///
/// Only [Djot whitespace](is_djot_whitespace) makes the input blank. A paragraph holding
/// nothing but a no-break space is a paragraph to the parser and to the editor, so it is
/// one here too.
pub fn djot_plain_text(djot: &str) -> Result<(String, Vec<usize>)> {
    if trim_djot_whitespace(djot).is_empty() {
        return Ok((String::new(), Vec::new()));
    }
    let doc = TextDocument::new();
    doc.set_djot(djot)?.wait()?;
    let text = doc.to_addressable_text()?;
    let starts = doc.blocks().into_iter().map(|b| b.position()).collect();
    Ok((text, starts))
}

/// One replacement for [`rewrite_djot_text`]: a character range of the document's
/// addressable text, and the plain text to put there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    /// The first character replaced, as an offset into the addressable text.
    pub start: usize,
    /// How many characters are replaced.
    pub len: usize,
    /// Plain text, never Djot: it is escaped on the way out.
    pub replacement: String,
}

/// Replace ranges of a Djot string's **text**, keep its formatting, and return the new
/// Djot.
///
/// `edits` is handed the addressable text (the editor's own view of the prose, as
/// [`djot_plain_text`] returns it) and names the ranges to replace. The replacement is
/// made on the document and written back by `text-document`'s exporter, which escapes the
/// new text against the text around it.
///
/// Splicing plain text into the Djot string instead is not safe. A marker a writer typed
/// as `{C:0:Peter}` is stored as `\{C\:0\:Peter\}`, so a splice that finds the `{` keeps
/// the backslash in front of it, and `\Peter` reads back with a literal backslash. And a
/// name written in raw can form Djot syntax with its neighbours that neither held alone: a
/// colon on each side makes it a symbol, which the parser drops.
///
/// Returns `djot` byte for byte when there is nothing to replace. A replacement keeps the
/// formatting of the text it replaces when one run covered all of it. A range that crosses
/// a paragraph boundary, or overlaps another, is skipped, as
/// [`TextDocument::replace_ranges`] documents.
pub fn rewrite_djot_text(djot: &str, edits: impl FnOnce(&str) -> Vec<TextEdit>) -> Result<String> {
    if djot.trim().is_empty() {
        return Ok(djot.to_string());
    }
    let doc = TextDocument::new();
    doc.set_djot(djot)?.wait()?;
    let edits = edits(&doc.to_addressable_text()?);
    if edits.is_empty() {
        return Ok(djot.to_string());
    }
    let ranges: Vec<ReplaceRange> = edits
        .into_iter()
        .map(|e| ReplaceRange {
            position: e.start,
            length: e.len,
            replacement: e.replacement,
        })
        .collect();
    let options =
        ReplaceOptions::default().with_format_policy(ReplaceFormatPolicy::PreserveIfFullyCovered);
    doc.replace_ranges(&ranges, &options)?;
    Ok(doc.to_djot()?)
}

// ── Text into Djot that reads back verbatim ─────────────────────────────────────
//
// text-document 1.12.2's own escaper (`escape_djot_inline`, `guard_djot_block_start`,
// `plain_text_to_djot`) left several ordinary strings for the parser to rewrite on the
// first load: `10:30:45` lost `:30:` as a symbol, a paragraph opening `I. ` became a
// list item and lost its numeral, straight quotes were curled, `--` and `...` became a
// dash and an ellipsis. The functions below close those gaps on top of the upstream
// ones, so an importer never stores text that the editor would change on opening it.
// 1.12.3 escapes them itself; every extra rule first checks whether the upstream
// function already escaped the character, so with 1.12.3 none escapes one twice.

/// Whether the pinned Djot parser strips `c` from the edges of a paragraph, when nothing
/// stands between it and the edge.
///
/// These are the ASCII whitespace characters: space, tab, line feed, form feed and
/// carriage return. A no-break space is not one of them and survives at an edge. The
/// editor keeps them too since `text-document` 1.12.3, which writes a paragraph's edge
/// blanks after or before an empty attribute, `{}`. What Skribisto writes itself (an
/// importer's paragraph, a plain-text field) leaves them out instead, as layout rather
/// than text, so that text is trimmed with [`trim_djot_whitespace`] before it is written
/// or compared.
pub fn is_djot_whitespace(c: char) -> bool {
    c.is_ascii_whitespace()
}

/// `s` without the leading and trailing characters a Djot paragraph drops when nothing
/// guards them.
pub fn trim_djot_whitespace(s: &str) -> &str {
    s.trim_matches(is_djot_whitespace)
}

/// What surrounds a piece of inline text, for the escaping rules that depend on it.
///
/// Two of Djot's inline constructs are made of characters that are harmless one at a
/// time: `--` and `...` become typographic dashes and an ellipsis, and `:word:` becomes a
/// symbol that the editor drops. A paragraph imported from a styled document arrives as
/// several runs, and one of those sequences can straddle two of them (`x-` in one run and
/// `-y` in the next, split at a comment boundary). Escaping each run on its own would
/// miss it, so the escaper is told what the reader sees on either side.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EscapeContext<'a> {
    /// The paragraph's text before this piece, as plain text rather than Djot. Only its
    /// last word and the character before that word are read.
    pub before: &'a str,
    /// The paragraph's text after this piece, as plain text. Only its first word and the
    /// character after that word are read.
    pub after: &'a str,
    /// Whether the piece is written between braced delimiters such as `{_…_}`.
    ///
    /// There an unescaped `=` can turn a paragraph that is one styled run into a block
    /// attribute line: `{_E=mc2_}` parses as the attribute `_E="mc2_"` and the paragraph
    /// disappears. Outside braces `=` means nothing and is left alone.
    pub braced: bool,
}

/// Inline plain text as Djot that the pinned parser reads back as exactly that text.
///
/// Built on `text_document::escape_djot_inline`, the escaper the editor's own Djot
/// export uses, and extended with the characters that version leaves open:
///
/// * `'` and `"`, which the parser curls into typographic quotes;
/// * a `:` that opens or closes a symbol (`:30:` in `10:30:45`) or sits against another
///   colon (`std::vector`), since a symbol is removed from the text;
/// * every `-` and `.` of a run of two or more, counting the neighbours in `context`,
///   which would become an en dash, an em dash or an ellipsis;
/// * `=` when `context.braced` says the text sits between braced delimiters.
///
/// A character the upstream escaper already put behind a backslash is left as it is.
///
/// Line starts are not handled here: a leading `#`, `-` or `A.` is a block marker only at
/// the start of a line, which is [`guard_djot_line_start`]'s job. `text` holds no line
/// break: a newline inside a Djot paragraph reads back as a space.
pub fn escape_djot_text(text: &str, context: EscapeContext<'_>) -> String {
    extend_inline_escapes(&text_document::escape_djot_inline(text), text, context)
}

/// Add the escapes `text` still needs to `escaped`, the output of an inline escaper run
/// over the same `text`.
///
/// When `escaped` is not `text` with some ASCII punctuation marks put behind a backslash
/// (an escaper whose output this does not recognise), every ASCII punctuation mark is
/// escaped instead. Djot reads a backslash before any of them as that mark, so the result
/// still reads back exactly.
fn extend_inline_escapes(escaped: &str, text: &str, context: EscapeContext<'_>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let already = escaped_flags(escaped, &chars)
        .unwrap_or_else(|| chars.iter().map(char::is_ascii_punctuation).collect());
    let neighbours = Neighbours::new(&chars, context);
    let mut out = String::with_capacity(escaped.len() + 8);
    for ((i, &c), &escaped) in chars.iter().enumerate().zip(&already) {
        if escaped || neighbours.needs_escape(i, c, context.braced) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Which characters of `text` the inline Djot `escaped` writes behind a backslash, or
/// `None` when `escaped` is not `text` with some punctuation marks escaped.
fn escaped_flags(escaped: &str, text: &[char]) -> Option<Vec<bool>> {
    let mut flags = Vec::with_capacity(text.len());
    let mut source = escaped.chars();
    for &expected in text {
        let (c, flag) = match source.next()? {
            '\\' => {
                // Djot reads `\` before anything but punctuation or a space as a literal
                // backslash, so an escape of anything else is not one this can keep.
                let c = source.next()?;
                if !c.is_ascii_punctuation() {
                    return None;
                }
                (c, true)
            }
            c => (c, false),
        };
        if c != expected {
            return None;
        }
        flags.push(flag);
    }
    source.next().is_none().then_some(flags)
}

/// A character Djot accepts inside a symbol's name, between its two colons.
fn is_symbol_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '_')
}

/// A piece of text with as much of its paragraph around it as the escaping rules read.
struct Neighbours {
    /// The kept end of the text before, the text itself, then the kept start of the text
    /// after.
    chars: Vec<char>,
    /// Where the text itself starts in `chars`.
    offset: usize,
}

impl Neighbours {
    fn new(text: &[char], context: EscapeContext<'_>) -> Self {
        // A symbol's name holds only symbol characters, so a scan for its other colon
        // never reads past the first character that is not one. Keeping that run plus
        // the character that stopped it is enough for every rule below.
        let mut before: Vec<char> = Vec::new();
        for c in context.before.chars().rev() {
            before.push(c);
            if !is_symbol_char(c) {
                break;
            }
        }
        before.reverse();
        let offset = before.len();
        let mut chars = before;
        chars.extend_from_slice(text);
        for c in context.after.chars() {
            chars.push(c);
            if !is_symbol_char(c) {
                break;
            }
        }
        Self { chars, offset }
    }

    /// Whether the character `c` at `i` in the text needs a backslash the upstream
    /// escaper does not give it.
    fn needs_escape(&self, i: usize, c: char, braced: bool) -> bool {
        let at = self.offset + i;
        match c {
            '\'' | '"' => true,
            '=' => braced,
            '-' | '.' => {
                let before = at.checked_sub(1).and_then(|p| self.chars.get(p));
                let after = self.chars.get(at + 1);
                before == Some(&c) || after == Some(&c)
            }
            ':' => self.opens_symbol(at) || self.closes_symbol(at),
            _ => false,
        }
    }

    /// Whether the colon at `at` starts a symbol: symbol characters, possibly none, up to
    /// the next colon.
    fn opens_symbol(&self, at: usize) -> bool {
        let rest = self.chars.get(at + 1..).unwrap_or_default();
        rest.iter().find(|c| !is_symbol_char(**c)) == Some(&':')
    }

    /// Whether the colon at `at` ends a symbol that started at an earlier colon.
    fn closes_symbol(&self, at: usize) -> bool {
        let head = self.chars.get(..at).unwrap_or_default();
        head.iter().rev().find(|c| !is_symbol_char(**c)) == Some(&':')
    }
}

/// A line of Djot whose start can never open a block.
///
/// `line` already holds inline Djot, as [`escape_djot_text`] or an emitter built on it
/// writes it. Built on `text_document::guard_djot_block_start` and extended with the
/// markers that version leaves open: a letter or roman ordered-list marker (`a.`, `B)`,
/// `iv.`, `(c)`) followed by a space, a tab or nothing; a leading `(`; a thematic break;
/// a `:::` or backtick fence; a footnote or link definition (`[^1]: …`); and any of these
/// after leading spaces or tabs, which the parser skips before it looks for a marker.
///
/// Where the line opens a block, one backslash goes before the character that makes it
/// one, so the text reads back unchanged. A line that opens none is returned as it came,
/// which is also why a line the upstream guard already neutralised is left alone.
///
/// A leading `{` is not touched. In escaped text it is always `\{`, and a styled run
/// written by [`push_djot_run`] opens with a braced delimiter that no attribute can start
/// once `=` inside it is escaped. The emitter writes a list item as its marker plus the
/// guarded content, so `- 1. x` keeps its `1.` as text.
pub fn guard_djot_line_start(line: &str) -> String {
    neutralise_block_start(&text_document::guard_djot_block_start(line))
}

/// Put one backslash where `line` would otherwise open a block.
fn neutralise_block_start(line: &str) -> String {
    let rest = line.trim_start_matches(|c: char| is_djot_whitespace(c) && c != '\n');
    let indent = line.len() - rest.len();
    // Every offset `block_marker_escape` returns sits before an ASCII character, so both
    // halves always exist.
    match block_marker_escape(rest).and_then(|at| line.split_at_checked(indent + at)) {
        Some((head, tail)) => format!("{head}\\{tail}"),
        None => line.to_string(),
    }
}

/// Where a backslash stops `rest`, a line with its indentation removed, from opening a
/// block, or `None` when it opens none.
///
/// Mirrors the block identification of jotdown 0.10, the parser behind text-document
/// (1.12.2 and 1.12.3 alike), one arm per marker it recognises.
fn block_marker_escape(rest: &str) -> Option<usize> {
    let mut chars = rest.chars();
    let first = chars.next()?;
    let second = chars.next();
    let space_or_end = |c: Option<char>| c.is_none_or(|c| c.is_ascii_whitespace());
    match first {
        '#' => space_or_end(rest.trim_start_matches('#').chars().next()).then_some(0),
        '>' => space_or_end(second).then_some(0),
        '|' => {
            let line = rest.trim_end_matches(is_djot_whitespace);
            (line.len() >= 2 && line.ends_with('|') && !line.ends_with("\\|")).then_some(0)
        }
        '[' => {
            let close = rest.get(1..)?.find(']')? + 1;
            rest.get(close + 1..)?.starts_with(':').then_some(close + 1)
        }
        '-' | '*' if is_thematic_break(rest) => Some(0),
        '-' | '*' | '+' => second.is_none_or(|c| c == ' ').then_some(0),
        ':' => (space_or_end(second) || is_fence(rest, ':')).then_some(0),
        '`' | '~' => is_fence(rest, first).then_some(0),
        '(' => Some(0),
        _ => ordered_list_delimiter(rest),
    }
}

/// Three or more of `-` and `*`, and nothing else but spaces or tabs.
fn is_thematic_break(rest: &str) -> bool {
    let mut marks = 0;
    for c in rest.chars() {
        match c {
            '-' | '*' => marks += 1,
            c if c.is_ascii_whitespace() => {}
            _ => return false,
        }
    }
    marks >= 3
}

/// Whether `rest` opens a fenced block with `fence` (a backtick, a tilde or a colon).
fn is_fence(rest: &str, fence: char) -> bool {
    let length = rest.chars().take_while(|c| *c == fence).count();
    if length < 3 {
        return false;
    }
    let line = rest.trim_end_matches(is_djot_whitespace);
    // The fence characters are ASCII, so their count is their length in bytes.
    let spec = line
        .get(length..)
        .unwrap_or_default()
        .trim_start_matches(is_djot_whitespace);
    if fence == ':' {
        spec.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-'))
    } else {
        !spec.chars().any(|c| c.is_ascii_whitespace() || c == '`')
    }
}

/// Where the delimiter of an ordered-list marker opening `rest` sits, or `None`.
///
/// A marker is a number of up to 19 digits, one letter, or up to 13 roman digits all of
/// one case, then `.` or `)`, then a space, a tab or the end of the line. The roman
/// reading wins where both apply, so `c.` and `mix.` open a list just as `a.` does.
fn ordered_list_delimiter(rest: &str) -> Option<usize> {
    fn is_roman_lower(c: char) -> bool {
        matches!(c, 'i' | 'v' | 'x' | 'l' | 'c' | 'd' | 'm')
    }
    fn is_roman_upper(c: char) -> bool {
        matches!(c, 'I' | 'V' | 'X' | 'L' | 'C' | 'D' | 'M')
    }
    fn is_digit(c: char) -> bool {
        c.is_ascii_digit()
    }
    fn nothing(_: char) -> bool {
        false
    }

    let first = rest.chars().next()?;
    let (continues, max_len): (fn(char) -> bool, usize) = if first.is_ascii_digit() {
        (is_digit, 19)
    } else if is_roman_lower(first) {
        (is_roman_lower, 13)
    } else if is_roman_upper(first) {
        (is_roman_upper, 13)
    } else if first.is_ascii_alphabetic() {
        (nothing, 1)
    } else {
        return None;
    };
    // Every character counted here is ASCII, so the count is also a byte offset.
    let len = 1 + rest
        .get(1..)?
        .chars()
        .take(max_len - 1)
        .take_while(|c| continues(*c))
        .count();
    let after_number = rest.get(len..)?;
    let delimiter = after_number.chars().next()?;
    if delimiter != '.' && delimiter != ')' {
        return None;
    }
    let after = after_number.get(1..)?.chars().next();
    after.is_none_or(|c| c.is_ascii_whitespace()).then_some(len)
}

/// Plain text as Djot that reads back as the same text, one paragraph per line.
///
/// For text that was never markup: a synopsis, a plain-text note or comment body, a field
/// from another application's form, a `.txt` file. Every line goes through
/// [`escape_djot_text`] and [`guard_djot_line_start`], where
/// `text_document::plain_text_to_djot` leaves `10:30:45`, `I. Introduction`, straight
/// quotes, `--` and `...` for the first load to rewrite.
///
/// # The contract
///
/// [`djot_plain_text`] of the result is `text` with each line trimmed of
/// [Djot whitespace](is_djot_whitespace), blank lines removed, and the lines joined by
/// one `\n`. `\r\n` and a lone `\r` both end a line. The lines and the lost blank
/// lines are the target's, not a choice: the parser joins paragraphs with exactly one
/// `\n` and reads a newline inside a paragraph as a space, so one paragraph per line is
/// the only shape that keeps every line, and no Djot brings back a blank line. The trim
/// is this function's own: since `text-document` 1.12.3 a paragraph can keep its edge
/// whitespace behind an empty attribute, `{}`, but in the fields and files converted
/// here (an imported synopsis, a `.txt` file, a comment body the v12 migration rewrites)
/// the spaces at a line's two ends are layout rather than writing.
pub fn plain_text_to_djot_verbatim(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8);
    for line in plain_text_lines(text) {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(&guard_djot_line_start(&escape_djot_text(
            line,
            EscapeContext::default(),
        )));
    }
    out
}

/// The lines of `text` a paragraph can hold: split at `\n`, `\r\n` or `\r`, trimmed of
/// Djot whitespace, blank ones dropped.
fn plain_text_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split(['\n', '\r'])
        .map(trim_djot_whitespace)
        .filter(|line| !line.is_empty())
}

/// The character styles a run of imported text can carry into Djot.
///
/// Named after what the writer sees rather than after Djot's constructs: underline is
/// written as Djot's insert (`{+…+}`) and strikethrough as its delete (`{-…-}`), which is
/// how text-document reads them back.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DjotInlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub superscript: bool,
    pub subscript: bool,
}

impl DjotInlineStyle {
    /// The braced delimiters this style is written with, outermost first.
    ///
    /// A character cannot be raised and lowered at once, so superscript wins when a
    /// caller asks for both.
    fn delimiters(self) -> impl DoubleEndedIterator<Item = (&'static str, &'static str)> {
        [
            (self.bold, "{*", "*}"),
            (self.italic, "{_", "_}"),
            (self.underline, "{+", "+}"),
            (self.strikethrough, "{-", "-}"),
            (self.superscript, "{^", "^}"),
            (self.subscript && !self.superscript, "{~", "~}"),
        ]
        .into_iter()
        .filter(|(on, _, _)| *on)
        .map(|(_, open, close)| (open, close))
    }

    fn is_plain(self) -> bool {
        self.delimiters().next().is_none()
    }
}

/// How much of a run's text [`push_djot_run_with`] puts behind a backslash.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DjotEscaping {
    /// Only what the pinned parser would otherwise rewrite, as [`escape_djot_text`] decides.
    /// Ordinary prose stays readable in the stored file.
    #[default]
    Needed,
    /// Every ASCII punctuation mark. Djot reads a backslash before any of them as that mark,
    /// so this reads back exactly whatever the text holds. It is the second attempt for a
    /// paragraph whose first writing did not read back as written.
    EveryMark,
}

/// `text` with every ASCII punctuation mark behind a backslash.
fn escape_every_mark(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for c in text.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Append one run of styled text to a paragraph being written as Djot.
///
/// The shape the document importer writes every run of text in:
///
/// * braced delimiters always (`{*…*}`, `{_…_}`, `{+…+}`, `{-…-}`, `{^…^}`, `{~…~}`),
///   which read the same inside a word (`half{*way*}`) and when nested, where bare
///   `*` and `_` depend on what surrounds them;
/// * the run's edge whitespace outside the delimiters, so a styled run never opens or
///   closes on a space;
/// * the text through [`escape_djot_text`], told what the reader sees on either side and
///   whether it sits between braces.
///
/// `before` and `after` are the paragraph's plain text on either side of `text`. The
/// caller trims the paragraph's own edges with [`trim_djot_whitespace`] before splitting
/// it into runs, and guards the finished line with [`guard_djot_line_start`]. A run that
/// is only whitespace is written without its style: `text-document` reads a style on
/// spaces alone, but drops it the first time the editor writes the paragraph back, so it
/// could not be kept.
pub fn push_djot_run(
    out: &mut String,
    text: &str,
    style: DjotInlineStyle,
    before: &str,
    after: &str,
) {
    push_djot_run_with(out, text, style, before, after, DjotEscaping::Needed);
}

/// [`push_djot_run`], escaping as `escaping` says.
pub fn push_djot_run_with(
    out: &mut String,
    text: &str,
    style: DjotInlineStyle,
    before: &str,
    after: &str,
    escaping: DjotEscaping,
) {
    let Some((lead, core, trail)) = split_edge_whitespace(text) else {
        out.push_str(text);
        return;
    };
    let context = EscapeContext {
        before: if lead.is_empty() { before } else { lead },
        after: if trail.is_empty() { after } else { trail },
        braced: !style.is_plain(),
    };
    out.push_str(lead);
    for (open, _) in style.delimiters() {
        out.push_str(open);
    }
    match escaping {
        DjotEscaping::Needed => out.push_str(&escape_djot_text(core, context)),
        DjotEscaping::EveryMark => out.push_str(&escape_every_mark(core)),
    }
    for (_, close) in style.delimiters().rev() {
        out.push_str(close);
    }
    out.push_str(trail);
}

/// `text` as its leading Djot whitespace, its core and its trailing Djot whitespace, or
/// `None` when it is only whitespace.
fn split_edge_whitespace(text: &str) -> Option<(&str, &str, &str)> {
    let without_lead = text.trim_start_matches(is_djot_whitespace);
    let core = without_lead.trim_end_matches(is_djot_whitespace);
    if core.is_empty() {
        return None;
    }
    let lead = text.strip_suffix(without_lead).unwrap_or_default();
    let trail = without_lead.strip_prefix(core).unwrap_or_default();
    Some((lead, core, trail))
}

/// Append one run of text written as code: a verbatim span, inside the braced delimiters
/// of `style`.
///
/// Nothing inside a verbatim span is markup, so the text is written as it is, between
/// backtick fences one longer than its longest run of backticks. When the text opens or
/// closes with a backtick, one space pads that side, which Djot removes again on reading.
/// Edge whitespace goes outside the span, as [`push_djot_run`] puts it outside delimiters.
pub fn push_djot_verbatim_run(out: &mut String, text: &str, style: DjotInlineStyle) {
    let Some((lead, core, trail)) = split_edge_whitespace(text) else {
        out.push_str(text);
        return;
    };
    let mut longest = 0;
    let mut current = 0;
    for c in core.chars() {
        if c == '`' {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }
    let fence = "`".repeat(longest + 1);
    let pad_start = if core.starts_with('`') { " " } else { "" };
    let pad_end = if core.ends_with('`') { " " } else { "" };
    out.push_str(lead);
    for (open, _) in style.delimiters() {
        out.push_str(open);
    }
    out.push_str(&fence);
    out.push_str(pad_start);
    out.push_str(core);
    out.push_str(pad_end);
    out.push_str(&fence);
    for (_, close) in style.delimiters().rev() {
        out.push_str(close);
    }
    out.push_str(trail);
}

/// A link or image destination as Djot reads it back unchanged.
///
/// The pinned parser keeps a destination's characters as they are written, backslashes
/// included, so escaping a `)` with one would store the backslash in the link. A bare
/// `(`/`)` pair is taken as nesting and a lone `)` ends the destination early, angle
/// brackets are kept in the target, and a backtick opens a verbatim span that swallows the
/// rest of the paragraph. Those characters, the others a URL may not hold unencoded
/// (`"`, `\`, `^`, `{`, `|`, `}`), whitespace and control characters are therefore
/// percent-encoded (`(` becomes `%28`), which names the same resource and reads back byte
/// for byte. Everything else is written as it came.
pub fn djot_link_destination(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for c in url.chars() {
        let encode = matches!(
            c,
            '(' | ')' | '\\' | '<' | '>' | '`' | '"' | '^' | '{' | '|' | '}'
        ) || c.is_whitespace()
            || c.is_control();
        if encode {
            let mut bytes = [0u8; 4];
            for byte in c.encode_utf8(&mut bytes).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// What the pinned parser reads a Djot string as, block by block.
///
/// The document importer proves what it writes against this before storing it: the text
/// every block reads back as, and the destination of every link, since a link whose target
/// read back differently would be a broken link the plain text cannot show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DjotReading {
    /// The addressable text, exactly as [`djot_plain_text`] reports it.
    pub text: String,
    /// One entry per block, in order.
    pub blocks: Vec<DjotBlockReading>,
}

/// One block of a [`DjotReading`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DjotBlockReading {
    /// The block's first character in [`DjotReading::text`].
    pub start: usize,
    /// The block's own text: from `start` to the end of its line.
    pub text: String,
    /// The destination of each link in the block, in order. Adjacent text carrying the
    /// same destination is one link.
    pub links: Vec<String>,
}

/// Read `djot` with the pinned parser: its addressable text, and every block's start, text
/// and link destinations. The same parse as [`djot_plain_text`], with more of it kept.
pub fn read_djot(djot: &str) -> Result<DjotReading> {
    if trim_djot_whitespace(djot).is_empty() {
        return Ok(DjotReading::default());
    }
    let doc = TextDocument::new();
    doc.set_djot(djot)?.wait()?;
    let text = doc.to_addressable_text()?;
    let chars: Vec<char> = text.chars().collect();
    let mut blocks = Vec::new();
    for block in doc.blocks() {
        let start = block.position();
        let line: String = chars
            .get(start..)
            .unwrap_or_default()
            .iter()
            .take_while(|c| **c != '\n')
            .collect();
        let mut links: Vec<String> = Vec::new();
        let mut previous: Option<String> = None;
        for fragment in block.fragments() {
            let href = match fragment {
                text_document::FragmentContent::Text { format, .. } => format.anchor_href,
                _ => None,
            };
            if let Some(target) = &href
                && previous.as_ref() != Some(target)
            {
                links.push(target.clone());
            }
            previous = href;
        }
        blocks.push(DjotBlockReading {
            start,
            text: line,
            links,
        });
    }
    Ok(DjotReading { text, blocks })
}

/// `djot` as the editor writes it back: read with the pinned parser, then written by the
/// same library's Djot writer, which is what the editor stores once the text is edited.
///
/// Two strings with the same result show the same words with the same formatting and links,
/// whatever markup spelled them: `It *always* is.` and `It {*always*} is.` agree, while
/// `It {_always_} is.` and a link to another destination do not. Blank input gives the
/// empty string.
pub fn djot_as_the_editor_writes_it(djot: &str) -> Result<String> {
    if trim_djot_whitespace(djot).is_empty() {
        return Ok(String::new());
    }
    let doc = TextDocument::new();
    doc.set_djot(djot)?.wait()?;
    Ok(doc.to_djot()?)
}

#[cfg(test)]
mod escape_tests;

#[cfg(test)]
mod storing_property_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// What an editor stores is what a load accepts: as written when it is accepted (the
    /// words are not even asked for), and as its words alone when it would be refused.
    #[test]
    fn djot_for_storing_is_always_what_a_load_accepts() {
        let fine = "A _fine_ line.".to_string();
        let stored = djot_for_storing(fine.clone(), || panic!("not asked")).expect("stored");
        assert_eq!((stored.djot, stored.flattened), (fine, false));

        let deep = "> ".repeat(crate::MAX_DJOT_DEPTH + 1) + "deep *words*";
        assert!(crate::djot_depth::admit(deep.clone()).is_err());
        let stored = djot_for_storing(deep, || Ok("deep words\n# not a heading".to_string()))
            .expect("stored");
        assert!(stored.flattened);
        assert_eq!(stored.djot, "deep words\n\n\\# not a heading");
        assert_eq!(
            crate::djot_depth::admit(stored.djot.clone()),
            Ok(stored.djot)
        );

        // The words could not be read: nothing is stored, and the caller is told.
        let deep = "> ".repeat(crate::MAX_DJOT_DEPTH + 1) + "x";
        assert!(djot_for_storing(deep, || Err(anyhow::anyhow!("no text"))).is_err());
    }

    fn deep_quote(words: &str) -> String {
        "> ".repeat(crate::MAX_DJOT_DEPTH + 4) + words
    }

    /// Only the block a load refuses is stored as its words. Every other block of the
    /// text keeps its bytes, formatting and all, and the document is not asked for its
    /// words. It used to be the whole row that lost its formatting.
    #[test]
    fn only_the_refused_block_is_stored_as_its_words() {
        let djot = format!(
            "An ordinary _opening_ line.\n\n{}\n\n\n1. a *list*\n2. of two\n\n| a | b |\n|---|---|\n| c | d |\n",
            deep_quote("the _deepest_ words\n> and their second line")
        );
        let stored =
            djot_for_storing(djot, || panic!("the whole text is not flattened")).expect("stored");
        assert!(stored.flattened);
        assert_eq!(
            stored.djot,
            // The refused paragraph's line break is a space, as a document shows it.
            "An ordinary _opening_ line.\n\nthe deepest words and their second line\n\n\
             1. a *list*\n2. of two\n\n| a | b |\n|---|---|\n| c | d |\n"
        );
        assert_eq!(crate::djot_depth::check(&stored.djot), Ok(()));
        // And it is settled: stored again, it is stored as it is.
        let again = djot_for_storing(stored.djot.clone(), || panic!("not asked")).expect("stored");
        assert_eq!((again.djot, again.flattened), (stored.djot, false));
    }

    /// One item of a list is a block: refused, it becomes paragraphs between the items
    /// before it and the items after it, each side still a list, with the blank lines
    /// that keep the paragraphs out of the item before.
    #[test]
    fn a_refused_item_leaves_the_items_around_it_a_list_each() {
        let djot = format!("- one\n- {}\n- three\n- four", deep_quote("two"));
        let stored = djot_for_storing(djot, || panic!("not asked")).expect("stored");
        assert_eq!(stored.djot, "- one\n\ntwo\n\n- three\n- four");
        let (text, _) = djot_plain_text(&stored.djot).expect("reads");
        assert_eq!(text, "one\ntwo\nthree\nfour");
    }

    /// Each way a load refuses a block is stored the same way: the block alone as its
    /// words, the paragraph beside it as it is.
    #[test]
    fn every_refusal_of_one_block_keeps_the_others() {
        let kept = "A _kept_ line.";
        let refused = [
            deep_quote("nested"),
            format!(
                "{} heading",
                "#".repeat(crate::djot_depth::MAX_HEADING_LEVEL + 1)
            ),
            "[".repeat(400_000),
        ];
        for block in refused {
            assert!(crate::djot_depth::admit(block.clone()).is_err());
            let stored = djot_for_storing(format!("{kept}\n\n{block}\n\n{kept}\n"), || {
                panic!("not asked")
            })
            .expect("stored");
            assert!(stored.flattened);
            assert!(stored.djot.starts_with("A _kept_ line.\n\n"));
            assert!(stored.djot.ends_with("\n\nA _kept_ line.\n"));
            assert_eq!(crate::djot_depth::check(&stored.djot), Ok(()));
        }
    }

    /// With no document to ask, the words are read off the Djot itself.
    #[test]
    fn a_body_with_no_document_is_stored_by_the_same_rule() {
        let fine = storable_djot("A _fine_ body.".to_string()).expect("stored");
        assert_eq!(
            (fine.djot.as_str(), fine.flattened),
            ("A _fine_ body.", false)
        );

        let whole = storable_djot(deep_quote("only _these_ words")).expect("stored");
        assert_eq!(
            (whole.djot.as_str(), whole.flattened),
            ("only these words", true)
        );

        let part = storable_djot(format!("_Kept._\n\n{}", deep_quote("flat"))).expect("stored");
        assert_eq!(
            (part.djot.as_str(), part.flattened),
            ("_Kept._\n\nflat", true)
        );

        // Too deep for its words to be told from its markers: refused, as a load would.
        assert!(storable_djot("> ".repeat(5_000) + "x").is_err());
    }

    /// A line break inside a paragraph stays one. Plume Creator's Qt HTML writes Shift+Enter
    /// as `<br />` inside a `<p>`, and an older Skribisto's Markdown as a hard break: each
    /// line used to come in as a paragraph of its own, and a `<br />` with no space around
    /// it ran the two lines' words together.
    #[test]
    fn a_line_break_inside_a_paragraph_stays_one() {
        let plume =
            html_to_djot_and_text("<p>Roses are red,<br />violets are blue.</p>").expect("convert");
        assert_eq!(plume.text, "Roses are red,\u{2028}violets are blue.");
        assert_eq!(plume.djot, "Roses are red,\\\nviolets are blue.");
        let legacy =
            markdown_to_djot_and_text("Roses are red,  \nviolets are blue.\n").expect("convert");
        assert_eq!(legacy.text, "Roses are red,\u{2028}violets are blue.");
    }

    /// The contract the importer's comment anchoring is built on: blocks are joined
    /// by exactly **one** character in the plain text, and every block's reported
    /// start is that plain text's own character index.
    #[test]
    fn plain_text_joins_blocks_with_one_character_and_reports_where_each_starts() {
        let djot = "First paragraph.\n\nSecond *emphasised* paragraph.\n\nThird.";
        let (text, starts) = djot_plain_text(djot).expect("convert");

        assert_eq!(
            text, "First paragraph.\nSecond emphasised paragraph.\nThird.",
            "markup is not part of the space an anchor is measured in"
        );
        assert_eq!(starts.len(), 3);
        assert_eq!(starts[0], 0);
        for (i, start) in starts.iter().enumerate() {
            let chars: Vec<char> = text.chars().collect();
            let head: String = chars[*start..(*start + 5).min(chars.len())]
                .iter()
                .collect();
            assert!(
                ["First", "Secon", "Third"].contains(&head.as_str()),
                "block {i} starts mid-word at {start}: {head:?}"
            );
        }
    }

    /// The escaped marker `plan.rs` splices into a row is a paragraph like any
    /// other, and reads back as the glyph a writer sees — so a comment that sits
    /// after one is not knocked out of alignment by it.
    #[test]
    fn an_escaped_scene_break_reads_back_as_its_glyph() {
        let (text, starts) = djot_plain_text("Before.\n\n\\* \\* \\*\n\nAfter.").expect("convert");
        assert_eq!(text, "Before.\n* * *\nAfter.");
        assert_eq!(starts.len(), 3);
    }

    /// Replace the first `needle` in `text` (a range counted in characters).
    fn edit_at(text: &str, needle: &str, replacement: &str) -> TextEdit {
        let byte = text.find(needle).expect("the needle is in the text");
        TextEdit {
            start: text[..byte].chars().count(),
            len: needle.chars().count(),
            replacement: replacement.to_string(),
        }
    }

    /// The replacement is plain text, escaped against what surrounds it: `30` between
    /// two colons would make `:30:` a Djot symbol, which the parser drops, if it were
    /// spliced into the string raw.
    #[test]
    fn rewritten_text_reads_back_exactly_as_replaced() {
        let djot = markdown_to_djot("Meet at 10:{X}:45, it's \"late\".").expect("convert");
        let out =
            rewrite_djot_text(&djot, |text| vec![edit_at(text, "{X}", "30")]).expect("rewrite");
        assert_eq!(
            djot_plain_text(&out).expect("read back").0,
            "Meet at 10:30:45, it's \"late\".",
            "rewritten to {out:?}"
        );
    }

    /// Offsets are characters of the addressable text, so an accented letter or an
    /// earlier paragraph does not shift the range.
    #[test]
    fn edits_address_characters_across_paragraphs() {
        let djot = "Première ligne, déjà.\n\nPuis {X} et _{Y}_.";
        let out = rewrite_djot_text(djot, |text| {
            vec![edit_at(text, "{X}", "Élise"), edit_at(text, "{Y}", "Zoé")]
        })
        .expect("rewrite");
        assert_eq!(out, "Première ligne, déjà.\n\nPuis Élise et _Zoé_.");
    }

    /// Nothing to replace: the Djot comes back byte for byte, not re-canonicalised.
    #[test]
    fn djot_with_nothing_to_replace_is_returned_untouched() {
        for djot in ["An *odd*   spacing kept.", "", "   "] {
            assert_eq!(
                rewrite_djot_text(djot, |_| Vec::new()).expect("rewrite"),
                djot
            );
        }
    }

    #[test]
    fn empty_djot_has_no_text_and_no_blocks() {
        assert_eq!(
            djot_plain_text("   ").expect("convert"),
            (String::new(), Vec::new())
        );
    }

    /// The parser keeps a paragraph that is only a no-break space, so the text an anchor
    /// is measured in must keep it as well.
    #[test]
    fn a_paragraph_of_only_a_no_break_space_is_still_a_paragraph() {
        assert_eq!(
            djot_plain_text("\u{a0}").expect("convert"),
            ("\u{a0}".to_string(), vec![0])
        );
    }

    /// Markup that spells the same formatting agrees; a different style or a different link
    /// destination over the same words does not.
    #[test]
    fn the_editors_writing_tells_formatting_apart_but_not_its_spelling() {
        let same = |a: &str, b: &str| {
            djot_as_the_editor_writes_it(a).expect("convert")
                == djot_as_the_editor_writes_it(b).expect("convert")
        };
        assert!(same("It *always* is.", "It {*always*} is."));
        assert!(same("At 10\\:30.", "At 10\\:30."));
        assert!(!same("It *always* is.", "It {_always_} is."));
        assert!(!same("It *always* is.", "It always is."));
        assert!(!same(
            "See [the map](https://a.example/map).",
            "See [the map](https://b.example/map)."
        ));
        assert_eq!(djot_as_the_editor_writes_it(" \n ").expect("convert"), "");
    }

    /// One parse, two answers — and they must be answers about the same document.
    #[test]
    fn the_djot_and_the_plain_text_of_one_conversion_agree() {
        let converted =
            html_to_djot_and_text("<p>A <strong>bold</strong> word.</p><p>Second one.</p>")
                .expect("convert");
        assert_eq!(converted.djot, "A *bold* word.\n\nSecond one.");
        assert_eq!(converted.text, "A bold word.\nSecond one.");
        assert_eq!(
            djot_plain_text(&converted.djot).expect("convert").0,
            converted.text
        );
        assert!(!converted.flattened);
    }

    /// A list held to its levels keeps every item, its words and its formatting, and
    /// writes the deeper ones beside the deepest kept, the next load reading them as list
    /// items at that level.
    #[test]
    fn a_markdown_list_is_held_to_the_levels_asked_for() {
        let markdown: String = (0..6)
            .map(|level| format!("{}- item *{level}*\n", "  ".repeat(level)))
            .collect();
        let (held, moved) = markdown_to_djot_within_list_levels(&markdown, 3).expect("convert");
        assert_eq!(moved, 3, "the items of the fourth, fifth and sixth levels");
        assert!(!held.flattened);
        assert_eq!(
            held.text, "item 0\nitem 1\nitem 2\nitem 3\nitem 4\nitem 5",
            "every item's words"
        );
        let doc = TextDocument::new();
        doc.set_djot(&held.djot)
            .expect("parse")
            .wait()
            .expect("parse");
        let depths: Vec<u8> = doc
            .blocks()
            .iter()
            .filter_map(|block| block.list().map(|list| list.indent()))
            .collect();
        assert_eq!(depths, vec![0, 1, 2, 2, 2, 2], "{}", held.djot);
        assert!(held.djot.contains("- item _5_"), "{}", held.djot);

        let (as_written, moved) =
            markdown_to_djot_within_list_levels(&markdown, 16).expect("convert");
        assert_eq!(moved, 0);
        assert_eq!(
            as_written,
            markdown_to_djot_and_text(&markdown).expect("convert")
        );
    }

    #[test]
    fn markdown_emphasis_survives_into_both_answers() {
        let converted = markdown_to_djot_and_text("He was *utterly* lost.").expect("convert");
        assert_eq!(
            converted.djot, "He was _utterly_ lost.",
            "Djot italics, not Markdown's"
        );
        assert_eq!(converted.text, "He was utterly lost.");
        assert!(!converted.flattened);
    }

    /// Markup nested past what a bundle may hold is kept as its words, in a form the next
    /// load accepts, and says so. Converted as written, each of these was prose the load
    /// refuses, which would have left the project unopenable.
    #[test]
    fn markup_nested_past_the_ceiling_is_stored_as_words_a_load_accepts() {
        let quoted_markdown = format!("{}Deep words.", "> ".repeat(150));
        let listed_markdown = (0..120)
            .map(|level| format!("{}- Level {level}.", "  ".repeat(level)))
            .collect::<Vec<_>>()
            .join("\n");
        let quoted_html = format!(
            "{}<p>Deep words.</p>{}",
            "<blockquote>".repeat(150),
            "</blockquote>".repeat(150)
        );
        let conversions = [
            (
                "quoted Markdown",
                markdown_to_djot_and_text(&quoted_markdown),
            ),
            (
                "a nested Markdown list",
                markdown_to_djot_and_text(&listed_markdown),
            ),
            ("quoted HTML", html_to_djot_and_text(&quoted_html)),
        ];
        for (shape, converted) in conversions {
            let converted = converted.expect("convert");
            assert!(converted.flattened, "{shape}: the markup could not be kept");
            assert!(
                crate::djot_depth::check(&converted.djot).is_ok(),
                "{shape}: a load must accept {:?}",
                converted.djot
            );
            assert_eq!(
                djot_plain_text(&converted.djot).expect("parse").0,
                converted.text,
                "{shape}: the text is what the stored Djot reads back as"
            );
        }
        let quoted = markdown_to_djot_and_text(&quoted_markdown).expect("convert");
        assert_eq!(quoted.text, "Deep words.");
        let listed = markdown_to_djot_and_text(&listed_markdown).expect("convert");
        for level in [0, 60, 119] {
            assert!(
                listed.text.contains(&format!("Level {level}.")),
                "every item's words arrive: {:?}",
                listed.text
            );
        }

        // Indentation opens no container, so a code block set four hundred columns in
        // nests nothing: it is kept as written, its indentation with it, and the load
        // accepts it (`djot_depth`'s "a line that opens nothing counts nothing").
        let indented_code = format!("```\n{}Deep words.\n```", " ".repeat(300));
        let preformatted_html = format!("<pre>{}Deep words.</pre>", " ".repeat(300));
        for (shape, converted) in [
            (
                "an indented code block",
                markdown_to_djot_and_text(&indented_code),
            ),
            (
                "preformatted HTML",
                html_to_djot_and_text(&preformatted_html),
            ),
        ] {
            let converted = converted.expect("convert");
            assert!(!converted.flattened, "{shape}: {:?}", converted.djot);
            assert!(
                crate::djot_depth::check(&converted.djot).is_ok(),
                "{shape}: a load must accept {:?}",
                converted.djot
            );
            assert!(
                converted
                    .text
                    .contains(&format!("{}Deep words.", " ".repeat(300))),
                "{shape}: the code keeps its indentation: {:?}",
                converted.text
            );
        }

        // Nesting a bundle holds is kept as it is.
        let kept =
            markdown_to_djot_and_text(&format!("{}Words.", "> ".repeat(20))).expect("convert");
        assert!(!kept.flattened);
        assert!(kept.djot.starts_with("> > "), "{:?}", kept.djot);
    }

    // ── Typed text is stored in NFC ─────────────────────────────────────────────

    /// "été" and "Việt" typed with combining marks, "한글" with conjoining jamo.
    const E: &str = "e\u{301}te\u{301}";
    const V: &str = "Vie\u{323}\u{302}t";
    const H: &str = "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}";

    /// A character that is not another one typed differently is stored as written,
    /// through both doors (`skribisto_model::text_form`).
    #[test]
    fn a_character_that_is_no_other_typed_differently_is_stored_as_written() {
        for written in [
            "\u{fa19}\u{7530}",
            "\u{2126} \u{212b} \u{212a}",
            "a\u{37e}",
            "\u{1fef}x\u{1fef}",
            "x \u{2000} y",
            "# \u{f9dc}\n\n- \u{958}\n",
        ] {
            assert_eq!(typed_text_in_nfc(written.to_string()), written);
            assert_eq!(
                storable_djot(written.to_string()).expect("storable").djot,
                written
            );
            let stored = djot_for_storing(written.to_string(), || unreachable!("it is admitted"))
                .expect("stored");
            assert_eq!((stored.djot.as_str(), stored.flattened), (written, false));
        }
        assert_eq!(
            typed_text_in_nfc("caf\u{e9} \u{fa1b} cafe\u{301}".to_string()),
            "caf\u{e9} \u{fa1b} caf\u{e9}"
        );
    }

    #[test]
    fn the_text_an_editor_wrote_is_stored_in_nfc() {
        let typed = format!(
            "# Un {E}\n\nUn _{E}_ \u{e0} *{V}* Nam, {H}.\n\n- {E}\n- hiver\n\n> {V}\n\n| {E} | b |\n|---|---|\n| {H} | d |\n"
        );
        let composed = "# Un \u{e9}t\u{e9}\n\nUn _\u{e9}t\u{e9}_ \u{e0} *Vi\u{1ec7}t* Nam, \u{d55c}\u{ae00}.\n\n- \u{e9}t\u{e9}\n- hiver\n\n> Vi\u{1ec7}t\n\n| \u{e9}t\u{e9} | b |\n|---|---|\n| \u{d55c}\u{ae00} | d |\n";
        assert_eq!(typed_text_in_nfc(typed.clone()), composed);
        // Through both doors a text is stored by.
        let stored = djot_for_storing(typed.clone(), || panic!("not asked")).expect("store");
        assert_eq!(stored.djot, composed);
        assert!(!stored.flattened);
        assert_eq!(storable_djot(typed).expect("store").djot, composed);
        // A text in that form already is the same `String`, untouched.
        assert_eq!(typed_text_in_nfc(composed.to_string()), composed);
        assert_eq!(
            storable_djot(composed.to_string()).expect("store").djot,
            composed
        );
    }

    /// What is not prose to the parser keeps its bytes: another spelling there is
    /// another meaning.
    #[test]
    fn code_raw_markup_and_addresses_keep_their_bytes() {
        let typed = format!(
            "Du code `{E}` et `{V}`{{=html}}, $`{E}`, un [lien {E}](https://example.org/{E}) \
             et [un autre][{E}], [{E}][], <https://example.org/{E}>.\n\n```\n{E} == \u{e9}t\u{e9}\n```\n\n``` =html\n<p>{V}</p>\n```\n\n\
             {{title=\"{E}\"}}\nUn paragraphe {E}.\n\n[{E}]: https://example.org/{V}\n"
        );
        let stored = typed_text_in_nfc(typed.clone());
        let composed = "\u{e9}t\u{e9}";
        assert!(
            stored.contains(&format!("`{E}` et `{V}`{{=html}}, $`{E}`")),
            "{stored:?}"
        );
        assert!(
            stored.contains(&format!("[lien {composed}](https://example.org/{E})")),
            "{stored:?}"
        );
        assert!(stored.contains(&format!("```\n{E} == \u{e9}t\u{e9}\n```")));
        assert!(stored.contains(&format!("``` =html\n<p>{V}</p>\n```")));
        assert!(stored.contains(&format!("{{title=\"{E}\"}}\nUn paragraphe {composed}.")));
        assert!(stored.contains(&format!("[{E}]: https://example.org/{V}")));
        assert!(stored.contains(&format!(
            "[un autre][{E}], [{E}][], <https://example.org/{E}>"
        )));
        // The same text to a reader, block for block.
        let (was, was_blocks) = djot_plain_text(&typed).expect("text");
        let (is, is_blocks) = djot_plain_text(&stored).expect("text");
        assert_eq!(was_blocks.len(), is_blocks.len());
        assert_eq!(
            skribisto_model::text_form::composed(&was),
            skribisto_model::text_form::composed(&is)
        );
    }

    /// A change of form that would change the text is not made: `>` followed by a
    /// combining solidus composes to one character, which the backslash before it no
    /// longer escapes.
    #[test]
    fn a_change_of_form_that_would_change_the_text_is_not_made() {
        for typed in ["a \\>\u{338} b", "\\=\u{338}", "x \\<\u{338}y"] {
            let stored = typed_text_in_nfc(typed.to_string());
            let (was, _) = djot_plain_text(typed).expect("text");
            let (is, _) = djot_plain_text(&stored).expect("text");
            assert_eq!(
                skribisto_model::text_form::composed(&was),
                skribisto_model::text_form::composed(&is),
                "{typed:?} stored as {stored:?}"
            );
        }
        // A text a load refuses is returned as it is, unparsed.
        let deep = format!("{}{E}", "> ".repeat(crate::MAX_DJOT_DEPTH + 50));
        assert_eq!(typed_text_in_nfc(deep.clone()), deep);
    }

    /// A link found by a heading's text goes on finding it once the heading is
    /// composed: its own text is composed with it. Left as written, as every other
    /// link by reference is, it pointed at nothing.
    #[test]
    fn a_link_found_by_a_headings_text_still_finds_it() {
        use jotdown::{Container, Event, LinkType, SpanLinkType};
        let resolved = |djot: &str| -> Vec<bool> {
            jotdown::Parser::new(djot)
                .filter_map(|event| match event {
                    Event::Start(Container::Link(_, LinkType::Span(kind)), _) => {
                        Some(kind == SpanLinkType::Reference)
                    }
                    _ => None,
                })
                .collect()
        };
        let typed = format!("# Un {E}\n\nVoir [Un {E}][] et [le lien][Un {E}].\n");
        assert_eq!(
            resolved(&typed),
            [true, true],
            "both find the heading as typed"
        );

        let stored = typed_text_in_nfc(typed.clone());
        let composed = "\u{e9}t\u{e9}";
        assert!(
            stored.starts_with(&format!("# Un {composed}\n")),
            "{stored:?}"
        );
        assert!(stored.contains(&format!("[Un {composed}][]")), "{stored:?}");
        assert_eq!(
            resolved(&stored),
            resolved(&typed),
            "and as stored: {stored:?}"
        );

        // A link by reference with a definition of its own keeps its spelling, with
        // the definition, heading or not.
        let defined = format!("# Un {E}\n\nVoir [{E}][].\n\n[{E}]: https://example.org/\n");
        let stored = typed_text_in_nfc(defined.clone());
        assert!(stored.contains(&format!("[{E}][]")), "{stored:?}");
        assert!(stored.contains(&format!("[{E}]: https://example.org/")));
        assert_eq!(resolved(&stored), [true]);
    }

    /// A link by reference found by a definition is told from one found by a heading's
    /// text by what it finds, not by its label as written: with attributes of its own
    /// (`[text][label]{.c}`) or a label over a line break, the label was once misread,
    /// the link taken for one found by a heading and its label composed. The label
    /// then named no definition, and the whole text was stored as typed, the words
    /// around it uncomposed.
    #[test]
    fn a_link_found_by_a_definition_is_told_by_what_it_finds() {
        let typed = format!("Voir [le lien][{E}]{{.c}} et {E}.\n\n[{E}]: https://example.org/\n");
        let stored = typed_text_in_nfc(typed.clone());
        assert_eq!(
            stored,
            format!("Voir [le lien][{E}]{{.c}} et \u{e9}t\u{e9}.\n\n[{E}]: https://example.org/\n")
        );
        assert_eq!(link_targets(&stored), link_targets(&typed));
        // One found by a heading's text with attributes of its own is composed with
        // the heading, as one without them is.
        let typed = format!("# Un {E}\n\nVoir [Un {E}][]{{.c}}.\n");
        assert_eq!(
            typed_text_in_nfc(typed),
            "# Un \u{e9}t\u{e9}\n\nVoir [Un \u{e9}t\u{e9}][]{.c}.\n"
        );
        // A label written over a line break, in a quotation: the parser makes it
        // of its pieces past the markers, and the link is found by the definition.
        let typed = format!("> Voir [le lien][{E}\n> ] et {E}.\n\n[{E}]: u\n");
        assert_eq!(
            typed_text_in_nfc(typed),
            format!("> Voir [le lien][{E}\n> ] et \u{e9}t\u{e9}.\n\n[{E}]: u\n")
        );
    }

    /// A picture found by a heading's text is composed with the heading, its label and
    /// its description: it goes on finding it, and the text around it is composed.
    /// Taken as kept as written, its label stayed as typed while the heading was
    /// composed, so the two read otherwise and the whole text was stored as typed.
    #[test]
    fn a_picture_found_by_a_heading_is_composed_with_it() {
        let c = "\u{e9}t\u{e9}";
        for (typed, stored) in [
            (
                format!("# Un {E}\n\nVoir ![lampe][Un {E}] et {E}.\n"),
                format!("# Un {c}\n\nVoir ![lampe][Un {c}] et {c}.\n"),
            ),
            (
                format!("# Un {E}\n\nVoir ![Un {E}][] et {E}.\n"),
                format!("# Un {c}\n\nVoir ![Un {c}][] et {c}.\n"),
            ),
            (
                format!("# Un {E}\n\nVoir ![lampe {E}][Un {E}]{{.c}} et {E}.\n"),
                format!("# Un {c}\n\nVoir ![lampe {c}][Un {c}]{{.c}} et {c}.\n"),
            ),
        ] {
            let is = typed_text_in_nfc(typed.clone());
            assert_eq!(is, stored);
            assert_eq!(link_targets(&is), link_targets(&typed));
            assert!(link_targets(&is)[0].0.contains("Reference"), "{is:?}");
        }
    }

    /// The text of a link or a picture whose label is written apart from it is text,
    /// and is composed; the label, and the definition it names, are kept as typed.
    /// Where the text is the label (`[text][]`), it is kept with it.
    #[test]
    fn the_text_of_a_link_with_a_label_of_its_own_is_composed() {
        let c = "\u{e9}t\u{e9}";
        for (typed, stored) in [
            (
                format!(
                    "Voir [le lien {E}][label]{{.c}} et {E}.\n\n[label]: https://example.org/\n"
                ),
                format!(
                    "Voir [le lien {c}][label]{{.c}} et {c}.\n\n[label]: https://example.org/\n"
                ),
            ),
            (
                format!("Voir [le lien {E}][{E}] et ![{E}][{E}].\n\n[{E}]: u\n"),
                format!("Voir [le lien {c}][{E}] et ![{c}][{E}].\n\n[{E}]: u\n"),
            ),
            (
                format!("Voir [{E}][] et {E}.\n\n[{E}]: u\n"),
                format!("Voir [{E}][] et {c}.\n\n[{E}]: u\n"),
            ),
            // One that finds nothing: its label is kept, its text composed.
            (
                format!("Voir [le lien {E}][nulle part] et {E}.\n"),
                format!("Voir [le lien {c}][nulle part] et {c}.\n"),
            ),
        ] {
            let is = typed_text_in_nfc(typed.clone());
            assert_eq!(is, stored);
            assert_eq!(link_targets(&is), link_targets(&typed));
        }
    }

    /// An address that names a heading by its automatic id is composed with the
    /// heading, so it goes on finding it: an inline link's, a picture's, a
    /// definition's. Left as typed, the heading's id changed under it and it found
    /// nothing. An id given by an attribute is not the heading's text: it stays as
    /// typed, and so does its address.
    #[test]
    fn an_address_naming_a_heading_by_its_automatic_id_is_composed_with_it() {
        let c = "\u{e9}t\u{e9}";
        for (typed, stored) in [
            (
                format!("# Un {E}\n\n[voir](#Un-{E})\n"),
                format!("# Un {c}\n\n[voir](#Un-{c})\n"),
            ),
            (
                format!("# Un {E}\n\n![voir](#Un-{E}){{.c}}\n"),
                format!("# Un {c}\n\n![voir](#Un-{c}){{.c}}\n"),
            ),
            (
                format!("[voir]: #Un-{E}\n\n[voir][]\n\n# Un {E}\n"),
                format!("[voir]: #Un-{c}\n\n[voir][]\n\n# Un {c}\n"),
            ),
            // An id given by an attribute is no automatic id: composing never
            // changes it.
            (
                format!("{{#Un}}\n# Un {E}\n\n[voir](#Un) et {E}\n"),
                format!("{{#Un}}\n# Un {c}\n\n[voir](#Un) et {c}\n"),
            ),
        ] {
            let is = typed_text_in_nfc(typed.clone());
            assert_eq!(is, stored);
            assert_eq!(link_finds(&is), link_finds(&typed));
            assert!(link_finds(&is)[0].1.starts_with("element"), "{is:?}");
        }
    }

    /// Composing a heading can give it the id another element has: a link that named
    /// that other one would then name the heading. Composition is given up, and the
    /// text is stored as typed; the check compares what each address finds, never
    /// addresses folded to one form, which saw nothing here. So is it when a link that
    /// found nothing would come to find the heading.
    #[test]
    fn composition_that_would_retarget_an_address_is_given_up() {
        // A quoted id takes any character; `{#é}` would be no attribute at all.
        let typed = "# e\u{301}\n\n[go](#\u{e9})\n\n{id=\"\u{e9}\"}\n# Other\n".to_string();
        assert_eq!(link_finds(&typed).len(), 1);
        assert_eq!(link_finds(&typed)[0].0, "Span(Inline)");
        assert_eq!(link_finds(&typed)[0].1, "element 6 of 1");
        let candidate = composed_where_text(&typed);
        assert_eq!(link_targets(&candidate), link_targets(&typed));
        assert_ne!(link_finds(&candidate), link_finds(&typed));
        assert_eq!(typed_text_in_nfc(typed.clone()), typed);
        let typed = "# e\u{301}\n\n[go](#\u{e9})\n".to_string();
        assert_ne!(link_finds(&composed_where_text(&typed)), link_finds(&typed));
        assert_eq!(typed_text_in_nfc(typed.clone()), typed);
        // The element named comes first and still would be found first, but its id
        // would be shared: an id two elements have names neither surely.
        // A heading that takes a number once composed is still the heading its own
        // picture finds: kept composed. The case the property found at 150,000 cases,
        // in its clause that compared addresses folded to one form.
        let typed = format!("# {c}\n## ![{E}][]\n", c = "\u{e9}t\u{e9}");
        let is = typed_text_in_nfc(typed.clone());
        assert_eq!(is, "# \u{e9}t\u{e9}\n## ![\u{e9}t\u{e9}][]\n");
        assert_eq!(link_finds(&is), link_finds(&typed));
        let typed = "{id=\"\u{e9}\"}\n# Other\n\n# e\u{301}\n\n[go](#\u{e9})\n".to_string();
        let candidate = composed_where_text(&typed);
        assert_ne!(link_finds(&candidate), link_finds(&typed));
        assert_eq!(link_finds(&candidate)[0].1, "element 2 of 2");
        assert_eq!(typed_text_in_nfc(typed.clone()), typed);
    }

    /// A link is found by a heading when its label is no definition's, as the parser
    /// resolves it, whatever a definition's address says. Told by addresses, a
    /// definition that named the heading by its id took the link for its own, and the
    /// whole text was stored as typed.
    #[test]
    fn a_link_is_told_found_by_a_heading_by_its_label() {
        let c = "\u{e9}t\u{e9}";
        let typed = format!("[other]: #Un-{E}\n\n# Un {E}\n\n[Un {E}][]\n\net {E}.\n");
        let is = typed_text_in_nfc(typed.clone());
        assert_eq!(
            is,
            format!("[other]: #Un-{c}\n\n# Un {c}\n\n[Un {c}][]\n\net {c}.\n")
        );
        assert_eq!(link_finds(&is), link_finds(&typed));
        assert_eq!(
            references(&typed).into_values().collect::<Vec<_>>(),
            [Reference::ByHeading]
        );
        // A definition with an attribute line above it: what opens it starts at that
        // line, and its label is still the one read. Its link is its own.
        let typed = format!("{{.c}}\n[Un {E}]: u\n\n# Un {E}\n\n[Un {E}][] {E}\n");
        assert_eq!(
            references(&typed).into_values().collect::<Vec<_>>(),
            [Reference::TextIsLabel]
        );
        assert_eq!(
            typed_text_in_nfc(typed.clone()),
            format!("{{.c}}\n[Un {E}]: u\n\n# Un {c}\n\n[Un {E}][] {c}\n")
        );
        // A label that is a definition's and a heading's text both, the definition
        // naming that heading: the link is the definition's, and goes on finding the
        // same heading.
        let typed = format!("[Un {E}]: #Un-{E}\n\n# Un {E}\n\n[Un {E}][]\n");
        let is = typed_text_in_nfc(typed.clone());
        assert_eq!(link_finds(&is), link_finds(&typed));
        assert!(link_finds(&is)[0].1.starts_with("element"), "{is:?}");
    }

    /// A definition whose label is a heading's text and whose address is that heading's
    /// id gives its link its attributes: the link is told found by the definition, and
    /// keeps them. Told by the address alone it was the heading's, was composed with
    /// it, no longer had the definition's label, and lost its class. Labels that hold a
    /// `[` too: a label goes to the first `]`.
    #[test]
    fn a_link_keeps_the_attributes_of_a_definition_naming_the_heading() {
        let c = "\u{e9}t\u{e9}";
        // The definition's label, the rest of the heading's text as written, the link,
        // how it is composed, and the link as stored. An escaped `[` is one in the
        // label a text makes, and stays escaped in a label written apart from it.
        for (label, heading, link, how, kept) in [
            (
                format!("{E}x"),
                "x",
                format!("[{E}x][]"),
                Reference::TextIsLabel,
                format!("[{E}x][]"),
            ),
            (
                format!("{E}x"),
                "x",
                format!("[{E}][{E}x]"),
                Reference::Labelled,
                format!("[{c}][{E}x]"),
            ),
            (
                format!("{E}[x"),
                "[x",
                format!("[{E}\\[x][]"),
                Reference::TextIsLabel,
                format!("[{E}\\[x][]"),
            ),
            (
                format!("{E}\\[x"),
                "\\\\[x",
                format!("![{E}][{E}\\[x]"),
                Reference::Labelled,
                format!("![{c}][{E}\\[x]"),
            ),
        ] {
            let typed = format!("{{.c}}\n[{label}]: #{E}x\n\n# {E}{heading}\n\n{link} {E}\n");
            assert_eq!(
                references(&typed).into_values().collect::<Vec<_>>(),
                [how],
                "{typed:?}"
            );
            let finds = link_finds(&typed);
            assert!(finds[0].1.starts_with("element"), "{finds:?}");
            assert!(finds[0].2.contains(".c"), "{finds:?}");
            let is = typed_text_in_nfc(typed.clone());
            assert_eq!(
                is,
                format!("{{.c}}\n[{label}]: #{c}x\n\n# {c}{heading}\n\n{kept} {c}\n")
            );
            assert_eq!(link_finds(&is), finds);
        }
        // The check itself: the same element found, without the class, is not the same.
        let found = "{.c}\n[n]: #Title\n\n# Title\n\n[go][n]\n";
        let lost = "{.c}\n[n]: #Title\n\n# Title\n\n[go][Title]\n";
        assert_eq!(link_finds(found)[0].1, link_finds(lost)[0].1);
        assert!(!reads_the_same(found, lost));
    }

    /// Composition is given up for one reason: composing would change what a link or
    /// a picture finds. Here a link whose label is one spelling with a heading's text
    /// typed in the other form finds nothing; composed, the heading would be found.
    /// The text is stored as typed. The case the property found once it held every
    /// text to being composed.
    #[test]
    fn composition_is_given_up_only_where_a_link_would_find_another_thing() {
        let typed = format!("# [\u{e9}t\u{e9}][]\n## {E}\n");
        let candidate = composed_where_text(&typed);
        assert_eq!(candidate, "# [\u{e9}t\u{e9}][]\n## \u{e9}t\u{e9}\n");
        assert_ne!(link_targets(&candidate), link_targets(&typed));
        assert_eq!(typed_text_in_nfc(typed.clone()), typed);
    }

    /// What is composed is written out in the order it stands in the text: the parser
    /// gives a table's caption before its rows, and a caption composed first had the
    /// cells before it left as typed, composed only by the next store. The case the
    /// property found at 150,000 cases.
    #[test]
    fn a_tables_cells_are_composed_with_its_caption() {
        let typed = format!("| lamp | {E} |\n|---|---|\n| ![lamp | {E}](u) |\n^ {E}\n{E}\n");
        let stored = typed_text_in_nfc(typed);
        let composed = "\u{e9}t\u{e9}";
        assert_eq!(
            stored,
            format!(
                "| lamp | {composed} |\n|---|---|\n| ![lamp | {composed}](u) |\n^ {composed}\n{composed}\n"
            )
        );
        assert_eq!(typed_text_in_nfc(stored.clone()), stored);
    }

    /// The words alone, the last resort of a store, are in NFC too.
    #[test]
    fn words_stored_alone_are_in_nfc() {
        let refused = format!(
            "{} {E}",
            "#".repeat(crate::djot_depth::MAX_HEADING_LEVEL + 1)
        );
        let stored = djot_for_storing(refused, || Ok(format!("{E} {V}"))).expect("store");
        assert!(stored.flattened);
        assert!(
            skribisto_model::text_form::is_composed(&stored.djot),
            "{:?}",
            stored.djot
        );
        assert!(stored.djot.contains("\u{e9}t\u{e9}"));
    }

    /// The words of one refused block, read off a text that was never parsed, are
    /// composed as they are stored. Left as typed, they were composed by the next
    /// store of the same text, which rewrote a row nobody had edited.
    #[test]
    fn the_words_of_a_refused_block_are_stored_composed_and_stay_as_stored() {
        let typed = "e\u{301}te\u{301}";
        for djot in [
            deep_quote(&format!("lamp {typed}\n")),
            format!(
                "kept _as it is_\n\n{}",
                deep_quote(&format!("lamp {typed}\n"))
            ),
        ] {
            let stored = storable_djot(djot.clone()).expect("stored");
            assert!(stored.flattened);
            assert!(
                stored.djot.contains("lamp \u{e9}t\u{e9}"),
                "{:?}",
                stored.djot
            );
            let again = storable_djot(stored.djot.clone()).expect("stored again");
            assert_eq!((again.djot, again.flattened), (stored.djot.clone(), false));
            assert_eq!(stored_whatever_it_holds(djot).djot, stored.djot);
        }
    }

    /// A kept block is stored byte for byte to its end. One ending with an escaped
    /// space (`word\ `) used to lose the space with the line ending, and the backslash
    /// left before the new one read as a line break.
    #[test]
    fn a_kept_block_that_ends_the_text_keeps_its_last_characters() {
        for ending in [
            "word\\ \n",
            "word\\ ",
            "word  \n",
            "word\t\n",
            "word\n\n\n",
            "word",
        ] {
            let djot = format!("{}\n\n{ending}", deep_quote("the deepest words"));
            let stored = storable_djot(djot).expect("stored");
            assert!(stored.flattened);
            assert_eq!(
                stored.djot,
                format!("the deepest words\n\n{ending}"),
                "{ending:?}"
            );
        }
        // Ending with the words of a refused block: as the text ended, with a line
        // ending or without, and none of the blank lines put after the words.
        for ending in ["\n", "", "\n\n"] {
            let djot = format!("kept\n\n{}{ending}", deep_quote("the deepest words"));
            let stored = storable_djot(djot).expect("stored");
            let end = if ending.is_empty() { "" } else { "\n" };
            assert_eq!(
                stored.djot,
                format!("kept\n\nthe deepest words{end}"),
                "{ending:?}"
            );
        }
    }

    /// A picture in a block stored as its words is left out with the formatting. The
    /// character a document's plain text holds in its place was stored as a character
    /// of the text.
    #[test]
    fn a_picture_in_a_refused_block_leaves_no_character_in_the_words() {
        let djot = deep_quote("lamp ![a view](view.png) night\n");
        let stored = storable_djot(djot.clone()).expect("stored");
        assert!(stored.flattened);
        assert!(!stored.djot.contains(OBJECT_ANCHOR), "{:?}", stored.djot);
        assert!(stored.djot.contains("lamp") && stored.djot.contains("night"));

        // The whole text as its words, which the document gives with that character.
        let refused = format!(
            "{} lamp",
            "#".repeat(crate::djot_depth::MAX_HEADING_LEVEL + 1)
        );
        let stored =
            djot_for_storing(refused, || Ok(format!("lamp {OBJECT_ANCHOR} night"))).expect("store");
        assert!(!stored.djot.contains(OBJECT_ANCHOR), "{:?}", stored.djot);
    }
}
