// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The one form a text is stored and compared in: composed.
//!
//! The same letter can be typed as one character or as several: `é` is U+00E9, or `e`
//! followed by the combining acute U+0301; a Vietnamese `ệ` is one character or up to
//! three; a Hangul syllable is one character or its two or three jamo. Which of them a
//! writer gets depends on the keyboard and on where a text was pasted from, and the two
//! look the same. Left as typed, they are different texts to everything that compares
//! characters: a search for one spelling does not find the other, a count of characters
//! depends on the keyboard, and a name written both ways is two names.
//!
//! So text a writer typed is stored composed ([`composed`]). The rule, precisely:
//!
//! - a run of characters is put in Unicode Normalization Form C: a letter and the
//!   marks after it become the one character that exists for them, conjoining jamo
//!   become their syllable, and marks left over are put in canonical order;
//! - **except that no character is ever replaced by other characters on its own
//!   account.** NFC rewrites about 1,100 code points whatever stands around them: a
//!   CJK compatibility ideograph becomes the unified one (U+FA19 `神` becomes U+795E
//!   `神`, which is how an old-form character in a name is lost), the ohm sign becomes
//!   a Greek omega, an en quad an en space, a Greek vowel with oxia the one with
//!   tonos, and a few letters that have no composed form in NFC (U+0958, U+FB1D) are
//!   taken apart. None of these is a letter typed another way, and none can be
//!   undone. A character whose NFC is not itself is therefore kept as it is, and
//!   what is before it and after it is composed without it: a mark after such a
//!   character stays a mark.
//!
//! The form is idempotent, and a text in NFC is already in it. It is the composed
//! form nearly every keyboard produces. File names are compared in plain NFC
//! ([`nfc`]), as before: a file system may have rewritten them.
//!
//! Text that was stored before this rule stays as it is until it is stored again:
//! nothing is rewritten when a project is opened. Until then, what compares text
//! ([`crate::mentions`], the project search, [`crate::comment_anchor`]) compares the
//! composed form of both sides, so a text is found whichever way it was typed or
//! stored, in any mix of the two ([`composed_with_sources`] gives the way back to the
//! text as it is stored).
//!
//! Where it is done: where a writer's text is taken in. Prose and every other piece
//! of Djot (`skrib_format::convert::djot_for_storing` and `storable_djot`, and
//! `skrib_format::prose_blocks` for a text sent as blocks), which leave code, raw
//! markup, math and addresses as written, since their bytes are their meaning. One
//! address is composed: `#` and the id a heading has from its text, with that heading,
//! which would lose it otherwise. The titles given to `rename`, `create_item` and
//! `new_work`, and the text put in by a project-wide replace. The entity commands
//! themselves (`create_…`, `update_…`) store what they are given: a name, a label or a
//! word written through them is passed through [`composed`] first, by whoever calls
//! them.
//!
//! Which is which, field by field. Composed by a use case: an item's prose rows
//! (`set_prose`), its title (`rename`, `create_item`), a new project's title, author
//! and the names it is made with (`new_work`), the text put in by `replace_in_project`
//! (prose, titles, labels), and what the imports bring in (documents, tags, note
//! templates, resources). Composed only by the caller, there being no use case that
//! takes them: an item's subtitle, label and aliases; a tag's or a status's name and
//! details; a comment's body and a reply's; a footnote's body; a note template's
//! name and body; a resource's title and description once added; a binder's name; a
//! milestone's label; a dictionary word; a replacement rule; a Work's title and
//! author after its creation. `frontend::commands` says the same where the commands
//! are listed.
//!
//! Not NFKC: the compatibility forms fold what a writer may mean (a ligature, a
//! superscript digit, a full-width letter), and are not reversible.

use std::borrow::Cow;

use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

/// Whether `s` is in NFC already, which nearly every text is.
fn is_nfc(s: &str) -> bool {
    match is_nfc_quick(s.chars()) {
        IsNormalized::Yes => true,
        IsNormalized::No => false,
        IsNormalized::Maybe => unicode_normalization::is_nfc(s),
    }
}

/// `s` in plain NFC, singletons replaced and all: for file names, which are compared
/// and never stored from here.
pub fn nfc(s: &str) -> Cow<'_, str> {
    if is_nfc(s) {
        Cow::Borrowed(s)
    } else {
        Cow::Owned(s.nfc().collect())
    }
}

