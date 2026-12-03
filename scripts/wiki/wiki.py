#!/usr/bin/env python3
"""The wiki's pictures and its consistency check. Python 3.8+, standard library only.

The wiki is the Markdown under wiki/; .github/workflows/wiki.yml mirrors it to the GitHub wiki.
Every picture in wiki/images is made by a row of the STILLS table below, so it can be made again
after a change of look.

    python3 scripts/wiki/wiki.py stills [NAME...] [--player PATH]
        Renders the named rows (all rows without names) into wiki/images/. Needs ffmpeg on PATH
        and the release player (default target/release/remastered; build it with
        `cargo build --release -p remastered`). Frames go to a temporary directory that is
        removed afterwards. For a given player and adapter the output is the same on every run:
        exports are not dithered (except a `smooth:static` panel, whose pattern is fixed), and
        ffmpeg is run with bit-exact flags and no metadata.

    python3 scripts/wiki/wiki.py check [--complete]
        Checks the wiki and fails with a list of problems:
        - a row whose file is missing from wiki/images, or an image there with no row;
        - an image that no page uses, or a page's image reference with no file;
        - a link ](Page-Name) with no wiki/Page-Name.md (a page of the fixed list that is not
          written yet is reported as such, not as an error), or a link ](Page-Name#anchor) whose
          page has no heading with that anchor (GitHub's slug of the heading);
        - a link to this repository's files (github.com/.../SecondRealityRemastered/blob/main/...)
          whose file does not exist, or to a port wiki page that the port's wiki does not have;
        - a page that _Sidebar.md does not link;
        - a .md file in wiki/ that is not on the page list, or a missing _Sidebar.md or
          _Footer.md.
        Pages of the fixed list (PAGES) that are not written yet are listed as "not written yet";
        with --complete they are errors too (the publishing workflow uses --complete). It ends
        with the total size of wiki/images.

THE STILLS TABLE. One row a picture, whitespace-separated, grouped by the page that shows it:

    NAME  PART  TICK  STYLE  SIZE  [box=X,Y,W,H] [crop=X,Y,W,H] [scale=F | width=W] [nn=N]
                                   [levels=LO,HI] [gap=G] [q=Q]
                                   (STYLE `panels` also takes panels=, src=, orig= and place=)

    NAME   the output file in wiki/images: page-what.png or .jpg (the extension picks the format).
    PART   a --part name (alku, ..., ddstars), or `asset` for a still taken from a file.
    TICK   the part's tick (--at; 70.086 a second). For `asset`: the file, relative to the
           repository root (for example assets/art/troll.png).
    STYLE  smooth, classic, or pair: classic on the left and smooth on the right, the same tick
           and the same crop, side by side with a thin dark gap. For `asset` write `-`.
    SIZE   the export size WxH (for example 3840x2160, or 1080x1920 for a portrait frame). For
           `asset` write `-`.
    box    an outline drawn on the export before anything else, in its own pixels: x,y,w,h, for
           example where the original's 4:3 frame lies in a wider frame (yellow, 4 px inside).
    crop   a region of the export (or of the asset) in its own pixels: x,y,w,h. Default: all.
    scale  a factor for each side after the crop (Lanczos), or width=W: a final width of each
           side in pixels (the height follows). Default: as cropped, real pixels.
    nn     a nearest-neighbour enlargement by N after the crop and scale, to show pixels.
    gap    a pair's gap in pixels (default 6, colour #101010).
    q      JPEG quality as ffmpeg's -q:v (2 best ... 31; default 3, about quality 88).
    levels a contrast stretch after the crop, for showing bands: LO,HI in 0-255 codes become 0
           and 255 on every channel (ffmpeg colorlevels). Say so in the picture's caption.
    art    art=off: the player's exports run with SRR_ART=off, so smooth draws the pictures
           without their replacement art (as sharp pixels). Say so in the picture's caption.

STYLE `panels` puts several renderings side by side, left to right, each with the same crop:

    panels=P,P,...  each P is `classic` or `smooth` (the player's export at SIZE), `smooth:static`
           (the same with --dither static), or an ffmpeg scaler (`nearest`, `bilinear`,
           `bicubic`, `lanczos`) applied to the original picture, for methods the player does not
           have. Those need:
    src=WxH   a classic export size at which the picture fills the whole frame in whole cells
              (1600x1200 for a 320x200 or 320x400 picture: 5x6 or 5x3 output pixels a pixel);
    orig=WxH  the picture's own size; the export is reduced to it by nearest neighbour, which
              recovers the original pixels exactly;
    place=X,Y,W,H  where the picture lies in an export of SIZE: the scaler enlarges the picture
              to W x H and puts it there on black, so the panel lines up with the others.

The wiki's text column is about 880 px wide: a pair is two halves of about 430 px; a single
portrait frame is shown with <img width="270">, a portrait pair with <img width="300">.
"""

