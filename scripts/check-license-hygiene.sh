#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Clean-room guard: lowlvl-cli must never vendor GPL/AGPL/LGPL source.
# GPL tools (arduino-cli, GCC, cppcheck, ...) are only ever run as processes.
set -eu
cd "$(dirname "$0")/.."
status=0
# Source files that declare a copyleft license. Only files git tracks: a
# checkout can double as an install folder full of board cores.
if git ls-files -z -- . ':!THIRD_PARTY_LICENSES.md' ':!NOTICE' ':!*.md' \
    ':!scripts/check-license-hygiene.sh' ':!scripts/third-party-licenses.py' |
    xargs -0 grep -Il -E 'SPDX-License-Identifier:[[:space:]]*(GPL|AGPL|LGPL)' ; then
    echo 'copyleft-licensed file found in the repository (see above)' >&2
    status=1
fi
# No tools or binaries in the repository: arduino-cli (GPL-3.0),
# arduino-fwuploader (AGPL-3.0) and compilers are installed, never committed.
tracked_tools=$(git ls-files -- bin tools arduino-data)
if [ -n "$tracked_tools" ]; then
    echo "installed tools are tracked by git (git rm --cached them):" >&2
    echo "$tracked_tools" >&2
    status=1
fi
# shellcheck disable=SC2016 # $1 is expanded by the inner sh
big=$(git ls-files -z | xargs -0 -I{} sh -c '[ -f "$1" ] && [ "$(wc -c <"$1")" -gt 3000000 ] && echo "$1"' _ {} || true)
if [ -n "$big" ]; then
    echo "files over 3 MB are tracked (binaries belong in releases, not the repository):" >&2
    echo "$big" >&2
    status=1
fi
# Every Rust source carries the project license header.
missing=$(find src crates build.rs -name '*.rs' -not -path '*/target/*' \
    -exec sh -c 'head -n 3 "$1" | grep -q "SPDX-License-Identifier: Apache-2.0" || echo "$1"' _ {} \;)
if [ -n "$missing" ]; then
    echo "missing SPDX header:" >&2
    echo "$missing" >&2
    status=1
fi
[ "$status" -eq 0 ] && echo "ok: no copyleft sources or committed binaries, all Rust files carry SPDX headers"
exit "$status"
