#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Fail unless every crate root carries #![forbid(unsafe_code)] and the
# workspace lint table forbids unsafe code for every other target.
set -eu
cd "$(dirname "$0")/.."
status=0
for root in src/main.rs crates/*/src/lib.rs; do
    if ! grep -q '^#!\[forbid(unsafe_code)\]' "$root"; then
        echo "missing #![forbid(unsafe_code)] in $root" >&2
        status=1
    fi
done
if ! grep -q '^unsafe_code = "forbid"' Cargo.toml; then
    echo 'Cargo.toml: [workspace.lints.rust] must set unsafe_code = "forbid"' >&2
    status=1
fi
for manifest in crates/*/Cargo.toml; do
    if ! grep -q '^workspace = true' "$manifest"; then
        echo "$manifest: [lints] workspace = true is missing" >&2
        status=1
    fi
done
if grep -rn --include='*.rs' -E '(^|[^_[:alnum:]])unsafe[[:space:]]*(\{|fn|impl)' src crates; then
    echo 'unsafe code found (see above)' >&2
    status=1
fi
[ "$status" -eq 0 ] && echo "ok: unsafe code is forbidden everywhere"
exit "$status"
