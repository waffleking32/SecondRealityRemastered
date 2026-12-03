#!/bin/bash
# Regenerates the replacement art in assets/art/ (see assets/art/README.md):
#   hillback-leaves.png  MNTSCRL's leaves, xBRZ 4x with alpha           (1280x800 RGBA)
# from picture-review's 1x sources (`art-src/`), and, in an optional learned stage, the learned
# upscales (the models the reviewer chose by eye from comparison sheets; see the README):
#   troll.png            TECHNO's troll, light de-dither then Real-CUGAN 4x (1280x1600 RGB)
#   lens.png             LNS&ZOOM's face, aspect-corrected then Real-ESRGAN 4x (1280x800 RGB)
#   beglogo.png          BEGLOGO's title, the same recipe, flat white restored (1280x1600 RGB)
#   jplogo.png           JPLOGO's painting, the same recipe on the painting alone, set into the
#                        source's own frame lines and black sides (1280x1600 RGB)
# from `src/`, and
#   hoi.png              the landscape band (ALKU, U2A, PAM's hold), aspect-corrected then
#                        Real-ESRGAN x4plus, at the 2x level the canvas reads (1280x300 RGB)
#   hoi-pam.png          the same band in PAM's grade, the same recipe (1280x300 RGB)
# from `art-src/` (the band without its stars), and
#   hillback-sky.png     MNTSCRL's sky, aspect-corrected then Real-ESRGAN 4x (1280x800 RGB)
# from `art-src/`. The band's sky is put right by scripts/art/hoi_sky.py, the
# flat top of MNTSCRL's sky by scripts/art/sky_top.py and the title's flat white by
# scripts/art/flat_white.py (python3, standard library).
#
# usage: scripts/art/make.sh [REVIEW_DIR]
#   REVIEW_DIR  a picture-review dump to start from; without it one is made in a temporary folder.
# env: XBRZ (default: xbrz-cli on PATH), FFMPEG (default: ffmpeg),
#   SRR_UPSCALERS  the folder holding the learned upscalers (Windows programs, run from WSL):
#                  realcugan-ncnn-vulkan-20220728-windows/realcugan-ncnn-vulkan.exe,
#                  realesrgan/realesrgan-ncnn-vulkan.exe (release 20220424, with its models/), and
#                  a `work/` folder they read and write. Without it the learned stage is skipped
#                  and the committed troll.png, lens.png, beglogo.png, jplogo.png, hoi.png,
#                  hoi-pam.png and hillback-sky.png are left alone.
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
# Prints a written file's size, pixel format and bytes.
report() { echo "$1: $("${ffmpeg%ffmpeg}ffprobe" -v error -show_entries stream=width,height,pix_fmt -of csv=p=0 "$out/$1" 2>/dev/null || true) $(stat -c %s "$out/$1") bytes"; }

# The leaves: plain xBRZ 4x. xbrz-cli keeps the alpha channel and blends colour by alpha, so the
# transparent texels' colour does not matter and an edge has no dark fringe.
"$xbrz" -f 4 -o "$work/leaves.png" "$src/hillback-leaves.png"
ff -i "$work/leaves.png" -pix_fmt rgba "$out/hillback-leaves.png"

report hillback-leaves.png

# ---- The learned stage (optional) ----
if [ -z "${SRR_UPSCALERS:-}" ]; then
    echo "learned stage skipped (SRR_UPSCALERS not set): troll.png, lens.png, beglogo.png, jplogo.png, hoi.png, hoi-pam.png and hillback-sky.png left as committed"
    exit 0
fi
cugan_dir=$SRR_UPSCALERS/realcugan-ncnn-vulkan-20220728-windows
esrgan_dir=$SRR_UPSCALERS/realesrgan
for exe in "$cugan_dir/realcugan-ncnn-vulkan.exe" "$esrgan_dir/realesrgan-ncnn-vulkan.exe"; do
    [ -x "$exe" ] || { echo "missing $exe" >&2; exit 1; }
