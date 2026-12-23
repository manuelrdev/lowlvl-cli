#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Walk through Guided Learning with a built lowlvl-cli: list, start, check,
# hint and reset. CI runs it on Linux, macOS and Windows.
# Needs arduino-cli with the arduino:avr core.
#
# Usage: scripts/test-learn.sh path/to/lowlvl-cli
set -euo pipefail

bin=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/config" "$work/projects"
LOWLVL_CONFIG_DIR=$work/config
# Git Bash: the program needs a Windows path
if command -v cygpath > /dev/null; then LOWLVL_CONFIG_DIR=$(cygpath -m "$LOWLVL_CONFIG_DIR"); fi
export LOWLVL_CONFIG_DIR
unset LOWLVL_HOME
cd "$work/projects"

# expect STATUS TEXT ARGUMENTS...
expect() {
  local want=$1 text=$2 out status=0
  shift 2
  out=$("$bin" learn "$@" < /dev/null 2>&1) || status=$?
  if [ "$status" -ne "$want" ] || [[ "$out" != *"$text"* ]]; then
    printf 'learn %s: exit %s, expected %s and "%s"\n%s\n' "$*" "$status" "$want" "$text" "$out" >&2
    exit 1
  fi
  echo "ok   learn $*"
}

expect 0 "0 of 21 lessons completed"
expect 0 "1-1-blink.ino" start 1.1
expect 1 "still the starter sketch" check -y
sketch=lowlvl-learn/1-1-blink/1-1-blink.ino
sed 's/delay(500)/delay(250)/' "$sketch" > changed && mv changed "$sketch"
expect 0 "Builds for arduino:avr:uno" check -y
expect 0 "kept your version" start 1.1
expect 0 "1 of 21 lessons completed" list
expect 0 "Lesson 1.1" hint 3

expect 0 "3-2-diagnostics.ino" start 3.2
echo "// changed" >> lowlvl-learn/3-2-diagnostics/3-2-diagnostics.ino
expect 1 "Does not build" check -y

expect 0 "platformio.ini" start 3.3
"$bin" --import-pio lowlvl-learn/3-3-import-pio > /dev/null
expect 0 "2 environments" check -y

expect 2 "no lesson" start nothing
expect 0 "Progress deleted" reset -y
expect 0 "0 of 21 lessons completed" list
test -f "$sketch"
echo "Guided Learning works"