/// Whether NFC replaces `c` standing alone: such a character is kept as typed.
pub fn kept_as_typed(c: char) -> bool {
    if (c as u32) < 0x0340 {
        return false;
    }
    let mut alone = std::iter::once(c).nfc();
    alone.next() != Some(c) || alone.next().is_some()
}

/// Whether a run to compose may begin at `c`: a character nothing before it can
/// combine with.
fn begins_a_run(c: char) -> bool {
    canonical_combining_class(c) == 0 && is_nfc_quick(std::iter::once(c)) == IsNormalized::Yes
}

/// `s` cut into the pieces that are composed each on its own, with what each becomes:
/// `(characters of the piece in s, its composed form)`. A character kept as typed is a
/// piece of its own.
fn pieces(s: &str, mut each: impl FnMut(usize, &str, Cow<'_, str>)) {
    let mut emit = |piece: &str| {
        let mut chars = piece.chars();
        let Some(first) = chars.next() else {
            return;
        };
        let done: Cow<'_, str> =
            if (chars.next().is_none() && kept_as_typed(first)) || is_nfc(piece) {
                Cow::Borrowed(piece)
            } else {
                Cow::Owned(piece.nfc().collect())
            };
        each(piece.chars().count(), piece, done);
    };
    let mut from = 0;
    let mut after_kept = false;
    for (at, c) in s.char_indices() {
        let kept = kept_as_typed(c);
        if at > from && (kept || after_kept || begins_a_run(c)) {
            emit(&s[from..at]);
            from = at;
        }
        after_kept = kept;
    }
    emit(&s[from..]);
}

/// Whether `s` is composed already, which nearly every text is.
pub fn is_composed(s: &str) -> bool {
    is_nfc(s) || composed(s) == s
}

/// `s` composed (see the module): itself, without a copy, when it already is.
pub fn composed(s: &str) -> Cow<'_, str> {
    if is_nfc(s) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    pieces(s, |_, _, done| out.push_str(&done));
    if out == s {
        Cow::Borrowed(s)
    } else {
        Cow::Owned(out)
    }
}

/// [`composed`] of a text that is owned: the same `String` when nothing changes.
pub fn into_composed(s: String) -> String {
    match composed(&s) {
        Cow::Borrowed(_) => s,
        Cow::Owned(done) => done,
    }
}

/// A text composed, with the way back to the text as it is stored: for each character
/// of the composed text, the characters of the source it was made of.
///
/// For a comparison made on composed text whose answer is wanted in the text as it is
/// stored. A composed character is not always made of characters that stand together:
/// in `e`, comma below, acute, the `é` is made of the first and the third, and the
/// comma between them is a character of its own, after it. And a character can go into
/// two: `ế` followed by a dot below is `ệ` and an acute, both holding part of the first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composed {
    text: String,
    /// How many characters `text` has.
    len: usize,
    /// How many characters the source has.
    source_len: usize,
    /// `None` when the source was composed already: every character is its own.
    map: Option<SourceMap>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SourceMap {
    /// Where the sources of each character start in `sources`, and one more entry.
    first: Vec<usize>,
    /// The source characters of every composed character, each list in order.
    sources: Vec<usize>,
    /// For each source character, the first and the last composed character holding
    /// part of it.
    held_by: Vec<(usize, usize)>,
    /// For each composed character, the group it is replaced with (an index into
    /// `groups`).
    group_of: Vec<usize>,
    /// Stretches that can only be replaced whole: the source characters, and the
    /// composed characters they make. A character composed of nothing but characters
    /// standing together, with no other between them, is a group of its own.
    groups: Vec<(std::ops::Range<usize>, std::ops::Range<usize>)>,
}

/// The characters of the stored text an occurrence found in the composed text stands
/// for ([`Composed::stands_for`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StandsFor {
    /// The characters of the source: the ones the occurrence is made of, and any
    /// that stand between them.
    pub range: std::ops::Range<usize>,
    /// What else those source characters make, in the composed text, before the
    /// occurrence: to be written back before whatever replaces it.
    pub before: String,
    /// The same, after the occurrence: a mark that stood between a letter and the
    /// accent it was composed with, say.
    pub after: String,
}

impl Composed {
    /// The composed text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The composed text, given away.
    pub fn into_text(self) -> String {
        self.text
    }

