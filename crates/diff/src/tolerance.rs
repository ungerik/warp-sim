//! The GPU column's step tolerance, chosen from the pixel size.
//!
//! The f32 column's sky-direction error is an angle, so the same tolerance
//! that keeps a small image under the acceptance line misses it on a large
//! one, whose pixels are smaller. The error is largest just outside the
//! critical mask, on rays that pass close to the photon sphere: the
//! deflection's sensitivity to the impact parameter is dα/db ≈ 1/(b − b_c)
//! ([Bozza 2002](https://arxiv.org/abs/gr-qc/0208075)), so whatever error
//! the integrator makes along a ray is multiplied by about M/(b − b_c) by
//! the time it leaves (b − b_c ≈ (b_c/6M) d² for a closest approach
//! d = r_min − 3M above the photon sphere). The error atlas
//! (`docs/validation.md`, "The error atlas") measures
//!
//! ```text
//!   θ(r_min) ≈ (A · tol + B) · M / (b(r_min) − b_c)     A = ERROR_PER_TOLERANCE, B = ERROR_FLOOR
//! ```
//!
//! with the step tolerance `tol` (rtol = atol): the integration error, and
//! a floor that f32 rounding leaves however small the tolerance. A and B
//! belong to the integrator; the critical mask decides where the law is
//! judged, at its edge r_min = 3M(1 + ε_crit), where θ_edge = K · tol + F.
//! The column takes the largest tolerance that keeps θ_edge at half the
//! line in the frame's smallest pixel angle (its corners), clamped to
//! [`render::MIN_TOLERANCE`, `MAX_TOLERANCE`]. Where even the smallest
//! tolerance cannot, the f32 floor is reached: the prediction says so
//! ([`Choice::floor_limited`]) and the oracle remains the reference.

use render::{GpuSettings, MIN_TOLERANCE};
use serde::{Deserialize, Serialize};

use crate::acceptance::{ACCEPTANCE_LINE_PX, EPSILON_CRIT, Geometry};

/// A: the angular error per unit of tolerance, times (b − b_c)/M, in
/// radians. Fitted where the law is tightest, on the rays just outside
/// r_min = 3.15 M (the error atlas's first run, with ε_crit = 0.05): it
/// follows the measurements' shape from there to the photon sphere, and at
/// the current mask's edge (3.3 M) it bounds every judged measurement (the
/// page's claims fail if one exceeds it, `Atlas::law_violations`).
pub const ERROR_PER_TOLERANCE: f64 = 20.6;

/// B: what f32 rounding leaves however small the tolerance, times
/// (b − b_c)/M, in radians: the intercept of the same fit, rounded up.
pub const ERROR_FLOOR: f64 = 3.43e-6;

/// The loosest tolerance the column uses: `GpuSettings::default`'s. Looser
/// saves little (34 steps per ray at 10⁻⁶ on the black-hole scene).
pub const MAX_TOLERANCE: f64 = 1e-6;

/// The share of the acceptance line the integration error is aimed at;
/// the rest is margin for scenes the atlas has not measured.
pub const TARGET_SHARE_OF_LINE: f64 = 0.5;

/// The tolerance chosen for a frame and what it predicts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    /// rtol = atol = the chosen tolerance; the other settings default.
    pub tolerance: f64,
    /// The frame's smallest pixel angle in radians.
    pub pixel_angle: f64,
    /// θ_edge for the chosen tolerance in that pixel angle: the largest
    /// displacement the measured law predicts outside the mask, wherever
    /// the photon ring falls in the frame. 0 in flat space (no mask edge).
    pub predicted_px: f64,
}

impl Choice {
    /// The f32 column's settings for this choice.
    pub fn settings(&self) -> GpuSettings {
        GpuSettings {
            rtol: self.tolerance,
            atol: self.tolerance,
            ..GpuSettings::default()
        }
    }

    /// Whether the predicted error reaches the acceptance line even at the
    /// smallest tolerance: f32 cannot render the photon ring's
    /// neighbourhood to the line at this pixel size.
    pub fn floor_limited(&self) -> bool {
        self.predicted_px >= ACCEPTANCE_LINE_PX
    }
}

