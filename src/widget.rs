//! Prepared source rows, width-dependent screen rows, and viewport navigation.
//!
//! [`Diff`] borrows immutable content; [`DiffState`] owns its cached geometry and offsets.
//! Preparation may traverse the document. Drawing uses the indexed visible rows.

use std::collections::HashSet;
use std::ops::Range;

use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_core::style::{Color, Modifier, Style};
use ratatui_core::widgets::StatefulWidget;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::compare::InlinePiece;
use crate::search::Search;
use crate::{DiffDocument, DiffLine, DiffTheme, LineKind, Side};

/// Diff presentation mode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    /// Original and modified lines in unified order, with both line-number columns. The default.
    #[default]
    Unified,

    /// Original source on the left and modified source on the right.
    ///
    /// Replacement lines use bounded similarity pairing; unmatched lines leave a blank opposite
    /// pane. Unanchored gaps and oversized runs pair in source order. Wrapped pairs use the taller
    /// side's height, and horizontal scrolling moves both panes.
    Split,
}

/// A numbered source location within a document.
///
/// Used by [`DiffState::source_at`] and [`DiffState::scroll_to_source`]. This value is not
/// validated on construction; a location can refer to a missing file or omitted patch context.
/// Positions order by file, then side (original first), then line, so hosts can key ordered maps
/// such as review comments by them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourcePosition {
    /// File index, starting at zero.
    pub file: usize,

    /// Original or modified source.
    pub side: Side,

    /// Source line number, starting at one.
    pub line: usize,
}

/// A half-open UTF-8 byte range within a source line, excluding its line ending.
///
/// Retain only with the document that produced it. Rendering never reconstructs omitted context.
/// Hit-testing returns whole graphemes; literal search may match part of a grapheme, and rendering
/// emphasizes every intersecting grapheme.
/// Public field construction is unchecked; hit-testing returns valid grapheme ranges.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceRange {
    /// File, side, and one-based line identity.
    pub position: SourcePosition,

    /// Source bytes; expanded tabs and escapes share their original grapheme range.
    pub bytes: Range<usize>,
}

/// A retained context range that can be expanded without fetching source.
///
/// Ranges are one-based and end-exclusive. Handles belong to the document and context radius
/// that produced them; state rejects stale handles. Both ranges contain the same number of lines.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContextFold {
    /// Zero-based file index.
    pub file: usize,
    /// Zero-based hunk index.
    pub hunk: usize,
    /// Hidden original source lines.
    pub old: Range<usize>,
    /// Hidden modified source lines.
    pub new: Range<usize>,
    document: u64,
    radius: usize,
}

impl ContextFold {
    /// Exact number of retained unchanged lines represented by this fold.
    pub fn line_count(&self) -> usize {
        self.old.len()
    }

    fn contains(&self, position: SourcePosition) -> bool {
        self.file == position.file
            && match position.side {
                Side::Old => self.old.contains(&position.line),
                Side::New => self.new.contains(&position.line),
            }
    }
}

/// A validated file identity used by whole-file expansion controls.
///
/// Obtain a handle from [`DiffState::file_folds`] after rendering, or from
/// [`DiffDocument::file_fold`] to restore expansion before the first frame. Handles retain their
/// document identity and remain valid through presentation changes and document clones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileFold {
    pub(crate) file: usize,
    pub(crate) document: u64,
}

impl FileFold {
    /// Zero-based index of the file within its document.
    pub fn file(&self) -> usize {
        self.file
    }
}

/// Cached file labels and supplied-line change counts; never recomputed in a steady frame.
#[derive(Debug)]
struct FileSummary {
    path: String,
    changes: String,
    added: usize,
    removed: usize,
}

impl FileSummary {
    fn new(file: &crate::DiffFile) -> Self {
        let path = match (&file.old_path, &file.new_path) {
            (Some(old), Some(new)) if old != new => format!("{old} → {new}"),
            (_, Some(path)) | (Some(path), _) => path.clone(),
            (None, None) => unreachable!("validated files have a path"),
        };
        let mut added = 0;
        let mut removed = 0;
        for line in file.hunks.iter().flat_map(|hunk| &hunk.lines) {
            match line.kind {
                LineKind::Insert => added += 1,
                LineKind::Delete => removed += 1,
                LineKind::Context => {}
            }
        }
        let changes = if file.binary {
            "binary".into()
        } else if file.hunks.is_empty() && !file.metadata.is_empty() {
            "metadata".into()
        } else {
            format!("+{added} −{removed}")
        };
        Self {
            path,
            changes,
            added,
            removed,
        }
    }

    /// Cells reserved at the right edge for counts, the optional meter, and their margins.
    fn counts_width(&self, width: usize) -> usize {
        self.changes.width()
            + 2
            + if self.meter(width).is_some() {
                METER + 1
            } else {
                0
            }
    }

    /// Inserted cells in the change meter, or `None` without line changes or room to show it.
    ///
    /// Both colors stay visible when both kinds of change are present.
    fn meter(&self, width: usize) -> Option<usize> {
        let total = self.added + self.removed;
        let needed = self.path.width() + self.changes.width() + METER + 8;
        if total == 0 || width < needed {
            return None;
        }
        let inserted = (METER * self.added + total / 2) / total;
        Some(inserted.clamp(
            usize::from(self.added != 0),
            METER - usize::from(self.removed != 0),
        ))
    }

    /// Fit the disclosure and path beside the counts, measuring the path as it is displayed,
    /// after tab stops, control escapes, and zero-width markers.
    fn label(&self, expanded: bool, width: usize, tab: usize) -> String {
        let disclosure = if expanded { '▾' } else { '▸' };
        let path_width = width.saturating_sub(2 + self.counts_width(width));
        if path_width == 0 {
            return disclosure.to_string();
        }
        let prefix = format!("{disclosure} {}", self.path);
        let shown = content(
            &DiffLine::new(LineKind::Context, None, None, &prefix),
            false,
            tab,
        );
        if shown.width <= 2 + path_width {
            return prefix;
        }
        // Keep whole graphemes whose every display cell fits before the ellipsis.
        let limit = 2 + path_width - 1;
        let end = shown
            .glyphs
            .iter()
            .find(|glyph| glyph.column + glyph.width > limit)
            .and_then(|glyph| glyph.bytes.as_ref())
            .map_or(prefix.len(), |bytes| bytes.start);
        format!("{}…", &prefix[..end])
    }
}

/// Cells in a title bar's change meter.
const METER: usize = 5;

/// A navigation request resolved after rebuilding the displayed-row index.
#[derive(Debug, Clone, Copy)]
enum RevealTarget {
    Source(SourcePosition),
    File(usize),
    Hunk { file: usize, hunk: usize },
}

/// The semantic region occupying a cell in the last rendered diff viewport.
///
/// New regions may be added in minor releases; match with a wildcard arm.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum HitTest {
    /// A whole-file expansion control. Metadata and gaps remain [`Self::Header`].
    FileHeader {
        /// Document-scoped file identity; inspect expansion with [`DiffState::file_expanded`].
        fold: FileFold,
    },
    /// Collapsed retained context. This is an expansion control, without source bytes.
    Fold {
        /// Stable source ranges represented by the summary.
        fold: ContextFold,
    },
    /// Source text, with both sides available for unified context.
    ///
    /// On a line combined by [`Diff::inline_changes`], shared text has both sides, whose byte
    /// ranges can differ. Removed text has only `old` and added text only `new`.
    Source {
        /// Original source range, when available.
        old: Option<SourceRange>,
        /// Modified source range, when available.
        new: Option<SourceRange>,
    },
    /// A gutter cell, including the unified separator, without source bytes.
    Gutter {
        /// Original source line, when available.
        old: Option<SourcePosition>,
        /// Modified source line, when available.
        new: Option<SourcePosition>,
    },
    /// Metadata, or a gap where the input omitted lines.
    /// Unavailable context has no expansion control or source coordinates.
    Header {
        /// Zero-based file index.
        file: usize,
    },
    /// Presentation-only missing-final-newline notation.
    FinalNewline {
        /// Original source line, when available.
        old: Option<SourcePosition>,
        /// Modified source line, when available.
        new: Option<SourcePosition>,
    },
    /// The separator between split panes.
    Separator,
    /// Blank cells, including clipped glyphs and exhausted split continuations.
    Padding,
}

/// A display unit after tab/control expansion, positioned in terminal cells.
///
/// Ordinary units contain one grapheme; tabs become individual spaces and a control escape stays
/// one unit. Clipping and wrapping never divide a unit. Highlight overlap is resolved from source
/// bytes during preparation, before transformations change the displayed text.
#[derive(Debug)]
struct Glyph {
    text: Range<usize>,
    // Synthetic final-newline notation has no source byte range. In an inline change, shared text
    // uses the new side's bytes; `Content::bytes` maps either side.
    bytes: Option<Range<usize>>,

    /// Cell offset from the start of the unwrapped content, excluding the gutter.
    column: usize,

    width: usize,
    emphasized: bool,

    /// A generated space or tab marker, rather than a literal source dot or arrow.
    whitespace_marker: bool,

    /// The only side containing this text, within an inline change. `None` everywhere else.
    side: Option<Side>,
}

/// One source line or synthetic header, with width-independent display geometry.
///
/// Source numbers survive wrapping. Missing split partners use empty context content with neither
/// number, so they cannot be returned by source lookup.
#[derive(Debug)]
struct Content {
    // One buffer owns the source copy and appended transformations. Ordinary glyphs index
    // its source prefix; source byte ranges remain independent of display transformations.
    text: String,
    glyphs: Box<[Glyph]>,
    kind: LineKind,
    old: Option<usize>,
    new: Option<usize>,
    width: usize,

    /// Present when a deletion and its insertion share this line. Holds the `(new, old)` byte
    /// starts of each shared run, in order.
    inline: Option<Box<[(usize, usize)]>>,
}

impl Content {
    /// A glyph's source bytes on one side, or `None` when that side doesn't contain it.
    fn bytes(&self, glyph: &Glyph, side: Side) -> Option<Range<usize>> {
        let bytes = glyph.bytes.clone()?;
        if glyph.side.is_some_and(|only| only != side) {
            return None;
        }
        match &self.inline {
            Some(shared) if side == Side::Old && glyph.side.is_none() => {
                let run = shared.partition_point(|&(new, _)| new <= bytes.start) - 1;
                let (new, old) = shared[run];
                Some(bytes.start - new + old..bytes.end - new + old)
            }
            _ => Some(bytes),
        }
    }
}

/// A logical row before wrapping: one unified line, a split pair, or a full-width header.
///
/// `right` is present for split content, including an empty partner. Headers have no source
/// numbers; their file/hunk IDs identify navigation boundaries.
#[derive(Debug)]
struct Row {
    file: usize,
    hunk: Option<usize>,
    left: Content,
    right: Option<Content>,
    header: bool,
    fold: Option<usize>,
    hidden: Option<usize>,
    gap: bool,
    file_header: bool,
}

/// One displayed continuation of a logical row.
///
/// `row` indexes `DiffState::rows`; `left` and `right` index glyphs, not bytes or cells. Empty
/// ranges pad the shorter wrapped side while retaining the logical row's source mapping.
#[derive(Debug)]
struct ScreenRow {
    row: usize,
    left: Range<usize>,
    right: Range<usize>,

    /// True after the first screen row, even when one source side is empty.
    continuation: bool,
}

/// Inputs that invalidate screen geometry.
///
/// Height only changes clamping. Theme and highlight visibility affect painting, so neither belongs
/// in this key. Some changes rebuild only screen rows; `prepare` decides whether glyphs are
/// reusable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LayoutKey {
    document: u64,
    width: u16,
    mode: ViewMode,
    numbers: bool,
    wrap: bool,
    whitespace: bool,
    tab: usize,
    context: Option<usize>,
    inline: bool,
}

