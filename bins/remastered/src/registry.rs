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
    // Block 1's MUSIC0 from order 0, 5,556 polls in: U2A follows ALKU in the same song.
    EffectEntry {
        name: "u2a",
        title: "U2A - ships over the landscape",
        music: srr_music::U2A_START,
        in_run: true,
        make: |style| Box::new(u2a::U2a::new(style)),
    },
    // Block 1's MUSIC0 from order 0, 7,108 polls in: PAM follows U2A.
    EffectEntry {
        name: "pam",
        title: "PAM - the explosion",
        music: srr_music::PAM_START,
        in_run: true,
        make: |style| Box::new(pam::Pam::new(style)),
    },
    // Block 1's MUSIC0 from order 0, 7,485 polls in: BEGLOGO follows PAM.
    EffectEntry {
        name: "beglogo",
        title: "BEGLOGO - title picture",
        music: srr_music::BEGLOGO_START,
        in_run: true,
        make: |style| Box::new(logos::Logo::beglogo(style)),
    },
    // MUSIC1 from order 0.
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
    // Block 2's MUSIC1 from order 0, 8,362 polls in: PANICEND continues GLENZ's song where
    // TECHNO hands over.
    EffectEntry {
        name: "panicend",
        title: "PANICEND - the fake ending",
        music: srr_music::PANICEND_START,
        in_run: true,
        make: |style| Box::new(panicend::Panicend::new(style)),
    },
    // MUSIC1 from order 42.
    EffectEntry {
        name: "mntscrl",
        title: "MNTSCRL - tree and sky scroller",
        music: srr_music::MNTSCRL_START,
        in_run: true,
        make: |style| Box::new(mntscrl::Mntscrl::new(style)),
    },
    // MUSIC1 from order 45.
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
    // MUSIC1 from order 86.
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
    // MUSIC1 from order 96.
    EffectEntry {
        name: "jplogo",
        title: "JPLOGO - jelly picture",
        music: srr_music::JPLOGO_START,
        in_run: true,
        make: |style| Box::new(logos::Logo::jplogo(style)),
    },
    // MUSIC0 from order 18.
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
    // 22,968 as the demo's exit stage does.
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

/// The index in [`EFFECTS`] of the entry called `name`, or an error that lists the valid names.
pub fn index(name: &str) -> Result<usize, String> {
    EFFECTS.iter().position(|e| e.name == name).ok_or_else(|| {
        let names: Vec<_> = EFFECTS.iter().map(|e| e.name).collect();
        format!("unknown part `{name}` (valid: {})", names.join(", "))
    })
}

/// The entry called `name`, or an error that lists the valid names.
pub fn find(name: &str) -> Result<&'static EffectEntry, String> {
    index(name).map(|i| &EFFECTS[i])
}

/// The menu's lines: every entry's title, in [`EFFECTS`]' order.
pub fn titles() -> Vec<&'static str> {
    EFFECTS.iter().map(|e| e.title).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_part_lists_the_names() {
        assert_eq!(find("plzpart").unwrap().name, "plzpart");
        assert_eq!(index("plzpart"), Ok(10));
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
    fn every_entry_makes_the_effect_of_its_name() {
        for entry in EFFECTS {
            for style in [srr_core::Style::Smooth, srr_core::Style::Classic] {
                assert_eq!((entry.make)(style).name(), entry.name);
            }
        }
    }
}
