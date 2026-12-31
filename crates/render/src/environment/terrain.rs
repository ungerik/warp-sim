//! The ground of a desert environment: nested height grids ("layers"),
//! finest first, each blended into the next coarser one across a band at its
//! edge, on a planet of radius [`PLANET_RADIUS`] (`docs/designs/s4-demo.md`,
//! decisions R8, R15 and the Section 2 definition "Terrain on Hillaire's
//! planet").
//!
//! ```text
//!   x east, y north, z up, metres, the origin on the ground under the craft
//!
//!   ┌───────────────── coarsest layer ─────────────────┐  beyond it: the
//!   │ ┌────────── finer layer ──────────┐              │  plain at `base`
//!   │ │░░ band: 2 coarse cells, heights │              │
//!   │ │░░ blend from the coarser layer ░│              │
//!   │ │   to this one                   │              │
//!   │ └─────────────────────────────────┘              │
//!   └──────────────────────────────────────────────────┘
//!
//!   height(x, y) = blend(finest layer holding (x, y), its band, the next
//!                  coarser layer's bilinear height) − (x² + y²) / 2R
//! ```
//!
//! Each layer's samples sit at the centres of its cells; between samples
//! the height is bilinear, and the band's weight grows linearly from 0 at
//! the layer's edge to 1 a band's width inside it, so the ground is
//! continuous everywhere. `env_desert.wgsl` evaluates the same rule in f32
//! (`terrain_height`), so the walking camera stands on the ground the GPU
//! draws.
//!
//! The march over the ground skips empty space with a maximum pyramid per
//! layer (Tevs, Ihrke and Seidel 2008, doi:10.1145/1342250.1342279): level 0
//! holds, per cell between four samples, the largest height the blended
//! surface reaches in it, and each level above the largest of its four
//! children. The curvature term only lowers the ground, so the march
//! subtracts its smallest value over a node from the node's maximum. The
//! pyramids are built once per terrain — either on first upload or up front
//! via [`Terrain::with_precomputed`] (e.g. from an off-main-thread browser
//! worker) — and kept with it: a page's figure uploads its terrain again on
//! every start.

use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The planet's radius in metres: the ground of Hillaire's sky model, which
/// the terrain sits on.
pub const PLANET_RADIUS: f64 = 6_360_000.0;

/// Metres per unit of a height asset's 16-bit samples
/// (`scene::TERRAIN_HEIGHT_STEP`).
pub const HEIGHT_STEP: f64 = 0.05;

/// Most layers a terrain has: three measured grids and the door patch.
pub const MAX_LAYERS: usize = 4;

/// Widest band over which the coarsest layer falls to the plain around it,
/// in metres (at most a quarter of the layer's width): the far ridges sink
/// below the horizon instead of ending in a cliff.
pub const OUTER_BAND: f64 = 4_000.0;

/// The widest a shrub reaches from its foot, in metres: WGSL
/// `plant_candidate`'s tallest shrub, `SHRUB_BASE_HEIGHT +
/// SHRUB_HEIGHT_RANGE`, spread to `1 + SHRUB_SPREAD` times its height
/// (`tests/shader.rs` checks the two agree). [`Terrain::shrub_rise`]
/// bounds the ground a shrub beside a cell stands on with it.
pub const SHRUB_MAX_RADIUS: f64 = 0.72 * 1.7;

/// Asset bytes by the lowercase hexadecimal BLAKE3 hash of their contents,
/// the name a scene gives them.
pub type AssetBytes = BTreeMap<String, Vec<u8>>;

/// One elevation grid as a scene names it: `samples` × `samples` heights
/// `cell` metres apart, centred on the origin, sample (i, j) at
/// x = (i + ½ − samples/2) · cell, y = (samples/2 − j − ½) · cell.
#[derive(Clone, Debug, PartialEq)]
pub struct GridSpec {
    /// BLAKE3 hash of the asset, 64 lowercase hexadecimal digits.
    pub asset: String,
    pub cell: f64,
    pub samples: u32,
}

/// Why an asset cannot be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AssetError {
    #[error("asset {0} is missing")]
    Missing(String),
    #[error("asset {name}: its BLAKE3 hash is {actual}, not its name")]
    Hash { name: String, actual: String },
    #[error("asset {name}: {message}")]
    Decode { name: String, message: String },
    /// The grid does not reach what the site builds on it (Papoose's door
    /// patch).
    #[error("asset {name}: {message}")]
    Coverage { name: String, message: String },
}

/// Why a terrain cannot be built from its grids.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("terrain[{grid}]: {error}")]
pub struct TerrainError {
    /// Index of the grid in the scene's list.
    pub grid: usize,
    pub error: AssetError,
}

