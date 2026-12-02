#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 2 ]]; then
    printf 'Usage: %s path/to/discobox path/to/Discobox.app\n' "$0" >&2
    exit 2
fi

packaging_dir=$(cd "$(dirname "$0")" && pwd)
app=$2
mkdir -p "$app/Contents/MacOS"
install -m 755 "$1" "$app/Contents/MacOS/discobox"
install -m 644 "$packaging_dir/Info.plist" "$app/Contents/Info.plist"
