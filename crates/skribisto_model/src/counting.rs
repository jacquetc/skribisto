// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Counting **policy** + a content-addressed cache over Djot scene prose.
//!
//! `text-document` owns the pure primitive ([`count_djot`](text_document::count_djot),
//! language-agnostic — the method
//! is a parameter). Skribisto owns the *policy*: which method the writer chose (a global
//! setting), resolved per scene from that scene's effective language.
//!
//! The cache mirrors `search_management::corpus_cache` exactly — keyed on
//! `(Djot source, resolved method)`, **content-addressed** so there is nothing to
//! invalidate (edited prose is a different string → a different key → a miss), bounded by
//! total heap and cleared wholesale on overflow. The one difference: a count is a tiny
//! `Copy` value, so it is returned by value, not behind an `Arc`.

use std::collections::HashMap;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use text_document::count_djot;
pub use text_document::{CountMethod, WordCharCounts, count};

/// The number of the rule the project's recorded totals are counted by: which method an
/// item is counted with ([`item_method`]) and which languages count per character
/// ([`resolve_method`]). **Raise it whenever a change makes the same text count
/// differently**, here or in what `count_words` sums.
///
/// A recorded day's words are its total less the count it is measured from, which only
/// means something between two totals counted alike. Each recorded total carries this
/// number, and the first day recorded after a total of another rule adds nothing from
/// it (see `record_progress_snapshot`): a total the new rule did not count is never
/// subtracted from one it did.
///
/// - 0: a total recorded before rules were numbered. Every item by the project's
///   language, and a language written with a region or a script (`ja-JP`) by words.
/// - 2: each item by its own language, or the project's when it names none; the
///   language subtag alone decides, so `ja-JP` and `zh-Hans-CN` count per character.
///   Every text is counted in its composed form (`count_prose`, `text_form`).
///   An item holding several rows of scene prose is counted by one, the first
///   (`goal_measure::prose_row`); rule 0 summed them.
///
/// Counting the composed form did not raise the number: no total was ever recorded by
/// rule 2 on a text that was not composed. Rule 2 and the composed form reached
/// writers in the same version, and from that version on every text is stored
/// composed; a text stored before it, decomposed, was only ever recorded by rule 0,
/// and its first total by rule 2 takes a baseline like any other.
pub const RULE: i64 = 2;

/// The writer's counting-method preference — a global user setting (like typography). `Auto`
/// resolves per scene from its effective language; the others force one method everywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CountingMethodSetting {
    /// Per-scene: CJK-hybrid for Chinese/Japanese prose, else the non-CJK fallback.
    #[default]
    Auto,
    Whitespace,
    UnicodeWords,
    CjkHybrid,
}

/// The concrete [`CountMethod`] for a scene, given the setting, the non-CJK fallback that
/// `Auto` uses for non-CJK prose, and the scene's **primary** language tag (the first of
/// its list, see [`crate::language::primary`]), of which the language subtag decides:
/// `zh`, `ja-JP`, `fr-CA`.
pub fn resolve_method(
    setting: CountingMethodSetting,
    non_cjk_fallback: CountMethod,
    primary_language: &str,
) -> CountMethod {
    match setting {
        CountingMethodSetting::Auto => {
            if is_cjk_language(primary_language) {
                CountMethod::CjkHybrid
            } else {
                non_cjk_fallback
            }
        }
        CountingMethodSetting::Whitespace => CountMethod::WhitespaceSplit,
        CountingMethodSetting::UnicodeWords => CountMethod::UnicodeWords,
        CountingMethodSetting::CjkHybrid => CountMethod::CjkHybrid,
    }
}

/// The concrete method one item's prose is counted with: `setting` resolved from the
/// item's effective language ([`crate::language::effective`]: the primary tag of its own
/// list, or of the Work's when the item names no language), with Unicode words for prose
/// that is neither Chinese nor Japanese.
///
/// **The one rule every count follows**, kept here so they cannot disagree: an item's
/// goal readout, the words under a container, the count returned after a write of its
/// prose, the status bar, and the project-wide `count_words` total, which sums its items
/// each by this method. A scene with no language of its own in a Japanese project is
/// counted as Japanese everywhere, and an English chapter inside it as English
/// everywhere.
pub fn item_method(
    setting: CountingMethodSetting,
    item_language: &[String],
    work_language: &[String],
) -> CountMethod {
    resolve_method(
        setting,
        CountMethod::UnicodeWords,
        crate::language::primary(crate::language::effective(item_language, work_language)),
    )
}

