//! What waits on a wormhole's far side (Showcase Demo 5): the bodies a
//! flight arrives at, and where. Lengths are in throat radii ρ.
//!
//! A place is given in the far side's flat coordinates, which the wormhole's
//! approach at a distance: the direction from the mouth's centre, and the
//! circumference radius r of the sphere there as the distance
//! ([`Wormhole::flat_place`]). So a longer tunnel moves nothing.
//!
//! A flight along x comes out along −x, beside the giant and towards the
//! black hole.

use crate::{Analytic, Vec4, Wormhole, WormholeShape, spatial_norm};

/// The banded gas giant's centre and radius: beside the mouth, which hangs
/// close above the giant's ring.
pub const GAS_GIANT_AT: [f64; 3] = [0.6, 17.2, 1.5];
pub const GAS_GIANT_RADIUS: f64 = 13.0;

/// The black hole's centre, below the flight, so that the camera looks down on
/// its disk at a slant; the disk lies in the plane z = const.
pub const BLACK_HOLE_AT: [f64; 3] = [-62.0, 0.0, -5.0];
/// Its mass M, spin a and accretion disk: those of the site's black-hole demo
/// with a disk (Demo 2), with M equal to the throat's radius. The disk is the
/// physical one, shifted by the Doppler effect and gravity, not the film's.
pub const BLACK_HOLE_MASS: f64 = 1.0;
pub const BLACK_HOLE_SPIN: f64 = 0.6;
pub const BLACK_HOLE_DISK_OUTER_RADIUS: f64 = 20.0;
pub const BLACK_HOLE_DISK_TEMPERATURE: f64 = 4500.0;
/// The nearest a camera at rest may come to the hole: outside the region
/// (r < 2M at the equator) where nothing can rest.
pub const BLACK_HOLE_NEAREST: f64 = 3.0;

impl Wormhole {
    /// The point `x` in the flat coordinates its side approaches.
    pub fn flat_place(&self, x: &Vec4) -> [f64; 3] {
        let radius = spatial_norm(x);
        let scale = self.circumference_radius(radius - self.throat_radius) / radius;
        [x[1] * scale, x[2] * scale, x[3] * scale]
    }

    /// The black hole beyond the wormhole ([`BLACK_HOLE_MASS`],
    /// [`BLACK_HOLE_SPIN`]) in the scene's unit of length.
    pub fn far_hole(&self) -> Analytic {
        Analytic::Kerr {
            mass: BLACK_HOLE_MASS * self.throat_radius,
            spin: BLACK_HOLE_SPIN * self.throat_radius,
        }
    }

    /// The edge of the ball around the mouth inside which the wormhole's
    /// metric holds when a black hole curves the space beyond it
    /// (`shaders/metric.wgsl`, `FAR_HOLE`): its radius |x⃗| and its
    /// circumference radius. The space there is flat but for a few per cent.
    pub fn far_ball(&self) -> (f64, f64) {
        let rho = self.throat_radius;
        let opening = match self.shape {
            WormholeShape::Ellis | WormholeShape::BlackBounce { .. } => 0.0,
            WormholeShape::Interstellar { lensing_mass, .. } => lensing_mass,
        };
        // Never as far as the hole's disk.
        let l = self.half_length() + (8.0 * rho + 2.0 * opening).min(24.0 * rho);
        (rho + l, self.circumference_radius(l))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{WormholeSide, kerr_prograde_isco_radius};

    /// A place's distance is the size of the sphere there, whatever the
    /// tunnel's length; a black hole's ball ends well before its disk.
    #[test]
    fn places_and_the_mouths_ball() {
        for (shape, throat_radius) in [
            (WormholeShape::Ellis, 1.0),
            (
                WormholeShape::Interstellar {
                    half_length: 0.02,
                    lensing_mass: 0.3,
                },
                2.0,
            ),
            (
                WormholeShape::Interstellar {
                    half_length: 6.0,
                    lensing_mass: 28.0,
                },
                2.0,
            ),
        ] {
            let w = Wormhole {
                throat_radius,
                shape,
                side: WormholeSide::Far,
            };
            let l = 7.0;
            let r = throat_radius + l;
            let [x, y, z] = w.flat_place(&[5.0, -0.6 * r, 0.0, 0.8 * r]);
            let size = w.circumference_radius(l);
            assert!((x + 0.6 * size).abs() < 1e-12 && y == 0.0, "{w:?}: {x} {y}");
            assert!((z - 0.8 * size).abs() < 1e-12, "{w:?}: {z}");

            let (radius, circumference) = w.far_ball();
            assert_eq!(
                circumference,
                w.circumference_radius(radius - throat_radius)
            );
            let hole = BLACK_HOLE_AT.iter().map(|c| c * c).sum::<f64>().sqrt();
            let disk = (hole - BLACK_HOLE_DISK_OUTER_RADIUS) * throat_radius;
            assert!(circumference < disk, "{w:?}: {circumference} in the disk");
        }
        assert!(
            BLACK_HOLE_NEAREST > 2.0 * BLACK_HOLE_MASS
                && kerr_prograde_isco_radius(BLACK_HOLE_MASS, BLACK_HOLE_SPIN)
                    < BLACK_HOLE_DISK_OUTER_RADIUS
        );
    }
}
