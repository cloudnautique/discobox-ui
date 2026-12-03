#!/usr/bin/env bash
set -euo pipefail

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
