//! The whole PLZPART effect (spec §4): the plasma until tick 2591, black
//! until the cube's first draw at 2642, the cube to its last draw at 4642,
//! and that frame held after it.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, Target};

use crate::cube::CubePass;
use crate::cube_model::cube_at;
use crate::plasma::PlasmaPass;
use crate::timeline::{CUBE_LAST, CUBE_START, plasma_at};

/// The part's length in original ticks: through the cube's last draw.
pub const DURATION_TICKS: f64 = (CUBE_LAST + 1) as f64;

/// PLZPART remastered, in one style.
pub struct Plzpart {
    style: Style,
    plasma: Option<PlasmaPass>,
    cube: Option<CubePass>,
}

impl Plzpart {
    pub fn new(style: Style) -> Plzpart {
        Plzpart {
            style,
            plasma: None,
            cube: None,
        }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    fn ensure(&mut self, gpu: &Gpu, samples: u32) {
        self.plasma.get_or_insert_with(|| PlasmaPass::new(gpu));
        if self.cube.as_ref().map(CubePass::samples) != Some(samples) {
            self.cube = Some(CubePass::new(gpu, samples));
        }
    }
}

/// Callers create the target as `Target::new(gpu, w, h, SAMPLES)`: the cube draws
/// into its `msaa_view` with [`SAMPLES`]× MSAA and depth and resolves into `view`; the
/// plasma and the black gap draw single-sample straight into `view`. Other
/// sample counts work too (the cube's pipeline follows the target's), at the
/// cost of rebuilding it. `render` records and submits its own encoder.
impl Effect<Gpu> for Plzpart {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu, SAMPLES);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        self.ensure(gpu, target.samples());
        let ticks = t.ticks();
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("plzpart"),
            });
        let cube = if ticks > CUBE_START as f64 {
            cube_at(ticks.min(CUBE_LAST as f64))
        } else {
            None
        };
        if let Some(state) = plasma_at(ticks, self.style) {
            let plasma = self.plasma.as_ref().expect("ensured");
            plasma.draw(gpu, &mut enc, target, &state, frame, self.style);
        } else if let Some(state) = cube {
            let pass = self.cube.as_ref().expect("ensured");
            pass.draw(gpu, &mut enc, target, &state, frame, self.style);
        } else {
            clear_black(&mut enc, target);
        }
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "plzpart"
    }
}

/// Clears the target's resolved `view` to black.
fn clear_black(enc: &mut wgpu::CommandEncoder, target: &Target) {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("plzpart black"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &target.view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
}