    /// Whether the source was composed already: every offset is then its own.
    pub fn is_the_source(&self) -> bool {
        self.map.is_none()
    }

    /// The source characters the composed character `at` was made of, in order.
    pub fn sources(&self, at: usize) -> Vec<usize> {
        match &self.map {
            None => (at < self.len).then_some(at).into_iter().collect(),
            Some(map) => match (map.first.get(at), map.first.get(at + 1)) {
                (Some(from), Some(to)) => map.sources[*from..*to].to_vec(),
                _ => Vec::new(),
            },
        }
    }

    /// The first and last source characters of the composed character `at`.
    fn reach(&self, at: usize) -> Option<(usize, usize)> {
        match &self.map {
            None => (at < self.len).then_some((at, at)),
            Some(map) => {
                let sources = &map.sources[*map.first.get(at)?..*map.first.get(at + 1)?];
                Some((*sources.iter().min()?, *sources.iter().max()?))
            }
        }
    }

    /// The first and last composed characters holding part of the source character
    /// `at`.
    fn holders(&self, at: usize) -> Option<(usize, usize)> {
        match &self.map {
            None => (at < self.source_len).then_some((at, at)),
            Some(map) => map.held_by.get(at).copied(),
        }
    }

    /// The range of the composed text that holds the characters `range` of the source:
    /// every composed character made of any of them. A mark that was composed into
    /// the letter before it is where that letter is. An empty range is a place, and
    /// stays one: before the character that holds the source character there.
    pub fn in_composed(&self, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
        if self.map.is_none() {
            let start = range.start.min(self.len);
            return start..range.end.clamp(start, self.len);
        }
        if range.start >= range.end {
            let at = self
                .holders(range.start)
                .map_or(self.len, |(first, _)| first);
            return at..at;
        }
        let held = (range.start..range.end.min(self.source_len)).filter_map(|at| self.holders(at));
        let (mut start, mut end) = (usize::MAX, 0);
        for (first, last) in held {
            start = start.min(first);
            end = end.max(last + 1);
        }
        if start == usize::MAX {
            self.len..self.len
        } else {
            start..end
        }
    }

    /// The range of the source the characters `range` of the composed text were made
    /// of, with whatever stands between them. An empty range is a place, and stays one.
    pub fn in_source(&self, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
        if self.map.is_none() {
            let start = range.start.min(self.source_len);
            return start..range.end.clamp(start, self.source_len);
        }
        if range.start >= range.end {
            let at = self
                .reach(range.start)
                .map_or(self.source_len, |(first, _)| first);
            return at..at;
        }
        let (mut start, mut end) = (usize::MAX, 0);
        for (first, last) in (range.start..range.end.min(self.len)).filter_map(|at| self.reach(at))
        {
            start = start.min(first);
            end = end.max(last + 1);
        }
        if start == usize::MAX {
            self.source_len..self.source_len
        } else {
            start..end
        }
    }

    /// What `len` characters at `start` of the composed text stand for in the source:
    /// the characters to replace there, and what else those characters make, which a
    /// replacement must write back. `None` for a range outside the text.
    ///
    /// The range is that of whole stretches of the source: where a character stands
    /// between the two another is made of, or goes into two, they are replaced
    /// together and the ones not asked for are written back (`before`, `after`).
    pub fn stands_for(&self, start: usize, len: usize) -> Option<StandsFor> {
        let end = start.checked_add(len)?;
        if end > self.len {
            return None;
        }
        if self.map.is_none() || len == 0 {
            return Some(StandsFor {
                range: self.in_source(start..end),
                before: String::new(),
                after: String::new(),
            });
        }
        let Some(map) = &self.map else {
            return None;
        };
        // Whole groups: a character between the two a composed one is made of goes
        // with it, or its replacement would take the accent meant for the other.
        let (mut range, mut made) = ((usize::MAX, 0), (usize::MAX, 0));
        for at in start..end {
            let (source, composed) = map.groups.get(*map.group_of.get(at)?)?;
            range = (range.0.min(source.start), range.1.max(source.end));
            made = (made.0.min(composed.start), made.1.max(composed.end));
        }
        let (range, made) = (range.0..range.1, made.0..made.1);
        let (first_other, last_other) = (made.start.min(start), made.end.max(end));
        let chars: Vec<char> = self.text.chars().collect();
        Some(StandsFor {
            range,
            before: chars[first_other..start].iter().collect(),
            after: chars[end..last_other].iter().collect(),
        })
    }
}

