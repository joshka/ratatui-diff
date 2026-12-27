//! Comparison stays outside frame rendering.
use std::ops::Range;

use similar::{ChangeTag, DiffTag, TextDiff};
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

use crate::{DiffDocument, DiffFile, DiffLine, Hunk, LineKind, Side};

impl DiffDocument {
    /// Compare two UTF-8 texts with three context lines and generic source labels.
    ///
    /// Equivalent to [`compare`](Self::compare) with `context = 3`.
    ///
    /// # Example
    ///
    /// ```
    /// use ratatui_diff::DiffDocument;
    ///
    /// let document = DiffDocument::from_text("hello\n", "hello world\n");
    /// assert_eq!(document.files().len(), 1);
    /// assert_eq!(document.files()[0].hunks.len(), 1);
    /// ```
    pub fn from_text(old: &str, new: &str) -> Self {
        Self::compare(old, new, 3)
    }
    /// Compare texts with a caller-selected number of context lines.
    ///
    /// Returns one file labelled `old` and `new`, even for identical or empty inputs. Identical
    /// inputs have no hunks. `context` controls unchanged lines around edits; zero shows only
    /// changed lines, and nearby edits may share a hunk.
    ///
    /// Use `usize::MAX` to retain all source lines when the inputs differ. Context is clamped to
    /// the larger input's line count before grouping, so this does not allocate artificial lines.
    /// Retained context remains available for search and source-text extraction. Smaller context
    /// counts discard omitted lines; the document cannot later recover them. Identical inputs
    /// still have no hunks, even with `usize::MAX`.
    ///
    /// When an insertion or deletion could sit in several equivalent places, blank lines and
    /// indentation decide, as with Git's `--indent-heuristic`. An added function is shown whole
    /// rather than borrowing its neighbor's attribute or closing brace.
    ///
    /// CRLF and final-newline differences participate in comparison. Replacement lines use bounded,
    /// monotonic similarity pairing for word highlights and split presentation. Oversized runs
    /// fall back to source order. Words end at punctuation, so `state.next` to `state.last`
    /// highlights only `next` and `last`. Changed words separated only by whitespace share one
    /// highlight range, and changed indentation is highlighted only when nothing else changed.
    /// Dissimilar and large pairs fall back to whole-line styling.
    ///
    /// Computation is synchronous; prepare large inputs outside the UI event loop.
    ///
    /// # Example
    ///
    /// ```
    /// use ratatui_diff::DiffDocument;
    ///
    /// let document = DiffDocument::compare("same\nbefore\n", "same\nafter\n", 0);
    /// assert_eq!(document.files()[0].hunks[0].old, 2..3);
    /// ```
    pub fn compare(old: &str, new: &str, context: usize) -> Self {
        let diff = TextDiff::configure()
            .indent_heuristic(true)
            .diff_lines(old, new);
        let mut hunks = Vec::new();
        let context = context.min(old.lines().count().max(new.lines().count()));
        for group in diff.grouped_ops(context) {
            let mut lines = Vec::new();
            let first = &group[0];
            let last = &group[group.len() - 1];
            let old_start = first.old_range().start;
            let old_end = last.old_range().end;
            let new_start = first.new_range().start;
            let new_end = last.new_range().end;
            // Empty sides identify the preceding line, as unified hunk headers do.
            let old_range = if old_start == old_end {
                old_start..old_start
            } else {
                old_start + 1..old_end + 1
            };
            let new_range = if new_start == new_end {
                new_start..new_start
            } else {
                new_start + 1..new_end + 1
            };
            for op in &group {
                for c in diff.iter_changes(op) {
                    let kind = match c.tag() {
                        ChangeTag::Equal => LineKind::Context,
                        ChangeTag::Delete => LineKind::Delete,
                        ChangeTag::Insert => LineKind::Insert,
                    };
                    lines.push(DiffLine::new(
                        kind,
                        c.old_index().map(|n| n + 1),
                        c.new_index().map(|n| n + 1),
                        c.value(),
                    ));
                }
            }
            refine(&mut lines);
            hunks.push(Hunk {
                old: old_range,
                new: new_range,
                heading: None,
                lines,
            });
        }
        Self {
            files: vec![DiffFile {
                old_path: Some("old".into()),
                new_path: Some("new".into()),
                metadata: Vec::new(),
                binary: false,
                hunks,
            }],
            id: crate::model::next_id(),
        }
    }
}
/// Longest run of changed lines that gets word comparison.
pub(crate) const MAX_REFINED_LINES: usize = 256;

