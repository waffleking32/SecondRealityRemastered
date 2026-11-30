#!/usr/bin/env python3
"""PAM's per-pair in-between scales S_0..S_38, fitted on the linear-light deltas.

Spec `docs/superpowers/specs/2026-11-02-remastered-pam-design.md` §4.3 and §4.5. Stdlib only (no numpy); the grid search runs on every core.

- B is frame 0 with the spark set to LUT[47] = 36 (§4.2): its 20 pixels are the box x 157-162,
  y 98-101 but for the corners, which are 36 already, so the whole box is set.
- D_k = lin(PAL[F_k]) - lin(PAL[B]) per pixel and channel, lin(v) = sRGB-decode(v / 63).
- Coordinates are continuous: pixel i covers [i, i + 1), the centre is c = (160, 100). Bilinear
  sampling puts texel i at i + 0.5 and clamps to the edge (`warp::sample_bilinear`).
- The error of S = (sx, sy) for pair k is the mean absolute difference, over the 3 channels and
  every pixel p of D_{k+1}'s nonzero box, between D_k(c + (p - c) / S) and D_{k+1}(p).
- The grid is 0.01 over sx in [1, 2], sy in [1, 1.6], and [1, 3] x [1, 3] for pairs 0-2. The
  whole grid is searched (no coarse-to-fine). A best scale on an upper bound widens that bound by
  1 and the pair is refitted. Ties go to the smaller sx, then the smaller sy.

The frames are the port's index planes at boot 7708 + 4k (Appendix A pins them). Produce the
dumps with the port's release binary (SecondRealityRust, tag v2026-10-31.0):

    secondreality --block 1 --headless --no-audio \
        --dump-dir <DUMP_DIR> --dump-frames $(seq -s, 7500 7935)

(`--dump-frames` cannot be combined with `--frames`.) Then:

    python3 -I effects/pam/tools/fit_scales.py <DUMP_DIR> assets/PAM/PAL.PAL

It prints each pair's fit and the `warp::SCALES` table.
"""

import multiprocessing
import sys

W, H = 320, 200
SPARK = [(x, y) for y in range(98, 102) for x in range(157, 163)]
SPARK_INDEX = 36  # LUT[47], the sky
CX, CY = 160.0, 100.0
STEP = 100  # grid units per 1.0: 0.01
# Upper bounds in grid units, (sx, sy): spec §4.5.
BOUNDS = (200, 160)
BOUNDS_EARLY = (300, 300)  # pairs 0-2, where the core grows fastest
EARLY_PAIRS = 3


def srgb_decode(s):
    return s / 12.92 if s <= 0.04045 else ((s + 0.055) / 1.055) ** 2.4


def load(dump_dir, pal_path):
    """The 40 drawn frames (index planes) and PAL.PAL (768 six-bit bytes)."""
    with open(pal_path, "rb") as f:
        pal = f.read()
    assert len(pal) == 768
    frames = []
    for k in range(40):
        with open(f"{dump_dir}/pam_{7708 + 4 * k:06d}.idx", "rb") as f:
            frames.append(f.read())
        assert len(frames[-1]) == W * H
    return frames, pal


def background(frames):
    b = bytearray(frames[0])
    for x, y in SPARK:
        b[y * W + x] = SPARK_INDEX
    return bytes(b)


def deltas(frames, pal):
    """D_k as flat lists of 3 * 64,000 floats, pixel-major, RGB."""
    lin = [[srgb_decode(pal[3 * i + j] / 63.0) for j in range(3)] for i in range(256)]
    b = background(frames)
    out = []
    for f in frames:
        d = []
        for i in range(W * H):
            p, q = lin[f[i]], lin[b[i]]
            d.extend((p[0] - q[0], p[1] - q[1], p[2] - q[2]))
        out.append(d)
    return out


