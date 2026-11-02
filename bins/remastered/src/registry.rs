//! The effects the player knows, by name.

use srr_core::{Effect, Style};
use srr_gpu::Gpu;
use srr_music::Start;

/// One playable effect.
pub struct EffectEntry {
    /// The `--part` name.
    pub name: &'static str,
    /// What the menu shows.
    pub title: &'static str,
    /// Where its music starts.
    pub music: Start,
    pub make: fn(Style) -> Box<dyn Effect<Gpu>>,
}

pub static EFFECTS: &[EffectEntry] = &[
    // The demo's first part: MUSIC0 from order 0, as block 1 starts it.
    EffectEntry {
        name: "alku",
        title: "ALKU - opening credits and landscape",
        music: srr_music::ALKU_START,
        make: |style| Box::new(alku::Alku::new(style)),
    },
    EffectEntry {
        name: "plzpart",
        title: "PLZPART - plasma and cube",
        music: srr_music::PLZPART_START,
        make: |style| Box::new(plzpart::Plzpart::new(style)),
    },
    // MUSIC1, which `assets::module` already serves.
    EffectEntry {
        name: "glenz",
        title: "GLENZ - glass polyhedra",
        music: srr_music::GLENZ_START,
        make: |style| Box::new(glenz::Glenz::new(style)),
    },
    // MUSIC1 too, from GLENZ's end.
    EffectEntry {
        name: "tunneli",
        title: "TUNNELI - dot tunnel",
        music: srr_music::TUNNELI_START,
        make: |style| Box::new(tunneli::Tunneli::new(style)),
    },
    // MUSIC1 from order 18.
    EffectEntry {
        name: "techno",
        title: "TECHNO - interference, bars and troll",
        music: srr_music::TECHNO_START,
        make: |style| Box::new(techno::Techno::new(style)),
    },
    // Block 2's MUSIC1 from order 0, 8,362 polls in: PANICEND continues
    // GLENZ's song where TECHNO hands over (ruling PE1).
    EffectEntry {
        name: "panicend",
        title: "PANICEND - the fake ending",
        music: srr_music::PANICEND_START,
        make: |style| Box::new(panicend::Panicend::new(style)),
    },
    // MUSIC1 from order 75.
    EffectEntry {
        name: "minvball",
        title: "MINVBALL - mini vector balls",
        music: srr_music::MINVBALL_START,
        make: |style| Box::new(minvball::Minvball::new(style)),
    },
    // MUSIC1 from order 91.
    EffectEntry {
        name: "3dsinfld",
        title: "3DSINFLD - sinus field flight",
        music: srr_music::SINFLD_START,
        make: |style| Box::new(sinfld::Sinfld::new(style)),
    },
    // The hidden part, MUSIC0 from order 70: the first MUSIC0 effect.
    EffectEntry {
        name: "ddstars",
        title: "DDSTARS - hidden starfield",
        music: srr_music::DDSTARS_START,
        make: |style| Box::new(ddstars::Ddstars::new(style)),
    },
    // MUSIC1 from order 45, which `assets::module` already serves.
    EffectEntry {
        name: "lnszoom",
        title: "LNS&ZOOM - lens and rotozoomer",
        music: srr_music::LNSZOOM_START,
        make: |style| Box::new(lnszoom::Lnszoom::new(style)),
    },
    // MUSIC0 from order 18, which `assets::module` already serves for DDSTARS.
    EffectEntry {
        name: "u2e",
        title: "U2E - city flight",
        music: srr_music::U2E_START,
        make: |style| Box::new(u2e::U2e::new(style)),
    },
    // Block 1's MUSIC0 from order 0, 5,556 polls in: U2A follows ALKU in the
    // same song (ruling UA1).
    EffectEntry {
        name: "u2a",
        title: "U2A - ships over the landscape",
        music: srr_music::U2A_START,
        make: |style| Box::new(u2a::U2a::new(style)),
    },
    // MUSIC1 from order 42, which `assets::module` already serves.
    EffectEntry {
        name: "mntscrl",
        title: "MNTSCRL - tree and sky scroller",
        music: srr_music::MNTSCRL_START,
        make: |style| Box::new(mntscrl::Mntscrl::new(style)),
    },
    // MUSIC1 from order 86, which `assets::module` already serves.
    EffectEntry {
        name: "rayscrl",
        title: "RAYSCRL - mirror-ball scroller",
        music: srr_music::RAYSCRL_START,
        make: |style| Box::new(rayscrl::Rayscrl::new(style)),
    },
];

