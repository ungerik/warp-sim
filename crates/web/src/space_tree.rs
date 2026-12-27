//! An octree over a scene's curvature, for the page that shows how a
//! picture is traced (`site/raytracing.html`).
//!
//! The renderer has none: it cuts rays into steps, not space into cells
//! (`docs/designs/warp-sim.md`, premise 4). This one shows what the idea
//! looks like. Its finest cells carry the engine's own bounds
//! ([`metric::bounds::BoundsGrid`]), each larger cell the strongest
//! curvature of its eight children, and a cell is split while light could
//! bend too much inside it:
//!
//! ```text
//!   certified flat, or wholly inside the horizon ──► leaf
//!   width · max|Γ| ≤ BEND ─────────────────────────► leaf
//!   else ──► its eight children, down to the finest level
//! ```

use metric::bounds::{BoundsGrid, DomainBox};
use metric::{Christoffel, MetricProvider};
use serde::Serialize;

/// Halvings of the whole cube down to its finest cells: 2⁶ along an edge.
pub const DEPTH: u32 = 6;
/// Half the cube's edge, in the scene's lengths: it holds the camera.
pub const HALF_EXTENT: f64 = 24.0;
/// The most width · max|Γ| of an unsplit cell: about the angle, in radians,
/// light may turn by on its way through.
pub const BEND: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Certified flat: light crosses it in a straight line.
    Flat,
    Curved,
    /// Wholly inside a horizon, where no ray goes on.
    Inside,
}

/// A cell without children: cell `at` of the 2^`level` along each axis.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Leaf {
    pub level: u32,
    pub at: [u32; 3],
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SpaceTree {
    pub half_extent: f64,
    pub depth: u32,
    pub bend: f64,
    pub leaves: Vec<Leaf>,
}

/// What the splitting rule asks of a cell; `bound` is its largest |Γ|
/// outside a horizon.
#[derive(Clone, Copy)]
struct Cell {
    flat: bool,
    inside: bool,
    bound: f64,
}

impl SpaceTree {
    pub fn new<M: MetricProvider + Christoffel + ?Sized>(metric: &M) -> Self {
        let n = 1usize << DEPTH;
        let domain = DomainBox::cube(HALF_EXTENT);
        let grid = BoundsGrid::from_analytic(metric, domain, [n; 3], 0.0, 2, 1.5);
        let width = 2.0 * HALF_EXTENT / n as f64;
        let mut finest = Vec::with_capacity(n * n * n);
        for (i, bounds) in grid.cells().iter().enumerate() {
            let at = [i / (n * n), i / n % n, i % n];
            let inside = (0..8).all(|corner| {
                let x = |a: usize| (at[a] + (corner >> a & 1)) as f64 * width - HALF_EXTENT;
                metric.inside_horizon(&[0.0, x(0), x(1), x(2)], 0.0)
            });
            finest.push(Cell {
                flat: bounds.empty,
                inside,
                bound: if inside { 0.0 } else { bounds.max_christoffel },
            });
        }
        // levels[k] has 2^k cells along each axis.
        let mut levels = vec![finest];
        for level in (0..DEPTH).rev() {
            let n = 1usize << level;
            let children = &levels[levels.len() - 1];
            let cells = (0..n * n * n)
                .map(|i| {
                    let at = [i / (n * n), i / n % n, i % n];
                    let eight = (0..8).map(|c| {
                        let x = |a: usize| 2 * at[a] + (c >> a & 1);
                        children[(x(0) * 2 * n + x(1)) * 2 * n + x(2)]
                    });
                    eight.fold(
                        Cell {
                            flat: true,
                            inside: true,
                            bound: 0.0,
                        },
                        |all, c| Cell {
                            flat: all.flat && c.flat,
                            inside: all.inside && c.inside,
                            bound: all.bound.max(c.bound),
                        },
                    )
                })
                .collect();
            levels.push(cells);
        }
        levels.reverse();
        let mut tree = Self {
            half_extent: HALF_EXTENT,
            depth: DEPTH,
            bend: BEND,
            leaves: Vec::new(),
        };
        tree.split(&levels, 0, [0; 3]);
        tree
    }

