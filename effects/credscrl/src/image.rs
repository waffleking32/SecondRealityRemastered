//! The shipped images (spec §2, §4.1): `CRED.EXE` and `ENDSCRL.EXE`, unpacked by
//! `sr_assets::exe::unpack`, and the data both parts' code reads out of them, plus the shipped
//! greetings text `ENDSCROL.TXT`.
//!
//! Adapted from the port (`SecondRealityRust`, `bins/secondreality/src/parts/cred.rs`:
//! `screenin_calls`, `caption_lines`, `image_data` and their offsets; `parts/endscrl.rs`:
//! `image_data` and its offsets). Each read is refused, as the port refuses it, when the image
//! is not this build's: a short image, another `screenin` call count, or a relocation inside
//! any byte range read as data (a relocation there would be a segment word, not data).

use anyhow::{Context, bail, ensure};
use sr_assets::exe::LoadImage;

/// The shipped CRED part, packed (PKLITE).
pub const CRED_EXE: &[u8] = include_bytes!("../../../assets/MAIN/DATA/CRED.EXE");
/// The shipped ENDSCRL part, packed (PKLITE over LZEXE).
pub const ENDSCRL_EXE: &[u8] = include_bytes!("../../../assets/MAIN/DATA/ENDSCRL.EXE");
/// The greetings text ENDSCRL opens as `"endscrol.txt"` (`MAIN/PACKFINA.INC:51`).
pub const ENDSCROL_TXT: &[u8] = include_bytes!("../../../assets/MAIN/DATA/ENDSCROL.TXT");

// ------------------------------------------------------------------ CRED --

/// DGROUP: `mov dx,6752h` at image 0, ×16. The captions are near pointers into it.
const CRED_DGROUP: usize = 0x6752 * 16;
/// `main` (`MAIN.C:36-159`), from its first instruction to `screenin` at `0x1b69`.
const MAIN_AT: usize = 0x190c;
const MAIN_END: usize = 0x1b69;
/// One of `main`'s `screenin(pic, text)` calls: `push ds; push text; push pic_seg; push 0;
/// lcall 0190:0269`. `pic_seg` is relocated; `text` is a DGROUP offset.
const SCREENIN_CALL: [Option<u8>; 15] = [
    Some(0x1e),
    Some(0x68),
    None,
    None,
    Some(0x68),
    None,
    None,
    Some(0x68),
    Some(0x00),
    Some(0x00),
    Some(0x9a),
    Some(0x69),
    Some(0x02),
    Some(0x90),
    Some(0x01),
];
/// Where the call's two words sit, from its first byte.
const SCREENIN_TEXT: usize = 2;
const SCREENIN_PICTURE: usize = 5;
/// `MAIN.C:41-156`'s 21 screens.
pub const SCREEN_COUNT: usize = 21;
/// `char far font[FONAY][1500]` (`MAIN.C:31`): segment `0x29f`.
const CRED_FONT_AT: usize = 0x29f * 16;
/// The raster's stride, and the rows the image links up to the first picture (40, of which
/// the scan reads 32: `strip::CRED_SCAN`).
pub const CRED_FONT_WIDTH: usize = 1500;
pub const CRED_FONT_ROWS: usize = 40;
/// The far pointer `fonaorder` (`MAIN.C:32`; `les bx,[0092h]` at `0x1eed`).
const CRED_FONAORDER_PTR: usize = CRED_DGROUP + 0x92;
/// One `FC FC` blob: a 16-byte header, the palette at 16 and 160 × 100 pixels at 784; also the
/// 0x419-paragraph step between `main`'s 21 picture segments.
pub const PICTURE_BYTES: usize = 784 + 160 * 100;

// --------------------------------------------------------------- ENDSCRL --

