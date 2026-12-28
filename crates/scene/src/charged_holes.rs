//! Validation of `charged_black_hole` entities: the holes of a
//! Majumdar–Papapetrou spacetime (`metric::MajumdarPapapetrou`), any number
//! up to [`MAX_CHARGED_HOLES`] at rest at any positions.

pub use metric::MAX_CHARGED_HOLES;
use metric::{ChargedHole, MIN_LENGTH, MajumdarPapapetrou};

use crate::error::Issue;
use crate::format_f64;
use crate::model::{ChargedBlackHole, Entity, SkyPattern};
use crate::parse::{Draft, LocatedEntity};

/// A hole's capture sphere must be at least this fraction of the largest
/// coordinate of its centre: the f32 GPU integrator forms a ray's distance
/// from the centre as a difference of coordinates, which keeps about seven
/// digits of the coordinate, so a smaller sphere would be resolved to fewer
/// than three digits of its own radius.
pub const MIN_CAPTURE_OVER_COORDINATE: f64 = 1e-4;

fn charged_holes(draft: &Draft) -> impl Iterator<Item = (&LocatedEntity, &ChargedBlackHole)> {
    draft
        .entities
        .iter()
        .filter_map(|located| match &located.entity {
            Entity::ChargedBlackHole(hole) => Some((located, hole)),
            _ => None,
        })
}

/// The scene's Majumdar–Papapetrou spacetime: `None` without charged holes,
/// or when their parameters do not make one (rule
/// [`charged_black_holes`] says why).
pub(crate) fn spacetime(draft: &Draft) -> Option<MajumdarPapapetrou> {
    let holes: Vec<ChargedHole> = charged_holes(draft)
        .map(|(_, hole)| hole.metric())
        .collect();
    MajumdarPapapetrou::new(&holes).ok()
}

/// The rule: masses and positions, how many, what else the scene holds, and
/// where the camera and the sky sphere are.
pub(crate) fn charged_black_holes(draft: &Draft, issues: &mut Vec<Issue>) {
    let holes: Vec<_> = charged_holes(draft).collect();
    let Some((first, _)) = holes.first() else {
        if draft.entities_complete
            && draft
                .sky
                .as_ref()
                .is_some_and(|sky| sky.pattern == SkyPattern::Captor)
        {
            issues.push(Issue::new(
                "sky.pattern",
                "captor colours the shadows of charged_black_hole entities, and the scene has none",
            ));
        }
        return;
    };
    for (located, _) in holes.iter().skip(MAX_CHARGED_HOLES) {
        issues.push(Issue::new(
            located.path(),
            format!("at most {MAX_CHARGED_HOLES} charged_black_hole entities per scene"),
        ));
    }
    // The spacetime is exact only for these holes alone: no other body's
    // field adds to it.
    for located in &draft.entities {
        if !matches!(located.entity, Entity::ChargedBlackHole(_)) {
            issues.push(Issue::new(
                located.path(),
                format!(
                    "cannot share a scene with a charged_black_hole (its spacetime is exact only for charged holes alone), have {}",
                    first.path()
                ),
            ));
        }
    }
    let mut sound = true;
    for (located, hole) in &holes {
        let path = located.path();
        if !(hole.mass.is_finite() && hole.mass > 0.0) {
            issues.push(Issue::new(
                format!("{path}.mass"),
                format!("must be finite and > 0, got {}", format_f64(hole.mass)),
            ));
            sound = false;
        } else if hole.mass < MIN_LENGTH {
            issues.push(Issue::new(
                format!("{path}.mass"),
                format!(
                    "must be at least {} (smaller lengths underflow in the f32 GPU integrator), got {}",
                    format_f64(MIN_LENGTH),
                    format_f64(hole.mass)
                ),
            ));
            sound = false;
        }
    }
    for (i, (located, hole)) in holes.iter().enumerate() {
        for (other_located, other) in &holes[..i] {
            if hole.position == other.position {
                issues.push(Issue::new(
                    format!("{}.position", located.path()),
                    format!("must differ from the position of {}", other_located.path()),
                ));
                sound = false;
            }
        }
    }
    if !sound || holes.len() > MAX_CHARGED_HOLES || !draft.entities_complete {
        return;
    }
    let Some(spacetime) = spacetime(draft) else {
        return;
    };
    for (i, (located, hole)) in holes.iter().enumerate() {
        let capture = spacetime.capture_radius(i);
        let reach = hole.position.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
        if !(capture >= MIN_CAPTURE_OVER_COORDINATE * reach) {
            issues.push(Issue::new(
                format!("{}.position", located.path()),
                format!(
                    "the hole's capture sphere (radius {}) is too small against its distance from the origin for the f32 GPU integrator: move the holes closer to the origin or further apart",
                    format_f64(capture)
                ),
            ));
        }
    }
    if let Some(camera) = &draft.camera {
        for (i, (located, hole)) in holes.iter().enumerate() {
            let d: [f64; 3] = std::array::from_fn(|a| camera.position[a] - hole.position[a]);
            let distance = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if !(distance > spacetime.capture_radius(i)) {
                issues.push(Issue::new(
                    "camera.position",
                    format!(
                        "must lie outside the capture sphere of {} (radius {}), got a distance of {}",
                        located.path(),
                        format_f64(spacetime.capture_radius(i)),
                        format_f64(distance)
                    ),
                ));
            }
        }
    }
    if let Some(sky) = &draft.sky {
        // The sky sphere is centred on the origin and must enclose every
        // hole with room to spare: beyond it the rays are taken as straight.
        let reach = holes
            .iter()
            .map(|(_, hole)| {
                let p = hole.position;
                (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() + hole.mass
            })
            .fold(0.0, f64::max);
        if !(sky.r_sky > reach) {
            issues.push(Issue::new(
                "sky.r_sky",
                format!(
                    "must exceed every charged hole's distance from the origin plus its mass, {}",
                    format_f64(reach)
                ),
            ));
        }
    }
}
