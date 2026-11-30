//! The embedded U2E scene: its 45 files, its name and its palette. The
//! loader is [`visu::scene`]'s.
//!
//! Adapted from the port's `bins/secondreality/src/parts/visu/mod.rs`
//! (`load_scene`) and `parts/u2e.rs` (`patched_palette`), which
//! transliterate `VISU/C/U2E.C:208-271` and `:337-350`.

use anyhow::Result;
use sr_assets::visu::read_master;
use visu::scene::{Scene, file};

/// The 45 scene files, byte for byte the port's `assets/VISU/C/SCENE/U2E.*`
/// (spec §2; SHA-256 in `assets/PROVENANCE.md`).
pub static FILES: [(&str, &[u8]); 45] = visu::scene_files!(
    "U2E.00M", "U2E.0AA", "U2E.0AB", "U2E.001", "U2E.002", "U2E.003", "U2E.004", "U2E.005",
    "U2E.006", "U2E.007", "U2E.008", "U2E.009", "U2E.010", "U2E.011", "U2E.012", "U2E.013",
    "U2E.014", "U2E.015", "U2E.016", "U2E.017", "U2E.018", "U2E.019", "U2E.020", "U2E.021",
    "U2E.022", "U2E.023", "U2E.024", "U2E.025", "U2E.026", "U2E.027", "U2E.028", "U2E.029",
    "U2E.030", "U2E.031", "U2E.032", "U2E.033", "U2E.034", "U2E.035", "U2E.036", "U2E.037",
    "U2E.038", "U2E.039", "U2E.040", "U2E.041", "U2E.042",
);

/// The packed scene's name (`U2E.C:208`).
pub const NAME: &str = "U2E";

/// The U2E scene from [`FILES`]: `Scene::load_from(NAME, &FILES)`.
pub fn load() -> Result<Scene> {
    Scene::load_from(NAME, &FILES)
}

/// `U2E.00M`'s palette, six bits per component, with entries 252 and 255
/// black and 253 and 254 white (`U2E.C:337-350`, the port's
/// `patched_palette`).
pub fn palette() -> [[u8; 3]; 256] {
    let master = read_master(file(&FILES, "U2E.00M").expect("U2E.00M is embedded"))
        .expect("the embedded U2E.00M decodes");
    let mut palette = [[0u8; 3]; 256];
    for (index, entry) in palette.iter_mut().enumerate() {
        *entry = master.palette.entry(index as u8);
    }
    palette[252] = [0, 0, 0];
    palette[253] = [63, 63, 63];
    palette[254] = [63, 63, 63];
    palette[255] = [0, 0, 0];
    palette
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use visu::scene::NO_OBJECT;

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn the_assets_are_the_ports() {
        let total: usize = FILES.iter().map(|(_, bytes)| bytes.len()).sum();
        assert_eq!(total, 157_009);
        let file = |name: &str| FILES.iter().find(|(n, _)| *n == name).unwrap().1;
        assert_eq!(
            sha(file("U2E.00M")),
            "9c44d67dbba895c7c039513a6dd56c919a55a796af3330fbfd7d04f6c95f5712"
        );
        assert_eq!(
            sha(file("U2E.0AA")),
            "b15348c8f462384c01e83b6d499c6faf3f96808f5aa07c6bab4b65b36b4445d4"
        );
        assert_eq!(
            sha(file("U2E.0AB")),
            "b62428bee7c0b18322f1d8441fdb043716194bffe63f684bf3559559bd24a313"
        );
    }

    #[test]
    fn the_scene_is_the_u2e_city() {
        let scene = load().unwrap();
        assert_eq!(scene.instances.len(), 58);
        assert_eq!(scene.instances[0].object, NO_OBJECT);
        assert_eq!(scene.objects.len(), 42);
        let vertices: usize = scene.objects.iter().map(|o| o.vertices.len()).sum();
        let faces: usize = scene.objects.iter().map(|o| o.polys.len()).sum();
        assert_eq!((vertices, faces), (1_796, 987));

        let underscored = scene
            .instances
            .iter()
            .filter(|i| i.name.get(1) == Some(&b'_'))
            .count();
        assert_eq!(underscored, 9);
        assert_eq!(scene.instances[28].name, b"\"s01\"");

        assert_eq!(scene.animation.frames.len(), 1_802);
        assert!(scene.animation.frames.last().unwrap().end);
        assert!(scene.animation.frames[..1_801].iter().all(|f| !f.end));

        let pal = palette();
        assert_eq!(pal[25], [53, 53, 53]);
        assert_eq!(pal[252], [0, 0, 0]);
        assert_eq!(pal[253], [63, 63, 63]);
        assert_eq!(pal[254], [63, 63, 63]);
        assert_eq!(pal[255], [0, 0, 0]);
    }

    #[test]
    fn duplicate_numbers_share_an_object() {
        let scene = load().unwrap();
        for (number, instance) in scene.master.objects.iter().zip(&scene.instances[1..]) {
            let first = scene
                .master
                .objects
                .iter()
                .position(|n| n == number)
                .unwrap();
            assert_eq!(instance.object, scene.instances[first + 1].object);
        }
    }
}
