//! Live output: a cpal stream fed from a ring buffer by an audio thread that owns the `Music`.
//! The callback reports how much audio has been heard; `Clock` smooths that into frame time.

use crate::clock::Clock;
use crate::song::{Music, SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, OutputCallbackInfo, SampleFormat, SizedSample, Stream, StreamConfig};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Interleaved stereo samples to keep queued: about 50 ms.
const TARGET_SAMPLES: usize = (SAMPLE_RATE as usize / 20) * 2;

/// The latest report from the callback.
#[derive(Clone, Copy, Default)]
struct Observation {
    generation: u64,
    audio_seconds: f64,
    wall: Option<Instant>,
}

struct Shared {
    ring: Mutex<VecDeque<i16>>,
    wake: Condvar,
    stop: AtomicBool,
    observed: Mutex<Observation>,
}

struct Audio {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    _stream: Stream,
}

/// The player's time source: audio-driven when a device accepts 48 kHz stereo, wall-clock
/// otherwise.
pub struct Live {
    audio: Option<Audio>,
    clock: Mutex<(Clock, u64)>,
}

impl Live {
    /// Start music on the default output device. On any failure, print
    /// `audio: <reason>; running silent` to stderr and run on wall time.
    pub fn start(music: Music, duration: f64) -> Live {
        match Audio::new(music) {
            Ok(audio) => Live::with(Some(audio), duration),
            Err(reason) => {
                eprintln!("audio: {reason}; running silent");
                Live::silent(duration)
            }
        }
    }

    /// No audio at all (for `--no-audio`): wall-clock time, no stream, no message.
    pub fn silent(duration: f64) -> Live {
        Live::with(None, duration)
    }

    fn with(audio: Option<Audio>, duration: f64) -> Live {
        Live {
            audio,
            clock: Mutex::new((Clock::new(duration), 0)),
        }
    }

    pub fn has_audio(&self) -> bool {
        self.audio.is_some()
    }

    /// Seconds since the start; monotonic, clamped to `[0, duration]`.
    pub fn time(&self) -> f64 {
        let now = Instant::now();
        let mut guard = self.clock.lock().unwrap();
        let (clock, seen) = &mut *guard;
        if let Some(audio) = &self.audio {
            let obs = *audio.shared.observed.lock().unwrap();
            if obs.generation != *seen {
                *seen = obs.generation;
                if let Some(wall) = obs.wall {
                    clock.observe(obs.audio_seconds.max(0.0), wall);
                }
            }
        }
        clock.now(now)
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.wake.notify_all();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Audio {
    fn new(mut music: Music) -> Result<Audio, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "no output device".to_string())?;
        let ranges = device
            .supported_output_configs()
            .map_err(|e| format!("cannot query output configs: {e}"))?;
        let mut pick = None;
        for r in ranges {
            if r.channels() != 2 {
                continue;
            }
            let format = r.sample_format();
            if format != SampleFormat::F32 && format != SampleFormat::I16 {
                continue;
            }
            let Some(cfg) = r.try_with_sample_rate(SAMPLE_RATE) else {
                continue;
            };
            if pick.is_none() || format == SampleFormat::F32 {
                pick = Some(cfg);
            }
        }
        let cfg = pick.ok_or_else(|| "device has no 48 kHz stereo f32/i16 output".to_string())?;
        let config: StreamConfig = cfg.config();

        let shared = Arc::new(Shared {
            ring: Mutex::new(VecDeque::new()),
            wake: Condvar::new(),
            stop: AtomicBool::new(false),
            observed: Mutex::new(Observation::default()),
        });
        // Prime the ring so the first callback has audio.
        fill(&mut music, &mut shared.ring.lock().unwrap());

        let stream = match cfg.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, &config, &shared),
            _ => build::<i16>(&device, &config, &shared),
        }?;
        let thread = {
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("srr-audio".into())
                .spawn(move || audio_thread(music, &shared))
                .map_err(|e| format!("cannot spawn audio thread: {e}"))?
        };
        let audio = Audio {
            shared,
            thread: Some(thread),
            _stream: stream,
        };
        // On failure, dropping `audio` stops and joins the thread.
        audio
            ._stream
            .play()
            .map_err(|e| format!("cannot start stream: {e}"))?;
        Ok(audio)
    }
}

/// Poll until the ring holds the target. Each poll appends about one tick of audio.
fn fill(music: &mut Music, ring: &mut VecDeque<i16>) {
    let mut buf = Vec::new();
    while ring.len() < TARGET_SAMPLES {
        music.poll();
        buf.clear();
        music.drain(&mut buf);
        ring.extend(buf.iter().copied());
    }
}

fn audio_thread(mut music: Music, shared: &Shared) {
    let mut ring = shared.ring.lock().unwrap();
    loop {
        // Sleep until the callback has drained the ring below target (or we are stopped).
        ring = shared
            .wake
            .wait_while(ring, |r| {
                r.len() >= TARGET_SAMPLES && !shared.stop.load(Ordering::SeqCst)
            })
            .unwrap();
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        fill(&mut music, &mut ring);
    }
}

fn build<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    shared: &Arc<Shared>,
) -> Result<Stream, String>
where
    T: SizedSample + FromSample<i16> + Send + 'static,
{
    let shared = Arc::clone(shared);
    let mut frames_played: u64 = 0;
    let mut generation = 0u64;
    device
        .build_output_stream(
            *config,
            move |out: &mut [T], info: &OutputCallbackInfo| {
                let mut ring = shared.ring.lock().unwrap();
                let mut real = 0usize;
                for sample in out.iter_mut() {
                    *sample = match ring.pop_front() {
                        Some(s) => {
                            real += 1;
                            T::from_sample(s)
                        }
                        None => T::from_sample(0i16),
                    };
                }
                drop(ring);
                // Audio heard at this instant: everything before this buffer, less the
                // time until this buffer reaches the speaker.
                let ts = info.timestamp();
                let latency = ts.playback.saturating_duration_since(ts.callback);
                let heard = frames_played as f64 / f64::from(SAMPLE_RATE) - latency.as_secs_f64();
                frames_played += (real / 2) as u64;
                generation += 1;
                *shared.observed.lock().unwrap() = Observation {
                    generation,
                    audio_seconds: heard,
                    wall: Some(Instant::now()),
                };
                shared.wake.notify_one();
            },
            |e| eprintln!("audio: stream error: {e}"),
            Some(Duration::from_secs(2)),
        )
        .map_err(|e| format!("cannot build stream: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PLZPART_START;

    const MUSIC1: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC1.S3M");

    #[test]
    fn silent_live_runs_on_wall_time() {
        let live = Live::silent(10.0);
        assert!(!live.has_audio());
        let a = live.time();
        std::thread::sleep(Duration::from_millis(20));
        assert!(live.time() > a);
    }

    #[test]
    #[ignore = "plays 2 s of audio on the default device"]
    fn live_plays_two_seconds() {
        let music = Music::new(MUSIC1, &PLZPART_START).unwrap();
        let live = Live::start(music, 2.0);
        let mut last = 0.0;
        while last < 2.0 {
            std::thread::sleep(Duration::from_millis(16));
            let t = live.time();
            assert!(t >= last);
            last = t;
        }
        eprintln!("has_audio = {}", live.has_audio());
    }
}
