//! The effects the player knows, by name.

use srr_core::{Effect, Experiments, Style};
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
    /// Makes the effect in a style, with the experiments switched on (`--experiment`); an
    /// effect ignores the experiments that are not its own.
    pub make: fn(Style, Experiments) -> Box<dyn Effect<Gpu>>,
}

pub static EFFECTS: &[EffectEntry] = &[
    // The demo's first part: MUSIC0 from order 0, as block 1 starts it.
    EffectEntry {
        name: "alku",
        title: "ALKU - opening credits and landscape",
        music: srr_music::ALKU_START,
        make: |style, _| Box::new(alku::Alku::new(style)),
    },
    EffectEntry {
        name: "plzpart",
        title: "PLZPART - plasma and cube",
        music: srr_music::PLZPART_START,
        make: |style, _| Box::new(plzpart::Plzpart::new(style)),
    },
    // MUSIC1, which `assets::module` already serves.
    EffectEntry {
        name: "glenz",
        title: "GLENZ - glass polyhedra",
        music: srr_music::GLENZ_START,
        make: |style, _| Box::new(glenz::Glenz::new(style)),
    },
    // MUSIC1 too, from GLENZ's end.
    EffectEntry {
        name: "tunneli",
        title: "TUNNELI - dot tunnel",
        music: srr_music::TUNNELI_START,
        make: |style, _| Box::new(tunneli::Tunneli::new(style)),
    },
    // MUSIC1 from order 18.
    EffectEntry {
        name: "techno",
        title: "TECHNO - interference, bars and troll",
        music: srr_music::TECHNO_START,
        make: |style, _| Box::new(techno::Techno::new(style)),
    },
    // Block 2's MUSIC1 from order 0, 8,362 polls in: PANICEND continues
    // GLENZ's song where TECHNO hands over (ruling PE1).
    EffectEntry {
        name: "panicend",
        title: "PANICEND - the fake ending",
        music: srr_music::PANICEND_START,
        make: |style, _| Box::new(panicend::Panicend::new(style)),
    },
    // MUSIC1 from order 75.
    EffectEntry {
        name: "minvball",
        title: "MINVBALL - mini vector balls",
        music: srr_music::MINVBALL_START,
        make: |style, _| Box::new(minvball::Minvball::new(style)),
    },
    // MUSIC1 from order 91.
    EffectEntry {
        name: "3dsinfld",
        title: "3DSINFLD - sinus field flight",
        music: srr_music::SINFLD_START,
        make: |style, _| Box::new(sinfld::Sinfld::new(style)),
    },
    // The hidden part, MUSIC0 from order 70: the first MUSIC0 effect.
    EffectEntry {
        name: "ddstars",
        title: "DDSTARS - hidden starfield",
        music: srr_music::DDSTARS_START,
        make: |style, _| Box::new(ddstars::Ddstars::new(style)),
    },
    // MUSIC1 from order 45, which `assets::module` already serves.
    EffectEntry {
        name: "lnszoom",
        title: "LNS&ZOOM - lens and rotozoomer",
        music: srr_music::LNSZOOM_START,
        make: |style, experiments| Box::new(lnszoom::Lnszoom::with_experiments(style, experiments)),
    },
    // MUSIC0 from order 18, which `assets::module` already serves for DDSTARS.
    EffectEntry {
        name: "u2e",
        title: "U2E - city flight",
        music: srr_music::U2E_START,
        make: |style, _| Box::new(u2e::U2e::new(style)),
    },
    // Block 1's MUSIC0 from order 0, 5,556 polls in: U2A follows ALKU in the
    // same song (ruling UA1).
    EffectEntry {
        name: "u2a",
        title: "U2A - ships over the landscape",
        music: srr_music::U2A_START,
        make: |style, _| Box::new(u2a::U2a::new(style)),
    },
    // Block 1's MUSIC0 from order 0, 7,108 polls in: PAM follows U2A, and
    // BEGLOGO follows it (ruling PM1).
    EffectEntry {
        name: "pam",
        title: "PAM - the explosion",
        music: srr_music::PAM_START,
        make: |style, _| Box::new(pam::Pam::new(style)),
    },
    // MUSIC1 from order 42, which `assets::module` already serves.
    EffectEntry {
        name: "mntscrl",
        title: "MNTSCRL - tree and sky scroller",
        music: srr_music::MNTSCRL_START,
        make: |style, _| Box::new(mntscrl::Mntscrl::new(style)),
    },
    // MUSIC1 from order 86, which `assets::module` already serves.
    EffectEntry {
        name: "rayscrl",
        title: "RAYSCRL - mirror-ball scroller",
        music: srr_music::RAYSCRL_START,
        make: |style, _| Box::new(rayscrl::Rayscrl::new(style)),
    },
    // Block 1's MUSIC0 from order 0, 7,485 polls in: BEGLOGO follows U2A.
    EffectEntry {
        name: "beglogo",
        title: "BEGLOGO - title picture",
        music: srr_music::BEGLOGO_START,
        make: |style, _| Box::new(logos::Logo::beglogo(style)),
    },
    // MUSIC1 from order 96, which `assets::module` already serves.
    EffectEntry {
        name: "jplogo",
        title: "JPLOGO - jelly picture",
        music: srr_music::JPLOGO_START,
        make: |style, _| Box::new(logos::Logo::jplogo(style)),
    },
    // MUSIC0 from order 18, 3,909 polls in: U2E's music continued.
    EffectEntry {
        name: "endlogo",
        title: "ENDLOGO - Future Crew logo",
        music: srr_music::ENDLOGO_START,
        make: |style, experiments| Box::new(logos::Logo::endlogo_with(style, experiments)),
    },
    // MUSIC0 from order 18, 4,517 polls in: ENDLOGO's music continued.
    EffectEntry {
        name: "cred",
        title: "CRED - credits",
        music: srr_music::CRED_START,
        make: |style, _| Box::new(credscrl::Cred::new(style)),
    },
    // MUSIC0 from order 18, 12,140 polls in: CRED's music continued, faded out from tick
    // 22,968 as the demo's exit stage does (ruling ES1).
    EffectEntry {
        name: "endscrl",
        title: "ENDSCRL - end scroller",
        music: srr_music::ENDSCRL_START,
        make: |style, _| Box::new(credscrl::Endscrl::new(style)),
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
        let e = find("nosuchpart").err().unwrap();
        assert!(e.contains("nosuchpart"), "{e}");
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
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "alku"
        );
    }

    #[test]
    fn glenz_starts_at_music1s_first_order() {
        let entry = find("glenz").unwrap();
        assert_eq!(entry.name, "glenz");
        assert_eq!(entry.title, "GLENZ - glass polyhedra");
        assert_eq!(entry.music.song, "MUSIC1");
        assert_eq!(entry.music.order, 0);
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "glenz"
        );
    }

    #[test]
    fn tunneli_starts_in_glenzs_music_where_glenz_ends() {
        let entry = find("tunneli").unwrap();
        assert_eq!(entry.name, "tunneli");
        assert_eq!(entry.title, "TUNNELI - dot tunnel");
        assert_eq!(entry.music.song, "MUSIC1");
        assert_eq!(entry.music.order, 0);
        assert_eq!(entry.music.skip, 3313);
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "tunneli"
        );
    }

    #[test]
    fn techno_starts_at_music1s_order_18() {
        let entry = find("techno").unwrap();
        assert_eq!(entry.name, "techno");
        assert_eq!(entry.title, "TECHNO - interference, bars and troll");
        assert_eq!(entry.music.song, "MUSIC1");
        assert_eq!(entry.music.order, 18);
        assert_eq!(entry.music.pre_roll, 255);
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "techno"
        );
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
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "panicend"
        );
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
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "minvball"
        );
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
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "3dsinfld"
        );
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
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "ddstars"
        );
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
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "lnszoom"
        );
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
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "u2e"
        );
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
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "u2a"
        );
    }

    #[test]
    fn pam_continues_block_ones_music0() {
        let entry = find("pam").unwrap();
        assert_eq!(entry.title, "PAM - the explosion");
        assert_eq!(entry.music.song, "MUSIC0");
        assert_eq!(entry.music.order, 0);
        assert_eq!(entry.music.skip, 7108);
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "pam"
        );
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
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "mntscrl"
        );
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
        assert_eq!(
            (entry.make)(srr_core::Style::Smooth, Experiments::NONE).name(),
            "rayscrl"
        );
    }

    #[test]
    fn the_logos_start_where_the_port_plays_them() {
        let cases = [
            ("beglogo", "BEGLOGO - title picture", "MUSIC0", 0, 7485, 0),
            ("jplogo", "JPLOGO - jelly picture", "MUSIC1", 96, 0, 483),
            (
                "endlogo",
                "ENDLOGO - Future Crew logo",
                "MUSIC0",
                18,
                3909,
                0,
            ),
        ];
        for (name, title, song, order, skip, pre_roll) in cases {
            let entry = find(name).unwrap();
            assert_eq!(entry.name, name);
            assert_eq!(entry.title, title);
            assert_eq!(entry.music.song, song, "{name}");
            assert_eq!(entry.music.order, order, "{name}");
            assert_eq!(entry.music.skip, skip, "{name}");
            assert_eq!(entry.music.pre_roll, pre_roll, "{name}");
            for style in [srr_core::Style::Smooth, srr_core::Style::Classic] {
                assert_eq!((entry.make)(style, Experiments::NONE).name(), name);
            }
        }
    }

    #[test]
    fn cred_and_endscrl_continue_endlogos_music0() {
        let cases = [
            ("cred", "CRED - credits", 4517, None),
            ("endscrl", "ENDSCRL - end scroller", 12140, Some(22_968)),
        ];
        for (name, title, skip, fade_from) in cases {
            let entry = find(name).unwrap();
            assert_eq!(entry.name, name);
            assert_eq!(entry.title, title);
            assert_eq!(entry.music.song, "MUSIC0", "{name}");
            assert_eq!(entry.music.order, 18, "{name}");
            assert_eq!(entry.music.skip, skip, "{name}");
            assert_eq!(entry.music.pre_roll, 0, "{name}");
            assert_eq!(entry.music.fade_from, fade_from, "{name}");
            for style in [srr_core::Style::Smooth, srr_core::Style::Classic] {
                assert_eq!((entry.make)(style, Experiments::NONE).name(), name);
            }
        }
        let at = |name| EFFECTS.iter().position(|e| e.name == name).unwrap();
        assert_eq!(at("cred"), at("endlogo") + 1);
        assert_eq!(at("endscrl"), at("cred") + 1);
    }
}