import argparse
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WIKI = ROOT / "wiki"
IMAGES = WIKI / "images"

# The wiki's pages, by file name without .md. Every one must exist when the wiki is complete and
# be linked from _Sidebar.md.
PAGES = [
    "Home", "Smooth-and-classic", "Any-screen-shape",
    "Sharp-pixels", "Replacement-art", "Smooth-gradients",
    "ALKU", "U2A", "PAM", "BEGLOGO", "GLENZ", "TUNNELI", "TECHNO", "PANICEND", "MNTSCRL",
    "LNS-ZOOM", "PLZPART", "MINVBALL", "RAYSCRL", "3DSINFLD", "JPLOGO", "U2E", "ENDLOGO",
    "CRED", "ENDSCRL", "DDSTARS",
    "How-the-remaster-works", "How-it-is-verified",
]
SPECIAL = ["_Sidebar", "_Footer"]

# The port's wiki pages (https://github.com/waffleking32/SecondRealityRust/wiki).
PORT_PAGES = {
    "Home", "Hardware-primer", "Demo-structure", "Music", "How-the-port-works",
    "How-it-is-verified", "The-Vault", "ALKU", "U2A", "PAM", "BEGLOGO", "GLENZ", "TUNNELI",
    "TECHNO", "PANICEND", "MNTSCRL", "LNS-ZOOM", "PLZPART", "MINVBALL", "RAYSCRL", "3DSINFLD",
    "JPLOGO", "U2E", "ENDLOGO", "CRED", "ENDSCRL", "DDSTARS",
}

PARTS = {
    "alku", "u2a", "pam", "beglogo", "glenz", "tunneli", "techno", "panicend", "mntscrl",
    "lnszoom", "plzpart", "minvball", "rayscrl", "3dsinfld", "jplogo", "u2e", "endlogo", "cred",
    "endscrl", "ddstars",
}

# The panels of STYLE `panels`: the player's own, and ffmpeg scalers by their flag.
PLAYER_PANELS = {"classic", "smooth", "classic:static", "smooth:static"}
SCALERS = {"nearest": "neighbor", "bilinear": "bilinear", "bicubic": "bicubic",
           "lanczos": "lanczos"}

