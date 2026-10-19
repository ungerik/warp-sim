//! Validation rules over a parsed [`Draft`].
//!
//! Each rule is a plain function that appends every failure it finds; the
//! validator runs all of them and never stops at the first. A rule whose
//! inputs failed to parse returns without reporting (the parse error already
//! names the path). Adding a check is adding a function to [`RULES`]: the
//! milestone-3 "summed lapse not positive" check for lapse lobes is one such
//! function (it cannot fail for milestone-1 entities, see the tests).
//!
//! Every comparison is written as `!(valid condition)` so a NaN produced by
//! arithmetic on extreme inputs fails the check instead of passing it.

use std::collections::HashMap;

use crate::error::Issue;
use crate::format_f64;
use crate::model::{BlackHole, Entity};
use crate::parse::{Draft, LocatedEntity};

type Rule = fn(&Draft, &mut Vec<Issue>);

/// Every rule, in report order.
const RULES: &[Rule] = &[
    entity_ids,
    black_hole_count,
    black_hole_parameters,
    camera_view,
    camera_image,
    camera_placement,
    sky_radius,
    oracle_settings,
];

/// Largest image side in pixels.
pub const MAX_IMAGE_SIDE: u32 = 16_384;

/// Largest step-control tolerance (`rtol`, `atol`).
pub const MAX_TOLERANCE: f64 = 1e-3;

/// Largest accepted `sky.r_sky` (the oracle enforces the same bound). The
/// GPU integrator works in f32, whose `length(x)` = √(x·x) overflows near
/// 1.8e19, so the sky sphere stays far below that.
pub const MAX_SKY_RADIUS: f64 = 1e16;

/// Smallest accepted black-hole mass and sky radius (the oracle enforces the
/// same bound). The integrator's step limits scale with the scene, but the
/// GPU integrator works in f32, whose r·r falls below the smallest normal
/// f32 (about 1.2e-38) for r below about 1e-19, so lengths stay far above
/// that, as [`MAX_SKY_RADIUS`] stays far below the overflow.
pub const MIN_LENGTH: f64 = 1e-16;

/// `up` counts as parallel to the view direction when the sine of the angle
/// between them is at most this.
const PARALLEL_SINE: f64 = 1e-9;

/// `oracle.null_tolerance` must be at least this multiple of the step
/// tolerance (the oracle's `Job::new` enforces the same rule).
pub const NULL_TOLERANCE_FACTOR: f64 = 1e3;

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
    let mut first: Option<String> = None;
    for (located, _) in black_holes(draft) {
        match &first {
            None => first = Some(located.path()),
            Some(first) => issues.push(Issue::new(
                located.path(),
                format!("at most one black_hole per scene in milestone 1, already have {first}"),
            )),
        }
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
        if !(bh.spin == 0.0) {
            issues.push(Issue::new(
                format!("{path}.spin"),
                format!(
                    "must be 0 in milestone 1 (spinning Kerr black holes arrive in milestone 2), got {}",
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
    }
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

/// The camera needs a static observer (strictly outside the horizon) and
/// must start inside the sky sphere.
fn camera_placement(draft: &Draft, issues: &mut Vec<Issue>) {
    let (Some(camera), Some(sky)) = (&draft.camera, &draft.sky) else {
        return;
    };
    let distance = radius(&camera.position);
    if let Some(r_h) = horizon_radius(draft)
        && r_h > 0.0
        && !(distance > r_h)
    {
        issues.push(Issue::new(
            "camera.position",
            format!(
                "must lie strictly outside the horizon r = 2M = {}, got |position| = {}",
                format_f64(r_h),
                format_f64(distance)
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
    for (field, value) in [("rtol", oracle.rtol), ("atol", oracle.atol)] {
        if !(value > 0.0 && value <= MAX_TOLERANCE) {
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
    let step_tolerances_valid = [oracle.rtol, oracle.atol]
        .iter()
        .all(|&v| v > 0.0 && v <= MAX_TOLERANCE);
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

fn black_holes(draft: &Draft) -> impl Iterator<Item = (&LocatedEntity, &BlackHole)> {
    draft.entities.iter().map(|located| match &located.entity {
        Entity::BlackHole(bh) => (located, bh),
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

/// The camera's distance from the origin as the oracle computes it: the
/// expression of `metric::spatial_norm` (this crate does not depend on
/// `metric`), so both compare the same value with the horizon and the sky
/// radius, to the bit. [`norm`] can differ from it in the last digit. Where
/// the sum of squares overflows (components beyond about 1e154, far outside
/// any sky sphere) the scaled norm stands in, for a readable message.
fn radius(p: &[f64; 3]) -> f64 {
    let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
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