/// The 16-bit samples of a height asset, row-major from the north, after
/// checking that `bytes` hash to `name` and hold a `samples` × `samples`
/// 16-bit greyscale PNG.
pub fn decode_heights(bytes: &[u8], name: &str, samples: u32) -> Result<Vec<u16>, AssetError> {
    let actual = blake3::hash(bytes).to_hex().to_string();
    if actual != name {
        return Err(AssetError::Hash {
            name: name.to_owned(),
            actual,
        });
    }
    let fail = |message: String| AssetError::Decode {
        name: name.to_owned(),
        message,
    };
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .map_err(|err| fail(err.to_string()))?;
    let info = reader.info();
    let (width, height) = (info.width, info.height);
    let (color, depth) = (info.color_type, info.bit_depth);
    if (color, depth) != (png::ColorType::Grayscale, png::BitDepth::Sixteen)
        || (width, height) != (samples, samples)
    {
        return Err(fail(format!(
            "a {width}×{height} {color:?} image of {depth:?}-bit samples, not a {samples}×{samples} 16-bit greyscale one"
        )));
    }
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| fail("too large".to_owned()))?;
    let mut buffer = vec![0; size];
    reader
        .next_frame(&mut buffer)
        .map_err(|err| fail(err.to_string()))?;
    // PNG stores 16-bit samples big-endian.
    Ok(buffer
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_be_bytes(*b))
        .collect())
}

/// One height grid of a terrain.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// x of the westmost column of samples and y of the northmost row.
    pub west: f64,
    pub north: f64,
    /// Sample spacing in metres.
    pub cell: f64,
    pub columns: u32,
    pub rows: u32,
    /// Heights in metres above the scene's z = 0 (before the planet's
    /// curvature), row-major from the north.
    pub heights: Vec<f32>,
}

impl Layer {
    /// A grid as a scene names it, its samples already decoded, heights
    /// measured from `elevation_origin`.
    pub fn centred(spec: &GridSpec, samples: &[u16], elevation_origin: f64) -> Self {
        let n = f64::from(spec.samples);
        let half = (n - 1.0) / 2.0 * spec.cell;
        Self {
            west: -half,
            north: half,
            cell: spec.cell,
            columns: spec.samples,
            rows: spec.samples,
            heights: samples
                .iter()
                .map(|&s| (f64::from(s) * HEIGHT_STEP - elevation_origin) as f32)
                .collect(),
        }
    }

    /// x of the eastmost column of samples and y of the southmost row.
    pub fn east(&self) -> f64 {
        self.west + f64::from(self.columns - 1) * self.cell
    }

    pub fn south(&self) -> f64 {
        self.north - f64::from(self.rows - 1) * self.cell
    }

    /// Whether (x, y) lies within the layer's samples (edges included).
    pub fn holds(&self, x: f64, y: f64) -> bool {
        (self.west..=self.east()).contains(&x) && (self.south()..=self.north).contains(&y)
    }

    /// Distance from (x, y) to the layer's nearest edge, in metres
    /// (negative outside).
    pub fn inset(&self, x: f64, y: f64) -> f64 {
        (x - self.west)
            .min(self.east() - x)
            .min(self.north - y)
            .min(y - self.south())
    }

    fn sample(&self, i: u32, j: u32) -> f32 {
        self.heights[(j * self.columns + i) as usize]
    }

    /// The bilinear height at (x, y), clamped to the layer's edge outside
    /// it.
    pub fn bilinear(&self, x: f64, y: f64) -> f64 {
        let gx = ((x - self.west) / self.cell).clamp(0.0, f64::from(self.columns - 1));
        let gy = ((self.north - y) / self.cell).clamp(0.0, f64::from(self.rows - 1));
        let i = (gx.floor() as u32).min(self.columns - 2);
        let j = (gy.floor() as u32).min(self.rows - 2);
        let (fx, fy) = (gx - f64::from(i), gy - f64::from(j));
        let h = |di, dj| f64::from(self.sample(i + di, j + dj));
        let top = h(0, 0) + (h(1, 0) - h(0, 0)) * fx;
        let bottom = h(0, 1) + (h(1, 1) - h(0, 1)) * fx;
        top + (bottom - top) * fy
    }
}

/// The ground of a desert environment.
#[derive(Clone, Debug)]
pub struct Terrain {
    /// Finest first; each lies inside the next with room for its band.
    layers: Vec<Layer>,
    /// Height of the plain beyond the coarsest layer, in metres above z = 0.
    base: f64,
    /// The highest sample of any layer, or the plain if that is higher:
    /// computed once, as every revision's parameters need it.
    top: f32,
    /// Every layer's maximum pyramid, built on first use.
    pyramids: OnceLock<Vec<Vec<Level>>>,
    /// Every layer's [`Terrain::steepest`], measured on first use.
    steepness: OnceLock<Vec<f64>>,
}

