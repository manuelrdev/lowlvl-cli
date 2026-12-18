# SPDX-License-Identifier: Apache-2.0
# Charmbracelet VHS script: https://github.com/charmbracelet/vhs
#
#   vhs docs/assets/demo.tape          (run from the repository root)
#
# Produces docs/assets/demo.gif plus PNG stills of each screen.
# Needs: lowlvl-cli on PATH (or adjust LOWLVL below), arduino-cli with the
# arduino:avr core installed (for the build, Library and Boards Manager scenes).
# Optional: a board on a serial port that prints "temp:21.5,humidity:40" lines
# for the plotter scene. Without one, the plotter shows "Waiting for numbers".
# Uses a throw-away config folder, so your own settings are never touched.

Output docs/assets/demo.gif

Require lowlvl-cli
Require arduino-cli

Set Shell "bash"
Set FontSize 15
Set FontFamily "JetBrains Mono"
Set Width 1280
Set Height 760
Set Padding 16
Set Theme "Catppuccin Mocha"
Set TypingSpeed 60ms
Env LOWLVL_CONFIG_DIR "/tmp/lowlvl-demo/config"
Env COLORTERM "truecolor"

Hide
Type "rm -rf /tmp/lowlvl-demo && mkdir -p /tmp/lowlvl-demo/Blink && cd /tmp/lowlvl-demo && clear" Enter
Type `printf 'void setup() {\n  pinMode(LED_BUILTIN, OUTPUT);\n}\n\nvoid loop() {\n  digitalWrite(LED_BUILTIN, HIGH)\n  delay(500);\n  digitalWrite(LED_BUILTIN, LOW);\n  delay(500);\n}\n' > Blink/Blink.ino && clear` Enter
Show

# 1. First run: the live theme picker re-themes everything while you browse.
Type "lowlvl-cli Blink" Enter
Sleep 1.5s
Down
Sleep 700ms
Down
Sleep 700ms
Down
Sleep 700ms
Down
Sleep 700ms
Screenshot docs/assets/theme-picker.png
Sleep 1s
Enter
Sleep 1s

# 2. The sketch opens as Window 2; Window 1 is the pinned Home page.
Alt+1
Sleep 1.5s
Screenshot docs/assets/home.png
Alt+2
Sleep 1s

# 3. Verify: the missing ';' becomes a banner, a gutter mark and inline text.
Ctrl+R
Sleep 8s
Alt+2
Sleep 1s
Screenshot docs/assets/editor-error.png
Sleep 2s
Escape

# 4. Boards and Library Managers.
Alt+B
Sleep 2s
Type "esp32"
Enter
Sleep 4s
Screenshot docs/assets/boards-manager.png
Alt+I
Sleep 1.5s
Type "Servo"
Enter
Sleep 4s
Screenshot docs/assets/library-manager.png
Sleep 1s

# 5. Serial Plotter (Alt+L), then quit.
Alt+L
Sleep 3s
Screenshot docs/assets/serial-plotter.png
Sleep 1s
Ctrl+Q
Sleep 1s
