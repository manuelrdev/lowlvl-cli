#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Seal a finished macOS app bundle. Run it last: any later write inside the
# bundle breaks the seal, and macOS then reports the app as "damaged".
#
#   scripts/sign-macos.sh <App.app>
#
# With an Apple Developer ID in the environment the app is signed with the
# hardened runtime, notarized and stapled:
#   APPLE_SIGNING_CERT_P12       base64 of the "Developer ID Application" .p12
#   APPLE_SIGNING_CERT_PASSWORD  its password
#   APPLE_NOTARY_KEY             contents of the App Store Connect .p8 key
#   APPLE_NOTARY_KEY_ID, APPLE_NOTARY_ISSUER
# Otherwise it gets a complete ad-hoc signature.
set -eu

[ "$#" -eq 1 ] && [ -d "$1/Contents/MacOS" ] || { echo "usage: $0 <App.app>" >&2; exit 2; }
app=$1
[ "$(uname -s)" = Darwin ] || { echo "macOS bundles can only be signed on macOS" >&2; exit 1; }

# Extended attributes would travel in the archive and break the seal.
xattr -cr "$app"

if [ -n "${APPLE_SIGNING_CERT_P12:-}" ]; then
    work=$(mktemp -d)
    keychain="$work/sign.keychain-db"
    old=$(security list-keychains -d user | tr -d '"')
    # shellcheck disable=SC2086 # a list of keychain paths
    trap 'security list-keychains -d user -s $old; security delete-keychain "$keychain" 2>/dev/null || true; rm -rf "$work"' EXIT INT TERM
    umask 077
    pass=$(openssl rand -hex 24)
    printf '%s' "$APPLE_SIGNING_CERT_P12" | base64 --decode >"$work/cert.p12"
    security create-keychain -p "$pass" "$keychain"
    security unlock-keychain -p "$pass" "$keychain"
    # shellcheck disable=SC2086
    security list-keychains -d user -s "$keychain" $old
    security import "$work/cert.p12" -k "$keychain" -P "${APPLE_SIGNING_CERT_PASSWORD:-}" -T /usr/bin/codesign >/dev/null
    security set-key-partition-list -S apple-tool:,apple: -s -k "$pass" "$keychain" >/dev/null
    id=$(security find-identity -v -p codesigning "$keychain" | sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | head -n1)
    [ -n "$id" ] || { echo "no Developer ID Application identity in APPLE_SIGNING_CERT_P12" >&2; exit 1; }
    codesign --force --deep --options runtime --timestamp --keychain "$keychain" --sign "$id" "$app" >&2
    if [ -n "${APPLE_NOTARY_KEY:-}" ]; then
        printf '%s\n' "$APPLE_NOTARY_KEY" >"$work/notary.p8"
        ditto -c -k --keepParent "$app" "$work/app.zip"
        xcrun notarytool submit "$work/app.zip" --wait --key "$work/notary.p8" \
            --key-id "$APPLE_NOTARY_KEY_ID" --issuer "$APPLE_NOTARY_ISSUER" >&2
        xcrun stapler staple "$app" >&2
    fi
else
    codesign --force --deep --sign - "$app" >&2
fi
codesign --verify --deep --strict --verbose=2 "$app" >&2