#[derive(Clone, Copy)]
enum AlignmentStep {
    Pair,
    SkipOld,
    SkipNew,
}

/// Pair one context-free replacement run; indexes refer to the original hunk slice.
///
/// Both refinement and split layout use this decision, including its bounded fallback.
pub(crate) fn replacement_pairs(lines: &[DiffLine]) -> Vec<(Option<usize>, Option<usize>)> {
    let deletes: Vec<_> = (0..lines.len())
        .filter(|&i| lines[i].kind == LineKind::Delete)
        .collect();
    let inserts: Vec<_> = (0..lines.len())
        .filter(|&i| lines[i].kind == LineKind::Insert)
        .collect();
    let source_order = || {
        (0..deletes.len().max(inserts.len()))
            .map(|i| (deletes.get(i).copied(), inserts.get(i).copied()))
            .collect()
    };

    // Bound preparation before tokenizing. The pair-work estimate also bounds all sorted
    // multiset intersections, independently of how similar the candidate lines are.
    if deletes.is_empty() || inserts.is_empty() {
        return source_order();
    }
    let bytes: usize = lines.iter().map(|line| line.text.len()).sum();
    let work = deletes
        .len()
        .saturating_mul(inserts.len())
        .saturating_mul(bytes);
    if lines.len() > MAX_REFINED_LINES || bytes > 32768 || work > 1_048_576 {
        return source_order();
    }
    let grams: Vec<_> = lines.iter().map(|line| bigrams(&line.text)).collect();
    let width = inserts.len() + 1;
    let mut scores = vec![0u32; (deletes.len() + 1) * width];
    let mut choices = vec![AlignmentStep::SkipOld; scores.len()];
    // Solve suffixes so traceback starts at the earliest source lines. Equal-score decisions
    // prefer a pair, then an old-side gap: repeated lines therefore have stable early partners.
    for a in (0..deletes.len()).rev() {
        for b in (0..inserts.len()).rev() {
            let index = a * width + b;
            let down = scores[index + width];
            let right = scores[index + 1];
            let reward = similarity(&grams[deletes[a]], &grams[inserts[b]]).saturating_sub(500);
            let paired = scores[index + width + 1] + u32::from(reward);
            if reward > 0 && paired >= down.max(right) {
                scores[index] = paired;
                choices[index] = AlignmentStep::Pair;
            } else if down >= right {
                scores[index] = down;
                choices[index] = AlignmentStep::SkipOld;
            } else {
                scores[index] = right;
                choices[index] = AlignmentStep::SkipNew;
            }
        }
    }

    let mut pairs = Vec::new();
    let (mut a, mut b) = (0, 0);
    let (mut old_start, mut new_start) = (0, 0);
    while a < deletes.len() && b < inserts.len() {
        match choices[a * width + b] {
            AlignmentStep::Pair => {
                append_source_order(&mut pairs, &deletes[old_start..a], &inserts[new_start..b]);
                pairs.push((Some(deletes[a]), Some(inserts[b])));
                a += 1;
                b += 1;
                old_start = a;
                new_start = b;
            }
            AlignmentStep::SkipOld => a += 1,
            AlignmentStep::SkipNew => b += 1,
        }
    }
    // Similarity supplies anchors, not evidence that remaining lines are unrelated. Preserve
    // familiar source-order replacements inside each gap (including completely dissimilar runs).
    append_source_order(&mut pairs, &deletes[old_start..], &inserts[new_start..]);
    pairs
}

fn append_source_order(
    pairs: &mut Vec<(Option<usize>, Option<usize>)>,
    deletes: &[usize],
    inserts: &[usize],
) {
    for i in 0..deletes.len().max(inserts.len()) {
        pairs.push((deletes.get(i).copied(), inserts.get(i).copied()));
    }
}

fn bigrams(text: &str) -> Vec<(char, char)> {
    let mut previous = '\0';
    let mut grams = Vec::new();
    for ch in text.trim().chars() {
        grams.push((previous, ch));
        previous = ch;
    }
    grams.sort_unstable();
    grams
}

// Dice overlap retains Unicode scalar values and duplicate counts. Sorted bigrams avoid
// randomized hashes and expensive per-candidate edit-distance calculations.
fn similarity(left: &[(char, char)], right: &[(char, char)]) -> u16 {
    if left.is_empty() && right.is_empty() {
        return 1000;
    }
    let (mut a, mut b, mut common) = (0, 0, 0);
    while a < left.len() && b < right.len() {
        match left[a].cmp(&right[b]) {
            std::cmp::Ordering::Less => a += 1,
            std::cmp::Ordering::Greater => b += 1,
            std::cmp::Ordering::Equal => {
                common += 1;
                a += 1;
                b += 1;
            }
        }
    }
    (2000 * common / (left.len() + right.len())) as u16
}