STILLS = """
# Home
home-lnszoom.jpg             lnszoom  1000  smooth  1920x1080  width=880
home-endlogo-pair.jpg        endlogo  300   pair    1920x1080  width=430
home-plzpart-pair.png        plzpart  1900  pair    3840x2160  crop=1700,900,430,360
home-u2e.jpg                 u2e      3750  smooth  1920x1080  width=880

# Smooth-and-classic
styles-tunneli-pair.png      tunneli  700   pair    3840x2160  crop=1500,700,430,360
styles-mntscrl-pair.jpg      mntscrl  1281  pair    1920x1080  box=240,0,1440,1080 width=430

# Any-screen-shape
shape-rayscrl-21x9.jpg       rayscrl  1500  smooth  2520x1080  box=540,0,1440,1080 width=880
shape-alku-9x16.jpg          alku     3500  smooth  1080x1920  width=405
shape-techno-troll-9x16.jpg  techno   3600  smooth  1080x1920  width=405
shape-techno-wipe-9x16.jpg   techno   1320  smooth  1080x1920  width=405
shape-mntscrl-9x16.jpg       mntscrl  1281  smooth  1080x1920  width=405
shape-rayscrl-9x16.jpg       rayscrl  1500  smooth  1080x1920  width=405
shape-tunneli-9x16-pair.jpg  tunneli  700   pair    1080x1920  width=300

# Sharp-pixels
sharp-methods.png            beglogo  171   panels  3840x2160  panels=classic,bilinear,bicubic,smooth src=1600x1200 orig=320x400 place=480,0,2880,2160 crop=1480,200,212,260 art=off
sharp-edge-pair.png          beglogo  171   pair    1920x1080  crop=745,195,107,90 nn=4 art=off
sharp-small-pair.png         beglogo  171   pair    320x240    crop=60,0,215,180 nn=2 art=off

# Replacement-art
art-lens-methods.jpg         lnszoom  300   panels  3840x2160  panels=classic,bicubic,smooth src=1600x1200 orig=320x200 place=480,0,2880,2160 crop=1540,1000,286,330 q=2

art-leaves-methods.jpg       mntscrl  130   panels  3840x2160  panels=classic,bicubic,smooth src=1600x1200 orig=320x200 place=480,0,2880,2160 crop=1500,940,286,330 q=2

# Smooth-gradients
gradients-dither-pair.png    plzpart  2120  panels  3840x2160  panels=smooth,smooth:static crop=2800,100,430,360 levels=70,95

# ALKU
alku-frame-pair.jpg          alku     3596  pair    1920x1080  width=430
alku-text-pair.png           alku     3596  pair    3840x2160  crop=1230,640,430,280
alku-dolby-pair.png          alku     2296  pair    3840x2160  crop=620,780,430,300
alku-ridge-pair.jpg          alku     3596  pair    3840x2160  crop=700,1330,430,300 q=2
alku-9x16-pair.jpg           alku     3596  pair    1080x1920  width=300

# U2A
u2a-frame-pair.jpg           u2a      1320  pair    1920x1080  width=430
u2a-hull-pair.jpg            u2a      1320  pair    3840x2160  crop=380,240,430,360 levels=120,230 q=2
u2a-engine-pair.jpg          u2a      1320  pair    3840x2160  crop=1900,700,430,360 q=2
u2a-sippi-pair.jpg           u2a      1150  pair    1920x1080  width=430
u2a-9x16-pair.jpg            u2a      1080  pair    1080x1920  width=300

# PAM
pam-frame-pair.jpg           pam      300   pair    1920x1080  width=430
pam-core-pair.jpg            pam      262   pair    3840x2160  crop=1705,880,430,360 q=2
pam-9x16-pair.jpg            pam      335   pair    1080x1920  width=300

# BEGLOGO
beglogo-fade-pair.jpg        beglogo  100   pair    1920x1080  width=430
beglogo-face-pair.png        beglogo  171   pair    3840x2160  crop=1660,250,430,360

# GLENZ
glenz-frame-pair.jpg         glenz    1300  pair    1920x1080  width=430
glenz-plate-pair.png         glenz    1300  pair    3840x2160  crop=1400,1680,430,360
glenz-edge-pair.png          glenz    2700  pair    1920x1080  crop=1350,720,54,45 nn=8
glenz-9x16-pair.jpg          glenz    1155  pair    1080x1920  width=300
glenz-title-pair.jpg         glenz    300   pair    1920x1080  width=430
glenz-wipe-pair.jpg          glenz    730   pair    1920x1080  width=430

# TUNNELI
tunneli-frame-pair.jpg       tunneli  700   pair    1920x1080  width=430
tunneli-mouth-pair.png       tunneli  300   pair    3840x2160  crop=1080,1000,430,360

# TECHNO
techno-frame-pair.jpg        techno   3748  pair    1920x1080  width=430
techno-rings-pair.jpg        techno   1000  pair    3840x2160  crop=1700,900,430,360 q=2
techno-bars-pair.png         techno   2750  pair    3840x2160  crop=2600,1150,430,360
techno-troll-pair.jpg        techno   3748  pair    3840x2160  crop=1700,120,430,360 q=2
techno-wipe-9x16-pair.png    techno   1320  pair    1080x1920  width=300
techno-troll-9x16-pair.jpg   techno   3748  pair    1080x1920  width=300

# PANICEND
panicend-frame-pair.jpg      panicend 4     pair    1920x1080  width=430
panicend-band-pair.jpg       panicend 4     pair    3840x2160  crop=650,900,430,360 q=2
panicend-line-pair.jpg       panicend 30    pair    1920x1080  width=430
panicend-dot-pair.png        panicend 61    pair    3840x2160  crop=1830,990,215,180 nn=2
panicend-9x16-pair.jpg       panicend 4     pair    1080x1920  width=300

# MNTSCRL
mntscrl-frame-pair.jpg       mntscrl  700   pair    1920x1080  box=240,0,1440,1080 width=430
mntscrl-letters-pair.jpg     mntscrl  700   pair    3840x2160  crop=1020,820,430,360 q=2
mntscrl-leaves-pair.jpg      mntscrl  700   pair    3840x2160  crop=1500,1500,430,360 q=2
mntscrl-fringe-pair.jpg      mntscrl  100   pair    3840x2160  crop=1440,880,430,360 q=2
mntscrl-9x16-pair.jpg        mntscrl  700   pair    1080x1920  width=300

# LNS-ZOOM
lnszoom-frame-pair.jpg       lnszoom  700   pair    1920x1080  width=430
lnszoom-ball-pair.jpg        lnszoom  700   pair    3840x2160  crop=1900,620,1240,1240 width=430
lnszoom-zoom-pair.jpg        lnszoom  1400  pair    3840x2160  crop=2600,700,430,360 q=2
lnszoom-floor-pair.jpg       lnszoom  2448  pair    1920x1080  width=430
lnszoom-9x16-pair.jpg        lnszoom  2448  pair    1080x1920  width=300

# PLZPART
plzpart-frame-pair.jpg       plzpart  1500  pair    1920x1080  width=430
plzpart-checker-pair.png     plzpart  1500  pair    3840x2160  crop=1800,900,215,180 nn=2
plzpart-cube-pair.jpg        plzpart  2900  pair    1920x1080  width=430
plzpart-texture-pair.jpg     plzpart  2900  pair    3840x2160  crop=1150,620,430,360 q=2
plzpart-9x16-pair.jpg        plzpart  1500  pair    1080x1920  width=300

# MINVBALL
minvball-frame-pair.jpg      minvball 1432  pair    1920x1080  width=430
minvball-balls-pair.png      minvball 1432  pair    3840x2160  crop=1800,900,430,360
minvball-shadows-pair.jpg    minvball 1432  pair    3840x2160  crop=1450,1700,430,360 q=2
minvball-9x16-pair.jpg       minvball 2200  pair    1080x1920  width=300

# RAYSCRL
rayscrl-frame-pair.jpg       rayscrl  1450  pair    1920x1080  width=430
rayscrl-sword-pair.png       rayscrl  1450  pair    3840x2160  crop=1450,560,430,360
rayscrl-sphere-pair.jpg      rayscrl  1450  pair    3840x2160  crop=2500,1480,430,360 q=2
rayscrl-water-pair.jpg       rayscrl  1450  pair    3840x2160  crop=1660,1460,430,360 q=2
rayscrl-9x16-pair.jpg        rayscrl  1450  pair    1080x1920  width=300

# 3DSINFLD
sinfld-frame-pair.jpg        3dsinfld 1000  pair    1920x1080  width=430
sinfld-hill-pair.png         3dsinfld 1000  pair    3840x2160  crop=1200,1300,430,360
sinfld-edge-pair.png         3dsinfld 1000  pair    3840x2160  crop=1700,880,430,360
sinfld-wrap-pair.png         3dsinfld 1046  pair    3840x2160  crop=2400,1800,430,360
sinfld-9x16-pair.jpg         3dsinfld 1000  pair    1080x1920  width=300

# JPLOGO
jplogo-frame-pair.jpg        jplogo   100   pair    1920x1080  width=430
jplogo-edge-pair.png         jplogo   100   pair    3840x2160  crop=2700,1000,430,360
jplogo-face-pair.jpg         jplogo   100   pair    3840x2160  crop=1250,560,430,360 q=2
jplogo-9x16-pair.jpg         jplogo   600   pair    1080x1920  width=300

# U2E
u2e-frame-pair.jpg           u2e      1682  pair    1920x1080  width=430
u2e-whiten-pair.jpg          u2e      16    pair    1920x1080  width=430
u2e-grow-9x16-pair.png       u2e      58    pair    1080x1920  width=300
u2e-tree-pair.png            u2e      1182  pair    3840x2160  crop=1100,900,430,360
u2e-logo-pair.jpg            u2e      3700  pair    1920x1080  width=430
u2e-intro-9x16-pair.png      u2e      85    pair    1080x1920  width=300
u2e-9x16-pair.jpg            u2e      1051  pair    1080x1920  width=300

# ENDLOGO
endlogo-frame-pair.jpg       endlogo  358   pair    1920x1080  width=430
endlogo-letter-pair.jpg      endlogo  358   pair    3840x2160  crop=1750,1380,430,360 q=2
endlogo-bore-pair.jpg        endlogo  358   pair    3840x2160  crop=1500,1000,430,300 q=2
endlogo-9x16-pair.jpg        endlogo  358   pair    1080x1920  width=300

# CRED
cred-frame-pair.jpg          cred     3830  pair    1920x1080  width=430
cred-slide-pair.jpg          cred     3642  pair    1920x1080  width=430
cred-picture-pair.jpg        cred     3830  pair    3840x2160  crop=1700,250,430,360 q=2
cred-caption-pair.png        cred     3830  pair    3840x2160  crop=1210,1360,430,240
cred-9x16-pair.jpg           cred     3830  pair    1080x1920  width=300

# ENDSCRL
endscrl-frame-pair.jpg       endscrl  1000  pair    1920x1080  width=430
endscrl-text-pair.png        endscrl  1000  pair    3840x2160  crop=1380,1560,430,200
endscrl-9x16-pair.jpg        endscrl  1000  pair    1080x1920  width=300

# DDSTARS
ddstars-frame-pair.jpg       ddstars  1600  pair    1920x1080  width=430 q=2
ddstars-stars-pair.png       ddstars  1000  pair    3840x2160  crop=2200,300,430,300
ddstars-text-pair.jpg        ddstars  1600  pair    3840x2160  crop=880,1330,430,300 q=2
ddstars-9x16-pair.jpg        ddstars  1600  pair    1080x1920  width=300 q=2
"""


