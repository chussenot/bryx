#!/usr/bin/env node
// The splash's frames, from the logo's SVG animation, as PNGs a native game
// can play: `node scripts/splash-frames.js <logo.svg> <out dir>`, then
// `cargo run --release --bin pack_splash -- <out dir> assets/splash/bash-games-logo.frames`.
//
// Needs Node and Playwright with its Chromium (`npm i -g playwright`,
// `npx playwright install chromium`). The SVG loads as its own document;
// every CSS animation is paused and seeked to each frame's instant, so the
// frames are exact rather than whatever the clock caught. 1280x720 (the
// SVG's 640x360 at 2x), one frame every 25.4 ms: the gallop's own pose
// period (12 poses in 0.3048 s), so every pose shows once; 4.5 s in all.
const path = require('path');
const { chromium } = require('playwright');

const PERIOD = 0.0254;
const DURATION = 4.5;

(async () => {
  const [svg, out] = process.argv.slice(2);
  if (!svg || !out) {
    console.error('usage: splash-frames.js <logo.svg> <out dir>');
    process.exit(2);
  }
  require('fs').mkdirSync(out, { recursive: true });
  const browser = await chromium.launch();
  const page = await browser.newPage({
    viewport: { width: 640, height: 360 },
    deviceScaleFactor: 2,
    reducedMotion: 'no-preference',
  });
  await page.goto('file://' + path.resolve(svg));
  const count = Math.round(DURATION / PERIOD);
  for (let i = 0; i < count; i++) {
    const ms = i * PERIOD * 1000;
    await page.evaluate((ms) => {
      for (const animation of document.getAnimations()) {
        animation.pause();
        animation.currentTime = ms;
      }
    }, ms);
    await page.screenshot({ path: path.join(out, `f${String(i).padStart(3, '0')}.png`) });
  }
  await browser.close();
  console.log(`${count} frames -> ${out}`);
})();
