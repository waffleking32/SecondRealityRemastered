//! The embedded U2A scene, its merged palette and the landscape page it is
//! drawn over (spec §4.2, §4.3). The loader is [`visu::scene`]'s and the
//! landscape is `landscape`'s.
//!
//! Adapted from the port's `bins/secondreality/src/parts/u2a.rs`
//! (`prepare`: the scene load and the palette merge, `MERGE_FIRST`), which
//! transliterates `VISU/C/U2A.C:148-227`.

use anyhow::Result;
use landscape::Panorama;
use sr_assets::visu::read_master;
use visu::scene::{Scene, file};

macro_rules! scene_file {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!("../../../assets/VISU/C/SCENE/", $name)) as &[u8],
        )
    };
}

/// The six scene files, byte for byte the port's `assets/VISU/C/SCENE/U2A.*`
/// (spec §2; SHA-256 in `assets/PROVENANCE.md`).
pub static FILES: [(&str, &[u8]); 6] = [
    scene_file!("U2A.00M"),
    scene_file!("U2A.0AA"),
    scene_file!("U2A.0AB"),
    scene_file!("U2A.001"),
    scene_file!("U2A.002"),
    scene_file!("U2A.003"),
];

/// The packed scene's name (`U2A.C:148`).
pub const NAME: &str = "U2A";

/// The first row of the painted band and of the VISU window.
pub const BAND_TOP: usize = 25;
/// The last row of the painted band and of the VISU window.
pub const BAND_BOTTOM: usize = 174;
/// The panorama column U2A's page starts at: `U2ABG.UH` is `HOI.U` cut at
/// column 320 (spec §4.2).
pub const COLUMN: usize = 320;
/// `landscape_smooth`'s `centre` for U2A: the view's centre column 160, at
/// panorama column 160 + 320.
pub const CENTRE: f32 = 480.0;

/// The merged palette's first landscape entry (`U2A.C:152`,
/// `memcpy(scene0+16+192*3, bg+16, 64*3)`; the port's `MERGE_FIRST`).
const MERGE_FIRST: usize = 192;

/// The U2A scene from [`FILES`]: `Scene::load_from(NAME, &FILES)`.
pub fn load() -> Result<Scene> {
    Scene::load_from(NAME, &FILES)
}

/// The merged palette, six bits per component (`U2A.C:152`): `U2A.00M`'s
/// entries 0–191, then the picture's 0–63 at 192–255. The picture's palette
/// is the panorama's, which equals `U2ABG.UH`'s.
pub fn palette() -> [[u8; 3]; 256] {
    let master = read_master(file(&FILES, "U2A.00M").expect("U2A.00M is embedded"))
        .expect("the embedded U2A.00M decodes");
    let picture = Panorama::decode().expect("HOI.U decodes").palette;
    std::array::from_fn(|index| match index.checked_sub(MERGE_FIRST) {
        Some(entry) => picture[entry],
        None => master.palette.entry(index as u8),
    })
}

/// The 320 × 200 page every frame of the original is cleared with: the
/// panorama at column [`COLUMN`] in the merged palette's indices,
/// `landscape::panorama::page` (equal to `U2ABG.UH`'s pixels).
pub fn background() -> Vec<u8> {
    landscape::panorama::page(&Panorama::decode().expect("HOI.U decodes"), COLUMN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use visu::replay::Replay;

    /// The original's background picture, a test asset only: it pins
    /// [`background`] and the picture's palette.
    const U2ABG_UH: &[u8] = include_bytes!("../../../assets/VISU/C/U2ABG.UH");

    #[test]
    fn the_scene_is_u2a() {
        let scene = load().unwrap();
        assert_eq!(scene.instances.len(), 6, "conum: the camera and five");
        let objects: Vec<usize> = scene.instances[1..].iter().map(|i| i.object).collect();
        // Objects 1, 2, 3, 1, 1: the loader's first-use indices 0, 1, 2, 0, 0.
        assert_eq!(scene.master.objects, [1, 2, 3, 1, 1]);
        assert_eq!(objects, [0, 1, 2, 0, 0]);
        assert_eq!(scene.objects.len(), 3);
        let vertices: usize = scene.objects.iter().map(|o| o.vertices.len()).sum();
        let faces: usize = scene.objects.iter().map(|o| o.polys.len()).sum();
        assert_eq!((vertices, faces), (489, 219));
        let names: Vec<&[u8]> = scene.objects.iter().map(|o| o.name.as_slice()).collect();
        assert_eq!(
            names,
            [&b"\"s01\""[..], &b"\"Sippi\""[..], &b"\"moottori\""[..]]
        );
        assert_eq!(scene.master.city, 0, "U2A's city hacks never run");
        // No object has an overlapping coplanar pair: every face layer is 0.
        for object in &scene.objects {
            assert_eq!(visu::coplanar::pairs(object), []);
        }

        let frames = &scene.animation.frames;
        assert_eq!(frames.len(), 522);
        assert!(frames.last().unwrap().end);
        assert!(frames[..521].iter().all(|f| !f.end && f.fov == 0x22));
        let replay = Replay::new(&scene);
        assert_eq!(replay.last_state(), 521);
        assert_eq!(replay.fov.len(), 522);
        assert!(replay.fov.iter().all(|&fov| fov == 0x22));
    }

    #[test]
    fn background_is_u2abg() {
        let picture = sr_assets::load_any(U2ABG_UH).unwrap();
        assert_eq!((picture.width(), picture.height()), (320, 200));
        assert_eq!(picture.pixels().len(), 64_000);
        assert_eq!(background(), picture.pixels());
        let panorama = Panorama::decode().unwrap().palette;
        let shipped: [[u8; 3]; 64] = std::array::from_fn(|i| picture.palette.entry(i as u8));
        assert_eq!(shipped, panorama);
    }

    #[test]
    fn the_palette_is_merged() {
        let p = palette();
        assert_eq!(p[191], [53, 0, 0]);
        assert_eq!(p[192], [0, 0, 0]);
        assert_eq!(p[193], [10, 10, 10]);
        assert_eq!(p[195], [63, 63, 63]);
        assert_eq!(p[239], [0, 0, 3]);
        assert_eq!(p[255], [0, 63, 0]);
        assert_eq!(p[192..], Panorama::decode().unwrap().palette);

        let page = background();
        assert_eq!(page.len(), 64_000);
        let mut used = [false; 256];
        for &i in &page {
            used[usize::from(i)] = true;
        }
        let expected: Vec<usize> = std::iter::once(0).chain(192..=242).collect();
        let found: Vec<usize> = (0..256).filter(|&i| used[i]).collect();
        assert_eq!(found, expected);

        let row = |y: usize| &page[y * 320..][..320];
        for y in (0..BAND_TOP).chain(BAND_BOTTOM + 1..180) {
            assert!(row(y).iter().all(|&i| i == 192), "row {y}");
        }
        for y in 180..200 {
            assert!(row(y).iter().all(|&i| i == 0), "row {y}");
        }
        let mut black = Vec::new();
        for y in BAND_TOP..=BAND_BOTTOM {
            assert!(!row(y).contains(&0), "row {y}");
            black.extend(
                row(y)
                    .iter()
                    .enumerate()
                    .filter(|&(_, &i)| i == 192)
                    .map(|(x, _)| (x, y)),
            );
        }
        assert_eq!(black, [(48, 113)], "192 in the band, as (x, y)");
    }
}
