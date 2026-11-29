#!/usr/bin/env python3
"""Restores the flat night sky at the top of MNTSCRL's learned sky (scripts/art/make.sh, learned
stage).

usage: sky_top.py SOURCE.rgb MODEL.rgb OUT.rgb

SOURCE.rgb  picture-review's art-src/hillback-sky.png at 1x (320x200, raw RGB).
MODEL.rgb   the model's sky at 4x (1280x800, raw RGB): aspect correction, Real-ESRGAN
            realesr-animevideov3 4x, lanczos3 to 1280x800.
OUT.rgb     the result (1280x800, raw RGB).

The picture's top rows are a flat sky in palette entry 1, (2,2,7) in 6 bits, (8,8,28) in 8 bits
(rows 0-9 are all entry 1; under the top-right tree the sky layer is filled with it too). In
portrait the smooth style continues that colour above the picture (ruling MS-P1, review round 4),
so the art's top rows must be entry 1 exactly, or the join shows. Real-ESRGAN darkens the flat
sky to about (8,8,26) and leaves a +-1 grain. The flat sky is the texels of the source equal to
entry 1 that are 4-connected to row 0. Each 4x pixel takes entry 1's colour weighted by
w = clamp((d - 1) / 4, 0, 1), in linear light, d the distance in 4x pixels from the pixel's
centre to the nearest texel (a 4 x 4 square) outside the flat sky. So the flat sky more than
5 4x pixels (1.25 texels) from the first cloud is entry 1 exactly, the clouds are the model's,
and the model's sky fades into entry 1 over four 4x pixels. Python's standard library only.
"""

import math
import sys

W, H = 320, 200
K = 4
OW, OH = W * K, H * K
ENTRY_1 = (8, 8, 28)
REACH = 2  # texels searched for the nearest one outside the flat sky (enough for w)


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


def flat_sky(src):
    """The texels equal to entry 1 that are 4-connected to row 0."""
    is1 = [[tuple(src[3 * (y * W + x) : 3 * (y * W + x) + 3]) == ENTRY_1 for x in range(W)]
           for y in range(H)]
    flat = [[False] * W for _ in range(H)]
    stack = [(x, 0) for x in range(W) if is1[0][x]]
    for x, y in stack:
        flat[y][x] = True
    while stack:
        x, y = stack.pop()
        for u, v in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)):
            if 0 <= u < W and 0 <= v < H and is1[v][u] and not flat[v][u]:
                flat[v][u] = True
                stack.append((u, v))
    return flat


def main():
    src_path, model_path, out_path = sys.argv[1:4]
    src = read(src_path, W, H)
    model = read(model_path, OW, OH)
    flat = flat_sky(src)
    target = [decode(v) for v in ENTRY_1]
    out = bytearray(model)
    restored = exact = 0
    for oy in range(OH):
        ty, cy = oy // K, oy + 0.5
        for ox in range(OW):
            tx = ox // K
            if not flat[ty][tx]:
                continue
            cx = ox + 0.5
            d = 1e9
            for v in range(max(0, ty - REACH), min(H, ty + REACH + 1)):
                for u in range(max(0, tx - REACH), min(W, tx + REACH + 1)):
                    if flat[v][u]:
                        continue
                    dx = max(K * u - cx, 0.0, cx - K * (u + 1))
                    dy = max(K * v - cy, 0.0, cy - K * (v + 1))
                    d = min(d, math.hypot(dx, dy))
            w = min(max((d - 1.0) / 4.0, 0.0), 1.0)
            if w <= 0.0:
                continue
            i = 3 * (oy * OW + ox)
            for c in range(3):
                out[i + c] = encode(w * target[c] + (1.0 - w) * decode(model[i + c]))
            restored += 1
            exact += w >= 1.0
    open(out_path, "wb").write(out)
    print(f"flat sky texels {sum(map(sum, flat))}; 4x pixels restored {restored}, fully {exact}")


if __name__ == "__main__":
    main()
