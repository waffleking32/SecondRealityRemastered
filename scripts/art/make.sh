#!/bin/bash
# Regenerates the replacement art of review round 4 in assets/art/ (see assets/art/README.md):
#   hillback-leaves.png  MNTSCRL's leaves, xBRZ 4x with alpha           (1280x800 RGBA)
#   hillback-sky.png     MNTSCRL's sky, de-dithered then upscaled 4x    (1280x800 RGB)
# from picture-review's 1x sources (`art-src/`), and, in an optional learned stage, the art of
# the learned-art round (docs/superpowers/rulings/2026-11-28-learned-art.md):
#   troll.png            TECHNO's troll, light de-dither then Real-CUGAN 4x (1280x1600 RGB)
#   lens.png             LNS&ZOOM's face, aspect-corrected then Real-ESRGAN 4x (1280x800 RGB)
# from `src/`, and
#   hoi.png              the landscape band (ALKU, U2A, PAM's hold), aspect-corrected then
#                        Real-ESRGAN x4plus, at the 2x level the canvas reads (1280x300 RGB)
#   hoi-pam.png          the same band in PAM's grade, the same recipe (1280x300 RGB)
# from `art-src/` (the band without its stars). The band's sky is restored from the source by
# scripts/art/hoi_sky.py (python3, standard library).
#
# usage: scripts/art/make.sh [REVIEW_DIR]
#   REVIEW_DIR  a picture-review dump to start from; without it one is made in a temporary folder.
# env: XBRZ (default: xbrz-cli on PATH), FFMPEG (default: ffmpeg),
#   SRR_UPSCALERS  the folder holding the learned upscalers (Windows programs, run from WSL):
#                  realcugan-ncnn-vulkan-20220728-windows/realcugan-ncnn-vulkan.exe,
#                  realesrgan/realesrgan-ncnn-vulkan.exe (release 20220424, with its models/), and
#                  a `work/` folder they read and write. Without it the learned stage is skipped
#                  and the committed troll.png, lens.png, hoi.png and hoi-pam.png are left alone.
#
# This script is outside the build: nothing here is compiled or linked into the program. xbrz-cli
# (crates.io xbrz-cli 0.3.0 on the xbrz-rs library) is GPL-3.0-only and is only run here as a
# tool; only the images it writes ship, as data. ffmpeg 8.0.1 made the shipped files; another
# version may round a filter differently, so a rerun may differ by a few levels.
# The learned upscalers (Real-CUGAN: realcugan-ncnn-vulkan 20220728, MIT, with its MIT weights;
# Real-ESRGAN: realesrgan-ncnn-vulkan 20220424, BSD-3-Clause, with its BSD-3-Clause weights) are
# only run here as tools too; only the images they write ship. None of their code or weights is
# in this repository.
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
for f in hillback-leaves hillback-sky; do
    [ -f "$src/$f.png" ] || { echo "missing $src/$f.png (run picture-review)" >&2; exit 1; }
done
ff() { "$ffmpeg" -hide_banner -loglevel error -y "$@"; }

# The leaves: plain xBRZ 4x. xbrz-cli keeps the alpha channel and blends colour by alpha, so the
# transparent texels' colour does not matter and an edge has no dark fringe.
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

for f in hillback-leaves hillback-sky; do
    echo "$f.png: $("${ffmpeg%ffmpeg}ffprobe" -v error -show_entries stream=width,height,pix_fmt -of csv=p=0 "$out/$f.png" 2>/dev/null || true) $(stat -c %s "$out/$f.png") bytes"
done

# ---- The learned stage (optional) ----
if [ -z "${SRR_UPSCALERS:-}" ]; then
    echo "learned stage skipped (SRR_UPSCALERS not set): troll.png, lens.png, hoi.png and hoi-pam.png left as committed"
    exit 0
fi
cugan_dir=$SRR_UPSCALERS/realcugan-ncnn-vulkan-20220728-windows
esrgan_dir=$SRR_UPSCALERS/realesrgan
for exe in "$cugan_dir/realcugan-ncnn-vulkan.exe" "$esrgan_dir/realesrgan-ncnn-vulkan.exe"; do
    [ -x "$exe" ] || { echo "missing $exe" >&2; exit 1; }
done
for f in troll lens; do
    [ -f "$review/src/$f.png" ] || { echo "missing $review/src/$f.png (run picture-review)" >&2; exit 1; }
done
for f in hoi hoi-pam; do
    [ -f "$src/$f.png" ] || { echo "missing $src/$f.png (run picture-review)" >&2; exit 1; }
done
# The programs read and write under their own work folder, by Windows relative paths.
xfer=$SRR_UPSCALERS/work/make-art
mkdir -p "$xfer"

# The troll. 1: each row's black border (columns 0-43, 277-319) takes the row's edge texel, the
# smooth style's own picture (techno::troll::painted_indices): with the black border the model
# darkens the painting's edge columns. 2: light de-dither (nlmeans s=2) at 1x. 3: Real-CUGAN se
# 4x, no denoise, no aspect correction. 4: the border columns of the result (0-175, 1108-1279)
# take each row's edge texel again, so nothing of the model's output there is read.
ff -i "$review/src/troll.png" -filter_complex \
    "[0]split=3[a][b][c];[a]crop=1:400:44:0,scale=44:400:flags=neighbor[l];[b]crop=233:400:44:0[m];[c]crop=1:400:276:0,scale=43:400:flags=neighbor[r];[l][m][r]hstack=inputs=3,format=rgb24" \
    "$work/troll-filled.png"
