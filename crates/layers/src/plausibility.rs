//! Quantum-plausibility and classical-cost diagnostics (Mode A: "unknown
//! classical source", on by default; Mode B: "engineered quantum vacuum",
//! opt-in).
//!
//! Every diagnostic is informational — never a veto on rendering — and carries
//! a [`TrustTag`] (`Hard` = theorem with stated assumptions; `Estimate` =
//! validity boundary, 1+1 reduction, or order-of-magnitude comparison) together
//! with its primary literature citations.
//!
//! Formulas, thresholds, and sources follow
//! `docs/research/quantum-limits-on-spacetime-engineering.md`.

use std::f64::consts::PI;

use metric::{MetricDerivatives, Vec4};
use serde::{Deserialize, Serialize};

use crate::curvature::{CurvaturePoint, EnergyConditions, Vec3};

// Fundamental physical constants (CODATA 2018 / 2022).
/// Speed of light in vacuum, `m / s`.
pub const SPEED_OF_LIGHT: f64 = 299_792_458.0;
/// Newtonian gravitational constant, `m³ / (kg · s²)`.
pub const GRAVITATIONAL_CONSTANT: f64 = 6.674_30e-11;
/// Reduced Planck constant `ħ`, `J · s`.
pub const HBAR: f64 = 1.054_571_817e-34;
/// Boltzmann constant `k_B`, `J / K`.
pub const BOLTZMANN: f64 = 1.380_649e-23;
/// Standard Earth gravity `g₀`, `m / s²`.
pub const STANDARD_GRAVITY: f64 = 9.806_65;
/// Solar mass `M☉`, `kg`.
pub const SOLAR_MASS_KG: f64 = 1.988_47e30;
/// Planck length `ℓ_P = √(ħ G / c³) ≈ 1.616255 × 10⁻³⁵ m`.
pub const PLANCK_LENGTH_M: f64 = 1.616_255_024e-35;
/// Planck mass density `ρ_P = c⁵ / (ħ G²) ≈ 5.15500 × 10⁹⁶ kg / m³`.
pub const PLANCK_MASS_DENSITY_KG_M3: f64 = 5.155_001_5e96;
/// Planck energy density `u_P = ρ_P c² ≈ 4.63309 × 10¹¹³ J / m³`.
pub const PLANCK_ENERGY_DENSITY_J_M3: f64 =
    PLANCK_MASS_DENSITY_KG_M3 * SPEED_OF_LIGHT * SPEED_OF_LIGHT;

/// Minimum semiclassically reliable curvature radius in Planck lengths
/// (Visser [arXiv:gr-qc/9702041](https://arxiv.org/abs/gr-qc/9702041);
/// Van Den Broeck [arXiv:gr-qc/9905084](https://arxiv.org/abs/gr-qc/9905084)).
pub const RELIABLE_CURVATURE_PLANCK: f64 = 100.0;
/// Maximum semiclassically reliable mass/energy density as a fraction of the
/// Planck density (`10⁻³ ρ_P`).
pub const RELIABLE_DENSITY_PLANCK_FRACTION: f64 = 1e-3;

/// Epistemic status of a plausibility diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TrustTag {
    /// Mathematical theorem under stated classical/QFT hypotheses.
    Hard,
    /// Validity boundary, 1+1 reduction, conjecture, or order-of-magnitude guide.
    Estimate,
}

/// Plausibility layer mode switch (`docs/designs/warp-sim.md`, premise 6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlausibilityMode {
    /// Default mode: "unknown classical source". Reports only results that the
    /// granted curvature-control miracle does not bypass (EFE exotic budget,
    /// ADM identities, horizon/Hawking readout, chronology checks, energy-flux
    /// causality, and the semiclassical reliability gauge).
    #[default]
    ModeAUnknownClassical,
    /// Opt-in mode: "engineered quantum vacuum", adding quantum energy
    /// inequalities with field content as a parameter (scheduled as an opt-in
    /// extension alongside Mode A).
    ModeBEngineeredVacuum,
}

/// Maps geometric length units (`G = c = 1`) to SI physical units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicalScale {
    /// One geometric length unit in metres (e.g. `1.0` for warp-bubble scenes
    /// specified in metres, or `G M / c² ≈ 1476.6 m` per solar mass for a
    /// black hole).
    pub length_unit_m: f64,
}

impl PhysicalScale {
    /// One geometric unit equals `1 m` (natural for Alcubierre / S4 warp scenes).
    pub const METRES: Self = Self { length_unit_m: 1.0 };

    /// Scale where one geometric unit equals the gravitational radius `G M / c²`
    /// of `solar_masses` solar masses.
    pub fn from_solar_masses(solar_masses: f64) -> Self {
        let gm_c2 = GRAVITATIONAL_CONSTANT * SOLAR_MASS_KG * solar_masses
            / (SPEED_OF_LIGHT * SPEED_OF_LIGHT);
        Self {
            length_unit_m: gm_c2,
        }
    }

