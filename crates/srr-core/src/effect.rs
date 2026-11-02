//! The effect trait, generic over the GPU context so this crate stays GPU-free.

use crate::{Framing, Time};

/// The GPU side an effect renders with (`srr_gpu::Gpu`, whose target is `srr_gpu::Target`).
pub trait GpuContext {
    type Target;
}

/// One part of the demo, rendered as a pure function of its own time.
///
/// The lifecycle, which the player, the exporter and the golden tests all follow:
///
/// - [`prepare`](Effect::prepare) runs once, before the first [`render`](Effect::render). It
///   may build pipelines and size-independent resources.
/// - The `frame` (and the target's size) may change on any `render`: a window is resized, an
///   export picks its own size. Size-dependent resources are therefore created lazily in
///   `render`, never only in `prepare`.
/// - `render` records **and submits** its own GPU work. When it returns, the target's resolved
///   `view` holds the frame; the caller tonemaps and presents or reads it back from there.
/// - The target has `srr_gpu::SAMPLES` samples (an effect may draw multisampled into its
///   `msaa_view` and resolve into `view`, or single-sample straight into `view`).
/// - `render` is a pure function of `t` and `frame` plus the effect's fixed data: frames may be
///   rendered in any order (seeking, export), so nothing may accumulate from frame to frame.
/// - A pass's `draw` updates its uniforms with `queue.write_buffer`, which takes effect at the
///   next submit, so each pass instance draws at most once per submit.
pub trait Effect<G: GpuContext> {
    /// Called once, before the first `render`.
    fn prepare(&mut self, gpu: &G, frame: &Framing);
    /// Records and submits the frame at `t` (seconds from the effect's start) into `target`.
    fn render(&mut self, gpu: &G, target: &G::Target, t: &Time, frame: &Framing);
    /// The effect's length, in its own time.
    fn duration(&self) -> Time;
    /// A short, stable name, such as `plzpart`.
    fn name(&self) -> &'static str;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ctx;
    impl GpuContext for Ctx {
        type Target = u32;
    }
    struct Dummy {
        prepared: bool,
        last: u32,
    }
    impl Effect<Ctx> for Dummy {
        fn prepare(&mut self, _: &Ctx, _: &Framing) {
            self.prepared = true;
        }
        fn render(&mut self, _: &Ctx, target: &u32, _: &Time, _: &Framing) {
            self.last = *target;
        }
        fn duration(&self) -> Time {
            Time::from_ticks(70.086)
        }
        fn name(&self) -> &'static str {
            "dummy"
        }
    }

    #[test]
    fn an_effect_can_be_driven_through_the_trait() {
        let f = Framing {
            width: 4,
            height: 3,
        };
        let mut e = Dummy {
            prepared: false,
            last: 0,
        };
        let e: &mut dyn Effect<Ctx> = &mut e;
        e.prepare(&Ctx, &f);
        e.render(&Ctx, &7, &Time::default(), &f);
        assert_eq!(e.name(), "dummy");
        assert!((e.duration().seconds - 1.0).abs() < 1e-9);
    }
}