/// One piece composed as NFC composes it, each character of the result with the
/// characters of the piece (by index) it was made of. `None` when this does not give
/// what NFC gives, which no text is known to cause.
fn composed_piece(piece: &str) -> Option<Vec<(char, Vec<usize>)>> {
    use unicode_normalization::char::{compose, decompose_canonical};
    // Taken apart, each part knowing the character it came from.
    let mut parts: Vec<(char, u8, usize)> = Vec::new();
    for (at, c) in piece.chars().enumerate() {
        decompose_canonical(c, |part| {
            parts.push((part, canonical_combining_class(part), at));
        });
    }
    // Marks in canonical order: each run of them sorted by class, equal ones in the
    // order they stand in.
    let mut from = 0;
    while from < parts.len() {
        let to = from
            + parts[from..]
                .iter()
                .position(|(_, class, _)| *class == 0)
                .unwrap_or(parts.len() - from);
        parts[from..to].sort_by_key(|(_, class, _)| *class);
        from = to + 1;
    }
    // Put together: a character goes into the last starter unless a mark of its class
    // or higher, or another starter, stands between the two.
    let mut out: Vec<(char, Vec<usize>)> = Vec::new();
    let mut starter: Option<usize> = None;
    let mut last_class: Option<u8> = None;
    for (c, class, source) in parts {
        if let Some(at) = starter {
            let blocked = last_class.is_some_and(|last| last == 0 || last >= class);
            if !blocked && let Some(both) = compose(out[at].0, c) {
                out[at].0 = both;
                if !out[at].1.contains(&source) {
                    out[at].1.push(source);
                }
                continue;
            }
        }
        if class == 0 {
            starter = Some(out.len());
            last_class = None;
        } else {
            last_class = Some(class);
        }
        out.push((c, vec![source]));
    }
    for (_, sources) in &mut out {
        sources.sort_unstable();
    }
    out.iter().map(|(c, _)| *c).eq(piece.nfc()).then_some(out)
}

/// `s` composed, with the way back to `s` ([`Composed`]).
pub fn composed_with_sources(s: &str) -> Composed {
    if is_nfc(s) {
        let len = s.chars().count();
        return Composed {
            text: s.to_string(),
            len,
            source_len: len,
            map: None,
        };
    }
    let mut text = String::with_capacity(s.len());
    let mut first = vec![0];
    let mut sources: Vec<usize> = Vec::new();
    let mut at = 0;
    pieces(s, |len, piece, done| {
        let unchanged = matches!(done, Cow::Borrowed(_));
        match (!unchanged).then(|| composed_piece(piece)).flatten() {
            Some(made) => {
                for (_, from) in made {
                    sources.extend(from.into_iter().map(|i| at + i));
                    first.push(sources.len());
                }
            }
            // As it stands, every character its own.
            None if unchanged => {
                for i in 0..len {
                    sources.push(at + i);
                    first.push(sources.len());
                }
            }
            // Not told apart: every character of the result made of the whole piece.
            None => {
                for _ in done.chars() {
                    sources.extend(at..at + len);
                    first.push(sources.len());
                }
            }
        }
        text.push_str(&done);
        at += len;
    });
    let len = first.len() - 1;
    // Each composed character with the stretch of the source it reaches over; two
    // that overlap, in either text, are one group.
    let mut groups: Vec<(std::ops::Range<usize>, std::ops::Range<usize>)> = Vec::new();
    let mut group_of = Vec::with_capacity(len);
    for made in 0..len {
        let of = &sources[first[made]..first[made + 1]];
        let low = of.iter().copied().min().unwrap_or(0);
        let high = of.iter().copied().max().unwrap_or(0) + 1;
        let mut group = (low..high, made..made + 1);
        // Composed characters come in the order of their pieces, so only the last
        // groups can overlap a new one.
        while let Some((source, composed)) = groups.last() {
            if source.end <= group.0.start {
                break;
            }
            group = (
                source.start.min(group.0.start)..source.end.max(group.0.end),
                composed.start..group.1.end,
            );
            groups.pop();
        }
        groups.push(group);
        group_of.push(0);
    }
    for (index, (_, composed)) in groups.iter().enumerate() {
        for made in composed.clone() {
            group_of[made] = index;
        }
    }
    let mut held_by = vec![(usize::MAX, 0); at];
    for made in 0..len {
        for source in &sources[first[made]..first[made + 1]] {
            let (from, to) = &mut held_by[*source];
            *from = (*from).min(made);
            *to = (*to).max(made);
        }
    }
    Composed {
        text,
        len,
        source_len: at,
        map: Some(SourceMap {
            first,
            sources,
            held_by,
            group_of,
            groups,
        }),
    }
}

