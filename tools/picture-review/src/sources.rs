//! The pictures under review: index planes, palettes and mask rules from the effects' decoders.

use anyhow::Result;
use srr_picture::{MaskRule, Palette};

/// One picture to review.
pub struct Source {
    pub name: String,
    pub size: (u32, u32),
    /// A row's height over a column's width on screen: 0.6 for the 320×400 pictures, 1.2 for the
    /// rest.
    pub aspect: f32,
    pub index: Vec<u8>,
    /// The green channel of an `Rg8Uint` upload (1 = opaque), when the rule reads it.
    pub green: Option<Vec<u8>>,
    pub palette: Palette,
    pub mask: MaskRule,
    pub cutout: bool,
}

impl Source {
    fn new(name: &str, size: (usize, usize), index: Vec<u8>, palette: Palette) -> Source {
        assert_eq!(index.len(), size.0 * size.1, "{name}");
        Source {
            name: name.to_string(),
            size: (size.0 as u32, size.1 as u32),
            aspect: if size == (320, 400) { 0.6 } else { 1.2 },
            index,
            green: None,
            palette,
            mask: MaskRule::None,
            cutout: false,
        }
    }

    /// Whether texel `i` shows (for the CPU reference of a cut-out picture).
    pub fn opaque(&self, i: usize) -> bool {
        match self.mask {
            MaskRule::None => true,
            MaskRule::Green => self.green.as_ref().is_some_and(|g| g[i] != 0),
            MaskRule::IndexAtLeast(n) => self.index[i] < n,
            MaskRule::IndexIsNot(n) => self.index[i] == n,
        }
    }
}

/// All 29 pictures, in `art::NAMES` order then `hillback` and `pam-20`.
pub fn all() -> Result<Vec<Source>> {
    let mut out = Vec::new();
    let flat = |n: &str, p: logos::picture::Picture| {
        Source::new(
            n,
            (p.width, p.height),
            p.pixels,
            Palette::from_6bit(&p.palette),
        )
    };
    out.push(flat("beglogo", logos::picture::beglogo()?));
    out.push(flat("endlogo", logos::picture::endlogo()?));
    out.push(flat("jplogo", logos::picture::jplogo()?));

    let troll = techno::troll::decode()?;
    out.push(Source::new(
        "troll",
        (320, 400),
        troll.pixels,
        Palette::from_6bit(&troll.palette),
    ));

    // LENS: the margins replicated to the painted bounds, as `picture_linear` does.
    let lens = lnszoom::data::data();
    let (px, py) = (lnszoom::textures::PAINTED_X, lnszoom::textures::PAINTED_Y);
    let index = (0..200usize)
        .flat_map(|y| (0..320usize).map(move |x| (x, y)))
        .map(|(x, y)| lens.picture[y.clamp(py.0, py.1) * 320 + x.clamp(px.0, px.1)])
        .collect();
    out.push(Source::new(
        "lens",
        (320, 200),
        index,
        Palette::from_6bit(&lens.palette),
    ));

    let hoi = landscape::panorama::Panorama::decode()?;
    out.push(Source::new(
        "hoi",
        (640, 150),
        hoi.pixels,
        Palette::from_entries(&hoi.palette),
    ));

    let credits = credscrl::cred::Credits::new()?;
    for (k, screen) in credits.screens.iter().enumerate() {
        let green = credscrl::backdrop::background(screen)
            .iter()
            .map(|&bg| u8::from(!bg))
            .collect();
        let mut s = Source::new(
            &format!("cred-{k:02}"),
            (160, 100),
            screen.picture.clone(),
            Palette::from_6bit(&screen.palette).shifted(16),
        );
        s.green = Some(green);
        s.mask = MaskRule::Green;
        s.cutout = true;
        out.push(s);
    }

    let hill = mntscrl::data::Data::new()?;
    let mut s = Source::new(
        "hillback",
        (320, 200),
        hill.bg,
        Palette::from_6bit(&hill.pal),
    );
    s.mask = MaskRule::IndexAtLeast(32);
    out.push(s);

    let frame = pam::anim::drawn()[20];
    let back = pam::grade::background();
    let mut s = Source::new(
        "pam-20",
        (320, 200),
        frame.to_vec(),
        Palette::from_6bit(&pam::anim::palette()),
    );
    s.green = Some(
        frame
            .iter()
            .zip(&back)
            .map(|(a, b)| u8::from(a != b))
            .collect(),
    );
    s.mask = MaskRule::Green;
    out.push(s);
    Ok(out)
}