/// Viewport state and prepared layout cache.
///
/// Render once before page navigation or source mapping. Reuse this state between frames;
/// replacing it discards layout caches. Offsets use `usize`, independent of terminal height limits.
///
/// Line/page commands operate on displayed rows, including headers and wrapped continuations.
/// [`source_at`](Self::source_at) and [`scroll_to_source`](Self::scroll_to_source) use source
/// line numbers instead. Page commands use the last rendered height. Navigation clamps to the
/// final full viewport; a requested source line near the end may appear below the first row.
/// Mode/width changes preserve a source anchor, while document replacement resets offsets.
/// Keep one state per independently navigated view.
///
/// # Navigation
///
/// - Inspect the last render with [`offset`](Self::offset),
///   [`horizontal_offset`](Self::horizontal_offset), and [`row_count`](Self::row_count).
/// - Move relatively with [`scroll_lines`](Self::scroll_lines),
///   [`scroll_pages`](Self::scroll_pages), [`scroll_half_pages`](Self::scroll_half_pages), and
///   [`scroll_horizontal`](Self::scroll_horizontal).
/// - Jump with [`start`](Self::start), [`end`](Self::end), or the file/hunk navigation methods.
/// - Map source positions with [`source_at`](Self::source_at) and
///   [`scroll_to_source`](Self::scroll_to_source).
///
/// Navigation uses the last rendered layout. Changing widget options alone does not refresh it.
/// Before the first render, row counts and offsets are zero and navigation has no effect.
///
/// # Example
///
/// ```
/// use ratatui::buffer::Buffer;
/// use ratatui::layout::Rect;
/// use ratatui::widgets::StatefulWidget;
/// use ratatui_diff::{Diff, DiffDocument, DiffState, Side};
///
/// let document = DiffDocument::from_text("old\n", "new\n");
/// let area = Rect::new(0, 0, 40, 2);
/// let mut buffer = Buffer::empty(area);
/// let mut state = DiffState::new();
/// let diff = Diff::new(&document);
/// diff.render(area, &mut buffer, &mut state);
/// state.end();
/// let source = state.source_at(state.offset(), Side::Old).unwrap();
/// assert_eq!(source.line, 1);
/// assert!(state.scroll_to_source(source));
/// ```
#[derive(Debug, Default)]
pub struct DiffState {
    // Last painted rectangle and offsets; navigation must redraw before cell lookup.
    rendered: Option<(Rect, usize, usize)>,
    // Repeated file-header screen row in the last paint; not part of the source-row index.
    sticky_header: Option<usize>,
    // Whether the last render reserved a row for a sticky header. When the current top row is a
    // natural file header, nothing is pinned and that row shows document content instead.
    sticky_reserved: bool,
    selection: Option<crate::SourceSelection>,
    selection_document: Option<u64>,
    reveal_selection: bool,
    offset: usize,
    horizontal: usize,
    height: usize,
    key: Option<LayoutKey>,
    rows: Vec<Row>,
    screen: Vec<ScreenRow>,
    // Absolute screen-row indexes of file and hunk headers, in display order.
    files: Vec<usize>,
    // (first displayed row, file, first logical row of the hunk), including closed files.
    hunks: Vec<(usize, usize, usize)>,
    // Sorted (file index, source line, first screen row) tuples for binary lookup.
    old_sources: Vec<(usize, usize, usize)>,
    new_sources: Vec<(usize, usize, usize)>,
    digits: usize,
    max_width: usize,
    content_width: usize,
    search: Search,
    folds: Vec<ContextFold>,
    expanded: HashSet<ContextFold>,
    folds_dirty: bool,
    pending: Option<RevealTarget>,
    file_document: Option<u64>,
    file_folds: Vec<FileFold>,
    file_summaries: Vec<FileSummary>,
    // Document-wide supplied-line counts, prepared once with file summaries.
    statistics: String,
    collapsed_files: HashSet<usize>,
}

impl DiffState {
    /// All supplied files from the last render, including binary and metadata-only files.
    ///
    /// Before the first render this is empty; [`DiffDocument::file_fold`] issues validated handles
    /// for restoring saved expansion preferences before drawing.
    pub fn file_folds(&self) -> &[FileFold] {
        &self.file_folds
    }

    /// Whether a file is expanded. Files default to expanded.
    ///
    /// An unbound state accepts document-issued handles without binding itself. After the first
    /// setter or render, handles from another document return false.
    pub fn file_expanded(&self, fold: &FileFold) -> bool {
        self.file_document
            .is_none_or(|document| document == fold.document)
            && !self.collapsed_files.contains(&fold.file)
    }

    /// Expand or collapse a whole file on the next render, retaining its header.
    ///
    /// A fresh state binds to the first handle's document, allowing initial collapse without an
    /// expanded first frame. Further foreign handles return false until a render rebinds state.
    /// Rendering another document clears file preferences; clones retain their identities.
    /// Returns `true` when the handle is accepted, including unchanged requests, which leave
    /// hit-testing intact. A real change invalidates
    /// mapping until redraw. Collapsing the file at the viewport anchors its retained header;
    /// off-screen changes preserve the current source anchor. Nested context expansion is retained.
    /// Manual collapse cancels pending search and selection reveal so the file stays closed.
    pub fn set_file_expanded(&mut self, fold: &FileFold, expanded: bool) -> bool {
        if self
            .file_document
            .is_some_and(|document| document != fold.document)
        {
            return false;
        }
        self.file_document = Some(fold.document);
        if self.collapsed_files.contains(&fold.file) == !expanded {
            return true;
        }
        if expanded {
            self.collapsed_files.remove(&fold.file);
        } else {
            self.collapsed_files.insert(fold.file);
        }
        let current = self
            .screen
            .get(self.offset)
            .is_some_and(|screen| self.rows[screen.row].file == fold.file);
        if !expanded {
            self.pending = self.pending.filter(|target| match target {
                RevealTarget::Source(position) => position.file != fold.file,
                RevealTarget::Hunk { file, .. } => *file != fold.file,
                RevealTarget::File(_) => true,
            });
        }
        if current {
            self.pending = Some(RevealTarget::File(fold.file));
        }
        self.folds_dirty = true;
        self.rendered = None;
        self.search.reveal = false;
        self.reveal_selection = false;
        true
    }

    /// All retained-context fold candidates from the last render, including expanded ones.
    pub fn context_folds(&self) -> &[ContextFold] {
        &self.folds
    }

    /// Whether a current fold is expanded. Unknown or stale handles return false.
    pub fn context_expanded(&self, fold: &ContextFold) -> bool {
        self.expanded.contains(fold) && self.current_fold(fold)
    }

    /// Expand or collapse retained context on the next render.
    ///
    /// Returns false for unknown or stale handles. An unchanged valid request returns true.
    /// Changing expansion invalidates hit-testing until redraw. A visible expanded summary is
    /// replaced at the viewport by its first revealed line; off-screen changes preserve the anchor.
    /// Manual collapse does not reveal an already active search result again.
    pub fn set_context_expanded(&mut self, fold: &ContextFold, expanded: bool) -> bool {
        if !self.current_fold(fold) {
            return false;
        }
        if self.expanded.contains(fold) != expanded {
            if expanded {
                self.expanded.insert(fold.clone());
                // If the control is visible, replace it with the first revealed source line.
                // Off-screen programmatic expansion keeps the current viewport anchor.
                let visible = self
                    .screen
                    .iter()
                    .skip(self.offset)
                    .take(self.content_rows())
                    .any(|screen| {
                        self.rows[screen.row]
                            .fold
                            .is_some_and(|index| self.folds[index] == *fold)
                    });
                if visible {
                    self.pending = Some(RevealTarget::Source(SourcePosition {
                        file: fold.file,
                        side: Side::Old,
                        line: fold.old.start,
                    }));
                }
            } else {
                self.expanded.remove(fold);
            }
            self.folds_dirty = true;
            self.rendered = None;
            self.search.reveal = false;
        }
        true
    }

    /// Document rows the viewport shows at the current offset, below any sticky header.
    fn content_rows(&self) -> usize {
        let unpinned = self.sticky_reserved
            && self
                .screen
                .get(self.offset)
                .is_some_and(|screen| self.rows[screen.row].file_header);
        self.height + usize::from(unpinned)
    }

    fn current_fold(&self, fold: &ContextFold) -> bool {
        let index = self.folds.partition_point(|candidate| {
            (candidate.file, candidate.old.start) < (fold.file, fold.old.start)
        });
        self.folds.get(index) == Some(fold)
    }

    fn expand_source(&mut self, position: SourcePosition) -> bool {
        let sources = match position.side {
            Side::Old => &self.old_sources,
            Side::New => &self.new_sources,
        };
        if sources
            .binary_search_by_key(&(position.file, position.line), |&(file, line, _)| {
                (file, line)
            })
            .is_err()
        {
            return false;
        }
        let mut changed = false;
        if self.collapsed_files.contains(&position.file) {
            let fold = self.file_folds[position.file];
            let selection_reveal = self.reveal_selection;
            self.set_file_expanded(&fold, true);
            self.reveal_selection = selection_reveal;
            changed = true;
        }
        let index = self.folds.partition_point(|fold| {
            let range = match position.side {
                Side::Old => &fold.old,
                Side::New => &fold.new,
            };
            fold.file < position.file || (fold.file == position.file && range.end <= position.line)
        });
        if let Some(fold) = self
            .folds
            .get(index)
            .filter(|fold| fold.contains(position))
            .cloned()
            && !self.context_expanded(&fold)
        {
            self.set_context_expanded(&fold, true);
            changed = true;
        }
        changed
    }

    /// Inspect the current source selection. It survives layout changes, but not document
    /// replacement.
    pub fn selection(&self) -> Option<crate::SourceSelection> {
        self.selection
    }

    /// Set anchor/focus from host keyboard or pointer input.
    ///
    /// Returns `true` when the selection was stored. Rejects invalid source boundaries,
    /// cross-file/side ranges, and omitted patch context by returning `false`; invalid input leaves
    /// the current selection unchanged. Validation borrows source text;
    /// copying occurs only when extracting it. The selection belongs to `document`; rendering
    /// another document clears it.
    pub fn set_selection(
        &mut self,
        document: &DiffDocument,
        selection: crate::SourceSelection,
    ) -> bool {
        if !selection.is_valid(document) {
            return false;
        }
        self.selection = Some(selection);
        self.selection_document = Some(document.id);
        true
    }

    /// Remove the selection without changing navigation.
    pub fn clear_selection(&mut self) {
        self.selection = None;
        self.selection_document = None;
        self.reveal_selection = false;
    }

    /// Extend focus using source graphemes and line boundaries; anchor stays fixed.
    ///
    /// Returns `true` when focus moved. Returns `false` without changes when there is no
    /// selection, the selection belongs to another document, or focus is at a source boundary or
    /// missing patch context. Hosts bind their own keys.
    pub fn extend_selection(
        &mut self,
        document: &DiffDocument,
        motion: crate::SelectionMotion,
    ) -> bool {
        if self.selection_document != Some(document.id) {
            return false;
        }
        let Some(mut selection) = self.selection else {
            return false;
        };
        let Some(focus) = document.move_boundary(selection.focus, motion) else {
            return false;
        };
        selection.focus = focus;
        self.set_selection(document, selection)
    }

    /// Reveal the selection focus on the next render, without changing its source boundaries.
    ///
    /// Returns `false` when no selection exists. Reveals the grapheme after the boundary, or the
    /// final source grapheme at end of line, using the next frame's wrapping and pane geometry.
    /// Moves only enough to include that grapheme, clamping at the final viewport. Empty lines
    /// reveal their source row; zero-width content cannot display a glyph. End/LF uses the final
    /// source grapheme. Successful requests invalidate hit-testing until the next render.
    /// Takes precedence over a pending search reveal in that frame. Subsequent manual scrolling
    /// remains under host control; layout changes do not automatically reveal selection focus.
    pub fn reveal_selection(&mut self) -> bool {
        self.reveal_selection = self.selection.is_some();
        if self.reveal_selection {
            self.rendered = None;
        }
        self.reveal_selection
    }

    /// Obtain exact selected text for host-controlled copying, without clipboard I/O.
    pub fn selected_text(&self, document: &DiffDocument) -> Option<String> {
        if self.selection_document != Some(document.id) {
            return None;
        }
        self.selection?.text(document)
    }

    /// Construct an empty viewport with no prepared layout. Equivalent to `Default::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Update case-sensitive literal search over available source lines, outside rendering.
    ///
    /// `None` searches both sides, counting shared context once; `Some` restricts the side.
    /// Results follow file, hunk, supplied line, then byte order. Occurrences do not overlap or
    /// span lines. Headers, metadata, omitted patch context, and synthetic cues are not searched.
    /// Empty queries clear results. A changed query, side, or document clears the active match;
    /// identical updates reuse results. Select a result with [`next_match`](Self::next_match).
    /// Rendering a different document clears the search rather than scanning during a frame.
    pub fn set_search(&mut self, document: &DiffDocument, query: &str, side: Option<Side>) {
        self.search.update(document, query, side);
    }

    /// Current literal query. Empty after document replacement or
    /// [`clear_search`](Self::clear_search).
    pub fn search_query(&self) -> &str {
        &self.search.query
    }

    /// Cached source occurrences in document order, independent of width and presentation mode.
    ///
    /// In a both-side search, shared context uses the new side's identity and paints both panes.
    pub fn search_matches(&self) -> &[SourceRange] {
        &self.search.matches
    }

    /// Selected occurrence's zero-based index, or `None` before navigation or when empty.
    pub fn active_match(&self) -> Option<usize> {
        self.search.active
    }

