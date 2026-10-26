//! The S4 hangar doors at Papoose Lake: nine bays in a row cut into the
//! hill east of the craft, the first (northmost) one wider
//! (`docs/designs/s4-demo.md`, The doors; decision R2: the cut is baked into
//! a 0.5 m patch of the height data, so the march and the walking camera
//! read the same ground).
//!
//! ```text
//!   plan (x east, y north)              section across the row
//!
//!        B ●  north end                        cut face ╱ natural hill
//!          ║  big bay (the first)                     ╱
//!          ║  8 bays, piers between      header ──── ╱
//!          ║                             door ────  ╱ 60° face
//!          ║  ─► inward: into the hill   yard ─────┘ FLOOR, level, dug
//!        A ●  south end                  ╲ bank      v = 0
//! ```
//!
//! The hill's foot rises at about 13° in the 10 m data, so a door 8 m tall
//! stands where the hill is that high, about 40 m in from its foot: a level
//! yard is dug into the slope in front of the face, out to where the ground
//! falls below it towards the playa, with banks at its ends.
//! Where: the hill east of the origin in the USGS 3DEP near grid, facing west
//! across the playa, as Lazar and the documentary place the doors
//! (`docs/research/s4-site-and-scene.md`, section 1). Sizes are not
//! documented; these are the scene's. The face's 60° follows Huff and Good's
//! "about 60°".

use super::terrain::{AssetBytes, AssetError, GridSpec, Layer, Terrain, TerrainError};

/// The Papoose site's ground: the scene's measured grids with the door
/// patch inside the finest, with room for the patch's band (two of the
/// finest grid's cells). A finest grid that does not cover the patch and
/// its band, or whose cells make the patch wider than
/// [`MAX_PATCH_SAMPLES`], is an error at that grid.
pub fn papoose_terrain(
    grids: &[GridSpec],
    elevation_origin: f64,
    assets: &AssetBytes,
) -> Result<Terrain, TerrainError> {
    let measured = Terrain::measured(grids, elevation_origin, assets)?;
    let near = &measured.layers()[0];
    let row = DoorRow::papoose();
    let margin = 2.0 * near.cell + 4.0;
    let [west, south, east, north] = row.patch_bounds(near, margin);
    let coverage = |message: String| TerrainError {
        grid: 0,
        error: AssetError::Coverage {
            name: grids[0].asset.clone(),
            message,
        },
    };
    let side = ((east - west).max(north - south) / PATCH_CELL).round() + 1.0;
    if side > f64::from(MAX_PATCH_SAMPLES) {
        return Err(coverage(format!(
            "its {} m cells are too coarse for the door patch",
            near.cell
        )));
    }
    let band = 2.0 * near.cell;
    if near.inset(west, north).min(near.inset(east, south)) < band {
        return Err(coverage(format!(
            "the finest grid must cover the hangar doors, x {west:.0} to {east:.0} m and \
             y {south:.0} to {north:.0} m, with {band:.0} m to spare"
        )));
    }
    let patch = row.patch(near, margin);
    Ok(measured.with_finest(patch))
}

/// Patch cell, metres.
pub const PATCH_CELL: f64 = 0.5;

/// Samples a side of the door patch at most, far more than the door row
/// needs at the grid cells a scene uses.
pub const MAX_PATCH_SAMPLES: u32 = 2048;

/// The door row's geometry; WGSL reads it from `DesertParams.door_*`.
#[derive(Clone, Debug, PartialEq)]
pub struct DoorRow {
    /// The south end of the row at the foot of the face, (x, y).
    pub start: [f64; 2],
    /// Unit vector along the row, south to north.
    pub along: [f64; 2],
    /// The yard's level in front of the face (z).
    pub floor: f64,
    /// Height of a door above the floor, and of the header above it.
    pub height: f64,
    pub header: f64,
    /// The face's angle from the horizontal, in degrees.
    pub angle_deg: f64,
    /// The row's length along `along`.
    pub length: f64,
    /// Depth of the level yard in front of the face; beyond it the ground
    /// rises to the natural slope at BANK.
    pub yard: f64,
}

/// Slope of the yard's banks (35°).
const BANK: f64 = 0.7;

/// Bays from the north end: the big hangar, then eight; piers between and
/// at both ends. WGSL `door_spot` and `hangar_local` draw them from their
/// own copies (`DOOR_*`, checked by `tests/shader.rs`).
pub const BIG_BAY: f64 = 26.0;
pub const BAY: f64 = 15.0;
pub const PIER: f64 = 2.0;
pub const BAYS: u32 = 9;

