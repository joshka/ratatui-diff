---
title: Navigation and search
description: Scroll, jump between hunks and files, keep a source position in view, and search.
---

The navigation methods are on `DiffState`. Call them from your key and mouse handlers, and the
change shows on the next render.

## Scroll and jump

| Movement               | Methods                                                      |
| ---------------------- | ------------------------------------------------------------ |
| Lines, pages, halves   | `scroll_lines(n)`, `scroll_pages(n)`, `scroll_half_pages(n)` |
| Horizontal (unwrapped) | `scroll_horizontal(cells)`                                   |
| Start and end          | `start()`, `end()`                                           |
| Hunks                  | `next_hunk()`, `previous_hunk()`                             |
| Files                  | `next_file()`, `previous_file()`                             |
| A source line          | `scroll_to_source(position)`                                 |

Scrolling counts displayed rows, including headers and wrapped continuations. Render at least once
first: page sizes and row positions come from the last frame.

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
    line: 1,
}));
```

`SourcePosition` identifies a file index, the old or new side, and a one-based line number. Use it
to link a diff to compiler errors, review comments, or an editor cursor.

## What is kept between frames

| Change                                | Effect on the viewport                  |
| ------------------------------------- | --------------------------------------- |
| Resize, wrap, or switch unified/split | Stays at the nearest source line        |
| Change theme or word highlights       | Layout is reused; nothing moves         |
| Render a different document           | Navigation, search, and selection reset |

Give each independently scrolled pane its own `DiffState`, even when both borrow the same document.

## Search

Search is case-sensitive and matches literal text in the lines the document has. Set the query from
your event handler, then move between matches.

```rust
use ratatui_diff::{DiffDocument, DiffState};

let document = DiffDocument::from_text("timeout: 500\n", "timeout: 1500\n");
let mut state = DiffState::new();
state.set_search(&document, "timeout", None);
assert_eq!(state.search_matches().len(), 2);
assert!(state.next_match());
assert_eq!(state.active_match(), Some(0));
assert!(state.previous_match());
assert_eq!(state.active_match(), Some(1));
```

Pass `Some(Side::Old)` or `Some(Side::New)` to search one side only. With both sides, shared context
lines count once. After the last match, search returns to the first. An empty query clears it.

In the viewer, typing `/status` highlights every match and reports the count:

![Search for "status" with three underlined matches; the active one is shown in reverse video.](/ratatui-diff/assets/search-matches.png)

Pressing `f` moves to the next match and scrolls it into view:

![After moving to the next match, the viewport has scrolled to keep the active match visible.](/ratatui-diff/assets/search-next.png)

The current match uses reverse video in every built-in theme. Matches are kept when you wrap,
resize, or change views. Lines missing from a patch, file headers, and metadata aren't searched.

Changing the query or side searches the whole document right away and clears the current match.
Setting the same query again keeps it. Rendering a different document clears the search, so set the
query again if you want to keep it.