/// The pyramids follow from the layers: two terrains are the same ground
/// whether or not either has built them.
impl PartialEq for Terrain {
    fn eq(&self, other: &Self) -> bool {
        (&self.layers, self.base, self.top) == (&other.layers, other.base, other.top)
    }
}

impl Terrain {
    /// The terrain of a measured site: the scene's grids, finest first,
    /// decoded from `assets` and measured from `elevation_origin`. The
    /// plain beyond them lies at the median height of the coarsest grid's
    /// edge.
    pub fn measured(
        grids: &[GridSpec],
        elevation_origin: f64,
        assets: &AssetBytes,
    ) -> Result<Self, TerrainError> {
        let mut layers = Vec::with_capacity(grids.len());
        for (grid, spec) in grids.iter().enumerate() {
            let bytes = assets.get(&spec.asset).ok_or_else(|| TerrainError {
                grid,
                error: AssetError::Missing(spec.asset.clone()),
            })?;
            let samples = decode_heights(bytes, &spec.asset, spec.samples)
                .map_err(|error| TerrainError { grid, error })?;
            layers.push(Layer::centred(spec, &samples, elevation_origin));
        }
        let base = layers.last().map_or(0.0, edge_median);
        Ok(Self::new(layers, base))
    }

    /// A terrain of `layers`, finest first, each inside the next with room
    /// for its band, at most [`MAX_LAYERS`], each at least 2 × 2 samples,
    /// over a plain at `base`.
    pub fn new(layers: Vec<Layer>, base: f64) -> Self {
        assert!(
            (1..=MAX_LAYERS).contains(&layers.len()),
            "1 to {MAX_LAYERS} layers"
        );
        for layer in &layers {
            assert!(layer.columns >= 2 && layer.rows >= 2, "2 × 2 samples");
            assert_eq!(layer.heights.len(), (layer.columns * layer.rows) as usize);
        }
        let top = layers
            .iter()
            .flat_map(|layer| layer.heights.iter().copied())
            .fold(base as f32, f32::max);
        Self {
            layers,
            base,
            top,
            pyramids: OnceLock::new(),
            steepness: OnceLock::new(),
        }
    }

    /// [`Terrain::new`] with every layer's maximum pyramid and steepest slope
    /// already computed (for instance, in a Web Worker): validates every
    /// level's dimensions and populates the caches so the first upload does
    /// no CPU work on the caller's thread.
    pub fn with_precomputed(
        layers: Vec<Layer>,
        base: f64,
        pyramids: Vec<Vec<Level>>,
        steepness: Vec<f64>,
    ) -> Self {
        let terrain = Self::new(layers, base);
        assert_eq!(
            pyramids.len(),
            terrain.layers.len(),
            "one pyramid per layer"
        );
        assert_eq!(
            steepness.len(),
            terrain.layers.len(),
            "one steepness per layer"
        );
        for (layer, pyramid) in terrain.layers.iter().zip(&pyramids) {
            assert_eq!(
                pyramid.len() as u32,
                levels(layer),
                "pyramid level count must match layer"
            );
            let (mut w, mut h) = (layer.columns - 1, layer.rows - 1);
            for level in pyramid {
                assert_eq!((level.width, level.height), (w, h), "pyramid level shape");
                assert_eq!(
                    level.texels.len(),
                    (w * h) as usize,
                    "pyramid level texel count"
                );
                w = w.div_ceil(2);
                h = h.div_ceil(2);
            }
        }
        for &slope in &steepness {
            assert!(
                slope.is_finite() && slope >= 0.0,
                "finite non-negative slope"
            );
        }
        let _ = terrain.pyramids.set(pyramids);
        let _ = terrain.steepness.set(steepness);
        terrain
    }

    /// The terrain with `layer` as its new finest layer, inside the old
    /// finest with room for its band.
    pub fn with_finest(mut self, layer: Layer) -> Self {
        assert!(
            self.layers.len() < MAX_LAYERS,
            "at most {MAX_LAYERS} layers"
        );
        let parent = &self.layers[0];
        let band = 2.0 * parent.cell;
        for (x, y) in [(layer.west, layer.north), (layer.east(), layer.south())] {
            assert!(
                parent.inset(x, y) >= band,
                "the new layer lies inside the old finest"
            );
        }
        self.top = layer.heights.iter().copied().fold(self.top, f32::max);
        self.layers.insert(0, layer);
        self.pyramids = OnceLock::new();
        self.steepness = OnceLock::new();
        self
    }

    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    pub fn base(&self) -> f64 {
        self.base
    }

    /// The highest sample of any layer, or the plain if that is higher.
    pub fn top(&self) -> f32 {
        self.top
    }

