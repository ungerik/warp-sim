//! The renderer's rays, step by step, for the page that shows how a picture
//! is traced (`site/how-it-works.html`).
//!
//! The GPU column reports how many steps a ray took, not where they went; a
//! ray recorded on it (`render::PathRecorder`) tells where, but not which
//! steps were tried and refused, nor the probes of each.
//! [`Tracer`] follows its loop (`crates/render/shaders/integrator.wgsl`,
//! `advance`), rounding the ray's rates to f32 as the GPU does, and keeps
//! every trial: the same Dormand-Prince step and
//! controller ([`geodesic::dopri5`]), the scene's GPU tolerance, the GPU's
//! step caps around a bubble's wall, its leaps across flat space and its
//! re-projection onto the light cone. `geodesic::integrate`, the oracle, is
//! no substitute: around a bubble it takes steps a tenth as long and never
//! leaps. `tests/ray_steps.rs` holds the counts against the GPU's.
//!
//! ```text
//!  flat here? ── yes ──► leap to the bubble's support sphere or the sky (1 step)
//!      │ no
//!      ▼
//!  trial: six probes of the curvature ──► error > 1? ── yes ──► shorter, again
//!      ▲                                      │ no
//!      └── next step's length ◄── accepted ───┘
//! ```
//!
//! No surfaces: a scene's ground, hull and disk are the shader's own.

use geodesic::dopri5::{Controller, State, Tolerances, initial_step, step};
use geodesic::{
    Kind, MAX_STEP_OVER_R, RayState, TerminationClass, constraint_drift, hermite_min,
    reproject_time_component, rhs,
};
use metric::{Analytic, MetricProvider, spatial_norm};
use oracle::Job;
use render::GpuSettings;
use serde::Serialize;

/// The GPU's caps around a bubble's wall, in wall thicknesses
/// (`crates/metric/shaders/metric.wgsl`): a step in the wall shell, and the
/// least cap beside it.
const INTEGRATOR_WALL_CHORD: f64 = 2.5;
const INTEGRATOR_TAIL_CHORD: f64 = 0.5;

/// The GPU's step floor in lengths of the scene's unit, 64 f32 ulps.
const STEP_FLOOR: f64 = metric::flat_slice::GPU_STEP_FLOOR;

/// The momentum change the GPU's re-projection may make around a bubble
/// before it evaluates the end of a step again.
const REPROJECTION_EPSILON: f64 = 1e-6;

/// The most rays an [`Overview`] traces.
pub const MAX_OVERVIEW_PIXELS: u32 = 160 * 90;

/// The most steps of a ray kept: a page draws them all.
const MAX_STEPS: u32 = 4000;

/// One attempted step.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Trial {
    pub accepted: bool,
    /// The error estimate over the tolerance: accepted up to 1. `None` where
    /// a probe was not finite.
    pub error: Option<f32>,
    /// Coordinate time the trial covers.
    pub length: f32,
    /// Where it ends.
    pub end: [f32; 3],
    /// The six points it evaluated the curvature at.
    pub probes: Vec<[f32; 3]>,
}

/// A point of the ray: its start or the end of an accepted step.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Point {
    pub x: [f32; 3],
    /// dx⃗/d|t| there: with it a page draws the cubic between two points that
    /// the renderer tests surfaces on.
    pub v: [f32; 3],
    /// Coordinate time of the step that led here; 0 at the start.
    pub length: f32,
    /// Whether that step was a leap across flat space, without a trial.
    pub leap: bool,
}

/// One ray as traced.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RaySteps {
    /// The diagnostics code ([`TerminationClass::code`]).
    pub class: u32,
    /// The colour of the numbered sky grid where it ends, or its class's.
    pub colour: [u8; 3],
    /// Accepted steps, leaps included.
    pub steps: u32,
    /// Evaluations of the geodesic equation, as the GPU counts them.
    pub rhs: u32,
    pub min_radius: f32,
    pub points: Vec<Point>,
    /// Every trial in order, when asked for.
    pub trials: Vec<Trial>,
}

/// What there is to draw of a scene's spacetime.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Spacetime {
    Flat,
    BlackHole {
        horizon: f64,
        /// The outermost circular photon orbit.
        photon_orbit: f64,
    },
    Bubble {
        centre: [f64; 3],
        radius: f64,
        /// The wall shell |r − R| < `shell`, where steps are shortest.
        shell: f64,
        /// Beyond it spacetime is exactly flat.
        support: f64,
    },
}

