# The opening splash

`bash-games-logo.svg` is the Bash Games logo, the studio's mark, as its
owner supplied it: an animated SVG (640×360) that plays for about 4 s and
then holds still. It is kept here unmodified, as the source of the frames.

`bash-games-logo.frames` is what the game embeds and plays
(`src/splash.rs`, `src/splash_gpu.rs`): the SVG drawn by a browser at
1280×720, one frame every 25.4 ms (the running cat's own pose period)
for 4.5 s. Each frame is stored as the difference from the one before it,
PNG-encoded, plus the last frame whole: 6.4 MB, decoded with the `image`
crate the game already uses. A video format would need a decoder the
dependency budget does not have; plain PNG frames would be about twice
the size.

## Regenerating the frames

After a change to the SVG, export the frames with a headless Chromium
(Playwright), which seeks the SVG's animations to each frame's time, so
the export is deterministic, then pack them:

```bash
node scripts/splash-frames.js assets/splash/bash-games-logo.svg /tmp/splash-frames
cargo run --release --bin pack_splash -- /tmp/splash-frames assets/splash/bash-games-logo.frames
```

`the_shipped_pack_rebuilds_the_finished_logo` (in `src/splash.rs`) checks
the result: 1280×720, the frame period, and every difference adding up to
the finished picture.

## The sting

The splash plays the `logo` cue in whichever soundtrack is on: the studio
score (`logo()` in `audio/compose_studio.py`) and the 8-bit one
(`audio/cues/logo.abc`). Both are timed to the picture (the six stamps
at 1.05 s and every 0.3556 s after, the name drawn on the sixth), so a
change to the animation's timing is a change to both cues.