/// DGROUP: `mov dx,1c89h` at image 0, ×16.
const ENDSCRL_DGROUP: usize = 0x1c89 * 16;
/// The raster: a far array at segment `0x112e` (`mov dx,112eh` at `0x1423`, `0x16fb`).
const ENDSCRL_FONT_AT: usize = 0x112e * 16;
/// The raster's stride, `mov dx,060eh; imul dx` (`0x140a`, `0x16f3`).
pub const ENDSCRL_FONT_WIDTH: usize = 0x60e;
/// The rows the scan reads and a line draws (`cmp word [bp-4],19h`; `mov bx,19h`).
pub const ENDSCRL_FONT_ROWS: usize = 0x19;
/// The array's own rows: `font[30][1550]` runs from the raster to DGROUP.
const ENDSCRL_FONT_ARRAY_ROWS: usize = 30;
/// `fonaorder`, a far pointer at DGROUP `0x92` (`les bx,[0092h]` at `0x1765`).
const ENDSCRL_FONAORDER_PTR: usize = ENDSCRL_DGROUP + 0x92;
/// `char far text[64000]` (`MAIN.C:52`; `push 018eh; push 0` at `0x16c6`): segment `0x18e`, up
/// to the raster's segment.
const TEXT_AT: usize = 0x18e * 16;
pub const TEXT_BUFFER: usize = ENDSCRL_FONT_AT - TEXT_AT;

/// What CRED's `init` and `main` read out of the image.
#[derive(Clone, Debug)]
pub struct CredImage {
    /// The font raster, all [`CRED_FONT_ROWS`] rows of [`CRED_FONT_WIDTH`]; the routine reads
    /// 32 of them.
    pub font: Vec<u8>,
    /// `fonaorder`, up to its NUL.
    pub order: Vec<u8>,
    /// The 21 `FC FC` picture blobs, [`PICTURE_BYTES`] each, in `main`'s order.
    pub pictures: Vec<Vec<u8>>,
    /// The 21 captions' lines; an empty line draws nothing and still advances `y`.
    pub captions: Vec<Vec<Vec<u8>>>,
}

/// What ENDSCRL's `init` reads out of the image.
#[derive(Clone, Debug)]
pub struct EndscrlImage {
    /// The raster's first [`ENDSCRL_FONT_ROWS`] rows of [`ENDSCRL_FONT_WIDTH`].
    pub raster: Vec<u8>,
    /// `fonaorder`, up to its NUL.
    pub order: Vec<u8>,
    /// The [`TEXT_BUFFER`]-byte `text` array's initial bytes, which the text read overwrites
    /// only in part.
    pub text: Vec<u8>,
}

/// One of `main`'s `screenin` calls, as the image holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ScreenCall {
    /// The call's image offset: its `push ds`.
    at: usize,
    /// `pic`'s segment: the picture is at image `segment * 16`.
    segment: u16,
    /// `text`'s offset in DGROUP.
    text: u16,
}

fn word(bytes: &[u8], at: usize) -> anyhow::Result<usize> {
    match bytes.get(at..at + 2) {
        Some(pair) => Ok(usize::from(u16::from_le_bytes([pair[0], pair[1]]))),
        None => bail!("the image ends before {at:#x}"),
    }
}

/// `fonaorder` through its far pointer at `ptr`, as the image holds it before relocation: the
/// segment word is relative to the image's own origin. Returns the string's range.
fn order_range(bytes: &[u8], ptr: usize) -> anyhow::Result<(usize, usize)> {
    let at = word(bytes, ptr + 2)? * 16 + word(bytes, ptr)?;
    let len = bytes
        .get(at..)
        .and_then(|tail| tail.iter().position(|&byte| byte == 0))
        .with_context(|| format!("fonaorder at {at:#x} has no terminator"))?;
    Ok((at, at + len))
}

/// Refuse a relocation inside any of the ranges read.
fn check_no_relocation(image: &LoadImage, read: &[(usize, usize)]) -> anyhow::Result<()> {
    if let Some(at) = image
        .relocations
        .iter()
        .map(|&at| at as usize)
        .find(|at| read.iter().any(|(from, to)| (*from..*to).contains(at)))
    {
        bail!("a relocation at {at:#x} lies inside the data read");
    }
    Ok(())
}

