// Shared TypeScript interfaces matching the JSON payloads emitted by
// `crates/web/src/worker_api.rs` and `crates/layers`.

export type OverlayTier = 'general_relativity' | 'non_gr_labelled';

export type SlicePlane = 'xy' | 'xz' | 'yz';

export type GrOverlayField =
  | 'kretschmann'
  | 'ricci_scalar'
  | 'weyl_scalar'
  | 'eulerian_energy_density'
  | 'wec_min_margin'
  | 'tidal_max_eigenvalue'
  | 'clock_rate'
  | 'horizon_temperature'
  | 'lapse'
  | 'shift_speed';

export interface SliceOverlay {
  tier: OverlayTier;
  field: GrOverlayField;
  title: string;
  formula: string;
  units: string;
  width: number;
  height: number;
  half_extent: number;
  plane: SlicePlane;
  offset: number;
  time: number;
  values: number[];
  valid: boolean[];
  min: number;
  max: number;
  abs_p95: number;
  negative_fraction: number;
}

export type BoundsCellStatus = 'empty_flat' | 'curved_valid' | 'invalid_or_horizon';

export interface BoundsCellInfo {
  ix: number;
  iy: number;
  status: BoundsCellStatus;
  step_cap: number;
  max_grad: number;
  min_abs_det_g: number;
}

export interface BoundsSliceOverlay {
  tier: OverlayTier;
  plane: SlicePlane;
  offset: number;
  half_extent: number;
  dims: [number, number];
  total_cells_3d: number;
  empty_fraction_3d: number;
  invalid_fraction_3d: number;
  gpu_bytes: number;
  cells: BoundsCellInfo[];
}

export interface TrajectorySample {
  x: [number, number, number, number];
  k: [number, number, number, number];
  proper_time: number;
  clock_or_shift: number;
}

export interface NullGeodesicTrace {
  label: string;
  class: string;
  steps: number;
  min_radius: number;
  deflection_rad: number;
  travel_time: number;
  max_null_drift: number;
  samples: TrajectorySample[];
}

export interface ParticleTrace {
  launch_position: [number, number, number];
  launch_velocity: [number, number, number];
  class: string;
  coordinate_time: number;
  proper_time: number;
  mean_clock_rate: number;
  deflection_rad: number;
  min_radius: number;
  steps: number;
  max_norm_drift: number;
  samples: TrajectorySample[];
}

export interface ParticleSetTrace {
  id: string | null;
  medium: 'dust' | 'air' | 'water';
  particles: ParticleTrace[];
  rejected_launches: number;
  mean_clock_rate: number;
  max_deflection_rad: number;
  captured_fraction: number;
  compression_ratio: number;
}

export interface GeodesicsPayload {
  revision_id: string;
  metric_kind: string;
  half_extent: number;
  null_rays: NullGeodesicTrace[];
  particle_sets: ParticleSetTrace[];
}

export interface OracleTileDiagnostics {
  revision_id: string;
  x: number;
  y: number;
  width: number;
  height: number;
  sky_count: number;
  captured_count: number;
  trapped_count: number;
  disk_count?: number;
  failure_count: number;
  max_null_drift: number;
  max_steps: number;
  mean_steps: number;
}

export interface DiffTileDiagnostics {
  revision_id: string;
  x: number;
  y: number;
  width: number;
  height: number;
  compare_rtol: number;
  max_displacement_px: number;
  p95_displacement_px: number;
  class_flips: number;
  masked_critical_pixels: number;
  failure_pixels: number;
}

export type ReliabilityStatus = 'Reliable' | { NoPrediction: { reason: string } };

export interface ModeAReport {
  mode: string;
  scale: { length_unit_m: number };
  exotic_budget: {
    trust: string;
    total_cells: number;
    valid_cells: number;
    invalid_cells: number;
    wec_violating_cells: number;
    nec_violating_cells: number;
    sec_violating_cells: number;
    dec_violating_cells: number;
    spacelike_flux_cells: number;
    min_eulerian_density_geom: number;
    max_eulerian_density_geom: number;
    min_wec_margin_geom: number;
    min_nec_margin_geom: number;
    min_sec_margin_geom: number;
    min_dec_margin_geom: number;
    negative_energy_geom: number;
    positive_energy_geom: number;
    net_energy_geom: number;
    negative_mass_kg: number;
    negative_solar_masses: number;
    positive_mass_kg: number;
    requires_superluminal_energy_flux: boolean;
  };
  adm_identities: {
    trust: string;
    adm_energy_geom: number;
    adm_mass_kg: number;
    ssv_vorticity_energy_geom: number;
    spatially_flat_slice: boolean;
    unit_lapse_slice: boolean;
    zero_adm_forces_dec_violation: boolean;
  };
  horizon: {
    horizon_trust: string;
    hawking_trust: string;
    max_shift_over_lapse: number;
    horizon_present: boolean;
    uncontrollable_from_inside: boolean;
    surface_gravity_geom: number | null;
    hawking_temperature_k: number | null;
    instability_timescale_s: number | null;
    max_horizon_expansion_geom: number | null;
  };
  chronology: {
    trust: string;
    stable_causality_on_slice: boolean;
    ctc_capable_by_composition: boolean;
  };
  tidal: {
    trust: string;
    max_tidal_geom: number;
    max_tidal_s2: number;
    max_tidal_g_per_m: number;
  };
  reliability: {
    trust: string;
    min_curvature_radius_geom: number;
    min_curvature_radius_m: number;
    min_curvature_radius_planck: number;
    peak_density_geom: number;
    peak_density_planck_fraction: number;
    status: ReliabilityStatus;
  };
  source_gap: {
    trust: string;
    casimir_plate_gap_m: number;
    casimir_energy_density_j_m3: number;
    peak_required_energy_density_j_m3: number;
    ratio_to_casimir: number;
    log10_gap_to_casimir: number | null;
  };
}
