---
title: Appearance
description: Choose unified or split view, wrapping, whitespace, line numbers, and themes.
---

Every option on this page is a method on `Diff`, so you can change it from one frame to the next.
The viewport stays anchored to the nearest source line when layout changes.

Unless noted, screenshots render the same change to a client's retry settings, using
`DiffTheme::aardvark_ink()` at 101 columns (49 for the narrow examples). They capture the widget
alone, without any application chrome.

| Option          | Default    | Method                    |
| --------------- | ---------- | ------------------------- |
| Layout          | Unified    | `.mode(ViewMode::Split)`  |
| Inline changes  | Off        | `.inline_changes(true)`   |
| Wrapping        | Off        | `.wrap(true)`             |
| Whitespace      | Hidden     | `.whitespace(true)`       |
| Tab width       | 4 cells    | `.tab_width(8)`           |
| Line numbers    | Shown      | `.line_numbers(false)`    |
| Word highlights | Shown      | `.word_highlights(false)` |
| Theme           | `dark()`   | `.theme(DiffTheme::…)`    |

## How a file is drawn

![A unified diff: a title bar with the path and change counts, tinted line numbers, and a separator line running down beside the source.](/ratatui-diff/assets/unified.png)

- **Title bar:** the path, with its directory dimmed, then the added and removed line counts and a
  small meter of their proportions. The arrow shows whether the file is [folded](../folding/).
- **Line numbers:** old and new numbers, tinted on changed rows, with a colored bar at the left
  edge.
- **Separator:** one line down from the title bar, beside the numbers in unified view and between
  the panes in split view.
- **Gap rows:** one quiet row, such as `⋯ 30 unchanged lines`, wherever lines are left out. These
  replace the `@@` rows of a patch.

