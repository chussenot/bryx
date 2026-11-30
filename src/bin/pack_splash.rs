//! Packs the splash's exported frames into the file the game embeds.
//!
//! ```text
//! node scripts/splash-frames.js assets/splash/bash-games-logo.svg /tmp/frames
//! cargo run --release --bin pack_splash -- /tmp/frames assets/splash/bash-games-logo.frames
//! ```
//!
//! The frames are `f000.png`, `f001.png`, ... as the export script writes
//! them, one every `PERIOD` seconds. The format is `splash.rs`'s: the game
//! reads it with the same code that writes it here.

#[path = "../splash.rs"]
#[allow(dead_code)] // the game's half (the player, the clock) is unused here
mod splash;

use std::path::PathBuf;

/// The export script's frame period: the gallop's own (12 poses in 0.3048 s).
const PERIOD: f32 = 0.0254;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(dir), Some(out)) = (args.next(), args.next()) else {
        eprintln!("usage: pack_splash <frames dir> <out.frames>");
        std::process::exit(2);
    };
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{dir}: {e}"))
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|ext| ext == "png"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "{dir}: no PNG frames");

    let mut size = None;
    let frames: Vec<Vec<u8>> = paths
        .iter()
        .map(|path| {
            let image = image::open(path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
                .to_rgb8();
            let dims = image.dimensions();
            assert_eq!(
                *size.get_or_insert(dims),
                dims,
                "{}: another size",
                path.display()
            );
            image.into_raw()
        })
        .collect();
    let (width, height) = size.expect("at least one frame");
    let packed = splash::pack(&frames, width, height, PERIOD).expect("pack");
    std::fs::write(&out, &packed).unwrap_or_else(|e| panic!("{out}: {e}"));
    println!(
        "{} frames, {width}x{height}, {:.2} MB -> {out}",
        frames.len(),
        packed.len() as f64 / 1e6
    );
}