class Row:
    def __init__(self, line, lineno):
        f = shlex.split(line)
        if len(f) < 5:
            raise ValueError(f"STILLS line {lineno}: needs NAME PART TICK STYLE SIZE: {line}")
        self.name, self.part, self.tick, self.style, self.size = f[:5]
        self.opts = {}
        for o in f[5:]:
            k, _, v = o.partition("=")
            if k not in ("box", "crop", "scale", "width", "nn", "gap", "q", "levels", "panels",
                         "src", "orig", "place", "art") or not v:
                raise ValueError(f"STILLS line {lineno}: unknown option {o}")
            self.opts[k] = v
        self.panels = []
        if self.style == "panels":
            self.panels = self.opts.get("panels", "").split(",")
            if len(self.panels) < 2:
                raise ValueError(f"STILLS line {lineno}: panels needs panels=P,P,...")
            for p in self.panels:
                if p in SCALERS:
                    if not all(k in self.opts for k in ("src", "orig", "place")):
                        raise ValueError(f"STILLS line {lineno}: {p} needs src, orig and place")
                elif p not in PLAYER_PANELS:
                    raise ValueError(f"STILLS line {lineno}: unknown panel {p}")
        ext = Path(self.name).suffix
        if ext not in (".png", ".jpg") or self.name != self.name.lower():
            raise ValueError(f"STILLS line {lineno}: {self.name}: lower case, .png or .jpg")
        if self.part == "asset":
            if self.style != "-" or self.size != "-":
                raise ValueError(f"STILLS line {lineno}: an asset row has STYLE and SIZE `-`")
        else:
            if self.part not in PARTS:
                raise ValueError(f"STILLS line {lineno}: unknown part {self.part}")
            if self.style not in ("smooth", "classic", "pair", "panels"):
                raise ValueError(f"STILLS line {lineno}: STYLE is smooth, classic, pair or panels")
            if not re.fullmatch(r"\d+x\d+", self.size) or not self.tick.isdigit():
                raise ValueError(f"STILLS line {lineno}: TICK is a number, SIZE is WxH")
        if "scale" in self.opts and "width" in self.opts:
            raise ValueError(f"STILLS line {lineno}: scale or width, not both")
        if self.opts.get("art", "off") != "off":
            raise ValueError(f"STILLS line {lineno}: art=off is the only art option")

    def side_filter(self):
        """The ffmpeg filter for one side: crop, scale, nearest-neighbour enlargement."""
        steps = []
        if "box" in self.opts:
            x, y, w, h = self.opts["box"].split(",")
            steps.append(f"drawbox=x={x}:y={y}:w={w}:h={h}:color=0xffd23f:t=4")
        if "crop" in self.opts:
            x, y, w, h = self.opts["crop"].split(",")
            steps.append(f"crop={w}:{h}:{x}:{y}")
        if "scale" in self.opts:
            s = self.opts["scale"]
            steps.append(f"scale=trunc(iw*{s}/2)*2:-2:flags=lanczos")
        elif "width" in self.opts:
            steps.append(f"scale={self.opts['width']}:-2:flags=lanczos")
        if "levels" in self.opts:
            lo, hi = (int(v) / 255 for v in self.opts["levels"].split(","))
            steps.append("format=rgb24,colorlevels=" + ":".join(
                f"{c}imin={lo:.6f}:{c}imax={hi:.6f}" for c in "rgb"))
        if "nn" in self.opts:
            n = self.opts["nn"]
            steps.append(f"scale=iw*{n}:ih*{n}:flags=neighbor")
        steps.append("format=rgb24")
        return ",".join(steps)


