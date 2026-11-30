//! The Bash Games splash: the studio's animated logo, played once before
//! the menu (docs/spec.md, "Splash").
//!
//! The logo is an SVG animation (`assets/splash/bash-games-logo.svg`,
//! unmodified). A native game cannot run its CSS, so a browser exported
//! its frames (`scripts/splash-frames.js`) and `src/bin/pack_splash.rs`
//! packed them into `assets/splash/bash-games-logo.frames`: one frame
//! every [`Pack::period`] (the gallop's own pose period, so every pose
//! shows once), each stored as the PNG of its difference from the frame
//! before, and the last frame whole. Decoding in order rebuilds every
//! frame exactly; consecutive frames differ little, so the pack is a
//! fraction of the frames' own size.
//!
//! This module reads the pack and keeps time. `splash_gpu` puts a frame on
//! the screen, and `main.rs` decides when the splash starts and ends.

use std::io::Cursor;

use image::ImageDecoder;

/// The pack's first bytes, and its version.
const MAGIC: &[u8; 8] = b"BRYXSPL1";

/// How long the splash shows: the logo's four seconds, then its finished
/// picture held a moment.
pub const DURATION: f32 = 4.5;

/// With reduced motion, only the finished picture shows, this long.
pub const REDUCED_DURATION: f32 = 1.5;

/// A pack: the frames' size and rate, each frame's encoded difference from
/// the one before (the first's from black), and the last frame whole.
pub struct Pack<'a> {
    pub width: u32,
    pub height: u32,
    /// Seconds between frames.
    pub period: f32,
    frames: Vec<&'a [u8]>,
    last: &'a [u8],
}

impl<'a> Pack<'a> {
    /// Reads a pack's index; the frames stay encoded in `bytes`.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        let mut reader = Reader { bytes, at: 0 };
        if reader.take(MAGIC.len())? != MAGIC {
            return Err("not a splash pack (bad magic)".into());
        }
        let (width, height, period_us, count) = (
            reader.word()?,
            reader.word()?,
            reader.word()?,
            reader.word()?,
        );
        if width == 0 || height == 0 || period_us == 0 || count == 0 {
            return Err("an empty splash pack".into());
        }
        let mut frames = Vec::with_capacity(count as usize);
        for _ in 0..=count {
            let len = reader.word()? as usize;
            frames.push(reader.take(len)?);
        }
        let last = frames.pop().expect("count + 1 records");
        Ok(Self {
            width,
            height,
            period: period_us as f32 / 1e6,
            frames,
            last,
        })
    }

    /// Frames in the pack.
    pub fn len(&self) -> usize {
        self.frames.len()
    }
}

/// A cursor over a pack's bytes, failing on a pack cut short.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&end| end <= self.bytes.len())
            .ok_or("the splash pack is truncated")?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn word(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }
}

/// Writes a pack from whole RGB frames (`width * height * 3` bytes each,
/// in order), `period` seconds apart: the format [`Pack::parse`] reads.
#[allow(dead_code)] // `src/bin/pack_splash.rs` and the tests write packs
pub fn pack(frames: &[Vec<u8>], width: u32, height: u32, period: f32) -> Result<Vec<u8>, String> {
    let size = (width * height * 3) as usize;
    if frames.is_empty() || frames.iter().any(|f| f.len() != size) {
        return Err(format!("every frame must be {width}x{height} RGB"));
    }
    let png = |rgb: &[u8]| -> Result<Vec<u8>, String> {
        use image::codecs::png::{CompressionType, FilterType, PngEncoder};
        use image::ImageEncoder;
        let mut out = Vec::new();
        PngEncoder::new_with_quality(&mut out, CompressionType::Best, FilterType::Adaptive)
            .write_image(rgb, width, height, image::ExtendedColorType::Rgb8)
            .map_err(|e| e.to_string())?;
        Ok(out)
    };
    let mut out = MAGIC.to_vec();
    let period_us = (period * 1e6).round() as u32;
    for word in [width, height, period_us, frames.len() as u32] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    let mut prev = vec![0u8; size];
    let record = |bytes: Vec<u8>, out: &mut Vec<u8>| {
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&bytes);
    };
    for frame in frames {
        // Wrapping differences: a slow fade is a run of small numbers,
        // which the PNG's filters and deflate compress far better than a
        // whole frame.
        let delta: Vec<u8> = frame
            .iter()
            .zip(&prev)
            .map(|(now, before)| now.wrapping_sub(*before))
            .collect();
        record(png(&delta)?, &mut out);
        prev.clone_from(frame);
    }
    record(png(&prev)?, &mut out);
    Ok(out)
}

