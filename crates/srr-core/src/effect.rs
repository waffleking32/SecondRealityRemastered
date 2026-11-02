//! The effect trait, generic over the GPU context so this crate stays GPU-free.

use crate::{Framing, Time};

pub trait GpuContext {
    type Target;
}

pub trait Effect<G: GpuContext> {
    fn prepare(&mut self, gpu: &G, frame: &Framing);
    fn render(&mut self, gpu: &G, target: &G::Target, t: &Time, frame: &Framing);
    fn duration(&self) -> Time;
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
