//! A packed VISU scene: the master, the shared objects, the instances and
//! the animation stream, loaded from a part's file table (U2E's and U2A's
//! tables and palettes live in their own crates).
//!
//! Adapted from the port's `bins/secondreality/src/parts/visu/mod.rs`
//! (`load_scene`, `stream_suffix`, `camera_object`), which transliterates
//! `VISU/C/U2A.C:148-227` and `VISU/C/U2E.C:208-271`. The formats are
//! `sr_assets::visu`'s.

use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use sr_assets::visu::{
    Animation, Master, ObjectData, read_animation, read_master, read_object, read_scene_list,
};

/// A scene file table, `[(name, bytes)]`, of files under
/// `assets/VISU/C/SCENE/`. The path is relative to the invoking file, so the
/// invoker must sit at `effects/<crate>/src/` like visu's own modules.
#[macro_export]
macro_rules! scene_files {
    ($($name:literal),* $(,)?) => {
        [$((
            $name,
            include_bytes!(concat!("../../../assets/VISU/C/SCENE/", $name)) as &[u8],
        )),*]
    };
}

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
#[derive(Debug, Clone)]
pub struct Scene {
    /// The `.00M` master: the city flag, the palette and the object table.
    pub master: Master,
    /// One object per distinct file, in first-use order.
    pub objects: Vec<Arc<ObjectData>>,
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

/// The bytes of `name` in `files`.
pub fn file<'a>(files: &[(&str, &'a [u8])], name: &str) -> Result<&'a [u8]> {
    files
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, bytes)| *bytes)
        .ok_or_else(|| anyhow!("the scene has no file {name}"))
}

impl Scene {
    /// Load the packed scene `name` from `files`, as the port's `load_scene`
    /// does (`U2A.C:148-227`, `U2E.C:208-271`): the master, one object per
    /// distinct number in its table (later duplicates share it), the scene
    /// list and the first stream it names, decoded with `conum` objects.
    pub fn load_from(name: &str, files: &[(&str, &[u8])]) -> Result<Scene> {
        let master_name = format!("{name}.00M");
        let master =
            read_master(file(files, &master_name)?).with_context(|| master_name.clone())?;

        let mut objects: Vec<Arc<ObjectData>> = Vec::new();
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
                    objects.push(Arc::new(data));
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
