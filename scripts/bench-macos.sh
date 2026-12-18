#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
set -eu
exec sh "$(dirname "$0")/bench-unix.sh" macos "$@"