/// Fill missing highlights within context-free replacement runs.
///
/// Use the same replacement pairing as split layout. Limit each run to 256 lines and each pair to a
/// combined 8 KiB / 2,048 tokens. Unmatched, dissimilar, or over-limit lines retain their existing
/// highlights; `None` renders with whole-line styling. Explicit ranges, including empty lists,
/// remain authoritative. These limits bound refinement, not whole-document comparison.
pub(crate) fn refine(lines: &mut [DiffLine]) {
    let mut start = 0;
    while start < lines.len() {
        if lines[start].kind == LineKind::Context {
            start += 1;
            continue;
        }
        let end = lines[start..]
            .iter()
            .position(|l| l.kind == LineKind::Context)
            .map_or(lines.len(), |n| start + n);
        if end - start <= MAX_REFINED_LINES {
            for (a, b) in replacement_pairs(&lines[start..end]) {
                let (Some(a), Some(b)) = (a, b) else {
                    continue;
                };
                let (a, b) = (start + a, start + b);
                let Some((left, right)) = word_changes(&lines[a].text, &lines[b].text) else {
                    continue;
                };
                if lines[a].highlights.is_none() {
                    lines[a].highlights = Some(left);
                }
                if lines[b].highlights.is_none() {
                    lines[b].highlights = Some(right);
                }
            }
        }
        start = end;
    }
}

/// Pairs below this similarity (in thousandths) share too little for word highlights to explain.
///
/// Lower than the pairing anchor: source-order pairs such as `},` and `}),` score 400 and still
/// benefit, while unrelated lines that merely share punctuation fall well below it.
const MIN_HIGHLIGHT_SIMILARITY: u16 = 400;

type Highlights = Vec<Range<usize>>;

/// The changed and shared words of one replacement pair, as byte ranges in each line.
struct WordDiff {
    /// `(old, new, equal)` in order; unequal steps may be empty on one side.
    steps: Vec<(Range<usize>, Range<usize>, bool)>,
}

impl WordDiff {
    /// Compare two lines, or `None` when the pair exceeds the refinement limits.
    fn new(old: &str, new: &str) -> Option<Self> {
        if old.len() + new.len() > 8192 {
            return None;
        }
        let (old_words, new_words) = (words(old), words(new));
        if old_words.len() + new_words.len() > 2048 {
            return None;
        }
        let diff = TextDiff::from_slices(&old_words, &new_words);
        let (mut x, mut y) = (0, 0);
        let mut steps = Vec::new();
        for op in diff.ops() {
            let old_len: usize = old_words[op.old_range()].iter().map(|w| w.len()).sum();
            let new_len: usize = new_words[op.new_range()].iter().map(|w| w.len()).sum();
            let equal = op.tag() == DiffTag::Equal;
            steps.push((x..x + old_len, y..y + new_len, equal));
            x += old_len;
            y += new_len;
        }
        Some(Self { steps })
    }

    fn highlights(&self, old: &str, new: &str) -> (Highlights, Highlights) {
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for (a, b, _) in self.steps.iter().filter(|(_, _, equal)| !equal) {
            if !a.is_empty() {
                push_highlight(&mut left, a.clone(), old);
            }
            if !b.is_empty() {
                push_highlight(&mut right, b.clone(), new);
            }
        }
        // Reindentation is already visible from the text's position. Highlight it only when
        // nothing else changed, so an indentation-only edit still shows what is different.
        if old.trim_start() != new.trim_start() {
            exclude_indentation(&mut left, old);
            exclude_indentation(&mut right, new);
        }
        (left, right)
    }
}

/// Find changed words in one replacement pair, or `None` when whole-line styling reads better.
fn word_changes(old: &str, new: &str) -> Option<(Highlights, Highlights)> {
    if old.len() + new.len() > 8192
        || similarity(&bigrams(old), &bigrams(new)) < MIN_HIGHLIGHT_SIMILARITY
    {
        return None;
    }
    Some(WordDiff::new(old, new)?.highlights(old, new))
}

/// A run of text in a line that shows a deletion and its insertion together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InlinePiece {
    /// Text present on both sides, as old and new byte ranges of equal length.
    Shared(Range<usize>, Range<usize>),

    /// Text present only on one side, as a byte range in that side's line.
    Changed(Side, Range<usize>),
}