    /// Clear the query, cached results, and active match without changing the viewport.
    pub fn clear_search(&mut self) {
        self.search = Search::default();
    }

    /// Select the next occurrence, wrapping from the last to the first.
    ///
    /// With no active match, selects the first. Returns `false` when empty. The next render reveals
    /// the match's first intersecting grapheme, including wrapped or horizontally off-screen text.
    /// Resizing and mode changes retain the source occurrence and reveal it in the new layout.
    pub fn next_match(&mut self) -> bool {
        self.navigate_match(true)
    }

    /// Select the previous occurrence, wrapping from the first to the last.
    ///
    /// With no active match, selects the last. Otherwise behaves like
    /// [`next_match`](Self::next_match).
    pub fn previous_match(&mut self) -> bool {
        self.navigate_match(false)
    }

    fn navigate_match(&mut self, forward: bool) -> bool {
        let count = self.search.matches.len();
        if count == 0 {
            return false;
        }
        self.search.active = Some(match (self.search.active, forward) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(n), true) => (n + 1) % count,
            (Some(n), false) => (n + count - 1) % count,
        });
        self.search.reveal = true;
        self.rendered = None;
        true
    }

    fn reveal_match(&mut self) {
        if !self.search.reveal {
            return;
        }
        self.search.reveal = false;
        let Some(found) = self.search.active.map(|n| &self.search.matches[n]) else {
            return;
        };
        let position = found.position;
        let byte = found.bytes.start;
        self.reveal_boundary(position, byte, false);
    }

    fn reveal_boundary(&mut self, position: SourcePosition, byte: usize, selection: bool) {
        let sources = match position.side {
            Side::Old => &self.old_sources,
            Side::New => &self.new_sources,
        };
        let Ok(n) =
            sources.binary_search_by_key(&(position.file, position.line), |&(f, l, _)| (f, l))
        else {
            return;
        };
        let first = sources[n].2;
        let row_index = self.screen[first].row;
        let row = &self.rows[row_index];
        let right =
            self.key.is_some_and(|k| k.mode == ViewMode::Split) && position.side == Side::New;
        let content = if right {
            row.right.as_ref().unwrap_or(&row.left)
        } else {
            &row.left
        };
        // Inline changes interleave sides, so find the side's own glyphs in order.
        let bytes = |g: &Glyph| content.bytes(g, position.side);
        // End/LF boundaries reveal the final source glyph, never a synthetic newline cue.
        let glyph = content
            .glyphs
            .iter()
            .position(|g| bytes(g).is_some_and(|bytes| bytes.end > byte))
            .or_else(|| content.glyphs.iter().rposition(|g| bytes(g).is_some()));
        let g = glyph.and_then(|n| content.glyphs.get(n));
        let wrapped = self.key.is_some_and(|k| k.wrap);
        // Search only this row's segments: in split view the shorter pane's continuation rows
        // carry empty ranges, so glyph order is not monotonic across the whole screen.
        let target = if let Some(glyph) = glyph
            && wrapped
        {
            self.screen[first..]
                .iter()
                .take_while(|s| s.row == row_index)
                .position(|s| {
                    if right {
                        s.right.contains(&glyph)
                    } else {
                        s.left.contains(&glyph)
                    }
                })
                .map_or(first, |n| first + n)
        } else {
            first
        };
        if target < self.offset || target >= self.offset.saturating_add(self.height) {
            self.offset = if !selection || target < self.offset {
                target
            } else {
                target.saturating_sub(self.height.saturating_sub(1))
            };
        }
        if let Some(g) = g
            && !wrapped
            && (g.column < self.horizontal
                || g.column + g.width > self.horizontal + self.content_width)
        {
            let horizontal = if !selection || g.column < self.horizontal {
                g.column
            } else {
                (g.column + g.width).saturating_sub(self.content_width)
            };
            self.horizontal = horizontal.min(self.max_width.saturating_sub(self.content_width));
        }
        self.clamp();
    }

    /// Zero-based absolute index of the top scrolling row in the last rendered layout.
    /// A repeated sticky file header is painted above this row without changing its index.
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Horizontal cell offset, shared between split panes.
    pub fn horizontal_offset(&self) -> usize {
        self.horizontal
    }

    /// Total displayed rows in the last rendered layout, including headers and continuations.
    pub fn row_count(&self) -> usize {
        self.screen.len()
    }

    /// Discard cell mapping before a host changes geometry, options, or documents.
    ///
    /// The next render refreshes it. Source/navigation layout remains cached.
    pub fn invalidate_hit_testing(&mut self) {
        self.rendered = None;
    }

    /// Inspect an absolute terminal cell in the most recent rendered viewport.
    ///
    /// Returns `None` outside that viewport, before rendering, or after navigation until redraw.
    /// Widget changes take effect at rendering; invalidate explicitly if events arrive first.
    /// Source ranges use line-local UTF-8 bytes and include whole graphemes, tabs, and escapes.
    /// Blank clipping cells never claim source bytes. Unified context returns both sides.
    ///
    /// ```
    /// use ratatui::buffer::Buffer;
    /// use ratatui::layout::Rect;
    /// use ratatui::widgets::StatefulWidget;
    /// use ratatui_diff::{Diff, DiffDocument, DiffState, HitTest};
    ///
    /// let document = DiffDocument::from_text("", "界\n");
    /// let area = Rect::new(10, 5, 20, 4);
    /// let mut state = DiffState::new();
    /// let widget = Diff::new(&document).line_numbers(false);
    /// (&widget).render(area, &mut Buffer::empty(area), &mut state);
    /// let Some(HitTest::Source {
    ///     new: Some(source), ..
    /// }) = state.hit_test(12, 6)
    /// else {
    ///     panic!("the second cell of 界 belongs to the same source grapheme");
    /// };
    /// assert_eq!(source.bytes, 0..3);
    /// assert_eq!(source.position.line, 1);
    /// ```
    pub fn hit_test(&self, x: u16, y: u16) -> Option<HitTest> {
        let (area, offset, horizontal) = self.rendered?;
        if x < area.x
            || x >= area.right()
            || y < area.y
            || y >= area.bottom()
            || offset != self.offset
            || horizontal != self.horizontal
        {
            return None;
        }
        let relative = usize::from(y - area.y);
        let displayed = match (self.sticky_header, relative) {
            (Some(header), 0) => header,
            (Some(_), _) => offset + relative - 1,
            (None, _) => offset + relative,
        };
        let Some(screen) = self.screen.get(displayed) else {
            return Some(HitTest::Padding);
        };
        let row = &self.rows[screen.row];
        if row.file_header {
            return Some(HitTest::FileHeader {
                fold: self.file_folds[row.file],
            });
        }
        if let Some(fold) = row.fold {
            return Some(HitTest::Fold {
                fold: self.folds[fold].clone(),
            });
        }
        if row.header {
            return Some(HitTest::Header { file: row.file });
        }
        let key = self.key?;
        let split = key.mode == ViewMode::Split;
        let pane = if split {
            usize::from(area.width.saturating_sub(1)) / 2
        } else {
            usize::from(area.width)
        };
        let mut column = usize::from(x - area.x);
        if split && column == pane {
            return Some(HitTest::Separator);
        }
        let right = split && column > pane;
        if right {
            column -= pane + 1;
        }
        if column >= pane {
            return Some(HitTest::Padding);
        }
        let content = if right {
            row.right.as_ref()?
        } else {
            &row.left
        };
        let segment = if right { &screen.right } else { &screen.left };
        let position = |side, line: Option<usize>| {
            line.map(|line| SourcePosition {
                file: row.file,
                side,
                line,
            })
        };
        let old = if right {
            None
        } else {
            position(Side::Old, content.old)
        };
        let new = if split && !right {
            None
        } else {
            position(Side::New, content.new)
        };
        let gutter = gutter_width(key.mode, key.numbers, self.digits);
        let gutter = gutter.min(pane);
        if screen.continuation && segment.is_empty() || old.is_none() && new.is_none() {
            return Some(HitTest::Padding);
        }
        if column < gutter {
            return Some(HitTest::Gutter { old, new });
        }
        let width = pane - gutter;
        let glyphs = &content.glyphs[segment.clone()];
        let base = if key.wrap {
            glyphs.first().map_or(0, |g| g.column)
        } else {
            horizontal
        };
        let target = base + column - gutter;
        let index = glyphs.partition_point(|g| g.column + g.width <= target);
        let Some(glyph) = glyphs.get(index) else {
            return Some(HitTest::Padding);
        };
        if glyph.column < base || glyph.column > target || glyph.column + glyph.width > base + width
        {
            return Some(HitTest::Padding);
        }
        if glyph.bytes.is_none() {
            return Some(HitTest::FinalNewline { old, new });
        }
        let source = |position: Option<SourcePosition>| {
            let position = position?;
            let bytes = content.bytes(glyph, position.side)?;
            Some(SourceRange { position, bytes })
        };
        Some(HitTest::Source {
            old: source(old),
            new: source(new),
        })
    }

    /// Move by displayed rows; negative values move toward the start.
    ///
    /// Clamps to the first or final full viewport. Horizontal position is unchanged.
    pub fn scroll_lines(&mut self, lines: isize) {
        self.offset = self.offset.saturating_add_signed(lines);
        self.clamp();
    }

    /// Move by multiples of the last rendered viewport height.
    ///
    /// Negative values move toward the start. Clamps like [`scroll_lines`](Self::scroll_lines).
    pub fn scroll_pages(&mut self, pages: isize) {
        self.scroll_lines(pages.saturating_mul(self.height.max(1) as isize));
    }

    /// Move by half the last rendered viewport height, rounded up.
    ///
    /// Negative values move toward the start. Clamps like [`scroll_lines`](Self::scroll_lines).
    pub fn scroll_half_pages(&mut self, pages: isize) {
        self.scroll_lines(pages.saturating_mul(self.height.max(1).div_ceil(2) as isize));
    }

    /// Move horizontally by terminal cells; negative values move left.
    ///
    /// Both split panes share the offset. Movement is bounded by the last layout's content width
    /// and longest row, including headers. Ignored when the last render used wrapping.
    pub fn scroll_horizontal(&mut self, cells: isize) {
        if self.key.is_some_and(|k| k.wrap) {
            return;
        }
        self.horizontal = self.horizontal.saturating_add_signed(cells);
        self.horizontal = self
            .horizontal
            .min(self.max_width.saturating_sub(self.content_width));
    }

    /// Move to the first displayed row without changing the horizontal offset.
    pub fn start(&mut self) {
        self.offset = 0;
    }

    /// Move to the final full viewport without changing the horizontal offset.
    pub fn end(&mut self) {
        self.offset = self.screen.len();
        self.clamp();
    }

    /// Jump to the next hunk's gap row or first line, opening its containing file if collapsed.
    /// At a closed file header this opens that file's first hunk.
    ///
    /// Leaves the viewport unchanged if none exists. The target is clamped to the final viewport.
    pub fn next_hunk(&mut self) {
        self.jump(true, false);
    }

    /// Jump to the last hunk start above the top row, opening its file if collapsed.
    ///
    /// Inside a hunk, this returns to its start. At its start, this selects the preceding hunk.
    /// Leaves the viewport unchanged if none exists.
    pub fn previous_hunk(&mut self) {
        self.jump(false, false);
    }

    /// Jump to the first file header strictly below the top displayed row.
    ///
    /// Leaves the viewport unchanged if none exists. The target is clamped to the final viewport.
    pub fn next_file(&mut self) {
        self.jump(true, true);
    }

    /// Jump to the last file header strictly above the top displayed row.
    ///
    /// Inside a file, this returns to its header. At its header, this selects the preceding file.
    /// Leaves the viewport unchanged if none exists.
    pub fn previous_file(&mut self) {
        self.jump(false, true);
    }

    /// Map a zero-based absolute displayed row to a source line in the last rendered layout.
    ///
    /// Without sticky headers, add [`offset`](Self::offset) to a viewport-relative row.
    /// With sticky headers, use [`hit_test`](Self::hit_test) for painted terminal cells. Returns
    /// `None` for out-of-range rows, headers, or a side without a source line. Wrapped
    /// continuations map to the same logical line, including blank padding beside a taller
    /// split partner.
    pub fn source_at(&self, displayed_row: usize, side: Side) -> Option<SourcePosition> {
        let row = self.rows.get(self.screen.get(displayed_row)?.row)?;
        if row.header {
            return None;
        }
        let line = match side {
            Side::Old => row.left.old,
            Side::New => row.right.as_ref().unwrap_or(&row.left).new,
        }?;
        Some(SourcePosition {
            file: row.file,
            side,
            line,
        })
    }

    /// Scroll to a source line's first displayed row in the last rendered layout.
    ///
    /// Returns `true` when found, even if final-viewport clamping prevents placing it at the top.
    /// Returns `false` without moving when the file or line is absent, the patch omits the line,
    /// or no layout has been rendered. Leaves the horizontal offset unchanged.
    /// Retained lines inside a collapsed fold expand and scroll on the next render.
    pub fn scroll_to_source(&mut self, position: SourcePosition) -> bool {
        if self.expand_source(position) {
            self.pending = Some(RevealTarget::Source(position));
            return true;
        }
        let index = match position.side {
            Side::Old => &self.old_sources,
            Side::New => &self.new_sources,
        };
        if let Ok(n) =
            index.binary_search_by_key(&(position.file, position.line), |&(f, l, _)| (f, l))
        {
            if self.folds_dirty {
                self.pending = Some(RevealTarget::Source(position));
            }
            self.offset = index[n].2;
            self.clamp();
            true
        } else {
            false
        }
    }

    // Keep a full final viewport when possible; a zero-height area still has a valid row offset.
    fn clamp(&mut self) {
        self.offset = self
            .offset
            .min(self.screen.len().saturating_sub(self.height.max(1)));
    }

    // File navigation keeps closed headers; hunk navigation opens the original target's file.
    fn jump(&mut self, forward: bool, files: bool) {
        if files {
            let target = if forward {
                self.files.iter().copied().find(|&row| row > self.offset)
            } else {
                self.files
                    .iter()
                    .copied()
                    .rev()
                    .find(|&row| row < self.offset)
            };
            if let Some(target) = target {
                self.offset = target;
                self.clamp();
            }
            return;
        }
        let target = if forward {
            self.hunks.iter().copied().find(|&(row, file, _)| {
                row > self.offset || (row == self.offset && self.collapsed_files.contains(&file))
            })
        } else {
            self.hunks
                .iter()
                .copied()
                .rev()
                .find(|&(row, _, _)| row < self.offset)
        };
        if let Some((row, file, logical)) = target {
            if self.collapsed_files.contains(&file) {
                let fold = self.file_folds[file];
                self.set_file_expanded(&fold, true);
                self.pending = Some(RevealTarget::Hunk {
                    file,
                    hunk: self.rows[logical].hunk.expect("indexed hunk header"),
                });
            } else {
                self.offset = row;
                self.clamp();
            }
        }
    }
}

