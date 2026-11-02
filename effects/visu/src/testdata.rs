//! Test data only: U2E's scene, the one VISU scene the shared tests can load
//! (its table proper is `u2e::scene::FILES`, byte for byte these files).

use crate::scene::Scene;

macro_rules! scene_files {
    ($($name:literal,)*) => {
        [$((
            $name,
            include_bytes!(concat!("../../../assets/VISU/C/SCENE/", $name)) as &[u8],
        ),)*]
    };
}

static U2E: [(&str, &[u8]); 45] = scene_files!(
    "U2E.00M", "U2E.0AA", "U2E.0AB", "U2E.001", "U2E.002", "U2E.003", "U2E.004", "U2E.005",
    "U2E.006", "U2E.007", "U2E.008", "U2E.009", "U2E.010", "U2E.011", "U2E.012", "U2E.013",
    "U2E.014", "U2E.015", "U2E.016", "U2E.017", "U2E.018", "U2E.019", "U2E.020", "U2E.021",
    "U2E.022", "U2E.023", "U2E.024", "U2E.025", "U2E.026", "U2E.027", "U2E.028", "U2E.029",
    "U2E.030", "U2E.031", "U2E.032", "U2E.033", "U2E.034", "U2E.035", "U2E.036", "U2E.037",
    "U2E.038", "U2E.039", "U2E.040", "U2E.041", "U2E.042",
);

/// The U2E scene, `Scene::load_from("U2E", …)`.
pub fn u2e_scene() -> Scene {
    Scene::load_from("U2E", &U2E).expect("the U2E scene loads")
}