impl DoorRow {
    /// The row at Papoose Lake: its face where the hill stands about 10 m
    /// above the yard.
    pub fn papoose() -> Self {
        let length = BIG_BAY + f64::from(BAYS - 1) * BAY + f64::from(BAYS + 1) * PIER;
        let (dx, dy) = (11.0f64, 166.0f64);
        let n = dx.hypot(dy);
        Self {
            start: [57.0, -150.0],
            along: [dx / n, dy / n],
            floor: -0.6,
            height: 8.0,
            header: 1.2,
            angle_deg: 60.0,
            length,
            yard: 90.0,
        }
    }

    /// Unit vector from the face into the hill.
    pub fn inward(&self) -> [f64; 2] {
        [self.along[1], -self.along[0]]
    }

    /// (u, v): distance along the row from its south end, and from the
    /// face's foot into the hill.
    pub fn local(&self, x: f64, y: f64) -> (f64, f64) {
        let (rx, ry) = (x - self.start[0], y - self.start[1]);
        let inward = self.inward();
        (
            rx * self.along[0] + ry * self.along[1],
            rx * inward[0] + ry * inward[1],
        )
    }

    /// The ground after the cut, given the natural ground `natural` at
    /// (x, y): the face rising at its angle until it meets the hill, the
    /// level yard in front of it and its banks, all lowering the ground
    /// only, and fading out past the row's ends.
    pub fn cut(&self, x: f64, y: f64, natural: f64) -> f64 {
        let (u, v) = self.local(x, y);
        // Past the row's ends the cut ends over 6 m.
        let ends = smoothstep(-6.0, 0.0, u) * smoothstep(self.length + 6.0, self.length, u);
        if ends <= 0.0 {
            return natural;
        }
        let shaped = if v >= 0.0 {
            natural.min(self.floor + v * self.angle_deg.to_radians().tan())
        } else {
            natural.min(self.floor + (-self.yard - v).max(0.0) * BANK)
        };
        natural + (shaped - natural) * ends
    }

    /// The axis-aligned box the cut touches, (west, south, east, north).
    fn extent(&self) -> [f64; 4] {
        let inward = self.inward();
        let reach = self.height + self.header;
        let rise = 60.0f64.max(reach / self.angle_deg.to_radians().tan() + 40.0);
        // The banks rise 28 m within 40 m of the yard; the face meets the
        // hill within `rise` (at the site's slope, within 15 m).
        let front = -self.yard - 40.0;
        let corners = [-6.0, self.length + 6.0]
            .into_iter()
            .flat_map(|u| [(u, front), (u, rise)])
            .map(|(u, v)| {
                [
                    self.start[0] + u * self.along[0] + v * inward[0],
                    self.start[1] + u * self.along[1] + v * inward[1],
                ]
            })
            .collect::<Vec<_>>();
        let fold = |f: fn(f64, f64) -> f64, k: usize, start: f64| {
            corners.iter().map(|c| c[k]).fold(start, f)
        };
        [
            fold(f64::min, 0, f64::INFINITY),
            fold(f64::min, 1, f64::INFINITY),
            fold(f64::max, 0, f64::NEG_INFINITY),
            fold(f64::max, 1, f64::NEG_INFINITY),
        ]
    }

    /// The door patch's (west, south, east, north): the cut's extent with
    /// `margin` metres around it, snapped outwards to `parent`'s samples.
    pub fn patch_bounds(&self, parent: &Layer, margin: f64) -> [f64; 4] {
        let [w, s, e, n] = self.extent();
        let snap_down =
            |v: f64, origin: f64| origin + ((v - origin) / parent.cell).floor() * parent.cell;
        let snap_up =
            |v: f64, origin: f64| origin + ((v - origin) / parent.cell).ceil() * parent.cell;
        [
            snap_down(w - margin, parent.west),
            snap_down(s - margin, parent.north),
            snap_up(e + margin, parent.west),
            snap_up(n + margin, parent.north),
        ]
    }

    /// The door patch: a 0.5 m grid over the cut with `margin` metres of
    /// untouched ground around it (the patch's band), its samples on the
    /// parent's sample lines, so away from the cut its bilinear surface is
    /// the parent's exactly. `parent` is the near grid.
    pub fn patch(&self, parent: &Layer, margin: f64) -> Layer {
        let [west, south, east, north] = self.patch_bounds(parent, margin);
        let columns = ((east - west) / PATCH_CELL).round() as u32 + 1;
        let rows = ((north - south) / PATCH_CELL).round() as u32 + 1;
        let mut heights = Vec::with_capacity((columns * rows) as usize);
        for j in 0..rows {
            let y = north - f64::from(j) * PATCH_CELL;
            for i in 0..columns {
                let x = west + f64::from(i) * PATCH_CELL;
                heights.push(self.cut(x, y, parent.bilinear(x, y)) as f32);
            }
        }
        Layer {
            west,
            north,
            cell: PATCH_CELL,
            columns,
            rows,
            heights,
        }
    }
}

fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A near grid of a plain at 0 m rising east of x = 0 at 1 in 3 (18°,
    /// the hill's slope at the site).
    fn hill() -> Layer {
        let side = 81;
        let cell = 10.0;
        let half = f64::from(side - 1) / 2.0 * cell;
        let heights = (0..side)
            .flat_map(|j| (0..side).map(move |i| (i, j)))
            .map(|(i, _)| ((-half + f64::from(i) * cell).max(0.0) / 3.0) as f32)
            .collect();
        Layer {
            west: -half,
            north: half,
            cell,
            columns: side,
            rows: side,
            heights,
        }
    }

    // Value: protects=the door patch is the near grid's own ground except where the cut shapes it (so its edge meets the near grid without a seam, decision R15), and the cut is what the doors need: a level yard, a 60° face, never higher than the hill; fails_when=the patch's samples leave the parent's sample lines, its margin is lost, or the cut adds material or tilts the yard; why_new=the door patch is new (T20, decision R2 B); seam=DoorRow::patch on a synthetic hill; no_claim=the shading of the doors
    #[test]
    fn the_patch_cuts_the_doors_and_keeps_the_hill_elsewhere() {
        let near = hill();
        let row = DoorRow::papoose();
        let patch = row.patch(&near, 20.0);
        assert_eq!(patch.cell, PATCH_CELL);
        // On the parent's sample lines.
        let on_lines = |v: f64, origin: f64| ((v - origin) / near.cell).fract().abs() < 1e-9;
        assert!(on_lines(patch.west, near.west) && on_lines(patch.north, near.north));
        let mut checked = 0;
        for j in 0..patch.rows {
            for i in 0..patch.columns {
                let x = patch.west + f64::from(i) * PATCH_CELL;
                let y = patch.north - f64::from(j) * PATCH_CELL;
                let h = f64::from(patch.heights[(j * patch.columns + i) as usize]);
                let natural = near.bilinear(x, y);
                // Never above the natural ground.
                let (u, v) = row.local(x, y);
                assert!(
                    h <= natural + 1e-4,
                    "({x}, {y}) raised to {h} over {natural}"
                );
                // The margin is untouched.
                if patch.inset(x, y) < 20.0 {
                    assert!((h - natural).abs() < 1e-4, "({x}, {y}) in the margin");
                    checked += 1;
                }
                // The yard is level where the hill stood above it.
                if (5.0..row.length - 5.0).contains(&u)
                    && (-row.yard..-0.5).contains(&v)
                    && natural > row.floor
                {
                    assert!((h - row.floor).abs() < 1e-4, "yard at ({x}, {y}): {h}");
                }
            }
        }
        assert!(checked > 1000);
        // The face rises at 60°: 4 m in from its foot it stands 6.9 m up.
        let (along, inward) = (row.along, row.inward());
        let at = |u: f64, v: f64| {
            let (x, y) = (
                row.start[0] + u * along[0] + v * inward[0],
                row.start[1] + u * along[1] + v * inward[1],
            );
            row.cut(x, y, near.bilinear(x, y))
        };
        let rise = at(80.0, 4.0) - row.floor;
        assert!(
            (rise - 4.0 * 60f64.to_radians().tan()).abs() < 1e-9,
            "{rise}"
        );
    }

    // Value: protects=a Papoose scene whose finest grid does not reach the doors, or whose cells make the door patch huge, is an error at that grid (exit 2 in the CLI, a scene error in the browser) instead of a panic or an allocation the size of the grid's reach; fails_when=papoose_terrain builds the patch before checking it fits, or the check misses a side; why_new=QA reproduced the panic (warp-sim validate exited 101); seam=none; no_claim=the scene validator's own rules
    #[test]
    fn a_grid_that_cannot_hold_the_door_patch_is_an_error() {
        use crate::environment::terrain::tests::png16;
        for (cell, side) in [(10.0, 20), (1e5, 2), (10.0, 41)] {
            let bytes = png16(side, &vec![27_770; (side * side) as usize]);
            let name = blake3::hash(&bytes).to_hex().to_string();
            let assets = AssetBytes::from([(name.clone(), bytes)]);
            let spec = GridSpec {
                asset: name,
                cell,
                samples: side,
            };
            let error = papoose_terrain(&[spec], 0.0, &assets).expect_err("too small");
            assert_eq!(error.grid, 0);
            assert!(
                matches!(error.error, AssetError::Coverage { .. }),
                "{cell} m × {side}: {error}"
            );
        }
    }
}