def rows():
    out, seen = [], set()
    for i, line in enumerate(STILLS.splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        r = Row(line, i)
        if r.name in seen:
            raise ValueError(f"STILLS: {r.name} twice")
        seen.add(r.name)
        out.append(r)
    return out


def run(cmd, env=None):
    p = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, env=env)
    if p.returncode != 0:
        sys.exit(f"failed: {' '.join(map(str, cmd))}\n{p.stdout[-3000:]}")


def export(player, row, style, tmp, size=None, dither=None):
    d = Path(tmp) / f"{row.name}-{style}-{size or row.size}-{dither or 'plain'}"
    if (d / "000000.png").is_file():
        return d / "000000.png"  # already exported for another panel of this row
    w, h = (size or row.size).split("x")
    cmd = [player, "--part", row.part, "--at", row.tick, "--frames", str(d), "--size",
           f"{w}x{h}", "--fps", "1", "--limit", "1", "--style", style]
    if dither:
        cmd += ["--dither", dither]
    env = dict(os.environ)
    env.pop("SRR_ART", None)
    if row.opts.get("art") == "off":
        env["SRR_ART"] = "off"
    run(cmd, env)
    return d / "000000.png"


def scaled_original(player, row, scaler, tmp):
    """The original picture, recovered from a classic export at `src` and enlarged by an ffmpeg
    scaler to `place`, on black at the row's export size."""
    src = export(player, row, "classic", tmp, size=row.opts["src"])
    ow, oh = row.opts["orig"].split("x")
    x, y, w, h = row.opts["place"].split(",")
    sw, sh = row.size.split("x")
    out = Path(tmp) / f"{row.name}-{scaler}.png"
    run(["ffmpeg", "-v", "error", "-y", "-i", str(src), "-vf",
         f"format=rgb24,scale={ow}:{oh}:flags=neighbor,scale={w}:{h}:flags={SCALERS[scaler]},"
         f"pad={sw}:{sh}:{x}:{y}:black,format=rgb24", "-frames:v", "1", str(out)])
    return out


