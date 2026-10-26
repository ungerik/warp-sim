//! The Arizona site: a procedural Sonoran-style desert with no geographic
//! claim (`docs/designs/s4-demo.md`, decision D5 C). A gravel flat around
//! the craft, washes and low swells across it, a terraced mesa to the
//! north-east and rocky ranges around the horizon, all from a seed: nothing
//! is downloaded, and the same seed gives the same desert on every machine.
//!
//! The heights fill the same three nested grids as the Papoose site's
//! measured data (10 m, 30 m and 90 m cells), so the march, the blend bands
//! and the walking camera treat both sites alike.
//!
//! ```text
//!   height(x, y) = flat swells and washes            (everywhere, a few m)
//!                + mesa: terraced plateau, cliffs     (2–3.5 km north-east)
//!                + ranges: ridged noise, rising from  (beyond about 3 km)
//!                  the flat towards the horizon
//! ```

use super::terrain::{GridSpec, Layer, Terrain};

/// The grids the site fills: cell size and samples a side, finest first
/// (the Papoose site's, decision R8).
pub const GRIDS: [(f64, u32); 3] = [(10.0, 600), (30.0, 800), (90.0, 890)];

/// The site's ground: three nested grids of `height` from `seed`.
pub fn terrain(seed: u32) -> Terrain {
    let layers = GRIDS
        .iter()
        .map(|&(cell, samples)| {
            let spec = GridSpec {
                asset: String::new(),
                cell,
                samples,
            };
            let mut layer = Layer::centred(&spec, &[], 0.0);
            layer.heights = (0..samples)
                .flat_map(|j| (0..samples).map(move |i| (i, j)))
                .map(|(i, j)| {
                    let x = layer.west + f64::from(i) * cell;
                    let y = layer.north - f64::from(j) * cell;
                    height(seed, x, y) as f32
                })
                .collect();
            layer
        })
        .collect();
    Terrain::new(layers, 0.0)
}

/// The ground's height at (x, y) in metres above the flat's level.
pub fn height(seed: u32, x: f64, y: f64) -> f64 {
    let r = x.hypot(y);
    // The flat: low swells, and washes cut a metre or two into it.
    let swell = 4.0 * (fbm(seed, x / 900.0, y / 900.0, 3) - 0.5);
    let wash = 1.6 * (1.0 - (2.0 * fbm(seed ^ 0x51, x / 260.0, y / 260.0, 2) - 1.0).abs()).powi(6);
    let mut h = swell - wash;
    // The mesa: a plateau 140 m high with three terraces and steep sides.
    let (mx, my) = (x - 1800.0, y - 2300.0);
    let edge = 900.0 + 180.0 * (fbm(seed ^ 0x77, mx / 700.0, my / 700.0, 3) - 0.5);
    let inside = smoothstep(edge + 90.0, edge - 40.0, mx.hypot(my * 1.3));
    if inside > 0.0 {
        let rise = 140.0 * inside;
        // Terraces: steps of 35 m with short slopes between them.
        let step = 35.0;
        let k = (rise / step).floor();
        let f = rise / step - k;
        h += step * (k + smoothstep(0.75, 1.0, f));
    }
    // The ranges: ridged noise, rising from 3 km to the horizon.
    let near = smoothstep(
        2500.0,
        7000.0,
        r + 1500.0 * (fbm(seed ^ 0x33, x / 4000.0, y / 4000.0, 2) - 0.5),
    );
    if near > 0.0 {
        let ridges = ridged(seed ^ 0x99, x / 5500.0, y / 5500.0, 5);
        h += near * (700.0 * ridges * ridges + 60.0 * fbm(seed ^ 0x11, x / 800.0, y / 800.0, 3));
    }
    h
}

fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash(seed: u32, i: i64, j: i64) -> f64 {
    let mut h = seed as u64 ^ 0x9e37_79b9_7f4a_7c15;
    for v in [i as u64, j as u64] {
        h ^= v.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h = (h ^ (h >> 31)).wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 29;
    }
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Value noise in [0, 1] with a smooth fade.
fn noise(seed: u32, x: f64, y: f64) -> f64 {
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (x - i, y - j);
    let (u, v) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (i, j) = (i as i64, j as i64);
    let a = hash(seed, i, j);
    let b = hash(seed, i + 1, j);
    let c = hash(seed, i, j + 1);
    let d = hash(seed, i + 1, j + 1);
    let top = a + (b - a) * u;
    top + (c + (d - c) * u - top) * v
}

/// `octaves` of noise, each twice the frequency and half the amplitude, in
/// [0, 1].
fn fbm(seed: u32, x: f64, y: f64, octaves: u32) -> f64 {
    let (mut sum, mut amplitude, mut norm) = (0.0, 0.5, 0.0);
    let (mut x, mut y) = (x, y);
    for k in 0..octaves {
        sum += amplitude * noise(seed.wrapping_add(k), x, y);
        norm += amplitude;
        // Rotated, so the octaves' grids do not line up.
        (x, y) = (1.6 * x + 1.2 * y + 17.0, -1.2 * x + 1.6 * y + 31.0);
        amplitude *= 0.5;
    }
    sum / norm
}

/// Ridged noise in [0, 1]: sharp crests where the noise crosses its middle.
fn ridged(seed: u32, x: f64, y: f64, octaves: u32) -> f64 {
    let (mut sum, mut amplitude, mut norm) = (0.0, 0.5, 0.0);
    let (mut x, mut y) = (x, y);
    for k in 0..octaves {
        let n = 1.0 - (2.0 * noise(seed.wrapping_add(k), x, y) - 1.0).abs();
        sum += amplitude * n * n;
        norm += amplitude;
        (x, y) = (1.6 * x + 1.2 * y + 17.0, -1.2 * x + 1.6 * y + 31.0);
        amplitude *= 0.5;
    }
    sum / norm
}

#[cfg(test)]
mod tests {
    use super::*;

    // Value: protects=the Arizona desert is the same for a seed on every machine and another for another seed, and it has the shape the scene promises: a flat around the craft, a mesa and ranges beyond it, and grids that agree where they nest; fails_when=the generator reads a clock or a random source, the mesa or the ranges are lost, or a grid samples the field at the wrong place; why_new=the procedural site is new (T20, D5 C); seam=terrain; no_claim=how it looks (the GPU stills)
    #[test]
    fn a_seed_makes_one_desert_with_a_flat_a_mesa_and_ranges() {
        assert_eq!(height(7, 123.4, -56.7), height(7, 123.4, -56.7));
        assert_ne!(height(7, 3000.0, 4000.0), height(8, 3000.0, 4000.0));
        // The flat around the craft stays within a few metres.
        for (x, y) in [(0.0, 0.0), (150.0, -80.0), (-300.0, 200.0)] {
            assert!(
                height(1, x, y).abs() < 4.0,
                "({x}, {y}): {}",
                height(1, x, y)
            );
        }
        // The mesa's top and the ranges stand well above it.
        assert!(height(1, 1800.0, 2300.0) > 120.0);
        let far = (0..36)
            .map(|k| {
                let a = f64::from(k) * 10f64.to_radians();
                height(1, 20_000.0 * a.cos(), 20_000.0 * a.sin())
            })
            .fold(0.0, f64::max);
        assert!(far > 150.0, "the ranges reach {far} m");

        let t = terrain(1);
        assert_eq!(t.layers().len(), 3);
        // Where the grids nest, they sample the same field.
        for (x, y) in [(0.0, 0.0), (90.0, -270.0)] {
            let near = t.layers()[0].bilinear(x, y);
            let mid = t.layers()[1].bilinear(x, y);
            assert!((near - height(1, x, y)).abs() < 0.5 && (mid - near).abs() < 2.0);
        }
    }
}
