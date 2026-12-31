//! Validation rules over a parsed [`Draft`].
//!
//! Each rule is a plain function that appends every failure it finds; the
//! validator runs all of them and never stops at the first. A rule whose
//! inputs failed to parse returns without reporting (the parse error already
//! names the path). Adding a check is adding a function to [`RULES`]: the
//! "summed lapse not positive" check arrived that way with the warp bubbles'
//! slow clocks (`warp_bubbles`, through `metric::FlatSlice::new`).
//!
//! Every comparison is written as `!(valid condition)` so a NaN produced by
//! arithmetic on extreme inputs fails the check instead of passing it.

use std::collections::HashMap;

use metric::destination::{
    BLACK_HOLE_AT, BLACK_HOLE_DISK_OUTER_RADIUS, BLACK_HOLE_NEAREST, GAS_GIANT_AT, GAS_GIANT_RADIUS,
};
pub use metric::flat_slice::MAX_BUBBLES;
use metric::{FlatSlice, MetricProvider};
pub use metric::{MAX_SKY_RADIUS, MIN_LENGTH, NULL_TOLERANCE_FACTOR};

use crate::error::Issue;
use crate::format_f64;
use crate::model::{
    AccretionDisk, BlackHole, Doors, Entity, Environment, Hull, LapseLobe, Lattice,
    LatticeFlowMode, ShiftLobe, Site, SkyPattern, TestParticleSet, Voyage, WarpBubble, Wormhole,
    WormholeDestination, WormholeShape, WormholeSide,
};
use crate::parse::{Draft, LocatedEntity};

type Rule = fn(&Draft, &mut Vec<Issue>);

/// Every rule, in report order.
const RULES: &[Rule] = &[
    entity_ids,
    black_hole_count,
    black_hole_parameters,
    crate::charged_holes::charged_black_holes,
    environment_entities,
    environment_parameters,
    hull_parameters,
    voyage_entities,
    lattice_entities,
    wormhole_entities,
    warp_bubbles,
    test_particle_sets,
    camera_view,
    camera_image,
    camera_placement,
    sky_image,
    telescope_frame_limits,
    sky_radius,
    oracle_settings,
];

/// Largest image side in pixels.
pub const MAX_IMAGE_SIDE: u32 = 16_384;

/// Largest step-control tolerance (`rtol`, `atol`).
pub const MAX_TOLERANCE: f64 = 1e-3;

/// `up` counts as parallel to the view direction when the sine of the angle
/// between them is at most this.
const PARALLEL_SINE: f64 = 1e-9;

/// Runs every rule.
pub(crate) fn validate(draft: &Draft) -> Vec<Issue> {
    let mut issues = Vec::new();
    for rule in RULES {
        rule(draft, &mut issues);
    }
    issues
}

/// Entity ids are optional, non-empty and unique.
fn entity_ids(draft: &Draft, issues: &mut Vec<Issue>) {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for located in &draft.entities {
        let Some(id) = located.entity.id() else {
            continue;
        };
        let path = format!("{}.id", located.path());
        if id.is_empty() {
            issues.push(Issue::new(path, "must not be empty (omit `id` instead)"));
            continue;
        }
        match seen.get(id) {
            Some(first) => issues.push(Issue::new(
                path,
                format!("duplicate id `{id}`, already used by entities[{first}]"),
            )),
            None => {
                seen.insert(id, located.index);
            }
        }
    }
}

/// Milestone 1 renders a single black hole or flat spacetime.
fn black_hole_count(draft: &Draft, issues: &mut Vec<Issue>) {
    at_most_one(
        "black_hole per scene in milestone 1",
        black_holes(draft).map(|(l, _)| l.path()),
        issues,
    );
}

/// Flags every one of `paths` after the first: "at most one {rule}".
fn at_most_one(rule: &str, mut paths: impl Iterator<Item = String>, issues: &mut Vec<Issue>) {
    let Some(first) = paths.next() else {
        return;
    };
    for path in paths {
        issues.push(Issue::new(
            path,
            format!("at most one {rule}, already have {first}"),
        ));
    }
}

/// Flags every one of `paths` when the scene has a black hole: `why` says
/// what needs flat spacetime.
fn not_beside_black_hole(
    draft: &Draft,
    why: &str,
    paths: impl Iterator<Item = String>,
    issues: &mut Vec<Issue>,
) {
    let Some((bh, _)) = black_holes(draft).next() else {
        return;
    };
    for path in paths {
        issues.push(Issue::new(
            path,
            format!(
                "cannot share a scene with a black hole ({why}), have {}",
                bh.path()
            ),
        ));
    }
}

fn black_hole_parameters(draft: &Draft, issues: &mut Vec<Issue>) {
    for (located, bh) in black_holes(draft) {
        let path = located.path();
        if !(bh.mass.is_finite() && bh.mass > 0.0) {
            issues.push(Issue::new(
                format!("{path}.mass"),
                format!("must be finite and > 0, got {}", format_f64(bh.mass)),
            ));
        } else if bh.mass < MIN_LENGTH {
            issues.push(too_small(format!("{path}.mass"), bh.mass));
        }
        if !(bh.spin.is_finite() && bh.spin.abs() < 1.0) {
            issues.push(Issue::new(
                format!("{path}.spin"),
                format!(
                    "must be finite with |spin| < 1 (dimensionless a/M), got {}",
                    format_f64(bh.spin)
                ),
            ));
        }
        if !bh.position.iter().all(|&c| c == 0.0) {
            issues.push(Issue::new(
                format!("{path}.position"),
                format!(
                    "must be the origin [0, 0, 0] in milestone 1, got {}",
                    format_vec(&bh.position)
                ),
            ));
        }
        let r_sky = draft.sky.as_ref().map_or(f64::INFINITY, |sky| sky.r_sky);
        disk_parameters(&path, bh, r_sky, issues);
    }
}

/// The disk temperatures the GPU column colours, in kelvin: its blackbody
/// colours span 1667 K to 25000 K, and a shifted disk is seen at up to a
/// few times its own temperature.
pub const DISK_TEMPERATURE_RANGE: (f64, f64) = (1000.0, 10000.0);

/// The most lattice cells from the centre to a lattice's outer sphere
/// (`extent / spacing`). The GPU column walks each chord through the grid
/// one cell boundary at a time in a bounded loop; a chord across the whole
/// sphere crosses at most about 3·2·32 boundaries, inside that bound.
pub const MAX_LATTICE_CELLS_PER_RADIUS: f64 = 32.0;

/// How strongly a lattice wave may be magnified: at 1 the drawn lattice would
/// fold over itself where the wave is steepest
/// (`metric::BinaryWave::max_shear`), and the shader's search for the dot
/// behind a point of the picture needs some distance from that.
pub const MAX_WAVE_FOLD: f64 = 0.6;

/// A black hole's accretion disk: an inner edge outside the horizon, an
/// outer edge beyond it and inside the sky, a temperature the GPU colours.
fn disk_parameters(path: &str, bh: &BlackHole, r_sky: f64, issues: &mut Vec<Issue>) {
    let Some(disk) = &bh.disk else { return };
    // Only meaningful for a valid hole; its own issues are reported above.
    if !(bh.mass.is_finite() && bh.mass > 0.0 && bh.spin.is_finite() && bh.spin.abs() < 1.0) {
        return;
    }
    // Inside the prograde photon orbit no gas can circle with the hole (it
    // lies outside the horizon), so the disk's shifted look would cut there.
    let photon = metric::kerr_prograde_photon_orbit_radius(bh.mass, bh.spin * bh.mass);
    let inner = bh.disk_inner_radius().unwrap_or(f64::NAN);
    if let Some(given) = disk.inner_radius
        && !(given.is_finite() && given > photon)
    {
        issues.push(Issue::new(
            format!("{path}.disk.inner_radius"),
            format!(
                "must be finite and outside the prograde photon orbit r = {}, inside which no circular orbit exists, got {}",
                format_f64(photon),
                format_f64(given)
            ),
        ));
    }
    // On the plane a Boyer-Lindquist radius r lies √(r² + a²) from the
    // centre, which the sky sphere must enclose; the radii must also stay
    // distinct in the GPU's f32, where the disk fades out between them.
    if !(disk.outer_radius.is_finite()
        && disk.outer_radius > inner
        && (disk.outer_radius as f32) > (inner as f32)
        && disk.outer_radius.hypot(bh.spin * bh.mass) < r_sky)
    {
        issues.push(Issue::new(
            format!("{path}.disk.outer_radius"),
            format!(
                "must be finite, beyond the inner edge {} (also in f32) and, at √(r² + a²) from the centre, inside the sky sphere r_sky = {}, got {}",
                format_f64(inner),
                format_f64(r_sky),
                format_f64(disk.outer_radius)
            ),
        ));
    }
    telescope_parameters(path, disk, issues);
    let (lo, hi) = DISK_TEMPERATURE_RANGE;
    if !(lo..=hi).contains(&disk.temperature) {
        issues.push(Issue::new(
            format!("{path}.disk.temperature"),
            format!(
                "must be in [{}, {}] kelvin, got {}",
                format_f64(lo),
                format_f64(hi),
                format_f64(disk.temperature)
            ),
        ));
    }
}

/// The widest telescope beam, in gravitational radii of the hole: several
/// times the shadow, whose diameter is about 10, so the picture is one blob.
pub const MAX_TELESCOPE_BEAM_RADII: f64 = 30.0;

