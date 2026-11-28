//! The 21 credit pictures as moments of the remaster (review round 4, `cred-stills`; proposal
//! `round3/proposals/cred.md`, the owner's decisions in ruling R4-C1): each slot's part, tick,
//! and mask. Every still is the part's full 4:3 frame in the default smooth look.

/// How a still's transparency is made (the art slot's alpha, ruling CR-M1a's cut-out policy:
/// where the picture is the screen's own black, CRED's backdrop shows instead).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mask {
    /// Opaque everywhere: the frame as rendered.
    Opaque,
    /// The near-black (every channel at most [`crate::NEAR_BLACK`]) connected to the frame's
    /// edge is transparent, with a soft edge one pixel wide; near-black within `close` render
    /// pixels of artwork stays (see [`crate::edge_black`]).
    EdgeBlack { close: usize },
    /// Opaque where the frame is bright, fading to transparent where it is dark: alpha is a
    /// smoothstep of the brightest channel's display value from `lo` to `hi` (8-bit units). For
    /// a frame whose dark is a dim glow rather than black (CRED's own screen, with smooth's
    /// backdrop), so it fades into CRED's backdrop without a contour.
    Glow { lo: f32, hi: f32 },
    /// The sky cut out: transparent where the frame is its row's sky colour, from the top down
    /// to the artwork, easing to opaque as a pixel's colour leaves the sky's (the channels'
    /// summed difference, 8-bit display units, from `lo` to `hi`); see [`crate::sky`]. For a
    /// night sky over a landscape (3DSINFLD's): the whole sky, its bright band at the horizon
    /// too, gives way to CRED's backdrop, and the artwork keeps its own outline.
    Sky { lo: f32, hi: f32 },
    /// Opaque inside the rectangle `[x0, x1) × [y0, y1)` of the 320 × 240-unit 4:3 frame,
    /// transparent outside, its edge antialiased.
    Rect { x0: f64, x1: f64, y0: f64, y1: f64 },
}

/// One credit picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    /// The screen, 0-20: the file is `assets/art/cred-NN.png`.
    pub screen: usize,
    /// The `--part` it is taken from.
    pub part: &'static str,
    /// The tick of that part.
    pub tick: u64,
    pub mask: Mask,
    /// What the still shows, and how it differs from the original picture.
    pub note: &'static str,
}

const fn slot(
    screen: usize,
    part: &'static str,
    tick: u64,
    mask: Mask,
    note: &'static str,
) -> Slot {
    Slot {
        screen,
        part,
        tick,
        mask,
        note,
    }
}

use Mask::Opaque;

/// [`Mask::EdgeBlack`] without closing.
const EDGE_BLACK: Mask = Mask::EdgeBlack { close: 0 };

/// Slot 05's closing radius, in render pixels.
pub const CLOSE_05: usize = 16;

/// The recursive slot: CRED's own screen 20, rendered with its own previous still.
pub const RECURSIVE: usize = 20;

pub const SLOTS: [Slot; 21] = [
    slot(
        0,
        "alku",
        4656,
        Opaque,
        "Code/Psi/Trug/Wildfire; the original's text was edited",
    ),
    slot(
        1,
        "u2a",
        1330,
        Opaque,
        "the original is staged; the closest pose with all three ships in frame",
    ),
    slot(2, "pam", 324, Opaque, "the explosion"),
    slot(
        3,
        "beglogo",
        161,
        Opaque,
        "the title picture, painted to the edge",
    ),
    slot(4, "glenz", 1541, EDGE_BLACK, "the glass polyhedra"),
    slot(
        5,
        "tunneli",
        745,
        Mask::EdgeBlack { close: CLOSE_05 },
        "the dot tunnel; the black between its dots kept, as the original's",
    ),
    slot(
        6,
        "techno",
        647,
        Opaque,
        "the interference circles, as smooth draws them",
    ),
    slot(7, "techno", 1506, Opaque, "the bars"),
    slot(
        8,
        "techno",
        3748,
        Mask::Rect {
            x0: 44.0,
            x1: 277.0,
            y0: 0.0,
            y1: 240.0,
        },
        "the troll painting; the stage around it is cut",
    ),
    slot(9, "mntscrl", 409, Opaque, "the tree and the sky"),
    slot(
        10,
        "lnszoom",
        597,
        EDGE_BLACK,
        "the lens; no pentagram (edited in the original)",
    ),
    slot(
        11,
        "lnszoom",
        2667,
        EDGE_BLACK,
        "the rotozoomer as smooth's tilted floor, the faces upright in rows to the horizon",
    ),
    slot(12, "plzpart", 719, Opaque, "the plasma, the full 4:3 frame"),
    slot(13, "plzpart", 3084, EDGE_BLACK, "the cube"),
    slot(
        14,
        "minvball",
        1487,
        EDGE_BLACK,
        "the vector balls, the ring out on the floor",
    ),
    slot(15, "rayscrl", 1020, Opaque, "the mirror ball"),
    slot(
        16,
        "3dsinfld",
        549,
        Mask::Sky { lo: 3.0, hi: 24.0 },
        "the sinus field; smooth's night sky cut out to the ridge, CRED's backdrop behind it",
    ),
    slot(17, "jplogo", 262, Opaque, "the jelly, with its stage"),
    slot(18, "u2e", 1138, Opaque, "the city, the full 4:3 frame"),
    slot(
        19,
        "endlogo",
        358,
        EDGE_BLACK,
        "the end logo: smooth's 3D nuts at the painting's pose (R7-E1)",
    ),
    slot(
        RECURSIVE,
        "cred",
        20 * 363 + 169,
        Mask::Glow { lo: 2.0, hi: 24.0 },
        "CRED's own screen 20, holding its own still; its dim margins fade out",
    ),
];
