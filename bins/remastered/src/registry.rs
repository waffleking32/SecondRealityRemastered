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
    /// Makes the effect in a style.
    pub make: fn(Style) -> BoxedEffect,
}

/// An effect as the registry makes it; `Send`, so a part can be made on the preload worker.
pub type BoxedEffect = Box<dyn Effect<Gpu> + Send>;

/// The parts in the order the demo runs them (`MAIN/U2.ASM:788-918`, the port's
/// `shell/plan.rs` `PART_ORDER`), then the hidden part, DDSTARS, which the run leaves out and
/// which plays alone (`SECOND U`). The menu shows them in this order; the run itself is
/// `sequence::RUN`.
pub static EFFECTS: &[EffectEntry] = &[
    EffectEntry {
        name: "alku",
        title: "ALKU - opening credits and landscape",
        music: srr_music::ALKU_START,
        make: |style| Box::new(alku::Alku::new(style)),
    },
    EffectEntry {
        name: "u2a",
        title: "U2A - ships over the landscape",
        music: srr_music::U2A_START,
        make: |style| Box::new(u2a::U2a::new(style)),
    },
    EffectEntry {
        name: "pam",
        title: "PAM - the explosion",
        music: srr_music::PAM_START,
        make: |style| Box::new(pam::Pam::new(style)),
    },
    EffectEntry {
        name: "beglogo",
        title: "BEGLOGO - title picture",
        music: srr_music::BEGLOGO_START,
        make: |style| Box::new(logos::Logo::beglogo(style)),
    },
    EffectEntry {
        name: "glenz",
        title: "GLENZ - glass polyhedra",
        music: srr_music::GLENZ_START,
        make: |style| Box::new(glenz::Glenz::new(style)),
    },
    EffectEntry {
        name: "tunneli",
        title: "TUNNELI - dot tunnel",
        music: srr_music::TUNNELI_START,
        make: |style| Box::new(tunneli::Tunneli::new(style)),
    },
    EffectEntry {
        name: "techno",
        title: "TECHNO - interference, bars and troll",
        music: srr_music::TECHNO_START,
        make: |style| Box::new(techno::Techno::new(style)),
    },
    EffectEntry {
        name: "panicend",
        title: "PANICEND - the fake ending",
        music: srr_music::PANICEND_START,
        make: |style| Box::new(panicend::Panicend::new(style)),
    },
    EffectEntry {
        name: "mntscrl",
        title: "MNTSCRL - tree and sky scroller",
        music: srr_music::MNTSCRL_START,
        make: |style| Box::new(mntscrl::Mntscrl::new(style)),
    },
    EffectEntry {
        name: "lnszoom",
        title: "LNS&ZOOM - lens and rotozoomer",
        music: srr_music::LNSZOOM_START,
        make: |style| Box::new(lnszoom::Lnszoom::new(style)),
    },
    EffectEntry {
        name: "plzpart",
        title: "PLZPART - plasma and cube",
        music: srr_music::PLZPART_START,
        make: |style| Box::new(plzpart::Plzpart::new(style)),
    },
    EffectEntry {
        name: "minvball",
        title: "MINVBALL - mini vector balls",
        music: srr_music::MINVBALL_START,
        make: |style| Box::new(minvball::Minvball::new(style)),
    },
    EffectEntry {
        name: "rayscrl",
        title: "RAYSCRL - mirror-ball scroller",
        music: srr_music::RAYSCRL_START,
        make: |style| Box::new(rayscrl::Rayscrl::new(style)),
    },
    EffectEntry {
        name: "3dsinfld",
        title: "3DSINFLD - sinus field flight",
        music: srr_music::SINFLD_START,
        make: |style| Box::new(sinfld::Sinfld::new(style)),
    },
    EffectEntry {
        name: "jplogo",
        title: "JPLOGO - jelly picture",
        music: srr_music::JPLOGO_START,
        make: |style| Box::new(logos::Logo::jplogo(style)),
    },
    EffectEntry {
        name: "u2e",
        title: "U2E - city flight",
        music: srr_music::U2E_START,
        make: |style| Box::new(u2e::U2e::new(style)),
    },
    EffectEntry {
        name: "endlogo",
        title: "ENDLOGO - Future Crew logo",
        music: srr_music::ENDLOGO_START,
        make: |style| Box::new(logos::Logo::endlogo(style)),
    },
    EffectEntry {
        name: "cred",
        title: "CRED - credits",
        music: srr_music::CRED_START,
        make: |style| Box::new(credscrl::Cred::new(style)),
    },
    EffectEntry {
        name: "endscrl",
        title: "ENDSCRL - end scroller",
        music: srr_music::ENDSCRL_START,
        make: |style| Box::new(credscrl::Endscrl::new(style)),
    },
    // The hidden part, MUSIC0 from order 70 (`SECOND U`): last, and not in the run.
    EffectEntry {
        name: "ddstars",
        title: "DDSTARS - hidden stars (plays alone)",
        music: srr_music::DDSTARS_START,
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

    #[test]
    fn every_entry_makes_the_effect_of_its_name() {
        for entry in EFFECTS {
            for style in srr_core::Style::ALL {
                assert_eq!((entry.make)(style).name(), entry.name);
            }
        }
    }
}