/// A disk's telescope view: a positive angular scale, a beam from 0 (no
/// blur) to [`MAX_TELESCOPE_BEAM_RADII`], a positive scale bar, and not
/// beside the film look, which is another way to show the same gas.
fn telescope_parameters(path: &str, disk: &AccretionDisk, issues: &mut Vec<Issue>) {
    let Some(telescope) = &disk.telescope else {
        return;
    };
    let scale = telescope.gravitational_radius_uas;
    let scale_ok = scale.is_finite()
        && scale > 0.0
        && (scale as f32).is_normal()
        && (MAX_TELESCOPE_BEAM_RADII * scale).is_finite();
    if !scale_ok {
        issues.push(Issue::new(
            format!("{path}.disk.telescope.gravitational_radius_uas"),
            format!(
                "must be finite, positive and representable in f32 (microarcseconds), got {}",
                format_f64(scale)
            ),
        ));
    }
    let beam = telescope.beam_fwhm_uas;
    if scale_ok {
        let widest = MAX_TELESCOPE_BEAM_RADII * scale;
        if !(beam.is_finite() && (0.0..=widest).contains(&beam)) {
            issues.push(Issue::new(
                format!("{path}.disk.telescope.beam_fwhm_uas"),
                format!(
                    "must be finite and in [0, {}] microarcseconds ({} gravitational radii), got {}",
                    format_f64(widest),
                    format_f64(MAX_TELESCOPE_BEAM_RADII),
                    format_f64(beam)
                ),
            ));
        }
    } else if !(beam.is_finite() && beam >= 0.0) {
        issues.push(Issue::new(
            format!("{path}.disk.telescope.beam_fwhm_uas"),
            format!(
                "must be finite and >= 0 (microarcseconds), got {}",
                format_f64(beam)
            ),
        ));
    }
    if let Some(bar) = telescope.scale_bar_uas
        && !(bar.is_finite() && bar > 0.0 && (bar as f32).is_normal())
    {
        issues.push(Issue::new(
            format!("{path}.disk.telescope.scale_bar_uas"),
            format!(
                "must be finite, positive and representable in f32 (microarcseconds), got {}",
                format_f64(bar)
            ),
        ));
    }
    if disk.film_look {
        issues.push(Issue::new(
            format!("{path}.disk.telescope"),
            "cannot be combined with film_look: the telescope view always shows the shifted gas",
        ));
    }
}

/// The widest telescope blur kernel in pixels each way (mirrored by
/// `render::telescope::MAX_BLUR_RADIUS`).
const MAX_TELESCOPE_BLUR_RADIUS: u64 = 1024;
/// Maximum 1-D blur texture reads per pass (mirrored by
/// `render::telescope::MAX_BLUR_TAPS`).
const MAX_TELESCOPE_BLUR_TAPS: u64 = 6_000_000_000;
/// Gaussian FWHM / sigma: 2·√(2·ln 2).
const FWHM_PER_SIGMA: f64 = 2.354_820_045_030_949_3;

/// Checks telescope limits that depend on both the hole and the camera: the
/// blur kernel radius, total 1-D blur reads per pass, and that any scale bar
/// fits inside the rendered frame. Keeping these in `scene::validate` ensures
/// `warp-sim validate`, MCP `validate_scene`, and `GpuJob::validate` agree.
fn telescope_frame_limits(draft: &Draft, issues: &mut Vec<Issue>) {
    let Some(camera) = &draft.camera else {
        return;
    };
    let Some((located, bh)) = black_holes(draft).next() else {
        return;
    };
    let Some(telescope) = bh.disk.as_ref().and_then(|d| d.telescope.as_ref()) else {
        return;
    };
    if !draft.entities_complete
        || !(bh.mass.is_finite() && bh.mass > 0.0)
        || !(bh.spin.is_finite() && bh.spin.abs() < 1.0)
        || !(camera.vertical_fov_deg > 0.0 && camera.vertical_fov_deg < 180.0)
        || !(1..=MAX_IMAGE_SIDE).contains(&camera.width)
        || !(1..=MAX_IMAGE_SIDE).contains(&camera.height)
    {
        return;
    }
    let scale = telescope.gravitational_radius_uas;
    if !(scale.is_finite() && scale > 0.0 && (scale as f32).is_normal()) {
        return;
    }
    let distance = radius(&camera.position);
    let redshift = if bh.spin == 0.0 {
        if !(distance > 2.0 * bh.mass) {
            return;
        }
        (1.0 - 2.0 * bh.mass / distance).sqrt()
    } else {
        let kerr = metric::Kerr::new(
            bh.mass,
            bh.spin * bh.mass,
            metric::KerrSchildOrientation::Outgoing,
        );
        let [x, y, z] = camera.position;
        let Some(u) = kerr.stationarity_frame(&[camera.time, x, y, z]) else {
            return;
        };
        if !(u[0].is_finite() && u[0] > 0.0) {
            return;
        }
        1.0 / u[0]
    };
    let tan_half_fov = (camera.vertical_fov_deg * 0.5).to_radians().tan();
    let pixel = 2.0 * tan_half_fov / f64::from(camera.height);
    let per_pixel = scale * distance * pixel / (bh.mass * redshift);
    if !(per_pixel.is_finite() && per_pixel > 0.0) {
        return;
    }
    let path = located.path();
    let beam = telescope.beam_fwhm_uas;
    if beam.is_finite() && beam >= 0.0 {
        let sigma = beam / FWHM_PER_SIGMA / per_pixel;
        let blur_radius = if sigma > 0.1 {
            (3.0 * sigma).ceil() as u64
        } else {
            0
        };
        if blur_radius > MAX_TELESCOPE_BLUR_RADIUS {
            issues.push(Issue::new(
                format!("{path}.disk.telescope.beam_fwhm_uas"),
                format!(
                    "the beam blurs over more than {MAX_TELESCOPE_BLUR_RADIUS} pixels each way: widen the field of view, render a smaller picture or narrow the beam"
                ),
            ));
        } else if blur_radius > 0 {
            let taps = u64::from(camera.width)
                .saturating_mul(u64::from(camera.height))
                .saturating_mul(2 * blur_radius + 1);
            if taps > MAX_TELESCOPE_BLUR_TAPS {
                issues.push(Issue::new(
                    format!("{path}.disk.telescope.beam_fwhm_uas"),
                    format!(
                        "the blur pass requires {taps} texture reads (limit {MAX_TELESCOPE_BLUR_TAPS}): render a smaller picture, widen the field of view, or narrow the beam"
                    ),
                ));
            }
        }
    }
    if let Some(bar) = telescope.scale_bar_uas
        && bar.is_finite()
        && bar > 0.0
        && (bar as f32).is_normal()
    {
        let bar_margin = (f64::from(camera.height) * 0.05).max(4.0);
        let bar_length = bar / per_pixel;
        if !bar_length.is_finite() || 2.0 * bar_margin + bar_length > f64::from(camera.width) {
            issues.push(Issue::new(
                format!("{path}.disk.telescope.scale_bar_uas"),
                "the scale bar is wider than the picture: shorten it or widen the field of view",
            ));
        }
    }
}

/// Showcase Demo 6 renders one hull in one environment, on flat spacetime:
/// at most one of each, a hull only in an environment, and no black hole
/// beside them.
fn environment_entities(draft: &Draft, issues: &mut Vec<Issue>) {
    at_most_one(
        "hull per scene",
        hulls(draft).map(|(l, _)| l.path()),
        issues,
    );
    at_most_one(
        "environment per scene",
        environments(draft).map(|(l, _)| l.path()),
        issues,
    );
    if environments(draft).next().is_none() {
        for (located, _) in hulls(draft) {
            issues.push(Issue::new(
                located.path(),
                "a hull renders only in an environment: add an entity of kind \"environment\"",
            ));
        }
    }
    not_beside_black_hole(
        draft,
        "a hull and an environment need flat spacetime",
        hulls(draft)
            .map(|(l, _)| l.path())
            .chain(environments(draft).map(|(l, _)| l.path())),
        issues,
    );
}

/// Largest side of a terrain grid in samples: three grids and the door
/// patch at this size take about 150 MB on the GPU (Papoose's largest has
/// 890).
pub const MAX_TERRAIN_SAMPLES: u32 = 2048;

/// The procedural arizona site's grids, (cell in metres, samples a side),
/// finest first: `render::environment::arizona::GRIDS`, which the `diff`
/// crate's tests keep equal.
pub const ARIZONA_GRIDS: [(f64, u32); 3] = [(10.0, 600), (30.0, 800), (90.0, 890)];

/// Highest elevation of an environment's origin above the planet's surface,
/// metres (the atmosphere's tables start at its surface).
pub const MAX_ELEVATION: f64 = 9000.0;

/// Largest distance of a hull from the origin on any axis, metres (the GPU
/// packs positions as f32).
pub const MAX_HULL_OFFSET: f64 = 1e5;

