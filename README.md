# ratatui-diff

<!-- rumdl-disable MD013 -->
<!-- cargo-rdme start -->

A navigable unified and split diff widget for Ratatui.

Display text comparisons or Git patches with line numbers, word highlights, and keyboard-driven
navigation. Your application supplies terminal setup, key bindings, and input data. Rendering
depends only on `ratatui-core`.

Add it beside Ratatui 0.30, which re-exports the `ratatui-core` 0.1 types this crate uses, with
`cargo add ratatui ratatui-diff`. The minimum supported Rust version is 1.98.

## Render in a Ratatui application

Prepare a [`DiffDocument`](https://docs.rs/ratatui-diff/latest/ratatui_diff/model/struct.DiffDocument.html) once and keep a [`DiffState`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html) between frames to retain the viewport
and cached layout. Build a [`Diff`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.Diff.html) in the draw closure to select presentation options:

```rust
use ratatui_diff::{Diff, DiffDocument, DiffState, ViewMode};

let document = DiffDocument::from_text("hello world\n", "hello Rust\n");
let mut state = DiffState::new();
ratatui::run(|terminal| {
    terminal.draw(|frame| {
        let diff = Diff::new(&document).mode(ViewMode::Split);
        frame.render_stateful_widget(&diff, frame.area(), &mut state);
    })?;
    // Call from your PageDown handler, then redraw.
    state.scroll_pages(1);
    Ok::<(), std::io::Error>(())
})?;
```

[`ratatui::run`] sets up a Crossterm terminal and restores it when the closure returns. The draw
closure works with any Ratatui backend. The [interactive viewer] includes key bindings and an
event loop.

[`ratatui::run`]: https://docs.rs/ratatui/latest/ratatui/fn.run.html
[interactive viewer]: https://github.com/joshka/ratatui-diff/blob/main/examples/viewer.rs

## Choose an input

- [`DiffDocument::from_text`](https://docs.rs/ratatui-diff/latest/ratatui_diff/model/struct.DiffDocument.html#method.from_text) compares old/new UTF-8 source with three context lines.
- [`DiffDocument::compare`](https://docs.rs/ratatui-diff/latest/ratatui_diff/model/struct.DiffDocument.html#method.compare) selects the number of context lines when generating hunks.
- [`DiffDocument::parse`](https://docs.rs/ratatui-diff/latest/ratatui_diff/model/struct.DiffDocument.html#method.parse) reads unified or multi-file Git patches; errors include byte offsets
  when available.
- [`DiffDocument::new`](https://docs.rs/ratatui-diff/latest/ratatui_diff/model/struct.DiffDocument.html#method.new) validates caller-provided files, hunks, lines, and highlight ranges.

```rust
use ratatui_diff::DiffDocument;

let patch = "--- a/greeting\n+++ b/greeting\n@@ -1 +1 @@\n-hello world\n+hello Rust\n";
let document = DiffDocument::parse(patch)?;
assert_eq!(document.files().len(), 1);
```

A patch displays only its supplied changes and context. Binary changes appear as
summaries. Context and combined merge diffs are rejected. Source content retains CRLF and
final-newline differences; control characters are displayed as visible text.

## Configure appearance

The defaults are unified view, visible line numbers and word highlights, no wrapping or
whitespace markers, four-cell tab stops, and the dark theme. Split replacements use bounded
similarity anchors and pad unmatched lines; unanchored gaps and large runs pair in source order.
Each [`DiffTheme`](https://docs.rs/ratatui-diff/latest/ratatui_diff/theme/struct.DiffTheme.html) style can be customized independently.

```rust
use ratatui_diff::{Diff, DiffDocument, DiffTheme, ViewMode};

let document = DiffDocument::from_text("old\n", "new\n");
let diff = Diff::new(&document)
    .mode(ViewMode::Split)
    .theme(DiffTheme::light())
    .wrap(true)
    .whitespace(true)
    .tab_width(4);
```

Wrapped split rows use the taller side's height. Without wrapping, horizontal scrolling is
synchronized across panes. Graphemes are never split at viewport edges. Disable inline
highlights with [`Diff::word_highlights`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.Diff.html#method.word_highlights) when whole-line styling is sufficient.

[`Diff::inline_changes`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.Diff.html#method.inline_changes) shows an edited line once in unified view, with removed words beside
their replacements, as jj's `:color-words` diffs do. Parse `jj diff --git` output to use it with
jj; the `:color-words` text itself is not a patch.

## Syntax colors (optional)

Enable the non-default `syntax` feature to use bundled Syntect grammars and two-face themes.
Choose a language and theme; the adapter handles tokenization and source-byte mapping. Prepare
outside drawing, then borrow the result. Complete source establishes lexical state through
omitted lines; explicit `SyntaxSource::Retained` is best-effort when only patch text is
available.

`syntax` needs a C compiler to build. `syntax-fancy` has the same API without one, but is slower
and knows a few languages less, such as PowerShell.

```rust
use ratatui_diff::{
    Diff, DiffDocument, DiffTheme, FileSyntax, SyntaxHighlighter, SyntaxSource,
};

let old = "fn retry() { let timeout = 500; }\n";
let new = "fn retry() { let timeout = 1500; }\n";
let document = DiffDocument::from_text(old, new);
let theme = DiffTheme::aardvark_ink();
let highlighter = SyntaxHighlighter::bundled("Coldark-Dark")?.contrast_with(theme)?;
let styles = highlighter.prepare(
    &document,
    &[FileSyntax {
        file: 0,
        language: "rs",
        source: SyntaxSource::Full { old, new },
    }],
)?;
let diff = Diff::new(&document).theme(theme).syntax_styles(&styles)?;
```

`contrast_with` explicitly adjusts syntax foregrounds for the selected RGB diff backgrounds;
omit it to preserve bundled colors. Word/search/selection overlays remain later in composition.
Syntax results own no source references. Replacing them preserves navigation and interaction
state; a new document requires new preparation. Size limits bound accepted input and stored
spans, not regex time. Hosts can schedule preparation on a worker. Distributing applications
must include the bundled asset notices from `SyntaxHighlighter::acknowledgements`.

## Navigate and retain the viewport

Render once before page navigation or source mapping so [`DiffState`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html) has the viewport
dimensions and row positions. Scrolling counts displayed rows, including headers and wrapped
continuations. Source positions identify a file, an old or new side, and a one-based line
number.

- Lines, pages, half pages: [`scroll_lines`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.scroll_lines),
  [`scroll_pages`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.scroll_pages),
  [`scroll_half_pages`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.scroll_half_pages).
- Horizontal cells: [`scroll_horizontal`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.scroll_horizontal).
- Start/end: [`start`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.start), [`end`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.end).
- Hunk/file boundaries: [`next_hunk`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.next_hunk),
  [`previous_hunk`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.previous_hunk), [`next_file`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.next_file),
  [`previous_file`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.previous_file).
- Source positions: [`scroll_to_source`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.scroll_to_source),
  [`source_at`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.source_at).

```rust
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::StatefulWidget;
use ratatui_diff::{Diff, DiffDocument, DiffState, Side, SourcePosition};

let document = DiffDocument::from_text("before\n", "after\n");
let area = Rect::new(0, 0, 80, 3);
let mut buffer = Buffer::empty(area);
let mut state = DiffState::new();
let diff = Diff::new(&document);
diff.render(area, &mut buffer, &mut state);
assert!(state.scroll_to_source(SourcePosition {
    file: 0,
    side: Side::New,
    line: 1
}));
```

Resizing or switching modes keeps the top row in view: a file title, a gap, or the nearest
available source line. A pending reveal takes precedence: a requested selection reveal first,
then the active search match, so the revealed target stays visible in the new layout. Replacing
the document resets navigation on the next render. Theme and word-highlight changes preserve
layout. Give each independently navigated pane its own state, even when both borrow the same
document.

## Fold, pin headers, and show totals

Large reviews stay readable when unchanged runs and whole files collapse. Fold retained context
with [`Diff::context_lines`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.Diff.html#method.context_lines) and expand it with [`DiffState::set_context_expanded`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.set_context_expanded). Collapse a
whole file with a handle from [`DiffDocument::file_fold`](https://docs.rs/ratatui-diff/latest/ratatui_diff/model/struct.DiffDocument.html#method.file_fold), including before the first render to
restore saved preferences. [`Diff::sticky_file_headers`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.Diff.html#method.sticky_file_headers) keeps the current file's header at the
top while scrolling, and [`Diff::show_stats`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.Diff.html#method.show_stats) reserves a row for insertion and deletion totals.

```rust
use ratatui_diff::{Diff, DiffDocument, DiffState};

let old: String = (1..=20).map(|n| format!("line {n}\n")).collect();
let new = old.replace("line 10\n", "line ten\n");
let document = DiffDocument::compare(&old, &new, usize::MAX);
let mut state = DiffState::new();
let file = document.file_fold(0).unwrap();
assert!(state.set_file_expanded(&file, false));
let diff = Diff::new(&document)
    .context_lines(Some(3))
    .sticky_file_headers(true)
    .show_stats(true);
```

Folding changes presentation, not source: search, selection, and extraction still see folded
lines, and revealing a match inside a fold opens it. For pointer input, [`DiffState::hit_test`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.hit_test)
maps a rendered cell to a [`HitTest`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/enum.HitTest.html) region: a source grapheme, a gutter, a fold summary, or a
file header. It reports the region only; to toggle a file on click, pass the header's handle to
[`DiffState::set_file_expanded`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.set_file_expanded) from your pointer handler.

## Select source for copying

Keep anchor and focus in [`DiffState::set_selection`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.set_selection), then extend focus with
[`SelectionMotion`](https://docs.rs/ratatui-diff/latest/ratatui_diff/selection/enum.SelectionMotion.html) from host key bindings. Pointer handlers can convert a hit [`SourceRange`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.SourceRange.html)
with [`start_boundary`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.SourceRange.html#method.start_boundary) and
[`end_boundary`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.SourceRange.html#method.end_boundary). Selection stays within one file and side, survives
resizing and view changes, and clears on document replacement.

[`selected_text`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.DiffState.html#method.selected_text) returns original source bytes for the host's
clipboard integration. It preserves tabs, controls, CRLF, and final-newline state; it excludes
gutters, wrapping, padding, and display notation. Invalid grapheme boundaries and missing patch
context are rejected. [`Diff::selection_style`](https://docs.rs/ratatui-diff/latest/ratatui_diff/widget/struct.Diff.html#method.selection_style) controls the overlay applied after word
highlights.

## Search available source

Update a case-sensitive literal query in your event handler, then navigate cached occurrences.
Both-side search counts shared context once. Restrict search with `Some(Side::Old)` or
`Some(Side::New)`; an empty query clears it. Matches follow document order and navigation wraps.
Omitted patch context, file headers, and metadata are not searched.

```rust
use ratatui_diff::{DiffDocument, DiffState};

let document = DiffDocument::from_text("timeout: 500\n", "timeout: 1500\n");
let mut state = DiffState::new();
state.set_search(&document, "timeout", None);
assert_eq!(state.search_matches().len(), 2);
assert!(state.next_match());
assert_eq!(state.active_match(), Some(0));
// Render the widget to reveal the selected occurrence.
assert!(state.previous_match());
assert_eq!(state.active_match(), Some(1));
```

Matches retain source byte ranges through wrapping, resizing, and mode changes. Search styles
compose over changed-word styles; the selected occurrence uses reverse video in every preset,
including monochrome. Query updates scan available source synchronously; frame rendering reuses
the results. Updating a query or side clears the active match, while identical updates preserve
it. Rendering a replacement document clears search; the host can then reapply its query.

## Large documents

Comparison is synchronous; prepare large documents outside the event loop. Rendering reuses the
comparison results and draws only visible rows, but first layout and resize can process the
whole document. Large replacements fall back to whole-line styling when they exceed the
word-comparison size limits.

## Compatibility

This pre-1.0 API may change between minor releases.

<!-- cargo-rdme end -->
<!-- rumdl-enable MD013 -->

## Views

Unified view keeps additions and deletions together, with changed words emphasized.

![Unified diff with line numbers and word highlights](https://github.com/joshka/ratatui-diff/releases/download/media-v1/unified.png)

Split view places old source on the left and new source on the right.

![Split diff with aligned old and new source](https://github.com/joshka/ratatui-diff/releases/download/media-v1/split.png)

[Whitespace markers](https://github.com/joshka/ratatui-diff/releases/download/media-v1/whitespace.png)
make spaces visible. The
[animated demo](https://github.com/joshka/ratatui-diff/releases/download/media-v1/viewer.gif) holds
each captioned view for five seconds.

## Development

The [user guide](https://www.joshka.net/ratatui-diff/) walks through inputs, appearance, and
interaction with screenshots. See [Contributing](CONTRIBUTING.md),
[architecture](docs/architecture.md), [dependency decisions](docs/dependencies.md), and
[deferred work](docs/roadmap.md). Run `just example` for the interactive viewer. See
[releasing](docs/releasing.md) for package and screenshot publication.

## License

Licensed under either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
