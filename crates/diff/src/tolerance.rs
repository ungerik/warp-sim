//! The GPU column's step tolerance, chosen from the pixel size.
//!
//! The f32 column's sky-direction error is an angle, so the same tolerance
//! that keeps a small image under the acceptance line misses it on a large
//! one, whose pixels are smaller. The error is largest just outside the
//! critical mask, on rays that pass close to the photon sphere: a ray whose
//! closest approach is d = r_min − 3M exits with an angular error that
//! grows like 1/d², because the deflection's sensitivity to the impact
//! parameter, dα/db ≈ 1/(b − b_c), grows like that (b − b_c ≈ (b_c/6M) d²
//! near the photon sphere). At the mask's edge, d = 3M ε_crit, the error the
//! error atlas measures (`docs/validation.md`, "The error atlas") is about
//!
//! ```text
//!   θ_edge ≈ K · tol + F        K = EDGE_ERROR_PER_TOLERANCE, F = EDGE_ERROR_FLOOR_RAD
//! ```
//!
//! with the step tolerance `tol` (rtol = atol): the integration error, and
//! a floor that f32 rounding leaves however small the tolerance. The column
//! takes the largest tolerance that keeps θ_edge at half the line in the
//! frame's smallest pixel angle (its corners), clamped to
//! [`render::MIN_TOLERANCE`, `MAX_TOLERANCE`]. Where even the smallest
//! tolerance cannot, the f32 floor is reached: the prediction says so
//! ([`Choice::floor_limited`]) and the oracle remains the reference.

use render::{GpuSettings, MIN_TOLERANCE};
use serde::{Deserialize, Serialize};

use crate::acceptance::{ACCEPTANCE_LINE_PX, Geometry};

/// Angular error per unit of tolerance just outside the critical mask, in
/// radians: the slope of the atlas's tolerance sweep (about 7 × 10² to
/// 9 × 10²), raised until K · tol + F bounds every measurement with a
/// tenth to spare (the largest: 1.26 × 10⁻³ rad at 10⁻⁶, from the camera
/// 1000 M away). The atlas test fails if a measurement exceeds the bound.
pub const EDGE_ERROR_PER_TOLERANCE: f64 = 1200.0;

/// What f32 rounding leaves just outside the mask however small the
/// tolerance, in radians: the intercept of the sweep (1.7 × 10⁻⁴), rounded
/// up. At [`MIN_TOLERANCE`] the sweep measured 1.6 × 10⁻⁴ to
/// 2.9 × 10⁻⁴ rad, under the bound's 3.4 × 10⁻⁴.
pub const EDGE_ERROR_FLOOR_RAD: f64 = 2e-4;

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

/// The predicted angular error just outside the mask, in radians, for step
/// tolerance `tolerance`.
pub fn edge_error(tolerance: f64) -> f64 {
    EDGE_ERROR_PER_TOLERANCE * tolerance + EDGE_ERROR_FLOOR_RAD
}

/// The impact parameter of the Schwarzschild null geodesic whose closest
/// approach is `r_min` (outside the photon sphere): b = r^{3/2} / √(r − 2M).
pub fn impact_parameter(r_min: f64, mass: f64) -> f64 {
    r_min * (r_min / (r_min - 2.0 * mass)).sqrt()
}

/// The angular error the law predicts for a ray of closest approach
/// `r_min` around a hole of `mass`: θ_edge scaled by the deflection's
/// sensitivity to the impact parameter, 1 / (b − b_c), relative to the
/// mask's edge. Outside the mask it falls below θ_edge; inside it grows
/// without bound towards the photon sphere.
pub fn predicted_error(tolerance: f64, r_min: f64, mass: f64) -> f64 {
    let bc = 3.0 * 3f64.sqrt() * mass;
    let edge = 3.0 * mass * (1.0 + crate::acceptance::EPSILON_CRIT);
    edge_error(tolerance) * (impact_parameter(edge, mass) - bc)
        / (impact_parameter(r_min, mass) - bc)
}

/// The tolerance for the frame `geometry` describes. Flat space has no
/// photon sphere: the loosest tolerance keeps its error far below the line.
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
    let wanted = (target - EDGE_ERROR_FLOOR_RAD) / EDGE_ERROR_PER_TOLERANCE;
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
    use super::*;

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
        // The page's gallery frame: between the limits, under the line.
        let gallery = choose(&frame(320, 180, 60.0));
        assert!(gallery.tolerance > MIN_TOLERANCE && gallery.tolerance < MAX_TOLERANCE);
        assert!(!gallery.floor_limited());
        // Full HD's corners already sit on the f32 floor; 4K's centre too.
        let hd = choose(&frame(1920, 1080, 60.0));
        assert_eq!(hd.tolerance, MIN_TOLERANCE);
        assert!(hd.floor_limited());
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

    // Value: protects=the law the photon-ring chart draws: equal to θ_edge at the mask's edge, falling outside it and growing as 1/(b − b_c) inside, scale-free in the mass; fails_when=the impact parameter or the edge radius is wrong, or the law is not normalised at the edge; why_new=new; seam=none; no_claim=that the GPU follows it (the atlas measures that)
    #[test]
    fn the_law_is_normalised_at_the_mask_edge() {
        let bc = 3.0 * 3f64.sqrt();
        assert!((impact_parameter(3.0, 1.0) - bc).abs() < 1e-12);
        assert!((impact_parameter(1e6, 1.0) - 1e6).abs() < 1.01);
        let edge = 3.0 * (1.0 + crate::acceptance::EPSILON_CRIT);
        let tol = 1e-6;
        assert!((predicted_error(tol, edge, 1.0) - edge_error(tol)).abs() < 1e-15);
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