    /// Geometric length `r` → metres.
    pub fn length_m(self, r_geom: f64) -> f64 {
        r_geom * self.length_unit_m
    }

    /// Geometric energy density (`L⁻²`) → SI energy density (`J / m³`).
    pub fn energy_density_j_m3(self, rho_geom: f64) -> f64 {
        let c4_over_g = SPEED_OF_LIGHT.powi(4) / GRAVITATIONAL_CONSTANT;
        rho_geom * c4_over_g / (self.length_unit_m * self.length_unit_m)
    }

    /// Geometric energy density (`L⁻²`) → SI mass-equivalent density (`kg / m³`).
    pub fn mass_density_kg_m3(self, rho_geom: f64) -> f64 {
        let c2_over_g = SPEED_OF_LIGHT * SPEED_OF_LIGHT / GRAVITATIONAL_CONSTANT;
        rho_geom * c2_over_g / (self.length_unit_m * self.length_unit_m)
    }

    /// Volume-integrated geometric energy (`L`) → SI mass equivalent (`kg`).
    pub fn energy_mass_kg(self, e_geom: f64) -> f64 {
        let c2_over_g = SPEED_OF_LIGHT * SPEED_OF_LIGHT / GRAVITATIONAL_CONSTANT;
        e_geom * c2_over_g * self.length_unit_m
    }

    /// Volume-integrated geometric energy (`L`) → SI energy (`J`).
    pub fn energy_joules(self, e_geom: f64) -> f64 {
        self.energy_mass_kg(e_geom) * SPEED_OF_LIGHT * SPEED_OF_LIGHT
    }

    /// Volume-integrated geometric energy (`L`) → solar masses (`M☉`).
    pub fn energy_solar_masses(self, e_geom: f64) -> f64 {
        self.energy_mass_kg(e_geom) / SOLAR_MASS_KG
    }

    /// Geometric surface gravity `κ` (`L⁻¹`) → Hawking temperature `T_H` (`K`),
    /// `T_H = ħ c κ / (2π k_B L)`.
    pub fn hawking_temperature_k(self, kappa_geom: f64) -> f64 {
        HBAR * SPEED_OF_LIGHT * kappa_geom / (2.0 * PI * BOLTZMANN * self.length_unit_m)
    }

    /// Geometric surface gravity `κ` (`L⁻¹`) → 1+1 instability timescale
    /// `t_inst = L / (c κ)` (`s`, Finazzi-Liberati-Barceló [arXiv:0904.0141](https://arxiv.org/abs/0904.0141)).
    pub fn instability_timescale_s(self, kappa_geom: f64) -> f64 {
        if kappa_geom > 0.0 {
            self.length_unit_m / (SPEED_OF_LIGHT * kappa_geom)
        } else {
            f64::INFINITY
        }
    }

    /// Geometric tidal gradient (`L⁻²`) → SI tidal acceleration gradient (`s⁻²`).
    pub fn tidal_gradient_s2(self, lambda_geom: f64) -> f64 {
        lambda_geom * (SPEED_OF_LIGHT / self.length_unit_m).powi(2)
    }

    /// Geometric tidal gradient (`L⁻²`) → Earth `g` per metre (`g₀ / m`).
    pub fn tidal_gradient_g_per_m(self, lambda_geom: f64) -> f64 {
        self.tidal_gradient_s2(lambda_geom) / STANDARD_GRAVITY
    }
}

/// 3D midpoint quadrature box on a constant-`t` slice for Mode A volume diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SliceGrid {
    pub time: f64,
    pub min: Vec3,
    pub max: Vec3,
    pub samples: [usize; 3],
}

impl SliceGrid {
    /// Symmetric cubic box `[-half_extent, +half_extent]³` at `time` with `n`
    /// midpoint cells per axis.
    pub fn cube(time: f64, half_extent: f64, n: usize) -> Self {
        Self {
            time,
            min: [-half_extent; 3],
            max: [half_extent; 3],
            samples: [n, n, n],
        }
    }

    /// Cell spacing `(dx, dy, dz)`.
    pub fn cell_size(&self) -> Vec3 {
        [
            (self.max[0] - self.min[0]) / (self.samples[0].max(1) as f64),
            (self.max[1] - self.min[1]) / (self.samples[1].max(1) as f64),
            (self.max[2] - self.min[2]) / (self.samples[2].max(1) as f64),
        ]
    }
}

/// Semiclassical reliability gauge verdict (`docs/research/quantum-limits-on-spacetime-engineering.md`, item 8).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ReliabilityStatus {
    /// Curvature radius `≥ 100 ℓ_P` and peak density `≤ 10⁻³ ρ_P`.
    Reliable,
    /// Below the semiclassical validity boundary: render/label as "no
    /// prediction available" rather than "allowed".
    NoPrediction { reason: String },
}