def panel_input(player, row, panel, tmp):
    if panel in SCALERS:
        return scaled_original(player, row, panel, tmp)
    style, _, dither = panel.partition(":")
    return export(player, row, style, tmp, dither=dither or None)


def render(player, row, tmp):
    if row.part == "asset":
        inputs = [ROOT / row.tick]
        if not inputs[0].is_file():
            sys.exit(f"{row.name}: no file {row.tick}")
    elif row.style == "pair":
        inputs = [export(player, row, "classic", tmp), export(player, row, "smooth", tmp)]
    elif row.style == "panels":
        inputs = [panel_input(player, row, p, tmp) for p in row.panels]
    else:
        inputs = [export(player, row, row.style, tmp)]
    side = row.side_filter()
    if len(inputs) == 1:
        graph = f"[0:v]{side}[out]"
    else:
        gap = row.opts.get("gap", "6")
        n = len(inputs)
        parts = [f"[{i}:v]{side},pad=iw+{gap}:ih:0:0:color=0x101010[p{i}]" for i in range(n - 1)]
        parts.append(f"[{n - 1}:v]{side}[p{n - 1}]")
        graph = ";".join(parts) + ";" + "".join(f"[p{i}]" for i in range(n)) + \
            f"hstack=inputs={n}[out]"
    out = IMAGES / row.name
    cmd = ["ffmpeg", "-v", "error", "-y"]
    for i in inputs:
        cmd += ["-i", str(i)]
    cmd += ["-filter_complex", graph, "-map", "[out]", "-frames:v", "1", "-map_metadata", "-1",
            "-fflags", "+bitexact", "-flags:v", "+bitexact"]
    if out.suffix == ".jpg":
        cmd += ["-q:v", row.opts.get("q", "3"), "-pix_fmt", "yuvj444p"]
    cmd.append(str(out))
    run(cmd)
    return out