ff -i "$work/troll-filled.png" -vf "format=gbrp,nlmeans=s=2:p=3:r=7,format=rgb24" "$xfer/troll-dd.png"
rm -f "$xfer/troll-cugan.png"
(cd "$cugan_dir" && ./realcugan-ncnn-vulkan.exe -i '..\work\make-art\troll-dd.png' \
    -o '..\work\make-art\troll-cugan.png' -s 4 -n -1 -m models-se) >/dev/null 2>&1 || true
[ -s "$xfer/troll-cugan.png" ] || { echo "Real-CUGAN wrote no $xfer/troll-cugan.png" >&2; exit 1; }
ff -i "$xfer/troll-cugan.png" -filter_complex \
    "[0]split=3[a][b][c];[a]crop=1:1600:176:0,scale=176:1600:flags=neighbor[l];[b]crop=932:1600:176:0[m];[c]crop=1:1600:1107:0,scale=172:1600:flags=neighbor[r];[l][m][r]hstack=inputs=3,format=rgb24" \
    -pred mixed -compression_level 100 "$out/troll.png"
echo "troll.png: $("${ffmpeg%ffmpeg}ffprobe" -v error -show_entries stream=width,height,pix_fmt -of csv=p=0 "$out/troll.png" 2>/dev/null || true) $(stat -c %s "$out/troll.png") bytes"

# The lens face. 1: aspect correction (a picture pixel is 5:6 on screen): nearest neighbour to
# 1600x1200, then an area reduction to square pixels, 320x240. 2: Real-ESRGAN
# realesr-animevideov3 4x (1280x960). 3: lanczos3 back to the picture's shape at 4x, 1280x800.
# 4: everything outside the painted area (picture x 47-282, y 6-189; art x 188-1131, y 24-759)
# black, as the picture's border is (the model and the lanczos step leave a faint rim there).
ff -i "$review/src/lens.png" \
    -vf "scale=iw*5:ih*6:flags=neighbor,format=gbrp,scale=320:240:flags=area+accurate_rnd,format=rgb24" \
    "$xfer/lens-asp.png"
rm -f "$xfer/lens-esr.png"
(cd "$esrgan_dir" && ./realesrgan-ncnn-vulkan.exe -i '..\work\make-art\lens-asp.png' \
    -o '..\work\make-art\lens-esr.png' -n realesr-animevideov3 -s 4) >/dev/null 2>&1 || true
[ -s "$xfer/lens-esr.png" ] || { echo "Real-ESRGAN wrote no $xfer/lens-esr.png" >&2; exit 1; }
ff -i "$xfer/lens-esr.png" \
    -vf "format=gbrp,scale=1280:800:flags=lanczos+accurate_rnd:param0=3,format=rgb24,crop=944:736:188:24,pad=1280:800:188:24:black,format=rgb24" \
    -pred mixed -compression_level 100 "$out/lens.png"
echo "lens.png: $("${ffmpeg%ffmpeg}ffprobe" -v error -show_entries stream=width,height,pix_fmt -of csv=p=0 "$out/lens.png" 2>/dev/null || true) $(stat -c %s "$out/lens.png") bytes"

# The landscape band, in HOI's colours (hoi) and in PAM's grade (hoi-pam: the grade recolours by
# palette index, so the graded band is its own file, made the same way). The source is
# picture-review's art-src band without its stars (the smooth style draws them itself). 1: aspect
# correction (a band texel is 1:2.4 on screen): nearest neighbour to 640x1800, then an area
# reduction to square pixels, 640x360. 2: Real-ESRGAN realesrgan-x4plus 4x (2560x1440). 3: lanczos3
# to the 2x level the canvas reads, 1280x300. 4: the sky restored from the source
# (scripts/art/hoi_sky.py: the model lifts the flat sky from (0,0,12) toward (0,3,17), which would
# show as a seam under the canvas's sky, and erases or tints three ridge texels; the mountains
# stay the model's). The mask of sky texels is HOI's band for both (the pixels are the same).
ff -i "$src/hoi.png" -f rawvideo -pix_fmt rgb24 "$work/hoi-mask.rgb"
for f in hoi hoi-pam; do
    ff -i "$src/$f.png" \
        -vf "scale=iw:ih*12:flags=neighbor,format=gbrp,scale=640:360:flags=area+accurate_rnd,format=rgb24" \
        "$xfer/$f-asp.png"
    rm -f "$xfer/$f-esr.png"
    (cd "$esrgan_dir" && ./realesrgan-ncnn-vulkan.exe -i "..\\work\\make-art\\$f-asp.png" \
        -o "..\\work\\make-art\\$f-esr.png" -n realesrgan-x4plus -s 4) >/dev/null 2>&1 || true
    [ -s "$xfer/$f-esr.png" ] || { echo "Real-ESRGAN wrote no $xfer/$f-esr.png" >&2; exit 1; }
    ff -i "$xfer/$f-esr.png" \
        -vf "format=gbrp,scale=1280:300:flags=lanczos+accurate_rnd:param0=3,format=rgb24" \
        -f rawvideo -pix_fmt rgb24 "$work/$f-model.rgb"
    ff -i "$src/$f.png" -f rawvideo -pix_fmt rgb24 "$work/$f-src.rgb"
    python3 "$root/scripts/art/hoi_sky.py" "$work/hoi-mask.rgb" "$work/$f-src.rgb" \
        "$work/$f-model.rgb" "$work/$f-out.rgb"
    ff -f rawvideo -pix_fmt rgb24 -s 1280x300 -i "$work/$f-out.rgb" \
        -pred mixed -compression_level 100 "$out/$f.png"
    echo "$f.png: $("${ffmpeg%ffmpeg}ffprobe" -v error -show_entries stream=width,height,pix_fmt -of csv=p=0 "$out/$f.png" 2>/dev/null || true) $(stat -c %s "$out/$f.png") bytes"
done