/// Semiclassical validity gauge over a sampled slice (Visser [arXiv:gr-qc/9702041](https://arxiv.org/abs/gr-qc/9702041)).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReliabilityGauge {
    pub trust: TrustTag,
    /// Minimum curvature radius in geometric units (`f64::INFINITY` in flat space).
    pub min_curvature_radius_geom: f64,
    /// Minimum curvature radius in metres.
    pub min_curvature_radius_m: f64,
    /// Minimum curvature radius in Planck lengths `r_curv / ℓ_P`.
    pub min_curvature_radius_planck: f64,
    /// Peak Eulerian energy density magnitude in geometric units (`L⁻²`).
    pub peak_density_geom: f64,
    /// Peak mass-equivalent density as a fraction of the Planck density `|ρ| / ρ_P`.
    pub peak_density_planck_fraction: f64,
    pub status: ReliabilityStatus,
}

/// Integrated exotic energy budget and worst-observer energy-condition summary.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExoticBudget {
    pub trust: TrustTag,
    pub total_cells: usize,
    pub valid_cells: usize,
    pub invalid_cells: usize,
    pub wec_violating_cells: usize,
    pub nec_violating_cells: usize,
    pub sec_violating_cells: usize,
    pub dec_violating_cells: usize,
    pub spacelike_flux_cells: usize,
    /// Most negative Eulerian energy density `min ρ_E` (`L⁻²`).
    pub min_eulerian_density_geom: f64,
    /// Most positive Eulerian energy density `max ρ_E` (`L⁻²`).
    pub max_eulerian_density_geom: f64,
    /// Worst sampled observer WEC margin (`L⁻²`).
    pub min_wec_margin_geom: f64,
    /// Worst sampled null NEC margin (`L⁻²`).
    pub min_nec_margin_geom: f64,
    /// Worst sampled observer SEC margin (`L⁻²`).
    pub min_sec_margin_geom: f64,
    /// Worst sampled observer DEC margin (`L⁻²`).
    pub min_dec_margin_geom: f64,
    /// Integrated negative Eulerian energy `E_- = ∫_{ρ_E < 0} ρ_E √γ d³x` (`L`, `≤ 0`).
    pub negative_energy_geom: f64,
    /// Integrated positive Eulerian energy `E_+ = ∫_{ρ_E > 0} ρ_E √γ d³x` (`L`, `≥ 0`).
    pub positive_energy_geom: f64,
    /// Net integrated Eulerian energy `E_net = E_+ + E_-` (`L`).
    pub net_energy_geom: f64,
    /// `E_-` in SI mass equivalent (`kg`, `≤ 0`).
    pub negative_mass_kg: f64,
    /// `E_-` in solar masses (`M☉`, `≤ 0`).
    pub negative_solar_masses: f64,
    /// `E_+` in SI mass equivalent (`kg`, `≥ 0`).
    pub positive_mass_kg: f64,
    /// True if any sampled cell requires spacelike (superluminal) energy flux
    /// (Bobrick-Martire [arXiv:2102.06824](https://arxiv.org/abs/2102.06824)).
    pub requires_superluminal_energy_flux: bool,
}

/// Integrated-slice ADM and Santiago-Schuster-Visser identity diagnostics
/// ([arXiv:2105.03079](https://arxiv.org/abs/2105.03079),
/// [arXiv:2602.16495](https://arxiv.org/abs/2602.16495)).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdmIdentityCheck {
    pub trust: TrustTag,
    /// Boundary ADM energy surface integral `E_ADM = (1/16π) ∮ (∂_j γ_ij − ∂_i γ_jj) dS^i` (`L`).
    pub adm_energy_geom: f64,
    /// `E_ADM` in SI mass equivalent (`kg`).
    pub adm_mass_kg: f64,
    /// SSV flat-slice vorticity integral `−(1/32π) ∫ |∇ × β|² d³x` (`L`).
    pub ssv_vorticity_energy_geom: f64,
    /// Whether the sampled slice is spatially flat (`max |γ_ij − δ_ij| < 1e-10`).
    pub spatially_flat_slice: bool,
    /// Whether the lapse is identically unity (`max |α − 1| < 1e-10`).
    pub unit_lapse_slice: bool,
    /// True when `E_ADM ≈ 0` on a non-flat spacetime, which by the positive-energy
    /// theorem (Barzegar-Buchert-Vigneron Theorem IV.20) forces DEC violation somewhere.
    pub zero_adm_forces_dec_violation: bool,
}

