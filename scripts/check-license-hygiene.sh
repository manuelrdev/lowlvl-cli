#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Clean-room guard: lowlvl-cli must never vendor GPL/AGPL/LGPL source.
# GPL tools (arduino-cli, GCC, cppcheck, ...) are only ever run as processes.
set -eu
cd "$(dirname "$0")/.."
status=0
# Source files that declare a copyleft license.
if grep -rIl --exclude-dir=target --exclude-dir=.git \
    --exclude=THIRD_PARTY_LICENSES.md --exclude=NOTICE --exclude='*.md' \
    --exclude=check-license-hygiene.sh --exclude=third-party-licenses.py \
    -E 'SPDX-License-Identifier:[[:space:]]*(GPL|AGPL|LGPL)' . ; then
    echo 'copyleft-licensed file found in the repository (see above)' >&2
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
[ "$status" -eq 0 ] && echo "ok: no copyleft sources, all Rust files carry SPDX headers"
exit "$status"
