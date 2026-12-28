# Pinned from the Ghostty Aardvark Ink palette; RGB diff colors are selected separately.
Set Preset Bare
Set Width 1100
Set Height 660
Set Padding 22
Set FontSize 22
Set Theme '{"name":"Aardvark Ink","background":"#0f141f","foreground":"#b4bcca","cursor":"#b4bcca","black":"#222734","red":"#c26265","green":"#52aa60","yellow":"#ad9b49","blue":"#487fd4","magenta":"#af5bd1","cyan":"#269d9a","white":"#5a6377","brightBlack":"#3a4152","brightRed":"#e48383","brightGreen":"#75cf84","brightYellow":"#c7b461","brightBlue":"#76a8f2","brightMagenta":"#d58bf0","brightCyan":"#52c4c0","brightWhite":"#dfe5ee"}'
Set Shell "bash --noprofile --norc"
Set FontFamily "JetBrains Mono"
Set TypingSpeed 1ms
Hide
Type "\"$RATATUI_DIFF_VIEWER\" --fixture multi-file --aardvark-ink"
Enter
Wait+Screen /src\/routes.txt/
Show
Screenshot media/fixtures-multi-file-before-scroll.png
Hide
Type "]]]"
Wait+Screen /src\/settings.txt/
Show
Screenshot media/fixtures-multi-file-after-scroll.png
Hide
Type "/setting 24"
Enter
Wait+Screen /revised/
Type "sw"
Wait+Screen /Split/
Show
Screenshot media/fixtures-multi-file-search-split.png
Hide
Type "q"