/// Horizon and Hawking-radiation readout for warp-bubble flow horizons or black
/// holes (Alcubierre-Lobo [arXiv:2103.05610](https://arxiv.org/abs/2103.05610);
/// Finazzi-Liberati-Barceló [arXiv:0904.0141](https://arxiv.org/abs/0904.0141);
/// Barceló et al. [arXiv:2207.06458](https://arxiv.org/abs/2207.06458)).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HorizonReadout {
    pub horizon_trust: TrustTag,
    pub hawking_trust: TrustTag,
    /// Maximum shift-to-lapse speed ratio `max (|β|_γ / α)` across the slice.
    pub max_shift_over_lapse: f64,
    /// True when `|β|_γ / α ≥ 1` somewhere on the slice (flow horizon / ergoregion).
    pub horizon_present: bool,
    /// True when a superluminal flow horizon prevents interior control of the front wall.
    pub uncontrollable_from_inside: bool,
    /// Estimated peak surface gravity `κ ≈ |∇(|β|_γ / α)|` at the horizon locus (`L⁻¹`).
    pub surface_gravity_geom: Option<f64>,
    /// 1+1 Hawking temperature estimate `T_H = ħ c κ / (2π k_B L)` (`K`).
    pub hawking_temperature_k: Option<f64>,
    /// 1+1 horizon instability timescale `t_inst ~ L / (c κ)` (`s`).
    pub instability_timescale_s: Option<f64>,
    /// Maximum magnitude of Eulerian expansion `|θ| = |−tr(K)|` at the horizon locus (`L⁻¹`).
    pub max_horizon_expansion_geom: Option<f64>,
}

/// Chronology and causality check on the global foliation
/// (Everett 1996, Phys. Rev. D 53, 7365; Shoshany-Snodgrass
/// [arXiv:2309.10072](https://arxiv.org/abs/2309.10072);
/// Kay-Radzikowski-Wald [arXiv:gr-qc/9603012](https://arxiv.org/abs/gr-qc/9603012)).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChronologyCheck {
    pub trust: TrustTag,
    /// True when `α > 0` and `γ_ij` is positive definite at every valid sampled cell,
    /// making coordinate time `t` a global time function (stable causality ⇒ no CTCs
    /// on this single foliation).
    pub stable_causality_on_slice: bool,
    /// True when `max(|β|_γ / α) > 1`: superluminal legs are CTC-capable under
    /// two-bubble composition (Everett 1996; Shoshany-Snodgrass 2023).
    pub ctc_capable_by_composition: bool,
}

/// Peak tidal acceleration summary across the slice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TidalSummary {
    pub trust: TrustTag,
    pub max_tidal_geom: f64,
    pub max_tidal_s2: f64,
    pub max_tidal_g_per_m: f64,
}

/// Informational source-gap comparison against Casimir vacuum energy density
/// between parallel conducting plates (Ford [arXiv:0911.3597](https://arxiv.org/abs/0911.3597)).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceGapMeter {
    pub trust: TrustTag,
    /// Reference plate separation `d` (`m`, default `10 nm`).
    pub casimir_plate_gap_m: f64,
    /// Casimir energy density `ρ_C = −π² ħ c / (720 d⁴)` (`J / m³`).
    pub casimir_energy_density_j_m3: f64,
    /// Peak required exotic energy density `|ρ_E|` in SI (`J / m³`).
    pub peak_required_energy_density_j_m3: f64,
    /// Ratio `|ρ_req| / |ρ_C|` (dimensionless; `0` in vacuum).
    pub ratio_to_casimir: f64,
    /// Base-10 orders of magnitude gap `log10(|ρ_req| / |ρ_C|)` when `ratio > 0`.
    pub log10_gap_to_casimir: Option<f64>,
}

/// Complete Mode A plausibility report over a 3D slice of a Tier-2 metric.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModeAReport {
    pub mode: PlausibilityMode,
    pub scale: PhysicalScale,
    pub grid: SliceGrid,
    pub exotic_budget: ExoticBudget,
    pub adm_identities: AdmIdentityCheck,
    pub horizon: HorizonReadout,
    pub chronology: ChronologyCheck,
    pub reliability: ReliabilityGauge,
    pub tidal: TidalSummary,
    pub source_gap: SourceGapMeter,
}

/// Exact Casimir vacuum energy density `ρ_C = −π² ħ c / (720 d⁴)` (`J / m³`)
/// between parallel perfectly conducting plates separated by `plate_gap_m` metres.
pub fn casimir_energy_density_j_m3(plate_gap_m: f64) -> f64 {
    -(PI * PI * HBAR * SPEED_OF_LIGHT) / (720.0 * plate_gap_m.powi(4))
}

/// Everett (1996) acceleration threshold `a_min = 4 / (β² D)` (geometric units,
/// `c = 1`) above which a uniformly accelerating superluminal bubble trip of
/// length `distance` seen from a frame boosted by `boost_beta ∈ (0, 1)` arrives
/// before departure (`t' < 0`), enabling CTCs with a return bubble.
pub fn everett_ctc_acceleration_threshold(boost_beta: f64, distance: f64) -> Option<f64> {
    if !(boost_beta > 0.0 && boost_beta < 1.0 && distance > 0.0) {
        return None;
    }
    Some(4.0 / (boost_beta * boost_beta * distance))
}

