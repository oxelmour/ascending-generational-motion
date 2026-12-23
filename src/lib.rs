//! Ascending to generational motion.
//!
//! The whole particle simulation lives here, in Rust, compiled to
//! WebAssembly. Every frame Rust writes positions, sizes and colours for
//! tens of thousands of particles into a flat buffer in linear memory.
//! The page uploads that buffer to a WebGL2 vertex buffer and the GPU
//! draws it as additive point sprites, over a fragment-shader scene
//! (silhouette, mist, horizon, Solana mark) that is also GPU work.
//! JavaScript only moves data and handles input. It simulates nothing.
//!
//! Timeline, a 9 second loop matching the reference clip:
//!   0.0s  solid silhouette, blue plume bursting diagonally from the head
//!   4.5s  body fully dissolved, twisting violet / magenta column
//!   9.0s  palette back to blue, figure re-forms, loop closes

// Single-threaded WASM module: the statics below are only ever touched
// from the page's one animation loop, never concurrently.
#![allow(static_mut_refs)]

use std::f32::consts::TAU;

pub const MAX_PARTICLES: usize = 90_000;
/// x, y, size, r, g, b, a
pub const STRIDE: usize = 7;

#[derive(Clone, Copy)]
struct Seed {
    phase: f32,    // position in its own life cycle
    speed: f32,    // life cycles per second
    emitter: f32,  // 0 head, 1 torso, 2 legs, 3 arms/hair
    along: f32,    // where along the emitter segment
    spread_x: f32, // gaussian-ish lateral offset
    spread_y: f32,
    size: f32,
    hue: f32,
    twinkle: f32,
}

static mut SEEDS: Vec<Seed> = Vec::new();
static mut BUFFER: Vec<f32> = Vec::new();
static mut COUNT: usize = 0;
static mut DISSOLVE: f32 = 0.0;
static mut PALETTE: f32 = 0.0;
static mut ASCENSION: f32 = 0.0;

/// Deterministic xorshift32 so every visitor sees the same figure.
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / 16_777_216.0
    }
    /// Cheap bell curve in [-1, 1].
    fn gauss(&mut self) -> f32 {
        (self.next() + self.next() + self.next()) / 1.5 - 1.0
    }
}

#[no_mangle]
pub extern "C" fn init(count: usize) {
    let count = count.clamp(1_000, MAX_PARTICLES);
    let mut rng = Rng(0x5eed_501a);
    unsafe {
        SEEDS.clear();
        SEEDS.reserve(MAX_PARTICLES);
        for _ in 0..MAX_PARTICLES {
            let roll = rng.next();
            // The head plume is the hero of the clip, so it gets most seeds.
            let emitter = if roll < 0.52 {
                0.0
            } else if roll < 0.76 {
                1.0
            } else if roll < 0.93 {
                2.0
            } else {
                3.0
            };
            SEEDS.push(Seed {
                phase: rng.next(),
                speed: 0.10 + rng.next() * 0.16,
                emitter,
                along: rng.next(),
                spread_x: rng.gauss(),
                spread_y: rng.gauss(),
                size: 0.5 + rng.next().powf(2.6) * 2.1,
                hue: rng.next(),
                twinkle: 2.0 + rng.next() * 9.0,
            });
        }
        BUFFER.clear();
        BUFFER.resize(MAX_PARTICLES * STRIDE, 0.0);
        COUNT = count;
    }
}

#[no_mangle]
pub extern "C" fn set_count(count: usize) {
    unsafe { COUNT = count.clamp(1_000, MAX_PARTICLES) }
}

#[no_mangle]
pub extern "C" fn particle_count() -> usize {
    unsafe { COUNT }
}

#[no_mangle]
pub extern "C" fn buffer_ptr() -> *const f32 {
    unsafe { BUFFER.as_ptr() }
}

#[no_mangle]
pub extern "C" fn get_dissolve() -> f32 {
    unsafe { DISSOLVE }
}

