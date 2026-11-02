//! Live output: a cpal stream fed from a ring buffer by an audio thread that owns the `Music`.
//! The callback reports how much audio has been heard; `Clock` smooths that into frame time.

use crate::clock::Clock;
use crate::song::{Music, SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, OutputCallbackInfo, SampleFormat, SizedSample, Stream, StreamConfig};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Interleaved stereo samples to keep queued: about 50 ms.
const MIN_TARGET_SAMPLES: usize = (SAMPLE_RATE as usize / 20) * 2;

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
    /// Samples to keep queued: max(50 ms, 2 x the callback's buffer).
    target: AtomicUsize,
    observed: Mutex<Observation>,
}

impl Shared {
    fn new() -> Arc<Shared> {
        Arc::new(Shared {
            ring: Mutex::new(VecDeque::new()),
            wake: Condvar::new(),
            stop: AtomicBool::new(false),
            target: AtomicUsize::new(MIN_TARGET_SAMPLES),
            observed: Mutex::new(Observation::default()),
        })
    }
}

/// The audio thread; dropping it stops and joins it.
struct Pump {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Pump {
    fn spawn(music: Music, shared: &Arc<Shared>) -> std::io::Result<Pump> {
        let s = Arc::clone(shared);
        let thread = std::thread::Builder::new()
            .name("srr-audio".into())
            .spawn(move || audio_thread(music, &s))?;
        Ok(Pump {
            shared: Arc::clone(shared),
            thread: Some(thread),
        })
    }
}

impl Drop for Pump {
    fn drop(&mut self) {
        // Set `stop` under the ring lock, so the audio thread either sees it before blocking
        // or is already waiting when we notify (no lost wakeup).
        {
            let _ring = self.shared.ring.lock().unwrap();
            self.shared.stop.store(true, Ordering::SeqCst);
        }
        self.shared.wake.notify_all();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Audio {
    // Field order matters: the stream drops first, so no callback runs while the pump stops.
    _stream: Stream,
    _pump: Pump,
    shared: Arc<Shared>,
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

    /// Callback observations seen so far (0 when silent); for diagnostics.
    pub fn observations(&self) -> u64 {
        self.audio
            .as_ref()
            .map_or(0, |a| a.shared.observed.lock().unwrap().generation)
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

/// PulseAudio where available (WSLg, PipeWire), else cpal's default host.
fn host() -> cpal::Host {
    #[cfg(target_os = "linux")]
    if let Ok(host) = cpal::host_from_id(cpal::HostId::PulseAudio) {
        return host;
    }
    cpal::default_host()
}

impl Audio {
    fn new(mut music: Music) -> Result<Audio, String> {
        let device = host()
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
        let mut config: StreamConfig = cfg.config();
        // Ask for ~21 ms callbacks; some backends (PulseAudio) default to seconds.
        config.buffer_size = cpal::BufferSize::Fixed(1024);

        let shared = Shared::new();
        // Prime the ring so the first callback has audio.
        *shared.ring.lock().unwrap() = primed_ring(&mut music);

        let make = |config: &StreamConfig| match cfg.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, &shared),
            _ => build::<i16>(&device, config, &shared),
        };
        let stream = make(&config).or_else(|_| {
            config.buffer_size = cpal::BufferSize::Default;
            make(&config)
        })?;
        let pump =
            Pump::spawn(music, &shared).map_err(|e| format!("cannot spawn audio thread: {e}"))?;
        // On failure, dropping `audio` stops and joins the thread.
        let audio = Audio {
            _stream: stream,
            _pump: pump,
            shared,
        };
        audio
            ._stream
            .play()
            .map_err(|e| format!("cannot start stream: {e}"))?;
        Ok(audio)
    }
}

/// The ring's first contents, the samples the first callback plays: the export's opening
/// (drain-then-poll, [`Music::opening`]), so live and `render_wav` start on the same sample.
fn primed_ring(music: &mut Music) -> VecDeque<i16> {
    let mut primed = Vec::new();
    music.opening(&mut primed, MIN_TARGET_SAMPLES);
    primed.into()
}

/// Poll until `ring` holds `target` samples; stops early on `stop` or a silent poll.
/// Callers must not hold the callback's lock while this runs.
fn fill(music: &mut Music, ring: &mut VecDeque<i16>, target: usize, stop: &AtomicBool) {
    let mut buf = Vec::new();
    while ring.len() < target && !stop.load(Ordering::SeqCst) {
        music.poll();
        buf.clear();
        music.drain(&mut buf);
        if buf.is_empty() {
            break;
        }
        ring.extend(buf.iter().copied());
    }
}

fn audio_thread(mut music: Music, shared: &Shared) {
    let mut local = VecDeque::new();
    let mut ring = shared.ring.lock().unwrap();
    loop {
        // Sleep until the callback has drained the ring below target (or we are stopped).
        ring = shared
            .wake
            .wait_while(ring, |r| {
                r.len() >= shared.target.load(Ordering::Relaxed)
                    && !shared.stop.load(Ordering::SeqCst)
            })
            .unwrap();
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        let need = shared.target.load(Ordering::Relaxed) - ring.len();
        drop(ring);
        // Render outside the lock the realtime callback takes.
        local.clear();
        fill(&mut music, &mut local, need, &shared.stop);
        ring = shared.ring.lock().unwrap();
        ring.extend(local.drain(..));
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
    let mut reported = false;
    device
        .build_output_stream(
            *config,
            move |out: &mut [T], info: &OutputCallbackInfo| {
                let entered = Instant::now();
                shared.target.fetch_max(out.len() * 2, Ordering::Relaxed);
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
                shared.wake.notify_one();
                // Audio heard at this instant: everything before this buffer, less the
                // time until this buffer reaches the speaker.
                let ts = info.timestamp();
                let latency = ts.playback.saturating_duration_since(ts.callback);
                let heard = frames_played as f64 / f64::from(SAMPLE_RATE) - latency.as_secs_f64();
                frames_played += (real / 2) as u64;
                generation += 1;
                if let Ok(mut obs) = shared.observed.try_lock() {
                    *obs = Observation {
                        generation,
                        audio_seconds: heard,
                        wall: Some(entered),
                    };
                }
            },
            move |e| {
                if !std::mem::replace(&mut reported, true) {
                    eprintln!("audio: stream error: {e}");
                }
            },
            Some(Duration::from_secs(2)),
        )
        .map_err(|e| format!("cannot build stream: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PLZPART_START, TECHNO_START, render_wav};

    const MUSIC1: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC1.S3M");

    #[test]
    fn silent_live_runs_on_wall_time() {
        let live = Live::silent(10.0);
        assert!(!live.has_audio());
        let a = live.time();
        std::thread::sleep(Duration::from_millis(20));
        assert!(live.time() > a);
    }

    // Live's first samples are the export's: the pre-rolled samples are drained before the first
    // poll (drain-then-poll), so a pre-roll that overflows the ring (TECHNO) loses nothing more.
    #[test]
    fn the_primed_ring_starts_as_the_export() {
        let dir = std::env::temp_dir().join(format!("srr-music-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, start) in [("techno", TECHNO_START), ("plzpart", PLZPART_START)] {
            let primed: Vec<i16> = primed_ring(&mut Music::new(MUSIC1, &start).unwrap()).into();
            assert!(primed.len() >= MIN_TARGET_SAMPLES);
            let path = dir.join(format!("{name}.wav"));
            let seconds = primed.len() as f64 / 2.0 / f64::from(SAMPLE_RATE) + 0.01;
            render_wav(MUSIC1, &start, seconds, &path).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            let wav: Vec<i16> = bytes[44..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&b| i16::from_le_bytes(b))
                .collect();
            assert!(wav.len() >= primed.len());
            assert!(
                primed == wav[..primed.len()],
                "{name}: live priming differs from export"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dropping_the_pump_without_a_stream_returns() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for _ in 0..200 {
                let music = Music::new(MUSIC1, &PLZPART_START).unwrap();
                let shared = Shared::new();
                let pump = Pump::spawn(music, &shared).unwrap();
                drop(pump);
            }
            tx.send(()).unwrap();
        });
        rx.recv_timeout(Duration::from_secs(20))
            .expect("Pump::drop hung");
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
        eprintln!(
            "has_audio = {}, observations = {}, t = {last:.3}",
            live.has_audio(),
            live.observations()
        );
    }
}
