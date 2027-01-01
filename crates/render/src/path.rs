//! One pixel's ray with every step it took: the line a debug view draws from
//! the side, bent as the light was.
//!
//! ```text
//!  the picture's own job, one pixel, one trial step a dispatch
//!        │ after each dispatch the ray's state (position, direction, steps)
//!        ▼ is copied out
//!  RayPath: the accepted steps ──► RayPath::line, curved between them
//! ```
//!
//! The ray is the graphics card's own, not a second implementation's: the
//! picture's shader traces it, and its state survives a dispatch whole
//! ([`GpuRay`]), so stopping after every step changes no number. That makes
//! the path right in every scene the renderer knows, surfaces included, and
//! needs no shader of its own. The one exception is a voyage seen from outside
//! its bubble: a ray that comes to the wall changes to another form of its
//! equations with the next dispatch, here a step later and in the picture some
//! steps later, and leaves within 1e-5 rad of the picture's.

use geodesic::TerminationClass;

use crate::layout::GpuRay;
use crate::staging::StagingRing;
use crate::{GpuJob, RenderError, Renderer, Session};

/// Dispatch rounds one submission holds, each one trial step: a ray around a
/// black hole takes about forty.
const ROUNDS: u64 = 128;

/// Submissions at once, so that the next is on its way while one is read.
const SUBMISSIONS: usize = 2;

/// The rounds after which a ray is given up: more than twice the steps after
/// which the shader ends it itself ([`crate::GpuSettings::max_steps`], 100 000),
/// for the steps it refuses and the shading after the last one. One that winds
/// through a long wormhole takes about 50 000.
const MAX_ROUNDS: u64 = 1 << 18;

/// The most the drawn line turns between two of its points, in radians.
const MAX_TURN: f64 = 0.035;

/// The most pieces a step is drawn in.
const MAX_PIECES: usize = 48;

/// Below this turn along the whole ray, in radians, it is as good as straight.
const STRAIGHT: f64 = 0.005;

/// Records one pixel's ray, a bounded piece of work each
/// [`PathRecorder::step`], which never waits for the GPU.
pub struct PathRecorder {
    renderer: Renderer,
    session: Session,
    ring: StagingRing,
    rounds: u64,
    /// The scene's wormhole, if it has one ([`RayPath::wormhole`]).
    wormhole: Option<metric::Wormhole>,
    /// The ray at the camera and after each accepted step.
    rays: Vec<GpuRay>,
}

impl PathRecorder {
    /// Starts the ray through the centre of `job`'s pixel (x, y), the one the
    /// picture's first sample traces.
    pub fn new(renderer: &Renderer, job: &GpuJob, pixel: (u32, u32)) -> Result<Self, RenderError> {
        let session = renderer.pixel_session(job, pixel)?;
        let ring = renderer.scoped(|| {
            Ok(StagingRing::new(
                &renderer.device,
                SUBMISSIONS,
                ROUNDS * size_of::<GpuRay>() as u64,
                "warp-sim ray path",
            ))
        })?;
        let wormhole = match job.metric {
            metric::Analytic::Wormhole(w) => Some(w),
            _ => None,
        };
        Ok(Self {
            renderer: renderer.clone(),
            session,
            ring,
            rounds: 0,
            wormhole,
            rays: Vec::new(),
        })
    }