def stills(args):
    all_rows = rows()
    names = set(args.names)
    unknown = names - {r.name for r in all_rows}
    if unknown:
        sys.exit("no such row: " + ", ".join(sorted(unknown)))
    chosen = [r for r in all_rows if not names or r.name in names]
    player = str(Path(args.player).resolve()) if args.player else str(
        ROOT / "target" / "release" / "remastered")
    if any(r.part != "asset" for r in chosen) and not Path(player).is_file():
        sys.exit(f"no player at {player}: cargo build --release -p remastered, or --player")
    if not shutil.which("ffmpeg"):
        sys.exit("ffmpeg is not on PATH")
    IMAGES.mkdir(parents=True, exist_ok=True)
    tmp = tempfile.mkdtemp(prefix="srr-wiki-")
    try:
        for r in chosen:
            out = render(player, r, tmp)
            print(f"{out.relative_to(ROOT)}  {out.stat().st_size // 1024} KiB")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


IMAGE_REF = re.compile(r"!\[[^\]]*\]\((images/[^)\s]+)\)|<img\s[^>]*src=\"(images/[^\"]+)\"")
PAGE_LINK = re.compile(r"\]\(([A-Za-z0-9_][A-Za-z0-9_-]*)(#[^)]*)?\)")
REPO_LINK = re.compile(
    r"https://github\.com/waffleking32/SecondRealityRemastered/(?:blob|tree)/main/([^)\s#>\"]+)")
PORT_LINK = re.compile(r"https://github\.com/waffleking32/SecondRealityRust/wiki/([^)\s#>\"]+)")


