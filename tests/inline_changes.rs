//! Combined unified lines keep the identity of both source lines.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use ratatui::widgets::StatefulWidget;
use ratatui_diff::{
    Diff, DiffDocument, DiffFile, DiffLine, DiffState, DiffTheme, HitTest, Hunk, LineKind, Side,
    SourcePosition, SourceSelection, ViewMode,
};

fn paint(widget: &Diff<'_>, state: &mut DiffState, width: u16, height: u16) -> Buffer {
    let area = Rect::new(0, 0, width, height);
    let mut buffer = Buffer::empty(area);
    widget.render(area, &mut buffer, state);
    buffer
}

fn text(buffer: &Buffer, y: u16) -> String {
    let line: String = (0..buffer.area.width)
        .map(|x| buffer[(x, y)].symbol())
        .collect();
    line.trim_end().to_owned()
}

/// Displayed source rows without line numbers, so each starts with its change marker.
fn rows(document: &DiffDocument) -> Vec<String> {
    let widget = Diff::new(document).inline_changes(true).line_numbers(false);
    let mut state = DiffState::new();
    let buffer = paint(&widget, &mut state, 100, 30);
    (1..state.row_count() as u16)
        .map(|y| text(&buffer, y))
        .collect()
}

fn compared(old: &str, new: &str) -> Vec<String> {
    rows(&DiffDocument::from_text(old, new))
}

/// The same change as jj 0.48's `:color-words` output, which combines the same lines.
#[test]
fn matches_the_lines_jj_combines() {
    let patch = include_str!("../examples/fixtures/jj.patch");
    let rows = rows(&DiffDocument::parse(patch).unwrap());
    let changed: Vec<_> = rows
        .iter()
        .filter(|row| row.starts_with(['~', '-', '+']))
        .map(String::as_str)
        .collect();
    assert_eq!(
        changed,
        [
            "~    pub id: u32u64,",
            "~pub fn next(queue: &mut VecDeque<Job>, limit: usize) -> Option<Job> {",
            "~    let job = queue.pop_front()?;",
            "~    printlntracing::debug!(%job.id, \"next job\");",
            "~    Some(job)",
            "-    while let Some(job) = next(queue) {",
            "+    for job in queue.drain(..) {",
        ]
    );
}

#[test]
fn unrelated_and_one_sided_lines_stay_separate() {
    assert_eq!(compared("alpha\n", "omega\n"), ["-alpha", "+omega"]);
    assert_eq!(compared("  a\n", "  b\n"), ["-  a", "+  b"]);
    assert_eq!(compared("a\nb\n", "a\n"), [" a", "-b"]);
    // Three switches between removed and added words combine; four don't.
    assert_eq!(compared("a = x;\n", "b = xy;\n"), ["-a = x;", "+b = xy;"]);
    assert_eq!(compared("a = f(x, y)\n", "b = f(y)\n"), ["~ab = f(x, y)"]);
}

#[test]
fn separate_lines_keep_deletions_first_between_combined_lines() {
    let rows = compared(
        "let one = 1;\nqqqq\nwwww\nlet two = 2;\n",
        "let one = 10;\nzzzz\nkkkk\nlet two = 20;\n",
    );
    assert_eq!(
        rows,
        [
            "~let one = 110;",
            "-qqqq",
            "-wwww",
            "+zzzz",
            "+kkkk",
            "~let two = 220;"
        ]
    );
}

#[test]
fn deeper_indentation_shows_only_added_columns() {
    let document = DiffDocument::from_text("  call();\n", "    call();\n");
    let widget = Diff::new(&document)
        .inline_changes(true)
        .line_numbers(false);
    let buffer = paint(&widget, &mut DiffState::new(), 30, 2);
    assert_eq!(text(&buffer, 1), "~    call();");
    let highlighted: Vec<_> = (0..12)
        .filter(|&x| buffer[(x, 1)].bg == Color::DarkGray)
        .collect();
    assert_eq!(highlighted, [3, 4]);
}

