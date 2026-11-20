#!/bin/bash
# Regenerates the replacement art of review round 4 in assets/art/ (see assets/art/README.md):
#   sword.png            the RAYSCRL sword, xBRZ 4x with alpha          (1600x136 RGBA)
#   hillback-leaves.png  MNTSCRL's leaves, xBRZ 4x with alpha           (1280x800 RGBA)
#   hillback-sky.png     MNTSCRL's sky, de-dithered then upscaled 4x    (1280x800 RGB)
# from picture-review's 1x sources (`art-src/`).
#
# usage: scripts/art/make.sh [REVIEW_DIR]
#   REVIEW_DIR  a picture-review dump to start from; without it one is made in a temporary folder.
# env: XBRZ (default: xbrz-cli on PATH), FFMPEG (default: ffmpeg).
#
# This script is outside the build: nothing here is compiled or linked into the program. xbrz-cli
# (crates.io xbrz-cli 0.3.0 on the xbrz-rs library) is GPL-3.0-only and is only run here as a
# tool; only the images it writes ship, as data. ffmpeg 8.0.1 made the shipped files; another
# version may round a filter differently, so a rerun may differ by a few levels.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
xbrz=${XBRZ:-xbrz-cli}
ffmpeg=${FFMPEG:-ffmpeg}
out=$root/assets/art
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

if [ $# -ge 1 ]; then
    review=$1
else
    review=$work/review
    (cd "$root" && cargo run -q -p picture-review --release -- "$review")
fi
src=$review/art-src
for f in sword hillback-leaves hillback-sky; do
    [ -f "$src/$f.png" ] || { echo "missing $src/$f.png (run picture-review)" >&2; exit 1; }
done
ff() { "$ffmpeg" -hide_banner -loglevel error -y "$@"; }

# The sword and the leaves: plain xBRZ 4x. xbrz-cli keeps the alpha channel and blends colour by
# alpha, so the transparent texels' colour does not matter and an edge has no dark fringe.
"$xbrz" -f 4 -o "$work/sword.png" "$src/sword.png"
ff -i "$work/sword.png" -pix_fmt rgba "$out/sword.png"
"$xbrz" -f 4 -o "$work/leaves.png" "$src/hillback-leaves.png"
ff -i "$work/leaves.png" -pix_fmt rgba "$out/hillback-leaves.png"

# The sky: plain xBRZ turns the dithered clouds into contour "worms", so de-dither first.
#   nlmeans at 1x -> xBRZ 6x -> bilateral -> area down to 4x, then 35 % of the dither's own detail
#   (lanczos 4x of the sky minus lanczos 4x of its de-dithered self) added back.
ff -i "$src/hillback-sky.png" -vf "format=gbrp,nlmeans=s=3:p=3:r=7,format=rgb24" "$work/nlm.png"
"$xbrz" -f 6 -o "$work/nlm6.png" "$work/nlm.png"
ff -i "$work/nlm6.png" -vf "format=gbrp,bilateral=sigmaS=3.5:sigmaR=0.05:planes=7,format=rgb24,format=gbrp,scale=iw*2/3:ih*2/3:flags=area,format=rgb24" "$work/base.png"
lanczos="format=gbrp,scale=iw*4:ih*4:flags=lanczos+accurate_rnd:param0=3,format=rgb24"
ff -i "$src/hillback-sky.png" -i "$work/nlm.png" -filter_complex \
    "[0]$lanczos[a];[1]$lanczos[n];[a][n]blend=all_expr='clip(128+A-B,0,255)'" "$work/detail.png"
ff -i "$work/base.png" -i "$work/detail.png" -filter_complex \
    "[0]format=rgb24[a];[1]format=rgb24[b];[a][b]blend=all_expr='clip(A+0.35*(B-128),0,255)',format=rgb24" \
    "$out/hillback-sky.png"

for f in sword hillback-leaves hillback-sky; do
    echo "$f.png: $("${ffmpeg%ffmpeg}ffprobe" -v error -show_entries stream=width,height,pix_fmt -of csv=p=0 "$out/$f.png" 2>/dev/null || true) $(stat -c %s "$out/$f.png") bytes"
done
