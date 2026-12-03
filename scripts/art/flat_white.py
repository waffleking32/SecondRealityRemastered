#!/usr/bin/env python3
"""Restores the flat white of BEGLOGO's learned title picture (scripts/art/make.sh, learned stage).
A sibling of sky_top.py, with the same feather.

usage: flat_white.py SOURCE.rgb MODEL.rgb OUT.rgb

SOURCE.rgb  picture-review's src/beglogo.png at 1x (320x400, raw RGB).
MODEL.rgb   the model's picture at 4x (1280x1600, raw RGB): aspect correction, Real-ESRGAN
            realesr-animevideov3 4x, lanczos3 to 1280x1600.
OUT.rgb     the result (1280x1600, raw RGB).

The picture's background is palette entry 1, pure white (255,255,255). The smooth style continues
it to the frame's edges and GLENZ holds the picture for ten seconds, so the art's white must be
exact or the join and a faint mottle show; Real-ESRGAN leaves part of it at 248-254 in a channel.
The flat white is every source texel equal to (255,255,255). Each 4x pixel of one takes white
weighted by w = clamp((d - 1) / 4, 0, 1), in linear light, d the distance in 4x pixels from the
pixel's centre to the nearest texel (a 4 x 4 square) that is not white. So the white more than 5
4x pixels (1.25 texels) from any other colour is exact white, the painting is the model's, and the
model's white fades into exact white over four 4x pixels. Python's standard library only.
"""

import math
import sys

from rgb import decode, encode, read

W, H = 320, 400
K = 4
OW, OH = W * K, H * K
WHITE = (255, 255, 255)
REACH = 2  # texels searched for the nearest one that is not white (enough for w)


def main():
    src_path, model_path, out_path = sys.argv[1:4]
    src = read(src_path, W, H)
    model = read(model_path, OW, OH)
    white = [[tuple(src[3 * (y * W + x) : 3 * (y * W + x) + 3]) == WHITE for x in range(W)]
             for y in range(H)]
    out = bytearray(model)
    restored = exact = 0
    for ty in range(H):
        for tx in range(W):
            if not white[ty][tx]:
                continue
            near = [(u, v)
                    for v in range(max(0, ty - REACH), min(H, ty + REACH + 1))
                    for u in range(max(0, tx - REACH), min(W, tx + REACH + 1))
                    if not white[v][u]]
            for oy in range(K * ty, K * ty + K):
                cy = oy + 0.5
                for ox in range(K * tx, K * tx + K):
                    cx = ox + 0.5
                    d = 1e9
                    for u, v in near:
                        dx = max(K * u - cx, 0.0, cx - K * (u + 1))
                        dy = max(K * v - cy, 0.0, cy - K * (v + 1))
                        d = min(d, math.hypot(dx, dy))
                    w = min(max((d - 1.0) / 4.0, 0.0), 1.0)
                    if w <= 0.0:
                        continue
                    i = 3 * (oy * OW + ox)
                    for c in range(3):
                        out[i + c] = encode(w + (1.0 - w) * decode(model[i + c]))
                    restored += 1
                    exact += w >= 1.0
    open(out_path, "wb").write(out)
    texels = sum(map(sum, white))
    changed = sum(1 for a, b in zip(out, model) if a != b)
    print(f"white texels {texels}; 4x pixels restored {restored}, fully {exact}; "
          f"bytes changed {changed}")


if __name__ == "__main__":
    main()
