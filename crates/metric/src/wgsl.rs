//! The WGSL side of the provider contract (decision D8): a fixed function set
//! (`metric_at`, `geodesic_accel`, `metric_valid`, `metric_in_domain`,
//! `metric_inside_horizon`, mirroring the Rust tier-1 checks)
//! and the `@group(1)` scene parameter layout. The render pipeline is
//! assembled from a metric module and an integrator module at creation time;
//! the milestone-2 compiler emits into this interface.

use bytemuck::{Pod, Zeroable};

use crate::{Analytic, KerrSchildOrientation, TracingDirection, WormholeShape, WormholeSide};

/// The metric module: Minkowski, Schwarzschild, Kerr (milestone 2), and
/// N-entity warp bubbles on a flat slice, generated at build time by
/// `metric-compiler` from single symbolic definitions.
pub const METRIC_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/metric.wgsl"));

/// The line of `shaders/metric.wgsl` that leaves the wormhole out.
const WITHOUT_WORMHOLE: &str = "const WORMHOLE: bool = false;";

/// The metric module of a wormhole scene (Showcase Demo 5): [`METRIC_WGSL`]
/// with its `WORMHOLE` constant set, which switches every other metric off
/// and the wormhole on. A constant rather than a test of the scene
/// parameters, so that neither costs the other's rays anything.
pub fn wormhole_metric_wgsl() -> &'static str {
    static MODULE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        assert_eq!(METRIC_WGSL.matches(WITHOUT_WORMHOLE).count(), 1);
        METRIC_WGSL.replace(WITHOUT_WORMHOLE, "const WORMHOLE: bool = true;")
    });
    &MODULE
}

/// The code of a black bounce's shape in a wormhole's p0.w.
const BLACK_BOUNCE_SHAPE: f32 = 2.0;

/// The metric module of a black bounce ([`crate::BlackBounce`]):
/// [`wormhole_metric_wgsl`] with its `BOUNCE` constant set.
pub fn black_bounce_metric_wgsl() -> &'static str {
    static MODULE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let off = "const BOUNCE: bool = false;";
        assert_eq!(METRIC_WGSL.matches(off).count(), 1);
        wormhole_metric_wgsl().replace(off, "const BOUNCE: bool = true;")
    });
    &MODULE
}

/// The metric module of a wormhole that leads to a black hole:
/// [`wormhole_metric_wgsl`] with the Kerr metric beyond a ball around the far
/// mouth (`FAR_HOLE`). Its scene parameters are
/// [`SceneParams::with_far_hole`]'s.
pub fn wormhole_to_hole_metric_wgsl() -> &'static str {
    static MODULE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let mut module = wormhole_metric_wgsl().to_owned();
        for (off, on) in [
            (
                "const FAR_HOLE: bool = false;",
                "const FAR_HOLE: bool = true;",
            ),
            (
                "const WORMHOLE_SLOT: u32 = 0u;",
                "const WORMHOLE_SLOT: u32 = 1u;",
            ),
        ] {
            assert_eq!(module.matches(off).count(), 1);
            module = module.replace(off, on);
        }
        module
    });
    &MODULE
}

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
pub const ENTITY_WORMHOLE: u32 = 5;
/// The first of the slots that hold a falling lamp's way
/// ([`SceneParams::with_beacon`]).
pub const ENTITY_BEACON: u32 = 6;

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
            Analytic::Wormhole(w) => {
                let (shape, half_length, mass) = match w.shape {
                    WormholeShape::Ellis => (0.0, 0.0, w.throat_radius),
                    WormholeShape::Interstellar {
                        half_length,
                        lensing_mass,
                    } => (1.0, half_length, lensing_mass),
                    // The chart's orientation is ks_sign's.
                    WormholeShape::BlackBounce { mass, .. } => (BLACK_BOUNCE_SHAPE, 0.0, mass),
                };
                assert!(
                    (w.throat_radius as f32).is_normal()
                        && (half_length as f32).is_finite()
                        && (mass as f32).is_normal(),
                    "wormhole {w:?} has no normal f32 value"
                );
                let far = if w.side == WormholeSide::Far {
                    1.0
                } else {
                    0.0
                };
                params.entity_count = 1;
                params.entities[0] = EntityParams {
                    kind: ENTITY_WORMHOLE,
                    p0: [
                        w.throat_radius as f32,
                        half_length as f32,
                        mass as f32,
                        shape,
                    ],
                    p1: [far, 0.0, 0.0, 0.0],
                    ..Default::default()
                };
            }
            Analytic::Minkowski => {}
        }
        params
    }

    /// A wormhole's parameters with the far side's `destination` (a code of
    /// `env_wormhole.wgsl`) and the place of its body, if it has one, in
    /// throat radii.
    pub fn with_destination(mut self, destination: u32, at: [f64; 3]) -> Self {
        let e = &mut self.entities[0];
        debug_assert_eq!(e.kind, ENTITY_WORMHOLE);
        let rho = f64::from(e.p0[0]);
        e.p1[1] = destination as f32;
        e.p2 = [
            (at[0] * rho) as f32,
            (at[1] * rho) as f32,
            (at[2] * rho) as f32,
            0.0,
        ];
        self
    }

    /// Whether these are a black bounce's, which has a module of its own
    /// ([`black_bounce_metric_wgsl`]).
    pub fn is_black_bounce(&self) -> bool {
        self.entities[0].kind == ENTITY_WORMHOLE && self.entities[0].p0[3] == BLACK_BOUNCE_SHAPE
    }

    /// A black bounce's parameters with the way of a lamp falling in, in the
    /// slots behind the wormhole's: the first's p0 = (time of the first
    /// sample, spacing, times it was dropped and came back; all from the
    /// camera's present, like the rays' τ) and p1 = (its
    /// direction from the centre, the radius of its core), then two samples
    /// (l, own time) a vector. `direction` is a unit vector.
    pub fn with_beacon(
        mut self,
        way: &crate::beacon::BeaconWay,
        direction: [f64; 3],
        core: f64,
    ) -> Self {
        debug_assert_eq!(self.entities[0].kind, ENTITY_WORMHOLE);
        let head = [
            [way.start, way.spacing, way.life[0], way.life[1].min(1e30)],
            [direction[0], direction[1], direction[2], core],
        ];
        let vectors = head.into_iter().chain(
            way.samples
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[a, b]| [a[0], a[1], b[0], b[1]]),
        );
        let slots = self.entities[1..].iter_mut().flat_map(|e| {
            e.kind = ENTITY_BEACON;
            [&mut e.p0, &mut e.p1, &mut e.p2, &mut e.p3]
        });
        for (slot, vector) in slots.zip(vectors) {
            *slot = vector.map(|v| v as f32);
        }
        self
    }

    /// [`Self::with_destination`] for [`wormhole_to_hole_metric_wgsl`]: the
    /// hole of `mass` and `spin` (lengths of the scene) becomes entity 0 and
    /// `wormhole` entity 1, with the edge of its ball.
    pub fn with_far_hole(
        mut self,
        wormhole: &crate::Wormhole,
        destination: u32,
        at: [f64; 3],
        mass: f64,
        spin: f64,
    ) -> Self {
        self = self.with_destination(destination, at);
        let (radius, circumference) = wormhole.far_ball();
        self.entities[0].p1[2] = radius as f32;
        self.entities[0].p1[3] = circumference as f32;
        self.entities[1] = self.entities[0];
        self.entities[0] = EntityParams {
            kind: ENTITY_KERR,
            p0: [mass as f32, spin as f32, 0.0, 0.0],
            ..Default::default()
        };
        self.entity_count = 2;
        self
    }
}
