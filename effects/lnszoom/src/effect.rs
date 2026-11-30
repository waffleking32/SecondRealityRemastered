//! The whole LNS&ZOOM effect: the frame at time `t` drawn by
//! [`LnszoomPass`], as a pure function of time. Classic shows the whole tick
//! (the original's frame index); smooth runs at continuous ticks. From tick
//! 3,196 on, the last frame (tick 3,195, all white) holds. Smooth's rotozoomer is the tilted
//! floor ([`crate::tilt`]; review round 4's `lnszoom-tilt` experiment, the default since review
//! round 5); classic's is the original's flat rotozoom.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::classic::{classic_grid, grid_for};
use crate::palette::classic_palette;
use crate::pass::{Draw, LnszoomPass, smooth_uniforms};
use crate::timeline::DURATION_TICKS;

/// The last tick drawn; later times hold it.
const LAST_TICK: f64 = DURATION_TICKS - 1.0;

/// LNS&ZOOM remastered, in one style.
pub struct Lnszoom {
    style: Style,
    pass: Option<LnszoomPass>,
}

impl Lnszoom {
    pub fn new(style: Style) -> Lnszoom {
        Lnszoom { style, pass: None }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Builds the pass (its pipeline and smooth's textures), once.
    fn ensure(&mut self, gpu: &Gpu) -> &mut LnszoomPass {
        self.pass.get_or_insert_with(|| LnszoomPass::new(gpu))
    }
}

/// Works with a target of any sample count: the pass draws single-sample
/// into the target's resolved `view`. `render` records and submits its own
/// encoder.
impl Effect<Gpu> for Lnszoom {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let pass = self.ensure(gpu);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("lnszoom"),
            });
        match style {
            Style::Classic => {
                let tick = t.ticks().floor().min(LAST_TICK) as i64;
                let grid = grid_for(frame).within(gpu.max_texture_side());
                let cells = classic_grid(tick, &grid);
                let palette = classic_palette(tick);
                let draw = Draw::Classic {
                    grid: &grid,
                    cells: &cells,
                    palette: &palette,
                };
                pass.draw(gpu, &mut enc, target, frame, draw);
            }
            Style::Smooth => {
                let s = t.ticks().min(LAST_TICK);
                let face_scale = pass.face_scale();
                pass.draw(
                    gpu,
                    &mut enc,
                    target,
                    frame,
                    Draw::Smooth(smooth_uniforms(s, frame, face_scale)),
                );
            }
        }
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "lnszoom"
    }
}
