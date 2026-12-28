//! The WGSL side of the provider contract (decision D8): a fixed function set
//! (`metric_at`, `geodesic_accel`, `metric_valid`, `metric_in_domain`,
//! `metric_inside_horizon`, mirroring the Rust tier-1 checks)
//! and the `@group(1)` scene parameter layout. The render pipeline is
//! assembled from a metric module and an integrator module at creation time;
//! the milestone-2 compiler emits into this interface.

use bytemuck::{Pod, Zeroable};

use crate::{Analytic, KerrSchildOrientation, TracingDirection};

/// The metric module: Minkowski, Schwarzschild, Kerr (milestone 2), and
/// N-entity warp bubbles on a flat slice, generated at build time by
/// `metric-compiler` from single symbolic definitions.
pub const METRIC_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/metric.wgsl"));

/// The hand-written half of [`METRIC_WGSL`]: provider dispatch, validity,
/// horizon, step-cap and trap-rule helpers, after the charged holes' kernels
/// they dispatch to. `build.rs` appends them to the compiled kernels
/// (`metric_compiler::emit_wgsl_provider_module`).
pub const METRIC_HELPERS_WGSL: &str = concat!(
    include_str!("../shaders/charged_holes.wgsl"),
    "\n",
    include_str!("../shaders/metric.wgsl")
);

/// Capacity of the entity array in [`SceneParams`]; equals `MAX_ENTITIES` in
/// the WGSL module. Smaller than the scene file's cap
/// (`scene::MAX_SCENE_ENTITIES`, 64).
pub const MAX_ENTITIES: usize = 8;

/// Largest accepted sky radius, enforced by the scene validator and the
/// oracle: the f32 integrator's `length(x)` = √(x·x) overflows near 1.8e19,
/// so the sky sphere stays far below that.
pub const MAX_SKY_RADIUS: f64 = 1e16;

/// Smallest accepted black-hole mass and sky radius, enforced by the scene
/// validator and the oracle: the f32 integrator's r·r falls below the
/// smallest normal f32 (about 1.2e-38) for r below about 1e-19, so lengths
/// stay far above that, as the sky sphere stays far below the overflow.
pub const MIN_LENGTH: f64 = 1e-16;

/// `EntityParams.kind` values.
pub const ENTITY_NONE: u32 = 0;
pub const ENTITY_SCHWARZSCHILD: u32 = 1;
pub const ENTITY_WARP_BUBBLE: u32 = 2;
pub const ENTITY_KERR: u32 = 3;
/// An extremally charged hole of the Majumdar–Papapetrou spacetime:
/// `p0` = (x, y, z, mass), `p1.x` = its capture radius.
pub const ENTITY_CHARGED_HOLE: u32 = 4;

/// One metric source, mirroring WGSL `EntityParams` (80 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct EntityParams {
    pub kind: u32,
    pub _pad: [u32; 3],
    pub p0: [f32; 4],
    pub p1: [f32; 4],
    pub p2: [f32; 4],
    pub p3: [f32; 4],
}

/// The scene-parameter uniform buffer at `@group(1) @binding(0)`, mirroring
/// WGSL `SceneParams` byte for byte (688 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct SceneParams {
    /// First 128 bits of the scene revision id (little-endian words).
    pub revision: [u32; 4],
    pub r_sky: f32,
    pub capture_delta: f32,
    /// +1 ingoing, −1 outgoing Kerr-Schild.
    pub ks_sign: f32,
    pub entity_count: u32,
    /// Constant asymptotic background shift (β_∞, 0): zero for stationary
    /// slices, −v ê for a comoving warp bubble or boosted ship frame.
    pub bg_shift: [f32; 4],
    pub entities: [EntityParams; MAX_ENTITIES],
}

impl SceneParams {
    /// Packs an analytic metric and the termination settings for an
    /// integrator tracing in `direction`.
    ///
    /// Panics if the mass, a bubble's radius or wall steepness, or `r_sky`
    /// has no normal f32 value (a cast to zero would render flat space, one
    /// to infinity nothing at all); the scene validator's length bounds
    /// ([`MIN_LENGTH`], [`MAX_SKY_RADIUS`]) keep them far inside the f32
    /// range.
    pub fn new(
        metric: &Analytic,
        direction: TracingDirection,
        r_sky: f64,
        capture_delta: f64,
        revision: [u8; 32],
    ) -> Self {
        assert!(
            (r_sky as f32).is_normal(),
            "r_sky {r_sky} has no normal f32 value"
        );
        let (chunks, _) = revision.as_chunks::<4>();
        let words: [u32; 4] = std::array::from_fn(|i| u32::from_le_bytes(chunks[i]));
        let mut params = Self {
            revision: words,
            r_sky: r_sky as f32,
            capture_delta: capture_delta as f32,
            ks_sign: KerrSchildOrientation::for_direction(direction).sign() as f32,
            entity_count: 0,
            bg_shift: [0.0; 4],
            entities: [EntityParams::default(); MAX_ENTITIES],
        };
        match *metric {
            Analytic::Schwarzschild { mass } => {
                assert!(
                    (mass as f32).is_normal(),
                    "Schwarzschild mass {mass} has no normal f32 value"
                );
                params.entity_count = 1;
                params.entities[0] = EntityParams {
                    kind: ENTITY_SCHWARZSCHILD,
                    p0: [mass as f32, 0.0, 0.0, 0.0],
                    ..Default::default()
                };
            }
            Analytic::Kerr { mass, spin } => {
                assert!(
                    (mass as f32).is_normal() && (spin as f32).is_finite(),
                    "Kerr mass {mass} or spin {spin} has no valid f32 value"
                );
                params.entity_count = 1;
                params.entities[0] = EntityParams {
                    kind: ENTITY_KERR,
                    p0: [mass as f32, spin as f32, 0.0, 0.0],
                    ..Default::default()
                };
            }
            Analytic::FlatSlice(bubbles) => {
                let bg = bubbles.background_shift();
                params.bg_shift = [bg[0] as f32, bg[1] as f32, bg[2] as f32, 0.0];
                params.entity_count = bubbles.len() as u32;
                for (slot, [p0, p1, p2, p3]) in
                    params.entities.iter_mut().zip(bubbles.entity_params())
                {
                    let (radius, sigma) = (p0[3], p1[3]);
                    assert!(
                        (radius as f32).is_normal() && (sigma as f32).is_normal(),
                        "bubble radius {radius} or sigma {sigma} has no normal f32 value"
                    );
                    let f32s = |p: [f64; 4]| p.map(|v| v as f32);
                    *slot = EntityParams {
                        kind: ENTITY_WARP_BUBBLE,
                        p0: f32s(p0),
                        p1: f32s(p1),
                        p2: f32s(p2),
                        p3: f32s(p3),
                        ..Default::default()
                    };
                }
            }
            Analytic::ChargedHoles(holes) => {
                params.entity_count = holes.holes().len() as u32;
                for (i, hole) in holes.holes().iter().enumerate() {
                    let capture = holes.capture_radius(i);
                    assert!(
                        (hole.mass as f32).is_normal() && (capture as f32).is_normal(),
                        "charged hole mass {} or capture radius {capture} has no normal f32 value",
                        hole.mass
                    );
                    let [x, y, z] = hole.position.map(|c| c as f32);
                    params.entities[i] = EntityParams {
                        kind: ENTITY_CHARGED_HOLE,
                        p0: [x, y, z, hole.mass as f32],
                        p1: [capture as f32, 0.0, 0.0, 0.0],
                        ..Default::default()
                    };
                }
            }
            Analytic::Minkowski => {}
        }
        params
    }
}
