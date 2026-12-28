# Home page demo: one change through the main presentation options and search.
Output media/site-tour.gif
Set Preset Bare
Set Columns 99
Set Rows 30
Set Margin "0 0 18 0"
Set MarginFill "#0f141f"
Set Padding 22
Set FontSize 22
Set Theme '{"name":"Aardvark Ink","background":"#0f141f","foreground":"#b4bcca","cursor":"#b4bcca","black":"#222734","red":"#c26265","green":"#52aa60","yellow":"#ad9b49","blue":"#487fd4","magenta":"#af5bd1","cyan":"#269d9a","white":"#5a6377","brightBlack":"#3a4152","brightRed":"#e48383","brightGreen":"#75cf84","brightYellow":"#c7b461","brightBlue":"#76a8f2","brightMagenta":"#d58bf0","brightCyan":"#52c4c0","brightWhite":"#dfe5ee"}'
Set Shell "bash --noprofile --norc"
Set FontFamily "JetBrains Mono"
Set TypingSpeed 1ms
Caption "    Unified, with syntax colors and changed words marked"
Hide
Type "\"$RATATUI_DIFF_VIEWER\" --aardvark-ink --fixture review --syntax Coldark-Dark --syntax-contrast"
Enter
Wait+Screen@5s /tracing::debug/
Show
Screenshot media/site-tour-unified.png
Sleep 3s
Type "l"
Wait+Screen /~/
Caption "    Inline changes: an edited line appears once"
Screenshot media/site-tour-inline.png
Sleep 3s
Type "s"
Wait+Screen /Split/
Caption "    Split: old source on the left, new source on the right"
Screenshot media/site-tour-split.png
Sleep 3s
Type "s"
Wait+Screen /Unified/
Caption "    Search: every match underlined, the active one in reverse video"
Type@120ms "/job"
Sleep 500ms
Enter
AssertText "· 1/"
Sleep 700ms
Type "f"
AssertText "· 2/"
Screenshot media/site-tour-search.png
Sleep 2500ms
Hide
Type "q"