/// A borrowed presentation of a prepared [`DiffDocument`].
///
/// Build this per frame or reuse it by shared reference. Render with
/// `Frame::render_stateful_widget(&diff, area, &mut state)` or the core
/// [`StatefulWidget::render`] method. Retain [`DiffState`] to preserve navigation and caches.
///
/// # Configuration
///
/// Use [`mode`](Self::mode) for unified/split layout, [`inline_changes`](Self::inline_changes) to
/// show a changed line once with its removed and added words, [`theme`](Self::theme) and
/// [`selection_style`](Self::selection_style) for styles, [`line_numbers`](Self::line_numbers)
/// and [`word_highlights`](Self::word_highlights) for emphasis, and [`wrap`](Self::wrap),
/// [`whitespace`](Self::whitespace), and [`tab_width`](Self::tab_width) for text presentation.
/// [`context_lines`](Self::context_lines) folds unchanged runs,
/// [`sticky_file_headers`](Self::sticky_file_headers) pins the current file header, and
/// [`show_stats`](Self::show_stats) adds a totals row. With feature `syntax`,
/// `syntax_styles` attaches prepared syntax colors. The [crate documentation](crate) includes
/// rendering and navigation examples.
#[derive(Debug, Clone, Copy)]
pub struct Diff<'a> {
    #[cfg(any(feature = "syntax", feature = "syntax-fancy"))]
    syntax: Option<&'a crate::SyntaxStyles>,
    selection_style: Style,
    document: &'a DiffDocument,
    mode: ViewMode,
    theme: DiffTheme,
    words: bool,
    numbers: bool,
    wrap: bool,
    whitespace: bool,
    tab: usize,
    context: Option<usize>,
    show_stats: bool,
    sticky_file_headers: bool,
    inline: bool,
}

impl<'a> Diff<'a> {
    /// Borrow a prepared document using the default unified presentation.
    ///
    /// Defaults to the dark theme, visible line numbers and word highlights, four-cell tab stops,
    /// and no wrapping or whitespace markers. Construction does not prepare layout or change state.
    /// See the [crate example](crate) for rendering.
    pub fn new(document: &'a DiffDocument) -> Self {
        Self {
            document,
            #[cfg(any(feature = "syntax", feature = "syntax-fancy"))]
            syntax: None,
            selection_style: Style::default().add_modifier(Modifier::REVERSED),
            mode: ViewMode::Unified,
            theme: DiffTheme::default(),
            words: true,
            numbers: true,
            wrap: false,
            whitespace: false,
            tab: 4,
            context: None,
            show_stats: false,
            sticky_file_headers: false,
            inline: false,
        }
    }

    /// Attach prepared syntax colors without changing layout or interaction state.
    ///
    /// Available with feature `syntax`. Prepare with [`crate::SyntaxHighlighter`] outside drawing;
    /// attachment only checks document identity. Clones accept the same results. Syntax adds
    /// foreground/bold/italic before word, whitespace, search, and selection overlays. Unified
    /// context uses the new side without old-side fallback. Omit this option to disable syntax,
    /// including when a host chooses monochrome presentation.
    ///
    /// # Errors
    ///
    /// Returns [`crate::SyntaxError::DocumentMismatch`] for results prepared against another
    /// document. Attachment fails rather than ignoring the styles so a stale result is noticed
    /// when it is attached, not as missing colors later.
    #[cfg(any(feature = "syntax", feature = "syntax-fancy"))]
    pub fn syntax_styles(
        mut self,
        styles: &'a crate::SyntaxStyles,
    ) -> Result<Self, crate::SyntaxError> {
        styles.validate_document(self.document)?;
        self.syntax = Some(styles);
        Ok(self)
    }

    /// Fold retained unchanged runs, keeping this many lines beside each change.
    ///
    /// Defaults to `None`, showing all supplied source. `Some(0)` hides all retained unchanged
    /// lines; `Some(3)` keeps three at each change edge. This only changes presentation:
    /// unlike [`DiffDocument::compare`]'s context argument, it never discards source text.
    /// Supply `DiffDocument::compare(old, new, usize::MAX)` to retain all available context.
    /// Omitted patch context cannot be expanded. Changing the radius invalidates fold handles.
    ///
    /// ```
    /// use ratatui::buffer::Buffer;
    /// use ratatui::layout::Rect;
    /// use ratatui::widgets::StatefulWidget;
    /// use ratatui_diff::{Diff, DiffDocument, DiffState};
    ///
    /// let old = "one\ntwo\nthree\nfour\n";
    /// let new = "one\ntwo\nchanged\nfour\n";
    /// let document = DiffDocument::compare(old, new, usize::MAX);
    /// let widget = Diff::new(&document).context_lines(Some(0));
    /// let area = Rect::new(0, 0, 60, 10);
    /// let mut state = DiffState::new();
    /// (&widget).render(area, &mut Buffer::empty(area), &mut state);
    /// let fold = state.context_folds()[0].clone();
    /// assert_eq!(fold.line_count(), 2);
    /// assert!(state.set_context_expanded(&fold, true));
    /// (&widget).render(area, &mut Buffer::empty(area), &mut state);
    /// assert!(state.context_expanded(&fold));
    /// ```
    pub fn context_lines(mut self, radius: Option<usize>) -> Self {
        self.context = radius;
        self
    }

    /// Pin document-wide change totals above the scrollable diff. Disabled by default.
    ///
    /// Reserves one viewport row, including when all files are collapsed. Counts cover supplied
    /// insertion/deletion lines, independently of folding, wrapping, and view mode; they never
    /// estimate binary payload size or omitted source. Binary and metadata-only files are labeled
    /// separately. The summary has no source coordinates or hit target.
    ///
    /// ```
    /// use ratatui_diff::{Diff, DiffDocument};
    /// let document = DiffDocument::from_text("old\n", "new\n");
    /// let widget = Diff::new(&document).show_stats(true);
    /// ```
    pub fn show_stats(mut self, visible: bool) -> Self {
        self.show_stats = visible;
        self
    }

    /// Keep the current file's path and change counts above scrolled content. Off by default.
    ///
    /// With at least two rows below optional document statistics, reserves one row for the file
    /// header. The natural header occupies that row when it is already at the scroll offset;
    /// otherwise a copy stays above the content. It switches when the offset reaches the next
    /// file. Counts and styles are the same as the ordinary header, and clicking it yields
    /// [`HitTest::FileHeader`] so hosts can use their existing folding controls.
    ///
    /// One-row viewports use ordinary scrolling. Page movement uses the remaining content height.
    /// The repeated header adds no row to [`DiffState::row_count`] and does not change absolute
    /// source indexes; use [`DiffState::hit_test`] for terminal coordinates. Narrow headers use
    /// the existing path ellipsis and count clipping rules. This option does not rebuild layout.
    ///
    /// ```
    /// use ratatui_diff::{Diff, DiffDocument};
    /// let document = DiffDocument::from_text("old\n", "new\n");
    /// let widget = Diff::new(&document)
    ///     .sticky_file_headers(true)
    ///     .show_stats(true);
    /// ```
    pub fn sticky_file_headers(mut self, enabled: bool) -> Self {
        self.sticky_file_headers = enabled;
        self
    }

    /// Set the selection overlay, applied after line, word, whitespace, and search styles.
    ///
    /// Defaults to reverse video, which also works with monochrome themes. Does not affect layout.
    pub fn selection_style(mut self, style: Style) -> Self {
        self.selection_style = style;
        self
    }

    /// Select unified or split presentation. Defaults to [`ViewMode::Unified`].
    ///
    /// The next render rebuilds layout and attempts to retain the source position at the viewport.
    pub fn mode(mut self, mode: ViewMode) -> Self {
        self.mode = mode;
        self
    }

    /// Show a changed line once in unified view, with removed words beside their replacements.
    ///
    /// Off by default. This is the style of jj's `:color-words` diffs. It works on any document,
    /// including one parsed from `jj diff --git`; the text that jj prints for `:color-words` is not
    /// a patch, and this crate doesn't parse it. Split view ignores this option.
    ///
    /// A combined line has both line numbers and a `~` marker. Unchanged words use
    /// [`context`](DiffTheme::context); removed and added words use the same styles as they do on
    /// separate lines. If the theme styles both the same, as [`DiffTheme::monochrome`] does,
    /// removed words are also crossed out. Changed words keep their diff colors over syntax colors.
    ///
    /// A removed and an added line are combined when they share some text and switch between
    /// removed and added words at most three times, which is jj's default. Other changes keep
    /// separate `-` and `+` lines, as do lines with caller-supplied highlights, lines that differ
    /// in their final newline, and replacements beyond the word-highlight size limits.
    ///
    /// Counts, search, selection, and copied text still treat the two lines as separate source.
    /// The next render rebuilds layout and keeps the source position at the viewport.
    ///
    /// ```
    /// use ratatui::buffer::Buffer;
    /// use ratatui::layout::Rect;
    /// use ratatui::widgets::StatefulWidget;
    /// use ratatui_diff::{Diff, DiffDocument, DiffState};
    ///
    /// let document = DiffDocument::from_text("let id: u32;\n", "let id: u64;\n");
    /// let widget = Diff::new(&document)
    ///     .inline_changes(true)
    ///     .line_numbers(false);
    /// let area = Rect::new(0, 0, 16, 2);
    /// let mut buffer = Buffer::empty(area);
    /// (&widget).render(area, &mut buffer, &mut DiffState::new());
    /// let line: String = (0..16).map(|x| buffer[(x, 1)].symbol()).collect();
    /// assert_eq!(line, "~let id: u32u64;");
    /// ```
    pub fn inline_changes(mut self, enabled: bool) -> Self {
        self.inline = enabled;
        self
    }

    /// Override display styles without invalidating layout.
    pub fn theme(mut self, theme: DiffTheme) -> Self {
        self.theme = theme;
        self
    }

    /// Enable or disable word highlights without invalidating layout. Enabled by default.
    ///
    /// Disabling highlights retains whole-line styles and does not discard prepared ranges.
    pub fn word_highlights(mut self, enabled: bool) -> Self {
        self.words = enabled;
        self
    }

    /// Show or hide line numbers. Visible by default.
    ///
    /// Unified gutters also show `+` and `-`; split gutters mark changed lines with an edge bar.
    /// Hiding numbers leaves one `+` or `-` per changed line in both modes. Wrapped continuations
    /// use a dim `↪` in the number column instead of repeating the number. The next render
    /// recalculates gutters and wrapped rows.
    pub fn line_numbers(mut self, visible: bool) -> Self {
        self.numbers = visible;
        self
    }

