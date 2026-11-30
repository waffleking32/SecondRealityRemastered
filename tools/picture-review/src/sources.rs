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
        let green = self.green.as_ref().map_or(0, |g| g[i]);
        self.mask.covers(self.index[i], green)
    }
}

/// All 28 pictures, in `art::SLOTS` order then `hillback` and `pam-20`.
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
    out.push(flat("jplogo", logos::picture::jplogo()?));

    let troll = techno::troll::decode()?;
    out.push(Source::new(
        "troll",
        (320, 400),
        troll.pixels,
        Palette::from_6bit(&troll.palette),
    ));

    // LENS: the whole picture with its black border, as smooth draws it.
    let lens = lnszoom::data::data();
    let index = lnszoom::textures::face_indices();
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The CPU reference cuts out what the decode shader cuts out.
    #[test]
    fn opaque_follows_the_decodes_mask_rules() {
        let mut s = Source::new(
            "t",
            (3, 1),
            vec![31, 32, 40],
            Palette::from_6bit(&[[0; 3]; 256]),
        );
        s.mask = MaskRule::IndexAtLeast(32);
        assert_eq!([0, 1, 2].map(|i| s.opaque(i)), [false, true, true]);
        s.mask = MaskRule::IndexIsNot(32);
        assert_eq!([0, 1, 2].map(|i| s.opaque(i)), [true, false, true]);
    }
}
