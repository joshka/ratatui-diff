//! Styles are independent of comparison and layout.

use ratatui_core::style::{Color, Modifier, Style};

/// Styles for each diff role. Fields can be overridden independently.
///
/// [`Default`] selects [`dark`](Self::dark), which uses terminal palette colors.
/// [`aardvark_ink`](Self::aardvark_ink) sets explicit RGB foregrounds and backgrounds.
/// Word styles are patched over line styles, followed by search emphasis. Gutters have a separate
/// style. Changing a widget's theme preserves its layout cache.
///
/// # Example
///
/// ```
/// use ratatui::style::{Color, Style};
/// use ratatui_diff::DiffTheme;
///
/// let theme = DiffTheme {
///     header: Style::default().fg(Color::Yellow),
///     ..DiffTheme::monochrome()
/// };
/// assert_eq!(theme.header.fg, Some(Color::Yellow));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffTheme {
    /// Unchanged content and blank cells.
    pub context: Style,

    /// Inserted content, change markers, and blank cells, excluding the number gutter.
    pub insert: Style,

    /// Deleted content, change markers, and blank cells, excluding the number gutter.
    pub delete: Style,

    /// Inline insertion emphasis, patched over the line style.
    pub insert_word: Style,

    /// Inline deletion emphasis, patched over the line style.
    pub delete_word: Style,

    /// Literal search emphasis, patched after word styles and synthetic whitespace dimming.
    pub search_match: Style,

    /// Selected search occurrence, patched over line and word styles.
    pub search_active: Style,

    /// File metadata and the optional totals row.
    pub header: Style,

    /// The title bar above each file. The path's directory is dimmed toward the background, and
    /// change counts take their foregrounds from [`insert`](Self::insert) and
    /// [`delete`](Self::delete).
    pub title: Style,

    /// Rows standing in for unchanged lines, whether omitted from the input or folded.
    pub gap: Style,

    /// The line between the number gutter and unified source, and between split panes.
    pub separator: Style,

    /// Line numbers of unchanged lines, and the base for changed line numbers.
    pub gutter: Style,

    /// Inserted line numbers, patched over [`insert`](Self::insert) and the gutter.
    pub insert_gutter: Style,

    /// Deleted line numbers, patched over [`delete`](Self::delete) and the gutter.
    pub delete_gutter: Style,

    /// The side of a split row that has no corresponding line.
    pub empty: Style,
}

impl Default for DiffTheme {
    fn default() -> Self {
        Self::dark()
    }
}