/// Chinese / Japanese are not space-delimited → per-character counting. Korean (`ko`) is,
/// so it stays on the word rule.
///
/// `tag` is a whole BCP-47 tag as a project stores it, and only its primary subtag
/// decides, in any case and with `_` accepted as a separator: `ja`, `ja-JP`, `zh-Hans-CN`
/// and `ZH_tw` all count per character. Every caller passes [`crate::language::primary`],
/// which is the first *tag* of a list, so matching the bare subtag alone counted a
/// project in `ja-JP` by words. The same reading as
/// [`crate::goal_unit::default_unit_for_language`].
pub fn is_cjk_language(tag: &str) -> bool {
    let primary = tag.trim().split(['-', '_']).next().unwrap_or("");
    primary.eq_ignore_ascii_case("zh") || primary.eq_ignore_ascii_case("ja")
}

/// How much heap the cache may hold before it is cleared wholesale. A count is 24 bytes; the
/// weight is the Djot source strings held as keys (~1.7 MB for a 300k-word novel), so this
/// holds one comfortably plus a long session's edits.
const MAX_HEAP: usize = 64 * 1024 * 1024;

/// Process-global rather than per-Work: content-addressed on `(Djot source, method)`, so a
/// single cache stays correct even with several projects open in one process at once —
/// identical prose and method always count identically, whichever Work it came from.
static CACHE: RwLock<Option<Store>> = RwLock::new(None);

/// The cache proper, with no global in it — so the tests exercise it deterministically.
///
/// Nested by `CountMethod` (a handful) so the inner map is keyed by `String` alone and can
/// be probed with a plain `&str` — no allocation on a hit.
struct Store {
    by_method: HashMap<CountMethod, HashMap<String, WordCharCounts>>,
    heap: usize,
    max_heap: usize,
}

impl Default for Store {
    fn default() -> Self {
        Store {
            by_method: HashMap::new(),
            heap: 0,
            max_heap: MAX_HEAP,
        }
    }
}

impl Store {
    fn get(&self, djot: &str, method: CountMethod) -> Option<WordCharCounts> {
        self.by_method.get(&method)?.get(djot).copied()
    }

    fn insert(&mut self, djot: &str, method: CountMethod, counts: WordCharCounts) {
        let size = djot.len() + std::mem::size_of::<WordCharCounts>();
        // An entry that alone exceeds the budget is served but not cached (caching it would
        // leave the store over budget, so the next insert would clear again, forever).
        if size > self.max_heap {
            return;
        }
        // Cleared wholesale on overflow: the working set is "the manuscript open right now".
        if self.heap + size > self.max_heap {
            self.by_method.clear();
            self.heap = 0;
        }
        if self
            .by_method
            .entry(method)
            .or_default()
            .insert(djot.to_string(), counts)
            .is_none()
        {
            self.heap += size;
        }
    }
}

/// The uncached count of one scene's Djot prose.
///
/// Scene-break markers are stripped first: a break is typographic furniture the
/// author placed, not three words they wrote. This is the single funnel every
/// raw-Djot counter goes through — the persisted pace/progress history and the
/// corkboard cards both land here — so they cannot disagree about it.
///
/// The text is counted in NFC ([`crate::text_form`]): typed text is stored in that
/// form, and a text stored before that rule is counted as if it were, so a count of
/// characters does not depend on the keyboard a letter was typed with (`é` is one
/// character, typed as one or as `e` and a combining accent).
fn count_prose(djot: &str, method: CountMethod) -> WordCharCounts {
    let djot = crate::scene_break::strip_markers_djot(djot);
    count_djot(&crate::text_form::composed(&djot), method)
}

/// The count of one scene's Djot prose under `method` — from the cache if present, computed
/// and cached if not.
pub fn cached_count(djot: &str, method: CountMethod) -> WordCharCounts {
    if let Ok(guard) = CACHE.read()
        && let Some(hit) = guard.as_ref().and_then(|s| s.get(djot, method))
    {
        return hit;
    }

    // Built OUTSIDE the write lock — the parse dwarfs everything else; holding the lock
    // across it would serialise every scene behind one of them.
    let counts = count_prose(djot, method);

    if let Ok(mut guard) = CACHE.write() {
        guard
            .get_or_insert_with(Store::default)
            .insert(djot, method, counts);
    }
    counts
}

