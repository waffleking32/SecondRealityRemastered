//! The embedded U2E scene: the master, the shared objects, the instances and
//! the animation stream.
//!
//! Adapted from the port's `bins/secondreality/src/parts/visu/mod.rs`
//! (`load_scene`, `stream_suffix`, `camera_object`) and `parts/u2e.rs`
//! (`patched_palette`), which transliterate `VISU/C/U2E.C:208-271` and
//! `:337-350`. The formats are `sr_assets::visu`'s.

use std::rc::Rc;

use anyhow::{Context, Result, anyhow};
use sr_assets::visu::{
    Animation, Master, ObjectData, read_animation, read_master, read_object, read_scene_list,
};

macro_rules! scene_file {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!("../../../assets/VISU/C/SCENE/", $name)) as &[u8],
        )
    };
}

/// The 45 scene files, byte for byte the port's `assets/VISU/C/SCENE/U2E.*`
/// (spec §2; SHA-256 in `assets/PROVENANCE.md`).
pub static FILES: [(&str, &[u8]); 45] = [
    scene_file!("U2E.00M"),
    scene_file!("U2E.0AA"),
    scene_file!("U2E.0AB"),
    scene_file!("U2E.001"),
    scene_file!("U2E.002"),
    scene_file!("U2E.003"),
    scene_file!("U2E.004"),
    scene_file!("U2E.005"),
    scene_file!("U2E.006"),
    scene_file!("U2E.007"),
    scene_file!("U2E.008"),
    scene_file!("U2E.009"),
    scene_file!("U2E.010"),
    scene_file!("U2E.011"),
    scene_file!("U2E.012"),
    scene_file!("U2E.013"),
    scene_file!("U2E.014"),
    scene_file!("U2E.015"),
    scene_file!("U2E.016"),
    scene_file!("U2E.017"),
    scene_file!("U2E.018"),
    scene_file!("U2E.019"),
    scene_file!("U2E.020"),
    scene_file!("U2E.021"),
    scene_file!("U2E.022"),
    scene_file!("U2E.023"),
    scene_file!("U2E.024"),
    scene_file!("U2E.025"),
    scene_file!("U2E.026"),
    scene_file!("U2E.027"),
    scene_file!("U2E.028"),
    scene_file!("U2E.029"),
    scene_file!("U2E.030"),
    scene_file!("U2E.031"),
    scene_file!("U2E.032"),
    scene_file!("U2E.033"),
    scene_file!("U2E.034"),
    scene_file!("U2E.035"),
    scene_file!("U2E.036"),
    scene_file!("U2E.037"),
    scene_file!("U2E.038"),
    scene_file!("U2E.039"),
    scene_file!("U2E.040"),
    scene_file!("U2E.041"),
    scene_file!("U2E.042"),
];

/// The packed scene's name (`U2E.C:208`).
pub const NAME: &str = "U2E";

/// [`InstanceInfo::object`] of the camera, `co[0]`, which has no geometry
/// (`U2A.C:202-204`).
pub const NO_OBJECT: usize = usize::MAX;

/// One entry of the original's `co[]`: its object and the object's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceInfo {
    /// The index into [`Scene::objects`], or [`NO_OBJECT`] for the camera.
    pub object: usize,
    /// The object's `NAME`, quotes included (empty for the camera).
    pub name: Vec<u8>,
}

/// A loaded scene.
#[derive(Debug)]
pub struct Scene {
    /// The `.00M` master: the city flag, the palette and the object table.
    pub master: Master,
    /// One object per distinct file, in first-use order.
    pub objects: Vec<Rc<ObjectData>>,
    /// `co[]`, the camera first.
    pub instances: Vec<InstanceInfo>,
    /// The first stream named by the `.0AA` scene list.
    pub animation: Animation,
}

/// The `a/10+'A'`, `a%10+'A'` scene-stream suffix (`U2A.C:213`): scene 1 is
/// `.0AB`. The C's `char` arithmetic wraps the same way.
fn stream_suffix(scene: u16) -> String {
    let tens = char::from(b'A'.wrapping_add((scene / 10) as u8));
    let ones = char::from(b'A'.wrapping_add((scene % 10) as u8));
    format!("{tens}{ones}")
}

fn file<'a>(files: &[(&str, &'a [u8])], name: &str) -> Result<&'a [u8]> {
    files
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, bytes)| *bytes)
        .ok_or_else(|| anyhow!("the scene has no file {name}"))
}

impl Scene {
    /// The U2E scene from [`FILES`].
    pub fn load() -> Result<Scene> {
        Scene::load_from(NAME, &FILES)
    }

    /// Load the packed scene `name` from `files`, as the port's `load_scene`
    /// does (`U2A.C:148-227`, `U2E.C:208-271`): the master, one object per
    /// distinct number in its table (later duplicates share it), the scene
    /// list and the first stream it names, decoded with `conum` objects.
    pub fn load_from(name: &str, files: &[(&str, &[u8])]) -> Result<Scene> {
        let master_name = format!("{name}.00M");
        let master =
            read_master(file(files, &master_name)?).with_context(|| master_name.clone())?;

        let mut objects: Vec<Rc<ObjectData>> = Vec::new();
        let mut numbers: Vec<u16> = Vec::new();
        let mut instances = vec![InstanceInfo {
            object: NO_OBJECT,
            name: Vec::new(),
        }];
        for &number in &master.objects {
            // `e <= f` searches the earlier entries for the same number and
            // copies the object struct (`U2A.C:187-200`).
            let object = match numbers.iter().position(|&n| n == number) {
                Some(index) => index,
                None => {
                    let object_name = format!("{name}.{number:03}");
                    let data = read_object(file(files, &object_name)?)
                        .with_context(|| object_name.clone())?;
                    objects.push(Rc::new(data));
                    numbers.push(number);
                    objects.len() - 1
                }
            };
            instances.push(InstanceInfo {
                object,
                name: objects[object].name.clone(),
            });
        }

        let list_name = format!("{name}.0AA");
        let scenes =
            read_scene_list(file(files, &list_name)?).with_context(|| list_name.clone())?;
        let scene_number = *scenes
            .scenes
            .first()
            .ok_or_else(|| anyhow!("{list_name}: the scene list is empty"))?;
        let stream_name = format!("{name}.0{}", stream_suffix(scene_number));
        let animation = read_animation(file(files, &stream_name)?, instances.len())
            .with_context(|| stream_name.clone())?;

        Ok(Scene {
            master,
            objects,
            instances,
            animation,
        })
    }

    /// The geometry of `instance`, or `None` for the camera.
    pub fn object(&self, instance: usize) -> Option<&ObjectData> {
        self.objects
            .get(self.instances.get(instance)?.object)
            .map(|object| object.as_ref())
    }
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
        let scene = Scene::load().unwrap();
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
        let scene = Scene::load().unwrap();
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
