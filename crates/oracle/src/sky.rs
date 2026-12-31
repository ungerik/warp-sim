//! The numbered sky: a 10° latitude-longitude grid on the sky sphere whose
//! cells have distinct colours, so lensing distortions are readable, and
//! flag colours for every non-SKY termination class.

use geodesic::TerminationClass;

/// Angular size of one sky cell in degrees.
pub const CELL_DEG: f64 = 10.0;
/// Number of cells in longitude (360° / 10°).
pub const LON_CELLS: u32 = 36;
/// Number of cells in latitude (180° / 10°).
pub const LAT_CELLS: u32 = 18;
/// Half-width of the dark grid lines in degrees.
pub const LINE_HALF_WIDTH_DEG: f64 = 0.35;

/// Twelve hues for consecutive longitude cells.
const PALETTE: [[u8; 3]; 12] = [
    [230, 25, 75],
    [245, 130, 48],
    [255, 225, 25],
    [210, 245, 60],
    [60, 180, 75],
    [70, 240, 240],
    [0, 130, 200],
    [145, 30, 180],
    [240, 50, 230],
    [250, 190, 212],
    [170, 255, 195],
    [255, 250, 200],
];

/// Polar angle θ ∈ [0, 180] and azimuth φ ∈ [0, 360) of a unit direction,
/// in degrees, with θ measured from +z and φ from +x towards +y.
pub fn direction_angles(d: &[f64; 3]) -> (f64, f64) {
    let theta = libm::acos(d[2].clamp(-1.0, 1.0)).to_degrees();
    let mut phi = libm::atan2(d[1], d[0]).to_degrees();
    if phi < 0.0 {
        phi += 360.0;
    }
    if phi >= 360.0 {
        phi -= 360.0;
    }
    (theta, phi)
}

/// The cell number of a direction: latitude band × 36 + longitude cell.
pub fn cell_number(d: &[f64; 3]) -> u32 {
    let (theta, phi) = direction_angles(d);
    let (lat, lon) = cell_of(theta, phi);
    lat * LON_CELLS + lon
}

/// The (latitude band, longitude cell) of polar angle `theta` and azimuth
/// `phi`, in degrees.
fn cell_of(theta: f64, phi: f64) -> (u32, u32) {
    (
        ((theta / CELL_DEG) as u32).min(LAT_CELLS - 1),
        ((phi / CELL_DEG) as u32).min(LON_CELLS - 1),
    )
}

/// sRGB colour of the sky in direction `d` (a unit vector).
pub fn sky_color(d: &[f64; 3]) -> [u8; 4] {
    let (theta, phi) = direction_angles(d);
    let near_line = |angle: f64| {
        let m = angle % CELL_DEG;
        m < LINE_HALF_WIDTH_DEG || CELL_DEG - m < LINE_HALF_WIDTH_DEG
    };
    if near_line(theta) || near_line(phi) {
        return [20, 20, 20, 255];
    }
    let (lat, lon) = cell_of(theta, phi);
    let base = PALETTE[lon as usize % PALETTE.len()];
    let scale = if (lat + lon) % 2 == 0 { 1.0 } else { 0.55 };
    [
        (base[0] as f64 * scale) as u8,
        (base[1] as f64 * scale) as u8,
        (base[2] as f64 * scale) as u8,
        255,
    ]
}

/// The `captor` sky pattern's colour for a ray that hole `captor`
/// (`metric::Analytic::captor`) swallowed; WGSL `captor_color`,
/// integrator.wgsl. Holes beyond the fourth repeat the colours.
pub fn captor_color(captor: usize) -> [u8; 4] {
    const HOLES: [[u8; 3]; 4] = [
        [240, 150, 40],
        [60, 150, 235],
        [120, 200, 90],
        [220, 90, 170],
    ];
    let [r, g, b] = HOLES[captor % HOLES.len()];
    [r, g, b, 255]
}

/// sRGB colour of the sky on a wormhole's far side in direction `d`: the
/// same grid and cell numbers, pale lines on ink-blue cells, whose blue and
/// orange tints alternate, so that no part of it passes for the near sky.
pub fn far_sky_color(d: &[f64; 3]) -> [u8; 4] {
    match sky_color(d) {
        [20, 20, 20, _] => [235, 235, 245, 255],
        [r, g, b, _] => {
            // Two thirds of the way from the cell's colour to its brightness
            // on an ink-blue ground.
            let grey = (u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b)) / 10;
            let mix = |c: u8, ground: u32, share: u32| {
                ((u32::from(c) + 2 * (ground + grey * share / 100)) / 3) as u8
            };
            [mix(r, 10, 25), mix(g, 16, 30), mix(b, 60, 60), 255]
        }
    }
}