    /// Wrap long lines without splitting graphemes or control-character escapes. Disabled by
    /// default.
    ///
    /// Enabling wrapping resets horizontal scrolling on the next render. Split pairs occupy the
    /// taller side's wrapped height. A grapheme or escape wider than the pane occupies a blank row.
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    /// Display spaces as `·` and tab starts as `→`. Disabled by default.
    ///
    /// Generated markers are dimmed over the source's row and word-highlight backgrounds; literal
    /// dots and arrows retain their source style. Tab padding fills the remaining cells to the next
    /// tab stop. Controls remain visible as escapes. Headers do not use whitespace markers.
    pub fn whitespace(mut self, visible: bool) -> Self {
        self.whitespace = visible;
        self
    }

    /// Set tab stops in terminal cells, measured from the start of each unwrapped source line.
    ///
    /// Defaults to four; values are clamped to `1..=64`, so one tab cannot allocate an unbounded
    /// number of cells. The gutter does not contribute to tab alignment.
    pub fn tab_width(mut self, width: usize) -> Self {
        self.tab = width.clamp(1, 64);
        self
    }

    /// Retain a file-header or source anchor, rebuild layout, then restore and clamp the viewport.
    ///
    /// A topmost file header remains the anchor; otherwise use the first source line at or below
    /// the old offset, preferring the old side.
    /// Width, gutter, and wrapping changes reuse logical rows; mode, document, tab, or whitespace
    /// changes rebuild them. Height and styles do not invalidate geometry.
    fn prepare(self, area: Rect, state: &mut DiffState) {
        let key = LayoutKey {
            document: self.document.id,
            width: area.width,
            mode: self.mode,
            numbers: self.numbers,
            wrap: self.wrap,
            whitespace: self.whitespace,
            tab: self.tab,
            context: self.context,
            inline: self.inline && self.mode == ViewMode::Unified,
        };
        if state
            .selection_document
            .is_some_and(|id| id != self.document.id)
        {
            state.clear_selection();
        }
        if state
            .search
            .document
            .is_some_and(|id| id != self.document.id)
        {
            state.clear_search();
        }
        if state.height != usize::from(area.height) {
            state.search.reveal |= state.search.active.is_some();
        }
        if state
            .key
            .is_some_and(|key| key.document != self.document.id)
        {
            state.pending = None;
        }
        if state.file_document != Some(self.document.id) {
            state.file_document = Some(self.document.id);
            state.collapsed_files.clear();
        }
        state.height = usize::from(area.height);
        if state.key == Some(key) && !state.folds_dirty {
            state.clamp();
            return;
        }

        if state.key != Some(key) {
            state.search.reveal |= state.search.active.is_some();
        }
        state.folds_dirty = false;

        // Width changes reuse glyphs and alignment but still rebuild wrapped-row indexes.
        let rebuild_rows = state.key.is_none_or(|previous| {
            previous.document != key.document
                || previous.mode != key.mode
                || previous.whitespace != key.whitespace
                || previous.tab != key.tab
                || previous.context != key.context
                || previous.inline != key.inline
        });

        // Screen offsets change with wrapping or mode; a source location survives both. Header
        // rows keep their own position: by logical row when rows survive, otherwise by hunk, or
        // by the first source line below them in the same file.
        let same_document = state.key.is_some_and(|k| k.document == key.document);
        let mut anchor_row = None;
        let anchor = if same_document {
            let top = state.screen.get(state.offset).map(|screen| screen.row);
            match top.map(|n| &state.rows[n]) {
                Some(row) if row.file_header => Some(RevealTarget::File(row.file)),
                Some(row) if row.header && !rebuild_rows => {
                    anchor_row = top;
                    None
                }
                Some(row) if row.header && row.fold.is_none() && row.hunk.is_some() => {
                    row.hunk.map(|hunk| RevealTarget::Hunk {
                        file: row.file,
                        hunk,
                    })
                }
                row => {
                    let file = row.map(|row| row.file);
                    (state.offset..state.screen.len())
                        .take_while(|&n| Some(state.rows[state.screen[n].row].file) == file)
                        .find_map(|n| {
                            state
                                .source_at(n, Side::Old)
                                .or_else(|| state.source_at(n, Side::New))
                        })
                        .map(RevealTarget::Source)
                        .or(file.map(RevealTarget::File))
                }
            }
        } else {
            None
        };
        let old_offset = state.offset;
        state.screen.clear();
        state.files.clear();
        state.hunks.clear();
        state.old_sources.clear();
        state.new_sources.clear();

        if rebuild_rows {
            if state.key.is_none_or(|previous| {
                previous.document != key.document || previous.context != key.context
            }) {
                state.expanded.clear();
            }
            self.build_logical_rows(state);
        }
        self.index_screen_rows(area, state);

        // Replacing the document resets navigation; resizing retains the old source anchor.
        state.key = Some(key);
        state.offset = if same_document { old_offset } else { 0 };
        let pending = state.pending.take();
        if pending.is_none()
            && let Some(row) = anchor_row
        {
            state.offset = state.screen.partition_point(|screen| screen.row < row);
        }
        match pending.or(anchor) {
            Some(RevealTarget::Source(position)) => {
                let index = match position.side {
                    Side::Old => &state.old_sources,
                    Side::New => &state.new_sources,
                };
                if let Ok(n) = index
                    .binary_search_by_key(&(position.file, position.line), |&(file, line, _)| {
                        (file, line)
                    })
                {
                    state.offset = index[n].2;
                }
            }
            Some(RevealTarget::File(file)) => {
                state.offset = state.files[file];
            }
            Some(RevealTarget::Hunk { file, hunk }) => {
                let index = state.hunks.partition_point(|&(_, target_file, row)| {
                    (
                        target_file,
                        state.rows[row].hunk.expect("indexed hunk header"),
                    ) < (file, hunk)
                });
                if let Some(&(screen, _, _)) = state.hunks.get(index) {
                    state.offset = screen;
                }
            }
            None => {}
        }

        if self.wrap || !same_document {
            state.horizontal = 0;
        }
        state.horizontal = state
            .horizontal
            .min(state.max_width.saturating_sub(state.content_width));
        state.clamp();
    }

    /// Prepare width-independent source alignment and display glyphs.
    ///
    /// Each replacement run uses the same bounded similarity pairing as highlight refinement.
    /// Its shorter side receives empty content. Gutter digits use the largest source number in
    /// the whole document so scrolling does not change column alignment.
    fn build_logical_rows(self, state: &mut DiffState) {
        state.rows.clear();
        state.folds.clear();
        state.file_folds.clear();
        state.file_summaries.clear();
        let max_number = self
            .document
            .files
            .iter()
            .flat_map(|f| &f.hunks)
            .flat_map(|h| &h.lines)
            .flat_map(|l| [l.old, l.new])
            .flatten()
            .max()
            .unwrap_or(1);
        state.digits = max_number.to_string().len();
        for (file, source) in self.document.files.iter().enumerate() {
            state.file_folds.push(FileFold {
                file,
                document: self.document.id,
            });
            let summary = FileSummary::new(source);
            let label = summary.label(!state.collapsed_files.contains(&file), usize::MAX, self.tab);
            state.file_summaries.push(summary);
            let mut file_header = header(file, None, &label, self.tab);
            file_header.file_header = true;
            state.rows.push(file_header);
            for text in &source.metadata {
                state.rows.push(header(file, None, text, self.tab));
            }
            if source.binary {
                state
                    .rows
                    .push(header(file, None, "Binary change", self.tab));
            }
            let mut old_end = 1;
            let mut new_end = 1;
            for (hunk, source) in source.hunks.iter().enumerate() {
                let old_start = source
                    .old
                    .start
                    .saturating_add(usize::from(source.old.is_empty()));
                let new_start = source
                    .new
                    .start
                    .saturating_add(usize::from(source.new.is_empty()));
                let omitted = (
                    old_start.saturating_sub(old_end),
                    new_start.saturating_sub(new_end),
                );
                old_end = source
                    .old
                    .end
                    .saturating_add(usize::from(source.old.is_empty()));
                new_end = source
                    .new
                    .end
                    .saturating_add(usize::from(source.new.is_empty()));
                // A hunk that follows directly from the preceding lines needs no row of its own.
                let label = gap_label(omitted, source.heading.as_deref());
                if label.is_some() || source.lines.is_empty() {
                    let mut gap = header(
                        file,
                        Some(hunk),
                        label.as_deref().unwrap_or("empty hunk"),
                        self.tab,
                    );
                    gap.gap = true;
                    state.rows.push(gap);
                }
                let mut n = 0;
                let mut hidden = None;
                while n < source.lines.len() {
                    let line = &source.lines[n];
                    if line.kind == LineKind::Context
                        && (n == 0 || source.lines[n - 1].kind != LineKind::Context)
                    {
                        hidden = self.context_fold(file, hunk, source, n, state);
                    }
                    let hidden_index = hidden
                        .filter(|&(_, start, stop)| n >= start && n < stop)
                        .map(|(index, _, _)| index);
                    if let Some((index, start, _)) = hidden
                        && n == start
                    {
                        let label = fold_label(state.folds[index].line_count(), usize::MAX);
                        let mut summary = header(file, Some(hunk), &label, self.tab);
                        summary.fold = Some(index);
                        state.rows.push(summary);
                    }
                    let inline = self.inline && self.mode == ViewMode::Unified;
                    if inline && line.kind != LineKind::Context {
                        let end = change_end(&source.lines, n);
                        for left in self.inline_contents(&source.lines[n..end]) {
                            state.rows.push(Row {
                                file,
                                hunk: Some(hunk),
                                left,
                                right: None,
                                header: false,
                                fold: None,
                                hidden: None,
                                gap: false,
                                file_header: false,
                            });
                        }
                        n = end;
                    } else if self.mode == ViewMode::Unified || line.kind == LineKind::Context {
                        let left = content(line, self.whitespace, self.tab);
                        let right = (self.mode == ViewMode::Split)
                            .then(|| content(line, self.whitespace, self.tab));
                        state.rows.push(Row {
                            file,
                            hunk: Some(hunk),
                            left,
                            right,
                            header: false,
                            fold: None,
                            hidden: hidden_index,
                            gap: false,
                            file_header: false,
                        });
                        n += 1;
                    } else {
                        let end = change_end(&source.lines, n);
                        for (old, new) in crate::compare::replacement_pairs(&source.lines[n..end]) {
                            let left = old.map_or_else(empty, |i| {
                                content(&source.lines[n + i], self.whitespace, self.tab)
                            });
                            let right = new.map_or_else(empty, |i| {
                                content(&source.lines[n + i], self.whitespace, self.tab)
                            });
                            state.rows.push(Row {
                                file,
                                hunk: Some(hunk),
                                left,
                                right: Some(right),
                                header: false,
                                fold: None,
                                hidden: None,
                                gap: false,
                                file_header: false,
                            });
                        }
                        n = end;
                    }
                }
            }
        }
        let added: usize = state.file_summaries.iter().map(|file| file.added).sum();
        let removed: usize = state.file_summaries.iter().map(|file| file.removed).sum();
        let files = self.document.files.len();
        let noun = if files == 1 { "file" } else { "files" };
        state.statistics = format!("{files} {noun} · +{added} −{removed}");
        let binary = self
            .document
            .files
            .iter()
            .filter(|file| file.binary)
            .count();
        let metadata = self
            .document
            .files
            .iter()
            .filter(|file| !file.binary && file.hunks.is_empty() && !file.metadata.is_empty())
            .count();
        if binary != 0 {
            state.statistics.push_str(&format!(" · {binary} binary"));
        }
        if metadata != 0 {
            state
                .statistics
                .push_str(&format!(" · {metadata} metadata"));
        }
    }

    /// Lay out one run of changed lines, combining replacement pairs that read well on one line.
    ///
    /// Lines between combined pairs keep unified order: every deletion, then every insertion.
    fn inline_contents(self, lines: &[DiffLine]) -> Vec<Content> {
        let prepare = |line| content(line, self.whitespace, self.tab);
        // Longer runs have no automatic word highlights either.
        if lines.len() > crate::compare::MAX_REFINED_LINES {
            return lines.iter().map(prepare).collect();
        }
        let mut contents = Vec::new();
        let mut inserts = Vec::new();
        for (old, new) in crate::compare::replacement_pairs(lines) {
            if let (Some(old), Some(new)) = (old, new)
                && let Some(pieces) = crate::compare::inline_pieces(&lines[old], &lines[new])
            {
                contents.extend(inserts.drain(..).map(prepare));
                contents.push(inline_content(
                    &lines[old],
                    &lines[new],
                    &pieces,
                    self.whitespace,
                    self.tab,
                ));
                continue;
            }
            contents.extend(old.map(|old| prepare(&lines[old])));
            inserts.extend(new.map(|new| &lines[new]));
        }
        contents.extend(inserts.into_iter().map(prepare));
        contents
    }

