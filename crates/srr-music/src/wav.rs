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
    let frames = (seconds * f64::from(SAMPLE_RATE)).round() as u64;
    let want = frames as usize * usize::from(CHANNELS);
    let mut music = Music::new(module_bytes, start)?;
    let mut samples: Vec<i16> = Vec::with_capacity(want + 4096);
    music.opening(&mut samples, want);
    anyhow::ensure!(
        samples.len() >= want,
        "the song fell silent before {seconds} s"
    );
    samples.truncate(want);
    let mut out = BufWriter::new(File::create(path)?);
    write_header(&mut out)?;
    for s in &samples {
        out.write_all(&s.to_le_bytes())?;
    }
    out.flush()?;
    let mut file = out.into_inner().map_err(|e| e.into_error())?;
    finish(&mut file, frames * u64::from(CHANNELS) * 2)?;
    debug_assert_eq!(file.metadata()?.len(), HEADER_LEN + frames * 4);
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::PLZPART_START;
    use std::path::PathBuf;

    const MUSIC1: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC1.S3M");

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("srr-music-wav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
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
}
