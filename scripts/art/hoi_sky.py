#!/usr/bin/env python3
"""Restores the landscape band's sky in a learned upscale (scripts/art/make.sh, learned stage).

usage: hoi_sky.py MASK.rgb SOURCE.rgb MODEL.rgb OUT.rgb

MASK.rgb    the star-free HOI band at 1x (640x150, raw RGB): it says which texels are sky.
SOURCE.rgb  the band whose colours are restored, at 1x (640x150, raw RGB): HOI's own band, or
            the same pixels in PAM's grade (the pixels are the same, so MASK is HOI's for both).
MODEL.rgb   the model's band at the 2x level the canvas reads (1280x300, raw RGB).
OUT.rgb     the result (1280x300, raw RGB).

Real-ESRGAN x4plus lifts the band's flat sky from (0,0,12) toward (0,3,17), so a seam would
show where the band meets the canvas's sky above it, and it lifts the magenta horizon glow too
(up to +4 red, +3 green, +5 blue, 8-bit); it also erases or tints the three bright ridge texels
the star remover keeps ((282,98), (376,93), (628,65)). The glow it draws is a smooth gradient,
where the source's is dithered steps; that smooth shape is the look the owner chose.

The sky texels are the texels with green 0 (the flat sky and the glow) and the star-coloured
texels touching them (6-bit channels within 3 of each other, max >= 6: the three ridge texels).
The glow texels are the sky texels with blue above the flat sky's (16 and up, 8-bit); the rest of
the sky is the flat sky, and one black texel at (368,88) that sits on the glow's top edge and is
kept as a point like the ridge texels (in PAM's grade it is the flat sky's colour).

The source, upscaled 2x by the canvas's own filter (a Catmull-Rom in linear light clamped to the
2x2 nearest texels, `picture_sample`), is what the build drew before the art: call it B.

1. The glow keeps the model's shape with the source's colours. For each 2x row and channel, the
   gain g = mean(B) / mean(model) in linear light over the row's sky pixels with w = 1 (below),
   smoothed over rows by a [1 4 6 4 1] / 16 kernel (rows without such pixels take the nearest
   row's gain). The corrected model is C = model * (1 + w (g - 1)), w = clamp((d - 0.5) / 2, 0, 1)
   with d the distance in 2x pixels from the pixel's centre to the nearest texel that is not
   sky, so the mountains are the model's and its silhouette keeps its own edge.
2. The flat sky is the source's, as before: R = w B + (1 - w) model (the sky more than 2.5 2x
   pixels from the mountains is B exactly, the model's silhouette fades into it over two 2x
   pixels).
3. Each sky pixel is f R + (1 - f) C, f = clamp((e - 0.5) / 4, 0, 1), e the distance in 2x pixels
   to the nearest glow texel: the flat sky more than 4.5 2x pixels (2.25 texels) from the glow is
   R, so it is exactly the canvas's sky colour, and it fades into the corrected glow over four 2x
   pixels.
4. The kept texels' 2x2 blocks (the three ridge texels and the black point) are the source
   texel's colour.

Python's standard library only.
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
    """Whether each 1x texel is sky (green 0, or star-coloured and touching green 0), the kept
    star-coloured texels, and whether each texel is glow (green 0, blue above the flat sky's)."""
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
    flat = px(0, 0)
    assert flat == bytes((0, 0, 12)), flat
    glow = [[green0[y][x] and px(x, y)[2] > flat[2] for x in range(W)] for y in range(H)]
    # Sky texels darker than the flat sky (one black point at (368,88)) are kept like the ridge.
    kept += [
        (x, y)
        for y in range(H)
        for x in range(W)
        if green0[y][x] and px(x, y)[2] < flat[2]
    ]
    return sky, kept, glow


def distances(inside, reach):
    """For each 2x pixel, the distance in 2x pixels from its centre to the nearest texel (a
    K x K square) that is not `inside`; 0 inside one, 1e9 beyond `reach` texels."""
    out = [[0.0] * OW for _ in range(OH)]
    for oy in range(OH):
        cy = oy + 0.5
        ty = oy // K
        for ox in range(OW):
            tx = ox // K
            if not inside[ty][tx]:
                continue
            cx = ox + 0.5
            best = 1e9
            for v in range(max(0, ty - reach), min(H, ty + reach + 1)):
                for u in range(max(0, tx - reach), min(W, tx + reach + 1)):
                    if inside[v][u]:
                        continue
                    dx = max(K * u - cx, 0.0, cx - K * (u + 1))
                    dy = max(K * v - cy, 0.0, cy - K * (v + 1))
                    best = min(best, math.hypot(dx, dy))
            out[oy][ox] = best
    return out


def upscale(lin, ox, oy, c):
    """The source at 2x pixel (ox, oy), channel c, by the canvas's filter (linear light)."""
    sy = (oy + 0.5) / K - 0.5
    y0 = math.floor(sy)
    wy = catmull(sy - y0)
    sx = (ox + 0.5) / K - 0.5
    x0 = math.floor(sx)
    wx = catmull(sx - x0)
    acc = 0.0
    for j in range(4):
        y = min(max(y0 - 1 + j, 0), H - 1)
        row = 3 * y * W + c
        acc += wy[j] * sum(wx[k] * lin[row + 3 * min(max(x0 - 1 + k, 0), W - 1)] for k in range(4))
    near = [
        lin[3 * (min(max(y0 + b, 0), H - 1) * W + min(max(x0 + a, 0), W - 1)) + c]
        for b in (0, 1)
        for a in (0, 1)
    ]
    return min(max(acc, min(near)), max(near))


def main():
    mask_path, src_path, model_path, out_path = sys.argv[1:5]
    mask = read(mask_path, W, H)
    src = read(src_path, W, H)
    model = read(model_path, OW, OH)
    sky, kept, glow = sky_mask(mask)
    lin = [decode(v) for v in src]
    ws = [[min(max((d - 0.5) / 2.0, 0.0), 1.0) for d in row] for row in distances(sky, 4)]
    # Distance to the glow: inside = every texel that is not glow.
    fs = [
        [min(max((e - 0.5) / 4.0, 0.0), 1.0) for e in row]
        for row in distances([[not g for g in row] for row in glow], 3)
    ]
    kept_px = {(K * x + a, K * y + b) for x, y in kept for a in range(K) for b in range(K)}

    # B, the source upscaled, on every sky pixel; the model in linear light.
    before = {}
    for oy in range(OH):
        for ox in range(OW):
            if ws[oy][ox] > 0.0:
                before[(ox, oy)] = [upscale(lin, ox, oy, c) for c in range(3)]
    mlin = [decode(v) for v in model]

    # 1. The per-row gains, over the pure sky (w = 1) away from the ridge texels.
    gains = [None] * OH
    for oy in range(OH):
        pts = [
            ox for ox in range(OW) if ws[oy][ox] >= 1.0 and (ox, oy) not in kept_px
        ]
        if not pts:
            continue
        g = []
        for c in range(3):
            t = sum(before[(ox, oy)][c] for ox in pts)
            m = sum(mlin[3 * (oy * OW + ox) + c] for ox in pts)
            g.append(t / m if m > 0.0 else 1.0)
        gains[oy] = g
    have = [oy for oy in range(OH) if gains[oy] is not None]
    raw = [gains[min(have, key=lambda r: (abs(r - oy), r))] for oy in range(OH)]
    kern = (1, 4, 6, 4, 1)
    smooth = [
        [
            sum(kern[j] * raw[min(max(oy - 2 + j, 0), OH - 1)][c] for j in range(5)) / 16.0
            for c in range(3)
        ]
        for oy in range(OH)
    ]

    out = bytearray(model)
    restored = exact = glowing = 0
    for oy in range(OH):
        g = smooth[oy]
        for ox in range(OW):
            w = ws[oy][ox]
            if w <= 0.0:
                continue
            f = fs[oy][ox]
            i = 3 * (oy * OW + ox)
            b = before[(ox, oy)]
            for c in range(3):
                m = mlin[i + c]
                corr = m * (1.0 + w * (g[c] - 1.0))
                flat = w * b[c] + (1.0 - w) * m
                out[i + c] = encode(f * flat + (1.0 - f) * corr)
            restored += 1
            exact += w >= 1.0 and f >= 1.0
            glowing += f <= 0.0
    # 4. The kept texels (the ridge texels and the black point): their 2x2 blocks are the source
    # texel itself, so each stays a point of its own colour (the canvas draws it filtered, as
    # today's 1x texel is).
    for x, y in kept:
        for oy in range(K * y, K * y + K):
            for ox in range(K * x, K * x + K):
                i = 3 * (oy * OW + ox)
                out[i : i + 3] = src[3 * (y * W + x) : 3 * (y * W + x) + 3]
    open(out_path, "wb").write(out)
    print(
        f"sky texels {sum(map(sum, sky))} (glow {sum(map(sum, glow))}), kept "
        f"{kept}; 2x sky pixels {restored}: the source's flat sky {exact}, the corrected glow "
        f"{glowing}"
    )


if __name__ == "__main__":
    main()