    // Context runs are bounded by changes or hunk edges. Keep radius lines at each change,
    // then derive the hidden range from original numbering rather than displayed row counts.
    fn context_fold(
        self,
        file: usize,
        hunk: usize,
        source: &crate::Hunk,
        n: usize,
        state: &mut DiffState,
    ) -> Option<(usize, usize, usize)> {
        let radius = self.context?;
        let end = source.lines[n..]
            .iter()
            .position(|line| line.kind != LineKind::Context)
            .map_or(source.lines.len(), |length| n + length);
        let start = n.saturating_add(if n == 0 { 0 } else { radius }).min(end);
        let stop = end
            .saturating_sub(if end == source.lines.len() { 0 } else { radius })
            .max(n);
        if start >= stop {
            return None;
        }
        let first = &source.lines[start];
        let last = &source.lines[stop - 1];
        state.folds.push(ContextFold {
            file,
            hunk,
            old: first.old.unwrap()..last.old.unwrap() + 1,
            new: first.new.unwrap()..last.new.unwrap() + 1,
            document: self.document.id,
            radius,
        });
        Some((state.folds.len() - 1, start, stop))
    }

    /// Expand logical rows into screen rows and rebuild navigation indexes for this width.
    ///
    /// Requires prepared logical rows and cleared screen/navigation vectors. Source indexes point
    /// to the first wrapped row. Split pairs consume the taller side's height; empty glyph ranges
    /// pad shorter continuations without creating extra source lines.
    fn index_screen_rows(self, area: Rect, state: &mut DiffState) {
        state.max_width = 0;

        let mut previous_file = None;
        let mut previous_hunk = None;
        let expanded: Vec<_> = state
            .folds
            .iter()
            .map(|fold| state.expanded.contains(fold))
            .collect();
        // Synthetic controls are a single row. Short labels preserve count and action first.
        for row in &mut state.rows {
            if row.file_header {
                let label = state.file_summaries[row.file].label(
                    !state.collapsed_files.contains(&row.file),
                    usize::from(area.width),
                    self.tab,
                );
                row.left = header(row.file, None, &label, self.tab).left;
            }
            if let Some(index) = row.fold {
                let width = usize::from(area.width);
                let width = width.saturating_sub(self.header_gutter(state.digits, width));
                let label = fold_label(state.folds[index].line_count(), width);
                row.left = header(row.file, row.hunk, &label, self.tab).left;
            }
        }
        // Horizontal scrolling and reveal measure the source pane, never a full-width header.
        state.content_width = self
            .pane_width(area.width, false)
            .saturating_sub(self.gutter_width(state.digits))
            .max(1);
        let mut folded_screen = 0;
        let mut file_screen = 0;
        for (n, row) in state.rows.iter().enumerate() {
            if row.file_header {
                file_screen = state.screen.len();
            } else if state.collapsed_files.contains(&row.file) {
                if let Some(hunk) = row.hunk
                    && previous_hunk != Some(hunk)
                {
                    state.hunks.push((file_screen, row.file, n));
                    previous_hunk = Some(hunk);
                }
                if let Some(line) = row.left.old {
                    state.old_sources.push((row.file, line, file_screen));
                }
                if let Some(line) = row.right.as_ref().unwrap_or(&row.left).new {
                    state.new_sources.push((row.file, line, file_screen));
                }
                continue;
            }
            if let Some(index) = row.fold {
                if expanded[index] {
                    continue;
                }
                folded_screen = state.screen.len();
            }
            if let Some(index) = row.hidden
                && !expanded[index]
            {
                if let Some(line) = row.left.old {
                    state.old_sources.push((row.file, line, folded_screen));
                }
                if let Some(line) = row.right.as_ref().unwrap_or(&row.left).new {
                    state.new_sources.push((row.file, line, folded_screen));
                }
                continue;
            }
            let pane = self.pane_width(area.width, row.header);
            let width = pane
                .saturating_sub(self.row_gutter(row, state.digits, pane))
                .max(1);
            // Title and gap rows stay in place while source scrolls beneath them.
            if !row.file_header && !row.gap && row.fold.is_none() {
                state.max_width = state
                    .max_width
                    .max(row.left.width)
                    .max(row.right.as_ref().map_or(0, |c| c.width));
            }
            let left = segments(
                &row.left,
                width,
                self.wrap && row.fold.is_none() && !row.file_header,
            );
            let right = row
                .right
                .as_ref()
                .map_or_else(Vec::new, |c| segments(c, width, self.wrap));

            // Record boundaries before expansion so jumps land on headers or first continuations.
            let start = state.screen.len();
            if previous_file != Some(row.file) {
                state.files.push(start);
                previous_file = Some(row.file);
                previous_hunk = None;
            }
            if let Some(h) = row.hunk
                && previous_hunk != Some(h)
            {
                state.hunks.push((start, row.file, n));
                previous_hunk = Some(h);
            }
            if let Some(l) = row.left.old {
                state.old_sources.push((row.file, l, start));
            }
            if let Some(l) = row.right.as_ref().unwrap_or(&row.left).new {
                state.new_sources.push((row.file, l, start));
            }
            for i in 0..left.len().max(right.len()) {
                state.screen.push(ScreenRow {
                    row: n,
                    left: left.get(i).cloned().unwrap_or(0..0),
                    right: right.get(i).cloned().unwrap_or(0..0),
                    continuation: i > 0,
                });
            }
        }

        // Source lookup is independent of displayed ordering and uses binary search.
        state.old_sources.sort_unstable();
        state.new_sources.sort_unstable();
    }

    // Equal source widths reserve one separator cell and, at even widths, right-edge padding.
    fn pane_width(self, width: u16, header: bool) -> usize {
        if self.mode == ViewMode::Split && !header {
            usize::from(width.saturating_sub(1)) / 2
        } else {
            usize::from(width)
        }
    }

    fn gutter_width(self, digits: usize) -> usize {
        gutter_width(self.mode, self.numbers, digits)
    }

    // Metadata and gap text aligns with source where there is room, leaving the gutter for a cue.
    fn header_gutter(self, digits: usize, width: usize) -> usize {
        let gutter = self.gutter_width(digits);
        if self.numbers && width >= gutter + 24 {
            gutter
        } else {
            2.min(width)
        }
    }

    fn row_gutter(self, row: &Row, digits: usize, pane: usize) -> usize {
        if row.file_header {
            0
        } else if row.header {
            self.header_gutter(digits, pane)
        } else {
            self.gutter_width(digits).min(pane)
        }
    }
}

/// End of the run of changed lines containing `start`.
fn change_end(lines: &[DiffLine], start: usize) -> usize {
    lines[start..]
        .iter()
        .position(|line| line.kind == LineKind::Context)
        .map_or(lines.len(), |length| start + length)
}

/// Cells before source text. Painting, wrapping, and hit testing share this width.
///
/// Unified gutters hold an edge bar, both numbers, the change marker, and the separator. Split
/// gutters hold an edge bar and one number; the pane already identifies the side. Without numbers,
/// both keep one change marker.
fn gutter_width(mode: ViewMode, numbers: bool, digits: usize) -> usize {
    match mode {
        _ if !numbers => 1,
        ViewMode::Unified => digits * 2 + 7,
        ViewMode::Split => digits + 2,
    }
}

/// Describe lines the input omitted before a hunk, or `None` when there is nothing to say.
///
/// A patch leaves out only unchanged lines, so both sides normally skip the same number.
fn gap_label((old, new): (usize, usize), heading: Option<&str>) -> Option<String> {
    let heading = heading.filter(|heading| !heading.is_empty());
    let omitted = match old.max(new) {
        0 => None,
        1 if old == new => Some("1 unchanged line".into()),
        count if old == new => Some(format!("{count} unchanged lines")),
        _ => Some("lines not shown".into()),
    };
    match (omitted, heading) {
        (Some(omitted), Some(heading)) => Some(format!("{omitted} · {heading}")),
        (omitted, heading) => omitted.or_else(|| heading.map(Into::into)),
    }
}

/// Describe an expandable fold, preserving the count and action as space shrinks.
fn fold_label(count: usize, width: usize) -> String {
    let noun = if count == 1 { "line" } else { "lines" };
    [
        format!("{count} unchanged {noun} · expand"),
        format!("{count} {noun} · expand"),
    ]
    .into_iter()
    .find(|label| label.width() <= width)
    .unwrap_or_else(|| format!("{count} · expand"))
}

impl StatefulWidget for &Diff<'_> {
    type State = DiffState;

    /// Prepare layout, update navigation state, and paint the visible rows.
    ///
    /// Clears symbols and styles throughout `area`, including cells beyond the document. Reuses
    /// cached geometry when possible; changing document identity resets navigation. As with other
    /// Ratatui widgets, `area` must lie within the supplied buffer.
    fn render(self, area: Rect, buf: &mut Buffer, state: &mut DiffState) {
        let full_area = area;
        let area = if self.show_stats && area.height != 0 {
            Rect::new(
                area.x,
                area.y.saturating_add(1),
                area.width,
                area.height - 1,
            )
        } else {
            area
        };
        // Reserve the header's capacity before clamping or resolving reveals. Using a stable
        // content height avoids changing page sizes as natural headers enter the viewport.
        let sticky = self.sticky_file_headers && area.height >= 2;
        let layout_area = Rect {
            height: area.height - u16::from(sticky),
            ..area
        };
        self.prepare(layout_area, state);
        let reveal = if state.reveal_selection {
            state.selection.map(|selection| selection.focus.position)
        } else if state.search.reveal {
            state
                .search
                .active
                .map(|index| state.search.matches[index].position)
        } else {
            None
        };
        if let Some(position) = reveal
            && state.expand_source(position)
        {
            self.prepare(layout_area, state);
            if !state.reveal_selection {
                state.search.reveal = true;
            }
        }
        if std::mem::take(&mut state.reveal_selection) {
            state.search.reveal = false;
            if let Some(selection) = state.selection {
                state.reveal_boundary(selection.focus.position, selection.focus.byte, true);
            }
        } else {
            state.reveal_match();
        }
        state.sticky_header = if sticky {
            state.screen.get(state.offset).and_then(|screen| {
                let row = &state.rows[screen.row];
                (!row.file_header).then(|| state.files[row.file])
            })
        } else {
            None
        };
        state.sticky_reserved = sticky;
        state.rendered = Some((area, state.offset, state.horizontal));
        buf.set_style(full_area, self.theme.context);
        for y in full_area.y..full_area.bottom() {
            for x in full_area.x..full_area.right() {
                buf[(x, y)].reset();
                buf[(x, y)].set_style(self.theme.context);
            }
        }
        if self.show_stats && full_area.height != 0 {
            buf.set_stringn(
                full_area.x,
                full_area.y,
                &state.statistics,
                usize::from(full_area.width),
                self.theme.header,
            );
            self.color_counts(
                buf,
                full_area.x,
                full_area.y,
                usize::from(full_area.width),
                &state.statistics,
                0,
            );
        }
        let pinned = state.sticky_header.map(|header| &state.screen[header]);
        let content = state.screen.iter().skip(state.offset);
        for (y, screen) in pinned
            .into_iter()
            .chain(content)
            .take(usize::from(area.height))
            .enumerate()
        {
            let row = &state.rows[screen.row];
            let pane_width = self.pane_width(area.width, row.header);
            let gutter = self.row_gutter(row, state.digits, pane_width);
            let width = pane_width.saturating_sub(gutter);
            let py = area.y + y as u16;
            let header_style = if row.file_header {
                self.theme.title
            } else if row.fold.is_some() || row.gap {
                self.theme.gap
            } else {
                self.theme.header
            };
            let painter = Diff {
                theme: DiffTheme {
                    header: header_style,
                    ..self.theme
                },
                ..*self
            };
            painter.draw(
                &row.left,
                screen,
                area.x,
                py,
                pane_width,
                gutter,
                width,
                row.header,
                Side::Old,
                buf,
                state,
            );
            if row.file_header {
                let summary = &state.file_summaries[row.file];
                self.draw_title(&row.left, summary, area.x, py, usize::from(area.width), buf);
            } else if row.header {
                self.draw_header_gutter(row, screen, area, py, gutter, state.digits, buf);
            }
            if let Some(right) = &row.right {
                let x = area.x + pane_width as u16;
                if x < area.right() {
                    buf[(x, py)].set_symbol("│").set_style(self.theme.separator);
                }
                let right_x = x.saturating_add(1);
                let right_pane = usize::from(area.right().saturating_sub(right_x));
                self.draw(
                    right,
                    screen,
                    right_x,
                    py,
                    right_pane,
                    gutter,
                    width,
                    false,
                    Side::New,
                    buf,
                    state,
                );
            }
        }
    }
}