done
for f in troll lens beglogo jplogo; do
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
report troll.png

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
report lens.png

# The landscape band, in HOI's colours (hoi) and in PAM's grade (hoi-pam: the grade recolours by
# palette index, so the graded band is its own file, made the same way). The source is
# picture-review's art-src band without its stars (the smooth style draws them itself). 1: rows
# stretched 2.4 times (on screen a band texel is 1 x 1.2 units): nearest neighbour to 640x1800,
# then an area reduction to 640x360. 2: Real-ESRGAN realesrgan-x4plus 4x (2560x1440). 3: lanczos3
# to the 2x level the canvas reads, 1280x300. 4: the sky put right (scripts/art/hoi_sky.py: the
# model lifts the flat sky from (0,0,12) toward (0,3,17), which would show as a seam under the
# canvas's sky, so the flat sky is the source's; it lifts the horizon glow's colours too, so the
# glow keeps the model's smooth shape with each row's mean colour matched to the source's; and it
# erases or tints three ridge texels, which are put back; the mountains stay the model's). The
# mask of sky texels is HOI's band for both (the pixels are the same).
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
    report "$f.png"
done

# MNTSCRL's sky (filled under the leaves; the leaves are their own file). 1: aspect correction, as
# the lens face (a picture pixel is 5:6 on screen): 320x240. 2: Real-ESRGAN realesr-animevideov3
# 4x (1280x960). 3: lanczos3 back to the picture's shape at 4x, 1280x800. 4: the flat night sky
# at the top restored to palette entry 1 (scripts/art/sky_top.py: the model darkens it from
# (8,8,28) to about (8,8,26), and in portrait smooth continues entry 1 above the picture, so the
# join would step); the clouds stay the model's.
ff -i "$src/hillback-sky.png" \
    -vf "scale=iw*5:ih*6:flags=neighbor,format=gbrp,scale=320:240:flags=area+accurate_rnd,format=rgb24" \
    "$xfer/sky-asp.png"
rm -f "$xfer/sky-esr.png"
(cd "$esrgan_dir" && ./realesrgan-ncnn-vulkan.exe -i '..\work\make-art\sky-asp.png' \
    -o '..\work\make-art\sky-esr.png' -n realesr-animevideov3 -s 4) >/dev/null 2>&1 || true
[ -s "$xfer/sky-esr.png" ] || { echo "Real-ESRGAN wrote no $xfer/sky-esr.png" >&2; exit 1; }
ff -i "$xfer/sky-esr.png" \
    -vf "format=gbrp,scale=1280:800:flags=lanczos+accurate_rnd:param0=3,format=rgb24" \
    -f rawvideo -pix_fmt rgb24 "$work/sky-model.rgb"
ff -i "$src/hillback-sky.png" -f rawvideo -pix_fmt rgb24 "$work/sky-src.rgb"
python3 "$root/scripts/art/sky_top.py" "$work/sky-src.rgb" "$work/sky-model.rgb" "$work/sky-out.rgb"
ff -f rawvideo -pix_fmt rgb24 -s 1280x800 -i "$work/sky-out.rgb" \
    -pred mixed -compression_level 100 "$out/hillback-sky.png"
report hillback-sky.png

# BEGLOGO's title (D, chosen 2026-12-02). 1: aspect correction (a picture pixel is 1 wide by 0.6
# tall on screen): nearest neighbour x5 wide and x3 tall (1600x1200), then an area reduction to
# square pixels, 533x400. 2: Real-ESRGAN realesr-animevideov3 4x (2132x1600). 3: lanczos3 back to
# the picture's shape at 4x, 1280x1600. 4: the flat white restored (scripts/art/flat_white.py: the
# background is entry 1, pure white; the model leaves part of it at 248-254, and smooth continues
# the white to the frame's edges and GLENZ holds the picture for ten seconds, so a join and a
# mottle would show); the painting stays the model's.
ff -i "$review/src/beglogo.png" \
    -vf "scale=iw*5:ih*3:flags=neighbor,format=gbrp,scale=533:400:flags=area+accurate_rnd,format=rgb24" \
    "$xfer/beglogo-asp.png"