    fn split(&mut self, levels: &[Vec<Cell>], level: u32, at: [u32; 3]) {
        let n = 1usize << level;
        let [x, y, z] = at.map(|c| c as usize);
        let cell = levels[level as usize][(x * n + y) * n + z];
        let width = 2.0 * HALF_EXTENT / n as f64;
        if cell.flat || cell.inside || width * cell.bound <= BEND || level == DEPTH {
            self.leaves.push(Leaf {
                level,
                at,
                kind: match cell {
                    Cell { flat: true, .. } => Kind::Flat,
                    Cell { inside: true, .. } => Kind::Inside,
                    _ => Kind::Curved,
                },
            });
            return;
        }
        for child in 0..8 {
            let axis = |a: usize| 2 * at[a] + (child >> a & 1);
            self.split(levels, level + 1, [axis(0), axis(1), axis(2)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use metric::{Analytic, AnalyticProvider, TracingDirection};

    /// The leaves' volume, in finest cells.
    fn volume(tree: &SpaceTree) -> u64 {
        let of = |leaf: &Leaf| 1u64 << (3 * (DEPTH - leaf.level));
        tree.leaves.iter().map(of).sum()
    }

    fn tree(entities: &str) -> (SpaceTree, AnalyticProvider) {
        let json = format!(
            r#"{{ "schema_version": 1, "name": "tree", "entities": [{entities}],
                "camera": {{ "model": "pinhole", "time": 0.0, "position": [0.0, -20.0, 4.0],
                    "look_at": [0.0, 0.0, 0.0], "up": [0.0, 0.0, 1.0],
                    "vertical_fov_deg": 50.0, "width": 64, "height": 36 }} }}"#
        );
        let (scene, _) = scene::parse_with_revision(&json).expect("a scene");
        let provider = diff::columns::inputs(&scene)
            .metric
            .provider(TracingDirection::BackwardNull);
        (SpaceTree::new(&provider), provider)
    }

    #[test]
    fn flat_space_is_one_cell() {
        let provider = Analytic::Minkowski.provider(TracingDirection::BackwardNull);
        let leaves = SpaceTree::new(&provider).leaves;
        assert_eq!(leaves.len(), 1);
        assert_eq!((leaves[0].level, leaves[0].kind), (0, Kind::Flat));
    }

    #[test]
    fn a_holes_cells_shrink_towards_it_and_fill_the_cube() {
        let (tree, _) = tree(
            r#"{ "kind": "black_hole", "id": "h", "mass": 1.0, "spin": 0.0, "position": [0.0, 0.0, 0.0] }"#,
        );
        assert_eq!(volume(&tree), 1 << (3 * DEPTH));
        assert!(tree.leaves.iter().any(|l| l.kind == Kind::Inside));
        assert!(
            tree.leaves.iter().all(|l| l.kind != Kind::Flat),
            "gravity reaches everywhere"
        );
        // The leaf at the horizon's edge against the cube's corner.
        let level_at = |p: [f64; 3]| {
            let holds = |l: &&Leaf| {
                let n = f64::from(1u32 << l.level);
                (0..3).all(|a| ((p[a] + HALF_EXTENT) / (2.0 * HALF_EXTENT) * n) as u32 == l.at[a])
            };
            tree.leaves.iter().find(holds).expect("a leaf").level
        };
        let (near, middle, far) = (
            level_at([2.1, 0.1, 0.1]),
            level_at([8.0, 0.1, 0.1]),
            level_at([23.0, 23.0, 23.0]),
        );
        assert!(near > middle && middle > far, "{near} {middle} {far}");
    }

    #[test]
    fn a_bubbles_flat_cells_are_certified_and_its_wall_is_finest() {
        let (tree, provider) = tree(
            r#"{ "kind": "warp_bubble", "id": "b", "centre": [0.0, 0.0, 0.0], "radius": 6.0,
                "wall": 0.6, "speed": 0.5, "direction": [0.0, 1.0, 0.0], "clock_rate": 0.6 }"#,
        );
        assert_eq!(volume(&tree), 1 << (3 * DEPTH));
        let width = |l: &Leaf| 2.0 * HALF_EXTENT / f64::from(1u32 << l.level);
        for leaf in tree.leaves.iter().filter(|l| l.kind == Kind::Flat) {
            let min = leaf.at.map(|c| f64::from(c) * width(leaf) - HALF_EXTENT);
            let max = min.map(|c| c + width(leaf));
            assert!(provider.flat_in_box(&min, &max, 0.0), "{leaf:?}");
        }
        let finest = tree.leaves.iter().filter(|l| l.level == DEPTH);
        for leaf in finest {
            let centre = leaf
                .at
                .map(|c| (f64::from(c) + 0.5) * width(leaf) - HALF_EXTENT);
            let r = centre.iter().map(|c| c * c).sum::<f64>().sqrt();
            assert!((3.0..9.0).contains(&r), "a finest cell at {r}");
        }
        println!("{} leaves", tree.leaves.len());
    }
}