impl Diff<'_> {
    /// Finish a title bar: dim the directory, then paint counts and the meter at the right edge.
    fn draw_title(
        self,
        path: &Content,
        summary: &FileSummary,
        x: u16,
        y: u16,
        width: usize,
        buf: &mut Buffer,
    ) {
        let title = self.theme.context.patch(self.theme.title);
        let name = path
            .glyphs
            .iter()
            .rfind(|glyph| &path.text[glyph.text.clone()] == "/")
            .map_or(2, |glyph| glyph.column + 1);
        // Dimming a palette color on the bar can make it unreadable; lighter weight is enough
        // there.
        let quiet = match (title.fg, title.bg) {
            (Some(Color::Rgb(..)), Some(Color::Rgb(..))) => fade_style(title, 4, 5),
            _ => title,
        }
        .remove_modifier(Modifier::BOLD);
        for column in 0..name.min(width) {
            buf[(x + column as u16, y)].set_style(quiet);
        }
        // Without distinct colors the meter carries no information.
        let meter = summary
            .meter(width)
            .filter(|_| self.theme.insert.fg != self.theme.delete.fg);
        let meter_width = if meter.is_some() { METER + 1 } else { 0 };
        let start = width.saturating_sub(summary.changes.width() + meter_width + 1);
        let start = start.max(path.width + 1);
        if start >= width {
            return;
        }
        buf.set_stringn(
            x + start as u16,
            y,
            &summary.changes,
            width - start,
            self.theme.title,
        );
        self.color_counts(buf, x, y, width, &summary.changes, start);
        let Some(inserted) = meter else {
            return;
        };
        let start = start + summary.changes.width() + 1;
        for cell in 0..METER.min(width.saturating_sub(start)) {
            let side = if cell < inserted {
                self.theme.insert
            } else {
                self.theme.delete
            };
            if let Some(fg) = side.fg {
                buf[(x + (start + cell) as u16, y)]
                    .set_symbol("■")
                    .set_fg(fg);
            }
        }
    }

    /// Paint the omission cue and continue the separator through a metadata or gap row.
    ///
    /// In split view the label spans both panes, so the separator yields to text that crosses it.
    #[allow(clippy::too_many_arguments)] // Geometry is explicit at the cell-writing boundary.
    fn draw_header_gutter(
        self,
        row: &Row,
        screen: &ScreenRow,
        area: Rect,
        y: u16,
        gutter: usize,
        digits: usize,
        buf: &mut Buffer,
    ) {
        let aligned = self.numbers && gutter == self.gutter_width(digits);
        let omits = row.gap || row.fold.is_some();
        if omits && !screen.continuation && gutter != 0 {
            let column = match self.mode {
                ViewMode::Unified if aligned => digits * 2 + 1,
                ViewMode::Split if aligned => digits,
                _ => 0,
            };
            buf[(area.x + column as u16, y)].set_symbol("⋯");
        }
        let separator = match self.mode {
            ViewMode::Unified if aligned => gutter - 2,
            ViewMode::Split => self.pane_width(area.width, false),
            ViewMode::Unified => return,
        };
        let neighborhood = separator.saturating_sub(1)..=separator + 1;
        let clear = neighborhood
            .filter(|&column| column < usize::from(area.width))
            .all(|column| buf[(area.x + column as u16, y)].symbol() == " ");
        if separator < usize::from(area.width) && clear {
            buf[(area.x + separator as u16, y)]
                .set_symbol("│")
                .set_style(self.theme.separator);
        }
    }

    /// Color only count tokens, retaining the header background and modifiers.
    ///
    /// File paths are excluded by the caller, so `+` or `−` in a path cannot acquire diff colors.
    /// Foregrounds come from line roles; tinted source-row backgrounds do not leak into headers.
    fn color_counts(
        self,
        buf: &mut Buffer,
        x: u16,
        y: u16,
        width: usize,
        text: &str,
        start: usize,
    ) {
        let mut column = start;
        for token in text.split_inclusive(' ') {
            let foreground = if token.starts_with('+') {
                self.theme.insert.fg
            } else if token.starts_with('−') {
                self.theme.delete.fg
            } else {
                None
            };
            if let Some(fg) = foreground {
                for cell in column..(column + token.trim_end().width()).min(width) {
                    buf[(x + cell as u16, y)].set_fg(fg);
                }
            }
            column += token.width();
        }
    }

    // Paint one pane's glyph range. x/y are buffer coordinates; pane/gutter/width are cell counts.
    // The segment indexes prepared glyphs. Geometry comes from the same layout used for wrapping.
    #[allow(clippy::too_many_arguments)] // Geometry is explicit at the sole cell-writing boundary.
    fn draw(
        self,
        content: &Content,
        screen: &ScreenRow,
        x: u16,
        y: u16,
        pane: usize,
        gutter: usize,
        width: usize,
        header: bool,
        side: Side,
        buf: &mut Buffer,
        state: &DiffState,
    ) {
        let segment = match side {
            Side::Old => &screen.left,
            Side::New => &screen.right,
        };
        let missing = content.old.is_none() && content.new.is_none();
        let style = if header {
            self.theme.header
        } else if missing {
            self.theme.empty
        } else {
            match content.kind {
                LineKind::Context => self.theme.context,
                LineKind::Insert => self.theme.insert,
                LineKind::Delete => self.theme.delete,
            }
        };
        if pane == 0 || x >= buf.area.right() {
            return;
        }
        for dx in 0..pane.min(usize::from(buf.area.right() - x)) {
            buf[(x + dx as u16, y)].set_style(style);
        }
        if !header && !(screen.continuation && segment.is_empty()) {
            let marker = match content.kind {
                LineKind::Context if content.inline.is_some() => '~',
                LineKind::Context => ' ',
                LineKind::Insert => '+',
                LineKind::Delete => '-',
            };
            let number = |n: Option<usize>, side: Side| {
                let Some(n) = n else {
                    return " ".repeat(state.digits);
                };
                if screen.continuation {
                    // Unified context has two numbers but needs only one continuation cue.
                    if self.mode == ViewMode::Unified && side == Side::Old && content.new.is_some()
                    {
                        " ".repeat(state.digits)
                    } else {
                        format!("{:>w$}", "↪", w = state.digits)
                    }
                } else {
                    format!("{n:>w$}", w = state.digits)
                }
            };
            let numbers = match self.mode {
                _ if !self.numbers => String::new(),
                ViewMode::Unified => format!(
                    " {} {}",
                    number(content.old, Side::Old),
                    number(content.new, Side::New)
                ),
                ViewMode::Split if side == Side::Old => {
                    format!(" {}", number(content.old, side))
                }
                ViewMode::Split => format!(" {}", number(content.new, side)),
            };
            let changed = match content.kind {
                LineKind::Context => None,
                LineKind::Insert => Some(self.theme.insert_gutter),
                LineKind::Delete => Some(self.theme.delete_gutter),
            };
            let row_style = self.theme.context.patch(style);
            let number_style = row_style
                .patch(self.theme.gutter)
                .patch(changed.unwrap_or_default());
            // The tint stops at the separator, or one cell before split source.
            let separator = (self.numbers && self.mode == ViewMode::Unified)
                .then(|| self.gutter_width(state.digits) - 2);
            if self.numbers {
                let tinted = separator.unwrap_or(gutter).min(gutter);
                for column in 0..tinted {
                    buf[(x + column as u16, y)].set_style(number_style);
                }
            }
            buf.set_stringn(x, y, numbers, gutter, number_style);
            if content.inline.is_some() && self.numbers {
                // Each number belongs to one side of the change, so tint them separately.
                let middle = state.digits + 1;
                let sides = [
                    (0..middle, self.theme.delete, self.theme.delete_gutter),
                    (
                        middle..gutter.min(state.digits * 2 + 5),
                        self.theme.insert,
                        self.theme.insert_gutter,
                    ),
                ];
                for (columns, line, tint) in sides {
                    let style = row_style.patch(line).patch(self.theme.gutter).patch(tint);
                    for column in columns.start..columns.end.min(gutter) {
                        buf[(x + column as u16, y)].set_style(style);
                    }
                }
            }
            if screen.continuation {
                for column in 0..gutter {
                    let cell = &mut buf[(x + column as u16, y)];
                    if cell.symbol() == "↪" {
                        cell.set_style(ghost_style(number_style, 2));
                    }
                }
            }
            // Markers take the row's foreground over the gutter's tint.
            let marker_style = Style {
                bg: number_style.bg,
                ..row_style
            };
            let marker_column = match self.mode {
                _ if !self.numbers => Some(0),
                ViewMode::Unified => Some(state.digits * 2 + 3),
                ViewMode::Split => None,
            };
            if self.numbers && changed.is_some() && gutter > 0 {
                buf[(x, y)].set_symbol("▌").set_style(marker_style);
            }
            if let Some(column) = marker_column.filter(|&column| column < gutter) {
                let cell = &mut buf[(x + column as u16, y)];
                let tint = cell.bg;
                cell.reset();
                cell.set_char(marker)
                    .set_style(if content.inline.is_some() {
                        row_style.bg(tint)
                    } else if self.numbers {
                        marker_style
                    } else {
                        row_style
                    });
            }
            if let Some(column) = separator.filter(|&column| column < gutter) {
                buf[(x + column as u16, y)]
                    .set_symbol("│")
                    .set_style(row_style.patch(self.theme.separator));
            }
        }
        if width == 0 || segment.is_empty() {
            return;
        }

        // Wrapped segments start at their own column; unwrapped segments share the viewport offset.
        let synthetic = &state.rows[screen.row];
        let base = if synthetic.fold.is_some() || synthetic.gap || synthetic.file_header {
            0
        } else if self.wrap {
            content.glyphs[segment.start].column
        } else {
            state.horizontal
        };
        let selected_line = state.selection.and_then(|selection| {
            let selected_side = selection.anchor.position.side;
            if self.mode == ViewMode::Split && selected_side != side {
                return None;
            }
            let number = match selected_side {
                Side::Old => content.old,
                Side::New => content.new,
            }?;
            Some((
                selection,
                SourcePosition {
                    file: state.rows[screen.row].file,
                    side: selected_side,
                    line: number,
                },
            ))
        });
        // Skip off-screen glyphs by column, then draw only complete graphemes inside the pane.
        let first = content.glyphs[segment.clone()].partition_point(|g| g.column + g.width <= base)
            + segment.start;
        let row = &state.rows[screen.row];
        let source_side = if self.mode == ViewMode::Unified && content.new.is_some() {
            Side::New
        } else {
            side
        };
        let source_line = match source_side {
            Side::Old => content.old,
            Side::New => content.new,
        };
        let candidates = |side, line: Option<usize>| {
            line.map_or(&[][..], |line| {
                let file = row.file;
                state.search.indexes(SourcePosition { file, side, line })
            })
        };
        let primary = candidates(source_side, source_line);
        // Unified context can be found through either selected side, and an inline change through
        // both. Split panes and one-sided lines search only their own side.
        let secondary = if self.mode == ViewMode::Unified
            && source_side == Side::New
            && (primary.is_empty() || content.inline.is_some())
        {
            candidates(Side::Old, content.old)
        } else {
            &[]
        };
        let searches = [(source_side, primary), (Side::Old, secondary)];
        #[cfg(any(feature = "syntax", feature = "syntax-fancy"))]
        let syntax = source_line.map_or(&[][..], |line| {
            self.syntax.map_or(&[][..], |styles| {
                styles.line(SourcePosition {
                    file: row.file,
                    side: source_side,
                    line,
                })
            })
        });
        #[cfg(any(feature = "syntax", feature = "syntax-fancy"))]
        let mut syntax_index = content.glyphs[first..]
            .iter()
            .find(|glyph| glyph.side.is_none())
            .and_then(|glyph| glyph.bytes.as_ref())
            .map_or(0, |bytes| {
                syntax.partition_point(|span| span.bytes.end <= bytes.start)
            });
        for glyph in &content.glyphs[first..segment.end] {
            if glyph.column < base {
                continue;
            } // A clipped wide grapheme is left blank.
            let column = glyph.column - base;
            if column + glyph.width > width {
                break;
            }
            // Within an inline change, the word itself shows which side it came from.
            let style = match glyph.side {
                Some(Side::Old) => self.theme.context.patch(self.theme.delete),
                Some(Side::New) => self.theme.context.patch(self.theme.insert),
                None => style,
            };
            #[cfg(any(feature = "syntax", feature = "syntax-fancy"))]
            let syntax_bytes = glyph.bytes.as_ref().filter(|_| glyph.side.is_none());
            #[cfg(any(feature = "syntax", feature = "syntax-fancy"))]
            let style = syntax_bytes.map_or(style, |bytes| {
                while syntax
                    .get(syntax_index)
                    .is_some_and(|span| span.bytes.end <= bytes.start)
                {
                    syntax_index += 1;
                }
                syntax
                    .get(syntax_index)
                    .filter(|span| span.bytes.start < bytes.end)
                    .map_or(style, |span| style.patch(span.style))
            });
            let emphasized = if content.kind == LineKind::Insert || glyph.side == Some(Side::New) {
                self.theme.insert_word
            } else {
                self.theme.delete_word
            };
            let style = if self.words && glyph.emphasized {
                style.patch(emphasized)
            } else {
                style
            };
            let style = if glyph.side == Some(Side::Old) && self.sides_look_alike() {
                style.add_modifier(Modifier::CROSSED_OUT)
            } else {
                style
            };
            let style = if glyph.whitespace_marker {
                ghost_style(self.theme.context.patch(style), 4)
            } else {
                style
            };
            let mut search_style = None;
            for (side, candidates) in searches.iter().filter(|(_, found)| !found.is_empty()) {
                let Some(bytes) = content.bytes(glyph, *side) else {
                    continue;
                };
                let end = candidates.partition_point(|&(_, _, _, n)| {
                    state.search.matches[n].bytes.end <= bytes.start
                });
                let mut hits = candidates[end..]
                    .iter()
                    .map(|&(_, _, _, n)| n)
                    .take_while(|&n| state.search.matches[n].bytes.start < bytes.end)
                    .peekable();
                if hits.peek().is_none() {
                    continue;
                }
                if hits.any(|n| state.search.active == Some(n)) {
                    search_style = Some(self.theme.search_active);
                    break;
                }
                search_style = Some(self.theme.search_match);
            }
            let style = search_style.map_or(style, |highlight| style.patch(highlight));
            let style = if selected_line.is_some_and(|(selection, position)| {
                content
                    .bytes(glyph, position.side)
                    .is_some_and(|bytes| selection.intersects(position, &bytes))
            }) {
                style.patch(self.selection_style)
            } else {
                style
            };
            buf.set_stringn(
                x + (gutter + column) as u16,
                y,
                &content.text[glyph.text.clone()],
                glyph.width,
                style,
            );
            // Ratatui resets wide-grapheme continuation cells while writing the symbol.
            for cell in 0..glyph.width {
                buf[(x + (gutter + column + cell) as u16, y)].set_style(style);
            }
        }
    }
}