/// The camera, in the coordinates the rays are given in.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct View {
    pub position: [f64; 3],
    pub forward: [f64; 3],
    pub right: [f64; 3],
    pub up: [f64; 3],
    pub tan_half_fov: f64,
    pub aspect: f64,
}

/// A small picture of a scene with the rays behind it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Overview {
    pub columns: u32,
    pub rows: u32,
    pub tolerance: f64,
    /// The evaluations one ray may spend in a dispatch.
    pub rhs_budget: u32,
    pub spacetime: Spacetime,
    pub view: View,
    /// Per pixel, row by row.
    pub classes: Vec<u32>,
    pub colours: Vec<[u8; 3]>,
    pub steps: Vec<u32>,
    pub rhs: Vec<u32>,
    pub trials: Vec<u32>,
    pub min_radius: Vec<f32>,
    /// The rays of every `path_every`-th pixel both ways.
    pub paths: Vec<PixelPath>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PixelPath {
    pub column: u32,
    pub row: u32,
    pub points: Vec<Point>,
}

/// A sphere bubble's radii, as the GPU's caps use them.
#[derive(Clone, Copy, Debug)]
struct Bubble {
    centre: [f64; 3],
    radius: f64,
    wall: f64,
    support: f64,
}

/// A scene ready to trace rays of.
pub struct Tracer {
    job: Job,
    settings: GpuSettings,
    bubble: Option<Bubble>,
}