/// Every match of [`SCREENIN_CALL`] inside `main`, in order.
fn screenin_calls(bytes: &[u8]) -> Vec<ScreenCall> {
    let end = MAIN_END.min(bytes.len());
    (MAIN_AT..end.saturating_sub(SCREENIN_CALL.len() - 1))
        .filter(|&at| {
            SCREENIN_CALL
                .iter()
                .zip(&bytes[at..at + SCREENIN_CALL.len()])
                .all(|(want, byte)| want.is_none_or(|want| want == *byte))
        })
        .map(|at| ScreenCall {
            at,
            segment: u16::from_le_bytes([bytes[at + SCREENIN_PICTURE], bytes[at + 6]]),
            text: u16::from_le_bytes([bytes[at + SCREENIN_TEXT], bytes[at + 3]]),
        })
        .collect()
}

/// The caption at `at`: `MAIN.C:172`'s `while(*(text=prtc(160,y,text)))` draws the first line
/// even when empty and stops at a double NUL.
fn caption_lines(bytes: &[u8], mut at: usize) -> anyhow::Result<Vec<Vec<u8>>> {
    let mut lines = Vec::new();
    loop {
        let tail = bytes.get(at..).unwrap_or_default();
        let len = tail
            .iter()
            .position(|&byte| byte == 0)
            .with_context(|| format!("the caption line at {at:#x} has no NUL"))?;
        lines.push(tail[..len].to_vec());
        at += len + 1;
        match bytes.get(at) {
            Some(0) => return Ok(lines),
            Some(_) => {}
            None => bail!("the caption runs off the image at {at:#x}"),
        }
    }
}

/// Unpack `exe`.
fn unpack(exe: &[u8], name: &str) -> anyhow::Result<LoadImage> {
    sr_assets::exe::unpack(exe)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("unpacking {name}"))
}

/// Read [`CredImage`] out of the embedded `CRED.EXE`.
pub fn cred() -> anyhow::Result<CredImage> {
    cred_from(&unpack(CRED_EXE, "CRED.EXE")?).context("CRED.EXE")
}

/// Read [`EndscrlImage`] out of the embedded `ENDSCRL.EXE`.
pub fn endscrl() -> anyhow::Result<EndscrlImage> {
    endscrl_from(&unpack(ENDSCRL_EXE, "ENDSCRL.EXE")?).context("ENDSCRL.EXE")
}

/// Port `cred.rs` `image_data`.
fn cred_from(image: &LoadImage) -> anyhow::Result<CredImage> {
    let bytes = &image.image;
    ensure!(
        bytes.len() >= MAIN_END,
        "the image is {} bytes; main ends at {MAIN_END:#x}",
        bytes.len()
    );
    let calls = screenin_calls(bytes);
    ensure!(
        calls.len() == SCREEN_COUNT,
        "main has {} screenin calls where this build has {SCREEN_COUNT}",
        calls.len()
    );
    for call in &calls {
        let relocated = |at: usize| image.relocations.contains(&(at as u32));
        ensure!(
            relocated(call.at + SCREENIN_PICTURE) && !relocated(call.at + SCREENIN_TEXT),
            "the screenin call at {:#x} is not relocated as a far pic",
            call.at
        );
    }

    let (order_at, order_end) = order_range(bytes, CRED_FONAORDER_PTR)?;
    let font_end = CRED_FONT_AT + CRED_FONT_ROWS * CRED_FONT_WIDTH;
    let first_picture = calls
        .iter()
        .map(|call| usize::from(call.segment) * 16)
        .min();
    ensure!(
        first_picture == Some(font_end),
        "the raster ends at {font_end:#x}, and the first picture is at {first_picture:x?}"
    );

    let mut read = vec![(CRED_FONT_AT, font_end), (order_at, order_end)];
    let mut pictures = Vec::with_capacity(SCREEN_COUNT);
    let mut captions = Vec::with_capacity(SCREEN_COUNT);
    for call in &calls {
        let at = usize::from(call.segment) * 16;
        let blob = bytes
            .get(at..at + PICTURE_BYTES)
            .with_context(|| format!("the picture at {at:#x} runs off the image"))?;
        pictures.push(blob.to_vec());
        read.push((at, at + PICTURE_BYTES));
        let text = CRED_DGROUP + usize::from(call.text);
        let lines = caption_lines(bytes, text)?;
        let len = lines.iter().map(|line| line.len() + 1).sum::<usize>() + 1;
        read.push((text, text + len));
        captions.push(lines);
    }
    check_no_relocation(image, &read)?;
    Ok(CredImage {
        font: bytes[CRED_FONT_AT..font_end].to_vec(),
        order: bytes[order_at..order_end].to_vec(),
        pictures,
        captions,
    })
}