impl Diff<'_> {
    /// Whether the theme gives removed and added words the same style, as monochrome does.
    fn sides_look_alike(self) -> bool {
        let word = |line: Style, word| if self.words { line.patch(word) } else { line };
        word(self.theme.delete, self.theme.delete_word)
            == word(self.theme.insert, self.theme.insert_word)
    }
}

// Synthetic cues recede toward their composed background. RGB colors make the fraction explicit;
// palette-owned colors retain the terminal's dim treatment because their actual RGB is unknown.
fn ghost_style(style: Style, divisor: u16) -> Style {
    fade_style(style, 1, divisor)
}

// Keep `part / whole` of an RGB foreground over its background.
fn fade_style(style: Style, part: u16, whole: u16) -> Style {
    let (Some(Color::Rgb(r, g, b)), Some(Color::Rgb(br, bg, bb))) = (style.fg, style.bg) else {
        return style.add_modifier(Modifier::DIM);
    };
    let blend = |foreground: u8, background: u8| {
        ((u16::from(foreground) * part + u16::from(background) * (whole - part)) / whole) as u8
    };
    style.fg(Color::Rgb(blend(r, br), blend(g, bg), blend(b, bb)))
}

// Padding content has no source identity, marker, or missing-newline annotation.
fn empty() -> Content {
    Content {
        text: String::new(),
        glyphs: Box::default(),
        kind: LineKind::Context,
        old: None,
        new: None,
        width: 0,
        inline: None,
    }
}

// Headers span both panes and reuse control escaping without source numbers or whitespace marks.
fn header(file: usize, hunk: Option<usize>, text: &str, tab: usize) -> Row {
    let line = DiffLine::new(LineKind::Context, None, None, text);
    Row {
        file,
        hunk,
        left: content(&line, false, tab),
        right: None,
        header: true,
        fold: None,
        hidden: None,
        gap: false,
        file_header: false,
    }
}

/// Convert source graphemes to display glyphs with cumulative terminal-cell columns.
///
/// `tab` must be nonzero. Tabs expand to the next stop, controls become visible escapes, and
/// standalone zero-width clusters receive a dotted-circle base. Source highlight byte ranges are
/// mapped before expansion; wrapping and clipping then share the prepared geometry.
fn content(line: &DiffLine, whitespace: bool, tab: usize) -> Content {
    let mut display = Display::new(whitespace, tab);
    // Validated highlights are ordered and non-overlapping, so a forward cursor finds every range
    // intersecting each grapheme without rescanning earlier ranges.
    let ranges = line.highlights.as_deref().unwrap_or_default();
    let mut next = 0;
    display.push(&line.text, 0, None, |bytes| {
        while ranges.get(next).is_some_and(|r| r.end <= bytes.start) {
            next += 1;
        }
        ranges[next..]
            .iter()
            .take_while(|r| r.start < bytes.end)
            .any(|r| r.end > bytes.start)
    });
    if !line.terminated && (line.old.is_some() || line.new.is_some()) {
        display.push_final_newline();
    }
    display.finish(line.kind, line.old, line.new, None)
}

/// Show a deletion and its insertion as one line, in the order of `pieces`.
fn inline_content(
    old: &DiffLine,
    new: &DiffLine,
    pieces: &[InlinePiece],
    whitespace: bool,
    tab: usize,
) -> Content {
    let mut display = Display::new(whitespace, tab);
    let mut shared = Vec::new();
    for piece in pieces {
        match piece {
            InlinePiece::Shared(a, b) => {
                shared.push((b.start, a.start));
                display.push(&new.text[b.clone()], b.start, None, |_| false);
            }
            InlinePiece::Changed(side, range) => {
                let line = match side {
                    Side::Old => old,
                    Side::New => new,
                };
                display.push(&line.text[range.clone()], range.start, Some(*side), |_| {
                    true
                });
            }
        }
    }
    // Only lines that agree about their final newline are combined.
    if !new.terminated {
        display.push_final_newline();
    }
    display.finish(LineKind::Context, old.old, new.new, Some(shared.into()))
}

/// Display glyphs collected from left to right.
struct Display {
    text: String,
    glyphs: Vec<Glyph>,
    column: usize,
    whitespace: bool,
    tab: usize,
}

impl Display {
    fn new(whitespace: bool, tab: usize) -> Self {
        Self {
            text: String::new(),
            glyphs: Vec::new(),
            column: 0,
            whitespace,
            tab,
        }
    }

    /// Append source text that starts at byte `start` of its line.
    fn push(
        &mut self,
        source: &str,
        start: usize,
        side: Option<Side>,
        mut emphasized: impl FnMut(&Range<usize>) -> bool,
    ) {
        let whitespace = self.whitespace;
        let stored = self.text.len();
        self.text.push_str(source);
        for (byte, g) in source.grapheme_indices(true) {
            let bytes = start + byte..start + byte + g.len();
            let mut glyph = Glyph {
                text: stored + byte..stored + byte + g.len(),
                emphasized: emphasized(&bytes),
                bytes: Some(bytes),
                column: self.column,
                width: 1,
                whitespace_marker: false,
                side,
            };
            if g == "\t" {
                for n in 0..self.tab - self.column % self.tab {
                    let marker = whitespace && n == 0;
                    let text = if marker { "→" } else { " " };
                    self.glyphs.push(Glyph {
                        text: append_glyph_text(&mut self.text, text),
                        bytes: glyph.bytes.clone(),
                        column: self.column,
                        whitespace_marker: marker,
                        ..glyph
                    });
                    self.column += 1;
                }
                continue;
            }
            if g.chars().any(char::is_control) {
                let escaped = g
                    .chars()
                    .map(|c| {
                        if c.is_control() {
                            format!("\\u{{{:x}}}", c as u32)
                        } else {
                            c.to_string()
                        }
                    })
                    .collect::<String>();
                glyph.text = append_glyph_text(&mut self.text, &escaped);
            } else if whitespace && g == " " {
                glyph.text = append_glyph_text(&mut self.text, "·");
                glyph.whitespace_marker = true;
            }
            glyph.width = self.text[glyph.text.clone()].width();
            // A standalone zero-width cluster must not attach to the gutter or previous cell.
            if glyph.width == 0 {
                glyph.text = append_glyph_text(&mut self.text, &format!("◌{g}"));
                glyph.width = 1;
            }
            self.column += glyph.width;
            self.glyphs.push(glyph);
        }
    }

    /// Append end-of-file notation, which is presentation only and has no source range.
    fn push_final_newline(&mut self) {
        for g in " ⏎".graphemes(true) {
            let width = g.width();
            self.glyphs.push(Glyph {
                text: append_glyph_text(&mut self.text, g),
                bytes: None,
                column: self.column,
                width,
                emphasized: false,
                whitespace_marker: false,
                side: None,
            });
            self.column += width;
        }
    }

    fn finish(
        self,
        kind: LineKind,
        old: Option<usize>,
        new: Option<usize>,
        inline: Option<Box<[(usize, usize)]>>,
    ) -> Content {
        Content {
            text: self.text,
            // Completed glyph geometry never grows. Discard preparation's geometric Vec slack.
            glyphs: self.glyphs.into_boxed_slice(),
            kind,
            old,
            new,
            width: self.column,
            inline,
        }
    }
}

// Appended display text cannot change the byte offsets of the immutable source prefix.
fn append_glyph_text(text: &mut String, glyph: &str) -> Range<usize> {
    let start = text.len();
    text.push_str(glyph);
    start..text.len()
}

/// Greedily pack whole glyphs into ranges of glyph indexes.
///
/// Empty content still produces one range, preserving blank source lines. A glyph wider than the
/// pane occupies a row by itself; drawing leaves it blank without splitting it or stalling.
/// With wrapping disabled, the single returned range covers all glyphs.
fn segments(content: &Content, width: usize, wrap: bool) -> Vec<Range<usize>> {
    if !wrap || content.glyphs.is_empty() {
        return std::iter::once(0..content.glyphs.len()).collect();
    }
    let mut out = Vec::new();
    let mut start = 0;
    let mut used = 0;
    for (i, glyph) in content.glyphs.iter().enumerate() {
        if used > 0 && used + glyph.width > width {
            out.push(start..i);
            start = i;
            used = 0;
        }
        used += glyph.width;
    }
    out.push(start..content.glyphs.len());
    out
}

#[cfg(test)]
mod glyph_memory_tests {
    use super::*;

    #[test]
    fn prepared_long_unicode_line_has_bounded_text_storage() {
        let source = "界e\u{301}👩‍💻 hello".repeat(10_000);
        let mut line = DiffLine::new(LineKind::Insert, None, Some(1), &source);
        line.terminated = true;
        let prepared = content(&line, false, 4);
        let displayed: String = prepared
            .glyphs
            .iter()
            .map(|glyph| &prepared.text[glyph.text.clone()])
            .collect();
        assert_eq!(displayed, source);
        assert!(prepared.text.capacity() <= source.len() * 2);
        assert_eq!(prepared.width, source.width());
    }

    #[test]
    fn transformed_glyphs_preserve_source_ranges_and_units() {
        let source = "\u{301}\t界e\u{301}👩‍💻 \u{1}";
        let mut line = DiffLine::new(LineKind::Insert, None, Some(1), source);
        line.terminated = false;
        let prepared = content(&line, true, 4);
        let displayed: String = prepared
            .glyphs
            .iter()
            .map(|glyph| &prepared.text[glyph.text.clone()])
            .collect();
        assert_eq!(displayed, "◌\u{301}→  界e\u{301}👩‍💻·\\u{1} ⏎");
        let tab: Vec<_> = prepared
            .glyphs
            .iter()
            .filter(|g| g.bytes == Some(2..3))
            .collect();
        assert_eq!(tab.len(), 3);
        assert!(tab.iter().all(|g| g.width == 1));
        let emoji = prepared
            .glyphs
            .iter()
            .find(|g| g.bytes == Some(9..20))
            .unwrap();
        assert_eq!(emoji.width, 2);
        assert_eq!(&prepared.text[emoji.text.clone()], "👩‍💻");
        let control = prepared
            .glyphs
            .iter()
            .find(|g| g.bytes == Some(21..22))
            .unwrap();
        assert_eq!(control.width, 5);
        assert_eq!(&prepared.text[control.text.clone()], "\\u{1}");
        assert_eq!(
            prepared.glyphs.iter().filter(|g| g.bytes.is_none()).count(),
            2
        );
    }
}
