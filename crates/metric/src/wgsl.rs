//! The WGSL side of the provider contract (decision D8): a fixed function set
//! (`metric_at`, `geodesic_accel`, `metric_valid`, `metric_in_domain`,
//! `metric_inside_horizon`, mirroring the Rust tier-1 checks)
//! and the `@group(1)` scene parameter layout. The render pipeline is
//! assembled from a metric module and an integrator module at creation time;
//! the milestone-2 compiler emits into this interface.

use bytemuck::{Pod, Zeroable};

use crate::{Analytic, KerrSchildOrientation, TracingDirection};

/// The milestone-1 metric module: Minkowski or Schwarzschild in Cartesian
/// Kerr-Schild coordinates, f32.
pub const METRIC_WGSL: &str = include_str!("../shaders/metric.wgsl");

/// Capacity of the entity array in [`SceneParams`]; equals `MAX_ENTITIES` in
/// the WGSL module.
pub const MAX_ENTITIES: usize = 8;

/// `EntityParams.kind` values.
pub const ENTITY_NONE: u32 = 0;
pub const ENTITY_SCHWARZSCHILD: u32 = 1;

/// One metric source, mirroring WGSL `EntityParams` (64 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct EntityParams {
    pub kind: u32,
    pub _pad: [u32; 3],
    pub p0: [f32; 4],
    pub p1: [f32; 4],
    pub p2: [f32; 4],
}

/// The scene-parameter uniform buffer at `@group(1) @binding(0)`, mirroring
/// WGSL `SceneParams` byte for byte (544 bytes).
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
    pub entities: [EntityParams; MAX_ENTITIES],
}

impl SceneParams {
    /// Packs an analytic metric and the termination settings for an
    /// integrator tracing in `direction`.
    pub fn new(
        metric: &Analytic,
        direction: TracingDirection,
        r_sky: f64,
        capture_delta: f64,
        revision: [u8; 32],
    ) -> Self {
        let mut words = [0u32; 4];
        for (i, w) in words.iter_mut().enumerate() {
            *w = u32::from_le_bytes([
                revision[4 * i],
                revision[4 * i + 1],
                revision[4 * i + 2],
                revision[4 * i + 3],
            ]);
        }
        let mut params = Self {
            revision: words,
            r_sky: r_sky as f32,
            capture_delta: capture_delta as f32,
            ks_sign: KerrSchildOrientation::for_direction(direction).sign() as f32,
            entity_count: 0,
            entities: [EntityParams::default(); MAX_ENTITIES],
        };
        if let Analytic::Schwarzschild { mass } = *metric {
            params.entity_count = 1;
            params.entities[0] = EntityParams {
                kind: ENTITY_SCHWARZSCHILD,
                p0: [mass as f32, 0.0, 0.0, 0.0],
                ..Default::default()
            };
        }
        params
    }
}
