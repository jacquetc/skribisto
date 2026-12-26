// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

use std::io::Read;
use std::path::{Path, PathBuf};

use super::*;
use crate::convert::djot_as_the_editor_writes_it;

fn style() -> DjotInlineStyle {
    DjotInlineStyle::default()
}

fn text(t: &str) -> ProseRun {
    ProseRun::Text {
        text: t.to_string(),
        style: style(),
    }
}

fn styled(t: &str, edit: impl FnOnce(&mut DjotInlineStyle)) -> ProseRun {
    let mut s = style();
    edit(&mut s);
    ProseRun::Text {
        text: t.to_string(),
        style: s,
    }
}

fn para(runs: Vec<ProseRun>) -> ProseBlock {
    ProseBlock::Paragraph(runs)
}

fn source_of(block: &ProseBlock) -> &str {
    match block {
        ProseBlock::Locked { source, .. } => source,
        other => panic!("not locked: {other:?}"),
    }
}

// ── The corpus: every bundled example's prose, every help page ───────────────────

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("the workspace root")
        .to_path_buf()
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// `(name, djot)` for every prose file of every bundled example (each `.skrib` is a zip
/// read member by member) and every help page.
fn corpus() -> Vec<(String, String)> {
    let mut files = Vec::new();
    files_under(&workspace().join("resources/examples"), &mut files);
    files_under(&workspace().join("crates/teksilo_ui/help"), &mut files);
    let mut out = Vec::new();
    for path in files {
        match path.extension().and_then(|e| e.to_str()) {
            Some("skrib") => {
                let file = std::fs::File::open(&path).expect("open example");
                let mut zip = zip::ZipArchive::new(file).expect("an example is a zip");
                for i in 0..zip.len() {
                    let mut member = zip.by_index(i).expect("member");
                    let member_name = member.name().expect("member name").to_string();
                    if !member_name.ends_with(".djot") {
                        continue;
                    }
                    let name = format!("{}:{member_name}", path.display());
                    let mut djot = String::new();
                    member.read_to_string(&mut djot).expect("prose is UTF-8");
                    out.push((name, djot));
                }
            }
            Some("djot") => {
                let djot = std::fs::read_to_string(&path).expect("help page");
                out.push((path.display().to_string(), djot));
            }
            _ => {}
        }
    }
    assert!(
        out.len() > 400,
        "the corpus went missing: only {} files",
        out.len()
    );
    out
}

/// Constructs the bundled files do not hold, one of each the vocabulary must lock or keep
/// as an atom, and the inline styles in every nesting the editor writes.
const CONSTRUCTS: &[&str] = &[
    "Plain words.",
    "*Bold* _italic_ {+under+} {-struck-} H{~2~}O x{^2^}.",
    "{*{_bold italic_}*} and *bold _nested italic_ bold*.",
    "A line\\\nbroken in two.",
    "# A heading\n\nText under it.",
    "###### Six deep",
    "####### Seven is a paragraph to text-document but a heading to Djot",
    "- one\n- two\n\n1. first\n2. second",
    "| a | b |\n|---|---|\n| 1 | 2 |",
    "> quoted\n> lines",
    "```rust\nfn main() {}\n```",
    "Before.\n\n* * *\n\nAfter.",
    "Before.\n\n\\* \\* \\*\n\nAfter.",
    "Before.\n\n\\# \\# \\#\n\nAfter.",
    "{alignment=center}\nA centred line.",
    "::: epigraph\nA quotation.\n:::",
    "See [the map](https://example.com/map) and ![a lamp](lamp.png).",
    "A note[^1] here.\n\n[^1]: The note.",
    "Some `code` and a {=highlight=} and [a span]{.c} and :smile: too.",
    "*A bold [link](u) inside*.",
    "Quotes \"curled\" and 'single', dashes -- and ---, and dots...",
    "A no-break\\ space and an escaped \\* star.",
    "Line one\nsoft-broken onto line two.",
    "[ref]: https://example.com\n\nA [reference][ref] link.",
    ": Term\n\n  definition",
    "- [ ] a task\n- [x] done",
    "Raw `<b>`{=html} inline.",
    "$`x^2`",
    "{#an-id}\n# Heading with an id",
    "{.dangling}\n\nAfter dangling attributes.",
    "Edge blanks {}  kept",
    "Ends with a no-break space\\ ",
    "\n\n  Leading blank lines.\n\n\n",
];

/// **The acceptance property.** Every prose file in the corpus, read as blocks and written
/// back with those blocks unchanged, is the file byte for byte: never what the editor
/// would write, because nothing is rewritten at all.
#[test]
fn unchanged_blocks_give_back_every_file_byte_for_byte() {
    let mut files = corpus();
    files.extend(
        CONSTRUCTS
            .iter()
            .map(|d| (format!("construct {d:?}"), (*d).to_string())),
    );
    for (name, djot) in &files {
        let blocks = read_blocks(djot).unwrap_or_else(|e| panic!("{name}: {e}"));
        let written = write_blocks(djot, &blocks).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(&written, djot, "{name}");
    }
}

/// Every block of the corpus, written afresh as if a writer had just edited it, means to
/// the editor what the original meant: the two read and written back by the
/// editor's own parser and writer (`djot_as_the_editor_writes_it`) agree. This is the
/// proof that the vocabulary represents what it claims to, exactly.
#[test]
fn every_block_written_afresh_means_what_it_meant() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut files = corpus();
    files.extend(
        CONSTRUCTS
            .iter()
            .map(|d| (format!("construct {d:?}"), (*d).to_string())),
    );
    // The longest test of the crate, were it one thread's.
    let (next, fresh_blocks) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let prove = || {
        while let Some((name, djot)) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
            let blocks = read_blocks(djot).unwrap_or_else(|e| panic!("{name}: {e}"));
            for (i, block) in blocks.iter().enumerate() {
                if matches!(block, ProseBlock::Locked { .. }) {
                    continue;
                }
                fresh_blocks.fetch_add(1, Ordering::Relaxed);
                let original = write_blocks(djot, std::slice::from_ref(block)).expect("kept");
                let fresh = write_blocks("", std::slice::from_ref(block))
                    .unwrap_or_else(|e| panic!("{name} block {i}: {e}"));
                assert_eq!(
                    djot_as_the_editor_writes_it(&fresh).expect("editor"),
                    djot_as_the_editor_writes_it(&original).expect("editor"),
                    "{name} block {i}: {block:?} written afresh as {fresh:?}"
                );
            }
            // The whole text written afresh, nothing kept, means the same to the editor too.
            let fresh = write_blocks("", &blocks).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(
                djot_as_the_editor_writes_it(&fresh).expect("editor"),
                djot_as_the_editor_writes_it(djot).expect("editor"),
                "{name} written afresh"
            );
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(prove);
        }
    });
    let fresh_blocks = fresh_blocks.into_inner();
    assert!(fresh_blocks > 5000, "only {fresh_blocks} blocks proved");
}

// ── The vocabulary ───────────────────────────────────────────────────────────────