    /// Reads what the GPU has finished and sends the next steps; the path
    /// once the ray has ended.
    pub fn step(&mut self) -> Result<Option<RayPath>, RenderError> {
        self.renderer.poll()?;
        let mut ended = None;
        let rays = &mut self.rays;
        self.ring.collect(|_, bytes| {
            for ray in bytes.as_chunks::<{ size_of::<GpuRay>() }>().0 {
                let ray: GpuRay = bytemuck::pod_read_unaligned(ray);
                if ended.is_some() {
                    break;
                }
                if rays.last().is_none_or(|last| last.steps < ray.steps) {
                    rays.push(ray);
                }
                if ray.class().is_some_and(TerminationClass::is_terminal) {
                    ended = Some(ray);
                }
            }
        })?;
        if let Some(last) = ended {
            return Ok(Some(RayPath {
                rays: std::mem::take(&mut self.rays),
                last,
                wormhole: self.wormhole,
            }));
        }
        if self.rounds >= MAX_ROUNDS {
            return Err(RenderError::Limit(format!(
                "a pixel's ray did not end within {MAX_ROUNDS} dispatches"
            )));
        }
        let renderer = self.renderer.clone();
        renderer.scoped(|| {
            while let Some(slot) = self.ring.acquire() {
                let mut encoder = renderer.encoder();
                for i in 0..ROUNDS {
                    // The first copy is the ray at the camera.
                    if self.rounds > 0 {
                        self.session.encode_round(&mut encoder);
                    }
                    self.rounds += 1;
                    let bytes = size_of::<GpuRay>() as u64;
                    let staging = self.ring.buffer(slot);
                    encoder.copy_buffer_to_buffer(
                        self.session.rays(),
                        0,
                        staging,
                        i * bytes,
                        bytes,
                    );
                }
                let submission = renderer.queue.submit([encoder.finish()]);
                let bytes = ROUNDS * size_of::<GpuRay>() as u64;
                self.ring.submitted(slot, 0, bytes, submission);
            }
            Ok(None)
        })
    }
}

/// A ray and every step it took.
#[derive(Clone, Debug, PartialEq)]
pub struct RayPath {
    /// The ray at the camera, then after each accepted step.
    pub rays: Vec<GpuRay>,
    /// The ray once its pixel was finished: where and how it ended. Its
    /// evaluations are not the picture's where a bent shadow was shaded:
    /// there neighbouring pixels share shadow rays, and this one has none.
    pub last: GpuRay,
    /// The scene's wormhole, if it has one: the line of a ray that goes
    /// through it ends on its throat, and `STATUS_AT_HOLE` coordinates, counted
    /// from the black hole it may lead to, are converted back to its own.
    pub wormhole: Option<metric::Wormhole>,
}

/// A path as a line to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct PathLine {
    /// The points (x, y, z), from the camera to the ray's end.
    pub points: Vec<[f64; 3]>,
    /// The points, by index, at which the ray's steps start and end; the last
    /// one of a line that ends on a wormhole's throat lies within a step.
    pub steps: Vec<usize>,
    /// The point to look at the ray from all sides, by index: what it hit, of
    /// a ray that went through a wormhole where it entered the throat, or, of
    /// one that reached the sky, where it was bent. None for one that reached
    /// the sky all but straight, and where that point is the camera's own,
    /// which cannot turn around itself.
    pub focus: Option<usize>,
}

impl RayPath {
    /// How the ray ended.
    pub fn ending(&self) -> TerminationClass {
        self.last.class().unwrap_or(TerminationClass::Active)
    }