    /// Width of layer `l`'s band, in metres: two cells of the next coarser
    /// layer, or for the coarsest [`OUTER_BAND`] or a quarter of its width,
    /// whichever is less.
    pub fn band(&self, l: usize) -> f64 {
        match self.layers.get(l + 1) {
            Some(coarser) => 2.0 * coarser.cell,
            None => {
                let layer = &self.layers[l];
                let width = (layer.east() - layer.west).min(layer.north - layer.south());
                OUTER_BAND.min(0.25 * width)
            }
        }
    }

    /// Height of what lies around layer `l` at (x, y): the next coarser
    /// layer's bilinear height, or the plain.
    fn around(&self, l: usize, x: f64, y: f64) -> f64 {
        self.layers
            .get(l + 1)
            .map_or(self.base, |coarser| coarser.bilinear(x, y))
    }

    /// The ground's height at (x, y) in layer `l`, blended across its band,
    /// before the planet's curvature.
    pub fn layer_height(&self, l: usize, x: f64, y: f64) -> f64 {
        let layer = &self.layers[l];
        let fine = layer.bilinear(x, y);
        let w = (layer.inset(x, y) / self.band(l)).clamp(0.0, 1.0);
        if w >= 1.0 {
            return fine;
        }
        let coarse = self.around(l, x, y);
        coarse + (fine - coarse) * w
    }

    /// The ground's height z at (x, y): the finest layer holding the point,
    /// blended across its band, lowered by the planet's curvature.
    pub fn height(&self, x: f64, y: f64) -> f64 {
        let flat = match self.layers.iter().position(|layer| layer.holds(x, y)) {
            Some(l) => self.layer_height(l, x, y),
            None => self.base,
        };
        flat - (x * x + y * y) / (2.0 * PLANET_RADIUS)
    }

    /// The maximum pyramid of layer `l`: level 0 has a texel per cell
    /// between four samples, (columns − 1) × (rows − 1), holding the largest
    /// height the blended surface reaches in that cell; each level above
    /// halves the size (rounding up) and holds the largest of its children,
    /// up to a single texel. Row-major from the north, like the samples.
    /// Built with every layer's the first time one is asked for.
    pub fn pyramid(&self, l: usize) -> &[Level] {
        &self.pyramids.get_or_init(|| {
            (0..self.layers.len())
                .map(|l| self.build_pyramid(l))
                .collect()
        })[l]
    }