/// Flag colour of a terminal class other than SKY and FAR_SKY.
pub fn class_color(class: TerminationClass) -> [u8; 4] {
    match class {
        // Both shadows: a black hole's and a warp bubble's trap.
        TerminationClass::Captured | TerminationClass::Trapped => [0, 0, 0, 255],
        TerminationClass::Hull => [128, 128, 128, 255],
        TerminationClass::MaxSteps => [255, 0, 255, 255],
        TerminationClass::StepUnderflow => [255, 255, 0, 255],
        TerminationClass::NullDriftExceeded => [255, 128, 0, 255],
        TerminationClass::OutOfDomain => [0, 255, 255, 255],
        TerminationClass::InvalidMetric => [255, 0, 0, 255],
        TerminationClass::Ground => [139, 90, 43, 255],
        TerminationClass::Disk => [235, 160, 45, 255],
        TerminationClass::Active
        | TerminationClass::Cancelled
        | TerminationClass::Sky
        | TerminationClass::FarSky => [0, 0, 96, 255],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_numbers_cover_the_grid() {
        assert_eq!(cell_number(&[0.0, 0.0, 1.0]), 0);
        assert_eq!(cell_number(&[0.0, 0.0, -1.0]), (LAT_CELLS - 1) * LON_CELLS);
        // Equator, φ = 95°: band 9, cell 9.
        let phi = 95f64.to_radians();
        let d = [phi.cos(), phi.sin(), 0.0];
        assert_eq!(cell_number(&d), 9 * LON_CELLS + 9);
    }

    #[test]
    fn grid_lines_are_dark() {
        let phi = 10.1f64.to_radians();
        let theta = 45f64.to_radians();
        let d = [
            theta.sin() * phi.cos(),
            theta.sin() * phi.sin(),
            theta.cos(),
        ];
        assert_eq!(sky_color(&d), [20, 20, 20, 255]);
    }

    /// Every failure class, and each surface class (HULL, GROUND), has its
    /// own flag colour, distinct from CAPTURED black and from every colour
    /// the sky grid paints, so failed rays stay visible in validation
    /// figures; TRAPPED shares CAPTURED's black. The class list comes from
    /// `TerminationClass::ALL`, so a new class is checked automatically.
    #[test]
    fn failure_flags_are_distinct_from_capture_and_sky() {
        use std::collections::HashSet;

        use TerminationClass::{Active, Cancelled, Captured, Trapped};
        let failures: Vec<_> = TerminationClass::ALL
            .into_iter()
            .filter(|c| !c.is_sky() && !matches!(c, Active | Cancelled | Captured | Trapped))
            .collect();
        assert_eq!(failures.len(), 8);
        let captured = class_color(TerminationClass::Captured);
        assert_eq!(class_color(Trapped), captured);
        let mut flags = HashSet::new();
        for &class in &failures {
            let colour = class_color(class);
            assert_ne!(colour, captured, "{class:?} looks captured");
            assert!(flags.insert(colour), "{class:?} shares its flag colour");
        }

        // Every colour the sky shows, sampled every half degree between the
        // grid lines and on them.
        let mut sky = HashSet::new();
        let mut far = HashSet::new();
        for i in 0..360 {
            let theta = (0.25 + 0.5 * i as f64).to_radians();
            for j in 0..720 {
                let phi = (0.25 + 0.5 * j as f64).to_radians();
                let d = [
                    theta.sin() * phi.cos(),
                    theta.sin() * phi.sin(),
                    theta.cos(),
                ];
                assert_ne!(sky_color(&d), far_sky_color(&d), "the two skies agree");
                sky.insert(sky_color(&d));
                far.insert(far_sky_color(&d));
            }
        }
        assert!(sky.len() > 12, "only {} sky colours sampled", sky.len());
        assert!(sky.is_disjoint(&far), "the skies share a colour");
        let sky = &sky | &far;
        assert!(!sky.contains(&captured), "the sky paints CAPTURED black");
        for &class in &failures {
            let colour = class_color(class);
            assert!(
                !sky.contains(&colour),
                "{class:?} flag {colour:?} is a sky colour"
            );
        }
    }
}