/// Port `endscrl.rs` `image_data`.
fn endscrl_from(image: &LoadImage) -> anyhow::Result<EndscrlImage> {
    let bytes = &image.image;
    let (order_at, order_end) = order_range(bytes, ENDSCRL_FONAORDER_PTR)?;
    let raster_end = ENDSCRL_FONT_AT + ENDSCRL_FONT_ROWS * ENDSCRL_FONT_WIDTH;
    ensure!(
        bytes.len() >= raster_end
            && ENDSCRL_FONT_AT + ENDSCRL_FONT_ARRAY_ROWS * ENDSCRL_FONT_WIDTH <= ENDSCRL_DGROUP,
        "the image is {} bytes; its raster ends at {raster_end:#x}",
        bytes.len()
    );
    check_no_relocation(image, &[(TEXT_AT, raster_end), (order_at, order_end)])?;
    Ok(EndscrlImage {
        raster: bytes[ENDSCRL_FONT_AT..raster_end].to_vec(),
        order: bytes[order_at..order_end].to_vec(),
        text: bytes[TEXT_AT..TEXT_AT + TEXT_BUFFER].to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Port `cred.rs` tests' `RELEASE_SCREENS`: `main`'s 21 calls' caption lines.
    const RELEASE_SCREENS: [&[&str]; SCREEN_COUNT] = [
        &["GRAPHICS - MARVEL", "MUSIC - SKAVEN", "CODE - WILDFIRE"],
        &[
            "GRAPHICS - MARVEL",
            "MUSIC - SKAVEN",
            "CODE - PSI",
            "OBJECTS - WILDFIRE",
        ],
        &[
            "GRAPHICS - MARVEL",
            "MUSIC - SKAVEN",
            "CODE - WILDFIRE",
            "ANIMATION - TRUG",
        ],
        &["", "GRAPHICS - PIXEL"],
        &["GRAPHICS - PIXEL", "MUSIC - PURPLE MOTION", "CODE - PSI"],
        &["", "MUSIC - PURPLE MOTION", "CODE - TRUG"],
        &["", "MUSIC - PURPLE MOTION", "CODE - PSI"],
        &["", "MUSIC - PURPLE MOTION", "CODE - PSI"],
        &["", "GRAPHICS - PIXEL", "MUSIC - PURPLE MOTION"],
        &[
            "GRAPHICS - PIXEL",
            "MUSIC - PURPLE MOTION",
            "CODE - TRUG",
            "RENDERING - TRUG",
        ],
        &[
            "SKETCH - SKAVEN",
            "GRAPHICS - PIXEL",
            "MUSIC - PURPLE MOTION",
            "CODE - PSI",
        ],
        &[
            "SKETCH - SKAVEN",
            "GRAPHICS - PIXEL",
            "MUSIC - PURPLE MOTION",
            "CODE - PSI",
        ],
        &["", "MUSIC - PURPLE MOTION", "CODE - WILDFIRE"],
        &["", "MUSIC - PURPLE MOTION", "CODE - WILDFIRE"],
        &["", "MUSIC - PURPLE MOTION", "CODE - PSI"],
        &[
            "GRAPHICS - PIXEL",
            "MUSIC - PURPLE MOTION",
            "CODE - TRUG",
            "RENDERING - TRUG",
        ],
        &["", "MUSIC - PURPLE MOTION", "CODE - PSI"],
        &["GRAPHICS - MARVEL", "MUSIC - PURPLE MOTION", "CODE - PSI"],
        &["MUSIC - SKAVEN", "CODE - PSI", "WORLD - TRUG"],
        &["GRAPHICS - PIXEL", "MUSIC - SKAVEN"],
        &["GRAPHICS - PIXEL", "MUSIC - SKAVEN", "CODE - WILDFIRE"],
    ];

    #[test]
    fn the_assets_are_the_ports() {
        // `assets/PROVENANCE.md`'s rows (spec §2).
        assert_eq!(
            (CRED_EXE.len(), hex(CRED_EXE).as_str()),
            (
                148_711,
                "aa6d3d6d977259ada269ccc89e770ba4185840e98852f8bd74e76da0468a586f"
            )
        );
        assert_eq!(
            (ENDSCRL_EXE.len(), hex(ENDSCRL_EXE).as_str()),
            (
                9_965,
                "9fc42d30e5c34c4c943e557482c8a63795e3f95d861770b65d361a6b09c23236"
            )
        );
        assert_eq!(
            (ENDSCROL_TXT.len(), hex(ENDSCROL_TXT).as_str()),
            (
                6_141,
                "11067c5f245a22d6a50ad366f312e562caad6958d1f73147eb667c8f2de37bed"
            )
        );
    }

    #[test]
    fn the_images_are_the_shipped_builds() {
        // Port `cred.rs` tests `the_images_font_and_order_are_where_init_reads_them`,
        // `the_screens_are_mains_twenty_one_calls_read_from_the_image`; `endscrl.rs`
        // `the_image_is_the_build_these_offsets_name`, `the_strip_and_its_order_are_read_from_the_image`,
        // `the_text_is_read_in_text_mode_without_its_carriage_returns`.
        let cred_image = unpack(CRED_EXE, "CRED.EXE").unwrap();
        let endscrl_image = unpack(ENDSCRL_EXE, "ENDSCRL.EXE").unwrap();
        assert_eq!(cred_image.image.len(), 426_384);
        assert_eq!(endscrl_image.image.len(), 135_424);
        assert_eq!(&cred_image.image[..3], &[0xba, 0x52, 0x67], "mov dx,6752h");
        assert_eq!(
            &endscrl_image.image[..3],
            &[0xba, 0x89, 0x1c],
            "mov dx,1c89h"
        );

        let calls = screenin_calls(&cred_image.image);
        assert_eq!(calls.len(), SCREEN_COUNT);
        assert_eq!(
            (calls[0].at, calls[0].segment, calls[0].text),
            (0x193a, 0x1145, 0x0f2)
        );
        assert_eq!(
            (calls[20].at, calls[20].segment, calls[20].text),
            (0x1b56, 0x6339, 0x4a3)
        );
        assert!(calls.windows(2).all(|pair| pair[1].at - pair[0].at == 0x1b));

        let cred = cred().unwrap();
        assert_eq!(cred.font.len(), CRED_FONT_ROWS * CRED_FONT_WIDTH);
        assert_eq!(
            cred.order,
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/?!:,.\"()+-"
        );
        assert_eq!(cred.order.len(), 47);
        assert_eq!((cred.pictures.len(), cred.captions.len()), (21, 21));
        for (number, (call, lines)) in calls.iter().zip(RELEASE_SCREENS).enumerate() {
            let screen = number + 1;
            assert_eq!(usize::from(call.segment), 0x1145 + number * 0x419);
            let lines: Vec<&[u8]> = lines.iter().map(|line| line.as_bytes()).collect();
            assert_eq!(cred.captions[number], lines, "screen {screen}'s caption");
            let blob = &cred.pictures[number];
            assert_eq!(blob.len(), PICTURE_BYTES);
            assert_eq!(PICTURE_BYTES, 0x419 * 16);
            assert_eq!(
                &blob[..10],
                &[0xfc, 0xfc, 0xa0, 0x00, 0x64, 0x00, 0x00, 0x01, 0x31, 0x00],
                "screen {screen}'s header: FC FC, 160x100, 256 colours"
            );
            let at = usize::from(call.segment) * 16;
            assert_eq!(&blob[..], &cred_image.image[at..at + PICTURE_BYTES]);
        }

        let endscrl = endscrl().unwrap();
        assert_eq!(endscrl.raster.len(), 25 * 1550);
        assert_eq!(
            endscrl.order,
            b"ABCDEFGHIJKLMNOPQRSTUVWXabcdefghijklmnopqrstuvwxyz0123456789!?,.:\x8f\x8f()+-*='Z\x84\x94Y/&"
        );
        assert_eq!(endscrl.order.len(), 80);
        assert!(endscrl.raster.iter().all(|v| *v < 4), "2-bit values");
        assert_eq!(endscrl.text.len(), 64_000);
        assert!(endscrl.text.starts_with(b"Testing Testing\0PIXEL SUCKS\0"));
        assert!(ENDSCROL_TXT.starts_with(b"Second Reality\r\n"));
        assert!(ENDSCROL_TXT.ends_with(b"\r\n"));
    }

    #[test]
    fn a_relocation_inside_the_data_is_refused() {
        let mut image = unpack(CRED_EXE, "CRED.EXE").unwrap();
        let inside = (CRED_FONT_AT + 1234) as u32;
        image.relocations.push(inside);
        let error = cred_from(&image).unwrap_err().to_string();
        assert!(error.contains("relocation at 0x2ec2"), "{error}");

        let mut image = unpack(ENDSCRL_EXE, "ENDSCRL.EXE").unwrap();
        image.relocations.push((ENDSCRL_FONT_AT + 7) as u32);
        let error = endscrl_from(&image).unwrap_err().to_string();
        assert!(error.contains("relocation"), "{error}");
        let mut image = unpack(ENDSCRL_EXE, "ENDSCRL.EXE").unwrap();
        image.relocations.push((TEXT_AT + 7) as u32);
        assert!(endscrl_from(&image).is_err(), "inside the text array");
    }

    #[test]
    fn another_build_is_refused() {
        // Port `cred.rs` test `an_image_without_this_builds_calls_is_refused`.
        let mut image = unpack(CRED_EXE, "CRED.EXE").unwrap();
        image.image[0x1b56] = 0x90;
        let error = cred_from(&image).unwrap_err().to_string();
        assert!(error.contains("20 screenin calls"), "{error}");
        let mut image = unpack(CRED_EXE, "CRED.EXE").unwrap();
        image.relocations.retain(|&at| at != 0x193f);
        let error = cred_from(&image).unwrap_err().to_string();
        assert!(error.contains("not relocated"), "{error}");
        // A short image: one that ends inside the last picture (and before DGROUP, which
        // follows it), or before main does.
        let mut image = unpack(CRED_EXE, "CRED.EXE").unwrap();
        assert_eq!(0x6339 * 16 + PICTURE_BYTES, CRED_DGROUP);
        image.image.truncate(CRED_DGROUP - 1);
        let error = cred_from(&image).unwrap_err().to_string();
        assert!(error.contains("the image ends before 0x675b4"), "{error}");
        let mut image = unpack(CRED_EXE, "CRED.EXE").unwrap();
        image.image.truncate(MAIN_END - 1);
        assert!(cred_from(&image).is_err());
        let mut image = unpack(ENDSCRL_EXE, "ENDSCRL.EXE").unwrap();
        image.image.truncate(ENDSCRL_FONT_AT + 100);
        assert!(endscrl_from(&image).is_err());
    }
}