/// Drop everything. Not for correctness — the cache is content-addressed and cannot go
/// stale — but frees the heap a closed project's entries were holding.
pub fn clear() {
    if let Ok(mut guard) = CACHE.write() {
        *guard = None;
    }
}

/// Bytes of heap held. For tests and diagnostics.
pub fn heap_size() -> usize {
    CACHE
        .read()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.heap))
        .unwrap_or(0)
}

/// Serialises the tests that reach the **process-wide** count cache.
///
/// `cargo test` runs a crate's tests in parallel threads of one process, so the
/// global cache is shared state between them — and one test asserts on its total
/// heap, which only holds if nothing else is counting at that moment. Poisoning
/// is recovered rather than propagated: a panic in one test should fail that
/// test, not turn every later one into an unrelated lock error.
#[cfg(test)]
static GLOBAL_CACHE_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// [`GLOBAL_CACHE_TESTS`], held. The first line of every test that counts through
/// [`cached_count`], directly or not.
#[cfg(test)]
pub(crate) fn exclusive_cache() -> std::sync::MutexGuard<'static, ()> {
    GLOBAL_CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where a row of the progress history stands in the order rows are taken as written:
/// later instant first, then the larger count, then the larger baseline (none before
/// any), compared as the returned key. One order for every reader of the history (the
/// window, a record, two files brought together), so they all read a day from the same
/// row and take the same count as the one taken last.
///
/// `at` is the instant the row was last written, in whatever form the reader holds it,
/// as long as it orders as instants do; a reader that cannot read a row's instant passes
/// one that orders before every instant it can read. Two rows equal on all three show
/// the same figure, whichever is taken; a reader that keeps one whole row of several
/// breaks that tie on the rest of the row.
pub fn written_order<I: Ord>(at: I, count: i64, baseline: Option<i64>) -> (I, i64, Option<i64>) {
    (at, count, baseline)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one rule: an item is counted by its own language, and by the Work's when it
    /// names none. A blank entry names none.
    #[test]
    fn an_item_is_counted_by_its_language_or_the_works() {
        let tags = |list: &[&str]| list.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let auto = CountingMethodSetting::Auto;
        let (ja, en, none, blank) = (tags(&["ja"]), tags(&["en"]), tags(&[]), tags(&[""]));

        assert_eq!(item_method(auto, &none, &ja), CountMethod::CjkHybrid);
        assert_eq!(item_method(auto, &blank, &ja), CountMethod::CjkHybrid);
        assert_eq!(item_method(auto, &en, &ja), CountMethod::UnicodeWords);
        assert_eq!(item_method(auto, &ja, &en), CountMethod::CjkHybrid);
        assert_eq!(item_method(auto, &none, &en), CountMethod::UnicodeWords);
        assert_eq!(item_method(auto, &none, &none), CountMethod::UnicodeWords);
        // A method the writer forced is the method, whatever the languages.
        assert_eq!(
            item_method(CountingMethodSetting::Whitespace, &none, &ja),
            CountMethod::WhitespaceSplit
        );
    }

    /// A count is taken on the text in NFC: the same words typed with combining marks
    /// or conjoining jamo count as the ones typed with single characters, by every
    /// method. Characters used to be counted as stored, one more for each mark.
    #[test]
    fn a_count_does_not_depend_on_the_form_the_text_is_in() {
        let _exclusive = exclusive_cache();
        let typed = "Un e\u{301}te\u{301} a\u{300} Vie\u{323}\u{302}t Nam, \u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}.\n\n* * *\n\n_E\u{301}te\u{301}_ encore.";
        let composed = "Un \u{e9}t\u{e9} \u{e0} Vi\u{1ec7}t Nam, \u{d55c}\u{ae00}.\n\n* * *\n\n_\u{c9}t\u{e9}_ encore.";
        for method in [
            CountMethod::UnicodeWords,
            CountMethod::WhitespaceSplit,
            CountMethod::CjkHybrid,
        ] {
            let as_typed = count_prose(typed, method);
            let as_stored = count_prose(composed, method);
            assert_eq!(as_typed, as_stored, "{method:?}");
            assert_eq!(cached_count(typed, method), as_stored, "{method:?}");
            // And it is the composed text's count: one character for each letter.
            assert_eq!(
                as_stored.chars_with_spaces,
                "Un \u{e9}t\u{e9} \u{e0} Vi\u{1ec7}t Nam, \u{d55c}\u{ae00}.\n\u{c9}t\u{e9} encore."
                    .chars()
                    .count()
            );
        }
    }

    fn fresh() -> Store {
        Store::default()
    }

    fn get(store: &mut Store, djot: &str, method: CountMethod) -> WordCharCounts {
        if let Some(hit) = store.get(djot, method) {
            return hit;
        }
        let counts = count_djot(djot, method);
        store.insert(djot, method, counts);
        counts
    }

    fn entries(store: &Store) -> usize {
        store.by_method.values().map(|m| m.len()).sum()
    }

    /// A project stores whole tags (`ja-JP`), and the region or script after the
    /// language does not change how its words are counted.
    #[test]
    fn auto_reads_the_language_of_a_tag_with_a_region_or_a_script() {
        let f = CountMethod::UnicodeWords;
        for tag in ["ja-JP", "zh-CN", "zh-Hans-CN", "ZH_tw", " ja "] {
            assert_eq!(
                resolve_method(CountingMethodSetting::Auto, f, tag),
                CountMethod::CjkHybrid,
                "{tag}"
            );
        }
        // A language that merely starts with the same letters is another language.
        for tag in ["jam", "zhx-Latn", "ko-KR", "en-JP", ""] {
            assert_eq!(
                resolve_method(CountingMethodSetting::Auto, f, tag),
                f,
                "{tag}"
            );
        }
        let japanese = vec!["ja-JP".to_string()];
        assert_eq!(
            item_method(CountingMethodSetting::Auto, &[], &japanese),
            CountMethod::CjkHybrid
        );
    }

    #[test]
    fn auto_picks_cjk_for_chinese_and_japanese_else_fallback() {
        let f = CountMethod::UnicodeWords;
        assert_eq!(
            resolve_method(CountingMethodSetting::Auto, f, "zh"),
            CountMethod::CjkHybrid
        );
        assert_eq!(
            resolve_method(CountingMethodSetting::Auto, f, "ja"),
            CountMethod::CjkHybrid
        );
        assert_eq!(
            resolve_method(CountingMethodSetting::Auto, f, "fr"),
            CountMethod::UnicodeWords
        );
        assert_eq!(
            resolve_method(CountingMethodSetting::Auto, f, "ko"),
            CountMethod::UnicodeWords
        );
    }

    #[test]
    fn explicit_settings_ignore_language() {
        let f = CountMethod::UnicodeWords;
        assert_eq!(
            resolve_method(CountingMethodSetting::Whitespace, f, "zh"),
            CountMethod::WhitespaceSplit
        );
        assert_eq!(
            resolve_method(CountingMethodSetting::CjkHybrid, f, "fr"),
            CountMethod::CjkHybrid
        );
    }

    #[test]
    fn the_same_source_is_counted_once() {
        let mut store = fresh();
        let djot = "Aurélien traversa la *forêt* qui portait l'odeur du sel.";
        let a = get(&mut store, djot, CountMethod::UnicodeWords);
        let b = get(&mut store, djot, CountMethod::UnicodeWords);
        assert_eq!(a, b);
        assert_eq!(entries(&store), 1, "a second lookup must not re-count");
    }

    #[test]
    fn edited_prose_is_a_different_entry() {
        let mut store = fresh();
        let before = get(
            &mut store,
            "Elena rentra chez elle.",
            CountMethod::UnicodeWords,
        );
        let after = get(
            &mut store,
            "Elena rentra chez elle, enfin.",
            CountMethod::UnicodeWords,
        );
        assert_eq!(before.words, 4);
        assert_eq!(after.words, 5);
        assert_eq!(entries(&store), 2);
    }

    #[test]
    fn different_methods_are_different_entries() {
        let mut store = fresh();
        // Punctuation-only tokens diverge between whitespace and unicode-words.
        let djot = "-- deux mots --";
        let ws = get(&mut store, djot, CountMethod::WhitespaceSplit);
        let uw = get(&mut store, djot, CountMethod::UnicodeWords);
        assert_eq!(ws.words, 4); // "--", "deux", "mots", "--"
        assert_eq!(uw.words, 2); // "deux", "mots"
        assert_eq!(entries(&store), 2);
    }

    #[test]
    fn the_count_is_of_prose_not_markup() {
        let mut store = fresh();
        // A link URL is markup, not prose the writer typed into the sentence.
        let c = get(
            &mut store,
            "Voir [la note](https://exemple.test/x) ici.",
            CountMethod::UnicodeWords,
        );
        assert_eq!(c.words, 4, "Voir la note ici");
    }

    #[test]
    fn overflowing_the_budget_clears_rather_than_grows() {
        let mut store = fresh();
        let big = "la première scène, longue et détaillée, tient dans le budget";
        get(&mut store, big, CountMethod::UnicodeWords);
        // Budget big enough for one entry, but not two — and the *second* entry is smaller
        // than the first, so it can't trip the "too big to cache" path: the only way it
        // lands at count 1 is the wholesale clear.
        store.max_heap = store.heap + 8;
        assert_eq!(entries(&store), 1);
        get(&mut store, "court", CountMethod::UnicodeWords);
        assert_eq!(
            entries(&store),
            1,
            "overflow cleared the old entry, kept the new"
        );
        assert!(
            store.get(big, CountMethod::UnicodeWords).is_none(),
            "the old entry was cleared"
        );
        assert!(
            store.get("court", CountMethod::UnicodeWords).is_some(),
            "the new entry survived the clear"
        );
        assert!(store.heap <= store.max_heap, "the accounting was reset");
    }

    #[test]
    fn the_global_cache_works_and_can_be_cleared() {
        // Exclusive, because the assertion is about the *whole* cache and the
        // cache is process-wide. Without the guard any sibling test that counts
        // something between `clear()` and the check puts an entry back, and this
        // fails with a heap size nobody in this function asked for. Every test
        // that reaches the global cache takes the same lock.
        let _exclusive = exclusive_cache();
        let djot = "une phrase que seule cette épreuve met en cache";
        let a = cached_count(djot, CountMethod::UnicodeWords);
        let b = cached_count(djot, CountMethod::UnicodeWords);
        assert_eq!(a, b);
        assert!(heap_size() > 0);
        clear();
        assert_eq!(heap_size(), 0);
    }

    #[test]
    fn scene_break_markers_are_not_counted_as_words() {
        // A break is typographic furniture, not prose. `count_prose` is the
        // single funnel the pace/progress history and the corkboard cards both
        // go through, so pinning it here pins every raw-Djot counter at once.
        // Tested off the global cache so it cannot race the cache's own tests.
        let plain = "She closed the door.\n\nDawn found him waiting.";
        let marked = "She closed the door.\n\n\\* \\* \\*\n\nDawn found him waiting.";
        assert_eq!(
            count_prose(marked, CountMethod::UnicodeWords).words,
            count_prose(plain, CountMethod::UnicodeWords).words,
            "a scene break must not add words"
        );
    }

    #[test]
    fn a_major_marker_is_not_counted_either() {
        let plain = "One two three.";
        let marked = "One two three.\n\n\\# # #";
        assert_eq!(
            count_prose(marked, CountMethod::UnicodeWords).words,
            count_prose(plain, CountMethod::UnicodeWords).words
        );
    }

    #[test]
    fn prose_containing_an_asterisk_still_counts_normally() {
        // The stripper must not eat emphasis or a footnote mark.
        let escaped = "He was \\*emphatic\\* about it.";
        assert_eq!(
            count_prose(escaped, CountMethod::UnicodeWords).words,
            count_prose("He was emphatic about it.", CountMethod::UnicodeWords).words
        );
    }

    /// Stored prose counts as the text that was typed. The editor saves with
    /// `text-document`'s `to_djot`, which escapes the times, quotes, dashes and ellipses
    /// its parser would otherwise rewrite, so `10:30:45` is not counted as `1045` nor
    /// `...` as one character.
    #[test]
    fn prose_saved_by_the_editor_counts_as_typed() {
        let typed = "We met at 10:30:45. \"Wait... what?\" -- I. Nothing.";
        let doc = text_document::TextDocument::new();
        doc.set_plain_text(typed).expect("type the scene");
        let saved = doc.to_djot().expect("save it");
        for method in [
            CountMethod::WhitespaceSplit,
            CountMethod::UnicodeWords,
            CountMethod::CjkHybrid,
        ] {
            assert_eq!(
                count_prose(&saved, method),
                count(typed, method),
                "{method:?}, saved as {saved:?}"
            );
        }
    }
}