/// Pairs that switch between removed and added text more often than this stay on separate lines.
///
/// Matches jj's default `diff.color-words.max-inline-alternation`.
const MAX_INLINE_ALTERNATION: usize = 3;

/// Combine a deletion and its insertion into one line, or `None` when separate lines read better.
///
/// The pair must share some text other than whitespace. Caller-supplied highlights and
/// final-newline differences also keep separate lines, because one line could not show them.
pub(crate) fn inline_pieces(old: &DiffLine, new: &DiffLine) -> Option<Vec<InlinePiece>> {
    if old.terminated != new.terminated {
        return None;
    }
    let words = WordDiff::new(&old.text, &new.text)?;
    let (left, right) = words.highlights(&old.text, &new.text);
    let automatic = |line: &DiffLine, ranges: &Highlights| {
        line.highlights
            .as_ref()
            .is_none_or(|supplied| supplied == ranges)
    };
    if !automatic(old, &left) || !automatic(new, &right) {
        return None;
    }

    let mut pieces = Vec::new();
    let mut shares_text = false;
    let mut alternation = 0;
    let mut previous = None;
    for (mut a, mut b, equal) in words.steps {
        if equal {
            shares_text |= !old.text[a.clone()].trim().is_empty();
            pieces.push(InlinePiece::Shared(a, b));
            continue;
        }
        // Whitespace runs are single words. Keep the part both sides start with, so a deeper
        // indentation shows only the added columns.
        let common: usize = old.text[a.clone()]
            .chars()
            .zip(new.text[b.clone()].chars())
            .take_while(|(x, y)| x == y && x.is_whitespace())
            .map(|(x, _)| x.len_utf8())
            .sum();
        if common != 0 {
            pieces.push(InlinePiece::Shared(
                a.start..a.start + common,
                b.start..b.start + common,
            ));
            a.start += common;
            b.start += common;
        }
        for (side, range) in [(Side::Old, a), (Side::New, b)] {
            if range.is_empty() {
                continue;
            }
            alternation += usize::from(previous != Some(side));
            previous = Some(side);
            pieces.push(InlinePiece::Changed(side, range));
        }
    }
    if !shares_text || !(1..=MAX_INLINE_ALTERNATION).contains(&alternation) {
        return None;
    }
    // Words can end inside a grapheme when a combining mark follows punctuation. Source ranges
    // must stay on grapheme boundaries for selection.
    let whole = |text: &str, byte: usize| {
        GraphemeCursor::new(byte, text.len(), true)
            .is_boundary(text, 0)
            .unwrap_or(false)
    };
    let whole = pieces.iter().all(|piece| match piece {
        InlinePiece::Shared(a, b) => whole(&old.text, a.start) && whole(&new.text, b.start),
        InlinePiece::Changed(Side::Old, a) => whole(&old.text, a.start),
        InlinePiece::Changed(Side::New, b) => whole(&new.text, b.start),
    });
    whole.then_some(pieces)
}

/// Split source into words, whitespace runs, and single punctuation marks.
///
/// Unicode word boundaries keep graphemes whole and segment scripts written without spaces, but
/// join prose such as `can't` and therefore code such as `state.item`. Split those at punctuation;
/// numbers such as `1.5` stay whole.
fn words(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    for word in text.split_word_bounds() {
        if word.contains(char::is_alphabetic) {
            let parts = word.split_inclusive(['.', ':', '\'']);
            for part in parts {
                let name = part.trim_end_matches(['.', ':', '\'']);
                words.extend([name, &part[name.len()..]].iter().filter(|s| !s.is_empty()));
            }
        } else {
            words.push(word);
        }
    }
    words
}

fn exclude_indentation(ranges: &mut Highlights, text: &str) {
    let indentation = text.len() - text.trim_start().len();
    for range in ranges.iter_mut() {
        range.start = range.start.max(indentation);
    }
    ranges.retain(|range| range.start < range.end);
}

// Changed words separated only by whitespace read as one phrase. Keep the outer boundaries exact
// and leave caller-supplied ranges untouched; only automatic refinement calls this helper.
fn push_highlight(ranges: &mut Highlights, range: Range<usize>, text: &str) {
    if let Some(previous) = ranges.last_mut()
        && text[previous.end..range.start]
            .chars()
            .all(char::is_whitespace)
    {
        previous.end = range.end;
    } else {
        ranges.push(range);
    }
}