/// The impact parameter of the Schwarzschild null geodesic whose closest
/// approach is `r_min` (outside the photon sphere): b = r^{3/2} / √(r − 2M).
pub fn impact_parameter(r_min: f64, mass: f64) -> f64 {
    r_min * (r_min / (r_min - 2.0 * mass)).sqrt()
}

/// The angular error the law predicts for a ray of closest approach
/// `r_min` around a hole of `mass`, in radians: (A · tol + B) · M /
/// (b − b_c). It grows without bound towards the photon sphere.
pub fn predicted_error(tolerance: f64, r_min: f64, mass: f64) -> f64 {
    let bc = 3.0 * 3f64.sqrt() * mass;
    (ERROR_PER_TOLERANCE * tolerance + ERROR_FLOOR) * mass / (impact_parameter(r_min, mass) - bc)
}

/// M / (b − b_c) at the mask's edge, r_min = 3M(1 + ε_crit): the factor
/// that turns A and B into the edge's K and F.
pub fn edge_sensitivity() -> f64 {
    let bc = 3.0 * 3f64.sqrt();
    1.0 / (impact_parameter(3.0 * (1.0 + EPSILON_CRIT), 1.0) - bc)
}

/// Where the mask around a charged hole of mass 1 (or several of that total
/// mass) ends, as a distance from the hole: a ray passing there has the same
/// (b − b_c)/M as one at the edge of the Schwarzschild mask, so the error
/// law gives both edges the same bound. (The deflection of the charged hole
/// grows √2 times as fast towards b_c, so its true error there is up to
/// about 1.4 times the bound: 0.35 px at the target of 0.25 px, still under
/// the acceptance line.) The charged hole's ray of closest approach
/// ρ has b = (1 + 1/ρ)² ρ = ρ + 2 + 1/ρ and b_c = 4 at ρ = 1, so
/// ρ + 1/ρ = 2 + (b − b_c).
pub fn charged_mask_radius() -> f64 {
    let half = 1.0 + 0.5 / edge_sensitivity();
    half + (half * half - 1.0).sqrt()
}

/// K: the angular error just outside the mask per unit of tolerance (rad).
pub fn edge_error_per_tolerance() -> f64 {
    ERROR_PER_TOLERANCE * edge_sensitivity()
}

/// F: what f32 rounding leaves just outside the mask (rad).
pub fn edge_error_floor() -> f64 {
    ERROR_FLOOR * edge_sensitivity()
}

/// The predicted angular error just outside the mask, in radians, for step
/// tolerance `tolerance`: θ_edge = K · tol + F, the largest the law allows
/// on a judged pixel.
pub fn edge_error(tolerance: f64) -> f64 {
    edge_error_per_tolerance() * tolerance + edge_error_floor()
}

/// The tolerance [`choose`] gives for `geometry` here, when `recorded` (a
/// tolerance read from the evidence) is not it; `None` when it is. Equal
/// means equal up to the last bits, which another platform's `tan` may
/// round differently (the evidence is generated on one machine and checked
/// on CI's).
pub fn mismatch(recorded: f64, geometry: &Geometry) -> Option<f64> {
    let chosen = choose(geometry).tolerance;
    ((recorded - chosen).abs() > 1e-12 * chosen).then_some(chosen)
}

/// Whether `recorded` is the tolerance [`choose`] gives for `geometry`
/// (see [`mismatch`]).
pub fn is_chosen(recorded: f64, geometry: &Geometry) -> bool {
    mismatch(recorded, geometry).is_none()
}

