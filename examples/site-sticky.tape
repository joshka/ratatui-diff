# Same scroll without and with `Diff::sticky_file_headers`; the GIF records only the pinned header.
Output media/site-sticky.gif
Set Preset Bare
Set Columns 92
Set Height 594
Set Padding 22
Set FontSize 22
Set Theme '{"name":"Aardvark Ink","background":"#0f141f","foreground":"#b4bcca","cursor":"#b4bcca","black":"#222734","red":"#c26265","green":"#52aa60","yellow":"#ad9b49","blue":"#487fd4","magenta":"#af5bd1","cyan":"#269d9a","white":"#5a6377","brightBlack":"#3a4152","brightRed":"#e48383","brightGreen":"#75cf84","brightYellow":"#c7b461","brightBlue":"#76a8f2","brightMagenta":"#d58bf0","brightCyan":"#52c4c0","brightWhite":"#dfe5ee"}'
Set Shell "bash --noprofile --norc"
Set FontFamily "JetBrains Mono"
Set TypingSpeed 1ms
Hide
Type "\"$RATATUI_DIFF_VIEWER\" --aardvark-ink --fixture multi-file"
Enter
Wait+Screen@5s /routes.txt/
Type "jjjjjjjj"
AssertText "route 24: verified"
AssertAbsent "src/routes.txt"
Screenshot media/site-sticky-off.png
Type "q"
Sleep 500ms
Type "clear; \"$RATATUI_DIFF_VIEWER\" --aardvark-ink --fixture multi-file --sticky-headers"
Enter
Wait+Screen@5s /routes.txt/
Show
Sleep 1500ms
Type@200ms "jjjjjjjj"
AssertText "route 24: verified"
AssertText "src/routes.txt"
Screenshot media/site-sticky-on.png
Sleep 1500ms
# Cross into the next file: the pinned path switches when its header reaches the top.
Type@120ms "jjjjjjjjjjjjjjjjjjjjjjjjjj"
AssertText "setting 24: revised"
AssertText "src/settings.txt"
Screenshot media/site-sticky-next.png
Sleep 2s
Hide
Home
Type "jjjjjjjjs"
Wait+Screen /Split/
Screenshot media/site-sticky-split.png
Type "q"