This frame is always drawn. You can restyle [each part of it](#customize-a-theme).

## Unified or split

Unified view gives each line the full width, which suits narrow hosts and changes that read top to
bottom. Old and new line numbers sit in separate columns, and `-` and `+` mark each side.

```rust
use ratatui_diff::{Diff, DiffDocument, DiffTheme, ViewMode};

let document = DiffDocument::from_text("timeout_ms: 500,\n", "timeout_ms: 1500,\n");
let diff = Diff::new(&document)
    .theme(DiffTheme::aardvark_ink())
    .mode(ViewMode::Unified);
```

Split view keeps old and new source side by side, so it marks changes with an edge bar instead of
`-` and `+`. Darker blank rows keep changes of different lengths aligned. Replacements pair lines by
similarity within bounds, preserving source order; moved code is not detected.

```rust
let diff = Diff::new(&document)
    .theme(DiffTheme::aardvark_ink())
    .mode(ViewMode::Split);
```

![Split view aligns the changed timeout and retry count; the added backoff line has no old counterpart.](/ratatui-diff/assets/split.png)

The widget never switches modes on its own. If your host wants a breakpoint, pick the mode from the
area width before rendering.

## Inline changes

Unified view can show a changed line once, with the removed words beside their replacements. This is
the style of jj's default `:color-words` diffs:

```rust
let diff = Diff::new(&document)
    .theme(DiffTheme::aardvark_ink())
    .inline_changes(true);
```

![Inline changes combine each edited setting into one row holding the removed and added values.](/ratatui-diff/assets/inline.png)

It works with [syntax colors](../syntax/) too. This is a different change, with both on:

![A Rust change with syntax colors and inline changes: u32 and u64 sit side by side on one row, and a new parameter is highlighted inside its function signature.](/ratatui-diff/assets/inline-syntax.png)

A combined line has both line numbers and a `~` marker. Lines are combined when they share some text
and switch between removed and added words at most three times, as in jj. Heavier edits keep
separate `-` and `+` lines. Unlike jj, a line split into two is not combined. Split view ignores
this option.

Search, selection, and copied text still treat the old and new lines as separate source. For
example, a selection that starts on the old side skips the added words.

To follow a jj user's settings, pass `--git` to jj and turn this on when `ui.diff-formatter` is
unset or `:color-words`:

```rust
// Use the output of `jj diff --git` here.
let patch = "--- a/job.rs\n+++ b/job.rs\n@@ -1 +1 @@\n-id: u32,\n+id: u64,\n";
let document = DiffDocument::parse(patch)?;
let diff = Diff::new(&document).inline_changes(true);
```

## Word highlights and line numbers

Word highlights point to small edits inside a changed line: changing `Some(1)` to `Some(2)`
highlights only the numbers. Adjacent changed words join into one highlighted phrase. Lines with
little in common show only row colors. Disable word highlights to show only row colors everywhere:

```rust
let diff = Diff::new(&document)
    .mode(ViewMode::Split)
    .word_highlights(false);
```

![With word highlights disabled, additions and deletions keep their row colors and markers.](/ratatui-diff/assets/lines-only.png)

Hiding line numbers recovers space for source. One `+` or `-` per line remains in both views, so the
change is still visible without relying on color.

```rust
let diff = Diff::new(&document)
    .mode(ViewMode::Split)
    .line_numbers(false);
```

![Without line numbers, plus and minus markers still distinguish the two sides.](/ratatui-diff/assets/no-numbers.png)

## Whitespace

Whitespace markers make indentation and trailing spaces visible without changing the source. The
generated dots and tab arrows are dimmed and keep the row's background. Literal dots in the source
keep their normal style, and copied text never contains markers.

```rust
let diff = Diff::new(&document)
    .mode(ViewMode::Split)
    .whitespace(true);
```

![Visible space markers expose indentation in both panes.](/ratatui-diff/assets/whitespace.png)

## Narrow views and wrapping

Without wrapping, a split view clips long lines at the pane boundary and scrolls both panes
horizontally together (`state.scroll_horizontal(cells)`). Graphemes are never split at the edge.

![At 49 columns, unwrapped split lines clip at the pane boundary instead of running into the other pane.](/ratatui-diff/assets/narrow-split.png)

With wrapping, long lines continue on extra rows. Continuations show a dim `↪` in the number column,
and a split row takes the height of its taller side.

```rust
let diff = Diff::new(&document)
    .mode(ViewMode::Split)
    .whitespace(true)
    .wrap(true);
```

![Wrapping keeps pane boundaries and marks continued lines with dim arrows.](/ratatui-diff/assets/narrow-wrapped.png)

Wrapping respects grapheme clusters and wide characters, including CJK text and emoji:

![Unicode fixture in split view before wrapping, with long routes clipped at the pane edge.](/ratatui-diff/assets/unicode-unwrapped.png)

![The same fixture wrapped, exposing the ends of the long routes without splitting wide characters.](/ratatui-diff/assets/unicode-wrapped.png)

## Themes

Each `DiffTheme` style can be customized independently, starting from one of four presets:

| Preset           | Colors                                       | Use it when                                 |
| ---------------- | -------------------------------------------- | ------------------------------------------- |
| `dark()`         | Terminal palette (ANSI)                      | Respecting the user's dark terminal palette |
| `light()`        | RGB text over terminal palette roles         | Running in a light terminal                 |
| `aardvark_ink()` | Explicit RGB foregrounds and backgrounds     | You want fixed colors on a dark surface     |
| `monochrome()`   | None; markers, bold, and underline only      | Color is unavailable or unwanted            |

`aardvark_ink()` needs truecolor support and also sets the widget background. Its source text,
headers, markers, and changed words keep at least 4.5:1 contrast against their row backgrounds.

The default, `dark()`, takes its red, green, and cyan from the terminal, so it follows the user's
color scheme. It has no row backgrounds:

![The default dark theme: red and green text on the terminal's own background, with grey behind changed words.](/ratatui-diff/assets/theme-dark.png)

Monochrome keeps the edge bar, `+` and `-` in unified view, and underlines for changed words, so the
diff stays readable with no color at all:

```rust
let diff = Diff::new(&document)
    .theme(DiffTheme::monochrome())
    .mode(ViewMode::Split)
    .whitespace(true)
    .wrap(true);
```

![Monochrome uses markers and underlines to preserve change information.](/ratatui-diff/assets/mono.png)

### Customize a theme

`DiffTheme` is a plain struct of Ratatui `Style`s, so you can match your application's colors. Start
from a preset and change only what you need. This gives `dark()` green and red backgrounds behind
changed words:

```rust
use ratatui::style::{Color, Style};

let theme = DiffTheme {
    insert_word: Style::new().bg(Color::Rgb(23, 85, 50)),
    delete_word: Style::new().bg(Color::Rgb(101, 26, 43)),
    ..DiffTheme::dark()
};
let diff = Diff::new(&document).theme(theme);
```

| Fields                                      | Style                                              |
| ------------------------------------------- | -------------------------------------------------- |
| `context`, `insert`, `delete`               | Unchanged, added, and removed rows                 |
| `insert_word`, `delete_word`                | Changed words, on top of the row style             |
| `gutter`, `insert_gutter`, `delete_gutter`  | Line numbers                                       |
| `title`                                     | The title bar above each file                      |
| `gap`                                       | Rows standing in for unchanged lines               |
| `separator`                                 | The line beside the numbers or between split panes |
| `empty`                                     | The blank side of a split row                      |
| `header`                                    | Git header lines and the totals row                |
| `search_match`, `search_active`             | Search matches                                     |

End with `..` and a preset, as above, so that your code still compiles when a release adds a field.
Set the selection's style separately, with `Diff::selection_style`.

Switching themes or toggling word highlights doesn't rebuild layout, so it is cheap to do every
frame.

## Margins

The widget fills the area you give it. To add padding or room for controls, render it into a smaller
`Rect` from your own layout. Each source line always occupies one terminal row per displayed line.