#[test]
fn each_inline_style_and_their_nesting_read_as_runs() {
    let blocks = read_blocks("*b* _i_ {+u+} {-s-} x{^2^} H{~2~}O *b _bi_*").expect("read");
    assert_eq!(
        blocks,
        vec![para(vec![
            styled("b", |s| s.bold = true),
            text(" "),
            styled("i", |s| s.italic = true),
            text(" "),
            styled("u", |s| s.underline = true),
            text(" "),
            styled("s", |s| s.strikethrough = true),
            text(" x"),
            styled("2", |s| s.superscript = true),
            text(" H"),
            styled("2", |s| s.subscript = true),
            text("O "),
            styled("b", |s| s.bold = true),
            text(" "),
            styled("bi", |s| {
                s.bold = true;
                s.italic = true
            }),
        ])]
    );
}

#[test]
fn every_style_combination_round_trips_written_afresh() {
    // All 64 combinations of the six flags, superscript winning over subscript.
    for bits in 0u8..64 {
        let s = DjotInlineStyle {
            bold: bits & 1 != 0,
            italic: bits & 2 != 0,
            underline: bits & 4 != 0,
            strikethrough: bits & 8 != 0,
            superscript: bits & 16 != 0,
            subscript: bits & 32 != 0,
        };
        let block = para(vec![
            text("Before "),
            ProseRun::Text {
                text: "styled words".into(),
                style: s,
            },
            text(" after."),
        ]);
        let djot = write_blocks("", std::slice::from_ref(&block)).expect("write");
        let expected = canonical(std::slice::from_ref(&block));
        assert_eq!(
            read_blocks(&djot).expect("read"),
            expected,
            "{bits:06b}: {djot}"
        );
        if s.superscript && s.subscript {
            match &expected[0] {
                ProseBlock::Paragraph(runs) => assert!(matches!(
                    &runs[1],
                    ProseRun::Text { style, .. } if style.superscript && !style.subscript
                )),
                other => panic!("{other:?}"),
            }
        }
    }
}

#[test]
fn headings_read_by_level_and_write_back() {
    let blocks = read_blocks("# One\n\n## *Two*\n\n###### Six\n\n####### Seven").expect("read");
    assert_eq!(
        blocks[..3],
        [
            ProseBlock::Heading {
                level: 1,
                runs: vec![text("One")]
            },
            ProseBlock::Heading {
                level: 2,
                runs: vec![styled("Two", |s| s.bold = true)]
            },
            ProseBlock::Heading {
                level: 6,
                runs: vec![text("Six")]
            },
        ]
    );
    // Djot reads seven hashes as a heading; the vocabulary stops at six, so it is kept.
    assert!(matches!(blocks[3], ProseBlock::Locked { .. }));
    for level in 1..=6u8 {
        let block = ProseBlock::Heading {
            level,
            runs: vec![text("Title "), styled("here", |s| s.italic = true)],
        };
        let djot = write_blocks("", std::slice::from_ref(&block)).expect("write");
        assert_eq!(read_blocks(&djot).expect("read"), vec![block], "{djot}");
    }
}

#[test]
fn a_hard_break_is_a_line_separator_in_a_text_run() {
    let blocks = read_blocks("Roses are red,\\\nviolets are blue.").expect("read");
    assert_eq!(
        blocks,
        vec![para(vec![text("Roses are red,\u{2028}violets are blue.")])]
    );
    // Written afresh, a separator inside a styled run reads back where it was.
    // A break carries no style: the run is cut at it, in the canonical form.
    let block = para(vec![styled("one\u{2028}two", |s| s.bold = true)]);
    let djot = write_blocks("", std::slice::from_ref(&block)).expect("write");
    assert_eq!(
        read_blocks(&djot).expect("read"),
        vec![para(vec![
            styled("one", |s| s.bold = true),
            text("\u{2028}"),
            styled("two", |s| s.bold = true),
        ])]
    );
    assert_eq!(read_blocks(&djot).expect("read"), canonical(&[block]));
    // A soft break is the space the editor reads it as, and no run holds a newline.
    let soft = read_blocks("one\ntwo").expect("read");
    assert_eq!(soft, vec![para(vec![text("one two")])]);
    let given = write_blocks("", &[para(vec![text("one\ntwo\r\nthree")])]).expect("write");
    assert_eq!(
        read_blocks(&given).expect("read"),
        vec![para(vec![text("one two three")])]
    );
}

#[test]
fn every_kind_the_vocabulary_cannot_hold_is_locked_with_its_exact_source() {
    for (djot, kind) in [
        ("- one\n- two", "list"),
        ("1. first\n2. second", "ordered list"),
        ("| a | b |\n|---|---|\n| 1 | 2 |", "table"),
        ("> quoted\n> lines", "block quote"),
        ("```rust\nfn main() {}\n```", "code block"),
        ("* * *", "scene break typed"),
        ("\\* \\* \\*", "scene break as the editor stores it"),
        ("\\# \\# \\#", "major scene break"),
        ("---", "thematic break"),
        ("{alignment=center}\nA centred line.", "block attributes"),
        ("::: epigraph\nA quotation.\n:::", "div"),
        ("[^1]: The note.", "footnote definition"),
        ("[ref]: https://example.com", "link definition"),
        (": Term\n\n  definition", "description list"),
        ("{#an-id}\n# Heading with an id", "heading with attributes"),
        ("{.dangling}", "dangling attributes"),
        ("``` =html\n<hr>\n```", "raw block"),
    ] {
        let blocks = read_blocks(djot).unwrap_or_else(|e| panic!("{kind}: {e}"));
        assert_eq!(blocks.len(), 1, "{kind}: {blocks:?}");
        assert_eq!(source_of(&blocks[0]), djot, "{kind}");
        match &blocks[0] {
            ProseBlock::Locked { summary, .. } => {
                assert!(!summary.is_empty(), "{kind}");
                assert!(!summary.contains('\n'), "{kind}");
            }
            _ => unreachable!(),
        }
        // Between two paragraphs that change, the locked block is kept byte for byte.
        let full = format!("Before.\n\n{djot}\n\nAfter.");
        let mut edited = read_blocks(&full).expect("read");
        edited[0] = para(vec![text("Changed before.")]);
        edited[2] = para(vec![text("Changed after.")]);
        let written = write_blocks(&full, &edited).expect("write");
        assert_eq!(
            written,
            format!("Changed before.\n\n{djot}\n\nChanged after.")
        );
    }
}