    fn build_pyramid(&self, l: usize) -> Vec<Level> {
        let layer = &self.layers[l];
        let (w, h) = (layer.columns - 1, layer.rows - 1);
        let band = self.band(l);
        let mut texels = Vec::with_capacity((w * h) as usize);
        for j in 0..h {
            for i in 0..w {
                let mut top = [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .map(|(di, dj)| layer.sample(i + di, j + dj))
                    .into_iter()
                    .fold(f32::NEG_INFINITY, f32::max);
                // A cell reaching into the band also holds heights between
                // its own and the coarser layer's.
                let inset = (f64::from(i).min(f64::from(w - i - 1)))
                    .min(f64::from(j).min(f64::from(h - j - 1)))
                    * layer.cell;
                if inset < band {
                    let x0 = layer.west + f64::from(i) * layer.cell;
                    let y0 = layer.north - f64::from(j) * layer.cell;
                    let (_, around) =
                        self.around_range(l, x0, y0 - layer.cell, x0 + layer.cell, y0);
                    top = top.max(around);
                }
                texels.push(top);
            }
        }
        let mut levels = vec![Level {
            width: w,
            height: h,
            texels,
        }];
        while let Some(below) = levels.last().filter(|l| l.width > 1 || l.height > 1) {
            levels.push(below.reduced());
        }
        levels
    }

    /// The least and the largest height around layer `l` over the
    /// rectangle [x0, x1] × [y0, y1]: the coarser layer's samples whose
    /// bilinear cells cover it, or the plain.
    fn around_range(&self, l: usize, x0: f64, y0: f64, x1: f64, y1: f64) -> (f32, f32) {
        let Some(c) = self.layers.get(l + 1) else {
            return (self.base as f32, self.base as f32);
        };
        let column = |x: f64| ((x - c.west) / c.cell).clamp(0.0, f64::from(c.columns - 1));
        let row = |y: f64| ((c.north - y) / c.cell).clamp(0.0, f64::from(c.rows - 1));
        let (i0, i1) = (column(x0).floor() as u32, column(x1).ceil() as u32);
        let (j0, j1) = (row(y1).floor() as u32, row(y0).ceil() as u32);
        let (mut low, mut top) = (f32::INFINITY, f32::NEG_INFINITY);
        for j in j0..=j1 {
            for i in i0..=i1 {
                low = low.min(c.sample(i, j));
                top = top.max(c.sample(i, j));
            }
        }
        (low, top)
    }

    /// The steepest the blended ground of layer `l` rises, in metres per
    /// metre (before the planet's curvature, which adds at most
    /// 6 × 10⁻⁴ within 4 km of the origin). A bilinear cell's slope along x
    /// is at most the larger of its two edges' rises across it, so its
    /// gradient is at most the root of the sum of the squares of the largest
    /// along x and along y; across the band the blend w·fine + (1 − w)·coarse
    /// adds |∇w| · |fine − coarse| to the steeper of the two, with |∇w| at
    /// most 1/band. Measured with every layer's the first time one is asked
    /// for.
    pub fn steepest(&self, l: usize) -> f64 {
        self.steepness.get_or_init(|| {
            let cores: Vec<f64> = self.layers.iter().map(steepest_cell).collect();
            (0..self.layers.len())
                .map(|l| {
                    let coarse = cores.get(l + 1).copied().unwrap_or(0.0);
                    cores[l].max(cores[l].max(coarse) + self.band_gap(l) / self.band(l))
                })
                .collect()
        })[l]
    }

    /// The most the fine and the coarse heights of layer `l`'s band differ.
    fn band_gap(&self, l: usize) -> f64 {
        let layer = &self.layers[l];
        let (w, h) = (layer.columns - 1, layer.rows - 1);
        let band = self.band(l);
        // Only the cells within this many of an edge reach into the band:
        // a row away from the edges has them at its two ends.
        let reach = (band / layer.cell).ceil().min(f64::from(w.max(h))) as u32;
        let mut gap = 0.0f32;
        for j in 0..h {
            let columns: Box<dyn Iterator<Item = u32>> = if j < reach || h - j - 1 < reach {
                Box::new(0..w)
            } else {
                Box::new((0..reach.min(w)).chain(w.saturating_sub(reach).max(reach)..w))
            };
            for i in columns {
                let inset = (f64::from(i).min(f64::from(w - i - 1)))
                    .min(f64::from(j).min(f64::from(h - j - 1)))
                    * layer.cell;
                if inset >= band {
                    continue;
                }
                let corners =
                    [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(di, dj)| layer.sample(i + di, j + dj));
                let low = corners.into_iter().fold(f32::INFINITY, f32::min);
                let top = corners.into_iter().fold(f32::NEG_INFINITY, f32::max);
                let x0 = layer.west + f64::from(i) * layer.cell;
                let y0 = layer.north - f64::from(j) * layer.cell;
                let (around_low, around_top) =
                    self.around_range(l, x0, y0 - layer.cell, x0 + layer.cell, y0);
                gap = gap.max(top - around_low).max(around_top - low);
            }
        }
        f64::from(gap)
    }

    /// How far above a stretch of layer `l`'s ground a shrub standing
    /// beside it may stand, in metres: [`SHRUB_MAX_RADIUS`] times the
    /// steepest ground it may stand on, in this layer or the layers next to
    /// it. WGSL `march_layer` walks the shrubs only where the chord comes
    /// within the shrub's height and this of the ground below it.
    pub fn shrub_rise(&self, l: usize) -> f32 {
        let next = |k: Option<usize>| {
            k.filter(|&k| k < self.layers.len())
                .map_or(0.0, |k| self.steepest(k))
        };
        let steepest = self
            .steepest(l)
            .max(next(l.checked_sub(1)))
            .max(next(Some(l + 1)));
        (SHRUB_MAX_RADIUS * steepest) as f32
    }
}

/// The steepest a layer's bilinear ground rises within a cell, in metres
/// per metre ([`Terrain::steepest`]).
fn steepest_cell(layer: &Layer) -> f64 {
    let columns = layer.columns as usize;
    let mut steepest = 0.0f32;
    for (north, south) in layer
        .heights
        .chunks_exact(columns)
        .zip(layer.heights.chunks_exact(columns).skip(1))
    {
        for i in 0..columns - 1 {
            let along_x = (north[i + 1] - north[i])
                .abs()
                .max((south[i + 1] - south[i]).abs());
            let along_y = (south[i] - north[i])
                .abs()
                .max((south[i + 1] - north[i + 1]).abs());
            steepest = steepest.max(along_x * along_x + along_y * along_y);
        }
    }
    f64::from(steepest).sqrt() / layer.cell
}

/// Levels of a layer's maximum pyramid ([`Terrain::pyramid`]): halving its
/// cells, rounding up, until one is left.
pub fn levels(layer: &Layer) -> u32 {
    let cells = (layer.columns - 1).max(layer.rows - 1);
    1 + cells.next_power_of_two().trailing_zeros()
}

/// The median height of a layer's edge samples.
fn edge_median(layer: &Layer) -> f64 {
    let (w, h) = (layer.columns, layer.rows);
    let mut edge: Vec<f32> = (0..w)
        .flat_map(|i| [layer.sample(i, 0), layer.sample(i, h - 1)])
        .chain((1..h - 1).flat_map(|j| [layer.sample(0, j), layer.sample(w - 1, j)]))
        .collect();
    edge.sort_by(f32::total_cmp);
    f64::from(edge[edge.len() / 2])
}

/// One level of a maximum pyramid.
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub width: u32,
    pub height: u32,
    /// Row-major.
    pub texels: Vec<f32>,
}