/// The entry called `name`, or an error that lists the valid names.
pub fn find(name: &str) -> Result<&'static EffectEntry, String> {
    EFFECTS.iter().find(|e| e.name == name).ok_or_else(|| {
        let names: Vec<_> = EFFECTS.iter().map(|e| e.name).collect();
        format!("unknown part `{name}` (valid: {})", names.join(", "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_part_lists_the_names() {
        assert_eq!(find("plzpart").unwrap().name, "plzpart");
        let e = find("endlogo").err().unwrap();
        assert!(e.contains("endlogo"), "{e}");
        for entry in EFFECTS {
            assert!(e.contains(entry.name), "{e}");
        }
    }

    #[test]
    fn alku_starts_in_block_ones_music0() {
        let entry = find("alku").unwrap();
        assert_eq!(entry.name, "alku");
        assert_eq!(entry.title, "ALKU - opening credits and landscape");
        assert_eq!(entry.music.song, "MUSIC0");
        assert_eq!(entry.music.order, 0);
        assert_eq!(entry.music.skip, 4);
        assert_eq!(entry.music.pre_roll, 0);
        assert_eq!(EFFECTS[0].name, "alku");
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "alku");
    }

    #[test]
    fn glenz_starts_at_music1s_first_order() {
        let entry = find("glenz").unwrap();
        assert_eq!(entry.name, "glenz");
        assert_eq!(entry.title, "GLENZ - glass polyhedra");
        assert_eq!(entry.music.song, "MUSIC1");
        assert_eq!(entry.music.order, 0);
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "glenz");
    }

    #[test]
    fn tunneli_starts_in_glenzs_music_where_glenz_ends() {
        let entry = find("tunneli").unwrap();
        assert_eq!(entry.name, "tunneli");
        assert_eq!(entry.title, "TUNNELI - dot tunnel");
        assert_eq!(entry.music.song, "MUSIC1");
        assert_eq!(entry.music.order, 0);
        assert_eq!(entry.music.skip, 3313);
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "tunneli");
    }

    #[test]
    fn techno_starts_at_music1s_order_18() {
        let entry = find("techno").unwrap();
        assert_eq!(entry.name, "techno");
        assert_eq!(entry.title, "TECHNO - interference, bars and troll");
        assert_eq!(entry.music.song, "MUSIC1");
        assert_eq!(entry.music.order, 18);
        assert_eq!(entry.music.pre_roll, 255);
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "techno");
    }

    #[test]
    fn panicend_continues_block_2s_music() {
        let entry = find("panicend").unwrap();
        assert_eq!(entry.name, "panicend");
        assert_eq!(entry.title, "PANICEND - the fake ending");
        assert_eq!(entry.music.song, "MUSIC1");
        assert_eq!(entry.music.order, 0);
        assert_eq!(entry.music.skip, 8362);
        assert_eq!(entry.music.pre_roll, 0);
        let at = |name| EFFECTS.iter().position(|e| e.name == name).unwrap();
        assert_eq!(at("panicend"), at("techno") + 1);
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "panicend");
    }

    #[test]
    fn minvball_starts_at_music1s_order_75() {
        let entry = find("minvball").unwrap();
        assert_eq!(entry.name, "minvball");
        assert_eq!(entry.title, "MINVBALL - mini vector balls");
        assert_eq!(entry.music.song, "MUSIC1");
        assert_eq!(entry.music.order, 75);
        assert_eq!(entry.music.pre_roll, 256);
        assert_eq!(entry.music.skip, 0);
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "minvball");
    }

    #[test]
    fn sinfld_starts_at_music1s_order_91() {
        let entry = find("3dsinfld").unwrap();
        assert_eq!(entry.name, "3dsinfld");
        assert_eq!(entry.title, "3DSINFLD - sinus field flight");
        assert_eq!(entry.music.song, "MUSIC1");
        assert_eq!(entry.music.order, 91);
        assert_eq!(entry.music.pre_roll, 527);
        assert_eq!(entry.music.skip, 0);
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "3dsinfld");
    }

    #[test]
    fn ddstars_starts_at_music0s_order_70() {
        let entry = find("ddstars").unwrap();
        assert_eq!(entry.name, "ddstars");
        assert_eq!(entry.title, "DDSTARS - hidden starfield");
        assert_eq!(entry.music.song, "MUSIC0");
        assert_eq!(entry.music.order, 70);
        assert_eq!(entry.music.skip, 0);
        assert_eq!(entry.music.pre_roll, 0);
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "ddstars");
    }

    #[test]
    fn lnszoom_starts_at_music1s_order_45() {
        let entry = find("lnszoom").unwrap();
        assert_eq!(entry.name, "lnszoom");
        assert_eq!(entry.title, "LNS&ZOOM - lens and rotozoomer");
        assert_eq!(entry.music.song, "MUSIC1");
        assert_eq!(entry.music.order, 45);
        assert_eq!(entry.music.pre_roll, 490);
        assert_eq!(entry.music.skip, 0);
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "lnszoom");
    }

    #[test]
    fn u2e_starts_at_music0s_order_18() {
        let entry = find("u2e").unwrap();
        assert_eq!(entry.name, "u2e");
        assert_eq!(entry.title, "U2E - city flight");
        assert_eq!(entry.music.song, "MUSIC0");
        assert_eq!(entry.music.order, 18);
        assert_eq!(entry.music.pre_roll, 10);
        assert_eq!(entry.music.skip, 0);
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "u2e");
    }

    #[test]
    fn u2a_starts_in_block_ones_music0() {
        let entry = find("u2a").unwrap();
        assert_eq!(entry.name, "u2a");
        assert_eq!(entry.title, "U2A - ships over the landscape");
        assert_eq!(entry.music.song, "MUSIC0");
        assert_eq!(entry.music.order, 0);
        assert_eq!(entry.music.skip, 5556);
        assert_eq!(entry.music.pre_roll, 0);
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "u2a");
    }

    #[test]
    fn mntscrl_starts_at_music1s_order_42() {
        let entry = find("mntscrl").unwrap();
        assert_eq!(entry.name, "mntscrl");
        assert_eq!(entry.title, "MNTSCRL - tree and sky scroller");
        assert_eq!(entry.music.song, "MUSIC1");
        assert_eq!(entry.music.order, 42);
        assert_eq!(entry.music.pre_roll, 11);
        assert_eq!(entry.music.skip, 0);
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "mntscrl");
    }

    #[test]
    fn rayscrl_starts_at_music1s_order_86() {
        let entry = find("rayscrl").unwrap();
        assert_eq!(entry.name, "rayscrl");
        assert_eq!(entry.title, "RAYSCRL - mirror-ball scroller");
        assert_eq!(entry.music.song, "MUSIC1");
        assert_eq!(entry.music.order, 86);
        assert_eq!(entry.music.pre_roll, 268);
        assert_eq!(entry.music.skip, 0);
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "rayscrl");
    }
}