def nonzero_box(d):
    """(x0, x1, y0, y1), inclusive, of the pixels where any channel is nonzero."""
    xs, ys = [], []
    for i in range(W * H):
        if d[3 * i] or d[3 * i + 1] or d[3 * i + 2]:
            xs.append(i % W)
            ys.append(i // W)
    return min(xs), max(xs), min(ys), max(ys)


def taps(n, size, centre, scale_inv, lo, hi):
    """For output pixels lo..hi along an axis: the bilinear (i0, i1, f) of the warped source
    coordinate centre + (p - centre) * scale_inv, p the pixel centre, clamped to the edge."""
    out = []
    for i in range(lo, hi + 1):
        s = centre + (i + 0.5 - centre) * scale_inv - 0.5
        i0 = int(s // 1)
        f = s - i0
        out.append((min(max(i0, 0), size - 1), min(max(i0 + 1, 0), size - 1), f))
    return out


def error_rows(src, dst, box, sy_inv, sx_list):
    """The error sums for one sy and every sx in `sx_list` (inverses): [(sum, count)]."""
    x0, x1, y0, y1 = box
    # The vertical interpolation, shared by every sx: V[y] = 3 * 320 floats.
    rows = []
    for yy, (r0, r1, fy) in zip(range(y0, y1 + 1), taps(None, H, CY, sy_inv, y0, y1)):
        a = src[3 * W * r0 : 3 * W * (r0 + 1)]
        b = src[3 * W * r1 : 3 * W * (r1 + 1)]
        g = 1.0 - fy
        v = [p * g + q * fy for p, q in zip(a, b)]
        t = dst[3 * (W * yy + x0) : 3 * (W * yy + x1 + 1)]
        rows.append((v, t))
    out = []
    n = 3 * (x1 - x0 + 1) * (y1 - y0 + 1)
    for sx_inv in sx_list:
        i0s, i1s, ws = [], [], []
        for c0, c1, fx in taps(None, W, CX, sx_inv, x0, x1):
            for j in range(3):
                i0s.append(3 * c0 + j)
                i1s.append(3 * c1 + j)
                ws.append(fx)
        e = 0.0
        for v, t in rows:
            e += sum(
                abs(v[a] + (v[b] - v[a]) * w - q) for a, b, w, q in zip(i0s, i1s, ws, t)
            )
        out.append((e, n))
    return out


def error(src, dst, box, sx, sy):
    (e, n), = error_rows(src, dst, box, 1.0 / sy, [1.0 / sx])
    return e / n


_D = None


def _init(d):
    global _D
    _D = d


def _job(args):
    a, b, box, ny, nxs = args
    res = error_rows(_D[a], _D[b], box, STEP / ny, [STEP / nx for nx in nxs])
    return [(e / n, nx, ny) for (e, n), nx in zip(res, nxs)]


def fit(pool, a, b, box, bounds):
    """The best (err, nx, ny) on the grid, widening an upper bound that the best lands on."""
    bx, by = bounds
    while True:
        jobs = [(a, b, box, ny, list(range(STEP, bx + 1))) for ny in range(STEP, by + 1)]
        best = None
        for res in pool.imap(_job, jobs, chunksize=1):
            for e, nx, ny in res:
                if best is None or (e, nx, ny) < best:
                    best = (e, nx, ny)
        if best[1] == bx or best[2] == by:
            bx += STEP if best[1] == bx else 0
            by += STEP if best[2] == by else 0
            print(f"  pair {a}->{b}: best on a bound, widened to {bx / STEP} x {by / STEP}", flush=True)
            continue
        return best, (bx, by)


def pool_for(d):
    return multiprocessing.Pool(initializer=_init, initargs=(d,))


def main(argv):
    if len(argv) != 3:
        print(__doc__)
        return 2
    frames, pal = load(argv[1], argv[2])
    d = deltas(frames, pal)
    _init(d)
    table = []
    with pool_for(d) as pool:
        for k in range(39):
            box = nonzero_box(d[k + 1])
            bounds = BOUNDS_EARLY if k < EARLY_PAIRS else BOUNDS
            (e, nx, ny), used = fit(pool, k, k + 1, box, bounds)
            e1 = error(d[k], d[k + 1], box, 1.0, 1.0)
            table.append((nx, ny))
            print(
                f"pair {k:2}->{k + 1:2} box x {box[0]}-{box[1]} y {box[2]}-{box[3]}"
                f" grid {used[0] / STEP}x{used[1] / STEP}: S = ({nx / STEP:.2f}, {ny / STEP:.2f})"
                f" err {e:.6f}, S = 1 err {e1:.6f}",
                flush=True,
            )
    print("pub const SCALES: [(f32, f32); 39] = [")
    for k, (nx, ny) in enumerate(table):
        print(f"    ({nx / STEP:.2f}, {ny / STEP:.2f}), // {k} -> {k + 1}")
    print("];")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
