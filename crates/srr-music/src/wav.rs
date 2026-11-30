//! A 16-bit PCM stereo WAV writer and the offline render built on it.

use crate::song::{Music, SAMPLE_RATE, Start};
use anyhow::Result;
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

const CHANNELS: u16 = 2;
const HEADER_LEN: u64 = 44;

/// Write a 44-byte header with zero data length; [`finish`] patches the sizes.
pub fn write_header<W: Write>(w: &mut W) -> std::io::Result<()> {
    let block = CHANNELS * 2;
    w.write_all(b"RIFF")?;
    w.write_all(&0u32.to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&1u16.to_le_bytes())?;
    w.write_all(&CHANNELS.to_le_bytes())?;
    w.write_all(&SAMPLE_RATE.to_le_bytes())?;
    w.write_all(&(SAMPLE_RATE * u32::from(block)).to_le_bytes())?;
    w.write_all(&block.to_le_bytes())?;
    w.write_all(&16u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&0u32.to_le_bytes())
}

/// Patch the RIFF and data sizes for `data_bytes` of sample data, leaving the cursor at the end.
pub fn finish<W: Write + Seek>(w: &mut W, data_bytes: u64) -> std::io::Result<()> {
    let too_big = || std::io::Error::new(std::io::ErrorKind::InvalidInput, "WAV data too large");
    let data_bytes = u32::try_from(data_bytes).map_err(|_| too_big())?;
    let riff = data_bytes.checked_add(36).ok_or_else(too_big)?;
    w.seek(SeekFrom::Start(4))?;
    w.write_all(&riff.to_le_bytes())?;
    w.seek(SeekFrom::Start(40))?;
    w.write_all(&data_bytes.to_le_bytes())?;
    w.seek(SeekFrom::End(0))?;
    Ok(())
}

/// Render `seconds` of the song from `start` to `path`; returns the frames written, exactly
/// `round(seconds * 48000)`. The last poll's excess is trimmed.
pub fn render_wav(module_bytes: &[u8], start: &Start, seconds: f64, path: &Path) -> Result<u64> {
    render_wav_from(module_bytes, start, 0.0, seconds, path)
}

/// [`render_wav`] of the song `skip` seconds after `start` (an export's `--at`): the song is
/// played from `start` and its first `round(skip * 48000)` frames are dropped, so the WAV is
/// that stretch of the whole song's, sample for sample. `skip` 0 is [`render_wav`].
pub fn render_wav_from(
    module_bytes: &[u8],
    start: &Start,
    skip: f64,
    seconds: f64,
    path: &Path,
) -> Result<u64> {
    anyhow::ensure!(skip >= 0.0, "a negative skip ({skip} s)");
    let frames = (seconds * f64::from(SAMPLE_RATE)).round() as u64;
    let skipped = (skip * f64::from(SAMPLE_RATE)).round() as usize * usize::from(CHANNELS);
    let want = frames as usize * usize::from(CHANNELS);
    let mut music = Music::new(module_bytes, start)?;
    let mut samples: Vec<i16> = Vec::with_capacity(skipped + want + 4096);
    music.opening(&mut samples, skipped + want);
    anyhow::ensure!(
        samples.len() >= skipped + want,
        "the song fell silent before {} s",
        skip + seconds
    );
    samples.truncate(skipped + want);
    let samples = &samples[skipped..];
    let mut out = BufWriter::new(File::create(path)?);
    write_header(&mut out)?;
    for s in samples {
        out.write_all(&s.to_le_bytes())?;
    }
    out.flush()?;
    let mut file = out.into_inner().map_err(|e| e.into_error())?;
    finish(&mut file, frames * u64::from(CHANNELS) * 2)?;
    debug_assert_eq!(file.metadata()?.len(), HEADER_LEN + frames * 4);
    Ok(frames)
}

/// One song of a sequence's audio: `frames` stereo frames of the song from `start`, from its own
/// sample 0 (as [`render_wav`] starts it), or with `drop_lead` from the sample after its
/// pre-roll's lead ([`crate::lead_frames`]), its effect tick 0's poll's.
#[derive(Debug, Clone, Copy)]
pub struct Run<'a> {
    pub module: &'a [u8],
    pub start: Start,
    pub frames: u64,
    pub drop_lead: bool,
}