/// Shoshany-Snodgrass ([arXiv:2309.10072](https://arxiv.org/abs/2309.10072))
/// minimum relative frame speed `u_min = (v_out + v_back) / (1 + v_out v_back)`
/// (in units of `c`) for two glued warp drives with speeds `v_out, v_back` to
/// yield a closed timelike geodesic.
pub fn shoshany_snodgrass_boost_threshold(v_out: f64, v_back: f64) -> Option<f64> {
    let denom = 1.0 + v_out * v_back;
    if !(v_out > 0.0 && v_back > 0.0 && denom > 0.0) {
        return None;
    }
    Some((v_out + v_back) / denom)
}

/// Evaluates the Mode A ("unknown classical source") quantum-plausibility report
/// over `grid` for any Tier-2 [`MetricDerivatives`] provider.
///
/// `casimir_plate_gap_m` sets the informational Casimir plate separation (pass
/// `10e-9` for the standard 10 nm reference).
pub fn evaluate_mode_a<M: MetricDerivatives + ?Sized>(
    metric: &M,
    grid: SliceGrid,
    scale: PhysicalScale,
    casimir_plate_gap_m: f64,
) -> ModeAReport {
    let [nx, ny, nz] = grid.samples;
    let [dx, dy, dz] = grid.cell_size();
    let dv = dx * dy * dz;
    let total_cells = nx * ny * nz;

    let mut valid_cells = 0usize;
    let mut invalid_cells = 0usize;
    let mut ec_totals = EcTotals::default();
    let mut ssv_vorticity_energy_geom = 0.0_f64;

    let mut max_gamma_flat_err = 0.0_f64;
    let mut max_lapse_unit_err = 0.0_f64;
    let mut max_kretschmann = 0.0_f64;
    let mut min_curvature_radius_geom = f64::INFINITY;
    let mut max_tidal_geom = 0.0_f64;

    let mut stable_causality_on_slice = true;
    let mut max_shift_over_lapse = 0.0_f64;

    // Store shift_over_lapse & expansion on the 3D grid to estimate horizon
    // surface gravity κ = |∇(|β|_γ/α)| across cells straddling the horizon.
    let mut ratio_grid = vec![f64::NAN; total_cells];
    let mut expansion_grid = vec![0.0_f64; total_cells];

    for ix in 0..nx {
        let px = grid.min[0] + (ix as f64 + 0.5) * dx;
        for iy in 0..ny {
            let py = grid.min[1] + (iy as f64 + 0.5) * dy;
            for iz in 0..nz {
                let pz = grid.min[2] + (iz as f64 + 0.5) * dz;
                let x: Vec4 = [grid.time, px, py, pz];
                let idx = (ix * ny + iy) * nz + iz;

                if !metric.valid(&x) || metric.behind_throat(&x) {
                    invalid_cells += 1;
                    continue;
                }
                let cp = CurvaturePoint::evaluate(metric, &x);
                let Some(adm) = cp.adm else {
                    invalid_cells += 1;
                    stable_causality_on_slice = false;
                    continue;
                };
                if !adm.spacelike_slice {
                    stable_causality_on_slice = false;
                }
                valid_cells += 1;

                // Track flatness / unit-lapse flags for ADM identities.
                max_lapse_unit_err = max_lapse_unit_err.max((adm.lapse - 1.0).abs());
                for a in 0..3 {
                    for b in 0..3 {
                        let target = if a == b { 1.0 } else { 0.0 };
                        max_gamma_flat_err =
                            max_gamma_flat_err.max((adm.gamma[a][b] - target).abs());
                    }
                }

                max_kretschmann = max_kretschmann.max(cp.kretschmann.abs());
                min_curvature_radius_geom =
                    min_curvature_radius_geom.min(cp.min_curvature_radius());

                ratio_grid[idx] = adm.shift_over_lapse;
                expansion_grid[idx] = -adm.trace_k;
                max_shift_over_lapse = max_shift_over_lapse.max(adm.shift_over_lapse);

                let sqrt_gamma = adm.det_gamma.max(0.0).sqrt();
                let omega_sq = adm.shift_vorticity[0] * adm.shift_vorticity[0]
                    + adm.shift_vorticity[1] * adm.shift_vorticity[1]
                    + adm.shift_vorticity[2] * adm.shift_vorticity[2];
                ssv_vorticity_energy_geom -= omega_sq * dv / (32.0 * PI);

                // The Eulerian observer's tetrad serves both the energy
                // conditions and the tidal tensor.
                if let Some(tetrad) = cp.eulerian_tetrad() {
                    ec_totals.add(&cp.energy_conditions_in_tetrad(&tetrad), sqrt_gamma * dv);
                    max_tidal_geom =
                        max_tidal_geom.max(cp.tidal_tensor_in_tetrad(&tetrad).max_gradient);
                }
            }
        }
    }

    if valid_cells == 0 {
        ec_totals.zero_extremes();
    }
    let EcTotals {
        min_eulerian_density,
        max_eulerian_density,
        min_wec,
        min_nec,
        min_sec,
        min_dec,
        peak_density_geom,
        negative_energy_geom,
        positive_energy_geom,
        wec_violating_cells,
        nec_violating_cells,
        sec_violating_cells,
        dec_violating_cells,
        spacelike_flux_cells,
    } = ec_totals;

    let adm_energy_geom = boundary_adm_energy(metric, &grid);
    let spatially_flat_slice = max_gamma_flat_err < 1e-10;
    let unit_lapse_slice = max_lapse_unit_err < 1e-10;
    let non_flat_spacetime = max_kretschmann > 1e-20 || peak_density_geom > 1e-15;
    let zero_adm_forces_dec_violation = non_flat_spacetime && adm_energy_geom.abs() < 1e-10;

    // Estimate peak horizon surface gravity κ ≈ |∇(|β|_γ / α)| across cells
    // neighbouring a |β|_γ / α = 1 crossing.
    // A horizon the metric knows in closed form counts whatever the cells
    // saw of it: they can straddle one, or it can lie on a throat they stop at.
    let known_gravity = metric.horizon_gravity();
    let sampled = max_shift_over_lapse >= 1.0;
    let horizon_present = sampled || known_gravity.is_some();
    let (sampled_gravity, max_horizon_expansion_geom) = if sampled {
        estimate_horizon_kappa(&ratio_grid, &expansion_grid, [nx, ny, nz], [dx, dy, dz])
    } else {
        (None, None)
    };
    let surface_gravity_geom = known_gravity.or(sampled_gravity);
    let hawking_temperature_k = surface_gravity_geom.map(|k| scale.hawking_temperature_k(k));
    let instability_timescale_s = surface_gravity_geom
        .map(|k| scale.instability_timescale_s(k))
        .filter(|t| t.is_finite());

    // Semiclassical reliability gauge (item 8).
    let min_curvature_radius_m = scale.length_m(min_curvature_radius_geom);
    let min_curvature_radius_planck = min_curvature_radius_m / PLANCK_LENGTH_M;
    let peak_mass_density_si = scale.mass_density_kg_m3(peak_density_geom);
    let peak_density_planck_fraction = peak_mass_density_si / PLANCK_MASS_DENSITY_KG_M3;
    let reliability_status = if min_curvature_radius_planck < RELIABLE_CURVATURE_PLANCK {
        ReliabilityStatus::NoPrediction {
            reason: format!(
                "minimum curvature radius ({min_curvature_radius_planck:.2e} ℓ_P) is below {RELIABLE_CURVATURE_PLANCK:.0} ℓ_P"
            ),
        }
    } else if peak_density_planck_fraction > RELIABLE_DENSITY_PLANCK_FRACTION {
        ReliabilityStatus::NoPrediction {
            reason: format!(
                "peak density ({peak_density_planck_fraction:.2e} ρ_P) exceeds {RELIABLE_DENSITY_PLANCK_FRACTION:.0e} ρ_P"
            ),
        }
    } else {
        ReliabilityStatus::Reliable
    };

    // Informational Casimir source-gap meter (item 11).
    let casimir_density = casimir_energy_density_j_m3(casimir_plate_gap_m);
    let peak_required_j_m3 = scale.energy_density_j_m3(peak_density_geom);
    let ratio_to_casimir = peak_required_j_m3 / casimir_density.abs();
    let log10_gap_to_casimir = (ratio_to_casimir > 0.0).then(|| ratio_to_casimir.log10());

    let net_energy_geom = positive_energy_geom + negative_energy_geom;

    ModeAReport {
        mode: PlausibilityMode::ModeAUnknownClassical,
        scale,
        grid,
        exotic_budget: ExoticBudget {
            trust: TrustTag::Hard,
            total_cells,
            valid_cells,
            invalid_cells,
            wec_violating_cells,
            nec_violating_cells,
            sec_violating_cells,
            dec_violating_cells,
            spacelike_flux_cells,
            min_eulerian_density_geom: min_eulerian_density,
            max_eulerian_density_geom: max_eulerian_density,
            min_wec_margin_geom: min_wec,
            min_nec_margin_geom: min_nec,
            min_sec_margin_geom: min_sec,
            min_dec_margin_geom: min_dec,
            negative_energy_geom,
            positive_energy_geom,
            net_energy_geom,
            negative_mass_kg: scale.energy_mass_kg(negative_energy_geom),
            negative_solar_masses: scale.energy_solar_masses(negative_energy_geom),
            positive_mass_kg: scale.energy_mass_kg(positive_energy_geom),
            requires_superluminal_energy_flux: spacelike_flux_cells > 0,
        },
        adm_identities: AdmIdentityCheck {
            trust: TrustTag::Hard,
            adm_energy_geom,
            adm_mass_kg: scale.energy_mass_kg(adm_energy_geom),
            ssv_vorticity_energy_geom,
            spatially_flat_slice,
            unit_lapse_slice,
            zero_adm_forces_dec_violation,
        },
        horizon: HorizonReadout {
            horizon_trust: TrustTag::Hard,
            hawking_trust: TrustTag::Estimate,
            max_shift_over_lapse,
            horizon_present,
            uncontrollable_from_inside: horizon_present,
            surface_gravity_geom,
            hawking_temperature_k,
            instability_timescale_s,
            max_horizon_expansion_geom,
        },
        chronology: ChronologyCheck {
            trust: TrustTag::Hard,
            stable_causality_on_slice,
            ctc_capable_by_composition: max_shift_over_lapse > 1.0,
        },
        reliability: ReliabilityGauge {
            trust: TrustTag::Estimate,
            min_curvature_radius_geom,
            min_curvature_radius_m,
            min_curvature_radius_planck,
            peak_density_geom,
            peak_density_planck_fraction,
            status: reliability_status,
        },
        tidal: TidalSummary {
            trust: TrustTag::Hard,
            max_tidal_geom,
            max_tidal_s2: scale.tidal_gradient_s2(max_tidal_geom),
            max_tidal_g_per_m: scale.tidal_gradient_g_per_m(max_tidal_geom),
        },
        source_gap: SourceGapMeter {
            trust: TrustTag::Estimate,
            casimir_plate_gap_m,
            casimir_energy_density_j_m3: casimir_density,
            peak_required_energy_density_j_m3: peak_required_j_m3,
            ratio_to_casimir,
            log10_gap_to_casimir,
        },
    }
}