/// The tolerance for the frame `geometry` describes. Flat space has no
/// photon sphere: the loosest tolerance keeps its error far below the line.
///
/// The frame's smallest pixel, in its corners, sets the tolerance, although
/// the error the law bounds sits on the ring just outside the mask: where
/// that ring falls in the frame depends on the camera and the metric, and
/// the corner holds for all of them, at the price of some steps (about 16 %
/// more per ray at full HD for the black-hole scene, where the ring's pixels
/// are 2.3 times the corner's).
pub fn choose(geometry: &Geometry) -> Choice {
    let pixel_angle = geometry.smallest_pixel_angle();
    if geometry.mass == 0.0 {
        return Choice {
            tolerance: MAX_TOLERANCE,
            pixel_angle,
            predicted_px: 0.0,
        };
    }
    let target = TARGET_SHARE_OF_LINE * ACCEPTANCE_LINE_PX * pixel_angle;
    let wanted = (target - edge_error_floor()) / edge_error_per_tolerance();
    // A target below the floor gives a negative (or NaN) wish: the smallest
    // tolerance is then the best the column can do.
    let tolerance = if wanted >= MIN_TOLERANCE {
        wanted.min(MAX_TOLERANCE)
    } else {
        MIN_TOLERANCE
    };
    Choice {
        tolerance,
        pixel_angle,
        predicted_px: edge_error(tolerance) / pixel_angle,
    }
}

#[cfg(test)]
mod tests {
    use render::GpuSettings;

    use super::*;

    // Value: protects=a tolerance recorded on one platform still counts as the chosen one on another whose tan rounds a last bit differently, while a tolerance off by more fails; fails_when=the claims compare tolerances exactly again (CI on Linux recomputes what macOS recorded) or the slack grows past rounding; why_new=red-team review (the near-horizon scene's tolerance is interior, not clamped); seam=none; no_claim=which platform rounds which way
    #[test]
    fn a_recorded_tolerance_is_chosen_up_to_its_last_bits() {
        let g = Geometry {
            mass: 1.0,
            ..frame(1920, 1080, 60.0)
        };
        let t = choose(&g).tolerance;
        assert!(t > MIN_TOLERANCE && t < MAX_TOLERANCE, "interior: {t}");
        assert!(is_chosen(t, &g));
        assert!(is_chosen(f64::from_bits(t.to_bits() + 1), &g));
        assert!(is_chosen(f64::from_bits(t.to_bits() - 2), &g));
        assert!(!is_chosen(t * (1.0 + 1e-9), &g));
        assert!(!is_chosen(t / 2.0, &g));
    }

    // Value: protects=MAX_TOLERANCE is the GPU column's default tolerance, as its doc says, so 'the loosest tolerance' means the same in the CLI, the evidence page and the live canvas; fails_when=GpuSettings::default changes alone; why_new=maintainability review (two separate 1e-6 literals); seam=none; no_claim=that 1e-6 is the right default
    #[test]
    fn the_loosest_tolerance_is_the_gpu_default() {
        let d = GpuSettings::default();
        assert_eq!((d.rtol, d.atol), (MAX_TOLERANCE, MAX_TOLERANCE));
    }

    fn frame(width: u32, height: u32, vertical_fov_deg: f64) -> Geometry {
        Geometry {
            width,
            height,
            vertical_fov_deg,
            mass: 1.0,
        }
    }

