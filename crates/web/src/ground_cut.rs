//! How the renderer finds the ground, along one cut through the Arizona
//! site, for the page that shows it (`site/how-it-works.html`).
//!
//! The renderer lays a pyramid over each height grid whose every node holds
//! the highest ground under it, and a ray flying above a node's height
//! crosses the whole node at once (`march_layer` in
//! `crates/render/shaders/env_desert.wgsl`, `render::environment::Terrain`).
//! [`GroundCut::march`] is that march in the vertical plane of a straight
//! cut, so a node is an interval instead of a square, and keeps every node
//! it asks. The planet's curve is left out: 0.5 m over the cut's length.

use render::environment::arizona;
use serde::Serialize;

/// Cells of the cut, each [`CELL`] metres: the site's finest grid.
pub const CELLS: usize = 256;
pub const CELL: f64 = 10.0;

/// The site's seed, and the cut: from `START` metres out along the line
/// from the craft towards the mesa.
const SEED: u32 = 1;
const START: f64 = 700.0;
const TOWARDS: [f64; 2] = [1800.0, 2300.0];

/// The ground along the cut and its pyramid.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GroundCut {
    pub cell: f64,
    /// Ground heights at the `CELLS + 1` samples, in metres.
    pub heights: Vec<f32>,
    /// `levels[k][i]`: the highest ground over cells i·2ᵏ to (i + 1)·2ᵏ.
    pub levels: Vec<Vec<f32>>,
}

/// What asking a node came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// The ray passes above everything in it: crossed at once.
    Skip,
    /// The ground may reach the ray: ask its halves.
    Split,
    /// A single cell, searched for the ground without a hit.
    Miss,
    /// A single cell, and the ray meets the ground in it.
    Hit,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Visit {
    pub level: usize,
    pub node: usize,
    pub answer: Answer,
    /// The stretch of the ray inside the node, metres along the cut.
    pub from: f64,
    pub to: f64,
}

/// A ray's march: the nodes asked, in order, and where it met the ground.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct March {
    pub visits: Vec<Visit>,
    /// (distance along the cut, height) in metres.
    pub hit: Option<[f64; 2]>,
    /// The cells the ray passes until it ends: what a march without the
    /// pyramid would search one by one.
    pub cells_passed: usize,
}

impl GroundCut {
    /// The Arizona site's cut.
    pub fn arizona() -> Self {
        let length = TOWARDS[0].hypot(TOWARDS[1]);
        let heights = (0..=CELLS)
            .map(|i| {
                let along = (START + i as f64 * CELL) / length;
                arizona::height(SEED, TOWARDS[0] * along, TOWARDS[1] * along) as f32
            })
            .collect();
        Self::new(CELL, heights)
    }

    /// A cut of a power of two of cells, one fewer than `heights`.
    fn new(cell: f64, heights: Vec<f32>) -> Self {
        let finest: Vec<f32> = heights.windows(2).map(|h| h[0].max(h[1])).collect();
        assert!(finest.len().is_power_of_two(), "a power of two of cells");
        let mut levels = vec![finest];
        while levels[levels.len() - 1].len() > 1 {
            let coarser = levels[levels.len() - 1]
                .chunks(2)
                .map(|pair| pair[0].max(pair[1]))
                .collect();
            levels.push(coarser);
        }
        Self {
            cell,
            heights,
            levels,
        }
    }

    /// The ground at `x` metres along the cut.
    pub fn height(&self, x: f64) -> f64 {
        let at = (x / self.cell).clamp(0.0, (self.heights.len() - 1) as f64);
        let i = (at as usize).min(self.heights.len() - 2);
        let (a, b) = (f64::from(self.heights[i]), f64::from(self.heights[i + 1]));
        a + (b - a) * (at - i as f64)
    }