/// The energy conditions summed over Mode A's cells: their extremes, the
/// energy on the slice by sign, and how many cells violate each.
struct EcTotals {
    min_eulerian_density: f64,
    max_eulerian_density: f64,
    min_wec: f64,
    min_nec: f64,
    min_sec: f64,
    min_dec: f64,
    peak_density_geom: f64,
    negative_energy_geom: f64,
    positive_energy_geom: f64,
    wec_violating_cells: usize,
    nec_violating_cells: usize,
    sec_violating_cells: usize,
    dec_violating_cells: usize,
    spacelike_flux_cells: usize,
}

impl Default for EcTotals {
    fn default() -> Self {
        Self {
            min_eulerian_density: f64::INFINITY,
            max_eulerian_density: f64::NEG_INFINITY,
            min_wec: f64::INFINITY,
            min_nec: f64::INFINITY,
            min_sec: f64::INFINITY,
            min_dec: f64::INFINITY,
            peak_density_geom: 0.0,
            negative_energy_geom: 0.0,
            positive_energy_geom: 0.0,
            wec_violating_cells: 0,
            nec_violating_cells: 0,
            sec_violating_cells: 0,
            dec_violating_cells: 0,
            spacelike_flux_cells: 0,
        }
    }
}

impl EcTotals {
    /// Adds one cell of proper volume `proper_dv`.
    fn add(&mut self, ec: &EnergyConditions, proper_dv: f64) {
        self.min_eulerian_density = self.min_eulerian_density.min(ec.eulerian_density);
        self.max_eulerian_density = self.max_eulerian_density.max(ec.eulerian_density);
        self.min_wec = self.min_wec.min(ec.wec_min);
        self.min_nec = self.min_nec.min(ec.nec_min);
        self.min_sec = self.min_sec.min(ec.sec_min);
        self.min_dec = self.min_dec.min(ec.dec_min);
        self.peak_density_geom = self.peak_density_geom.max(ec.eulerian_density.abs());

        if ec.eulerian_density < -ec.numerical_tolerance {
            self.negative_energy_geom += ec.eulerian_density * proper_dv;
        } else if ec.eulerian_density > ec.numerical_tolerance {
            self.positive_energy_geom += ec.eulerian_density * proper_dv;
        }
        self.wec_violating_cells += usize::from(ec.wec_violated);
        self.nec_violating_cells += usize::from(ec.nec_violated);
        self.sec_violating_cells += usize::from(ec.sec_violated);
        self.dec_violating_cells += usize::from(ec.dec_violated);
        self.spacelike_flux_cells += usize::from(ec.spacelike_energy_flux);
    }

