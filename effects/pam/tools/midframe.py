#!/usr/bin/env python3
"""PAM's mid-frame evidence for the motion-compensated in-betweens (ruling PM5).

Spec `docs/superpowers/specs/2026-11-02-remastered-pam-design.md` §4.5, plan Task 4 Step 1.
Same deltas, coordinates, sampling and error as `fit_scales.py` (linear light, every pixel).
For each interior frame m = k + 1, k = 1..37 (the 37 frames 2..38), frame m is predicted from
D_k and D_{k+2} at alpha = 1/2 over D_{k+2}'s nonzero box:

- hold: D_k;
- crossfade: (D_k + D_{k+2}) / 2;
- warp: (D_k(c + (p - c) / S^(1/2)) + D_{k+2}(c + (p - c) * S^(1/2))) / 2.

Two choices of S:

- pair-fitted: S = SCALES[k] * SCALES[k + 1], the pinned table, read from `warp.rs`;
- held out: S fitted on (k, k + 2) alone (D_k warped by S against D_{k+2}, the grid of
  `fit_scales.py`, [1, 3] x [1, 3] for k <= 2), so frame k + 1 plays no part in its own fit.

    python3 -I effects/pam/tools/midframe.py <DUMP_DIR> assets/PAM/PAL.PAL effects/pam/src/warp.rs

It prints the per-frame errors and the means, and the pair-fitted warp / crossfade ratio.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fit_scales as fs  # noqa: E402

W, H = fs.W, fs.H


def pinned_scales(warp_rs):
    with open(warp_rs) as f:
        text = f.read()
    body = text.split("pub const SCALES")[1].split("];")[0]
    pairs = [(float(a), float(b)) for a, b in re.findall(r"\(\s*([0-9.]+)\s*,\s*([0-9.]+)\s*\)", body)]
    assert len(pairs) == 39, len(pairs)
    return pairs


def sampler(d):
    def at(x, y):
        """Bilinear at continuous (x, y), texel i at i + 0.5, clamp-to-edge: 3 floats."""
        sx, sy = x - 0.5, y - 0.5
        x0, y0 = int(sx // 1), int(sy // 1)
        fx, fy = sx - x0, sy - y0
        xa, xb = min(max(x0, 0), W - 1), min(max(x0 + 1, 0), W - 1)
        ya, yb = min(max(y0, 0), H - 1), min(max(y0 + 1, 0), H - 1)
        out = []
        for j in range(3):
            a = d[3 * (ya * W + xa) + j]
            b = d[3 * (ya * W + xb) + j]
            c = d[3 * (yb * W + xa) + j]
            e = d[3 * (yb * W + xb) + j]
            top = a + (b - a) * fx
            bot = c + (e - c) * fx
            out.append(top + (bot - top) * fy)
        return out

    return at


def mid_errors(d, k, s):
    """(hold, crossfade, warp) mean errors predicting D_{k+1} from D_k, D_{k+2} with S = s."""
    a, t, c = d[k], d[k + 1], d[k + 2]
    x0, x1, y0, y1 = fs.nonzero_box(c)
    hx, hy = s[0] ** 0.5, s[1] ** 0.5
    sa, sc = sampler(a), sampler(c)
    eh = ec = ew = 0.0
    n = 0
    for y in range(y0, y1 + 1):
        py = y + 0.5
        ya, yc = fs.CY + (py - fs.CY) / hy, fs.CY + (py - fs.CY) * hy
        for x in range(x0, x1 + 1):
            px = x + 0.5
            wa = sa(fs.CX + (px - fs.CX) / hx, ya)
            wc = sc(fs.CX + (px - fs.CX) * hx, yc)
            i = 3 * (y * W + x)
            for j in range(3):
                q = t[i + j]
                eh += abs(a[i + j] - q)
                ec += abs((a[i + j] + c[i + j]) / 2 - q)
                ew += abs((wa[j] + wc[j]) / 2 - q)
            n += 3
    return eh / n, ec / n, ew / n


def report(name, rows):
    m = [sum(r[i] for r in rows) / len(rows) for i in range(3)]
    print(
        f"{name}: {len(rows)} frames, mean hold {m[0]:.6f} crossfade {m[1]:.6f} warp {m[2]:.6f};"
        f" warp / crossfade {m[2] / m[1]:.4f}, warp / hold {m[2] / m[0]:.4f};"
        f" warp best on {sum(r[2] < r[1] for r in rows)}",
        flush=True,
    )
    return m


def main(argv):
    if len(argv) != 4:
        print(__doc__)
        return 2
    frames, pal = fs.load(argv[1], argv[2])
    scales = pinned_scales(argv[3])
    d = fs.deltas(frames, pal)
    fs._init(d)

    rows = []
    for k in range(1, 38):
        s = (scales[k][0] * scales[k + 1][0], scales[k][1] * scales[k + 1][1])
        r = mid_errors(d, k, s)
        rows.append(r)
        print(f"pair-fitted frame {k + 1:2}: S {s[0]:.4f} {s[1]:.4f} hold {r[0]:.6f} crossfade {r[1]:.6f} warp {r[2]:.6f}", flush=True)
    report("pair-fitted", rows)

    rows = []
    with fs.pool_for(d) as pool:
        for k in range(1, 38):
            box = fs.nonzero_box(d[k + 2])
            bounds = fs.BOUNDS_EARLY if k <= 2 else fs.BOUNDS
            (e, nx, ny), _ = fs.fit(pool, k, k + 2, box, bounds)
            s = (nx / fs.STEP, ny / fs.STEP)
            r = mid_errors(d, k, s)
            rows.append(r)
            print(f"held-out frame {k + 1:2}: S(k, k+2) {s[0]:.2f} {s[1]:.2f} hold {r[0]:.6f} crossfade {r[1]:.6f} warp {r[2]:.6f}", flush=True)
    report("held-out", rows)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