fn dot(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A state as the GPU holds it. Its rounding puts a floor under the error
/// estimate, which keeps a ray from lengthening its first, tiny steps
/// tenfold at a time: in f64 a ray past a black hole takes two steps fewer.
fn as_f32(y: State) -> State {
    y.map(|c| f64::from(c as f32))
}

fn single(v: [f64; 3]) -> [f32; 3] {
    v.map(|c| c as f32)
}

fn spatial(v: &[f64; 4]) -> [f64; 3] {
    [v[1], v[2], v[3]]
}

/// The first time the line d⃗ + m⃗ t meets the sphere of radius `rho` about
/// the origin, from `inside` or outside it; infinity when it never does
/// (`time_to_sphere` in the metric module).
fn time_to_sphere(d: &[f64; 3], m: &[f64; 3], rho: f64, inside: bool) -> f64 {
    let (a, b, c) = (dot(m, m), dot(d, m), dot(d, d) - rho * rho);
    let disc = b * b - a * c;
    if a == 0.0 || (!inside && b >= 0.0) || disc < 0.0 {
        return f64::INFINITY;
    }
    let root = disc.sqrt();
    let t = if inside { root - b } else { -root - b } / a;
    t.max(0.0)
}

impl Bubble {
    fn offset(&self, x: &[f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| x[i] - self.centre[i])
    }

    /// `metric_flat_step`: how far the ray may leap, or `None` where
    /// spacetime is not flat, or the support sphere too near for a leap.
    fn leap(&self, x: &[f64; 3], motion: &[f64; 3]) -> Option<f64> {
        let d = self.offset(x);
        if dot(&d, &d) < self.support * self.support {
            return None;
        }
        let t = time_to_sphere(&d, motion, self.support, false);
        let chord = metric::flat_slice::WALL_CHORD * self.wall;
        (t > chord).then_some(t - 0.5 * chord)
    }

    /// `bubble_integrator_step_cap`, for a sphere.
    fn step_cap(&self, x: &[f64; 3], motion: &[f64; 3]) -> f64 {
        let d = self.offset(x);
        let r = dot(&d, &d).sqrt();
        let speed = dot(motion, motion).sqrt();
        let tail = INTEGRATOR_TAIL_CHORD * self.wall / speed;
        if r >= self.support {
            return time_to_sphere(&d, motion, self.support, false).max(tail);
        }
        let shell = metric::flat_slice::WALL_SHELL * self.wall;
        let (inner, outer) = (self.radius - shell, self.radius + shell);
        if r >= outer {
            let t = time_to_sphere(&d, motion, outer, false);
            t.min((r - outer) / speed).max(tail)
        } else if r <= inner {
            let t = time_to_sphere(&d, motion, inner, true);
            t.min((inner - r) / speed).max(tail)
        } else {
            INTEGRATOR_WALL_CHORD * self.wall / speed
        }
    }
}

impl Tracer {
    /// `tolerance` replaces the one the GPU column takes for the scene's
    /// image size.
    pub fn new(scene_json: &str, tolerance: Option<f64>) -> Result<Self, String> {
        let (scene, revision) =
            scene::parse_with_revision(scene_json).map_err(|e| e.to_string())?;
        if scene.environment().is_some() || scene.voyage().is_some() {
            return Err("only scenes without an environment or a voyage are traced".to_owned());
        }
        let inputs = diff::columns::inputs(&scene);
        let mut settings = diff::tolerance::choose(&diff::columns::geometry(&inputs)).settings();
        if let Some(tolerance) = tolerance {
            if !(1e-7..=1e-1).contains(&tolerance) {
                return Err(format!(
                    "tolerance must be between 1e-7 and 0.1, got {tolerance}"
                ));
            }
            settings.rtol = tolerance;
            settings.atol = tolerance;
            // The page lets a reader loosen the tolerance until the picture
            // breaks: the drift check must not end the ray first.
            settings.null_tolerance = f64::INFINITY;
        }
        let lobes = scene.flat_slice_lobes();
        let bubble = match (&inputs.metric, lobes.as_slice()) {
            (Analytic::FlatSlice(slice), [lobe])
                if lobe.shape == metric::BubbleShape::Sphere
                    && slice.background_shift() == [0.0; 3] =>
            {
                Some(Bubble {
                    centre: lobe.centre,
                    radius: lobe.radius,
                    wall: 1.0 / lobe.sigma,
                    support: slice.support_radius(0),
                })
            }
            (Analytic::FlatSlice(_), _) => {
                return Err("only a single, spherical bubble at rest is traced".to_owned());
            }
            _ => None,
        };
        let job = Job::new(
            inputs.metric,
            inputs.camera,
            inputs.settings,
            *revision.as_bytes(),
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {
            job,
            settings,
            bubble,
        })
    }

    /// The GPU settings the rays are traced with.
    pub fn settings(&self) -> &GpuSettings {
        &self.settings
    }

    pub(crate) fn provider(&self) -> &metric::AnalyticProvider {
        self.job.provider()
    }

    fn spacetime(&self) -> Spacetime {
        match (self.job.metric(), self.bubble) {
            (_, Some(b)) => Spacetime::Bubble {
                centre: b.centre,
                radius: b.radius,
                shell: metric::flat_slice::WALL_SHELL * b.wall,
                support: b.support,
            },
            (Analytic::Schwarzschild { mass }, _) => Spacetime::BlackHole {
                horizon: 2.0 * mass,
                photon_orbit: 3.0 * mass,
            },
            (Analytic::Kerr { mass, spin }, _) => Spacetime::BlackHole {
                horizon: mass + (mass * mass - spin * spin).sqrt(),
                photon_orbit: metric::kerr_outer_photon_orbit_radius(*mass, *spin),
            },
            _ => Spacetime::Flat,
        }
    }

    fn view(&self) -> View {
        let t = self.job.camera_tetrad();
        View {
            position: spatial(&t.position),
            forward: spatial(&t.forward),
            right: spatial(&t.right),
            up: spatial(&t.up),
            tan_half_fov: t.tan_half_fov,
            aspect: t.aspect,
        }
    }

    /// `metric_flat_step`: how far the ray may leap across flat space.
    fn leap(&self, x: &[f64; 3], motion: &[f64; 3]) -> Option<f64> {
        match (self.job.metric(), self.bubble) {
            (Analytic::Minkowski, _) => Some(f64::INFINITY),
            (_, Some(bubble)) => bubble.leap(x, motion),
            _ => None,
        }
    }

    fn step_cap(&self, x: &[f64; 3], motion: &[f64; 3]) -> f64 {
        self.bubble.map_or_else(
            || MAX_STEP_OVER_R * dot(x, x).sqrt().max(self.job.length_unit()),
            |bubble| bubble.step_cap(x, motion),
        )
    }

    /// Traces the ray through normalised device coordinates (`ndc_x`,
    /// `ndc_y`), with every trial when `keep_trials`.
    pub fn ray(&self, ndc_x: f64, ndc_y: f64, keep_trials: bool) -> RaySteps {
        let (ray, _) = self.trace(self.job.ray_at(ndc_x, ndc_y), keep_trials);
        ray
    }

    /// The ray from `start` and how many trials it took.
    fn trace(&self, start: RayState, keep_trials: bool) -> (RaySteps, u32) {
        let metric = self.job.provider();
        let unit = self.job.length_unit();
        let r_sky = self.job.settings().r_sky;
        let capture_delta = self.job.settings().capture_delta;
        let tolerances = Tolerances {
            rtol: self.settings.rtol,
            atol: self.settings.atol,
        };
        let direction = start.k[0].signum();
        let energy: f64 = {
            let g = metric.metric(&start.x);
            (0..4).map(|nu| g[0][nu] * start.k[nu]).sum()
        };
        let position = |y: &State| [y[1], y[2], y[3]];
        let motion = |f: &State| [f[1] * direction, f[2] * direction, f[3] * direction];
        let mut probes: Vec<[f32; 3]> = Vec::with_capacity(6);
        let evaluate = |y: &State, probes: &mut Vec<[f32; 3]>| {
            if keep_trials {
                probes.push(single(position(y)));
            }
            as_f32(rhs(metric, &as_f32(*y)))
        };

        let mut y: State = std::array::from_fn(|i| if i < 4 { start.x[i] } else { start.k[i - 4] });
        // Every metric here is static: the time is only counted.
        y[0] = 0.0;
        let mut out = RaySteps {
            class: TerminationClass::Active.code(),
            colour: [0; 3],
            steps: 0,
            rhs: 0,
            min_radius: spatial_norm(&start.x) as f32,
            points: Vec::new(),
            trials: Vec::new(),
        };
        let mut trials = 0u32;
        let mut f = evaluate(&y, &mut probes);
        // The GPU starts a ray in flat space without an evaluation.
        let mut h = if self.leap(&position(&y), &motion(&f)).is_some() {
            unit
        } else {
            out.rhs = 2;
            let cap = self.step_cap(&position(&y), &motion(&f));
            let mut evaluate = |y: &State| evaluate(y, &mut probes);
            initial_step(&mut evaluate, &y, &f, direction, cap, unit, tolerances).abs()
        };
        out.points.push(Point {
            x: single(position(&y)),
            v: single(motion(&f)),
            length: 0.0,
            leap: false,
        });
        let mut controller = Controller::default();
        let mut trapped = 0.0;
        let class = loop {
            if out.steps >= self.settings.max_steps.min(MAX_STEPS) {
                break TerminationClass::MaxSteps;
            }
            let from = position(&y);
            let r0 = dot(&from, &from).sqrt();
            let outward = |y: &State| y[1] * y[5] + y[2] * y[6] + y[3] * y[7] > 0.0;
            if let Some(clear) = self.leap(&from, &motion(&f)) {
                if r0 >= r_sky && outward(&y) {
                    break TerminationClass::Sky;
                }
                let to_sky = time_to_sphere(&from, &motion(&f), r_sky, true);
                let sky = to_sky <= clear;
                let length = to_sky.min(clear);
                for i in 0..4 {
                    y[i] += length * direction * f[i];
                }
                let to = position(&y);
                let along: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
                let s = (-dot(&from, &along) / dot(&along, &along)).clamp(0.0, 1.0);
                let nearest: [f64; 3] = std::array::from_fn(|i| from[i] + s * along[i]);
                out.min_radius = out.min_radius.min(dot(&nearest, &nearest).sqrt() as f32);
                out.steps += 1;
                out.points.push(Point {
                    x: single(to),
                    v: single(motion(&f)),
                    length: length as f32,
                    leap: true,
                });
                if sky {
                    break TerminationClass::Sky;
                }
                continue;
            }

            let h_try = h.min(self.step_cap(&from, &motion(&f)));
            if h_try <= STEP_FLOOR * unit {
                break TerminationClass::StepUnderflow;
            }
            probes.clear();
            let trial = {
                let mut evaluate = |y: &State| evaluate(y, &mut probes);
                step(&mut evaluate, &y, &f, h_try * direction, tolerances)
            };
            trials += 1;
            out.rhs += 6;
            let (accepted, h_next) = controller.decide(trial.err, h_try * direction);
            h = h_next.abs();
            if keep_trials {
                out.trials.push(Trial {
                    accepted,
                    error: trial.err.is_finite().then_some(trial.err as f32),
                    length: h_try as f32,
                    end: single(position(&trial.y)),
                    probes: probes.clone(),
                });
            }
            if !accepted {
                continue;
            }

            let in_bubble = |y: &State| metric.in_trap_region(&[0.0, y[1], y[2], y[3]]);
            if metric.trap_budget().is_some() && in_bubble(&y) && in_bubble(&trial.y) {
                trapped += h_try;
            }
            let inwards = dot(&from, &motion(&f)) / r0;
            y = trial.y;
            f = trial.dydt;
            out.steps += 1;
            let to = position(&y);
            let r1 = dot(&to, &to).sqrt();
            let outwards = dot(&to, &motion(&f)) / r1;
            // A step that turns comes closest between its ends.
            let nearest = if inwards < 0.0 && outwards > 0.0 {
                hermite_min(r0, r1, inwards, outwards, h_try)
            } else {
                r0.min(r1)
            };
            out.min_radius = out.min_radius.min(nearest as f32);
            out.points.push(Point {
                x: single(position(&y)),
                v: single(motion(&f)),
                length: h_try as f32,
                leap: false,
            });

            // Checks of an accepted state, and back onto the light cone.
            let mut state = RayState {
                x: [y[0], y[1], y[2], y[3]],
                k: [y[4], y[5], y[6], y[7]],
            };
            if !y.iter().all(|c| c.is_finite()) || !metric.valid(&state.x) {
                break TerminationClass::InvalidMetric;
            }
            if constraint_drift(metric, &state, Kind::Null) > self.settings.null_tolerance {
                break TerminationClass::NullDriftExceeded;
            }
            let before = state.k[0];
            if let Some(kt) =
                reproject_time_component(metric, &state.x, &state.k, Kind::Null, direction)
            {
                state.k[0] = kt;
                y[4] = kt;
            }
            if metric.inside_horizon(&state.x, capture_delta) {
                break TerminationClass::Captured;
            }
            if r1 >= r_sky && outward(&y) {
                break TerminationClass::Sky;
            }
            if metric.trap_budget().is_some_and(|budget| trapped > budget)
                || metric.trapped_at_horizon(&state.x, &state.k, energy)
            {
                break TerminationClass::Trapped;
            }
            let moved = (y[4] - before).abs() > REPROJECTION_EPSILON * y[4].abs();
            if self.bubble.is_none() || moved {
                f = evaluate(&y, &mut probes);
                out.rhs += 1;
            }
        };
        out.class = class.code();
        let [r, g, b, _] = match class {
            TerminationClass::Sky => {
                oracle::sky::sky_color(&metric.sky_direction(&[y[4], y[5], y[6], y[7]]))
            }
            class => oracle::sky::class_color(class),
        };
        out.colour = [r, g, b];
        (out, trials)
    }

    /// Traces a `columns` × `rows` picture of the scene, keeping the path of
    /// every `path_every`-th pixel in both directions.
    pub fn overview(&self, columns: u32, rows: u32, path_every: u32) -> Result<Overview, String> {
        if columns == 0 || rows == 0 || path_every == 0 {
            return Err("columns, rows and path_every must be at least 1".to_owned());
        }
        if u64::from(columns) * u64::from(rows) > u64::from(MAX_OVERVIEW_PIXELS) {
            return Err(format!(
                "at most {MAX_OVERVIEW_PIXELS} pixels are traced, got {columns}×{rows}"
            ));
        }
        let mut out = Overview {
            columns,
            rows,
            tolerance: self.settings.rtol,
            rhs_budget: render::DEFAULT_RHS_BUDGET,
            spacetime: self.spacetime(),
            view: self.view(),
            classes: Vec::new(),
            colours: Vec::new(),
            steps: Vec::new(),
            rhs: Vec::new(),
            trials: Vec::new(),
            min_radius: Vec::new(),
            paths: Vec::new(),
        };
        for row in 0..rows {
            for column in 0..columns {
                let ndc_x = 2.0 * (f64::from(column) + 0.5) / f64::from(columns) - 1.0;
                let ndc_y = 1.0 - 2.0 * (f64::from(row) + 0.5) / f64::from(rows);
                let (ray, trials) = self.trace(self.job.ray_at(ndc_x, ndc_y), false);
                out.classes.push(ray.class);
                out.colours.push(ray.colour);
                out.steps.push(ray.steps);
                out.rhs.push(ray.rhs);
                out.trials.push(trials);
                out.min_radius.push(ray.min_radius);
                if column % path_every == path_every / 2 && row % path_every == path_every / 2 {
                    out.paths.push(PixelPath {
                        column,
                        row,
                        points: ray.points,
                    });
                }
            }
        }
        Ok(out)
    }
}