fn environment_parameters(draft: &Draft, issues: &mut Vec<Issue>) {
    for (located, environment) in environments(draft) {
        let path = located.path();
        let sun = &environment.sun;
        if !(sun.elevation_deg >= -90.0 && sun.elevation_deg <= 90.0) {
            issues.push(Issue::new(
                format!("{path}.sun.elevation_deg"),
                format!(
                    "must be in [−90, 90] degrees, got {}",
                    format_f64(sun.elevation_deg)
                ),
            ));
        }
        if !(sun.azimuth_deg >= 0.0 && sun.azimuth_deg < 360.0) {
            issues.push(Issue::new(
                format!("{path}.sun.azimuth_deg"),
                format!(
                    "must be in [0, 360) degrees, got {}",
                    format_f64(sun.azimuth_deg)
                ),
            ));
        }
        if !(environment.elevation_origin >= 0.0 && environment.elevation_origin <= MAX_ELEVATION) {
            issues.push(Issue::new(
                format!("{path}.elevation_origin"),
                format!(
                    "must be in [0, {MAX_ELEVATION}] metres above the planet's surface, got {}",
                    format_f64(environment.elevation_origin)
                ),
            ));
        }
        match environment.site {
            Site::Papoose => {
                if !(1..=3).contains(&environment.terrain.len()) {
                    issues.push(Issue::new(
                        format!("{path}.terrain"),
                        format!(
                            "the papoose site needs 1 to 3 elevation grids, got {}",
                            environment.terrain.len()
                        ),
                    ));
                }
            }
            Site::Arizona => {
                if !environment.terrain.is_empty() {
                    issues.push(Issue::new(
                        format!("{path}.terrain"),
                        "must be empty for the procedural arizona site",
                    ));
                }
                if environment.doors != Doors::Closed {
                    issues.push(Issue::new(
                        format!("{path}.doors"),
                        "the arizona site has no hangar doors; omit doors or use \"closed\"",
                    ));
                }
            }
        }
        let mut previous: Option<(f64, u32)> = None;
        for (k, grid) in environment.terrain.iter().enumerate() {
            let at = format!("{path}.terrain[{k}]");
            if !is_asset_hash(&grid.asset) {
                issues.push(Issue::new(
                    format!("{at}.asset"),
                    "must be a BLAKE3 hash: 64 lowercase hexadecimal digits",
                ));
            }
            if !(grid.cell.is_finite() && grid.cell > 0.0) {
                issues.push(Issue::new(
                    format!("{at}.cell"),
                    format!(
                        "must be finite and > 0 metres, got {}",
                        format_f64(grid.cell)
                    ),
                ));
            } else if let Some((finer, _)) = previous
                && !(grid.cell > finer)
            {
                issues.push(Issue::new(
                    format!("{at}.cell"),
                    format!(
                        "grids are nested finest first: must exceed the previous grid's {} m, got {}",
                        format_f64(finer),
                        format_f64(grid.cell)
                    ),
                ));
            }
            if !(2..=MAX_TERRAIN_SAMPLES).contains(&grid.samples) {
                issues.push(Issue::new(
                    format!("{at}.samples"),
                    format!("must be in 2..={MAX_TERRAIN_SAMPLES}, got {}", grid.samples),
                ));
            }
            // From the origin to the outermost samples; the finer grid's
            // heights blend into this one's across two of its cells
            // (docs/designs/s4-demo.md, decision R15), which must lie
            // inside it.
            let half = |cell: f64, samples: u32| cell * (f64::from(samples) - 1.0) / 2.0;
            let reach = half(grid.cell, grid.samples);
            if let Some((finer_cell, finer_samples)) = previous
                && grid.cell > finer_cell
                && !(half(finer_cell, finer_samples) + 2.0 * grid.cell <= reach)
            {
                issues.push(Issue::new(
                    format!("{at}.samples"),
                    format!(
                        "must reach at least two cells beyond the previous grid, {} m from the origin, got {} m",
                        format_f64(half(finer_cell, finer_samples) + 2.0 * grid.cell),
                        format_f64(reach)
                    ),
                ));
            }
            if grid.cell.is_finite() && grid.cell > 0.0 {
                previous = Some((grid.cell, grid.samples));
            }
        }
        if let Some(sky) = &draft.sky {
            // The scene's grids, or the procedural site's own.
            let grids: Vec<(f64, u32)> = match environment.site {
                Site::Papoose => environment
                    .terrain
                    .iter()
                    .map(|g| (g.cell, g.samples))
                    .collect(),
                Site::Arizona => ARIZONA_GRIDS.to_vec(),
            };
            let reach = grids
                .iter()
                .map(|&(cell, samples)| cell * f64::from(samples) * std::f64::consts::FRAC_1_SQRT_2)
                .fold(0.0, f64::max);
            if !(reach < sky.r_sky) {
                issues.push(Issue::new(
                    "sky.r_sky",
                    format!(
                        "must exceed the terrain's reach from the origin, {} m",
                        format_f64(reach)
                    ),
                ));
            }
        }
    }
}

fn hull_parameters(draft: &Draft, issues: &mut Vec<Issue>) {
    for (located, hull) in hulls(draft) {
        let path = located.path();
        if !hull.position.iter().all(|c| c.abs() <= MAX_HULL_OFFSET) {
            issues.push(Issue::new(
                format!("{path}.position"),
                format!("must lie within {MAX_HULL_OFFSET} m of the origin on every axis"),
            ));
        }
        if !(hull.scale >= 0.01 && hull.scale <= 10.0) {
            issues.push(Issue::new(
                format!("{path}.scale"),
                format!("must be in [0.01, 10], got {}", format_f64(hull.scale)),
            ));
        }
        if !(hull.tilt_deg >= -90.0 && hull.tilt_deg <= 90.0) {
            issues.push(Issue::new(
                format!("{path}.tilt_deg"),
                format!(
                    "must be in [−90, 90] degrees, got {}",
                    format_f64(hull.tilt_deg)
                ),
            ));
        }
    }
}

/// Largest coordinate of a warp bubble's centre and largest radius and
/// wall, metres (the GPU packs them as f32).
pub const MAX_BUBBLE_EXTENT: f64 = 1e5;

/// Fastest flow through a warp bubble, in units of c.
pub const MAX_BUBBLE_SPEED: f64 = 100.0;

/// The least 1 − |β|²/α² a camera's static observer keeps (a bubble-less
/// voyage: 1 − v²), so its 4-velocity and forward direction do not cancel
/// to a null vector once packed as f32 for the GPU.
pub const STATIC_OBSERVER_MARGIN: f64 = 1e-4;

/// A warp bubble's clock rate, from the slowest to the fastest: below
/// 10⁻³ the f32 GPU loses the core's lapse squared, α₀².
pub const CLOCK_RATE_RANGE: (f64, f64) = (1e-3, 100.0);

/// Maximum number of particles in one `test_particle_set`.
pub const MAX_PARTICLE_COUNT: u32 = 64;

