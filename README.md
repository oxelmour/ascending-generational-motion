# ascending to generational motion

A website version of [Luminaries' Solana clip](https://x.com/luminaries/status/2134720328563834971):
a levitating figure dissolving into a plume of light, blue shifting to
violet and back, above the Solana mark. Nine second loop, like the video.

**Live:** https://oxelmour.github.io/ascending-generational-motion/

![The figure at full dissolve, violet plume rising](docs/preview.png)

## How it renders

No video, no canvas 2D, no JavaScript particle loop.

- **Rust → WebAssembly** (`src/lib.rs`, 31 KB, zero dependencies, no
  wasm-bindgen) simulates up to 90,000 particles every frame: emitters on
  the figure's head, torso, legs and arms, plume direction, twist, curl
  drift, colour palette, dissolve and ascension keyframes, pointer wind
  and click bursts. It writes positions, sizes and colours into a flat
  buffer in linear memory.
- **GPU** (WebGL2) draws that buffer as additive point sprites, over a
  fragment-shader scene: the silhouette is a signed-distance field that
  erodes as the figure dissolves, plus horizon mist, stars, vignette and
  the three-bar Solana mark, all in shader code.
- JavaScript only moves data between the two and handles input.

## Controls

- Move the pointer to bend the plume, click or tap to burst it
- Replay, pause (or Space), colour lock (auto / blue / violet)
- Particle slider, 10k to 90k
- Deep-link a moment: `?t=4.5` starts at 4.5s, add `&still` to freeze it

## Build

```sh
rustup target add wasm32-unknown-unknown
./build.sh          # writes pkg/ascension.wasm
python3 -m http.server
```

The compiled `pkg/ascension.wasm` is committed so GitHub Pages can serve
the site as-is.
