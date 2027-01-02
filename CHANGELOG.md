# Changelog

## Unreleased

## [0.2.2](https://github.com/joshka/ratatui-diff/compare/v0.2.1...v0.2.2) - 2027-01-02

### Other

- Rewrite the README and guides in plainer words ([#82](https://github.com/joshka/ratatui-diff/pull/82))
- Show the current look and features on the docs site ([#80](https://github.com/joshka/ratatui-diff/pull/80))
- Make changed words readable in the light theme ([#81](https://github.com/joshka/ratatui-diff/pull/81))

### Fixed

- `DiffTheme::light()` marks changed words with pale green and red backgrounds instead of dark grey,
  which made them hard to read.

## [0.2.1](https://github.com/joshka/ratatui-diff/compare/v0.2.0...v0.2.1) - 2026-12-27

### Added

- `Diff::inline_changes` shows an edited line once in unified view, with removed words beside their
  replacements, in the style of jj's `:color-words` diffs. Off by default
  ([#75](https://github.com/joshka/ratatui-diff/pull/75)).
- The `syntax-fancy` feature gives syntax colors without needing a C compiler. It is slower than
  `syntax` and leaves out a few languages, such as PowerShell
  ([#79](https://github.com/joshka/ratatui-diff/pull/79)).

## [0.2.0](https://github.com/joshka/ratatui-diff/compare/v0.1.0...v0.2.0) - 2026-12-26

### Changed

- **Breaking:** `DiffTheme` gains `title`, `gap`, `separator`, `insert_gutter`, `delete_gutter`, and
  `empty`. Themes that list every field must add them; themes ending in `..DiffTheme::dark()` still
  compile.
- Files are framed by a title bar with change counts and a separator. One row for skipped unchanged
  lines replaces the `@@` row, and changed rows are marked in the gutter
  ([#52](https://github.com/joshka/ratatui-diff/pull/52)).

## [0.1.0](https://github.com/joshka/ratatui-diff/compare/v0.0.0...v0.1.0) - 2026-12-25

### Other

- Show added and removed functions whole ([#61](https://github.com/joshka/ratatui-diff/pull/61))
- Bump similar from 3.2.1 to 3.3.0 in the compatible group ([#58](https://github.com/joshka/ratatui-diff/pull/58))
- Bump the compatible group across 1 directory with 4 updates ([#55](https://github.com/joshka/ratatui-diff/pull/55))
- Highlight only the words that changed within a line ([#50](https://github.com/joshka/ratatui-diff/pull/50))
- Resolve serde_json advisories and zizmor self-repository findings ([#48](https://github.com/joshka/ratatui-diff/pull/48))
- Keep commit text out of Git patch sections
- Fix sticky fold reveal and speed up emphasis
- Blend translucent syntax theme colors
- Bring the docs up to date for 0.1.0
- Fix reveal, scroll, and anchor bugs in the widget
- Settle the public API before 0.1.0
- Fix per-file patch metadata, paths, and offsets
- Skip commit headers and reject context diffs
- Use ratatui::run in the crate example
- Bind the widget before rendering in examples
- Use Event::as_key_press_event in example hosts
- Add an Astro/Starlight docs site for GitHub Pages
- Keep file headers visible while scrolling
- Measure optional syntax costs
- Profile folding and resize costs
- Add optional syntax highlighting
- Integrate efficient glyph and selection storage
- Reduce prepared glyph memory
- Validate selections without copying text
- Integrate related split line alignment
- Improve pairing in split diff views
- Measure diff preparation and rendering costs
- Show colored diff statistics and totals
- Verify file folding terminal interactions
- Preserve the viewport during file expansion
- Integrate file folding contracts and UX
- Add file folding presentation and controls
- Design retained context folding contracts
- Design context folding presentation
- Expand whitespace indentation fixture
- Verify combined diff interactions
- Clarify diff interaction feedback
- Expand interactive diff fixtures
- Add diff search and match navigation
- Add source selection and text extraction
- Map display cells to source positions
- Polish diff gutters and wrapped continuations
- Add Aardvark Ink theme and visual guide
- Clarify usage documentation and API contracts ([#2](https://github.com/joshka/ratatui-diff/pull/2))
- Show captioned diff views in README
- Improve diff demo presentation
- Set up project guidance and automation
- Add navigable Ratatui diff widget
- Initialize Rust library

First release: a unified and split diff widget for Ratatui, with state retained between frames.

- **Inputs:** compare two strings (`DiffDocument::from_text`, `compare`), parse unified or Git
  patches including `git show`, `git log -p`, and `git format-patch` output (`parse`), or validate
  caller-built files and hunks (`new`). Renames, copies, binary and metadata-only changes, CRLF, and
  missing final newlines are preserved; hunk headings are kept. Comparison places ambiguous
  insertions and deletions by blank lines and indentation, as Git does.
- **Presentation:** unified or split view with similarity-aligned replacements, word highlights,
  Unicode-aware wrapping and clipping, line numbers, whitespace markers, tab stops, and four theme
  presets (`dark`, `light`, `monochrome`, `aardvark_ink`) with independently customizable styles.
- **Navigation:** line, page, hunk, and file movement, horizontal scrolling, source-position jumps,
  and viewport anchoring across resizes and mode changes.
- **Folding:** collapse whole files and fold retained unchanged context, including restoring saved
  file preferences before the first render.
- **Headers and totals:** opt-in sticky file headers and an insertion/deletion totals row.
- **Search:** case-sensitive literal search over available source, on either or both sides.
- **Selection and pointer input:** source-anchored selection that extracts exact source text, and
  hit-testing from terminal cells to source graphemes, gutters, fold summaries, and file headers.
- **Syntax colors (optional `syntax` feature):** bundled Syntect grammars and two-face themes,
  prepared outside rendering, with optional contrast adaptation for the diff theme.
