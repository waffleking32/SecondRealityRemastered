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
    /// Whether the demo's run plays it: false only for the hidden part, DDSTARS, which plays
    /// alone (`SECOND U`).
    pub in_run: bool,
    /// Makes the effect in a style.
    pub make: fn(Style) -> Box<dyn Effect<Gpu> + Send>,
}

/// The parts in the order the demo runs them (`MAIN/U2.ASM:788-918`, the port's
/// `shell/plan.rs` `PART_ORDER`), then the hidden part, which the run leaves out. The menu shows
/// them in this order.
pub static EFFECTS: &[EffectEntry] = &[
    // The demo's first part: MUSIC0 from order 0, as block 1 starts it.
    EffectEntry {
        name: "alku",
        title: "ALKU - opening credits and landscape",
        music: srr_music::ALKU_START,
        in_run: true,
        make: |style| Box::new(alku::Alku::new(style)),
    },
    // Block 1's MUSIC0 from order 0, 5,556 polls in: U2A follows ALKU in the
    // same song (ruling UA1).
    EffectEntry {
        name: "u2a",
        title: "U2A - ships over the landscape",
        music: srr_music::U2A_START,
        in_run: true,
        make: |style| Box::new(u2a::U2a::new(style)),
    },
    // Block 1's MUSIC0 from order 0, 7,108 polls in: PAM follows U2A, and
    // BEGLOGO follows it (ruling PM1).
    EffectEntry {
        name: "pam",
        title: "PAM - the explosion",
        music: srr_music::PAM_START,
        in_run: true,
        make: |style| Box::new(pam::Pam::new(style)),
    },
    // Block 1's MUSIC0 from order 0, 7,485 polls in: BEGLOGO follows U2A.
    EffectEntry {
        name: "beglogo",
        title: "BEGLOGO - title picture",
        music: srr_music::BEGLOGO_START,
        in_run: true,
        make: |style| Box::new(logos::Logo::beglogo(style)),
    },
    // MUSIC1, which `assets::module` already serves.
    EffectEntry {
        name: "glenz",
        title: "GLENZ - glass polyhedra",
        music: srr_music::GLENZ_START,
        in_run: true,
        make: |style| Box::new(glenz::Glenz::new(style)),
    },
    // MUSIC1 too, from GLENZ's end.
    EffectEntry {
        name: "tunneli",
        title: "TUNNELI - dot tunnel",
        music: srr_music::TUNNELI_START,
        in_run: true,
        make: |style| Box::new(tunneli::Tunneli::new(style)),
    },
    // MUSIC1 from order 18.
    EffectEntry {
        name: "techno",
        title: "TECHNO - interference, bars and troll",
        music: srr_music::TECHNO_START,
        in_run: true,
        make: |style| Box::new(techno::Techno::new(style)),
    },
    // Block 2's MUSIC1 from order 0, 8,362 polls in: PANICEND continues
    // GLENZ's song where TECHNO hands over (ruling PE1).
    EffectEntry {
        name: "panicend",
        title: "PANICEND - the fake ending",
        music: srr_music::PANICEND_START,
        in_run: true,
        make: |style| Box::new(panicend::Panicend::new(style)),
    },
    // MUSIC1 from order 42, which `assets::module` already serves.
    EffectEntry {
        name: "mntscrl",
        title: "MNTSCRL - tree and sky scroller",
        music: srr_music::MNTSCRL_START,
        in_run: true,
        make: |style| Box::new(mntscrl::Mntscrl::new(style)),
    },
    // MUSIC1 from order 45, which `assets::module` already serves.
    EffectEntry {
        name: "lnszoom",
        title: "LNS&ZOOM - lens and rotozoomer",
        music: srr_music::LNSZOOM_START,
        in_run: true,
        make: |style| Box::new(lnszoom::Lnszoom::new(style)),
    },
    EffectEntry {
        name: "plzpart",
        title: "PLZPART - plasma and cube",
        music: srr_music::PLZPART_START,
        in_run: true,
        make: |style| Box::new(plzpart::Plzpart::new(style)),
    },
    // MUSIC1 from order 75.
    EffectEntry {
        name: "minvball",
        title: "MINVBALL - mini vector balls",
        music: srr_music::MINVBALL_START,
        in_run: true,
        make: |style| Box::new(minvball::Minvball::new(style)),
    },
    // MUSIC1 from order 86, which `assets::module` already serves.
    EffectEntry {
        name: "rayscrl",
        title: "RAYSCRL - mirror-ball scroller",
        music: srr_music::RAYSCRL_START,
        in_run: true,
        make: |style| Box::new(rayscrl::Rayscrl::new(style)),
    },
    // MUSIC1 from order 91.
    EffectEntry {
        name: "3dsinfld",
        title: "3DSINFLD - sinus field flight",
        music: srr_music::SINFLD_START,
        in_run: true,
        make: |style| Box::new(sinfld::Sinfld::new(style)),
    },
    // MUSIC1 from order 96, which `assets::module` already serves.
    EffectEntry {
        name: "jplogo",
        title: "JPLOGO - jelly picture",
        music: srr_music::JPLOGO_START,
        in_run: true,
        make: |style| Box::new(logos::Logo::jplogo(style)),
    },
    // MUSIC0 from order 18, which `assets::module` already serves for DDSTARS.
    EffectEntry {
        name: "u2e",
        title: "U2E - city flight",
        music: srr_music::U2E_START,
        in_run: true,
        make: |style| Box::new(u2e::U2e::new(style)),
    },
    // MUSIC0 from order 18, 3,909 polls in: U2E's music continued.
    EffectEntry {
        name: "endlogo",
        title: "ENDLOGO - Future Crew logo",
        music: srr_music::ENDLOGO_START,
        in_run: true,
        make: |style| Box::new(logos::Logo::endlogo(style)),
    },
    // MUSIC0 from order 18, 4,517 polls in: ENDLOGO's music continued.
    EffectEntry {
        name: "cred",
        title: "CRED - credits",
        music: srr_music::CRED_START,
        in_run: true,
        make: |style| Box::new(credscrl::Cred::new(style)),
    },
    // MUSIC0 from order 18, 12,140 polls in: CRED's music continued, faded out from tick
    // 22,968 as the demo's exit stage does (ruling ES1).
    EffectEntry {
        name: "endscrl",
        title: "ENDSCRL - end scroller",
        music: srr_music::ENDSCRL_START,
        in_run: true,
        make: |style| Box::new(credscrl::Endscrl::new(style)),
    },
    // The hidden part, MUSIC0 from order 70 (`SECOND U`): last, and not in the run.
    EffectEntry {
        name: "ddstars",
        title: "DDSTARS - hidden stars (plays alone)",
        music: srr_music::DDSTARS_START,
        in_run: false,
        make: |style| Box::new(ddstars::Ddstars::new(style)),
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

    /// The demo's order (`MAIN/U2.ASM:788-918`, the port's `PART_ORDER` without the hidden
    /// part), then DDSTARS, the only part not in the run.
    #[test]
    fn the_effects_are_in_the_demos_order_with_the_hidden_part_last() {
        let names: Vec<_> = EFFECTS.iter().map(|e| e.name).collect();
        assert_eq!(
            names,
            [
                "alku", "u2a", "pam", "beglogo", "glenz", "tunneli", "techno", "panicend",
                "mntscrl", "lnszoom", "plzpart", "minvball", "rayscrl", "3dsinfld", "jplogo",
                "u2e", "endlogo", "cred", "endscrl", "ddstars",
            ]
        );
        let hidden: Vec<_> = EFFECTS
            .iter()
            .filter(|e| !e.in_run)
            .map(|e| e.name)
            .collect();
        assert_eq!(hidden, ["ddstars"]);
        for entry in EFFECTS {
            assert_eq!(find(entry.name).unwrap().name, entry.name);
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
        assert_eq!(entry.title, "DDSTARS - hidden stars (plays alone)");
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
    fn pam_continues_block_ones_music0() {
        let entry = find("pam").unwrap();
        assert_eq!(entry.title, "PAM - the explosion");
        assert_eq!(entry.music.song, "MUSIC0");
        assert_eq!(entry.music.order, 0);
        assert_eq!(entry.music.skip, 7108);
        assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "pam");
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
                assert_eq!((entry.make)(style).name(), name);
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
                assert_eq!((entry.make)(style).name(), name);
            }
        }
        let at = |name| EFFECTS.iter().position(|e| e.name == name).unwrap();
        assert_eq!(at("cred"), at("endlogo") + 1);
        assert_eq!(at("endscrl"), at("cred") + 1);
    }
}