/// A flat-slice ADM contributor (warp bubble, shift-vector lobe or lapse lobe)
/// alongside its source entity and wall thickness.
enum LobeRef<'a> {
    WarpBubble(&'a WarpBubble),
    ShiftLobe(&'a ShiftLobe),
    LapseLobe(&'a LapseLobe),
}

impl LobeRef<'_> {
    fn centre(&self) -> [f64; 3] {
        match self {
            Self::WarpBubble(b) => b.centre,
            Self::ShiftLobe(s) => s.centre,
            Self::LapseLobe(l) => l.centre,
        }
    }

    fn wall(&self) -> f64 {
        match self {
            Self::WarpBubble(b) => b.wall,
            Self::ShiftLobe(s) => s.wall,
            Self::LapseLobe(l) => l.wall,
        }
    }

    fn metric(&self) -> metric::WarpBubble {
        match self {
            Self::WarpBubble(b) => b.metric(),
            Self::ShiftLobe(s) => s.metric(),
            Self::LapseLobe(l) => l.metric(),
        }
    }

    fn issues(&self, path: &str) -> Vec<Issue> {
        match self {
            Self::WarpBubble(b) => bubble_issues(path, b),
            Self::ShiftLobe(s) => shift_lobe_issues(path, s),
            Self::LapseLobe(l) => lapse_lobe_issues(path, l),
        }
    }
}

/// Flat-slice ADM entities (`warp_bubble`, `shift_lobe`, `lapse_lobe`): at most
/// [`MAX_BUBBLES`] (the GPU's entity slots), on flat spacetime (no black hole
/// beside them), each dial in its range, and together a lapse that stays at
/// least the slowest clock rate where they overlap and walls the f32 GPU can
/// step through at the speed light crosses them, where they lie.
fn warp_bubbles(draft: &Draft, issues: &mut Vec<Issue>) {
    let lobes: Vec<_> = flat_slice_lobes_of(draft).collect();
    not_beside_black_hole(
        draft,
        "warp bubbles and lobes live on flat spacetime",
        lobes.iter().map(|(l, _)| l.path()),
        issues,
    );
    for (located, _) in lobes.iter().skip(MAX_BUBBLES) {
        issues.push(Issue::new(
            located.path(),
            format!(
                "at most {MAX_BUBBLES} warp_bubble entities (including shift_lobe and lapse_lobe) per scene, the GPU's entity slots"
            ),
        ));
    }
    let mut fields_valid = true;
    for (located, lobe) in &lobes {
        let found = lobe.issues(&located.path());
        fields_valid &= found.is_empty();
        issues.extend(found);
    }
    if !fields_valid || lobes.is_empty() || lobes.len() > MAX_BUBBLES {
        return;
    }
    let slice = match flat_slice(draft) {
        Some(Ok(slice)) => slice,
        Some(Err(err)) => {
            let path = err
                .bubble
                .map_or_else(|| "entities".to_owned(), |i| lobes[i].0.path());
            issues.push(Issue::new(path, err.message));
            return;
        }
        None => return,
    };
    let (slowest, _) = CLOCK_RATE_RANGE;
    let (i, lapse) = slice.lapse_floor();
    if !(lapse >= slowest) {
        issues.push(Issue::new(
            lobes[i].0.path(),
            format!(
                "the clock rates of the lobes overlapping this one leave a lapse of {} \
                 where they overlap; it must stay at least {slowest}, the slowest clock rate",
                format_f64(lapse)
            ),
        ));
    }
    for (i, (located, lobe)) in lobes.iter().enumerate() {
        let thinnest = slice.thinnest_wall(i);
        if !(lobe.wall() >= thinnest) {
            // Three significant digits, rounded up: the wall named passes.
            let digits = 10f64.powi(2 - thinnest.log10().floor() as i32);
            let shown = (thinnest * digits).ceil() / digits;
            issues.push(Issue::new(
                format!("{}.wall", located.path()),
                format!(
                    "must be at least {} m for these bubbles' flows and clocks and this one's \
                     distance from the origin: a thinner wall needs GPU steps below f32's \
                     resolution, got {}",
                    format_f64(shown),
                    format_f64(lobe.wall())
                ),
            ));
        }
    }
}

/// Shared centre / radius / wall validation for warp bubbles and sculpted lobes.
fn lobe_geometry_issues(path: &str, centre: &[f64; 3], radius: f64, wall: f64) -> Vec<Issue> {
    let mut found = Vec::new();
    if !centre.iter().all(|c| c.abs() <= MAX_BUBBLE_EXTENT) {
        found.push(Issue::new(
            format!("{path}.centre"),
            format!("must lie within {MAX_BUBBLE_EXTENT} m of the origin on every axis"),
        ));
    }
    if !(MIN_LENGTH..=MAX_BUBBLE_EXTENT).contains(&radius) {
        found.push(Issue::new(
            format!("{path}.radius"),
            format!(
                "must be in [{}, {MAX_BUBBLE_EXTENT}], got {}",
                format_f64(MIN_LENGTH),
                format_f64(radius)
            ),
        ));
    } else if !(radius * 1e-6..=MAX_BUBBLE_EXTENT).contains(&wall) {
        // σR ≤ 10⁶ (metric::FlatSlice::new): a thinner wall is a step at any
        // resolution.
        found.push(Issue::new(
            format!("{path}.wall"),
            format!(
                "must be in [radius × 1e-6, {MAX_BUBBLE_EXTENT}] = [{}, {MAX_BUBBLE_EXTENT}], got {}",
                format_f64(radius * 1e-6),
                format_f64(wall)
            ),
        ));
    }
    found
}

/// The issues of one bubble's own dials, under `path`.
fn bubble_issues(path: &str, b: &WarpBubble) -> Vec<Issue> {
    let mut found = lobe_geometry_issues(path, &b.centre, b.radius, b.wall);
    if !(b.speed >= 0.0 && b.speed <= MAX_BUBBLE_SPEED) {
        found.push(Issue::new(
            format!("{path}.speed"),
            format!(
                "must be in [0, {MAX_BUBBLE_SPEED}] (units of c), got {}",
                format_f64(b.speed)
            ),
        ));
    }
    let length = norm(&b.direction);
    if !(length > 0.0 && length.is_finite()) {
        found.push(Issue::new(
            format!("{path}.direction"),
            "must be a non-zero vector",
        ));
    }
    let (slowest, fastest) = CLOCK_RATE_RANGE;
    if !(b.clock_rate >= slowest && b.clock_rate <= fastest) {
        found.push(Issue::new(
            format!("{path}.clock_rate"),
            format!(
                "must be in [{slowest}, {fastest}], got {}",
                format_f64(b.clock_rate)
            ),
        ));
    }
    found
}

/// The slowest bubble a ship or track lights pass in, in c: the renderer
/// takes the track's direction from its flow, and a bubble at rest bends
/// nothing.
const MIN_PASSING_SPEED: f64 = 1e-3;

/// The furthest the bubble may be along its track when the rows of lights
/// are drawn: f64 still places them to 1e-6 there.
const MAX_TRACK_OFFSET: f64 = 1e9;

/// Seen from outside, the voyage's velocity is the bubble's own: only then
/// does the bubble's inside, where the ship sits, ride along at rest.
fn passes_with_the_voyage(draft: &Draft, voyage: &Voyage, path: &str, issues: &mut Vec<Issue>) {
    for (located, lobe) in flat_slice_lobes_of(draft) {
        let LobeRef::WarpBubble(bubble) = lobe else {
            continue;
        };
        let per_unit = bubble.speed / norm(&bubble.direction);
        let own = bubble.direction.map(|c| per_unit * c);
        let apart = std::array::from_fn(|i| voyage.velocity[i] - own[i]);
        // A NaN is another rule's: this one speaks of two valid velocities.
        if norm(&apart) > 1e-6 * bubble.speed.max(1.0) {
            issues.push(Issue::new(
                format!("{path}.velocity"),
                format!(
                    "seen from outside, the voyage flies with its bubble: velocity must be that of {}, [{}]",
                    located.path(),
                    own.map(format_f64).join(", ")
                ),
            ));
        }
    }
}

/// What an outside camera sees along the track: a ship and rows of lights
/// belong to a voyage seen from outside one spherical bubble, and the bubble,
/// with all of the space it bends, passes inside the rows. Their light is
/// drawn where rays run straight.
fn passing_bubble(draft: &Draft, voyage: &Voyage, path: &str, issues: &mut Vec<Issue>) {
    let mut refuse = |field: &str, message: String| {
        issues.push(Issue::new(format!("{path}.{field}"), message));
    };
    let field = if voyage.ship {
        "ship"
    } else if voyage.track_lights.is_some() {
        "track_lights"
    } else {
        return;
    };
    if !voyage.outside {
        refuse(
            field,
            "only an outside voyage camera sees it: set outside".to_owned(),
        );
        return;
    }
    let lobes: Vec<_> = flat_slice_lobes_of(draft).collect();
    let spherical = matches!(
        lobes.as_slice(),
        [(_, LobeRef::WarpBubble(bubble))] if bubble.shape.is_sphere()
    );
    if !spherical {
        refuse(
            field,
            "needs exactly one bubble, a spherical one".to_owned(),
        );
        return;
    }
    let speed = norm(&voyage.velocity);
    if speed < MIN_PASSING_SPEED {
        refuse(
            field,
            format!(
                "needs a bubble that moves, at least at {MIN_PASSING_SPEED} c, got {}",
                format_f64(speed)
            ),
        );
        return;
    }
    let Some(lights) = &voyage.track_lights else {
        return;
    };
    let along = speed * draft.camera.as_ref().map_or(0.0, |c| c.time);
    if along.abs() > MAX_TRACK_OFFSET {
        refuse(
            "track_lights",
            format!(
                "the bubble must be within {MAX_TRACK_OFFSET:e} of the track's start, but speed times camera.time is {}",
                format_f64(along)
            ),
        );
    }
    if !(lights.spacing.is_finite() && (1.0..=1e4).contains(&lights.spacing)) {
        refuse(
            "track_lights.spacing",
            format!("must be in [1, 1e4], got {}", format_f64(lights.spacing)),
        );
    }
    let Some(Ok(slice)) = flat_slice(draft) else {
        return;
    };
    let reach = slice.support_radius(0);
    let centre = lobes[0].1.centre();
    if draft
        .camera
        .as_ref()
        .is_some_and(|c| norm(&std::array::from_fn(|i| c.position[i] - centre[i])) <= reach)
    {
        refuse(
            "track_lights",
            format!(
                "the camera must be more than {} from the bubble's centre: the lights are drawn where light runs straight",
                format_f64(reach)
            ),
        );
    }
    if !(lights.radius.is_finite() && lights.radius > reach && lights.radius <= 1e4) {
        refuse(
            "track_lights.radius",
            format!(
                "must be more than {}, where the bubble stops bending space, and at most 1e4, got {}",
                format_f64(reach),
                format_f64(lights.radius)
            ),
        );
    }
}

/// Interstellar voyage surroundings: at most one, on flat spacetime or warp
/// bubbles (not beside a black hole or desert environment), with finite
/// velocity, distance and galaxy bounds, and below light speed (by the f32
/// margin [`STATIC_OBSERVER_MARGIN`]) without a warp bubble.
fn voyage_entities(draft: &Draft, issues: &mut Vec<Issue>) {
    let found: Vec<_> = voyages(draft).collect();
    let bubbled = flat_slice_lobes_of(draft).next().is_some();
    at_most_one(
        "voyage per scene",
        found.iter().map(|(l, _)| l.path()),
        issues,
    );
    not_beside_black_hole(
        draft,
        "voyage lives on flat spacetime or warp bubbles",
        found.iter().map(|(l, _)| l.path()),
        issues,
    );
    if let Some((env, _)) = environments(draft).next() {
        for (located, _) in &found {
            issues.push(Issue::new(
                located.path(),
                format!(
                    "cannot share a scene with an environment, have {}",
                    env.path()
                ),
            ));
        }
    }
    for (located, voyage) in &found {
        let path = located.path();
        let speed = norm(&voyage.velocity);
        if !(speed.is_finite() && speed <= MAX_BUBBLE_SPEED) {
            issues.push(Issue::new(
                format!("{path}.velocity"),
                format!(
                    "speed must be finite and at most {MAX_BUBBLE_SPEED} c, got {}",
                    format_f64(speed)
                ),
            ));
        } else if !bubbled && !(1.0 - speed * speed > STATIC_OBSERVER_MARGIN) {
            // Without a bubble the ship is a rocket in flat space: only a
            // warp bubble carries it at or past c. camera_placement leaves
            // this case to this rule.
            issues.push(Issue::new(
                format!("{path}.velocity"),
                format!(
                    "a voyage without a warp_bubble is a rocket in flat space and must fly below light speed (1 − v² > {STATIC_OBSERVER_MARGIN}, the f32 GPU's margin): speed must be below {} c, got {}; add a warp_bubble to go faster",
                    format_f64((1.0 - STATIC_OBSERVER_MARGIN).sqrt()),
                    format_f64(speed)
                ),
            ));
        }
        let watched =
            flat_slice_lobes_of(draft).any(|(_, lobe)| matches!(lobe, LobeRef::WarpBubble(_)));
        if voyage.outside && !watched {
            issues.push(Issue::new(
                format!("{path}.outside"),
                "an outside voyage camera needs a warp_bubble to watch",
            ));
        }
        if voyage.outside {
            passes_with_the_voyage(draft, voyage, &path, issues);
        }
        passing_bubble(draft, voyage, &path, issues);
        if !(voyage.distance.is_finite() && voyage.distance.abs() <= 1e6) {
            issues.push(Issue::new(
                format!("{path}.distance"),
                format!(
                    "must be finite and in [-1e6, 1e6], got {}",
                    format_f64(voyage.distance)
                ),
            ));
        }
        if !(voyage.galaxy_distance.is_finite()
            && voyage.galaxy_distance > 0.0
            && voyage.galaxy_distance <= 1e5)
        {
            issues.push(Issue::new(
                format!("{path}.galaxy_distance"),
                format!(
                    "must be finite and in (0, 1e5], got {}",
                    format_f64(voyage.galaxy_distance)
                ),
            ));
        }
        if !(voyage.galaxy_radius.is_finite()
            && voyage.galaxy_radius > 0.0
            && voyage.galaxy_radius <= 1e4)
        {
            issues.push(Issue::new(
                format!("{path}.galaxy_radius"),
                format!(
                    "must be finite and in (0, 1e4], got {}",
                    format_f64(voyage.galaxy_radius)
                ),
            ));
        }
    }
}

/// 3D cubic space-lattice overlay: at most one, compatible with a black hole
/// or flat spacetime (not beside a desert environment, voyage, warp bubbles or
/// an accretion disk).
fn lattice_entities(draft: &Draft, issues: &mut Vec<Issue>) {
    let found: Vec<_> = lattices(draft).collect();
    at_most_one(
        "lattice per scene",
        found.iter().map(|(l, _)| l.path()),
        issues,
    );
    if let Some((env, _)) = environments(draft).next() {
        for (located, _) in &found {
            issues.push(Issue::new(
                located.path(),
                format!(
                    "cannot share a scene with an environment, have {}",
                    env.path()
                ),
            ));
        }
    }
    if let Some((voyage, _)) = voyages(draft).next() {
        for (located, _) in &found {
            issues.push(Issue::new(
                located.path(),
                format!("cannot share a scene with a voyage, have {}", voyage.path()),
            ));
        }
    }
    if let Some((lobe, _)) = flat_slice_lobes_of(draft).next() {
        for (located, _) in &found {
            issues.push(Issue::new(
                located.path(),
                format!(
                    "lattice lives on a black hole or flat spacetime, have {}",
                    lobe.path()
                ),
            ));
        }
    }
    if let Some((bh_loc, bh)) = black_holes(draft).next()
        && bh.disk.is_some()
    {
        for (located, _) in &found {
            issues.push(Issue::new(
                located.path(),
                format!(
                    "cannot share a scene with an accretion disk on {}",
                    bh_loc.path()
                ),
            ));
        }
    }
    let r_sky = draft.sky.as_ref().map(|s| s.r_sky);
    for (located, lattice) in &found {
        let path = located.path();
        if !(lattice.spacing.is_finite() && (1.0..=100.0).contains(&lattice.spacing)) {
            issues.push(Issue::new(
                format!("{path}.spacing"),
                format!(
                    "must be finite and in [1, 100], got {}",
                    format_f64(lattice.spacing)
                ),
            ));
        }
        let max_extent = r_sky.map_or(1e4, |r| r.min(1e4));
        if !(lattice.extent.is_finite()
            && lattice.extent > lattice.spacing
            && lattice.extent < max_extent)
        {
            issues.push(Issue::new(
                format!("{path}.extent"),
                format!(
                    "must be finite, larger than spacing ({}) and smaller than {}, got {}",
                    format_f64(lattice.spacing),
                    format_f64(max_extent),
                    format_f64(lattice.extent)
                ),
            ));
        }
        // The shader walks a chord through the grid one cell boundary at a
        // time with a bounded loop (env_lattice.wgsl, trace_subseg); this cap
        // keeps a chord across the whole lattice sphere inside that bound.
        if lattice.extent.is_finite()
            && lattice.spacing.is_finite()
            && lattice.extent > MAX_LATTICE_CELLS_PER_RADIUS * lattice.spacing
        {
            issues.push(Issue::new(
                format!("{path}.extent"),
                format!(
                    "must be at most {} times spacing ({}), got {}",
                    format_f64(MAX_LATTICE_CELLS_PER_RADIUS),
                    format_f64(lattice.spacing),
                    format_f64(lattice.extent)
                ),
            ));
        }
        if !(lattice.phase.is_finite() && lattice.phase.abs() <= 1e6) {
            issues.push(Issue::new(
                format!("{path}.phase"),
                format!(
                    "must be finite and in [-1e6, 1e6], got {}",
                    format_f64(lattice.phase)
                ),
            ));
        }
        if !(4..=48).contains(&lattice.dots_per_edge) {
            issues.push(Issue::new(
                format!("{path}.dots_per_edge"),
                format!("must be in [4, 48], got {}", lattice.dots_per_edge),
            ));
        }
        lattice_wave_issues(&path, lattice, issues);
        if lattice.flow_mode == LatticeFlowMode::Wave
            && let Some((hole, _)) = black_holes(draft).next()
        {
            issues.push(Issue::new(
                format!("{path}.flow_mode"),
                format!(
                    "the wave of an orbiting pair is drawn in flat space, have {}",
                    hole.path()
                ),
            ));
        }
    }
}

/// The issues of a lattice's `wave` block: there in the wave mode and only
/// there, far enough apart for the formulas, and drawn without folding.
fn lattice_wave_issues(path: &str, lattice: &Lattice, issues: &mut Vec<Issue>) {
    let is_wave = lattice.flow_mode == LatticeFlowMode::Wave;
    let Some(wave) = &lattice.wave else {
        if is_wave {
            issues.push(Issue::new(
                format!("{path}.wave"),
                "the wave flow mode needs the orbiting pair's block, {} for its defaults",
            ));
        }
        return;
    };
    if !is_wave {
        issues.push(Issue::new(
            format!("{path}.wave"),
            "only the wave flow mode has an orbiting pair",
        ));
        return;
    }
    let mut found = false;
    let mut refuse = |field: &str, message: String| {
        found = true;
        issues.push(Issue::new(format!("{path}.wave.{field}"), message));
    };
    let mass = wave.total_mass;
    if !(mass.is_finite() && (MIN_LENGTH..=100.0).contains(&mass)) {
        refuse(
            "total_mass",
            format!(
                "must be finite and in [{}, 100], got {}",
                format_f64(MIN_LENGTH),
                format_f64(mass)
            ),
        );
    }
    // A hair of tolerance: 6 * 0.1 is more than 0.6 in f64.
    let closest = metric::binary_wave::LAST_SEPARATION * mass * (1.0 - 1e-12);
    let farthest = 100.0 * mass * (1.0 + 1e-12);
    if !(closest..=farthest).contains(&wave.separation) {
        refuse(
            "separation",
            format!(
                "must be finite and in [{}, 100] times total_mass, got {}",
                format_f64(metric::binary_wave::LAST_SEPARATION),
                format_f64(wave.separation)
            ),
        );
    }
    if !(wave.slab.is_finite() && (0.0..=1e4).contains(&wave.slab)) {
        refuse(
            "slab",
            format!(
                "must be finite and in [0, 1e4], got {}",
                format_f64(wave.slab)
            ),
        );
    }
    if found {
        return;
    }
    let source = wave.source();
    let most = MAX_WAVE_FOLD / source.max_shear();
    if !(wave.magnification.is_finite() && (0.0..=most).contains(&wave.magnification)) {
        issues.push(Issue::new(
            format!("{path}.wave.magnification"),
            format!(
                "must be finite and in [0, {most:.1}] for this orbit, past which the drawn lattice comes close to folding over itself, got {}",
                format_f64(wave.magnification)
            ),
        ));
    }
    // Cubes longer than the wave cannot show it, and a pair small enough for
    // that would also overflow the shader's f32 orbit.
    let shortest = source.shortest_wavelength();
    if lattice.spacing.is_finite() && lattice.spacing > shortest {
        issues.push(Issue::new(
            format!("{path}.spacing"),
            format!(
                "must be at most {shortest:.3} for this orbit, its shortest wavelength, got {}",
                format_f64(lattice.spacing)
            ),
        ));
    }
    if lattice.extent.is_finite() && lattice.extent < 2.0 * source.near_zone_radius() {
        issues.push(Issue::new(
            format!("{path}.extent"),
            format!(
                "must be at least {:.1} for this orbit, twice the radius inside which the wave formula does not hold, got {}",
                2.0 * source.near_zone_radius(),
                format_f64(lattice.extent)
            ),
        ));
    }
}

/// The range of a wormhole's tunnel length and lensing width in throat radii
/// (the tunnel may also have no length at all). The least width keeps the
/// mouth's edge a scale the f32 column resolves; the longest tunnel is one a
/// ray still crosses within its step budget.
pub const WORMHOLE_PROPORTIONS: std::ops::RangeInclusive<f64> = 0.005..=20.0;

/// The range of a black bounce's throat radius in units of its mass.
pub const BLACK_BOUNCE_THROATS: std::ops::RangeInclusive<f64> = 0.005..=20.0;

/// The least throat radius, in units of its mass, of a black bounce without a
/// horizon. One between 2 masses, where the horizon goes, and this would hold
/// light for so long that the f32 column's rays could not cross it.
pub const BLACK_BOUNCE_OPENS_AT: f64 = 2.01;

/// The mass of a black bounce, what waits beyond it and its beacon.
fn black_bounce_issues(path: &str, w: &Wormhole, issues: &mut Vec<Issue>) {
    if w.shape != WormholeShape::BlackBounce {
        for (field, given) in [("mass", w.mass.is_some()), ("beacon", w.beacon.is_some())] {
            if given {
                issues.push(Issue::new(
                    format!("{path}.{field}"),
                    "belongs to the black_bounce shape",
                ));
            }
        }
        return;
    }
    let Some(mass) = w.mass else {
        issues.push(Issue::new(
            format!("{path}.mass"),
            "is required by the black_bounce shape",
        ));
        return;
    };
    if !(mass.is_finite() && mass > 0.0) {
        issues.push(Issue::new(
            format!("{path}.mass"),
            format!("must be finite and positive, got {}", format_f64(mass)),
        ));
        return;
    }
    if mass < MIN_LENGTH {
        issues.push(too_small(format!("{path}.mass"), mass));
        return;
    }
    let throat = w.throat_radius / mass;
    if !BLACK_BOUNCE_THROATS.contains(&throat) || (throat > 2.0 && throat < BLACK_BOUNCE_OPENS_AT) {
        issues.push(Issue::new(
            format!("{path}.throat_radius"),
            format!(
                "must be {} to 2 masses (a black hole) or {} to {} (a wormhole), got {}",
                format_f64(*BLACK_BOUNCE_THROATS.start()),
                format_f64(BLACK_BOUNCE_OPENS_AT),
                format_f64(*BLACK_BOUNCE_THROATS.end()),
                format_f64(throat)
            ),
        ));
        return;
    }
    if matches!(
        w.destination,
        WormholeDestination::GasGiant | WormholeDestination::BlackHole
    ) {
        issues.push(Issue::new(
            format!("{path}.destination"),
            "must be deep_sky or nebula beyond a black_bounce: the bodies on the far side stand in the flat space of a wormhole without mass",
        ));
    }
    let Some(beacon) = &w.beacon else {
        return;
    };
    let path = format!("{path}.beacon");
    if w.camera_side == WormholeSide::Far {
        issues.push(Issue::new(
            path.as_str(),
            "needs the camera on the near side, where it is dropped",
        ));
    }
    let longest = metric::beacon::LONGEST_TIME * mass;
    if !(0.0..=longest).contains(&beacon.time) {
        issues.push(Issue::new(
            format!("{path}.time"),
            format!(
                "must be in [0, {}] ({} masses), got {}",
                format_f64(longest),
                format_f64(metric::beacon::LONGEST_TIME),
                format_f64(beacon.time)
            ),
        ));
    }
    let least = w.throat_radius + bounce_horizon(w) + 0.01 * mass;
    let most = w.throat_radius + 100.0 * mass;
    let from = radius(&beacon.from);
    if !(least..=most).contains(&from) {
        issues.push(Issue::new(
            format!("{path}.from"),
            format!(
                "must lie outside the horizon and at most 100 masses from the throat, {} to {} from the origin, got {}",
                format_f64(least),
                format_f64(most),
                format_f64(from)
            ),
        ));
    }
}

/// The distance from the throat of a black bounce's horizon, 0 without one.
fn bounce_horizon(w: &Wormhole) -> f64 {
    w.metric()
        .black_bounce()
        .and_then(|b| b.horizon())
        .unwrap_or(0.0)
}

/// A wormhole: at most one, alone in its scene (it is the scene's whole
/// spacetime, and its far side has no coordinates for a second body), with
/// the lengths its shape has.
fn wormhole_entities(draft: &Draft, issues: &mut Vec<Issue>) {
    let found: Vec<_> = wormholes(draft).collect();
    at_most_one(
        "wormhole per scene",
        found.iter().map(|(l, _)| l.path()),
        issues,
    );
    let Some((first, _)) = found.first() else {
        return;
    };
    for other in &draft.entities {
        if !matches!(other.entity, Entity::Wormhole(_)) {
            issues.push(Issue::new(
                other.path(),
                format!(
                    "cannot share a scene with a wormhole, have {}",
                    first.path()
                ),
            ));
        }
    }
    for (located, w) in &found {
        let path = located.path();
        let throat = w.throat_radius;
        if !(throat.is_finite() && throat <= MAX_SKY_RADIUS) || !(throat > 0.0) {
            issues.push(Issue::new(
                format!("{path}.throat_radius"),
                format!(
                    "must be in (0, {}], got {}",
                    format_f64(MAX_SKY_RADIUS),
                    format_f64(throat)
                ),
            ));
            continue;
        }
        if throat < MIN_LENGTH {
            issues.push(too_small(format!("{path}.throat_radius"), throat));
            continue;
        }
        let lengths = [
            ("tunnel_length", w.tunnel_length, true),
            ("lensing_width", w.lensing_width, false),
        ];
        for (field, length, may_vanish) in lengths {
            let path = format!("{path}.{field}");
            match (w.shape, length) {
                (WormholeShape::Ellis | WormholeShape::BlackBounce, None) => {}
                (WormholeShape::BlackBounce, Some(_)) => issues.push(Issue::new(
                    path,
                    "belongs to the interstellar shape: a black_bounce has its throat_radius and its mass",
                )),
                (WormholeShape::Ellis, Some(_)) => issues.push(Issue::new(
                    path,
                    "belongs to the interstellar shape: an Ellis wormhole has only its throat_radius",
                )),
                (WormholeShape::Interstellar, None) => {
                    issues.push(Issue::new(path, "is required by the interstellar shape"));
                }
                (WormholeShape::Interstellar, Some(length)) => {
                    let fits = WORMHOLE_PROPORTIONS.contains(&(length / throat))
                        || (may_vanish && length == 0.0);
                    if !fits {
                        issues.push(Issue::new(
                            path,
                            format!(
                                "must be {}{} to {} throat radii, got {}",
                                if may_vanish { "0 or " } else { "" },
                                format_f64(*WORMHOLE_PROPORTIONS.start()),
                                format_f64(*WORMHOLE_PROPORTIONS.end()),
                                format_f64(length / throat)
                            ),
                        ));
                    }
                }
            }
        }
        black_bounce_issues(&path, w, issues);
    }
}

/// The issues of one shift-vector lobe's own dials, under `path`.
fn shift_lobe_issues(path: &str, s: &ShiftLobe) -> Vec<Issue> {
    let mut found = lobe_geometry_issues(path, &s.centre, s.radius, s.wall);
    if !(0.0..=MAX_BUBBLE_SPEED).contains(&s.strength) {
        found.push(Issue::new(
            format!("{path}.strength"),
            format!(
                "must be in [0, {MAX_BUBBLE_SPEED}] (units of c), got {}",
                format_f64(s.strength)
            ),
        ));
    }
    let length = norm(&s.aim);
    if !(length > 0.0 && length.is_finite()) {
        found.push(Issue::new(
            format!("{path}.aim"),
            "must be a non-zero vector",
        ));
    }
    found
}

/// The issues of one lapse lobe's own dials, under `path`.
fn lapse_lobe_issues(path: &str, l: &LapseLobe) -> Vec<Issue> {
    let mut found = lobe_geometry_issues(path, &l.centre, l.radius, l.wall);
    let (slowest, fastest) = CLOCK_RATE_RANGE;
    if !(slowest..=fastest).contains(&l.clock_rate) {
        found.push(Issue::new(
            format!("{path}.clock_rate"),
            format!(
                "must be in [{slowest}, {fastest}], got {}",
                format_f64(l.clock_rate)
            ),
        ));
    }
    found
}

/// Validation for `test_particle_set` entities.
fn test_particle_sets(draft: &Draft, issues: &mut Vec<Issue>) {
    for (located, set) in test_particle_sets_of(draft) {
        let path = located.path();
        if !set
            .origin
            .iter()
            .all(|c| c.is_finite() && c.abs() <= MAX_BUBBLE_EXTENT)
        {
            issues.push(Issue::new(
                format!("{path}.origin"),
                format!(
                    "must be finite and within {MAX_BUBBLE_EXTENT} of the origin on every axis"
                ),
            ));
        }
        if !set
            .span
            .iter()
            .all(|c| c.is_finite() && *c >= 0.0 && *c <= MAX_BUBBLE_EXTENT)
        {
            issues.push(Issue::new(
                format!("{path}.span"),
                format!("each component must be in [0, {MAX_BUBBLE_EXTENT}]"),
            ));
        }
        if !set.velocity.iter().all(|c| c.is_finite()) {
            issues.push(Issue::new(format!("{path}.velocity"), "must be finite"));
        }
        if !(1..=MAX_PARTICLE_COUNT).contains(&set.count) {
            issues.push(Issue::new(
                format!("{path}.count"),
                format!("must be in 1..={MAX_PARTICLE_COUNT}, got {}", set.count),
            ));
        }
        if !(set.duration.is_finite() && set.duration > 0.0 && set.duration <= MAX_SKY_RADIUS) {
            issues.push(Issue::new(
                format!("{path}.duration"),
                format!(
                    "must be finite and in (0, {}], got {}",
                    format_f64(MAX_SKY_RADIUS),
                    format_f64(set.duration)
                ),
            ));
        }
    }
}

/// The flat-slice spacetime of the scene's warp bubbles, sculpted lobes,
/// and/or comoving voyage frame, when the scene has any: `None` without any,
/// or when an entity failed to parse or a lobe's own dials are out of range
/// (their rule reports them); `Err` when the lobes' clocks stop where they
/// overlap.
fn flat_slice(draft: &Draft) -> Option<Result<FlatSlice, metric::BubbleError>> {
    let lobes: Vec<_> = flat_slice_lobes_of(draft).collect();
    let voyage_list: Vec<_> = voyages(draft).collect();
    if !draft.entities_complete || lobes.len() > MAX_BUBBLES || voyage_list.len() > 1 {
        return None;
    }
    let bg = match voyage_list.first() {
        Some((_, v)) => {
            let speed = norm(&v.velocity);
            if !(speed.is_finite() && speed <= MAX_BUBBLE_SPEED) {
                return None;
            }
            v.background_shift()
        }
        None => [0.0; 3],
    };
    if (lobes.is_empty() && bg == [0.0; 3])
        || lobes
            .iter()
            .any(|(l, lobe)| !lobe.issues(&l.path()).is_empty())
    {
        return None;
    }
    let metric: Vec<_> = lobes.iter().map(|(_, lobe)| lobe.metric()).collect();
    Some(FlatSlice::with_background_shift(&metric, bg))
}

/// View direction, up vector and field of view.
fn camera_view(draft: &Draft, issues: &mut Vec<Issue>) {
    let Some(camera) = &draft.camera else {
        return;
    };
    let forward = sub(&camera.look_at, &camera.position);
    let forward_len = norm(&forward);
    if !(forward_len > 0.0 && forward_len.is_finite()) {
        issues.push(Issue::new(
            "camera.look_at",
            format!(
                "must differ from camera.position (the view direction is look_at − position), got look_at − position = {}",
                format_vec(&forward)
            ),
        ));
    } else {
        let up_len = norm(&camera.up);
        if !(up_len > 0.0 && up_len.is_finite()) {
            issues.push(Issue::new("camera.up", "must be a non-zero vector"));
        } else {
            let sine = norm(&cross(
                &div(&camera.up, up_len),
                &div(&forward, forward_len),
            ));
            if !(sine > PARALLEL_SINE) {
                issues.push(Issue::new(
                    "camera.up",
                    format!(
                        "must not be parallel to the view direction look_at − position = {}",
                        format_vec(&forward)
                    ),
                ));
            }
        }
    }
    let fov = camera.vertical_fov_deg;
    if !(fov > 0.0 && fov < 180.0) {
        issues.push(Issue::new(
            "camera.vertical_fov_deg",
            format!("must be in (0, 180) degrees, got {}", format_f64(fov)),
        ));
    }
}

fn camera_image(draft: &Draft, issues: &mut Vec<Issue>) {
    let Some(camera) = &draft.camera else {
        return;
    };
    for (field, value) in [("width", camera.width), ("height", camera.height)] {
        if !(1..=MAX_IMAGE_SIDE).contains(&value) {
            issues.push(Issue::new(
                format!("camera.{field}"),
                format!("must be in 1..={MAX_IMAGE_SIDE} pixels, got {value}"),
            ));
        }
    }
}

/// The camera needs a static observer (strictly outside the horizon, and
/// where no warp bubble's flow outruns light), stands on one side of a
/// wormhole's throat and must start inside the sky
/// sphere, which must enclose the bubbles.
fn camera_placement(draft: &Draft, issues: &mut Vec<Issue>) {
    let (Some(camera), Some(sky)) = (&draft.camera, &draft.sky) else {
        return;
    };
    let distance = radius(&camera.position);
    if let Some((_, bh)) = black_holes(draft).next()
        && draft.entities_complete
        && bh.mass.is_finite()
        && bh.mass > 0.0
    {
        if bh.spin == 0.0 {
            let r_h = 2.0 * bh.mass;
            if !(distance > r_h) {
                issues.push(Issue::new(
                    "camera.position",
                    format!(
                        "must lie strictly outside the horizon r = 2M = {}, got |position| = {}",
                        format_f64(r_h),
                        format_f64(distance)
                    ),
                ));
            }
        } else if bh.spin.is_finite() && bh.spin.abs() < 1.0 {
            let kerr = metric::Kerr::new(
                bh.mass,
                bh.spin * bh.mass,
                metric::KerrSchildOrientation::Outgoing,
            );
            let [x, y, z] = camera.position;
            if kerr.stationarity_frame(&[camera.time, x, y, z]).is_none() {
                issues.push(Issue::new(
                    "camera.position",
                    format!(
                        "must lie strictly outside the Kerr ergosphere (where a static observer exists, g_tt < 0), got |position| = {}",
                        format_f64(distance)
                    ),
                ));
            }
        }
    }
    if let Some((_, w)) = wormholes(draft).next()
        && w.throat_radius.is_finite()
        && !(distance >= w.throat_radius)
    {
        issues.push(Issue::new(
            "camera.position",
            format!(
                "must be at least the wormhole's throat_radius {} from the origin (the throat itself: beyond it, set camera_side to the other side), got |position| = {}",
                format_f64(w.throat_radius),
                format_f64(distance)
            ),
        ));
    }
    if let Some((_, w)) = wormholes(draft).next()
        && w.mass.is_some_and(|m| m.is_finite() && m > 0.0)
        && w.throat_radius.is_finite()
        && distance >= w.throat_radius
        && let Some(horizon) = w.metric().black_bounce().and_then(|b| b.horizon())
        && !(distance > w.throat_radius + horizon)
    {
        issues.push(Issue::new(
            "camera.position",
            format!(
                "must lie strictly outside the black bounce's horizon, {} from the origin, got |position| = {}",
                format_f64(w.throat_radius + horizon),
                format_f64(distance)
            ),
        ));
    }
    if let Some((_, w)) = wormholes(draft).next()
        && w.throat_radius.is_finite()
        && distance >= w.throat_radius
        && w.camera_side == WormholeSide::Far
        && let Some((what, at, nearest)) = match w.destination {
            WormholeDestination::GasGiant => {
                Some(("gas giant's surface", GAS_GIANT_AT, GAS_GIANT_RADIUS))
            }
            WormholeDestination::BlackHole => {
                Some(("black hole", BLACK_HOLE_AT, BLACK_HOLE_NEAREST))
            }
            _ => None,
        }
    {
        let [x, y, z] = camera.position;
        let place = w.metric().flat_place(&[0.0, x, y, z]);
        let away = (0..3)
            .map(|i| (place[i] / w.throat_radius - at[i]).powi(2))
            .sum::<f64>()
            .sqrt();
        if away < nearest {
            issues.push(Issue::new(
                "camera.position",
                format!(
                    "is too near the {what}: the camera must be at least {} throat radii from its centre, got {}",
                    format_f64(nearest),
                    format_f64(away)
                ),
            ));
        }
    }
    if let Some((_, w)) = wormholes(draft).next()
        && w.throat_radius.is_finite()
        && w.throat_radius > 0.0
        && w.destination == WormholeDestination::BlackHole
    {
        // Rays end on the sky sphere: it must hold the hole with its disk.
        let reach = w.throat_radius * (radius(&BLACK_HOLE_AT) + BLACK_HOLE_DISK_OUTER_RADIUS);
        if !(reach < sky.r_sky) {
            issues.push(Issue::new(
                "sky.r_sky",
                format!(
                    "must exceed the reach of the black hole's disk beyond the wormhole, {}, got {}",
                    format_f64(reach),
                    format_f64(sky.r_sky)
                ),
            ));
        }
    }
    if let Some((_, w)) = wormholes(draft).next()
        && w.mass.is_some_and(|m| m.is_finite() && m > 0.0)
        && w.throat_radius.is_finite()
        && let Some(b) = w.metric().black_bounce()
        && !b.has_horizon()
        && !(w.throat_radius + b.light_ring() < sky.r_sky)
    {
        // Between them light circles for ever, unless a sky stood in its way.
        issues.push(Issue::new(
            "sky.r_sky",
            format!(
                "must exceed the reach of the black bounce's light rings, {}, got {}",
                format_f64(w.throat_radius + b.light_ring()),
                format_f64(sky.r_sky)
            ),
        ));
    }
    if !(distance < sky.r_sky) {
        issues.push(Issue::new(
            "camera.position",
            format!(
                "must lie inside the sky sphere r_sky = {}, got |position| = {}",
                format_f64(sky.r_sky),
                format_f64(distance)
            ),
        ));
    }
    if let Some(Ok(slice)) = flat_slice(draft) {
        let [x, y, z] = camera.position;
        let event = [camera.time, x, y, z];
        // A slice without bubbles is a voyage's uniform boost: its speed
        // rule (voyage_entities) says what is wrong, in its own words.
        let bubbled = flat_slice_lobes_of(draft).next().is_some();
        let outside_observer = voyages(draft)
            .next()
            .and_then(|(_, v)| v.observer_velocity());
        if bubbled {
            if let Some(obs_v) = outside_observer {
                // Outside camera at rest in external coordinates: u' ∝ (1, β_∞)
                // in comoving coordinates, so -g'(ξ', ξ') = α² − |β_bubbles|²
                // where β_bubbles = β' − β_∞ (exact unit timelike outside every
                // bubble at any speed, including superluminal bubbles).
                let g = slice.metric(&event);
                let xi = [1.0, obs_v[0], obs_v[1], obs_v[2]];
                let norm2 = -metric::inner(&g, &xi, &xi);
                let beta_total = [-g[0][1], -g[0][2], -g[0][3]];
                let beta_sq = beta_total[0] * beta_total[0]
                    + beta_total[1] * beta_total[1]
                    + beta_total[2] * beta_total[2];
                let alpha_sq = (-g[0][0] + beta_sq).max(0.0);
                let beta_bub = [
                    beta_total[0] - obs_v[0],
                    beta_total[1] - obs_v[1],
                    beta_total[2] - obs_v[2],
                ];
                let beta_bub_f32 = beta_bub.map(|c| c as f32);
                let beta_bub_sq_f32 = beta_bub_f32[0] * beta_bub_f32[0]
                    + beta_bub_f32[1] * beta_bub_f32[1]
                    + beta_bub_f32[2] * beta_bub_f32[2];
                let alpha_sq_f32 = alpha_sq as f32;
                if !(norm2 > 0.0 && norm2.is_finite()) {
                    issues.push(Issue::new(
                        "camera.position",
                        "outside camera cannot stand still here: the passing bubble's shift outruns light at this point; move the camera outside the bubble's path",
                    ));
                } else if !(alpha_sq_f32 - beta_bub_sq_f32
                    > STATIC_OBSERVER_MARGIN as f32 * alpha_sq_f32)
                {
                    issues.push(Issue::new(
                        "camera.position",
                        format!(
                            "outside observer is too close to the bubble's light barrier for f32 GPU precision (1 − |β_bubble|²/α² must exceed {STATIC_OBSERVER_MARGIN})"
                        ),
                    ));
                }
            } else if slice.stationarity_frame(&event).is_none() {
                issues.push(Issue::new(
                    "camera.position",
                    "has no static observer: space in a warp bubble streams at least as fast as light here (|β| ≥ α), so no camera can stand still; move it out of the bubble's flow",
                ));
            } else {
                // Also verify the static-observer margin survives f32 packing
                // (so u and forward do not cancel to a null-zero vector on the GPU).
                let g = slice.metric(&event);
                let beta = [-g[0][1], -g[0][2], -g[0][3]];
                let beta_sq = beta[0] * beta[0] + beta[1] * beta[1] + beta[2] * beta[2];
                let alpha_sq = (-g[0][0] + beta_sq).max(0.0);
                let beta_f32 = beta.map(|c| c as f32);
                let beta_sq_f32 = beta_f32[0] * beta_f32[0]
                    + beta_f32[1] * beta_f32[1]
                    + beta_f32[2] * beta_f32[2];
                let alpha_sq_f32 = alpha_sq as f32;
                if !(alpha_sq_f32 - beta_sq_f32 > STATIC_OBSERVER_MARGIN as f32 * alpha_sq_f32) {
                    issues.push(Issue::new(
                        "camera.position",
                        format!("static observer is too close to the light barrier for f32 GPU precision (1 − |β|²/α² must exceed {STATIC_OBSERVER_MARGIN})"),
                    ));
                }
            }
        }
        // Beyond the support spheres spacetime is flat: the sky sphere
        // must lie there.
        let reach = flat_slice_lobes_of(draft)
            .enumerate()
            .map(|(i, (_, lobe))| radius(&lobe.centre()) + slice.support_radius(i))
            .fold(0.0, f64::max);
        if !(reach < sky.r_sky) {
            issues.push(Issue::new(
                "sky.r_sky",
                format!(
                    "must exceed every warp bubble's reach from the origin, {} m",
                    format_f64(reach)
                ),
            ));
        }
    }
}

fn too_small(path: String, length: f64) -> Issue {
    Issue::new(
        path,
        format!(
            "must be at least {} (smaller lengths underflow in the f32 GPU integrator), got {}",
            format_f64(MIN_LENGTH),
            format_f64(length)
        ),
    )
}

/// Whether `name` can name an asset file: a BLAKE3 hash as 64 lowercase
/// hexadecimal digits.
fn is_asset_hash(name: &str) -> bool {
    name.len() == 64
        && name
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A picture sky names its picture by hash, and shares its scene with
/// nothing that paints over the sky in the GPU column's own pass: the
/// picture is filtered after the rays end (`render::sky_image`), so an
/// accretion disk, a lattice, a voyage or a desert cannot lie in front of
/// it yet. A wormhole paints the two skies it joins itself.
fn sky_image(draft: &Draft, issues: &mut Vec<Issue>) {
    let Some(sky) = &draft.sky else {
        return;
    };
    let SkyPattern::Image(image) = &sky.pattern else {
        return;
    };
    if !is_asset_hash(&image.asset) {
        issues.push(Issue::new(
            "sky.pattern.image.asset",
            "must be a BLAKE3 hash: 64 lowercase hexadecimal digits",
        ));
    }
    for located in &draft.entities {
        let what = match &located.entity {
            Entity::BlackHole(bh) if bh.disk.is_some() => "an accretion disk",
            Entity::Hull(_) => "a hull",
            Entity::Environment(_) => "an environment",
            Entity::Voyage(_) => "a voyage",
            Entity::Lattice(_) => "a lattice",
            Entity::Wormhole(_) => "a wormhole",
            Entity::BlackHole(_)
            | Entity::ChargedBlackHole(_)
            | Entity::WarpBubble(_)
            | Entity::ShiftLobe(_)
            | Entity::LapseLobe(_)
            | Entity::TestParticleSet(_) => continue,
        };
        issues.push(Issue::new(
            located.path(),
            format!("a picture sky (sky.pattern.image) cannot share a scene with {what} yet"),
        ));
    }
}

fn sky_radius(draft: &Draft, issues: &mut Vec<Issue>) {
    let Some(sky) = &draft.sky else {
        return;
    };
    let r_sky = sky.r_sky;
    if !(r_sky > 0.0 && r_sky <= MAX_SKY_RADIUS) {
        issues.push(Issue::new(
            "sky.r_sky",
            format!(
                "must be in (0, {}], got {}",
                format_f64(MAX_SKY_RADIUS),
                format_f64(r_sky)
            ),
        ));
    } else if r_sky < MIN_LENGTH {
        issues.push(too_small("sky.r_sky".to_owned(), r_sky));
    } else if let Some(r_h) = horizon_radius(draft)
        && !(r_sky > r_h)
    {
        issues.push(Issue::new(
            "sky.r_sky",
            format!(
                "must exceed the horizon radius 2M = {}, got {}",
                format_f64(r_h),
                format_f64(r_sky)
            ),
        ));
    }
}

fn oracle_settings(draft: &Draft, issues: &mut Vec<Issue>) {
    let Some(oracle) = &draft.oracle else {
        return;
    };
    let mut step_tolerances_valid = true;
    for (field, value) in [("rtol", oracle.rtol), ("atol", oracle.atol)] {
        if !(value > 0.0 && value <= MAX_TOLERANCE) {
            step_tolerances_valid = false;
            issues.push(Issue::new(
                format!("oracle.{field}"),
                format!(
                    "must be in (0, {}], got {}",
                    format_f64(MAX_TOLERANCE),
                    format_f64(value)
                ),
            ));
        }
    }
    let delta = oracle.capture_delta;
    if !(delta > 0.0 && delta < 0.5) {
        issues.push(Issue::new(
            "oracle.capture_delta",
            format!("must be in (0, 0.5), got {}", format_f64(delta)),
        ));
    }
    if oracle.max_steps < 1 {
        issues.push(Issue::new(
            "oracle.max_steps",
            format!("must be at least 1, got {}", oracle.max_steps),
        ));
    }
    let tolerance = oracle.null_tolerance;
    let step_tolerance = oracle.rtol.max(oracle.atol);
    if !(tolerance > 0.0 && tolerance.is_finite()) {
        issues.push(Issue::new(
            "oracle.null_tolerance",
            format!("must be finite and > 0, got {}", format_f64(tolerance)),
        ));
    } else if step_tolerances_valid && tolerance < NULL_TOLERANCE_FACTOR * step_tolerance {
        // The constraint drift of an accurate ray grows with the step count
        // times the step tolerance; a tighter limit flags correct rays.
        issues.push(Issue::new(
            "oracle.null_tolerance",
            format!(
                "must be at least {} × max(rtol, atol) = {}, got {}",
                format_f64(NULL_TOLERANCE_FACTOR),
                format_f64(NULL_TOLERANCE_FACTOR * step_tolerance),
                format_f64(tolerance)
            ),
        ));
    }
}

/// The draft's entities that `pick` takes, each with its location.
fn entities_of<'a, T>(
    draft: &'a Draft,
    pick: impl Fn(&'a Entity) -> Option<T>,
) -> impl Iterator<Item = (&'a LocatedEntity, T)> {
    draft
        .entities
        .iter()
        .filter_map(move |located| pick(&located.entity).map(|t| (located, t)))
}

fn black_holes(draft: &Draft) -> impl Iterator<Item = (&LocatedEntity, &BlackHole)> {
    entities_of(draft, |e| match e {
        Entity::BlackHole(bh) => Some(bh),
        _ => None,
    })
}

fn hulls(draft: &Draft) -> impl Iterator<Item = (&LocatedEntity, &Hull)> {
    entities_of(draft, |e| match e {
        Entity::Hull(hull) => Some(hull),
        _ => None,
    })
}

fn flat_slice_lobes_of(draft: &Draft) -> impl Iterator<Item = (&LocatedEntity, LobeRef<'_>)> {
    entities_of(draft, |e| match e {
        Entity::WarpBubble(b) => Some(LobeRef::WarpBubble(b)),
        Entity::ShiftLobe(s) => Some(LobeRef::ShiftLobe(s)),
        Entity::LapseLobe(l) => Some(LobeRef::LapseLobe(l)),
        _ => None,
    })
}

fn test_particle_sets_of(
    draft: &Draft,
) -> impl Iterator<Item = (&LocatedEntity, &TestParticleSet)> {
    entities_of(draft, |e| match e {
        Entity::TestParticleSet(set) => Some(set),
        _ => None,
    })
}

fn environments(draft: &Draft) -> impl Iterator<Item = (&LocatedEntity, &Environment)> {
    entities_of(draft, |e| match e {
        Entity::Environment(environment) => Some(environment),
        _ => None,
    })
}

fn voyages(draft: &Draft) -> impl Iterator<Item = (&LocatedEntity, &Voyage)> {
    entities_of(draft, |e| match e {
        Entity::Voyage(voyage) => Some(voyage),
        _ => None,
    })
}

fn lattices(draft: &Draft) -> impl Iterator<Item = (&LocatedEntity, &Lattice)> {
    entities_of(draft, |e| match e {
        Entity::Lattice(lattice) => Some(lattice),
        _ => None,
    })
}

fn wormholes(draft: &Draft) -> impl Iterator<Item = (&LocatedEntity, &Wormhole)> {
    entities_of(draft, |e| match e {
        Entity::Wormhole(wormhole) => Some(wormhole),
        _ => None,
    })
}

/// The horizon radius 2M of the scene's black hole, 0 for flat spacetime;
/// `None` when an entity failed to parse (the radius is then unknown).
fn horizon_radius(draft: &Draft) -> Option<f64> {
    if !draft.entities_complete {
        return None;
    }
    Some(
        black_holes(draft)
            .map(|(_, bh)| 2.0 * bh.mass)
            .next()
            .unwrap_or(0.0),
    )
}

fn sub(a: &[f64; 3], b: &[f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `a / s`. Dividing, not multiplying by 1/s, which overflows to infinity
/// for a subnormal `s`.
fn div(a: &[f64; 3], s: f64) -> [f64; 3] {
    [a[0] / s, a[1] / s, a[2] / s]
}

fn cross(a: &[f64; 3], b: &[f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Euclidean norm, scaled so that components near f64::MAX do not overflow.
fn norm(a: &[f64; 3]) -> f64 {
    let largest = a.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
    if largest == 0.0 || !largest.is_finite() {
        return largest;
    }
    let sum: f64 = a.iter().map(|c| (c / largest) * (c / largest)).sum();
    largest * sum.sqrt()
}

/// The camera's distance from the origin as the oracle computes it
/// (`metric::spatial_norm`), so both compare the same value with the horizon
/// and the sky radius, to the bit. [`norm`] can differ from it in the last
/// digit. Where the sum of squares overflows (components beyond about
/// 1e154, far outside any sky sphere) the scaled norm stands in, for a
/// readable message.
fn radius(p: &[f64; 3]) -> f64 {
    let r = metric::spatial_norm(&[0.0, p[0], p[1], p[2]]);
    if r.is_finite() { r } else { norm(p) }
}

fn format_vec(a: &[f64; 3]) -> String {
    format!(
        "[{}, {}, {}]",
        format_f64(a[0]),
        format_f64(a[1]),
        format_f64(a[2])
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn norm_survives_huge_components() {
        let n = norm(&[1e300, 1e300, 0.0]);
        assert!(n.is_finite());
        assert!((n / 1e300 - 2f64.sqrt()).abs() < 1e-15);
        assert_eq!(norm(&[0.0, 0.0, 0.0]), 0.0);
        assert_eq!(norm(&[3.0, 4.0, 0.0]), 5.0);
    }
}