impl Level {
    /// The level above: half the size, rounded up, each texel the largest
    /// of its (up to four) children.
    fn reduced(&self) -> Self {
        let (w, h) = (self.width.div_ceil(2), self.height.div_ceil(2));
        let mut texels = Vec::with_capacity((w * h) as usize);
        for j in 0..h {
            for i in 0..w {
                let mut top = f32::NEG_INFINITY;
                for (ci, cj) in [
                    (2 * i, 2 * j),
                    (2 * i + 1, 2 * j),
                    (2 * i, 2 * j + 1),
                    (2 * i + 1, 2 * j + 1),
                ] {
                    if ci < self.width && cj < self.height {
                        top = top.max(self.texels[(cj * self.width + ci) as usize]);
                    }
                }
                texels.push(top);
            }
        }
        Self {
            width: w,
            height: h,
            texels,
        }
    }

    pub fn at(&self, i: u32, j: u32) -> f32 {
        self.texels[(j * self.width + i) as usize]
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A 16-bit greyscale PNG of `samples` (row-major, `side` a side).
    pub(crate) fn png16(side: u32, samples: &[u16]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, side, side);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Sixteen);
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_be_bytes()).collect();
        let mut writer = encoder.write_header().expect("PNG header");
        writer.write_image_data(&data).expect("PNG data");
        writer.finish().expect("PNG end");
        bytes
    }

    fn name(bytes: &[u8]) -> String {
        blake3::hash(bytes).to_hex().to_string()
    }

    /// A layer of `side` samples `cell` apart centred on the origin, its
    /// heights `f(x, y)`.
    fn layer(side: u32, cell: f64, f: impl Fn(f64, f64) -> f64) -> Layer {
        let half = f64::from(side - 1) / 2.0 * cell;
        let heights = (0..side)
            .flat_map(|j| (0..side).map(move |i| (i, j)))
            .map(|(i, j)| f(-half + f64::from(i) * cell, half - f64::from(j) * cell) as f32)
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

    // Value: protects=a terrain asset is used only when its bytes are the ones its scene names (the revision id covers the name), and it decodes to the heights the fetch script wrote, 5 cm a step, measured from the scene's elevation origin; fails_when=the hash check is skipped or compares the wrong thing, samples are read little-endian, or the step or origin is misapplied; why_new=the asset path is new (decision R3, D14 A); seam=Terrain::measured; no_claim=the GPU's copy of the heights
    #[test]
    fn assets_are_checked_by_their_hash_and_decoded_in_metres() {
        let samples: Vec<u16> = (0..9).map(|k| 20_000 + 100 * k).collect();
        let bytes = png16(3, &samples);
        let spec = GridSpec {
            asset: name(&bytes),
            cell: 10.0,
            samples: 3,
        };
        let assets = AssetBytes::from([(spec.asset.clone(), bytes.clone())]);
        let terrain = Terrain::measured(std::slice::from_ref(&spec), 1000.0, &assets).unwrap();
        let l = &terrain.layers()[0];
        assert_eq!((l.west, l.north, l.columns), (-10.0, 10.0, 3));
        // Sample (1, 1) is the origin: 20 400 × 0.05 − 1000 m.
        assert!((l.bilinear(0.0, 0.0) - 20.0).abs() < 1e-4);
        // (2, 0) is the north-east corner: 20 200 × 0.05 − 1000.
        assert!((l.bilinear(10.0, 10.0) - 10.0).abs() < 1e-4);

        let missing = Terrain::measured(std::slice::from_ref(&spec), 0.0, &AssetBytes::new());
        assert_eq!(
            missing.unwrap_err().error,
            AssetError::Missing(spec.asset.clone())
        );

        let mut stale = bytes.clone();
        let last = stale.len() - 1;
        stale[last] ^= 1;
        let assets = AssetBytes::from([(spec.asset.clone(), stale)]);
        let err = Terrain::measured(std::slice::from_ref(&spec), 0.0, &assets).unwrap_err();
        assert!(matches!(err.error, AssetError::Hash { .. }), "{err}");

        let wrong_size = GridSpec {
            samples: 4,
            ..spec.clone()
        };
        let assets = AssetBytes::from([(spec.asset.clone(), bytes)]);
        let err = Terrain::measured(&[wrong_size], 0.0, &assets).unwrap_err();
        assert!(
            err.to_string().contains("not a 4×4 16-bit greyscale"),
            "{err}"
        );
    }

    // Value: protects=the ground has no seam where one grid hands over to the next or ends at the plain, so the walking camera never hops and no crack shows (decision R15, D26 A); fails_when=the band's weight runs the wrong way, the band is measured in the wrong layer's cells, or the coarser layer is not the one blended in; why_new=nested grids are new (R8, D19 A); seam=Terrain::height; no_claim=the GPU's copy of the rule (env_probe)
    #[test]
    fn the_ground_is_continuous_across_every_layer_edge() {
        // A fine layer of a slope, inside a coarse one of another slope.
        let fine = layer(21, 10.0, |x, y| 0.05 * x + 0.02 * y + 3.0);
        let coarse = layer(41, 30.0, |x, y| -0.03 * x + 0.04 * y);
        let terrain = Terrain::new(vec![fine, coarse], -20.0);
        let curvature = |x: f64, y: f64| (x * x + y * y) / (2.0 * PLANET_RADIUS);
        let mut worst: f64 = 0.0;
        // Walk east along three rows across both edges, in 1 cm steps.
        for y in [0.0, 47.0, 99.0] {
            let mut previous = terrain.height(-700.0, y);
            let mut x = -700.0;
            while x < 700.0 {
                x += 0.01;
                let h = terrain.height(x, y);
                worst = worst.max((h - previous).abs());
                previous = h;
            }
        }
        // Slopes of 0.05 m/m and the band's blend, 9 m over 60 m, move the
        // ground by at most about 2 mm per centimetre; a seam would be
        // metres.
        assert!(worst < 0.005, "a jump of {worst} m");
        // Deep inside the fine layer the fine heights hold; past both, the
        // plain.
        let inner = terrain.height(10.0, 20.0) + curvature(10.0, 20.0);
        assert!((inner - (0.5 + 0.4 + 3.0)).abs() < 1e-5, "{inner}");
        let plain = terrain.height(900.0, 0.0) + curvature(900.0, 0.0);
        assert!((plain + 20.0).abs() < 1e-9);
        // The planet's curvature: 0.5 m lower at 2.5 km.
        assert!((curvature(2_522.0, 0.0) - 0.5).abs() < 1e-3);
    }

    // Value: protects=the march can skip a pyramid node only where no ground rises above the node's maximum, so rays never pass through hills or the band between grids; fails_when=a level drops a child at an odd edge, level 0 ignores the band's coarser heights, or the reduction stops before one texel; why_new=the pyramid is new (decision R15: each grid's pyramid bounds the blended surface); seam=Terrain::pyramid; no_claim=the GPU's traversal of it (env_probe)
    #[test]
    fn every_pyramid_level_bounds_the_blended_ground_below_it() {
        let bumpy = |x: f64, y: f64| 30.0 * (x / 37.0).sin() * (y / 23.0).cos();
        let fine = layer(23, 10.0, bumpy);
        let coarse = layer(15, 30.0, |x, y| 50.0 + 0.1 * x - bumpy(y, x));
        let terrain = Terrain::new(vec![fine, coarse], 80.0);
        for l in 0..2 {
            let layer = &terrain.layers()[l];
            let levels = terrain.pyramid(l);
            let top = levels.last().unwrap();
            assert_eq!((top.width, top.height), (1, 1), "layer {l}");
            assert_eq!(levels.len() as u32, super::levels(layer));
            assert_eq!(
                (levels[0].width, levels[0].height),
                (layer.columns - 1, layer.rows - 1)
            );
            // Sample the blended ground densely; every level's texel over a
            // point bounds the height there.
            let steps = 8 * (layer.columns - 1);
            for sj in 0..=steps {
                for si in 0..=steps {
                    let gx = f64::from(si) / 8.0;
                    let gy = f64::from(sj) / 8.0;
                    let x = layer.west + gx * layer.cell;
                    let y = layer.north - gy * layer.cell;
                    let h = terrain.layer_height(l, x, y) as f32;
                    let cell = |g: f64, n: u32| (g.floor() as u32).min(n - 2);
                    let (i, j) = (cell(gx, layer.columns), cell(gy, layer.rows));
                    for (k, level) in levels.iter().enumerate() {
                        let bound = level.at(i >> k, j >> k);
                        assert!(
                            h <= bound + 1e-4,
                            "layer {l} level {k}: {h} above {bound} at ({x}, {y})"
                        );
                    }
                }
            }
        }
    }

    // Value: protects=a terrain builds its pyramids once and keeps them (a page's figure uploads its terrain again at every start, and building them takes 6 to 9 ms in WASM), a new finest layer drops the old ones, and a terrain whose pyramids are built is the same ground as one whose are not; fails_when=pyramid() builds afresh on every call, with_finest keeps the pyramids of the layers before it (layer 0's would be the old finest's), or PartialEq compares the cache; why_new=the cache is new (docs/performance.md); seam=none; no_claim=what the levels hold (every_pyramid_level_bounds_the_blended_ground_below_it)
    #[test]
    fn a_terrain_builds_its_pyramids_once() {
        let terrain = Terrain::new(vec![layer(9, 10.0, |x, y| x + 2.0 * y)], 0.0);
        let unbuilt = terrain.clone();
        let first = terrain.pyramid(0).as_ptr();
        assert_eq!(terrain.pyramid(0).as_ptr(), first, "built again");
        assert_eq!(terrain, unbuilt);
        let finer = terrain.clone().with_finest(layer(3, 5.0, |_, _| 7.0));
        assert_eq!(finer.pyramid(0)[0].width, 2, "the new finest layer's");
        assert_eq!(finer.pyramid(1), terrain.pyramid(0));
    }

    // Value: protects=the shader walks shrubs only within shrub_rise of the ground below a node, so shrub_rise must bound how far the ground beside it rises: Terrain::steepest bounds the blended ground's slope, band included, and a new finest layer measures it again; fails_when=a cell's slope misses its diagonal, the band's blend term is dropped (a fine grid over a coarse one that disagrees), the steepness is cached across with_finest, or shrub_rise forgets the layers next to it; why_new=/code-review 2026-11-21 (the fixed 4 m SHRUB_REACH assumed slopes under 69°; Papoose's ground reaches 72°); seam=Terrain::steepest; no_claim=the GPU's use of it (env_probe's shrubs_on_a_cliff_face_are_met_from_the_ground_below)
    #[test]
    fn the_steepest_slope_bounds_the_blended_ground() {
        // A bumpy fine grid inside a coarse ramp it disagrees with, so the
        // band between them is steeper than either.
        let fine = layer(65, 5.0, |x, y| {
            0.2 * x + 8.0 * (0.3 * x).sin() * (0.2 * y).cos()
        });
        let coarse = layer(33, 30.0, |x, y| 0.2 * x + 5.0 * (y / 40.0).sin() + 40.0);
        let terrain = Terrain::new(vec![fine, coarse], 0.0);
        let steepest = |x: f64, y: f64| {
            let l = terrain
                .layers()
                .iter()
                .position(|layer| layer.holds(x, y))
                .unwrap_or(terrain.layers().len() - 1);
            terrain.steepest(l)
        };
        // Every 10 cm step along x, y and the diagonal, out to the coarse
        // grid's band.
        let (h, step) = (0.1, 0.1 / 2f64.sqrt());
        let flat = |x: f64, y: f64| terrain.height(x, y) + (x * x + y * y) / (2.0 * PLANET_RADIUS);
        let mut most: f64 = 0.0;
        for j in -300..300 {
            for i in -300..300 {
                let (x, y) = (f64::from(i) * 0.77, f64::from(j) * 0.77);
                let z = flat(x, y);
                for (dx, dy, len) in [(h, 0.0, h), (0.0, h, h), (step, step, h)] {
                    let slope = (flat(x + dx, y + dy) - z).abs() / len;
                    let bound = steepest(x, y).max(steepest(x + dx, y + dy));
                    assert!(slope <= bound + 1e-3, "{slope} > {bound} at ({x}, {y})");
                    most = most.max(slope);
                }
            }
        }
        // Not loose by much: the band's blend term is a bound, not a slope.
        assert!(
            terrain.steepest(0) < 3.0 * most,
            "{} against {most}",
            terrain.steepest(0)
        );
        // A shrub beside layer 1 may stand in layer 0, and the reverse.
        let widest = terrain.steepest(0).max(terrain.steepest(1));
        for l in 0..2 {
            assert_eq!(
                f64::from(terrain.shrub_rise(l)),
                (SHRUB_MAX_RADIUS * widest) as f32 as f64
            );
        }
        // A cliff in a new finest layer is measured again.
        let level = Terrain::new(vec![layer(33, 30.0, |_, _| 0.0)], 0.0);
        assert_eq!(level.steepest(0), 0.0);
        let cliff = level.with_finest(layer(9, 1.0, |x, _| if x <= 0.0 { 0.0 } else { 4.0 }));
        assert!(cliff.steepest(0) >= 4.0 && cliff.steepest(1) == 0.0);
    }

    #[test]
    fn odd_levels_keep_their_last_row_and_column() {
        let level = Level {
            width: 3,
            height: 3,
            texels: vec![0.0, 0.0, 9.0, 0.0, 0.0, 0.0, 7.0, 0.0, 8.0],
        };
        let up = level.reduced();
        assert_eq!((up.width, up.height), (2, 2));
        assert_eq!(up.texels, vec![0.0, 9.0, 7.0, 8.0]);
    }
}