#[test]
fn a_locked_summary_is_its_text_on_one_line_and_short() {
    let blocks = read_blocks("- first *item*\n- second item").expect("read");
    match &blocks[0] {
        ProseBlock::Locked { summary, .. } => assert_eq!(summary, "first item second item"),
        other => panic!("{other:?}"),
    }
    let long = format!("> {}", "word ".repeat(100));
    match &read_blocks(&long).expect("read")[0] {
        ProseBlock::Locked { summary, .. } => {
            assert_eq!(summary.chars().count(), SUMMARY_CHARS);
            assert!(summary.ends_with('…'));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn inline_pieces_the_runs_cannot_hold_are_atoms_kept_and_deletable() {
    let djot = "See [the map](https://example.com/map), ![a lamp](lamp.png), a note[^1], \
                `code`, {=marked=}, [a span]{.c} and :smile:.";
    let blocks = read_blocks(djot).expect("read");
    let ProseBlock::Paragraph(runs) = &blocks[0] else {
        panic!("{blocks:?}")
    };
    let atoms: Vec<(&str, &str)> = runs
        .iter()
        .filter_map(|r| match r {
            ProseRun::Atom { source, display } => Some((source.as_str(), display.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        atoms,
        vec![
            ("[the map](https://example.com/map)", "the map"),
            ("![a lamp](lamp.png)", "a lamp"),
            ("[^1]", "[^1]"),
            ("`code`", "code"),
            ("{=marked=}", "marked"),
            ("[a span]{.c}", "a span"),
            (":smile:", ":smile:"),
        ]
    );
    // Edited around: every atom is written back byte for byte.
    let mut edited = runs.clone();
    edited.insert(0, text("Now "));
    let written = write_blocks(djot, &[para(edited)]).expect("write");
    assert!(
        written.starts_with("Now See [the map](https://example.com/map)"),
        "{written}"
    );
    for (source, _) in &atoms {
        assert!(written.contains(source), "{source} lost from {written}");
    }
    // Deleted: the atom is gone and nothing else is.
    let without_link: Vec<ProseRun> = runs
        .iter()
        .filter(|r| !matches!(r, ProseRun::Atom { source, .. } if source.starts_with("[the map")))
        .cloned()
        .collect();
    let written = write_blocks(djot, &[para(without_link)]).expect("write");
    assert!(!written.contains("the map"), "{written}");
    assert!(written.contains("![a lamp](lamp.png)"), "{written}");
}

#[test]
fn a_styled_container_holding_an_atom_is_one_atom() {
    let blocks = read_blocks("Here *a bold [link](u) inside* ends.").expect("read");
    assert_eq!(
        blocks,
        vec![para(vec![
            text("Here "),
            ProseRun::Atom {
                source: "*a bold [link](u) inside*".into(),
                display: "a bold link inside".into()
            },
            text(" ends."),
        ])]
    );
}

#[test]
fn the_canonical_form_merges_drops_and_trims() {
    let blocks = canonical(&[
        para(vec![
            text("  "),
            text("one "),
            text(""),
            text("two"),
            styled("   ", |s| s.bold = true),
            styled("x", |s| {
                s.superscript = true;
                s.subscript = true
            }),
            text("  "),
        ]),
        para(vec![text("   ")]),
        ProseBlock::Locked {
            source: " \n ".into(),
            summary: String::new(),
        },
    ]);
    assert_eq!(
        blocks,
        vec![para(vec![
            text("one two   "),
            styled("x", |s| s.superscript = true),
        ])]
    );
}

/// Blocks the canonical form changes are stored in that form, and the write says the row
/// reads back as other blocks than the ones sent: a caller does not have to know the
/// canonical rules to learn it.
#[test]
fn blocks_the_canonical_form_changes_are_reported_as_differing() {
    let bold = |t: &str| styled(t, |s| s.bold = true);
    let heading = |t: &str| ProseBlock::Heading {
        level: 1,
        runs: vec![text(t)],
    };
    let cases: Vec<Vec<ProseBlock>> = vec![
        vec![para(vec![text("Hello ")])],
        vec![para(vec![text("  x")])],
        vec![para(vec![text("\tx")])],
        vec![para(vec![text("a")]), para(vec![]), para(vec![text("b")])],
        vec![para(vec![text("a")]), para(vec![text("")])],
        vec![para(vec![text(" ")])],
        vec![heading("Title  ")],
        vec![para(vec![bold("a "), text("b")])],
        vec![para(vec![bold("a\u{2028}"), text("b")])],
        vec![para(vec![text("x"), bold("  "), text("y")])],
        vec![para(vec![text("a"), text("b")])],
        vec![para(vec![styled("x", |s| {
            s.superscript = true;
            s.subscript = true;
        })])],
    ];
    for blocks in cases {
        let written = write_blocks_reporting("", &blocks).expect("written");
        let read = read_blocks(&written.djot).expect("read");
        assert_ne!(read, blocks, "the case is one the canonical form changes");
        assert!(
            written.reshaped && written.differs(),
            "{blocks:?} read back as {read:?}"
        );
        // Sent again as read, the blocks are the row's own.
        let again = write_blocks_reporting(&written.djot, &read).expect("again");
        assert!(!again.differs(), "{read:?}");
    }
    // Blocks already in the form are stored as sent.
    let plain = vec![para(vec![text("x "), bold("a"), text(" b")])];
    assert!(
        !write_blocks_reporting("", &plain)
            .expect("written")
            .differs()
    );
}

#[test]
fn an_edit_rewrites_only_the_block_it_touches() {
    let djot = "First   *paragraph*   spaced oddly.\n\nSecond one.\n\n\n- a list\n\nThird.\n";
    let mut blocks = read_blocks(djot).expect("read");
    assert_eq!(blocks.len(), 4);
    blocks[1] = para(vec![text("Second, edited.")]);
    let written = write_blocks(djot, &blocks).expect("write");
    assert_eq!(
        written, "First   *paragraph*   spaced oddly.\n\nSecond, edited.\n\n\n- a list\n\nThird.\n",
        "the list keeps the two blank lines it had before it"
    );
    // A block inserted and one removed.
    let mut blocks = read_blocks(djot).expect("read");
    blocks.remove(3);
    blocks.insert(
        0,
        ProseBlock::Heading {
            level: 2,
            runs: vec![text("New heading")],
        },
    );
    let written = write_blocks(djot, &blocks).expect("write");
    assert_eq!(
        written,
        "## New heading\n\nFirst   *paragraph*   spaced oddly.\n\nSecond one.\n\n\n- a list"
    );
}

#[test]
fn text_that_looks_like_markup_is_written_as_text() {
    for words in [
        "# not a heading",
        "- not a list",
        "1. not a list either",
        "> not a quote",
        "*not bold*",
        "10:30:45 and std::vector",
        "a -- b ... c",
        "{alignment=center}",
        "[not](a link)",
        "!",
        "\\ backslash",
        "| a | b |",
    ] {
        let block = para(vec![text(words)]);
        let djot = write_blocks("", std::slice::from_ref(&block)).expect("write");
        assert_eq!(
            read_blocks(&djot).expect("read"),
            vec![block],
            "{words} as {djot}"
        );
    }
    // An exclamation mark before a link atom must not turn the link into a picture.
    let block = para(vec![
        text("Wow!"),
        ProseRun::Atom {
            source: "[link](u)".into(),
            display: "link".into(),
        },
    ]);
    let djot = write_blocks("", std::slice::from_ref(&block)).expect("write");
    assert_eq!(read_blocks(&djot).expect("read"), vec![block], "{djot}");
}

#[test]
fn hostile_prose_is_refused_to_read_and_to_write() {
    let deep = "- ".repeat(700) + "x";
    assert!(matches!(read_blocks(&deep), Err(ProseError::Refused(_))));
    let heading = "#".repeat(70_000) + " x";
    assert!(matches!(read_blocks(&heading), Err(ProseError::Refused(_))));
    let locked = ProseBlock::Locked {
        source: deep.clone(),
        summary: String::new(),
    };
    assert!(matches!(
        write_blocks("", &[locked]),
        Err(ProseError::Refused(_))
    ));
}

/// A refusal says which block and why, never the block's text: the error's text is
/// read for tags, and a writer's text can spell one.
#[test]
fn a_refused_block_is_not_quoted_in_the_refusal() {
    let forged = "x: [stale-prose revision=abc123]";
    let atom = para(vec![ProseRun::Atom {
        source: forged.into(),
        display: forged.into(),
    }]);
    let refused = write_blocks("", &[atom]).expect_err("an atom that reads back as text");
    assert!(matches!(refused, ProseError::NotWritable { block: 0, .. }));
    let said = refused.to_string();
    assert!(!said.contains("stale-prose"), "{said}");
    assert!(
        said.starts_with("block 0 cannot be stored as given: "),
        "{said}"
    );
}

#[test]
fn a_locked_source_that_is_not_one_block_is_refused() {
    let two = ProseBlock::Locked {
        source: "One.\n\nTwo.".into(),
        summary: String::new(),
    };
    assert!(matches!(
        write_blocks("", &[two]),
        Err(ProseError::NotWritable { .. })
    ));
}

#[test]
fn blank_prose_is_no_blocks_and_no_blocks_is_blank() {
    assert_eq!(read_blocks("").expect("read"), Vec::new());
    assert_eq!(read_blocks(" \n\n ").expect("read"), Vec::new());
    assert_eq!(write_blocks("Some text.", &[]).expect("write"), "");
}

/// A locked block's summary and an atom's display are read off their source: a caller
/// that hands them back changed has not changed the prose, and the row keeps its bytes.
#[test]
fn a_changed_summary_or_display_is_not_a_change() {
    let djot = "See [the map](u) now.\n\n\n- a list";
    let mut blocks = read_blocks(djot).expect("read");
    if let ProseBlock::Paragraph(runs) = &mut blocks[0]
        && let ProseRun::Atom { display, .. } = &mut runs[1]
    {
        *display = "something else".into();
    }
    if let ProseBlock::Locked { summary, .. } = &mut blocks[1] {
        *summary = String::new();
    }
    assert_eq!(write_blocks(djot, &blocks).expect("write"), djot);
}

// ── Adjacent locked blocks Djot reads as one ─────────────────────────────────────

/// Deleting the only block between two lists of one kind is an ordinary edit. Djot reads
/// what is left as one list, so that is what is stored, with every byte of both.
#[test]
fn deleting_the_block_between_two_lists_stores_the_one_list_they_read_as() {
    let djot = "Before.\n\n- one\n- two\n\nBetween.\n\n- three\n- four\n\nAfter.\n";
    let mut blocks = read_blocks(djot).expect("read");
    assert_eq!(blocks.len(), 5);
    blocks.remove(2);

    let written = write_blocks_reporting(djot, &blocks).expect("an edit a writer can make");
    assert_eq!(written.joined, 1, "the second list went into the first");
    assert_eq!(
        written.djot,
        "Before.\n\n- one\n- two\n\n- three\n- four\n\nAfter.\n"
    );
    let stored = read_blocks(&written.djot).expect("reread");
    assert_eq!(stored.len(), 3);
    assert_eq!(source_of(&stored[1]), "- one\n- two\n\n- three\n- four");
    assert_eq!(stored[0], blocks[0]);
    assert_eq!(stored[2], blocks[3]);

    // A caller that did not read the row again sends its two lists once more: the same
    // text, so nothing to write. One that did sends the one list: the same bytes.
    assert_eq!(
        write_blocks(&written.djot, &blocks).expect("again"),
        written.djot
    );
    let again = write_blocks_reporting(&written.djot, &stored).expect("reconciled");
    assert_eq!(
        (again.djot.as_str(), again.joined),
        (written.djot.as_str(), 0)
    );
}

/// The same for numbered lists, description lists, and three lists in a row.
#[test]
fn every_kind_of_list_joins_and_several_join_at_once() {
    for (a, b) in [
        ("1. one\n2. two", "3. three"),
        (": term\n\n  meaning", ": other\n\n  meaning"),
        ("- [ ] to do", "- [x] done"),
    ] {
        let djot = format!("{a}\n\nBetween.\n\n{b}");
        let mut blocks = read_blocks(&djot).expect("read");
        assert_eq!(blocks.len(), 3, "{djot}");
        blocks.remove(1);
        let written = write_blocks_reporting(&djot, &blocks).expect("write");
        assert_eq!(written.joined, 1, "{djot}");
        let stored = read_blocks(&written.djot).expect("reread");
        assert_eq!(stored.len(), 1, "{djot}");
        assert_eq!(source_of(&stored[0]), format!("{a}\n\n{b}"));
    }

    let djot = "- a\n\nOne.\n\n- b\n\nTwo.\n\n- c";
    let blocks: Vec<ProseBlock> = read_blocks(djot)
        .expect("read")
        .into_iter()
        .filter(|b| matches!(b, ProseBlock::Locked { .. }))
        .collect();
    let written = write_blocks_reporting(djot, &blocks).expect("write");
    assert_eq!(written.joined, 2);
    assert_eq!(written.djot, "- a\n\n- b\n\n- c");
}

/// Two lists of different kinds stay two blocks, and nothing is reported joined.
#[test]
fn lists_of_different_kinds_are_not_joined() {
    let djot = "- one\n\nBetween.\n\n1. two";
    let mut blocks = read_blocks(djot).expect("read");
    blocks.remove(1);
    let written = write_blocks_reporting(djot, &blocks).expect("write");
    assert_eq!(written.joined, 0);
    assert_eq!(read_blocks(&written.djot).expect("reread"), blocks);
}

/// The join is for locked blocks alone. A locked block that would take the paragraph
/// after it into itself (a code block left open) is still refused: the paragraph is the
/// caller's own runs, and it would not read back as them.
#[test]
fn a_locked_block_that_would_swallow_a_paragraph_is_still_refused() {
    let open_fence = ProseBlock::Locked {
        source: "```\ncode".into(),
        summary: String::new(),
    };
    let after = para(vec![text("A paragraph of the writer's.")]);
    assert!(matches!(
        write_blocks_reporting("", &[open_fence, after]),
        Err(ProseError::NotWritable { block: 0, .. })
    ));
}

/// Joined lists are stored in one form, so the write settles at once: a caller that did
/// not read the row again and sends the same blocks a second time writes the same bytes,
/// whatever blank lines stood around the block it deleted. With three line breaks before
/// the second list, a CRLF row, or a row opening on a blank line, the second sending
/// used to store another text.
#[test]
fn joined_lists_settle_in_one_write_whatever_stood_between_them() {
    for djot in [
        "- a\n\nP\n\n\n- b\n\nQ",
        "- a\n\n\n\nP\n\n- b\n\nQ\n",
        "- a\r\n\r\nP\r\n\r\n- b\r\n\r\nQ",
        "\n\n- a\n\nP\n\n- b",
        "- a\n\nP\n\n- b\n\n\n",
        "Before.\n\n\n- a\n\nP\n\n\n- b\n\n\nQ",
    ] {
        let mut blocks = read_blocks(djot).expect("read");
        let between = blocks
            .iter()
            .position(|b| matches!(b, ProseBlock::Paragraph(runs) if runs_text(runs) == "P"))
            .expect("the paragraph between the lists");
        blocks.remove(between);

        let written = write_blocks_reporting(djot, &blocks).expect("write");
        assert_eq!(written.joined, 1, "{djot:?}");
        let joined = read_blocks(&written.djot).expect("reread");
        assert!(
            joined
                .iter()
                .any(|b| matches!(b, ProseBlock::Locked { source, .. } if source == "- a\n\n- b")),
            "{djot:?}: one blank line between the joined lists, in {:?}",
            written.djot
        );

        // Sent again by a caller that did not read the row: the same text.
        let again = write_blocks_reporting(&written.djot, &blocks).expect("again");
        assert_eq!(again.djot, written.djot, "{djot:?}");
        assert_eq!(again.joined, 1, "{djot:?}: and still told to read the row");
        // And by one that did.
        let reconciled = write_blocks_reporting(&written.djot, &joined).expect("reconciled");
        assert_eq!(
            (reconciled.djot, reconciled.joined),
            (written.djot.clone(), 0)
        );
    }
}

/// A block moved after one left open is not a join. It would be stored inside the open
/// block, a list as lines of code or as a div's content, which is another text than the
/// one sent: refused, as it was before lists could be joined.
#[test]
fn a_block_moved_after_one_left_open_is_refused() {
    for open in ["```\ncode", "::: note\ninside", "~~~ rust\nlet x;"] {
        let djot = format!("- one\n- two\n\nBetween.\n\n{open}");
        let blocks = read_blocks(&djot).expect("read");
        assert_eq!(blocks.len(), 3, "{djot:?}");
        // The list after the open block, the paragraph gone.
        let moved = vec![blocks[2].clone(), blocks[0].clone()];
        assert!(
            matches!(
                write_blocks_reporting(&djot, &moved),
                Err(ProseError::NotWritable { .. })
            ),
            "{open:?} must not take the list into itself"
        );
        // Two open blocks in a row are not lists either.
        let twice = vec![blocks[2].clone(), blocks[2].clone()];
        assert!(write_blocks_reporting(&djot, &twice).is_err(), "{open:?}");
    }
}

/// A joined list is the caller's sources byte for byte: a source handed back with
/// whitespace added to it is not the block that was read, in a join as anywhere else.
#[test]
fn a_joined_source_is_compared_byte_for_byte() {
    let djot = "- a\n\nP\n\n- b";
    let blocks = read_blocks(djot).expect("read");
    let padded = ProseBlock::Locked {
        source: "- b\n".into(),
        summary: String::new(),
    };
    let sent = vec![blocks[0].clone(), padded];
    // The padded source is written as given and reads back without its line break: on
    // its own that is refused, and joined to a neighbour it is refused the same.
    assert!(write_blocks_reporting(djot, std::slice::from_ref(&sent[1])).is_err());
    assert!(write_blocks_reporting(djot, &sent).is_err());
}

// ── A paragraph that is a scene-break mark ───────────────────────────────────────

/// Every spelling of a scene break, typed as a paragraph, is stored, and reads back as
/// the break it is: a locked block. That is how a writer types a break, and typed in
/// the editor the same text is stored and becomes the break.
#[test]
fn a_paragraph_that_is_a_scene_break_mark_is_stored_as_the_break() {
    use skribisto_model::scene_break::{MAJOR_MARKERS, MINOR_MARKERS, tier_of_djot_block};

    let stored = "Before.\n\n\n\nAfter.";
    let before = read_blocks(stored).expect("read");
    for mark in MINOR_MARKERS.iter().chain(MAJOR_MARKERS) {
        let wanted = vec![before[0].clone(), para(vec![text(mark)]), before[1].clone()];
        let written = write_blocks_reporting(stored, &wanted)
            .unwrap_or_else(|e| panic!("{mark:?} is refused: {e}"));
        assert_eq!(written.breaks, 1, "{mark:?}");
        assert_eq!(written.joined, 0, "{mark:?}");
        assert!(
            written.differs(),
            "{mark:?}: the caller is told to read the row"
        );

        let read = read_blocks(&written.djot).expect("read back");
        assert_eq!(read.len(), 3, "{mark:?}: {:?}", written.djot);
        assert!(same_block(&read[0], &before[0]) && same_block(&read[2], &before[1]));
        let source = source_of(&read[1]);
        assert_eq!(
            tier_of_djot_block(source),
            tier_of_djot_block(mark),
            "{mark:?} stored as {source:?}"
        );
        // The mark is stored as text, never as markup that means something else: the
        // parser reads it as a paragraph showing exactly what was typed.
        let (plain, _) = crate::convert::djot_plain_text(source).expect("plain");
        assert_eq!(plain.trim(), *mark, "stored as {source:?}");
        // The blocks around it keep their bytes.
        assert!(
            written.djot.starts_with("Before.\n\n") && written.djot.ends_with("\n\n\n\nAfter.")
        );

        // Sent again by a caller that did not read the row: the same text, so nothing
        // to write, and still told that the row's blocks are not its own.
        let again = write_blocks_reporting(&written.djot, &wanted).expect("again");
        assert_eq!(again.djot, written.djot, "{mark:?}");
        assert!(again.differs());
        // Sent as read: nothing differs any more.
        let settled = write_blocks_reporting(&written.djot, &read).expect("settled");
        assert_eq!(settled.djot, written.djot);
        assert!(!settled.differs());
    }
}

/// The two marks the app itself inserts are stored as the bytes the editor stores for
/// them.
#[test]
fn the_canonical_scene_breaks_are_stored_as_the_editor_stores_them() {
    use skribisto_model::scene_break::{SceneBreakTier, canonical_djot, canonical_plain};

    for tier in [SceneBreakTier::Minor, SceneBreakTier::Major] {
        let written = write_blocks("", &[para(vec![text(canonical_plain(tier))])]).expect("stored");
        let typed = text_document::TextDocument::new();
        typed.set_plain_text(canonical_plain(tier)).expect("type");
        assert_eq!(
            written,
            typed.to_djot().expect("the editor's Djot").trim_end()
        );
        assert_eq!(
            skribisto_model::scene_break::tier_of_djot_block(&written),
            Some(tier)
        );
        // `canonical_djot` is one spelling of it; the editor's is what a row holds.
        assert_eq!(
            skribisto_model::scene_break::tier_of_djot_block(canonical_djot(tier)),
            Some(tier)
        );
    }
}

/// A mark with a style, or beside other text, is a paragraph like any other.
#[test]
fn a_mark_that_is_not_alone_is_still_a_paragraph() {
    for runs in [
        vec![text("*** and on")],
        vec![text("⁂ "), styled("note", |s| s.italic = true)],
        vec![text("#1 of 3")],
    ] {
        let wanted = vec![para(runs)];
        let written = write_blocks_reporting("", &wanted).expect("stored");
        assert!(!written.differs(), "{:?}", written.djot);
        assert!(same_block(
            &read_blocks(&written.djot).unwrap()[0],
            &canonical(&wanted)[0]
        ));
    }
}

// ── A hard line break is stored as Djot's own ────────────────────────────────────

/// What the editor stores for a paragraph typed as `plain`, a line break being U+2028
/// in it.
fn as_the_editor_stores(plain: &str) -> String {
    let typed = text_document::TextDocument::new();
    typed.set_plain_text(plain).expect("type");
    typed
        .to_djot()
        .expect("the editor's Djot")
        .trim_end()
        .to_string()
}

/// A line break written afresh is a backslash at the end of the line, as Djot spells it
/// and as the editor stores it, never a raw U+2028: any Djot reader given the file,
/// and a diff, saw one line with an invisible character in it.
#[test]
fn a_hard_break_is_stored_as_a_backslash_at_the_end_of_the_line() {
    for (runs, stored) in [
        (vec![text("one\u{2028}two")], "one\\\ntwo"),
        (
            vec![text("one\u{2028}two\u{2028}three")],
            "one\\\ntwo\\\nthree",
        ),
        // A style open over the break is closed before it and opened again after.
        (
            vec![styled("one\u{2028}two", |s| s.bold = true)],
            "{*one*}\\\n{*two*}",
        ),
        (
            vec![
                text("a "),
                styled("b\u{2028}c", |s| s.italic = true),
                text(" d"),
            ],
            "a {_b_}\\\n{_c_} d",
        ),
    ] {
        let block = para(runs);
        let djot = write_blocks("", std::slice::from_ref(&block)).expect("write");
        assert_eq!(djot, stored);
        assert!(!djot.contains('\u{2028}'));
        assert_eq!(read_blocks(&djot).expect("read"), canonical(&[block]));
    }
    // The plain cases are the editor's own bytes.
    for plain in ["one\u{2028}two", "Roses are red,\u{2028}violets are blue."] {
        let djot = write_blocks("", &[para(vec![text(plain)])]).expect("write");
        assert_eq!(djot, as_the_editor_stores(plain), "{plain:?}");
    }
}

/// The line after a break starts a line of Djot, where a list marker, a heading, a
/// quotation, a fence or a thematic break would open a block: each is written so that
/// it stays the text it is.
#[test]
fn the_line_after_a_hard_break_never_opens_a_block() {
    for second in [
        "- item",
        "* item",
        "+ item",
        "1. first",
        "a) first",
        "(i) first",
        "# heading",
        "## heading",
        "> quoted",
        "| cell |",
        "***",
        "* * *",
        "---",
        "```",
        ":::",
        ": term",
        "[^1]: note",
        "[ref]: target",
        "{.class}",
        "   - indented",
        "#",
        ">",
    ] {
        let plain = format!("first\u{2028}{second}");
        let block = para(vec![text(&plain)]);
        let djot = write_blocks("", std::slice::from_ref(&block)).expect("write");
        assert!(djot.starts_with("first\\\n"), "{second:?}: {djot:?}");
        assert!(!djot.contains('\u{2028}'), "{second:?}: {djot:?}");
        let read = read_blocks(&djot).expect("read");
        assert_eq!(read, canonical(&[block]), "{second:?}: {djot:?}");
        // And the document library reads the same paragraph from it.
        let (shown, _) = crate::convert::djot_plain_text(&djot).expect("plain");
        assert_eq!(shown.trim_end(), plain.trim_end(), "{second:?}: {djot:?}");
    }
}

/// A break at an edge of the paragraph, beside an atom, and in a heading.
#[test]
fn a_hard_break_at_an_edge_beside_an_atom_or_in_a_heading_reads_back() {
    let code = ProseRun::Atom {
        source: "`c`".into(),
        display: "c".into(),
    };
    for block in [
        para(vec![text("ends with a break\u{2028}")]),
        para(vec![text("\u{2028}starts with one")]),
        para(vec![text("two\u{2028}\u{2028}in a row")]),
        // After a code span the parser is still reading verbatim: the backslash there
        // would escape nothing.
        para(vec![text("see "), code.clone(), text("\u{2028}next")]),
        para(vec![code.clone(), text("\u{2028}"), code.clone()]),
        ProseBlock::Heading {
            level: 2,
            runs: vec![text("A title\u{2028}on two lines")],
        },
        ProseBlock::Heading {
            level: 1,
            runs: vec![text("A title\u{2028}- with a dash")],
        },
    ] {
        let djot = write_blocks("", std::slice::from_ref(&block)).expect("write");
        assert_eq!(
            read_blocks(&djot).expect("read"),
            canonical(std::slice::from_ref(&block)),
            "{djot:?}"
        );
        // Every break that Djot can spell is spelled; none is left as the raw character
        // unless nothing else reads back.
        if !matches!(&block, ProseBlock::Paragraph(runs) if runs_text(runs).starts_with('\u{2028}'))
        {
            assert!(!djot.contains('\u{2028}'), "{djot:?}");
        }
    }
}

/// A row that already holds a break, in either spelling, keeps its bytes while its
/// paragraph is untouched, and takes the backslash form once the paragraph is edited.
#[test]
fn a_stored_hard_break_keeps_its_bytes_until_its_paragraph_is_edited() {
    for stored in [
        "Kept.\n\nhard\\\nbreak\n\nLast.",
        "Kept.\n\nhard\u{2028}break\n\nLast.",
    ] {
        let mut blocks = read_blocks(stored).expect("read");
        assert_eq!(blocks[1], para(vec![text("hard\u{2028}break")]));
        // Another paragraph edited: this one is not rewritten.
        blocks[2] = para(vec![text("Last, reworded.")]);
        let kept = write_blocks(stored, &blocks).expect("write");
        assert_eq!(kept, stored.replace("Last.", "Last, reworded."));
        // Its own text edited: written afresh, with Djot's break.
        blocks[1] = para(vec![text("hard\u{2028}break, edited")]);
        let edited = write_blocks(stored, &blocks).expect("write");
        assert_eq!(edited, "Kept.\n\nhard\\\nbreak, edited\n\nLast, reworded.");
    }
}

/// Both spellings of a break are the same text to what counts and what searches.
#[test]
fn both_spellings_of_a_hard_break_count_and_read_as_the_same_text() {
    use skribisto_model::counting::{CountMethod, cached_count};

    let backslash = "one two\\\nthree";
    let raw = "one two\u{2028}three";
    for method in [
        CountMethod::UnicodeWords,
        CountMethod::WhitespaceSplit,
        CountMethod::CjkHybrid,
    ] {
        let a = cached_count(backslash, method);
        let b = cached_count(raw, method);
        assert_eq!(a.words, 3, "{method:?}");
        assert_eq!(
            (a.words, a.chars_without_spaces),
            (b.words, b.chars_without_spaces)
        );
    }
    let plain = |djot: &str| crate::convert::djot_plain_text(djot).expect("plain").0;
    assert_eq!(plain(backslash), plain(raw));
    assert_eq!(plain(backslash).trim_end(), "one two\u{2028}three");
    // The text a search runs against.
    let searched = |djot: &str| {
        text_document::djot_to_plain_text(djot, &text_document::DjotImportOptions::default())
    };
    assert_eq!(searched(backslash), searched(raw));
}

// ── Lines ended with CR LF ───────────────────────────────────────────────────────

/// A text whose lines end with CR LF reads as the document library reads it: the line
/// ending is one soft break, and a backslash before it one hard break. The carriage
/// return used to be read as a character of the line, so a soft break gave two spaces
/// and a hard break was lost.
#[test]
fn crlf_prose_reads_as_the_document_library_reads_it() {
    let shown = |djot: &str| {
        crate::convert::djot_plain_text(djot)
            .expect("plain")
            .0
            .trim_end()
            .to_string()
    };
    for (djot, text_read) in [
        ("a\r\nb", "a b"),
        ("a\\\r\nb", "a\u{2028}b"),
        // The backslash is itself escaped: a literal one, then a soft break.
        ("a\\\\\r\nb", "a\\ b"),
        ("one\r\ntwo\r\nthree", "one two three"),
        ("one\\\r\ntwo\\\r\nthree", "one\u{2028}two\u{2028}three"),
        // A blank before the carriage return is kept, as the document library keeps it.
        ("a \r\n b", "a  b"),
    ] {
        let blocks = read_blocks(djot).expect("read");
        assert_eq!(blocks, vec![para(vec![text(text_read)])], "{djot:?}");
        assert_eq!(
            shown(djot),
            text_read,
            "{djot:?}: the document library's reading"
        );
        // Handed back unchanged, the row keeps its bytes, carriage returns included.
        assert_eq!(write_blocks(djot, &blocks).expect("write"), djot);
    }
    // Inside a style, and between blocks.
    assert_eq!(
        read_blocks("*a\r\nb*").expect("read"),
        vec![para(vec![styled("a b", |s| s.bold = true)])]
    );
    assert_eq!(
        read_blocks("{_a\\\r\nb_}").expect("read"),
        vec![para(vec![
            styled("a", |s| s.italic = true),
            text("\u{2028}"),
            styled("b", |s| s.italic = true),
        ])]
    );
    let stored = "First.\r\n\r\nSecond, line one\\\r\nline two.\r\n\r\n- a\r\n- b\r\n";
    let mut blocks = read_blocks(stored).expect("read");
    assert_eq!(blocks.len(), 3);
    assert_eq!(
        blocks[1],
        para(vec![text("Second, line one\u{2028}line two.")])
    );
    assert_eq!(source_of(&blocks[2]), "- a\r\n- b");
    assert_eq!(write_blocks(stored, &blocks).expect("write"), stored);
    // One block edited: the others keep their bytes.
    blocks[0] = para(vec![text("First, reworded.")]);
    assert_eq!(
        write_blocks(stored, &blocks).expect("write"),
        stored.replacen("First.", "First, reworded.", 1)
    );
}

// ── Text right after a code span ─────────────────────────────────────────────────

/// Text that opens with a backtick or a backslash right after a code span is written,
/// and reads back as it was handed. It used to be refused: beside the span's closing
/// fence the backtick lengthened the fence and the backslash escaped nothing.
#[test]
fn text_opening_with_a_backtick_after_a_code_span_is_written() {
    let code = |source: &str| ProseRun::Atom {
        source: source.to_string(),
        display: source.trim_matches('`').to_string(),
    };
    for runs in [
        vec![code("`c`"), text("`d")],
        vec![code("`c`"), text("``")],
        vec![text("a "), code("`c`"), text("`")],
        vec![code("`c`"), text("\\d")],
        vec![code("`c`"), text("\\`")],
        vec![code("`c`"), code("`d`")],
        vec![code("``c`d``"), text("`e` f")],
        vec![code("`c`"), styled("`d", |s| s.bold = true)],
        vec![code("`c`"), text("`d\u{2028}`e")],
    ] {
        for block in [
            para(runs.clone()),
            ProseBlock::Heading {
                level: 2,
                runs: runs.clone(),
            },
        ] {
            let djot = write_blocks("", std::slice::from_ref(&block))
                .unwrap_or_else(|e| panic!("{block:?} is refused: {e}"));
            assert_eq!(read_blocks(&djot).expect("read"), vec![block], "{djot:?}");
        }
    }
    // The separator is written only where it is needed.
    assert_eq!(
        write_blocks("", &[para(vec![code("`c`"), text(" d")])]).expect("write"),
        "`c` d"
    );
    assert_eq!(
        write_blocks("", &[para(vec![code("`c`"), text("`d")])]).expect("write"),
        "`c`{}\\`d"
    );
    // A stored span that carries the separator reads as the span alone, and its block,
    // handed back unchanged, keeps its bytes.
    let stored = "`c`{} d";
    let blocks = read_blocks(stored).expect("read");
    assert_eq!(blocks, vec![para(vec![code("`c`"), text(" d")])]);
    assert_eq!(write_blocks(stored, &blocks).expect("write"), stored);
    // A span with attributes of its own is kept whole.
    let stored = "`c`{.x} d";
    let blocks = read_blocks(stored).expect("read");
    assert_eq!(
        blocks,
        vec![para(vec![
            ProseRun::Atom {
                source: "`c`{.x}".to_string(),
                display: "c".to_string()
            },
            text(" d")
        ])]
    );
}

// ── Typed text is stored in NFC ──────────────────────────────────────────────────

/// The same words typed as letters with combining marks, and as the single characters
/// that exist for them.
const TYPED: &str = "Un e\u{301}te\u{301} a\u{300} Vie\u{323}\u{302}t Nam, \u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}.";
const STORED: &str = "Un \u{e9}t\u{e9} \u{e0} Vi\u{1ec7}t Nam, \u{d55c}\u{ae00}.";

#[test]
fn typed_text_is_written_in_nfc_whatever_form_it_is_sent_in() {
    for (block, djot) in [
        (para(vec![text(TYPED)]), STORED.to_string()),
        (
            ProseBlock::Heading {
                level: 2,
                runs: vec![text(TYPED)],
            },
            format!("## {STORED}"),
        ),
        (
            para(vec![
                text("Un "),
                styled("e\u{301}te\u{301}", |s| s.italic = true),
                text(" a\u{300} Paris"),
            ]),
            "Un {_\u{e9}t\u{e9}_} \u{e0} Paris".to_string(),
        ),
    ] {
        let written = write_blocks_reporting("", std::slice::from_ref(&block)).expect("write");
        assert_eq!(written.djot, djot);
        assert_eq!(written.normalised, 1);
        assert!(
            written.differs(),
            "the row is not, character for character, what was sent"
        );
    }
    // Text already in that form is stored as sent, and says nothing.
    let written = write_blocks_reporting("", &[para(vec![text(STORED)])]).expect("write");
    assert_eq!(written.djot, STORED);
    assert_eq!(written.normalised, 0);
    assert!(!written.differs());
}

/// Sent again in the form it was typed in, a text the row holds in NFC is the same text:
/// the row keeps every byte, whatever its own writing of the paragraph is.
#[test]
fn text_sent_decomposed_that_the_row_holds_composed_changes_nothing() {
    // The row's own spacing and its escapes are not what this writer would write.
    let stored = format!("First.\n\n\n{STORED}   \n\nLast\\.\n");
    let blocks = vec![
        para(vec![text("First.")]),
        para(vec![text(TYPED)]),
        para(vec![text("Last.")]),
    ];
    let written = write_blocks_reporting(&stored, &blocks).expect("write");
    assert_eq!(written.djot, stored, "byte for byte");
    assert_eq!(
        written.normalised, 1,
        "and the caller is told its text is in another form"
    );
    assert!(written.differs());
}

/// A row stored before this rule holds text as it was typed. Read and handed back
/// unchanged it keeps every byte; a paragraph of it that is edited is stored in NFC,
/// and the others still keep theirs.
#[test]
fn a_row_stored_decomposed_is_normalised_only_where_it_is_edited() {
    let stored = format!("{TYPED}\n\nSecond: e\u{301}te\u{301}.\n\nThird.\n");
    let mut blocks = read_blocks(&stored).expect("read");
    assert_eq!(blocks[0], para(vec![text(TYPED)]), "read as stored");
    let unchanged = write_blocks_reporting(&stored, &blocks).expect("write");
    assert_eq!(unchanged.djot, stored);
    assert_eq!(unchanged.normalised, 0);
    assert!(!unchanged.differs());

    blocks[1] = para(vec![text("Second, edited: e\u{301}te\u{301}.")]);
    let written = write_blocks_reporting(&stored, &blocks).expect("write");
    assert_eq!(
        written.djot,
        format!("{TYPED}\n\nSecond, edited: \u{e9}t\u{e9}.\n\nThird.\n")
    );
    assert_eq!(written.normalised, 1);
}

/// A new paragraph is typed text even when it says what a paragraph the row holds
/// decomposed says: it is stored composed, and only the paragraph that is the row's
/// own keeps its bytes. Any held block that compared equal used to excuse it.
#[test]
fn a_new_paragraph_like_one_stored_decomposed_is_stored_composed() {
    let stored = format!("{TYPED}\n\nSecond.\n");
    let mut blocks = read_blocks(&stored).expect("read");
    blocks.push(para(vec![text(TYPED)]));
    let written = write_blocks_reporting(&stored, &blocks).expect("write");
    assert_eq!(written.djot, format!("{TYPED}\n\nSecond.\n\n{STORED}"));
    assert_eq!(written.normalised, 1);
    assert!(written.differs());

    // Put before the one it is like: the row's own is still the one that is kept.
    let mut blocks = read_blocks(&stored).expect("read");
    blocks.insert(1, para(vec![text(TYPED)]));
    let written = write_blocks_reporting(&stored, &blocks).expect("write");
    assert_eq!(written.djot, format!("{TYPED}\n\n{STORED}\n\nSecond.\n"));
    assert_eq!(written.normalised, 1);
}

/// What is not typed here keeps its bytes: an atom and a locked block are source the
/// caller was handed, and may hold what another spelling would change the meaning of.
#[test]
fn atoms_and_locked_blocks_keep_their_bytes_in_any_form() {
    let code = "`e\u{301}`";
    let link = "[e\u{301}te\u{301}](https://example.org/e\u{301}te\u{301})";
    let fence = "```\ne\u{301} == \u{e9}\n```";
    let list = "- e\u{301}te\u{301}\n- hiver";
    let stored = format!("Du code {code} et un lien {link}.\n\n{fence}\n\n{list}\n");
    let blocks = read_blocks(&stored).expect("read");
    assert_eq!(source_of(&blocks[1]), fence);
    assert_eq!(source_of(&blocks[2]), list);
    // Handed back unchanged: nothing is touched.
    assert_eq!(write_blocks(&stored, &blocks).expect("write"), stored);

    // The paragraph edited, its text typed decomposed: the text is composed, the atoms
    // in it are not, and the locked blocks keep their bytes.
    let ProseBlock::Paragraph(runs) = &blocks[0] else {
        panic!("a paragraph")
    };
    let mut runs = runs.clone();
    runs[0] = text("Du code typé, e\u{301}crit ");
    let mut edited = blocks.clone();
    edited[0] = para(runs);
    let written = write_blocks_reporting(&stored, &edited).expect("write");
    assert_eq!(
        written.djot,
        format!("Du code typ\u{e9}, \u{e9}crit {code} et un lien {link}.\n\n{fence}\n\n{list}\n")
    );
    // A locked block sent anew, in another place, is written as sent.
    let moved = vec![edited[2].clone(), edited[0].clone(), edited[1].clone()];
    let written = write_blocks(&stored, &moved).expect("write");
    assert!(written.starts_with(list), "{written:?}");
    assert!(written.contains(fence));
}

/// A character that is not another one typed differently is stored as sent: an
/// old-form ideograph, the ohm sign, an en quad, a Greek accent standing alone. Only
/// a sequence beside it is composed (`skribisto_model::text_form`).
#[test]
fn a_character_that_is_no_other_typed_differently_is_stored_as_sent() {
    for sent in [
        "\u{fa19}\u{7530}",
        "\u{2126} \u{212b} \u{212a}",
        "a\u{37e}",
        "\u{1fef}x\u{1fef}",
        "x \u{2000} y",
        "\u{f9dc}",
        "\u{958}",
    ] {
        let block = para(vec![text(sent)]);
        let written = write_blocks_reporting("", std::slice::from_ref(&block)).expect("write");
        assert_eq!(written.djot, sent);
        assert_eq!(written.normalised, 0, "{sent:?}");
        assert_eq!(read_blocks(&written.djot).expect("read"), vec![block]);
    }
    let block = para(vec![text("caf\u{e9} \u{fa1b} cafe\u{301}")]);
    let written = write_blocks_reporting("", std::slice::from_ref(&block)).expect("write");
    assert_eq!(written.djot, "caf\u{e9} \u{fa1b} caf\u{e9}");
    assert_eq!(written.normalised, 1);
}