impl DiffTheme {
    /// A dark-background preset using terminal palette colors.
    pub fn dark() -> Self {
        Self {
            context: Style::default(),
            insert: Style::default().fg(Color::Green),
            delete: Style::default().fg(Color::Red),
            insert_word: Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
            delete_word: Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
            search_match: Style::default().add_modifier(Modifier::UNDERLINED),
            search_active: Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD),
            header: Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
            // The terminal palette has no reliable quiet grey, so the bar uses the fixed grey ramp.
            title: Style::default()
                .fg(Color::Cyan)
                .bg(Color::Indexed(237))
                .add_modifier(Modifier::BOLD),
            gap: Style::default().fg(Color::Indexed(245)),
            separator: Style::default().fg(Color::Indexed(239)),
            gutter: Style::default().fg(Color::DarkGray),
            insert_gutter: Style::default().fg(Color::Green),
            delete_gutter: Style::default().fg(Color::Red),
            empty: Style::default(),
        }
    }

    /// An RGB preset complementing the Aardvark Ink terminal palette.
    ///
    /// Uses green additions, red deletions, and stronger backgrounds for changed words.
    /// Sets the widget's foreground and background; the host configures the surrounding terminal.
    /// Requires truecolor support. Use [`Self::dark`] for terminal palette colors or
    /// [`Self::monochrome`] for markers and underlined word highlights without explicit colors.
    ///
    /// ```
    /// use ratatui_diff::{Diff, DiffDocument, DiffTheme};
    ///
    /// let document = DiffDocument::from_text("old\n", "new\n");
    /// let diff = Diff::new(&document).theme(DiffTheme::aardvark_ink());
    /// ```
    pub fn aardvark_ink() -> Self {
        // Aardvark Ink's bright green/red/cyan retain contrast on tinted ink backgrounds.
        Self {
            context: Style::default()
                .fg(Color::Rgb(0xb4, 0xbc, 0xca))
                .bg(Color::Rgb(0x0f, 0x14, 0x1f)),
            insert: Style::default()
                .fg(Color::Rgb(0x75, 0xcf, 0x84))
                .bg(Color::Rgb(0x16, 0x2b, 0x25)),
            delete: Style::default()
                .fg(Color::Rgb(0xe4, 0x83, 0x83))
                .bg(Color::Rgb(0x30, 0x20, 0x2a)),
            insert_word: Style::default()
                .bg(Color::Rgb(0x17, 0x55, 0x32))
                .add_modifier(Modifier::BOLD),
            delete_word: Style::default()
                .bg(Color::Rgb(0x65, 0x1a, 0x2b))
                .add_modifier(Modifier::BOLD),
            search_match: Style::default().add_modifier(Modifier::UNDERLINED),
            search_active: Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD),
            header: Style::default()
                .fg(Color::Rgb(0x52, 0xc4, 0xc0))
                .bg(Color::Rgb(0x0f, 0x14, 0x1f))
                .add_modifier(Modifier::BOLD),
            // Quiet numbers inherit row backgrounds; +/- markers use their source row style.
            gutter: Style::default().fg(Color::Rgb(0x6f, 0x7a, 0x8f)),
            title: Style::default()
                .fg(Color::Rgb(0x52, 0xc4, 0xc0))
                .bg(Color::Rgb(0x2a, 0x2f, 0x3a))
                .add_modifier(Modifier::BOLD),
            gap: Style::default()
                .fg(Color::Rgb(0x8c, 0x95, 0xa7))
                .bg(Color::Rgb(0x19, 0x1e, 0x29)),
            separator: Style::default().fg(Color::Rgb(0x3d, 0x42, 0x4d)),
            insert_gutter: Style::default()
                .fg(Color::Rgb(0x69, 0xba, 0x78))
                .bg(Color::Rgb(0x1e, 0x38, 0x2d)),
            delete_gutter: Style::default()
                .fg(Color::Rgb(0xd6, 0x7c, 0x7d))
                .bg(Color::Rgb(0x3e, 0x28, 0x31)),
            empty: Style::default().bg(Color::Rgb(0x0c, 0x10, 0x19)),
        }
    }

    /// A light-background preset with RGB text colors and pale backgrounds behind changed words.
    ///
    /// Changed words keep at least 4.5:1 contrast. Metadata headers use the terminal's cyan, as in
    /// [`Self::dark`], and the widget leaves the terminal's own background in place.
    pub fn light() -> Self {
        Self {
            insert: Style::default().fg(Color::Rgb(0, 100, 0)),
            delete: Style::default().fg(Color::Rgb(160, 0, 0)),
            insert_word: Style::default()
                .bg(Color::Rgb(190, 235, 200))
                .add_modifier(Modifier::BOLD),
            delete_word: Style::default()
                .bg(Color::Rgb(250, 205, 205))
                .add_modifier(Modifier::BOLD),
            title: Style::default()
                .fg(Color::Rgb(0, 85, 100))
                .bg(Color::Rgb(222, 225, 230))
                .add_modifier(Modifier::BOLD),
            gap: Style::default().fg(Color::Rgb(100, 100, 100)),
            separator: Style::default().fg(Color::Rgb(190, 194, 200)),
            gutter: Style::default().fg(Color::Rgb(100, 100, 100)),
            insert_gutter: Style::default().fg(Color::Rgb(0, 100, 0)),
            delete_gutter: Style::default().fg(Color::Rgb(160, 0, 0)),
            ..Self::dark()
        }
    }

    /// A color-free preset using bold headers and underlined word highlights. Markers remain
    /// visible.
    pub fn monochrome() -> Self {
        Self {
            context: Style::default(),
            insert: Style::default(),
            delete: Style::default(),
            insert_word: Style::default().add_modifier(Modifier::UNDERLINED),
            delete_word: Style::default().add_modifier(Modifier::UNDERLINED),
            search_match: Style::default().add_modifier(Modifier::UNDERLINED),
            search_active: Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD),
            header: Style::default().add_modifier(Modifier::BOLD),
            title: Style::default().add_modifier(Modifier::BOLD),
            gap: Style::default(),
            separator: Style::default(),
            gutter: Style::default(),
            insert_gutter: Style::default(),
            delete_gutter: Style::default(),
            empty: Style::default(),
        }
    }
}
