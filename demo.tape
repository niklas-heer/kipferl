# The video on kipferl.dev. Record it with scripts/record_demo.sh, which prepares
# the folder and fails if one of these commands fails.
#
# "# Chapter: title | detail" names the part that starts at the next cleared screen.
# "# Poster" makes the last picture of the current chapter the preview image.
# The script reads the start times from the finished video.

Output "/out/kipferl-demo.raw.mp4"
Set Shell "bash"
Set FontFamily "JetBrains Mono"
Set FontSize 40
Set LineHeight 0.9
Set LetterSpacing 0
Set Width 1280
Set Height 800
Set Padding 24
Set Framerate 25
Set TypingSpeed 32ms
Set CursorBlink false
Set WaitTimeout 20s
Set Theme { "name": "Kipferl", "background": "#101916", "foreground": "#ecf3e8", "cursor": "#f2c879", "selection": "#304038", "black": "#17231e", "red": "#f0917f", "green": "#9fdac1", "yellow": "#f2c879", "blue": "#9cc4e4", "magenta": "#d9b3d6", "cyan": "#9fdac1", "white": "#ecf3e8", "brightBlack": "#a6b6ac", "brightRed": "#f0917f", "brightGreen": "#9fdac1", "brightYellow": "#f2c879", "brightBlue": "#9cc4e4", "brightMagenta": "#d9b3d6", "brightCyan": "#9fdac1", "brightWhite": "#ffffff" }

Hide
Type "source /tmp/demo-environment"
Enter
Sleep 1s

# Chapter: Write a script | Plain Python with argparse and a table
Show
Sleep 400ms
Type "cat split.py"
Enter
Wait+Line /^\$$/
Sleep 4s

# Chapter: Check and run it | See what Kipferl supports before you build
Ctrl+L
Sleep 300ms
Type "kipferl check split.py"
Enter
Wait+Line /^\$$/
Sleep 1500ms
Type "kipferl run split.py 93.60 Ada Ben Cleo"
Enter
Wait+Line /^\$$/
Sleep 3s

# Chapter: Build one file | The app and its runtime in one executable
Ctrl+L
Sleep 300ms
Type "kipferl build split.py -o split"
Enter
Wait+Line /^\$$/
Sleep 1500ms
Type "ls -lh split"
Enter
Wait+Line /^\$$/
Sleep 3s

# Chapter: Run it without Python | An empty folder on a system without Python
Ctrl+L
Sleep 300ms
Type "mkdir empty && cp split empty && cd empty"
Enter
Wait+Line /^\$$/
Sleep 400ms
Type `command -v python3 || echo "No Python here"`
Enter
Wait+Line /^\$$/
Sleep 900ms
Type "./split 93.60 Ada Ben Cleo"
Enter
Wait+Line /^\$$/
# Poster
Sleep 3s

# Chapter: Release it | Archive, checksums, installer and Homebrew formula
Ctrl+L
Sleep 300ms
Type "cd .."
Enter
Wait+Line /^\$$/
Type "kipferl release split.py --version 1.0.0 \"
Enter
Type "  --repository ada/split --target $TARGET"
Enter
Wait+Line /^\$$/
Sleep 1500ms
Type "cd dist/release/1.0.0 && ls"
Enter
Wait+Line /^\$$/
Sleep 1200ms
Type "sha256sum -c SHA256SUMS"
Enter
Wait+Line /^\$$/
Sleep 4s

Hide
Type "touch /out/complete"
Enter
Sleep 500ms
