#!/usr/bin/env python3
"""Restores the landscape band's sky in a learned upscale (scripts/art/make.sh, learned stage).

usage: hoi_sky.py MASK.rgb SOURCE.rgb MODEL.rgb OUT.rgb

MASK.rgb    the star-free HOI band at 1x (640x150, raw RGB): it says which texels are sky.
SOURCE.rgb  the band whose colours are restored, at 1x (640x150, raw RGB): HOI's own band, or
            the same pixels in PAM's grade (the pixels are the same, so MASK is HOI's for both).
MODEL.rgb   the model's band at the 2x level the canvas reads (1280x300, raw RGB).
OUT.rgb     the result (1280x300, raw RGB).

Real-ESRGAN x4plus lifts the band's flat sky from (0,0,12) toward (0,3,17) and shifts the glow
at the horizon, so a seam would show where the band meets the canvas's sky above it; it also
erases or tints the three bright ridge texels the star remover keeps ((282,98), (376,93),
(628,65)). The sky texels are the texels with green 0 (the flat sky and the glow) and the
star-coloured texels touching them (6-bit channels within 3 of each other, max >= 6: the three
ridge texels). Each 2x pixel takes the source there, upscaled 2x by the canvas's own filter (a
Catmull-Rom in linear light clamped to the 2x2 nearest texels, `picture_sample`), weighted by
w = clamp((d - 0.5) / 2, 0, 1), d the distance in 2x pixels from the pixel's centre to the
nearest texel that is not sky. So the sky more than 2.5 2x pixels (1.25 texels) from the
mountains is the source's exactly, the mountains are the model's, and the model's silhouette
fades into the source's sky over two 2x pixels. The three ridge texels' 2x2 blocks are the
source texel's colour. Python's standard library only.
"""

import math
import sys

W, H = 640, 150
K = 2
OW, OH = W * K, H * K


def read(path, w, h):
    data = open(path, "rb").read()
    assert len(data) == w * h * 3, (path, len(data))
    return data


def decode(v):
    c = v / 255.0
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def encode(l):
    l = min(max(l, 0.0), 1.0)
    c = l * 12.92 if l <= 0.0031308 else 1.055 * l ** (1 / 2.4) - 0.055
    return int(c * 255.0 + 0.5)


def catmull(t):
    """The four Catmull-Rom weights at fraction t."""
    t2, t3 = t * t, t * t * t
    return (
        -0.5 * t3 + t2 - 0.5 * t,
        1.5 * t3 - 2.5 * t2 + 1.0,
        -1.5 * t3 + 2.0 * t2 + 0.5 * t,
        0.5 * t3 - 0.5 * t2,
    )


def sky_mask(mask):
    """Whether each 1x texel is sky: green 0, or star-coloured and touching green 0."""
    px = lambda x, y: mask[3 * (y * W + x) : 3 * (y * W + x) + 3]
    green0 = [[px(x, y)[1] == 0 for x in range(W)] for y in range(H)]
    sky = [row[:] for row in green0]
    kept = []
    for y in range(H):
        for x in range(W):
            if green0[y][x]:
                continue
            s = [round(v * 63 / 255) for v in px(x, y)]
            if max(s) - min(s) > 3 or max(s) < 6:
                continue
            if any(
                green0[v][u]
                for v in range(max(0, y - 1), min(H, y + 2))
                for u in range(max(0, x - 1), min(W, x + 2))
            ):
                sky[y][x] = True
                kept.append((x, y))
    return sky, kept


def distances(sky):
    """For each 2x pixel, the distance in 2x pixels from its centre to the nearest texel (a
    K x K square) that is not sky; 0 inside one. Searched within 4 texels (enough for w)."""
    out = [[0.0] * OW for _ in range(OH)]
    reach = 4
    for oy in range(OH):
        cy = oy + 0.5
        ty = oy // K
        for ox in range(OW):
            tx = ox // K
            if not sky[ty][tx]:
                continue
            cx = ox + 0.5
            best = 1e9
            for v in range(max(0, ty - reach), min(H, ty + reach + 1)):
                for u in range(max(0, tx - reach), min(W, tx + reach + 1)):
                    if sky[v][u]:
                        continue
                    dx = max(K * u - cx, 0.0, cx - K * (u + 1))
                    dy = max(K * v - cy, 0.0, cy - K * (v + 1))
                    best = min(best, math.hypot(dx, dy))
            out[oy][ox] = best
    return out


def main():
    mask_path, src_path, model_path, out_path = sys.argv[1:5]
    mask = read(mask_path, W, H)
    src = read(src_path, W, H)
    model = read(model_path, OW, OH)
    sky, kept = sky_mask(mask)
    lin = [decode(v) for v in src]
    d = distances(sky)
    out = bytearray(model)
    restored = exact = 0
    for oy in range(OH):
        # The 2x pixel's centre in texel coordinates; texel centres at integer + 0.5.
        sy = (oy + 0.5) / K - 0.5
        y0 = math.floor(sy)
        wy = catmull(sy - y0)
        for ox in range(OW):
            w = min(max((d[oy][ox] - 0.5) / 2.0, 0.0), 1.0)
            if w <= 0.0:
                continue
            sx = (ox + 0.5) / K - 0.5
            x0 = math.floor(sx)
            wx = catmull(sx - x0)
            i = 3 * (oy * OW + ox)
            for c in range(3):
                acc = 0.0
                for j in range(4):
                    y = min(max(y0 - 1 + j, 0), H - 1)
                    row = 3 * y * W + c
                    acc += wy[j] * sum(
                        wx[k] * lin[row + 3 * min(max(x0 - 1 + k, 0), W - 1)] for k in range(4)
                    )
                near = [
                    lin[3 * (min(max(y0 + b, 0), H - 1) * W + min(max(x0 + a, 0), W - 1)) + c]
                    for b in (0, 1)
                    for a in (0, 1)
                ]
                acc = min(max(acc, min(near)), max(near))
                m = decode(model[i + c])
                out[i + c] = encode(w * acc + (1.0 - w) * m)
            restored += 1
            exact += w >= 1.0
    # The kept ridge texels: their 2x2 blocks are the source texel itself, so each stays a point of
    # its own colour (the canvas draws it filtered, as today's 1x texel is).
    for x, y in kept:
        for oy in range(K * y, K * y + K):
            for ox in range(K * x, K * x + K):
                i = 3 * (oy * OW + ox)
                out[i : i + 3] = src[3 * (y * W + x) : 3 * (y * W + x) + 3]
    open(out_path, "wb").write(out)
    print(
        f"sky texels {sum(map(sum, sky))}, kept star-coloured {kept}; "
        f"2x pixels restored {restored}, fully {exact}"
    )


if __name__ == "__main__":
    main()
