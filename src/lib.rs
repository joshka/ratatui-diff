//! A diff widget for Ratatui.
//!
//! It shows Git patches or two versions of a text in unified or split view, with line numbers, word
//! highlights, folding, search, and selection. Your application sets up the terminal, handles keys,
//! and supplies the text.
//!
//! Install it with `cargo add ratatui ratatui-diff`. It works with Ratatui 0.30 and needs Rust 1.98
//! or later. The widget itself depends only on `ratatui-core` 0.1, so it works with any Ratatui
//! backend.
//!
//! # Render in a Ratatui application
//!
//! Create a [`DiffDocument`] once. Keep a [`DiffState`] between frames, because it holds the scroll
//! position and cached layout. Build a [`Diff`] each time you draw, and set its display options
//! there:
//!
//! ```no_run
//! use ratatui_diff::{Diff, DiffDocument, DiffState, ViewMode};
//!
//! let document = DiffDocument::from_text("hello world\n", "hello Rust\n");
//! let mut state = DiffState::new();
//! ratatui::run(|terminal| {
//!     terminal.draw(|frame| {
//!         let diff = Diff::new(&document).mode(ViewMode::Split);
//!         frame.render_stateful_widget(&diff, frame.area(), &mut state);
//!     })?;
//!     // Call from your PageDown handler, then redraw.
//!     state.scroll_pages(1);
//!     Ok::<(), std::io::Error>(())
//! })?;
//! # Ok::<(), std::io::Error>(())
//! ```
//!
//! [`ratatui::run`] sets up a Crossterm terminal and restores it when the closure returns. For a
//! complete program with key bindings and an event loop, see the [interactive viewer].
//!
//! [`ratatui::run`]: https://docs.rs/ratatui/latest/ratatui/fn.run.html
//! [interactive viewer]: https://github.com/joshka/ratatui-diff/blob/main/examples/viewer.rs
//!
//! # Choose an input
//!
//! - [`DiffDocument::from_text`] compares two strings and keeps three lines of context.
//! - [`DiffDocument::compare`] does the same with the number of context lines you choose.
//! - [`DiffDocument::parse`] reads a unified diff or a Git patch with any number of files. Errors
//!   include the byte offset when it is known.
//! - [`DiffDocument::new`] takes files, hunks, lines, and highlights you built yourself, and checks
//!   them.
//!
//! ```
//! use ratatui_diff::DiffDocument;
//!
//! let patch = "--- a/greeting\n+++ b/greeting\n@@ -1 +1 @@\n-hello world\n+hello Rust\n";
//! let document = DiffDocument::parse(patch)?;
//! assert_eq!(document.files().len(), 1);
//! # Ok::<(), ratatui_diff::DiffError>(())
//! ```
//!
//! A patch can show only the lines it contains. Binary files appear as a one-line summary. Context
//! diffs (`diff -c`) and combined merge diffs are rejected. Differences in CRLF line endings and
//! final newlines are kept, and control characters are shown as visible text.
//!
//! # Configure appearance
//!
//! By default you get unified view in the dark theme, with line numbers, word highlights, and tab
//! stops every four cells. Wrapping and whitespace markers are off. You can change any style in a
//! [`DiffTheme`].
//!
//! ```
//! use ratatui_diff::{Diff, DiffDocument, DiffTheme, ViewMode};
//!
//! let document = DiffDocument::from_text("old\n", "new\n");
//! let diff = Diff::new(&document)
//!     .mode(ViewMode::Split)
//!     .theme(DiffTheme::light())
//!     .wrap(true)
//!     .whitespace(true)
//!     .tab_width(4);
//! ```
//!
//! Split view lines up similar old and new lines and leaves blank rows where one side has nothing
//! to show. In a very large change, lines are paired in order instead. When wrapping is off, both
//! panes scroll sideways together. To color whole lines without marking the changed words, turn off
//! [`Diff::word_highlights`].
//!
//! [`Diff::inline_changes`] shows an edited line once in unified view, with removed words beside
//! their replacements, like jj's `:color-words` diffs. To use it with jj, parse the output of
//! `jj diff --git`, because `:color-words` output can't be parsed.
//!
//! # Syntax colors (optional)
//!
//! The `syntax` feature adds bundled Syntect grammars and two-face themes. Choose a language and a
//! theme, prepare the colors before you draw, then pass them to each [`Diff`].
//!
//! `syntax` needs a C compiler to build. `syntax-fancy` has the same API and doesn't need one, but
//! it is slower and leaves out a few languages, such as PowerShell.
//!
//! ```
//! # #[cfg(any(feature = "syntax", feature = "syntax-fancy"))]
//! # {
//! use ratatui_diff::{
//!     Diff, DiffDocument, DiffTheme, FileSyntax, SyntaxHighlighter, SyntaxSource,
//! };
//!
//! let old = "fn retry() { let timeout = 500; }\n";
//! let new = "fn retry() { let timeout = 1500; }\n";
//! let document = DiffDocument::from_text(old, new);
//! let theme = DiffTheme::aardvark_ink();
//! let highlighter = SyntaxHighlighter::bundled("Coldark-Dark")?.contrast_with(theme)?;
//! let styles = highlighter.prepare(
//!     &document,
//!     &[FileSyntax {
//!         file: 0,
//!         language: "rs",
//!         source: SyntaxSource::Full { old, new },
//!     }],
//! )?;
//! let diff = Diff::new(&document).theme(theme).syntax_styles(&styles)?;
//! # }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! Pass the complete files with `SyntaxSource::Full` when you have them. If you have only a patch,
//! use `SyntaxSource::Retained`. Its colors can be wrong when a hunk starts inside a comment or
//! string.
//!
//! `contrast_with` adjusts syntax colors that are hard to read on the diff's backgrounds. Leave it
//! out to keep the theme's own colors. Word highlights, search matches, and selections draw on top.
//!
//! Preparing colors for a large file can be slow, so do it on a worker thread. There are limits on
//! input size, but none on how long matching takes. You can drop the source text afterward.
//! Changing the colors keeps the scroll position, search, and selection, but a new document needs
//! its colors prepared again.
//!
//! If you distribute an application with either feature, include the license notices from
//! `SyntaxHighlighter::acknowledgements`.
//!
//! # Navigate
//!
//! Draw once before you scroll by page or look up a source line, because [`DiffState`] learns the
//! viewport size and row positions when it renders. Scrolling counts the rows on screen, including
//! headers and the extra rows of wrapped lines. A source position is a file, the old or new side,
//! and a line number starting at 1.
//!
//! - Lines, pages, half pages: [`scroll_lines`](DiffState::scroll_lines),
//!   [`scroll_pages`](DiffState::scroll_pages),
//!   [`scroll_half_pages`](DiffState::scroll_half_pages).
//! - Sideways, in cells: [`scroll_horizontal`](DiffState::scroll_horizontal).
//! - Start and end: [`start`](DiffState::start), [`end`](DiffState::end).
//! - Hunks and files: [`next_hunk`](DiffState::next_hunk),
//!   [`previous_hunk`](DiffState::previous_hunk), [`next_file`](DiffState::next_file),
//!   [`previous_file`](DiffState::previous_file).
//! - Source positions: [`scroll_to_source`](DiffState::scroll_to_source),
//!   [`source_at`](DiffState::source_at).
//!
//! ```
//! use ratatui::buffer::Buffer;
//! use ratatui::layout::Rect;
//! use ratatui::widgets::StatefulWidget;
//! use ratatui_diff::{Diff, DiffDocument, DiffState, Side, SourcePosition};
//!
//! let document = DiffDocument::from_text("before\n", "after\n");
//! let area = Rect::new(0, 0, 80, 3);
//! let mut buffer = Buffer::empty(area);
//! let mut state = DiffState::new();
//! let diff = Diff::new(&document);
//! diff.render(area, &mut buffer, &mut state);
//! assert!(state.scroll_to_source(SourcePosition {
//!     file: 0,
//!     side: Side::New,
//!     line: 1
//! }));
//! ```
//!
//! Resizing or switching views keeps the row at the top of the screen, or the nearest source line,
//! in view. If you have just asked to reveal a selection or jumped to a search match, that stays in
//! view instead. Drawing a different document goes back to the start. Changing the theme or word
//! highlights doesn't move anything. If two panes scroll separately, give each its own state, even
//! when they show the same document.
//!
//! # Fold files and unchanged lines
//!
//! [`Diff::context_lines`] folds long runs of unchanged lines, and
//! [`DiffState::set_context_expanded`] opens or closes one. To collapse a whole file, get its
//! handle from [`DiffDocument::file_fold`]. That works before the first draw, so you can restore
//! saved folds.
//!
//! [`Diff::sticky_file_headers`] keeps the current file's header at the top while you scroll.
//! [`Diff::show_stats`] adds a row with the total lines added and removed.
//!
//! ```
//! use ratatui_diff::{Diff, DiffDocument, DiffState};
//!
//! let old: String = (1..=20).map(|n| format!("line {n}\n")).collect();
//! let new = old.replace("line 10\n", "line ten\n");
//! let document = DiffDocument::compare(&old, &new, usize::MAX);
//! let mut state = DiffState::new();
//! let file = document.file_fold(0).unwrap();
//! assert!(state.set_file_expanded(&file, false));
//! let diff = Diff::new(&document)
//!     .context_lines(Some(3))
//!     .sticky_file_headers(true)
//!     .show_stats(true);
//! ```
//!
//! Search and selection still include folded lines, and jumping to a match inside a fold opens it.
//!
//! To handle the mouse, call [`DiffState::hit_test`] with a cell's position. The [`HitTest`] it
//! returns says what is there: a source character, a line number, a fold summary, or a file header.
//! To fold a file when its header is clicked, pass the header's handle to
//! [`DiffState::set_file_expanded`].
//!
//! # Select and copy
//!
//! Start a selection with [`DiffState::set_selection`], then extend it from your key bindings with
//! [`SelectionMotion`]. For the mouse, turn the [`SourceRange`] of a hit into one end of a
//! selection with [`start_boundary`](SourceRange::start_boundary) or
//! [`end_boundary`](SourceRange::end_boundary). A selection stays within one side of one file. It is
//! kept when you resize or change views, and cleared when you draw a different document.
//!
//! [`selected_text`](DiffState::selected_text) returns the original text for your application to copy,
//! including tabs, control characters, and line endings. Line numbers, padding, and whitespace
//! markers are left out. A selection can't end inside a character or cross lines missing from a
//! patch. Set its style with [`Diff::selection_style`].
//!
//! # Search
//!
//! Set the query from your event handler, then move between matches. Search is case-sensitive and
//! matches literal text. Lines missing from a patch, file headers, and metadata aren't searched.
//! Pass `Some(Side::Old)` or `Some(Side::New)` to search one side. When you search both, an
//! unchanged line counts once. After the last match, search returns to the first. An empty query
//! clears the search.
//!
//! ```
//! use ratatui_diff::{DiffDocument, DiffState};
//!
//! let document = DiffDocument::from_text("timeout: 500\n", "timeout: 1500\n");
//! let mut state = DiffState::new();
//! state.set_search(&document, "timeout", None);
//! assert_eq!(state.search_matches().len(), 2);
//! assert!(state.next_match());
//! assert_eq!(state.active_match(), Some(0));
//! // Render the widget to reveal the selected occurrence.
//! assert!(state.previous_match());
//! assert_eq!(state.active_match(), Some(1));
//! ```
//!
//! Matches are kept when you wrap, resize, or change views. The current match is shown in reverse
//! video in every built-in theme. Changing the query or side searches the whole document right away
//! and clears the current match. Setting the same query again keeps it. Drawing a different
//! document clears the search, so set the query again if you want to keep it.
//!
//! # Large documents
//!
//! Comparing text blocks the current thread, so prepare large documents on a worker thread. After
//! that, each frame draws only the visible rows. The first draw and each resize can still process
//! the whole document. Very large changes are colored by line, without word highlights.
//!
//! # Compatibility
//!
//! The API may change between minor releases until 1.0.
#![cfg_attr(docsrs, feature(doc_cfg))]

mod compare;
mod model;
mod parse;
mod search;
mod selection;
#[cfg(any(feature = "syntax", feature = "syntax-fancy"))]
mod syntax;
mod theme;
mod widget;

pub use model::{DiffDocument, DiffError, DiffFile, DiffLine, Hunk, LineKind, Side};
pub use selection::{SelectionMotion, SourceBoundary, SourceSelection};
#[cfg(any(feature = "syntax", feature = "syntax-fancy"))]
pub use syntax::{
    ContrastSurface, FileSyntax, SyntaxError, SyntaxHighlighter, SyntaxLimit, SyntaxLimits,
    SyntaxSource, SyntaxStyles,
};
pub use theme::DiffTheme;
pub use widget::{
    ContextFold, Diff, DiffState, FileFold, HitTest, SourcePosition, SourceRange, ViewMode,
};