    /// The path as a line: the steps' ends joined by the curve that leaves
    /// and meets them in the ray's own direction (a cubic Hermite spline, the
    /// integrator's own between steps), in as many pieces as its turn needs.
    pub fn line(&self) -> PathLine {
        let place_and_rate = |ray: &GpuRay, dt: f64| -> ([f64; 3], [f64; 3]) {
            let raw_pos: [f64; 3] = std::array::from_fn(|c| f64::from(ray.x[c + 1]));
            // dx/dt · Δt. Through a voyage's bubble the shader keeps fx per
            // length along the ray (STATUS_HAMILTONIAN), elsewhere per time,
            // where its first component is 1: the ratio is dx/dt in both.
            let per = f64::from(ray.fx[0]);
            let scale = if per == 0.0 { 0.0 } else { dt / per };
            let raw_rate: [f64; 3] = std::array::from_fn(|c| f64::from(ray.fx[c + 1]) * scale);
            if ray.at_far_hole()
                && let Some(w) = self.wormhole
            {
                wormhole_place_and_rate(w, raw_pos, raw_rate)
            } else {
                (raw_pos, raw_rate)
            }
        };
        let mut points: Vec<[f64; 3]> = self
            .rays
            .first()
            .map(|r| place_and_rate(r, 0.0).0)
            .into_iter()
            .collect();
        let mut steps = vec![0];
        let mut crossed_chart = false;
        // Each step's turn, and where it happened.
        let (mut turned, mut bent_at) = (0.0, [0.0; 3]);
        for pair in self.rays.windows(2) {
            // Crossing a wormhole's throat moves `x` into the other universe's
            // sheet; stop the drawn line on the throat rather than jumping
            // across sheets. Without a wormhole to invert `at_far_hole`, also
            // stop on a region flip.
            let sheet_flip = pair[1].on_far_side() != pair[0].on_far_side();
            let unmapped_hole_flip =
                self.wormhole.is_none() && pair[1].at_far_hole() != pair[0].at_far_hole();
            if sheet_flip || unmapped_hole_flip {
                crossed_chart = true;
                if sheet_flip && let Some(w) = self.wormhole {
                    let (from, _) = place_and_rate(&pair[0], 0.0);
                    let (beyond, _) = place_and_rate(&pair[1], 0.0);
                    if let Some(entry) = throat_entry(w.throat_radius, from, beyond) {
                        points.push(entry);
                        steps.push(points.len() - 1);
                    }
                }
                break;
            }
            let dt = f64::from(pair[1].x[0]) - f64::from(pair[0].x[0]);
            let (from, leaves) = place_and_rate(&pair[0], dt);
            let (to, meets) = place_and_rate(&pair[1], dt);
            let chord = std::array::from_fn(|c| to[c] - from[c]);
            let turn = angle(&leaves, &chord) + angle(&chord, &meets);
            turned += turn;
            for c in 0..3 {
                bent_at[c] += turn * 0.5 * (from[c] + to[c]);
            }
            let pieces = ((turn / MAX_TURN).ceil() as usize).clamp(1, MAX_PIECES);
            for i in 1..pieces {
                let s = i as f64 / pieces as f64;
                let (s2, s3) = (s * s, s * s * s);
                points.push(std::array::from_fn(|c| {
                    (2.0 * s3 - 3.0 * s2 + 1.0) * from[c]
                        + (s3 - 2.0 * s2 + s) * leaves[c]
                        + (3.0 * s2 - 2.0 * s3) * to[c]
                        + (s3 - s2) * meets[c]
                }));
            }
            points.push(to);
            steps.push(points.len() - 1);
        }
        let focus = if crossed_chart {
            points.len().checked_sub(1)
        } else if self.last.reached_sky() {
            if turned < STRAIGHT {
                None
            } else {
                let centre = bent_at.map(|c| c / turned);
                let off = |p: &[f64; 3]| (0..3).map(|c| (p[c] - centre[c]).powi(2)).sum::<f64>();
                (0..points.len()).min_by(|&a, &b| off(&points[a]).total_cmp(&off(&points[b])))
            }
        } else {
            points.len().checked_sub(1)
        };
        PathLine {
            points,
            steps,
            focus: focus.filter(|&at| at > 0),
        }
    }
}

