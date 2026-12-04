#!/usr/bin/env bash
set -euo pipefail

# Optional, for the separate Discobox Dev app (.github/workflows/dev-build.yml):
#   DISCOBOX_APP_NAME    the app's name (CFBundleName), e.g. "Discobox Dev"
#   DISCOBOX_BUNDLE_ID   its bundle identifier, so it never replaces Discobox
#   DISCOBOX_APP_VERSION its short version string, e.g. the commit it was built from
#   DISCOBOX_NO_URL_SCHEMES=1  leave discobox:// links to the real app
if [[ $# -ne 2 ]]; then
    printf 'Usage: %s path/to/discobox path/to/Discobox.app\n' "$0" >&2
    exit 2
fi

packaging_dir=$(cd "$(dirname "$0")" && pwd)
app=$2
png="$packaging_dir/../assets/brand/favicon.png"
work=$(mktemp -d "${TMPDIR:-/tmp}/discobox-icon.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
iconset="$work/Discobox.iconset"
mkdir -p "$iconset"

# Match the Swift app's iconset sizes.
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "$png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" "$png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$work/Discobox.icns"

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 "$1" "$app/Contents/MacOS/discobox"
install -m 644 "$packaging_dir/Info.plist" "$app/Contents/Info.plist"
install -m 644 "$work/Discobox.icns" "$app/Contents/Resources/Discobox.icns"

plist="$app/Contents/Info.plist"
if [[ -n "${DISCOBOX_APP_NAME:-}" ]]; then
    plutil -replace CFBundleName -string "$DISCOBOX_APP_NAME" "$plist"
    plutil -replace CFBundleDisplayName -string "$DISCOBOX_APP_NAME" "$plist"
fi
if [[ -n "${DISCOBOX_BUNDLE_ID:-}" ]]; then
    plutil -replace CFBundleIdentifier -string "$DISCOBOX_BUNDLE_ID" "$plist"
fi
if [[ -n "${DISCOBOX_APP_VERSION:-}" ]]; then
    plutil -replace CFBundleShortVersionString -string "$DISCOBOX_APP_VERSION" "$plist"
fi
if [[ "${DISCOBOX_NO_URL_SCHEMES:-}" == 1 ]]; then
    plutil -remove CFBundleURLTypes "$plist"
fi
plutil -lint "$plist" >/dev/null