/// What two names are compared under when asking whether they are the same name:
/// surrounding space dropped, composed, letters lowercased, and composed again since
/// lowercasing can leave a mark behind. Two names with the same key are one name to
/// a writer, whichever way their letters were typed and whatever their case; a text
/// stored before typed text was composed compares as it would once stored again.
pub fn caseless_key(name: &str) -> String {
    composed(&composed(name.trim()).to_lowercase()).into_owned()
}

/// What two names are compared under where taking them for one name cannot be undone
/// (two copies of a project brought together keep one row for both): as
/// [`caseless_key`], except that `I`, `İ`, `ı` and `i` keep the case they were typed
/// in. Turkish and Azeri tell those four apart (`I` is the capital of `ı`, `İ` of `i`,
/// see `crate::casing`) where the default lowercase makes `I` and `i` one letter, so
/// a key that folds them would make two names of those languages one. Two names
/// that differ only there stay two: a pair of rows the writer can see and remove,
/// where one row made of two could never be parted again.
pub fn pairing_key(name: &str) -> String {
    let mut folded = String::new();
    for c in composed(name.trim()).chars() {
        match c {
            'I' | '\u{130}' | '\u{131}' | 'i' => folded.push(c),
            other => folded.extend(other.to_lowercase()),
        }
    }
    composed(&folded).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The letters Turkish tells apart stay apart; every other letter is one whatever
    /// its case or the way it was typed.
    #[test]
    fn a_pairing_key_never_makes_two_turkish_names_one() {
        assert_eq!(pairing_key(" Cl\u{e9}ment "), pairing_key("cle\u{301}MENT"));
        assert_ne!(pairing_key("II"), pairing_key("ii"));
        assert_ne!(
            pairing_key("I\u{15f}\u{131}k"),
            pairing_key("i\u{15f}\u{131}k")
        );
        assert_ne!(pairing_key("\u{130}stanbul"), pairing_key("Istanbul"));
        assert_eq!(pairing_key("\u{130}STANBUL"), pairing_key("\u{130}stanbul"));
    }

    /// The spellings the rule is for, each decomposed and composed.
    pub(crate) const PAIRS: &[(&str, &str)] = &[
        // Latin: e + combining acute.
        ("e\u{301}te\u{301}", "\u{e9}t\u{e9}"),
        // Vietnamese: e + dot below + circumflex, marks stacked, and in the other order.
        ("Vie\u{323}\u{302}t", "Vi\u{1ec7}t"),
        ("Vie\u{302}\u{323}t", "Vi\u{1ec7}t"),
        // The same with the vowel composed and the tone left a mark.
        ("Vi\u{ea}\u{323}t", "Vi\u{1ec7}t"),
        // Hangul: conjoining jamo and the syllables they make.
        (
            "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}",
            "\u{d55c}\u{ae00}",
        ),
    ];

    /// Every character NFC replaces when it stands alone.
    fn kept() -> Vec<char> {
        (0..=0x10FFFFu32)
            .filter_map(char::from_u32)
            .filter(|c| kept_as_typed(*c))
            .collect()
    }

    #[test]
    fn a_decomposed_spelling_becomes_the_composed_one() {
        for (typed, stored) in PAIRS {
            assert!(!is_composed(typed), "{typed:?}");
            assert!(is_composed(stored), "{stored:?}");
            assert_eq!(composed(typed), *stored);
            assert_eq!(into_composed(typed.to_string()), *stored);
            assert!(composed(typed).chars().count() < typed.chars().count());
        }
    }

    #[test]
    fn a_composed_text_is_returned_as_it_is() {
        for text in [
            "",
            "plain",
            "\u{e9}t\u{e9}",
            "Vi\u{1ec7}t",
            "\u{d55c}\u{ae00}",
            "東京 🙂",
            "\u{fa19}\u{7530}",
        ] {
            assert!(matches!(composed(text), Cow::Borrowed(_)), "{text:?}");
            assert_eq!(into_composed(text.to_string()), text);
        }
    }

    /// What composing does not touch: a compatibility form is the writer's, and a mark
    /// with no composed form stays a mark.
    #[test]
    fn a_text_with_nothing_to_compose_is_left_alone() {
        for text in [
            "\u{fb01}n",
            "x\u{b2}",
            "\u{ff21}",
            "q\u{301}",
            "\u{2028}",
            "\u{fffc}",
        ] {
            assert_eq!(composed(text), text);
        }
    }

    /// No character is replaced on its own account, over the whole set NFC would
    /// replace: alone, between letters, and beside a sequence that is composed. The
    /// set is read off the normalisation tables, and holds the ones named here.
    #[test]
    fn no_character_is_replaced_by_another_on_its_own_account() {
        let kept = kept();
        assert!(kept.len() > 1000, "{}", kept.len());
        for named in [
            '\u{fa19}', // CJK compatibility ideograph (old form of U+795E)
            '\u{fa1b}',
            '\u{f9dc}',
            '\u{2f800}',
            '\u{2126}', // ohm sign
            '\u{212a}', // kelvin sign
            '\u{212b}', // angstrom sign
            '\u{2000}', // en quad
            '\u{1fef}', // Greek varia
            '\u{1f71}', // alpha with oxia
            '\u{37e}',  // Greek question mark
            '\u{340}',  // combining grave tone mark
            '\u{344}',  // combining dialytika tonos, two marks in NFC
            '\u{958}',  // Devanagari qa, taken apart by NFC
            '\u{fb1d}', // Hebrew yod with hiriq, taken apart by NFC
        ] {
            assert!(kept.contains(&named), "{named:?}");
        }
        for c in kept {
            let alone = c.to_string();
            assert_eq!(composed(&alone), alone, "{c:?}");
            assert!(is_composed(&alone));
            let among = format!("a{c}b e\u{301}{c}\u{301} {c}e\u{301}");
            let want = format!("a{c}b \u{e9}{c}\u{301} {c}\u{e9}");
            let got = composed(&among).into_owned();
            assert_eq!(got, want, "{c:?}");
            assert_eq!(composed(&got), got, "{c:?}: composed twice");
        }
    }

    /// Every other character alone is what NFC makes of it, itself; and a text holding
    /// none of the kept ones is composed to its NFC exactly.
    #[test]
    fn without_such_a_character_the_composed_form_is_nfc() {
        for c in (0..=0x10FFFFu32).filter_map(char::from_u32) {
            if !kept_as_typed(c) {
                let alone = c.to_string();
                assert_eq!(nfc(&alone), alone, "{c:?}");
                assert_eq!(composed(&alone), alone, "{c:?}");
            }
        }
        // Texts drawn from letters, marks of several classes, jamo and blanks, by a
        // generator with a fixed seed.
        let alphabet: Vec<char> = "aeoAEO\u{e9}\u{ea}\u{1ec7}\u{1ebf}s \u{301}\u{302}\u{323}\u{316}\u{326}\u{327}\u{308}\u{304}\u{31b}\u{345}\u{1112}\u{1161}\u{11ab}\u{1100}\u{d55c}\u{915}\u{93c}\u{5d9}\u{5b4}q.\n"
            .chars()
            .collect();
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..20_000 {
            let len = (next() % 12) as usize;
            let text: String = (0..len)
                .map(|_| alphabet[(next() % alphabet.len() as u64) as usize])
                .collect();
            let want: String = text.nfc().collect();
            assert_eq!(composed(&text), want, "{text:?}");
            let map = composed_with_sources(&text);
            assert_eq!(map.text(), want, "{text:?}");
            check_the_way_back(&text, &map);
        }
    }

    /// What every way back must be true of: each character of the composed text is
    /// made of the source characters it names, every source character is named, and
    /// a range of either text leads to a range of the other that holds it.
    fn check_the_way_back(text: &str, map: &Composed) {
        let source: Vec<char> = text.chars().collect();
        let made: Vec<char> = map.text().chars().collect();
        let mut named = vec![0usize; source.len()];
        for (at, c) in made.iter().enumerate() {
            let sources = map.sources(at);
            assert!(!sources.is_empty(), "{text:?}: {at} is made of nothing");
            assert!(
                sources.windows(2).all(|w| w[0] < w[1]),
                "{text:?}: {sources:?}"
            );
            for source in &sources {
                named[*source] += 1;
            }
            // It is made of what the characters it names hold, and of nothing else.
            let of: Vec<char> = sources.iter().map(|i| source[*i]).nfd().collect();
            assert!(
                std::iter::once(*c).nfd().all(|part| of.contains(&part)),
                "{text:?}: {c:?} is not made of {of:?}"
            );
        }
        assert!(
            named.iter().all(|n| *n > 0),
            "{text:?}: a character is in nothing"
        );
        for (at, c) in made.iter().enumerate() {
            // Made of characters no other is made of: they compose to it exactly.
            let sources = map.sources(at);
            if sources.iter().all(|i| named[*i] == 1) {
                let of: String = sources.iter().map(|i| source[*i]).collect();
                assert_eq!(composed(&of), c.to_string(), "{text:?}: {at} from {of:?}");
            }
            // There and back holds the character; replacing what it stands for and
            // writing back the rest is replacing it in the composed text.
            let there = map.in_source(at..at + 1);
            assert!(
                map.in_composed(there.clone()).contains(&at),
                "{text:?}: {at}"
            );
            let stands = map.stands_for(at, 1).expect("in the text");
            let mut replaced: String = source[..stands.range.start].iter().collect();
            replaced.push_str(&stands.before);
            replaced.push('X');
            replaced.push_str(&stands.after);
            replaced.extend(&source[stands.range.end..]);
            let mut want: String = made[..at].iter().collect();
            want.push('X');
            want.extend(&made[at + 1..]);
            assert_eq!(
                composed(&replaced),
                composed(&want),
                "{text:?}: replacing {at} through {stands:?}"
            );
        }
        for at in 0..source.len() {
            let there = map.in_composed(at..at + 1);
            assert_eq!(there.len().max(1), there.len(), "{text:?}: {at} is nowhere");
            assert!(map.in_source(there).contains(&at), "{text:?}: {at}");
        }
        assert_eq!(map.in_source(0..made.len()), 0..source.len());
        assert_eq!(map.in_composed(0..source.len()), 0..made.len());
    }

    /// Plain NFC, kept for file names, does replace them.
    #[test]
    fn plain_nfc_is_still_plain_nfc() {
        assert_eq!(nfc("\u{2126}"), "\u{3a9}");
        assert_eq!(nfc("e\u{301}"), "\u{e9}");
    }

    /// The source characters of each composed character, for every order marks can
    /// stand in. The comma below (class 220) stands before the acute (class 230) in
    /// canonical order and does not compose with `e`: the `é` is then made of the first
    /// and the third character, and the comma is its own.
    #[test]
    fn the_way_back_from_the_composed_text_names_the_characters_it_stands_for() {
        let sources = |text: &str| -> (String, Vec<Vec<usize>>) {
            let map = composed_with_sources(text);
            check_the_way_back(text, &map);
            let all = (0..map.text().chars().count())
                .map(|at| map.sources(at))
                .collect();
            (map.into_text(), all)
        };
        for (text, composed, made_of) in [
            // x é(2) y: the composed é stands for characters 1 and 2.
            ("xe\u{301}y", "x\u{e9}y", vec![vec![0], vec![1, 2], vec![3]]),
            // Composed vowel and a loose tone mark: one character for the two.
            (
                "Vi\u{ea}\u{323}t",
                "Vi\u{1ec7}t",
                vec![vec![0], vec![1], vec![2, 3], vec![4]],
            ),
            // A mark left over after the accent keeps its own place.
            (
                "e\u{301}\u{316}z",
                "\u{e9}\u{316}z",
                vec![vec![0, 1], vec![2], vec![3]],
            ),
            // A mark that does not compose, standing BEFORE the one that does.
            (
                "e\u{326}\u{301}z",
                "\u{e9}\u{326}z",
                vec![vec![0, 2], vec![1], vec![3]],
            ),
            (
                "e\u{316}\u{301}",
                "\u{e9}\u{316}",
                vec![vec![0, 2], vec![1]],
            ),
            // Two marks that both compose, in either order, and one that does not
            // between them.
            ("e\u{323}\u{302}", "\u{1ec7}", vec![vec![0, 1, 2]]),
            ("e\u{302}\u{323}", "\u{1ec7}", vec![vec![0, 1, 2]]),
            (
                "e\u{302}\u{31b}\u{323}",
                "\u{1ec7}\u{31b}",
                vec![vec![0, 1, 3], vec![2]],
            ),
            // A mark of the same class before it keeps the second from composing.
            (
                "e\u{302}\u{326}\u{323}",
                "\u{ea}\u{326}\u{323}",
                vec![vec![0, 1], vec![2], vec![3]],
            ),
            // A composed letter taken apart by a mark that goes under its accent: both
            // characters of the result hold part of the first.
            (
                "\u{1ebf}\u{323}",
                "\u{1ec7}\u{301}",
                vec![vec![0, 1], vec![0]],
            ),
            // Jamo: six characters, two syllables.
            (
                "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}",
                "\u{d55c}\u{ae00}",
                vec![vec![0, 1, 2], vec![3, 4, 5]],
            ),
            // Nothing to compose: every character its own, a kept one included.
            ("a\u{fa19}b", "a\u{fa19}b", vec![vec![0], vec![1], vec![2]]),
            (
                "a\u{fa19}e\u{301}",
                "a\u{fa19}\u{e9}",
                vec![vec![0], vec![1], vec![2, 3]],
            ),
        ] {
            assert_eq!(sources(text), (composed.to_string(), made_of), "{text:?}");
        }
    }

    /// A range of the stored text in the composed one, and back: a mark composed
    /// into the letter before it is where that letter is.
    #[test]
    fn a_range_of_one_text_is_found_in_the_other() {
        let map = composed_with_sources("e\u{326}\u{301} z");
        assert_eq!(map.text(), "\u{e9}\u{326} z");
        // The letter and the comma: the accent came with the letter.
        assert_eq!(map.in_composed(0..2), 0..2);
        // The accent alone is on the letter that took it.
        assert_eq!(map.in_composed(2..3), 0..1);
        assert_eq!(map.in_composed(1..2), 1..2);
        assert_eq!(map.in_composed(0..3), 0..2);
        assert_eq!(map.in_composed(3..5), 2..4);
        assert_eq!(map.in_source(0..1), 0..3);
        assert_eq!(map.in_source(1..2), 1..2);
        assert_eq!(map.in_source(2..4), 3..5);
        // A place stays a place.
        assert_eq!(map.in_composed(3..3), 2..2);
        assert_eq!(map.in_composed(5..5), 4..4);
        assert_eq!(map.in_source(2..2), 3..3);
        assert_eq!(map.in_source(4..4), 5..5);
        // What the é stands for, and what is written back with a replacement.
        assert_eq!(
            map.stands_for(0, 1),
            Some(StandsFor {
                range: 0..3,
                before: String::new(),
                after: "\u{326}".to_string(),
            })
        );
        // The comma stands between the letter and its accent: replaced alone, what
        // replaces it would take the accent. The letter is written back before it.
        assert_eq!(
            map.stands_for(1, 1),
            Some(StandsFor {
                range: 0..3,
                before: "\u{e9}".to_string(),
                after: String::new(),
            })
        );
        assert_eq!(map.stands_for(2, 2).map(|s| s.range), Some(3..5));
        // The accent left by a letter taken apart: the letter is written back.
        let map = composed_with_sources("\u{1ebf}\u{323}");
        assert_eq!(
            map.stands_for(1, 1),
            Some(StandsFor {
                range: 0..2,
                before: "\u{1ec7}".to_string(),
                after: String::new(),
            })
        );
        // A composed text is its own source.
        let map = composed_with_sources("\u{e9}t\u{e9}");
        assert!(map.is_the_source());
        assert_eq!(map.in_composed(1..3), 1..3);
        assert_eq!(map.in_source(1..9), 1..3);
        assert_eq!(map.stands_for(2, 1).map(|s| s.range), Some(2..3));
        assert_eq!(map.stands_for(3, 1), None);
    }

    #[test]
    fn a_name_is_the_same_name_whichever_way_it_was_typed() {
        assert_eq!(
            caseless_key("  H\u{e9}l\u{e8}ne "),
            caseless_key("HE\u{301}LE\u{300}NE")
        );
        assert_eq!(caseless_key("Vi\u{ea}\u{323}t"), "vi\u{1ec7}t");
        assert_ne!(caseless_key("Helene"), caseless_key("H\u{e9}l\u{e8}ne"));
        assert_eq!(caseless_key("   "), "");
    }
}
