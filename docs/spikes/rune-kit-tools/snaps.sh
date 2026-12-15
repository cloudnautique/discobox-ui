#!/usr/bin/env bash
# usage: snaps.sh <outdir>   (renders each window/scene, light and dark; --demo only)
out=$1; mkdir -p "$out"
for ws in main:shell-box main:inspector-box main:pool-network settings:notifications settings:harnesses settings:credentials; do
  w=${ws%%:*}; scene=${ws##*:}
  for mode in light dark; do
    DISCOBOX_SNAP_APPEARANCE=$mode RUNE_SYSTEM_FONTS=off /workspace/discobox-ui/target/debug/discobox --demo --window "$w" --snap "$out/$scene-$mode.png" --scene "$scene" --settle >/dev/null 2>$out/err.txt || { echo "FAIL $w/$scene/$mode"; head -c 300 $out/err.txt; }
  done
done
rm -f $out/err.txt
