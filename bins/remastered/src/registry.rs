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

pub static EFFECTS: &[EffectEntry] = &[EffectEntry {
    name: "plzpart",
    title: "PLZPART - plasma and cube",
    music: srr_music::PLZPART_START,
    make: |style| Box::new(plzpart::Plzpart::new(style)),
}];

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
        let e = find("glenz").err().unwrap();
        assert!(e.contains("glenz"), "{e}");
        for entry in EFFECTS {
            assert!(e.contains(entry.name), "{e}");
        }
    }
}