    /// Marches the ray from (`x`, `z`), climbing `slope` metres a metre, to
    /// the cut's far end.
    pub fn march(&self, x: f64, z: f64, slope: f64) -> March {
        let cells = self.levels[0].len();
        let end = cells as f64 * self.cell;
        let start = x.clamp(0.0, end);
        let ray = |at: f64| z + (at - start) * slope;
        let top = self.levels.len() - 1;
        let span = (end - start) / self.cell;
        let mut level = top.min(span.max(1.0).log2().ceil() as usize + 1);
        let mut cell = ((start / self.cell) as usize).min(cells);
        let mut at = start;
        let mut out = March {
            visits: Vec::new(),
            hit: None,
            cells_passed: 0,
        };
        let first = cell;
        while cell < cells {
            let node = cell >> level;
            let next = (node + 1) << level;
            let to = next as f64 * self.cell;
            let bound = f64::from(self.levels[level][node]);
            let mut visit = |answer| {
                out.visits.push(Visit {
                    level,
                    node,
                    answer,
                    from: at,
                    to,
                });
            };
            if ray(at).min(ray(to)) > bound {
                visit(Answer::Skip);
            } else if level > 0 {
                visit(Answer::Split);
                level -= 1;
                continue;
            } else {
                // One cell: its ground is a straight line, as the ray is.
                let gap = ray(at) - self.height(at);
                let gap_end = ray(to) - self.height(to);
                if gap <= 0.0 || gap_end <= 0.0 {
                    visit(Answer::Hit);
                    let share = if gap <= 0.0 {
                        0.0
                    } else {
                        gap / (gap - gap_end)
                    };
                    let hit = at + share * (to - at);
                    out.hit = Some([hit, self.height(hit)]);
                    cell += 1;
                    break;
                }
                visit(Answer::Miss);
            }
            at = to;
            cell = next;
            level = (level + 1).min(top);
        }
        out.cells_passed = cell - first;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first cell in which the ray is at or below the ground, by
    /// searching every cell.
    fn first_hit(cut: &GroundCut, x: f64, z: f64, slope: f64) -> Option<usize> {
        let ray = |at: f64| z + (at - x) * slope;
        (0..cut.levels[0].len()).find(|&i| {
            let (a, b) = (i as f64 * cut.cell, (i + 1) as f64 * cut.cell);
            b > x && (ray(a.max(x)) <= cut.height(a.max(x)) || ray(b) <= cut.height(b))
        })
    }

    #[test]
    fn the_march_finds_what_searching_every_cell_finds() {
        let cut = GroundCut::arizona();
        assert_eq!(cut.levels.len(), 9, "256 cells halve eight times");
        let (mut hits, mut misses) = (0, 0);
        for eye in [0.0, 5.0, 333.0, 1200.0] {
            for above in [2.0, 40.0, 120.0] {
                for step in -40..=20 {
                    let (z, slope) = (cut.height(eye) + above, f64::from(step) * 0.005);
                    let march = cut.march(eye, z, slope);
                    let cell = march.hit.map(|[x, _]| {
                        let last = march.visits.last().expect("a hit's cell");
                        assert_eq!((last.level, last.answer), (0, Answer::Hit));
                        assert!((last.from..=last.to).contains(&x));
                        last.node
                    });
                    assert_eq!(
                        cell,
                        first_hit(&cut, eye, z, slope),
                        "{eye} {above} {slope}"
                    );
                    if cell.is_some() {
                        hits += 1
                    } else {
                        misses += 1
                    }
                    // Its stretches join up from the eye to the end.
                    let mut at = eye;
                    for visit in march.visits.iter().filter(|v| v.answer != Answer::Split) {
                        assert_eq!(visit.from, at);
                        at = visit.to;
                    }
                }
            }
        }
        assert!(hits > 50 && misses > 50, "{hits} hits, {misses} misses");
    }

    #[test]
    fn a_ray_above_every_hill_asks_one_node() {
        let cut = GroundCut::arizona();
        let march = cut.march(0.0, 1000.0, 0.0);
        assert_eq!(march.visits.len(), 1);
        assert_eq!(march.visits[0].answer, Answer::Skip);
        assert_eq!((march.hit, march.cells_passed), (None, CELLS));
    }
}