def anchors(text):
    """The anchors GitHub gives a page's headings: lower case, punctuation other than `-` and
    `_` dropped, spaces to `-`; a repeated slug gets -1, -2, ..."""
    out, seen = set(), {}
    fence = False
    for line in text.splitlines():
        if line.lstrip().startswith("```"):
            fence = not fence
        m = None if fence else re.match(r"#{1,6}\s+(.*?)\s*#*\s*$", line)
        if not m:
            continue
        slug = re.sub(r"[^\w\- ]", "", m.group(1).lower()).replace(" ", "-")
        n = seen.get(slug, 0)
        seen[slug] = n + 1
        out.add(slug if n == 0 else f"{slug}-{n}")
    return out


def check(args):
    errors, unwritten = [], []
    try:
        all_rows = rows()
    except ValueError as e:
        sys.exit(str(e))
    row_names = {r.name for r in all_rows}
    files = {p.name for p in IMAGES.iterdir() if p.is_file()} if IMAGES.is_dir() else set()
    for n in sorted(row_names - files):
        errors.append(f"row {n}: no file wiki/images/{n} (run: stills {n})")
    for n in sorted(files - row_names):
        errors.append(f"wiki/images/{n}: no row in the STILLS table")

    pages = {p.stem: p.read_text(encoding="utf-8") for p in sorted(WIKI.glob("*.md"))}
    for name in pages:
        if name not in PAGES and name not in SPECIAL:
            errors.append(f"wiki/{name}.md: not in the page list (PAGES in scripts/wiki/wiki.py)")
    for name in PAGES:
        if name not in pages:
            unwritten.append(name)
    for name in SPECIAL:
        if name not in pages:
            errors.append(f"wiki/{name}.md is missing")

    used = set()
    for name, text in pages.items():
        for m in IMAGE_REF.finditer(text):
            ref = m.group(1) or m.group(2)
            used.add(ref[len("images/"):])
            if not (WIKI / ref).is_file():
                errors.append(f"{name}.md: image {ref} has no file")
        for m in PAGE_LINK.finditer(text):
            target = m.group(1)
            if target in pages:
                anchor = (m.group(2) or "")[1:]
                if anchor and anchor not in anchors(pages[target]):
                    errors.append(f"{name}.md: link ]({target}#{anchor}): no such heading")
                continue
            if target in PAGES:
                continue  # listed below as not written yet
            errors.append(f"{name}.md: link ]({target}) has no wiki/{target}.md")
        for m in REPO_LINK.finditer(text):
            path = m.group(1).rstrip(".,;:")
            if not (ROOT / path).exists():
                errors.append(f"{name}.md: repository link to {path}, which does not exist")
        for m in PORT_LINK.finditer(text):
            if m.group(1) not in PORT_PAGES:
                errors.append(f"{name}.md: the port's wiki has no page {m.group(1)}")
    for n in sorted(files - used):
        errors.append(f"wiki/images/{n}: not used by any page")

    sidebar = pages.get("_Sidebar", "")
    linked = {m.group(1) for m in PAGE_LINK.finditer(sidebar)}
    for name in PAGES:
        if name not in linked:
            errors.append(f"_Sidebar.md does not link {name}")

    size = sum((IMAGES / n).stat().st_size for n in files)
    written = len(PAGES) - len(unwritten)
    print(f"pages: {written} of {len(PAGES)} written; images: {len(files)}, "
          f"{size / 1e6:.2f} MB in wiki/images")
    if unwritten:
        print("not written yet: " + ", ".join(unwritten))
        if args.complete:
            errors += [f"wiki/{n}.md is not written yet" for n in unwritten]
    if errors:
        print(f"{len(errors)} problem(s):")
        for e in errors:
            print("  " + e)
        sys.exit(1)
    print("ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("stills", help="render rows of the STILLS table into wiki/images")
    s.add_argument("names", nargs="*", help="rows to render (default: all)")
    s.add_argument("--player", help="the player (default: target/release/remastered)")
    c = sub.add_parser("check", help="check the wiki's pages, links and pictures")
    c.add_argument("--complete", action="store_true",
                   help="also fail when a page of the fixed list is not written yet")
    args = ap.parse_args()
    os.chdir(ROOT)
    {"stills": stills, "check": check}[args.cmd](args)


if __name__ == "__main__":
    main()