    /// Reports 0 for the extremes when no cell was valid (rather than ±∞).
    fn zero_extremes(&mut self) {
        self.min_eulerian_density = 0.0;
        self.max_eulerian_density = 0.0;
        self.min_wec = 0.0;
        self.min_nec = 0.0;
        self.min_sec = 0.0;
        self.min_dec = 0.0;
    }
}

/// Evaluates the boundary ADM energy surface integral over the six faces of
/// `grid`: `E_ADM = (1 / 16π) ∮ (∂_j γ_{ij} − ∂_i γ_{jj}) dS^i`.
///
/// Exact (`0`) for any spatially flat slice (`γ_{ij} = δ_{ij}`, Barzegar et al.
/// Theorem IV.19) and converges to `M` as the box expands for Schwarzschild and
/// Kerr in Cartesian Kerr-Schild coordinates.
pub fn boundary_adm_energy<M: MetricDerivatives + ?Sized>(metric: &M, grid: &SliceGrid) -> f64 {
    let [nx, ny, nz] = grid.samples;
    let [dx, dy, dz] = grid.cell_size();
    let mut flux = 0.0_f64;

    let adm_integrand_comp = |x: &Vec4, axis: usize| -> f64 {
        if !metric.valid(x) {
            return 0.0;
        }
        let jet = metric.metric_jet2(x);
        // ∂_j γ_{i j} − ∂_i γ_{j j}  with i = axis + 1, j ∈ {1, 2, 3}.
        let i = axis + 1;
        let mut s = 0.0;
        for j in 1..4 {
            s += jet.dg[j][i][j] - jet.dg[i][j][j];
        }
        s
    };

    // ±x faces
    let da_x = dy * dz;
    for iy in 0..ny {
        let py = grid.min[1] + (iy as f64 + 0.5) * dy;
        for iz in 0..nz {
            let pz = grid.min[2] + (iz as f64 + 0.5) * dz;
            flux += adm_integrand_comp(&[grid.time, grid.max[0], py, pz], 0) * da_x;
            flux -= adm_integrand_comp(&[grid.time, grid.min[0], py, pz], 0) * da_x;
        }
    }
    // ±y faces
    let da_y = dx * dz;
    for ix in 0..nx {
        let px = grid.min[0] + (ix as f64 + 0.5) * dx;
        for iz in 0..nz {
            let pz = grid.min[2] + (iz as f64 + 0.5) * dz;
            flux += adm_integrand_comp(&[grid.time, px, grid.max[1], pz], 1) * da_y;
            flux -= adm_integrand_comp(&[grid.time, px, grid.min[1], pz], 1) * da_y;
        }
    }
    // ±z faces
    let da_z = dx * dy;
    for ix in 0..nx {
        let px = grid.min[0] + (ix as f64 + 0.5) * dx;
        for iy in 0..ny {
            let py = grid.min[1] + (iy as f64 + 0.5) * dy;
            flux += adm_integrand_comp(&[grid.time, px, py, grid.max[2]], 2) * da_z;
            flux -= adm_integrand_comp(&[grid.time, px, py, grid.min[2]], 2) * da_z;
        }
    }

    flux / (16.0 * PI)
}