/// Rebuilds a pack's frames in order, into an RGBA picture a texture takes.
pub struct Player<'a> {
    pack: Pack<'a>,
    /// The picture as of `decoded` frames applied, RGB.
    rgb: Vec<u8>,
    rgba: Vec<u8>,
    scratch: Vec<u8>,
    /// How many frames `rgb` has applied; 0 is black.
    decoded: usize,
}

impl<'a> Player<'a> {
    pub fn new(pack: Pack<'a>) -> Self {
        let size = (pack.width * pack.height) as usize;
        Self {
            pack,
            rgb: vec![0; size * 3],
            rgba: vec![255; size * 4],
            scratch: vec![0; size * 3],
            decoded: 0,
        }
    }

    pub fn pack(&self) -> &Pack<'a> {
        &self.pack
    }

    /// Frame `index` (clamped to the last), as RGBA. Decodes forward from
    /// the frame shown before; going back starts again from the first.
    pub fn seek(&mut self, index: usize) -> Result<&[u8], String> {
        let index = index.min(self.pack.len() - 1);
        if index < self.decoded.saturating_sub(1) {
            self.rgb.fill(0);
            self.decoded = 0;
        }
        while self.decoded <= index {
            decode_png(
                self.pack.frames[self.decoded],
                &self.pack,
                &mut self.scratch,
            )?;
            for (pixel, delta) in self.rgb.iter_mut().zip(&self.scratch) {
                *pixel = pixel.wrapping_add(*delta);
            }
            self.decoded += 1;
        }
        Ok(self.expand())
    }

    /// The finished picture, as RGBA, without decoding the frames before it.
    pub fn last(&mut self) -> Result<&[u8], String> {
        decode_png(self.pack.last, &self.pack, &mut self.rgb)?;
        self.decoded = self.pack.len();
        Ok(self.expand())
    }

    fn expand(&mut self) -> &[u8] {
        for (rgba, rgb) in self
            .rgba
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(self.rgb.as_chunks::<3>().0)
        {
            rgba[..3].copy_from_slice(rgb);
        }
        &self.rgba
    }
}

/// One encoded frame into `out` (RGB, the pack's size).
fn decode_png(bytes: &[u8], pack: &Pack<'_>, out: &mut [u8]) -> Result<(), String> {
    let decoder =
        image::codecs::png::PngDecoder::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    if decoder.dimensions() != (pack.width, pack.height)
        || decoder.color_type() != image::ColorType::Rgb8
    {
        return Err("a splash frame has the wrong size or color type".into());
    }
    decoder.read_image(out).map_err(|e| e.to_string())
}

/// What the splash shows at a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    /// A frame of the animation.
    Frame(usize),
    /// The finished picture (reduced motion).
    Last,
}

/// The splash's clock: which picture shows `elapsed` seconds in, and when
/// it is over. Pure, so it is tested without a window.
#[derive(Debug, Clone, Copy)]
pub struct Timeline {
    pub frames: usize,
    pub period: f32,
    pub reduced_motion: bool,
}

impl Timeline {
    pub fn picture(&self, elapsed: f32) -> Picture {
        if self.reduced_motion {
            return Picture::Last;
        }
        let index = (elapsed.max(0.0) / self.period) as usize;
        Picture::Frame(index.min(self.frames - 1))
    }

    pub fn over(&self, elapsed: f32) -> bool {
        elapsed
            >= if self.reduced_motion {
                REDUCED_DURATION
            } else {
                DURATION
            }
    }
}

/// A splash under way: the player, its clock, and what is on screen.
pub struct Splash<'a> {
    player: Player<'a>,
    pub timeline: Timeline,
    shown: Option<Picture>,
}

impl<'a> Splash<'a> {
    pub fn new(pack: Pack<'a>, reduced_motion: bool) -> Self {
        let timeline = Timeline {
            frames: pack.len(),
            period: pack.period,
            reduced_motion,
        };
        Self {
            player: Player::new(pack),
            timeline,
            shown: None,
        }
    }

    /// The frames' size, for the texture they are drawn from.
    pub fn size(&self) -> (u32, u32) {
        (self.player.pack().width, self.player.pack().height)
    }

    /// The picture for `elapsed` seconds in, as RGBA, when it differs from
    /// the one returned last; `None` while that one still holds.
    pub fn frame(&mut self, elapsed: f32) -> Result<Option<&[u8]>, String> {
        let picture = self.timeline.picture(elapsed);
        if self.shown == Some(picture) {
            return Ok(None);
        }
        self.shown = Some(picture);
        match picture {
            Picture::Frame(index) => self.player.seek(index).map(Some),
            Picture::Last => self.player.last().map(Some),
        }
    }
}