rm -f "$xfer/beglogo-esr.png"
(cd "$esrgan_dir" && ./realesrgan-ncnn-vulkan.exe -i '..\work\make-art\beglogo-asp.png' \
    -o '..\work\make-art\beglogo-esr.png' -n realesr-animevideov3 -s 4) >/dev/null 2>&1 || true
[ -s "$xfer/beglogo-esr.png" ] || { echo "Real-ESRGAN wrote no $xfer/beglogo-esr.png" >&2; exit 1; }
ff -i "$xfer/beglogo-esr.png" \
    -vf "format=gbrp,scale=1280:1600:flags=lanczos+accurate_rnd:param0=3,format=rgb24" \
    -f rawvideo -pix_fmt rgb24 "$work/beglogo-model.rgb"
ff -i "$review/src/beglogo.png" -f rawvideo -pix_fmt rgb24 "$work/beglogo-src.rgb"
python3 "$root/scripts/art/flat_white.py" "$work/beglogo-src.rgb" "$work/beglogo-model.rgb" \
    "$work/beglogo-out.rgb"
ff -f rawvideo -pix_fmt rgb24 -s 1280x1600 -i "$work/beglogo-out.rgb" \
    -pred mixed -compression_level 100 "$out/beglogo.png"
report beglogo.png

# JPLOGO's painting (D, chosen 2026-12-02). The picture is the painting (columns 72-252) between
# white frame lines (70-71, 253-254) on black, with a small mark at columns 256-257; the part
# shows the strip, columns 70-253 (logos::picture::jplogo_strip). 1: the painting alone, with 8
# columns of its edge texels repeated on each side (197x400), so the model sees no hard black or
# white border. 2: aspect correction as the title's: 985x1200 nearest, area to 328x400. 3:
# Real-ESRGAN realesr-animevideov3 4x (1312x1600). 4: lanczos3 to the padded painting at 4x,
# 788x1600, and its inner 724 columns (32-755, the painting) set at art columns 288-1011 over a
# nearest-neighbour 4x enlargement of the source, so the frame lines, the black sides and the mark
# are the source's own texels exactly and nothing the part reads outside the painting is the
# model's.
ff -i "$review/src/jplogo.png" -filter_complex \
    "[0]split=3[a][b][c];[a]crop=1:400:72:0,scale=8:400:flags=neighbor[l];[b]crop=181:400:72:0[m];[c]crop=1:400:252:0,scale=8:400:flags=neighbor[r];[l][m][r]hstack=inputs=3,scale=iw*5:ih*3:flags=neighbor,format=gbrp,scale=328:400:flags=area+accurate_rnd,format=rgb24" \
    "$xfer/jplogo-asp.png"
rm -f "$xfer/jplogo-esr.png"
(cd "$esrgan_dir" && ./realesrgan-ncnn-vulkan.exe -i '..\work\make-art\jplogo-asp.png' \
    -o '..\work\make-art\jplogo-esr.png' -n realesr-animevideov3 -s 4) >/dev/null 2>&1 || true
[ -s "$xfer/jplogo-esr.png" ] || { echo "Real-ESRGAN wrote no $xfer/jplogo-esr.png" >&2; exit 1; }
ff -i "$review/src/jplogo.png" -i "$xfer/jplogo-esr.png" -filter_complex \
    "[0]scale=iw*4:ih*4:flags=neighbor,format=rgb24,split=2[a][b];[a]crop=288:1600:0:0[l];[b]crop=268:1600:1012:0[r];[1]format=gbrp,scale=788:1600:flags=lanczos+accurate_rnd:param0=3,format=rgb24,crop=724:1600:32:0[m];[l][m][r]hstack=inputs=3,format=rgb24" \
    -pred mixed -compression_level 100 "$out/jplogo.png"
report jplogo.png