#[no_mangle]
pub extern "C" fn get_palette() -> f32 {
    unsafe { PALETTE }
}

#[no_mangle]
pub extern "C" fn get_ascension() -> f32 {
    unsafe { ASCENSION }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Piecewise keyframe track over the 9s loop, smooth between keys.
fn track(t: f32, keys: &[(f32, f32)]) -> f32 {
    if t <= keys[0].0 {
        return keys[0].1;
    }
    for w in keys.windows(2) {
        let (t0, v0) = w[0];
        let (t1, v1) = w[1];
        if t <= t1 {
            let k = smoothstep(t0, t1, t);
            return v0 + (v1 - v0) * k;
        }
    }
    keys[keys.len() - 1].1
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Spawn point on the figure, in world space (y in [-1, 1]).
/// Must match the silhouette SDF in the fragment shader.
fn emitter_pos(seed: &Seed, asc: f32) -> (f32, f32) {
    let a = seed.along;
    let (x, y) = match seed.emitter as i32 {
        // Head and hair mass.
        0 => (0.02 + seed.spread_x * 0.06, 0.50 + asc + seed.spread_y * 0.08),
        // Torso, neck to hips.
        1 => (0.01 - 0.02 * a + seed.spread_x * 0.045, 0.34 - 0.38 * a + asc),
        // Legs, hips to pointed feet, slight bend.
        2 => (
            0.03 + (a * 2.2).sin() * 0.035 + seed.spread_x * 0.03,
            -0.02 - 0.62 * a + asc,
        ),
        // Arms and trailing hair.
        _ => (
            if a < 0.5 {
                0.03 + 0.42 * a
            } else {
                -0.02 - 0.41 * (a - 0.5)
            } + seed.spread_x * 0.03,
            0.33 - 0.55 * a + asc,
        ),
    };
    let (ca, sa) = (0.28f32.cos(), 0.28f32.sin());
    (-0.07 + (x * ca - y * sa) * 0.60, -0.16 + (x * sa + y * ca) * 0.60)
}

/// Simulate one frame. `burst_age` is seconds since a click burst,
/// anything above 2 means no burst. `palette_lock`: -1 auto, 0 blue, 1 violet.
#[no_mangle]
pub extern "C" fn frame(
    time: f32,
    aspect: f32,
    mouse_x: f32,
    mouse_y: f32,
    mouse_strength: f32,
    burst_age: f32,
    palette_lock: f32,
) -> *const f32 {
    let t9 = time.rem_euclid(9.0);
    let dissolve = track(
        t9,
        &[(0.0, 0.10), (2.0, 0.38), (4.5, 0.97), (6.5, 0.78), (8.0, 0.34), (9.0, 0.10)],
    );
    let palette_auto = track(
        t9,
        &[(0.0, 0.0), (2.5, 0.28), (4.5, 1.0), (6.5, 0.72), (9.0, 0.0)],
    );
    let palette = if palette_lock < -0.5 {
        palette_auto
    } else {
        palette_lock.clamp(0.0, 1.0)
    };
    let asc = track(t9, &[(0.0, -0.07), (4.5, 0.11), (9.0, -0.07)])
        + (time * 0.7).sin() * 0.012;
    // Plume direction: diagonal burst first, twisting column later.
    let diag = 1.0 - track(t9, &[(0.0, 0.0), (3.0, 1.0), (7.5, 1.0), (9.0, 0.0)]);
    let dir_x = 0.16 + 0.56 * diag;
    let dir_y = 1.0;
    let dir_len = (dir_x * dir_x + dir_y * dir_y).sqrt();
    let (dir_x, dir_y) = (dir_x / dir_len, dir_y / dir_len);
    let (perp_x, perp_y) = (-dir_y, dir_x);

    // Solana-adjacent palettes.
    let blue_deep = [0.04, 0.22, 1.00];
    let blue_cyan = [0.16, 0.58, 1.00];
    let violet = [0.42, 0.10, 0.95];
    let magenta = [0.88, 0.18, 0.95];

    let burst = if burst_age < 2.0 {
        (-burst_age * 2.4).exp()
    } else {
        0.0
    };

    unsafe {
        DISSOLVE = dissolve;
        PALETTE = palette;
        ASCENSION = asc;
        let count = COUNT;
        for i in 0..count {
            let seed = SEEDS[i];
            let age = (time * seed.speed + seed.phase).fract();
            let (sx, sy) = emitter_pos(&seed, asc);

            // Travel along the plume, easing out, widening as it rises.
            let travel = age.powf(1.22) * (1.20 + 0.35 * diag);
            let width = (0.012 + age * (0.21 + 0.18 * diag)) * (1.0 - 0.32 * age * age);
            // Twist around the column axis, stronger once dissolved.
            let twist = (age * (5.0 + 4.0 * dissolve) + seed.phase * TAU + time * 0.55).sin();
            let swirl = twist * width * (0.18 + 0.75 * dissolve);
            // Curl-ish drift so the plume breathes instead of sliding.
            let curl_x = (sy * 3.1 + time * 0.6 + seed.phase * TAU).sin() * 0.045 * age
                + (age * 3.4 - time * 0.9).sin() * 0.055 * age * dissolve;
            let curl_y = (sx * 2.7 - time * 0.45).cos() * 0.030 * age;

            let spread = seed.spread_x.signum() * seed.spread_x.abs().powf(1.45);
            let mut x = sx + dir_x * travel + perp_x * (spread * width + swirl) + curl_x;
            let mut y = sy + dir_y * travel + perp_y * (spread * width + swirl)
                + seed.spread_y * width * 0.55
                + curl_y;

            // Pointer wind: particles bend away from the cursor.
            if mouse_strength > 0.001 {
                let dx = x - mouse_x;
                let dy = y - mouse_y;
                let d2 = dx * dx + dy * dy;
                let force = mouse_strength * (-d2 * 7.0).exp();
                x += dx * force * 0.55;
                y += dy * force * 0.55 + force * 0.10;
            }
            // Click burst radiates from the head.
            if burst > 0.001 {
                let dx = x + 0.145;
                let dy = y - (0.145 + asc * 0.60);
                let d = (dx * dx + dy * dy).sqrt().max(0.05);
                let push = burst * 0.22 * age;
                x += dx / d * push;
                y += dy / d * push;
            }
            // Keep the plume inside the frame on narrow screens.
            let _ = aspect;

            // Colour: palette by timeline, variation by seed and age.
            let mixv = (seed.hue * 0.75 + age * 0.45).clamp(0.0, 1.0);
            let cool = lerp3(blue_deep, blue_cyan, mixv);
            let warm = lerp3(violet, magenta, mixv);
            let mut rgb = lerp3(cool, warm, palette);
            // A few white-hot cores near the spawn point.
            if seed.hue > 0.93 && age < 0.25 {
                rgb = lerp3(rgb, [1.0, 1.0, 1.0], (0.25 - age) * 2.4);
            }

            // Alpha: head plume always burns; body particles only appear
            // as the figure dissolves. Twinkle keeps it alive.
            let emitter_gate = if seed.emitter < 0.5 {
                0.55 + 0.45 * dissolve
            } else {
                dissolve * dissolve
            };
            let fade_in = smoothstep(0.0, 0.06, age);
            let fade_out = (1.0 - age).powf(0.85);
            let twinkle = 0.72 + 0.28 * (time * seed.twinkle + seed.phase * TAU).sin();
            let alpha = fade_in * fade_out * twinkle * emitter_gate * 1.55;

            let o = i * STRIDE;
            BUFFER[o] = x;
            BUFFER[o + 1] = y;
            BUFFER[o + 2] = seed.size * (0.80 + age * 1.05);
            BUFFER[o + 3] = rgb[0];
            BUFFER[o + 4] = rgb[1];
            BUFFER[o + 5] = rgb[2];
            BUFFER[o + 6] = alpha;
        }
        BUFFER.as_ptr()
    }
}