/// Estimates peak surface gravity `κ ≈ |∇(|β|_γ / α)|` and peak Eulerian
/// expansion magnitude across cells straddling the `|β|_γ / α = 1` locus.
fn estimate_horizon_kappa(
    ratio_grid: &[f64],
    expansion_grid: &[f64],
    samples: [usize; 3],
    cell: Vec3,
) -> (Option<f64>, Option<f64>) {
    let [nx, ny, nz] = samples;
    let [dx, dy, dz] = cell;
    let at = |ix: usize, iy: usize, iz: usize| ratio_grid[(ix * ny + iy) * nz + iz];

    let mut max_kappa = 0.0_f64;
    let mut max_exp = 0.0_f64;
    let mut found_crossing = false;

    for ix in 1..nx.saturating_sub(1) {
        for iy in 1..ny.saturating_sub(1) {
            for iz in 1..nz.saturating_sub(1) {
                let c = at(ix, iy, iz);
                if !c.is_finite() {
                    continue;
                }
                let xm = at(ix - 1, iy, iz);
                let xp = at(ix + 1, iy, iz);
                let ym = at(ix, iy - 1, iz);
                let yp = at(ix, iy + 1, iz);
                let zm = at(ix, iy, iz - 1);
                let zp = at(ix, iy, iz + 1);
                let nbrs = [xm, xp, ym, yp, zm, zp];
                if !nbrs.iter().all(|v| v.is_finite()) {
                    continue;
                }
                let straddles = nbrs
                    .iter()
                    .any(|&n| (c >= 1.0 && n < 1.0) || (c < 1.0 && n >= 1.0));
                if straddles {
                    found_crossing = true;
                    let gx = (xp - xm) / (2.0 * dx);
                    let gy = (yp - ym) / (2.0 * dy);
                    let gz = (zp - zm) / (2.0 * dz);
                    let grad_mag = (gx * gx + gy * gy + gz * gz).sqrt();
                    max_kappa = max_kappa.max(grad_mag);
                    max_exp = max_exp.max(expansion_grid[(ix * ny + iy) * nz + iz].abs());
                }
            }
        }
    }

    if found_crossing {
        (Some(max_kappa), Some(max_exp))
    } else {
        (None, None)
    }
}
