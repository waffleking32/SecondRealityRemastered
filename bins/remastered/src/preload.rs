//! Makes the next part of a run ready off the render thread
//! (`docs/superpowers/specs/2026-11-29-demo-sequence-design.md` §6.3): a worker makes it,
//! prepares it at the picture's size, gives it a `Target` of that size and renders it once at
//! the time it will first show, so its first-frame work is done too. The render thread swaps it in at its boundary and hands
//! the finished part back to the worker to drop.
//!
//! The worker never blocks the render thread: results come back over a channel the render
//! thread only ever `try_recv`s. One worker serves the player's whole life (a request names its
//! run, so a run left for the menu has its late results thrown away). Dropping the
//! [`Preloader`] lets the worker finish the jobs already queued and joins it, so the device is
//! never torn down under it at exit.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, Target};

use crate::registry::EffectEntry;

/// An effect as the registry makes it.
pub type BoxedEffect = Box<dyn Effect<Gpu> + Send>;

/// A part ready to go on screen.
pub struct Ready {
    /// The run and the sequence segment it was made for.
    pub run: u64,
    pub segment: usize,
    pub effect: BoxedEffect,
    pub target: Target,
    /// Make, prepare and the warm-up render, on the worker.
    pub took: Duration,
}

/// What to make ready.
pub struct Request {
    /// The caller's number for the run.
    pub run: u64,
    pub segment: usize,
    pub entry: &'static EffectEntry,
    pub style: Style,
    /// The picture's size.
    pub size: (u32, u32),
    /// The local time it will first show (its warm-up render's).
    pub first: Time,
    /// A target to render into, if it is `size`: the part that left's. A new 4K target costs
    /// the render thread a stalled frame on some drivers (Dozen: 11-17 ms, measured), so the run
    /// passes two targets back and forth instead of making one per part.
    pub spare: Option<Target>,
}

enum Job {
    Make(Box<Request>),
    Drop(Box<dyn Send>),
}

/// Makes `entry` ready on this thread: made, prepared at `size`, a target of that size (the
/// spare when it fits), and one render at `first` (the frame is thrown away; a test checks it
/// changes nothing after).
pub fn make_ready(gpu: &Gpu, request: Request) -> (BoxedEffect, Target) {
    let (w, h) = request.size;
    let framing = Framing::new(w, h);
    let mut effect = (request.entry.make)(request.style);
    effect.prepare(gpu, &framing);
    let target = match request.spare {
        Some(spare) if (spare.width(), spare.height()) == (w, h) => spare,
        _ => Target::new(gpu, w, h, SAMPLES),
    };
    effect.render(gpu, &target, &request.first, &framing);
    // Submit what `prepare` left queued (its uploads would otherwise ride on the render
    // thread's next submit) and wait until the GPU has done it all, so the part arrives with
    // nothing of its own still running.
    gpu.queue.submit([]);
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    (effect, target)
}

/// The worker and its channels.
pub struct Preloader {
    jobs: Option<Sender<Job>>,
    ready: Receiver<Ready>,
    worker: Option<JoinHandle<()>>,
}

impl Preloader {
    pub fn new(gpu: Arc<Gpu>) -> std::io::Result<Preloader> {
        let (jobs, todo) = channel::<Job>();
        let (done, ready) = channel::<Ready>();
        let worker = std::thread::Builder::new()
            .name("srr-preload".into())
            .spawn(move || {
                for job in todo {
                    match job {
                        Job::Make(request) => {
                            let t0 = Instant::now();
                            let (run, segment) = (request.run, request.segment);
                            let (effect, target) = make_ready(&gpu, *request);
                            let ready = Ready {
                                run,
                                segment,
                                effect,
                                target,
                                took: t0.elapsed(),
                            };
                            if done.send(ready).is_err() {
                                return;
                            }
                        }
                        Job::Drop(thing) => drop(thing),
                    }
                }
            })?;
        Ok(Preloader {
            jobs: Some(jobs),
            ready,
            worker: Some(worker),
        })
    }

    fn send(&self, job: Job) {
        // A failed send means the worker has stopped (it panicked); the next `try_take` reports
        // it.
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }

    /// Asks for `request` to be made ready; it comes back through [`Preloader::try_take`].
    pub fn request(&self, request: Request) {
        self.send(Job::Make(Box::new(request)));
    }

    /// A finished part, if one has arrived (never waits), or an error once the worker has died.
    pub fn try_take(&self) -> anyhow::Result<Option<Ready>> {
        match self.ready.try_recv() {
            Ok(ready) => Ok(Some(ready)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => anyhow::bail!("the preload worker stopped"),
        }
    }

    /// Waits up to `timeout` for the next finished part (tests only), so a stuck worker fails a
    /// test instead of hanging it.
    pub fn wait(&self, timeout: Duration) -> Option<Ready> {
        self.ready.recv_timeout(timeout).ok()
    }

    /// Drops `thing` on the worker, after what it was asked before.
    pub fn discard(&self, thing: impl Send + 'static) {
        self.send(Job::Drop(Box::new(thing)));
    }
}

impl Drop for Preloader {
    fn drop(&mut self) {
        // Closing the job channel ends the worker's loop once it has done the jobs already
        // queued; results it still sends are dropped with the receiver.
        self.jobs = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