#[test]
fn final_newlines_and_supplied_highlights_stay_separate() {
    assert_eq!(compared("let a = 1", "let a = 2\n").len(), 2);
    assert_eq!(compared("let a = 1", "let a = 2"), ["~let a = 12 ⏎"]);

    let mut old = DiffLine::new(LineKind::Delete, Some(1), None, "let a = 1;\n");
    old.highlights = Some(vec![0..3, 4..5]);
    let new = DiffLine::new(LineKind::Insert, None, Some(1), "let a = 2;\n");
    let document = DiffDocument::new(vec![DiffFile {
        old_path: Some("a".into()),
        new_path: Some("a".into()),
        metadata: vec![],
        binary: false,
        hunks: vec![Hunk {
            old: 1..2,
            new: 1..2,
            heading: None,
            lines: vec![old, new],
        }],
    }])
    .unwrap();
    assert_eq!(rows(&document), ["-let a = 1;", "+let a = 2;"]);
}

#[test]
fn split_view_and_the_default_are_unchanged() {
    let document = DiffDocument::from_text("let a = 1;\n", "let a = 2;\n");
    for mode in [ViewMode::Unified, ViewMode::Split] {
        let plain = Diff::new(&document).mode(mode);
        let before = paint(&plain, &mut DiffState::new(), 80, 6);
        let off = plain.inline_changes(mode == ViewMode::Split);
        assert_eq!(before, paint(&off, &mut DiffState::new(), 80, 6));
    }
}

#[test]
fn styles_separate_sides_in_the_gutter_and_the_words() {
    let document = DiffDocument::from_text("let a = 1;\n", "let a = 2;\n");
    let widget = Diff::new(&document).inline_changes(true);
    let buffer = paint(&widget, &mut DiffState::new(), 40, 2);
    assert_eq!(text(&buffer, 1), " 1 1 ~ │ let a = 12;");
    assert_eq!(buffer[(1, 1)].fg, Color::Red);
    assert_eq!(buffer[(3, 1)].fg, Color::Green);
    assert_eq!(buffer[(17, 1)].fg, Color::Red);
    assert_eq!(buffer[(18, 1)].fg, Color::Green);
    assert!(!buffer[(17, 1)].modifier.contains(Modifier::CROSSED_OUT));

    let mono = widget.theme(DiffTheme::monochrome());
    let buffer = paint(&mono, &mut DiffState::new(), 40, 2);
    assert!(buffer[(17, 1)].modifier.contains(Modifier::CROSSED_OUT));
    assert!(!buffer[(18, 1)].modifier.contains(Modifier::CROSSED_OUT));
    // Without word highlights the colors still tell the sides apart.
    let plain = widget.word_highlights(false);
    let buffer = paint(&plain, &mut DiffState::new(), 40, 2);
    assert_eq!(buffer[(17, 1)].fg, Color::Red);
    assert_eq!(buffer[(17, 1)].bg, Color::Reset);
}

#[test]
fn hits_map_each_side_to_its_own_bytes() {
    let document = DiffDocument::from_text("let id: 界 = 7;\n", "let id: u64 = 7;\n");
    let widget = Diff::new(&document)
        .inline_changes(true)
        .line_numbers(false);
    let mut state = DiffState::new();
    let buffer = paint(&widget, &mut state, 40, 2);
    assert_eq!(text(&buffer, 1), "~let id: 界 u64 = 7;");
    let hit = |x| match state.hit_test(x, 1) {
        Some(HitTest::Source { old, new }) => (old.map(|r| r.bytes), new.map(|r| r.bytes)),
        other => panic!("unexpected {other:?}"),
    };
    assert_eq!(hit(1), (Some(0..1), Some(0..1)));
    assert_eq!(hit(9), (Some(8..11), None));
    assert_eq!(hit(10), (Some(8..11), None));
    assert_eq!(hit(11), (None, Some(8..9)));
    assert_eq!(hit(17), (Some(14..15), Some(14..15)));

    // Text after a change of length has different bytes on each side.
    let document = DiffDocument::from_text("f(a);\n", "f(long);\n");
    let widget = Diff::new(&document)
        .inline_changes(true)
        .line_numbers(false);
    let mut state = DiffState::new();
    paint(&widget, &mut state, 40, 2);
    let Some(HitTest::Source {
        old: Some(old),
        new: Some(new),
    }) = state.hit_test(8, 1)
    else {
        panic!("shared text has both sides");
    };
    assert_eq!((old.bytes, new.bytes), (3..4, 6..7));
    for side in [Side::Old, Side::New] {
        assert_eq!(state.source_at(1, side).unwrap().line, 1);
    }
}