    // Value: protects=the P1 rule that the GPU tolerance follows the pixel size: smaller pixels get a smaller tolerance down to the f32 limit, the prediction stays at the target share of the line until the floor, and floor_limited fires exactly when the prediction reaches the line; fails_when=the tolerance ignores the pixel angle, leaves [MIN_TOLERANCE, MAX_TOLERANCE], uses the centre pixel instead of the corner, or the prediction drops the floor; why_new=new policy; seam=none; no_claim=that K and F describe the GPU (the atlas test measures that on a GPU)
    #[test]
    fn tolerance_follows_the_smallest_pixel() {
        let mut last = f64::INFINITY;
        for (w, h) in [
            (160, 90),
            (320, 180),
            (960, 540),
            (1920, 1080),
            (3840, 2160),
        ] {
            let g = frame(w, h, 60.0);
            let c = choose(&g);
            assert_eq!(c.pixel_angle, g.pixel_angle(0, 0));
            assert!(c.pixel_angle < g.pixel_angle(w / 2, h / 2));
            assert!((MIN_TOLERANCE..=MAX_TOLERANCE).contains(&c.tolerance));
            assert!(c.tolerance <= last, "{w}x{h}");
            last = c.tolerance;
            let predicted = edge_error(c.tolerance) / c.pixel_angle;
            assert_eq!(c.predicted_px, predicted);
            if c.tolerance > MIN_TOLERANCE && c.tolerance < MAX_TOLERANCE {
                let target = TARGET_SHARE_OF_LINE * ACCEPTANCE_LINE_PX;
                assert!((predicted - target).abs() < 1e-12, "{w}x{h}: {predicted}");
            }
            assert_eq!(c.floor_limited(), predicted >= ACCEPTANCE_LINE_PX);
            assert_eq!(c.settings().rtol, c.tolerance);
            assert_eq!(c.settings().atol, c.tolerance);
            assert_eq!(c.settings().max_steps, GpuSettings::default().max_steps);
        }
        // The page's gallery frame keeps the loosest tolerance; 960×540
        // lies between the limits; neither is near the line.
        assert_eq!(choose(&frame(320, 180, 60.0)).tolerance, MAX_TOLERANCE);
        let mid = choose(&frame(960, 540, 60.0));
        assert!(mid.tolerance > MIN_TOLERANCE && mid.tolerance < MAX_TOLERANCE);
        assert!(!mid.floor_limited());
        // 4K's corners need the smallest tolerance; a 1° view of the
        // shadow's edge is below the f32 floor.
        assert_eq!(choose(&frame(3840, 2160, 60.0)).tolerance, MIN_TOLERANCE);
        let zoomed = choose(&frame(320, 180, 1.0));
        assert_eq!(zoomed.tolerance, MIN_TOLERANCE);
        assert!(zoomed.floor_limited());
        // A thumbnail keeps the loosest tolerance.
        assert_eq!(choose(&frame(64, 36, 60.0)).tolerance, MAX_TOLERANCE);
    }

    #[test]
    fn flat_space_keeps_the_loosest_tolerance() {
        let g = Geometry {
            mass: 0.0,
            ..frame(3840, 2160, 60.0)
        };
        let c = choose(&g);
        assert_eq!((c.tolerance, c.predicted_px), (MAX_TOLERANCE, 0.0));
        assert!(!c.floor_limited());
    }

    // Value: protects=the law the photon-ring chart draws and the policy judges by: θ_edge is the law at the mask's edge, smaller outside it and growing as 1/(b − b_c) inside, scale-free in the mass; fails_when=the impact parameter or the edge radius is wrong, or K and F stop being the law at the edge; why_new=new; seam=none; no_claim=that the GPU follows it (the atlas measures that)
    #[test]
    fn edge_error_is_the_law_at_the_mask_edge() {
        let bc = 3.0 * 3f64.sqrt();
        assert!((impact_parameter(3.0, 1.0) - bc).abs() < 1e-12);
        assert!((impact_parameter(1e6, 1.0) - 1e6).abs() < 1.01);
        let edge = 3.0 * (1.0 + EPSILON_CRIT);
        let tol = 1e-6;
        assert!((predicted_error(tol, edge, 1.0) - edge_error(tol)).abs() < 1e-15);
        assert!((edge_error(0.0) - edge_error_floor()).abs() < 1e-18);
        assert!(predicted_error(tol, 4.0, 1.0) < edge_error(tol));
        assert!(predicted_error(tol, 3.01, 1.0) > 10.0 * edge_error(tol));
        // b − b_c ≈ (b_c / 6M) d² near the photon sphere.
        let d = 1e-3;
        let ratio = (impact_parameter(3.0 + d, 1.0) - bc) / (bc / 6.0 * d * d);
        assert!((ratio - 1.0).abs() < 1e-2, "{ratio}");
        let m = 7.0;
        assert!((predicted_error(tol, 3.3 * m, m) - predicted_error(tol, 3.3, 1.0)).abs() < 1e-15);
    }
}
