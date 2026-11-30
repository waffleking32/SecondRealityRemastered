//! The embedded U2E scene: its 45 files, its name, its field of vision and
//! its palette. The loader and the replay are [`visu::scene`]'s and
//! [`visu::replay`]'s.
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

/// U2E's field of vision, `0x1c` (`<< 8`) in every drawable frame
/// (`U2E.C:397`).
pub const FOV: u8 = 0x1c;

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
    use visu::poses::camera_at;
    use visu::replay::{Mat, Replay};
    use visu::rotation::{angle_between, from_quat, gram_schmidt, mat3, slerp, to_quat};
    use visu::scene::NO_OBJECT;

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

    fn replay() -> Replay {
        Replay::new(&crate::scene::load().unwrap())
    }

    #[test]
    fn u2es_field_of_vision_is_constant() {
        let r = replay();
        assert_eq!(r.fov.len(), r.cam.len());
        assert!(r.fov.iter().all(|&fov| fov == FOV), "{:?}", &r.fov[..4]);
    }

    #[test]
    fn state_zero_is_the_reset_scene_and_the_end_is_not_applied() {
        let r = replay();
        assert_eq!(r.cam.len(), 1_802);
        assert_eq!(r.r0.len(), 1_802);
        assert_eq!(r.on.len(), 1_802);
        assert_eq!(r.last_state(), 1_801);
        assert_eq!(r.cam[0], Mat::default());
        assert!(r.on[0].iter().all(|on| !on));
        // The END frame resets the scene; the replay never applies it.
        assert_ne!(r.cam[1_801], Mat::default());
    }

    #[test]
    fn the_camera_moves_smoothly() {
        let r = replay();
        let mut worst = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for n in 1..1_801 {
            let (a, b) = (&r.cam[n], &r.cam[n + 1]);
            let (pa, pb) = (camera_at(&r, n as f64).p, camera_at(&r, (n + 1) as f64).p);
            let step = (0..3).map(|i| (pb[i] - pa[i]).powi(2)).sum::<f64>().sqrt();
            let (ra, rb) = (gram_schmidt(mat3(a)), gram_schmidt(mat3(b)));
            let forward = (0..3).map(|i| ra[6 + i] * rb[6 + i]).sum::<f64>();
            let forward = forward.clamp(-1.0, 1.0).acos().to_degrees();
            let full = angle_between(&ra, &rb).to_degrees();

            // The midpoint: an entrywise lerp then Gram–Schmidt, against a slerp.
            let (ma, mb) = (mat3(a), mat3(b));
            let mut mid = [0.0; 9];
            for i in 0..9 {
                mid[i] = 0.5 * (ma[i] + mb[i]);
            }
            let lerped = gram_schmidt(mid);
            let slerped = from_quat(slerp(to_quat(&ra), to_quat(&rb), 0.5));
            let error = angle_between(&lerped, &slerped);

            worst.0 = worst.0.max(step);
            worst.1 = worst.1.max(forward);
            worst.2 = worst.2.max(full);
            worst.3 = worst.3.max(error);
        }
        eprintln!(
            "worst step {:.1}, forward {:.3}°, full {:.3}°, lerp error {:.2e} rad",
            worst.0, worst.1, worst.2, worst.3
        );
        assert!(worst.0 <= 802.0, "{worst:?}");
        assert!(worst.1 <= 3.2, "{worst:?}");
        assert!(worst.2 <= 4.5, "{worst:?}");
        assert!(worst.3 <= 1e-3, "{worst:?}");

        let z1 = camera_at(&r, 1.0).p[2];
        assert!((z1 - 1_250.0).abs() <= 50.0, "z at state 1 is {z1}");
        let (at, zmin) = (1..=1_801)
            .map(|n| (n, camera_at(&r, n as f64).p[2]))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        assert_eq!(at, 1_515);
        assert!((zmin - 241.0).abs() <= 5.0, "minimum z is {zmin}");
    }
}