#[test]
fn selection_and_search_paint_only_their_side() {
    let document = DiffDocument::from_text("f(alpha);\n", "f(alphabet);\n");
    let widget = Diff::new(&document)
        .inline_changes(true)
        .line_numbers(false);
    let mut state = DiffState::new();
    // "~f(alphaalphabet);"
    paint(&widget, &mut state, 40, 2);
    let Some(HitTest::Source { old: Some(end), .. }) = state.hit_test(16, 1) else {
        panic!("shared closing parenthesis");
    };
    let Some(HitTest::Source {
        old: Some(start), ..
    }) = state.hit_test(2, 1)
    else {
        panic!("shared opening parenthesis");
    };
    assert!(state.set_selection(
        &document,
        SourceSelection {
            anchor: start.start_boundary(),
            focus: end.end_boundary(),
        }
    ));
    assert_eq!(state.selected_text(&document).as_deref(), Some("(alpha)"));
    let marked = |buffer: &Buffer, modifier| -> String {
        (0..40)
            .filter(|&x| buffer[(x, 1)].modifier.contains(modifier))
            .map(|x| buffer[(x, 1)].symbol())
            .collect()
    };
    let buffer = paint(&widget, &mut state, 40, 2);
    assert_eq!(marked(&buffer, Modifier::REVERSED), "(alpha)");

    state.clear_selection();
    state.set_search(&document, "alpha)", None);
    assert!(state.next_match());
    let buffer = paint(&widget, &mut state, 40, 2);
    assert_eq!(marked(&buffer, Modifier::REVERSED), "alpha)");
    state.set_search(&document, "alphab", None);
    let buffer = paint(&widget, &mut state, 40, 2);
    assert_eq!(marked(&buffer, Modifier::UNDERLINED), "alphab");
}

#[test]
fn reveal_finds_the_match_on_its_own_side_when_wrapped_or_scrolled() {
    let tail = "x".repeat(60);
    let old = format!("f(alpha, {tail}, end);\n");
    let new = format!("f(beta, {tail}, end);\n");
    let document = DiffDocument::from_text(&old, &new);
    for wrap in [true, false] {
        for side in [Side::Old, Side::New] {
            let widget = Diff::new(&document)
                .inline_changes(true)
                .line_numbers(false)
                .wrap(wrap);
            let mut state = DiffState::new();
            state.set_search(&document, "end", Some(side));
            assert!(state.next_match());
            let buffer = paint(&widget, &mut state, 20, 1);
            let shown: String = (0..20)
                .filter(|&x| buffer[(x, 0)].modifier.contains(Modifier::REVERSED))
                .map(|x| buffer[(x, 0)].symbol())
                .collect();
            assert!(shown.starts_with('e'), "{wrap} {side:?} {shown:?}");
        }
    }
}

#[test]
fn toggling_keeps_the_source_line_at_the_top() {
    let old: String = (0..40).map(|n| format!("let v{n} = {n};\n")).collect();
    let new = old.replace(" = ", " = 1 + ");
    let document = DiffDocument::from_text(&old, &new);
    let mut state = DiffState::new();
    let widget = Diff::new(&document);
    paint(&widget, &mut state, 60, 10);
    let position = SourcePosition {
        file: 0,
        side: Side::Old,
        line: 20,
    };
    assert!(state.scroll_to_source(position));
    paint(&widget.inline_changes(true), &mut state, 60, 10);
    assert_eq!(state.source_at(state.offset(), Side::Old), Some(position));
    assert_eq!(state.source_at(state.offset(), Side::New).unwrap().line, 20);
    assert_eq!(state.row_count(), 41);
    paint(&widget, &mut state, 60, 10);
    assert_eq!(state.source_at(state.offset(), Side::Old), Some(position));
}

#[test]
fn combined_lines_never_split_a_grapheme() {
    // The mark after the dot belongs to the dot's grapheme, but words end between them.
    let document = DiffDocument::from_text("aa.\u{301}bb cc\n", "aa.\u{302}bb cc\n");
    let widget = Diff::new(&document).inline_changes(true);
    let mut state = DiffState::new();
    paint(&widget, &mut state, 40, 4);
    for y in 1..4 {
        for x in 0..40 {
            if let Some(HitTest::Source { old, new }) = state.hit_test(x, y) {
                for range in [old, new].into_iter().flatten() {
                    let selection = SourceSelection {
                        anchor: range.start_boundary(),
                        focus: range.end_boundary(),
                    };
                    assert!(DiffState::new().set_selection(&document, selection));
                }
            }
        }
    }
}