/// Whether the splash plays: `BRYX_SPLASH=off` (or `0`) skips it, for
/// scripts that drive the game from its first frame.
pub fn enabled() -> bool {
    !std::env::var("BRYX_SPLASH").is_ok_and(|v| v == "off" || v == "0")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three small frames: a fade up, a moving dot, the same again.
    fn frames() -> Vec<Vec<u8>> {
        let (w, h) = (5, 3);
        let mut out = Vec::new();
        for f in 0..3u8 {
            let mut rgb = vec![10 * f; w * h * 3];
            rgb[(f as usize) * 3] = 250;
            out.push(rgb);
        }
        out.push(out[2].clone());
        out
    }

    #[test]
    fn a_pack_rebuilds_every_frame_and_the_last_one_whole() {
        let frames = frames();
        let bytes = pack(&frames, 5, 3, 0.04).unwrap();
        let parsed = Pack::parse(&bytes).unwrap();
        assert_eq!((parsed.width, parsed.height, parsed.len()), (5, 3, 4));
        assert!((parsed.period - 0.04).abs() < 1e-6);
        let mut player = Player::new(parsed);
        let rgb = |rgba: &[u8]| -> Vec<u8> {
            rgba.as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| p[..3].to_vec())
                .collect()
        };
        for (i, frame) in frames.iter().enumerate() {
            let shown = player.seek(i).unwrap();
            assert!(
                shown.as_chunks::<4>().0.iter().all(|p| p[3] == 255),
                "opaque"
            );
            assert_eq!(&rgb(shown), frame, "frame {i}");
        }
        // Back to the start, then the last frame on its own.
        assert_eq!(&rgb(player.seek(0).unwrap()), &frames[0]);
        assert_eq!(&rgb(player.last().unwrap()), frames.last().unwrap());
        assert_eq!(
            &rgb(player.seek(99).unwrap()),
            frames.last().unwrap(),
            "clamped"
        );
    }

    #[test]
    fn a_damaged_pack_is_an_error_never_a_panic() {
        let bytes = pack(&frames(), 5, 3, 0.04).unwrap();
        assert!(Pack::parse(b"not a pack").is_err());
        for cut in [4, 12, 30, bytes.len() - 1] {
            assert!(Pack::parse(&bytes[..cut]).is_err(), "cut at {cut}");
        }
        let mut wrong = bytes.clone();
        wrong[..8].copy_from_slice(b"BRYXSPL9");
        assert!(Pack::parse(&wrong).is_err());
        assert!(pack(&[vec![0; 7]], 5, 3, 0.04).is_err());
    }

    #[test]
    fn the_clock_plays_each_frame_then_holds_the_last() {
        let clock = Timeline {
            frames: 177,
            period: 0.0254,
            reduced_motion: false,
        };
        assert_eq!(clock.picture(0.0), Picture::Frame(0));
        assert_eq!(clock.picture(0.0254 * 10.5), Picture::Frame(10));
        assert_eq!(clock.picture(4.49), Picture::Frame(176));
        assert!(!clock.over(4.49) && clock.over(DURATION));
        let still = Timeline {
            reduced_motion: true,
            ..clock
        };
        assert_eq!(still.picture(0.0), Picture::Last);
        assert!(!still.over(1.4) && still.over(REDUCED_DURATION));
    }

    #[test]
    fn a_picture_is_handed_over_once() {
        let bytes = pack(&frames(), 5, 3, 0.04).unwrap();
        let mut splash = Splash::new(Pack::parse(&bytes).unwrap(), false);
        assert_eq!(splash.size(), (5, 3));
        assert!(splash.frame(0.0).unwrap().is_some());
        assert!(splash.frame(0.01).unwrap().is_none(), "the same frame");
        assert!(splash.frame(0.05).unwrap().is_some(), "the next");
    }

    /// The shipped pack: the logo at 1280x720, every frame, and its deltas
    /// arriving exactly at the finished picture stored whole.
    #[test]
    fn the_shipped_pack_rebuilds_the_finished_logo() {
        let bytes = include_bytes!("../assets/splash/bash-games-logo.frames");
        let pack = Pack::parse(bytes).unwrap();
        assert_eq!((pack.width, pack.height), (1280, 720));
        assert!((pack.period - 0.0254).abs() < 1e-6);
        let frames = pack.len();
        assert!(frames as f32 * pack.period <= DURATION);
        let mut player = Player::new(pack);
        // The screen is off at the start, then comes on.
        let black = |rgba: &[u8]| rgba.as_chunks::<4>().0.iter().all(|p| p[..3] == [0, 0, 0]);
        assert!(black(player.seek(0).unwrap()), "a black first frame");
        assert!(!black(player.seek(1).unwrap()), "then the screen");
        let rebuilt = player.seek(frames - 1).unwrap().to_vec();
        assert_eq!(
            rebuilt,
            player.last().unwrap(),
            "deltas reach the last frame"
        );
    }
}
