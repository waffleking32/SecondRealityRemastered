#!/usr/bin/env python3
"""PAM's classic picture in block 1, modelled and checked against the port's dumps.

Spec `docs/superpowers/specs/2026-11-02-remastered-pam-design.md` §3 and §4.4. Ticks are
t = boot - 7508. From the gate (t = 196) the screen is:

- frame index k(t): none for t < 200, else min(39, (t - 200) // 4) (an all-0 page when none);
- copy a(t): 63 for t < 201, WFADE[(t - 201) // 4 + 1] for 201 <= t < 361, 63 from 361;
- copy a of PAL.PAL entry-wise floor((63a + (64 - a)p) / 64) (`PAM/OUTTAA.C:36-37`);
- the dump's RGB is round(v * 255 / 63).

The frames are taken from the dumps' index planes at boot 7708 + 4k (Appendix A pins them).
The model is checked at every tick 196..376: RGB exactly, and the index plane from t = 200
(196..199 must be all 0, the cleared memory). The hold (0..195) is checked to be one page.

Produce the dumps with the port's release binary (SecondRealityRust, tag v2026-10-31.0):

    secondreality --block 1 --headless --no-audio \
        --dump-dir <DUMP_DIR> --dump-frames $(seq -s, 7500 7935)

(`--dump-frames` cannot be combined with `--frames`.) Then:

    python3 -I effects/pam/tools/classic_model.py <DUMP_DIR> assets/PAM/PAL.PAL

Exit status 0 when every tick matches.
"""

import hashlib
import sys

# `PAM/OUTTAA.C:22-26` wfade, the 59 initialisers.
WFADE = [63, 32, 16, 8, 4, 2, 1] + [0] * 23 + [1, 2, 4, 6, 9, 14, 20, 28, 37, 46, 56] + [63] * 18
BOOT0 = 7508
HOLD_RGB = "0a68ffb92f0e208a3eb34ace29fa1ea91a51bebfea3ec2733ca30cd5d8b5bbd6"


def dump(d, boot, ext):
    with open(f"{d}/pam_{boot:06d}.{ext}", "rb") as f:
        return f.read()


def copy(pal, a):
    return [(63 * a + (64 - a) * v) // 64 for v in pal]


def frame_of(t):
    return None if t < 200 else min(39, (t - 200) // 4)


def copy_of(t):
    if t < 201 or t >= 361:
        return 63
    return WFADE[(t - 201) // 4 + 1]


def main(argv):
    if len(argv) != 3:
        print(__doc__)
        return 2
    d, pal_path = argv[1], argv[2]
    with open(pal_path, "rb") as f:
        pal = f.read()
    assert len(WFADE) == 59 and len(pal) == 768
    frames = [dump(d, 7708 + 4 * k, "idx") for k in range(40)]
    bad = 0
    for t in range(196):
        if hashlib.sha256(dump(d, BOOT0 + t, "rgb")).hexdigest() != HOLD_RGB:
            bad += 1
            print("hold mismatch", t)
    for t in range(196, 377):
        k = frame_of(t)
        idx = bytes(64000) if k is None else frames[k]
        c = copy(pal, copy_of(t))
        rgb = bytes(round(c[3 * i + j] * 255 / 63) for i in idx for j in range(3))
        ok_rgb = dump(d, BOOT0 + t, "rgb") == rgb
        ok_idx = dump(d, BOOT0 + t, "idx") == idx
        if not (ok_rgb and ok_idx):
            bad += 1
            print("mismatch", t, "rgb" if not ok_rgb else "", "idx" if not ok_idx else "")
    print("ticks 0..376 checked, mismatches", bad)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