/// The runs back to back as one WAV at `path`; returns the frames written (their sum). Each run
/// is exactly [`render_wav`]'s samples for its length, streamed to disk as they are polled, so
/// memory does not grow with the length.
pub fn render_runs(runs: &[Run<'_>], path: &Path) -> Result<u64> {
    let mut out = BufWriter::new(File::create(path)?);
    write_header(&mut out)?;
    let mut total = 0u64;
    let mut buf: Vec<i16> = Vec::with_capacity(32 * 1024);
    for run in runs {
        let want = run.frames as usize * usize::from(CHANNELS);
        let mut music = Music::new(run.module, &run.start)?;
        if run.drop_lead {
            music.discard_pending();
        }
        let mut written = 0usize;
        // `Music::opening`'s order: what `new` left pending first, then a poll at a time.
        buf.clear();
        music.drain(&mut buf);
        loop {
            let take = buf.len().min(want - written);
            for s in &buf[..take] {
                out.write_all(&s.to_le_bytes())?;
            }
            written += take;
            if written == want {
                break;
            }
            buf.clear();
            music.poll();
            music.drain(&mut buf);
            anyhow::ensure!(
                !buf.is_empty(),
                "the song {} fell silent after {} frames",
                run.start.song,
                written / usize::from(CHANNELS)
            );
        }
        total += run.frames;
    }
    out.flush()?;
    let mut file = out.into_inner().map_err(|e| e.into_error())?;
    finish(&mut file, total * u64::from(CHANNELS) * 2)?;
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::{PLZPART_START, TUNNELI_START};
    use std::path::PathBuf;

    const MUSIC1: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC1.S3M");

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("srr-music-wav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    /// Runs back to back are each run's own [`render_wav`], byte for byte, and a header for the
    /// sum.
    #[test]
    fn render_runs_is_the_runs_own_wavs_back_to_back() {
        let (a, b, both) = (tmp("ra.wav"), tmp("rb.wav"), tmp("rboth.wav"));
        render_wav(MUSIC1, &PLZPART_START, 1.0, &a).unwrap();
        render_wav(MUSIC1, &TUNNELI_START, 0.5, &b).unwrap();
        let runs = [
            Run {
                module: MUSIC1,
                start: PLZPART_START,
                frames: 48_000,
                drop_lead: false,
            },
            Run {
                module: MUSIC1,
                start: TUNNELI_START,
                frames: 24_000,
                drop_lead: false,
            },
        ];
        assert_eq!(render_runs(&runs, &both).unwrap(), 72_000);
        let (a, b, both) = (
            std::fs::read(a).unwrap(),
            std::fs::read(b).unwrap(),
            std::fs::read(both).unwrap(),
        );
        assert_eq!(both.len(), 44 + 72_000 * 4);
        assert_eq!(&both[40..44], &(72_000u32 * 4).to_le_bytes());
        assert_eq!(&both[44..44 + 48_000 * 4], &a[44..]);
        assert_eq!(&both[44 + 48_000 * 4..], &b[44..]);
    }

    /// A run that drops its lead is its own [`render_wav`] after the lead's frames.
    #[test]
    fn a_run_dropping_its_lead_starts_after_it() {
        let lead = crate::lead_frames(MUSIC1, &PLZPART_START).unwrap();
        assert!(lead > 5_000, "{lead}");
        let (whole, run) = (tmp("lead-whole.wav"), tmp("lead-run.wav"));
        render_wav(MUSIC1, &PLZPART_START, 1.5, &whole).unwrap();
        let runs = [Run {
            module: MUSIC1,
            start: PLZPART_START,
            frames: 48_000,
            drop_lead: true,
        }];
        assert_eq!(render_runs(&runs, &run).unwrap(), 48_000);
        let (whole, run) = (std::fs::read(whole).unwrap(), std::fs::read(run).unwrap());
        let at = 44 + lead as usize * 4;
        assert_eq!(&run[44..], &whole[at..at + 48_000 * 4]);
    }

    #[test]
    fn render_wav_is_exact_in_length_and_deterministic() {
        let (a, b) = (tmp("a.wav"), tmp("b.wav"));
        assert_eq!(render_wav(MUSIC1, &PLZPART_START, 2.0, &a).unwrap(), 96_000);
        render_wav(MUSIC1, &PLZPART_START, 2.0, &b).unwrap();
        let bytes = std::fs::read(&a).unwrap();
        assert_eq!(bytes, std::fs::read(&b).unwrap());
        assert_eq!(bytes.len() as u64, 44 + 96_000 * 4);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert!(bytes[44..].iter().any(|&b| b != 0), "data is silent");
        assert_eq!(&bytes[40..44], &(96_000u32 * 4).to_le_bytes());
    }

    /// Pinned before `Start::fade_from` existed: the fade must leave every part but ENDSCRL
    /// byte-identical.
    #[test]
    fn plzpart_wav_is_unchanged_by_the_fade() {
        use sha2::{Digest, Sha256};
        let path = tmp("pin.wav");
        render_wav(MUSIC1, &PLZPART_START, 5.0, &path).unwrap();
        let digest = Sha256::digest(std::fs::read(&path).unwrap());
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "36c59098841b333e71e3a331a28287d5330210b8672cf7abcba1dd6333886a67"
        );
    }

    /// A skipped start is the same stretch of the song as the whole render's.
    #[test]
    fn render_wav_from_is_the_whole_songs_stretch() {
        let (whole, part) = (tmp("whole.wav"), tmp("part.wav"));
        render_wav(MUSIC1, &PLZPART_START, 3.0, &whole).unwrap();
        assert_eq!(
            render_wav_from(MUSIC1, &PLZPART_START, 1.25, 1.5, &part).unwrap(),
            72_000
        );
        let whole = std::fs::read(&whole).unwrap();
        let part = std::fs::read(&part).unwrap();
        assert_eq!(part.len(), 44 + 72_000 * 4);
        assert_eq!(&part[44..], &whole[44 + 60_000 * 4..][..72_000 * 4]);
        assert!(render_wav_from(MUSIC1, &PLZPART_START, -1.0, 1.0, &tmp("neg.wav")).is_err());
    }
}