/// Where a step from `from` meets the throat, the sphere of radius `rho`, when
/// it ends at `beyond` in the other side's coordinates. None where it starts on
/// the throat already.
fn throat_entry(rho: f64, from: [f64; 3], beyond: [f64; 3]) -> Option<[f64; 3]> {
    let dot = |a: &[f64; 3], b: &[f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // An f32 position on the throat lies a rounding error off it.
    if dot(&from, &from).sqrt() - rho <= 1e-6 * rho {
        return None;
    }
    // The step's end in this side's coordinates: as far below the throat as it
    // is beyond it on the other side, whose x axis is mirrored
    // (`metric_change_sheet`, its own inverse).
    let radius = dot(&beyond, &beyond).sqrt();
    let scale = (2.0 * rho - radius) / radius;
    let to = [-beyond[0] * scale, beyond[1] * scale, beyond[2] * scale];
    let along: [f64; 3] = std::array::from_fn(|c| to[c] - from[c]);
    let (a, b) = (dot(&along, &along), dot(&from, &along));
    let c = dot(&from, &from) - rho * rho;
    let s = (-b - (b * b - a * c).max(0.0).sqrt()) / a;
    (s.is_finite() && (0.0..=1.0).contains(&s))
        .then(|| std::array::from_fn(|c| from[c] + s * along[c]))
}

/// Inverse of `Wormhole::flat_place`: converts a position and tangent vector
/// from the far black hole's centred chart (`STATUS_AT_HOLE`) back to the
/// wormhole's far-side coordinates.
fn wormhole_place_and_rate(
    w: metric::Wormhole,
    hole_x: [f64; 3],
    hole_v: [f64; 3],
) -> ([f64; 3], [f64; 3]) {
    let rho = w.throat_radius;
    let at = metric::destination::BLACK_HOLE_AT;
    let p: [f64; 3] = std::array::from_fn(|c| hole_x[c] + at[c] * rho);
    let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
    if r == 0.0 {
        return ([0.0; 3], hole_v);
    }
    let l = if r <= rho {
        0.0
    } else {
        let mut lo = 0.0;
        let mut hi = r + rho;
        while w.circumference_radius(hi) < r {
            hi *= 2.0;
        }
        for _ in 0..64 {
            let mid = 0.5 * (lo + hi);
            if w.circumference_radius(mid) < r {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    };
    let radius = rho + l;
    let n = p.map(|c| c / r);
    let pos = n.map(|c| c * radius);
    let eps = (1e-6 * rho).max(1e-8 * l);
    let l0 = (l - eps).max(0.0);
    let l1 = l + eps;
    let dr_dl = (w.circumference_radius(l1) - w.circumference_radius(l0)) / (l1 - l0);
    let vr = hole_v[0] * n[0] + hole_v[1] * n[1] + hole_v[2] * n[2];
    let radial_scale = if dr_dl > 1e-12 { 1.0 / dr_dl } else { 1.0 };
    let tang_scale = radius / r;
    let rate = std::array::from_fn(|c| {
        let vt = hole_v[c] - vr * n[c];
        vr * radial_scale * n[c] + vt * tang_scale
    });
    (pos, rate)
}

/// The angle between two directions; none where one has no length.
fn angle(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    let dot = |a: &[f64; 3], b: &[f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    dot(&cross, &cross).sqrt().atan2(dot(a, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SessionOptions;
    use crate::present::tests::renderer;

    fn ray(steps: u32, x: [f32; 4], direction: [f32; 3], class: TerminationClass) -> GpuRay {
        let [dx, dy, dz] = direction;
        GpuRay {
            x,
            fx: [1.0, dx, dy, dz],
            steps,
            status: class.code(),
            ..Default::default()
        }
    }

    /// A quarter circle in one step is drawn round, from tangent to tangent;
    /// the turn in the middle of a ray to the sky is where to look at it.
    #[test]
    fn a_line_bends_between_its_steps_and_knows_where() {
        use TerminationClass::{Active, Sky};
        let quarter = std::f32::consts::FRAC_PI_2;
        let rays = vec![
            ray(0, [0.0, 1.0, -50.0, 0.0], [0.0, 1.0, 0.0], Active),
            ray(1, [50.0, 1.0, 0.0, 0.0], [0.0, 1.0, 0.0], Active),
            ray(2, [50.0 + quarter, 0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], Active),
            ray(3, [100.0 + quarter, -50.0, 1.0, 0.0], [-1.0, 0.0, 0.0], Sky),
        ];
        let path = RayPath {
            last: rays[3],
            rays,
            wormhole: None,
        };
        let line = path.line();
        assert_eq!(line.steps[..2], [0, 1], "a straight step is one piece");
        assert_eq!(line.steps[3], line.steps[2] + 1);
        let arc = &line.points[line.steps[1]..=line.steps[2]];
        assert!(arc.len() > 20, "{} points", arc.len());
        for p in arc {
            assert!((p[0].hypot(p[1]) - 1.0).abs() < 0.03, "{p:?}");
        }
        let focus = line.points[line.focus.expect("a bent ray")];
        assert!(focus[0].hypot(focus[1]) < 1.03, "{focus:?}");

        // The same ray with its direction per length along it, backwards in
        // time, as the shader keeps it in a voyage's bubble.
        let per_length = RayPath {
            rays: path
                .rays
                .iter()
                .map(|ray| GpuRay {
                    fx: ray.fx.map(|c| -0.25 * c),
                    ..*ray
                })
                .collect(),
            last: path.last,
            wormhole: None,
        };
        assert_eq!(per_length.line(), line);

        let straight = RayPath {
            rays: path.rays[..2].to_vec(),
            last: ray(1, path.rays[1].x, [0.0, 1.0, 0.0], Sky),
            wormhole: None,
        };
        assert_eq!(straight.line().focus, None);
        let hit = RayPath {
            last: ray(1, path.rays[1].x, [0.0, 1.0, 0.0], TerminationClass::Hull),
            ..straight.clone()
        };
        assert_eq!(hit.line().focus, Some(1), "what the ray hit");
        let mut disk_sky = ray(1, path.rays[1].x, [0.0, 1.0, 0.0], TerminationClass::Disk);
        disk_sky.status |= crate::STATUS_HIT_DISK | crate::STATUS_DISK_SKY;
        assert_eq!(
            RayPath {
                last: disk_sky,
                ..straight
            }
            .line()
            .focus,
            None,
            "an escaping straight DISK ray does not focus on r_sky"
        );

        // A ray crossing a wormhole's throat flips to the far sheet; the line
        // stops on the throat and focuses there.
        let ellis = |side| metric::Wormhole {
            throat_radius: 1.0,
            shape: metric::WormholeShape::Ellis,
            side,
        };
        let mut far = ray(
            2,
            [2.0, -1.2, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            TerminationClass::FarSky,
        );
        far.status |= crate::STATUS_FAR_SIDE;
        let wormhole = RayPath {
            rays: vec![
                ray(0, [0.0, 4.0, 0.0, 0.0], [-1.0, 0.0, 0.0], Active),
                ray(1, [1.0, 1.5, 0.0, 0.0], [-1.0, 0.0, 0.0], Active),
                far,
            ],
            last: far,
            wormhole: Some(ellis(metric::WormholeSide::Near)),
        };
        let through = wormhole.line();
        assert_eq!(through.points[..2], [[4.0, 0.0, 0.0], [1.5, 0.0, 0.0]]);
        assert!((through.points[2][0] - 1.0).abs() < 1e-6, "{through:?}");
        assert_eq!(through.steps, [0, 1, 2]);
        assert_eq!(through.focus, Some(2), "the throat");

        // From a camera in the throat the first step is already through: there
        // is no line, and only the camera itself to turn around.
        let inside = RayPath {
            rays: vec![ray(0, [0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], Active), far],
            ..wormhole
        };
        let nothing = inside.line();
        assert_eq!(nothing.points, vec![[1.0, 0.0, 0.0]]);
        assert_eq!(nothing.focus, None);

        // A camera beyond the wormhole's far_ball in the black hole's chart
        // (`STATUS_AT_HOLE`) maps back into the scene's wormhole coordinates.
        let w = ellis(metric::WormholeSide::Far);
        let cam_w = [-37.0, 0.0, 0.0];
        let flat = w.flat_place(&[0.0, cam_w[0], cam_w[1], cam_w[2]]);
        let at = metric::destination::BLACK_HOLE_AT;
        let hole_start = [
            0.0,
            (flat[0] - at[0]) as f32,
            (flat[1] - at[1]) as f32,
            (flat[2] - at[2]) as f32,
        ];
        let mut r0 = ray(0, hole_start, [-1.0, 0.0, 0.0], Active);
        r0.status |= crate::STATUS_FAR_SIDE | crate::STATUS_AT_HOLE;
        let mut r1 = ray(
            1,
            [10.0, hole_start[1] - 10.0, hole_start[2], hole_start[3]],
            [-1.0, 0.0, 0.0],
            TerminationClass::Captured,
        );
        r1.status |= crate::STATUS_FAR_SIDE | crate::STATUS_AT_HOLE;
        let far_hole = RayPath {
            rays: vec![r0, r1],
            last: r1,
            wormhole: Some(w),
        };
        let mapped = far_hole.line();
        for c in 0..3 {
            assert!(
                (mapped.points[0][c] - cam_w[c]).abs() < 1e-4,
                "axis {c}: {:?} vs {cam_w:?}",
                mapped.points[0]
            );
        }
        assert!(
            mapped.points.last().unwrap()[0] < cam_w[0] - 5.0,
            "moves forward toward the far black hole, got {:?}",
            mapped.points.last()
        );
    }

    /// The recorded ray is the picture's own: it ends in the very state the
    /// picture's ray through that pixel ends in, with a point for each of its
    /// steps, around a black hole, through a bubble, on the ground, and with
    /// a shading that goes on after the ray has met it.
    #[test]
    fn a_recorded_path_is_the_pictures_own_ray() {
        let Some(r) = renderer() else { return };
        let desert = crate::dispatch::tests::flat_desert_job(1);
        let bubble = GpuJob {
            metric: metric::Analytic::FlatSlice(
                metric::FlatSlice::new(&[metric::WarpBubble {
                    centre: [0.0, -15.0, 3.0],
                    radius: 5.0,
                    sigma: 1.0,
                    speed: 0.5,
                    direction: [0.0, 0.0, 1.0],
                    lapse: 1.0,
                    shape: metric::BubbleShape::Sphere,
                }])
                .expect("a valid bubble"),
            ),
            revision: [42; 32],
            ..desert.clone()
        };
        // A ship at twice light's speed, seen from its bubble's centre: space
        // is flat and at rest there, and streams past outside.
        let speed = 2.0;
        let voyage = GpuJob {
            metric: metric::Analytic::FlatSlice(
                metric::FlatSlice::with_background_shift(
                    &[metric::WarpBubble {
                        centre: [0.0; 3],
                        radius: 10.0,
                        sigma: 1.0 / 1.8,
                        speed,
                        direction: [1.0, 0.0, 0.0],
                        lapse: 1.0,
                        shape: metric::BubbleShape::Sphere,
                    }],
                    [-speed, 0.0, 0.0],
                )
                .expect("a valid ship's bubble"),
            ),
            camera: crate::CameraRays {
                position: [0.0; 4],
                u: [1.0, 0.0, 0.0, 0.0],
                forward: [0.0, 1.0, 0.0, 0.0],
                right: [0.0, 0.0, -1.0, 0.0],
                up: [0.0, 0.0, 0.0, 1.0],
                ..desert.camera
            },
            desert: None,
            voyage: Some(crate::Voyage {
                ship_position: [28.75, 0.0, 0.0],
                speed,
                galaxy_position: [72.0, 0.0, 0.0],
                galaxy_radius: 12.5,
                doppler: true,
                hdr: false,
                galaxy: true,
                starfield: true,
                bloom: false,
                auto_exposure: false,
                vignette: false,
                outside: false,
                passing: Default::default(),
                samples: 1,
            }),
            revision: [43; 32],
            ..desert.clone()
        };
        // The ship seen from outside its bubble, slower than light: a picture's
        // ray that comes to the wall from flat space goes on in the same
        // dispatch with one form of the equations and in the next with
        // another (integrator.wgsl, use_ham), so where the dispatches end
        // shows in its last digits.
        let outside = GpuJob {
            metric: metric::Analytic::FlatSlice(
                metric::FlatSlice::with_background_shift(
                    &[metric::WarpBubble {
                        centre: [0.0; 3],
                        radius: 10.0,
                        sigma: 1.0 / 1.8,
                        speed: 0.5,
                        direction: [1.0, 0.0, 0.0],
                        lapse: 1.0,
                        shape: metric::BubbleShape::Sphere,
                    }],
                    [-0.5, 0.0, 0.0],
                )
                .expect("a valid ship's bubble"),
            ),
            camera: crate::CameraRays {
                position: [0.0, -60.0, 0.0, 0.0],
                ..voyage.camera.clone()
            },
            voyage: voyage.voyage.map(|v| crate::Voyage { speed: 0.5, ..v }),
            revision: [44; 32],
            ..voyage.clone()
        };
        for (name, job) in [
            ("hole", crate::job::tests::job()),
            ("desert", desert),
            ("bubble", bubble),
            ("voyage", voyage),
            ("voyage from outside", outside),
        ] {
            let (w, h) = (job.camera.width, job.camera.height);
            let probes = vec![(w / 2, h / 2), (w / 3, h / 4), (0, 0), (w - 1, h - 1)];
            let options = SessionOptions {
                probes: probes.clone(),
                ..Default::default()
            };
            let frame = r.render(&job, options, |_| {}).expect("render");
            for (pixel, whole) in probes.into_iter().zip(frame.probes) {
                let what = format!("{name}, pixel {pixel:?}");
                let mut recorder = PathRecorder::new(&r, &job, pixel).expect("recorder");
                let path = loop {
                    if let Some(path) = recorder.step().expect("step") {
                        break path;
                    }
                    std::thread::yield_now();
                };
                // The shading's part aside: what it cost and its flags.
                let way = |ray: &GpuRay| GpuRay {
                    rhs: 0,
                    status: ray.status & crate::layout::STATUS_CLASS_MASK,
                    ..*ray
                };
                if name == "voyage from outside" {
                    assert_eq!(path.last.class(), whole.class(), "{what}");
                    let along = |ray: &GpuRay| [1, 2, 3].map(|c| f64::from(ray.fx[c]));
                    let off = angle(&along(&path.last), &along(&whole));
                    println!("{what}: {off:.1e} rad beside the picture's ray");
                    assert!(off < 1e-5, "{what}: {off} rad beside the picture's ray");
                } else {
                    assert_eq!(way(&path.last), way(&whole), "{what}: the picture's ray");
                }
                let steps: Vec<u32> = path.rays.iter().map(|ray| ray.steps).collect();
                assert_eq!(steps, (0..=path.last.steps).collect::<Vec<_>>(), "{what}");
                let start = path.rays[0].x;
                assert_eq!(start[0], 0.0, "{what}: time counts from the camera");
                for c in 1..4 {
                    assert_eq!(start[c], job.camera.position[c] as f32, "{what}");
                }
                let line = path.line();
                assert_eq!(line.steps.len(), path.rays.len(), "{what}");
                let end = line.points.last().expect("an end").map(|c| c as f32);
                assert_eq!(end, [1, 2, 3].map(|c| path.last.x[c]), "{what}");
                // Between two steps the line goes from one to the other, and
                // never past them.
                let apart = |a: &[f64; 3], b: &[f64; 3]| {
                    (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f64>().sqrt()
                };
                for step in line.steps.windows(2) {
                    let (from, to) = (&line.points[step[0]], &line.points[step[1]]);
                    let chord = apart(from, to);
                    for p in &line.points[step[0]..=step[1]] {
                        let around = apart(from, p) + apart(p, to);
                        assert!(around <= 1.1 * chord, "{what}: {around} for {chord}");
                    }
                }
            }
        }
    }

    /// A ray recorded on a wormhole's far side beyond `far_ball` starts in the
    /// far black hole's centred chart (`STATUS_AT_HOLE`) and maps back to the
    /// scene's wormhole camera coordinates.
    #[test]
    fn a_wormhole_ray_at_the_far_hole_maps_back_to_the_camera() {
        let Some(r) = renderer() else { return };
        let w = metric::Wormhole {
            throat_radius: 1.0,
            shape: metric::WormholeShape::Ellis,
            side: metric::WormholeSide::Far,
        };
        let mut job = crate::job::tests::job();
        job.metric = metric::Analytic::Wormhole(w);
        job.destination = crate::Destination::BlackHole;
        job.sky = crate::Sky::Stars;
        job.r_sky = 1000.0;
        job.camera.position = [0.0, -37.0, 0.0, 0.0];
        job.camera.forward = [0.0, -1.0, 0.0, 0.0];
        job.camera.right = [0.0, 0.0, -1.0, 0.0];
        job.camera.up = [0.0, 0.0, 0.0, 1.0];
        job.camera.u = [1.0, 0.0, 0.0, 0.0];
        job.revision = [45; 32];
        let pixel = (job.camera.width / 2, job.camera.height / 2);
        let frame = r
            .render(
                &job,
                SessionOptions {
                    probes: vec![pixel],
                    ..Default::default()
                },
                |_| {},
            )
            .expect("render");
        let mut recorder = PathRecorder::new(&r, &job, pixel).expect("recorder");
        let path = loop {
            if let Some(path) = recorder.step().expect("step") {
                break path;
            }
            std::thread::yield_now();
        };
        assert!(path.rays[0].at_far_hole(), "started in the far hole chart");
        assert_eq!(path.last.class(), frame.probes[0].class());
        let line = path.line();
        for c in 0..3 {
            assert!(
                (line.points[0][c] - job.camera.position[c + 1]).abs() < 1e-3,
                "axis {c}: {:?} vs {:?}",
                line.points[0],
                &job.camera.position[1..4]
            );
        }
        assert!(
            line.points.last().expect("end")[0] < job.camera.position[1] - 10.0,
            "ray heads forward toward the far black hole, ended at {:?}",
            line.points.last()
        );
    }

    /// A pixel outside the picture is refused.
    #[test]
    fn a_pixel_outside_the_picture_has_no_ray() {
        let Some(r) = renderer() else { return };
        let job = crate::job::tests::job();
        let outside = (job.camera.width, 0);
        assert!(matches!(
            PathRecorder::new(&r, &job, outside),
            Err(RenderError::Limit(_))
        ));
    }
}
