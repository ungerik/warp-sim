//! The live canvas's camera in a warp bubble (`docs/designs/s4-demo.md`,
//! decision R14). Where space streams through a bubble at least as fast as
//! light, |β| ≥ α, no observer can stand still, so the scene validator
//! refuses a camera there; a slider that grows the bubble or speeds its flow
//! up around a reader standing in it would freeze the picture. The page asks
//! [`static_point`] first, with every edit, and moves the camera out along
//! a fixed line in the same revision, so the same edit always gives the same
//! view:
//!
//! ```text
//!   camera ──► static there, with room (|β| ≤ STATIC_MARGIN α)? ── yes ──► stays
//!                  │ no
//!                  ▼
//!   walk along `direction` (away from the bubble's centre) in steps of a
//!   quarter of the thinnest wall (at most MAX_WALK of them), then bisect to
//!   a millimetre: the nearest such point on that line (beyond every support
//!   sphere space is flat)
//! ```

use metric::{FlatSlice, MetricProvider, WarpBubble};

/// The flow the camera may stand in, as a share of the local speed of
/// light: a static observer exists wherever |β| < α, but next to that
/// boundary its frame, and every camera ray, grows without bound.
pub const STATIC_MARGIN: f64 = 0.9;

/// Numbers per bubble in [`static_point`]'s list: the centre (3), radius,
/// wall, speed, direction (3) and clock rate, the scene file's fields, and
/// its shape: 0 a sphere, 1 Lazar's heart.
pub const BUBBLE_FIELDS: usize = 11;

/// The most points the walk out tests, so a wide bubble with a thin wall
/// cannot hold the page: past it the steps grow to the reach over this.
const MAX_WALK: f64 = 1e5;

/// The most halvings of the bisection: from any reach f64 holds, well
/// below a millimetre.
const MAX_HALVINGS: u32 = 64;

/// Where a camera at `point` stands once out of a flow faster than
/// [`STATIC_MARGIN`] of light: `point` itself when it is out already, else
/// the nearest point beyond it along `direction` (a unit vector away from
/// the bubble's centre), to a millimetre. `bubbles` holds
/// [`BUBBLE_FIELDS`] numbers per bubble; a list the metric refuses, which
/// the scene validator reports, or a point or direction that is not
/// finite leaves the point where it is.
pub fn static_point(bubbles: &[f64], point: [f64; 3], direction: [f64; 3]) -> [f64; 3] {
    if !point.iter().chain(&direction).all(|c| c.is_finite()) {
        return point;
    }
    let list: Vec<WarpBubble> = bubbles
        .as_chunks::<BUBBLE_FIELDS>()
        .0
        .iter()
        .map(|b| {
            // The scene file's bubble, so its fields map onto the metric's
            // as the scene's do.
            scene::WarpBubble {
                id: None,
                centre: [b[0], b[1], b[2]],
                radius: b[3],
                wall: b[4],
                speed: b[5],
                direction: [b[6], b[7], b[8]],
                clock_rate: b[9],
                shape: if b[10] == 1.0 {
                    scene::BubbleShape::Heart
                } else {
                    scene::BubbleShape::Sphere
                },
            }
            .metric()
        })
        .collect();
    let Ok(slice) = FlatSlice::new(&list) else {
        return point;
    };
    let at = |s: f64| std::array::from_fn(|i| point[i] + s * direction[i]);
    if comfortable(&slice, at(0.0)) {
        return point;
    }
    // Past the farthest support sphere every point is flat and comfortable.
    let reach = list
        .iter()
        .enumerate()
        .map(|(i, b)| distance(point, b.centre) + slice.support_radius(i))
        .fold(0.0, f64::max);
    let step = list
        .iter()
        .map(|b| 0.25 / b.sigma)
        .fold(f64::INFINITY, f64::min)
        .max(reach / MAX_WALK);
    let (mut inside, mut outside) = (0.0, reach);
    let mut s = step;
    while s < reach {
        if comfortable(&slice, at(s)) {
            outside = s;
            break;
        }
        inside = s;
        s += step;
    }
    for _ in 0..MAX_HALVINGS {
        if outside - inside <= 1e-3 {
            break;
        }
        let middle = 0.5 * (inside + outside);
        if comfortable(&slice, at(middle)) {
            outside = middle;
        } else {
            inside = middle;
        }
    }
    at(outside)
}

#[cfg(test)]
thread_local! {
    /// The points `comfortable` tested on this thread: the tests bound the walk by it.
    static TESTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// |β| ≤ STATIC_MARGIN α at `p`, from g_tt = |β|² − α² and g^tt = −1/α².
fn comfortable(slice: &FlatSlice, p: [f64; 3]) -> bool {
    #[cfg(test)]
    TESTED.with(|n| n.set(n.get() + 1));
    let x = [0.0, p[0], p[1], p[2]];
    let alpha2 = -1.0 / slice.inverse_metric(&x)[0][0];
    let beta2 = slice.metric(&x)[0][0] + alpha2;
    beta2 <= STATIC_MARGIN * STATIC_MARGIN * alpha2
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bubble at the origin, R = 10 m, a 1 m wall, flowing down at
    /// `speed`, clocks at `lapse`.
    fn bubble(speed: f64, lapse: f64) -> Vec<f64> {
        vec![0.0, 0.0, 0.0, 10.0, 1.0, speed, 0.0, 0.0, -1.0, lapse, 0.0]
    }

    fn slice(fields: &[f64]) -> FlatSlice {
        let b = fields;
        FlatSlice::new(&[WarpBubble {
            centre: [b[0], b[1], b[2]],
            radius: b[3],
            sigma: 1.0 / b[4],
            speed: b[5],
            direction: [b[6], b[7], b[8]],
            lapse: b[9],
            shape: metric::BubbleShape::Sphere,
        }])
        .unwrap()
    }

    // Value: protects=decision R14's fixed rule: a camera where the flow outruns light (or comes within STATIC_MARGIN of it) moves out along the given line to the nearest comfortable point, to a millimetre, and a camera already out stays bit for bit; fails_when=the search skips past the nearest point (steps longer than the wall), stops inside the flow, or moves a camera that is fine; why_new=the camera helper is new (T21's render part); seam=metric::FlatSlice; no_claim=the page's choice of the line (site/src/live/ground.ts)
    #[test]
    fn a_camera_in_the_flow_moves_to_the_nearest_comfortable_point() {
        let fast = bubble(2.0, 1.0);
        let metric = slice(&fast);
        let out = [1.0, 0.0, 0.0];
        let moved = static_point(&fast, [0.0, 0.0, 0.0], out);
        assert!(comfortable(&metric, moved), "{moved:?}");
        assert_eq!((moved[1], moved[2]), (0.0, 0.0));
        // A millimetre nearer is still in the flow.
        assert!(
            !comfortable(&metric, [moved[0] - 1e-3, 0.0, 0.0]),
            "{moved:?}"
        );
        // In the wall, where 2f = 0.9 on this line: f = 0.45, just past R.
        assert!(moved[0] > 10.0 && moved[0] < 11.0, "{moved:?}");
        // Out already: the same point, exactly.
        for p in [[30.0, 0.0, 0.0], [0.0, 12.0, -3.0]] {
            assert_eq!(static_point(&fast, p, out), p);
        }
        // A slow flow (0.5c in clocks at 1) never moves the camera.
        assert_eq!(static_point(&bubble(0.5, 1.0), [0.0; 3], out), [0.0; 3]);
        // Slow clocks lower the speed of light: 0.5c in clocks at 0.5 is
        // too fast.
        let slow = bubble(0.5, 0.5);
        let moved = static_point(&slow, [2.0, 0.0, 0.0], out);
        assert!(
            moved[0] > 2.0 && comfortable(&slice(&slow), moved),
            "{moved:?}"
        );
    }

    // Value: protects=the page's eleven numbers per bubble are read in the scene file's order, the wall as a thickness (sigma = 1/wall): the camera stops where that wall's profile drops the flow to 0.9c; fails_when=static_point reads the wall as sigma, or swaps two fields (wall and speed, speed and clock rate); why_new=the other tests use a 1 m wall and clocks at 1, which hide both; seam=none; no_claim=the page's order (site/tests/unit/ground.test.ts)
    #[test]
    fn the_fields_are_read_in_the_scene_files_order() {
        // R = 10 m, a 2 m wall, 1.5c through the core, clocks at 1: |β| =
        // 1.5 f falls to 0.9 where f = 0.6, which for a top hat that is
        // 1/(1 + e^{2(r − R)/wall}) to a few 1e-4 m here lies at
        // R + (wall/2) ln(2/3), 0.41 m inside R. A wall read as σ (0.1 m
        // inside), speed and wall swapped (0.15 m outside), or wall and clock
        // rate swapped (fast clocks: no move at all) stop elsewhere.
        let fields = [0.0, 0.0, 0.0, 10.0, 2.0, 1.5, 0.0, 0.0, -1.0, 1.0, 0.0];
        let moved = static_point(&fields, [0.0; 3], [1.0, 0.0, 0.0]);
        let edge = 10.0 + (2.0 / 3.0f64).ln();
        assert!((moved[0] - edge).abs() < 5e-3, "{moved:?} vs {edge}");
        assert_eq!((moved[1], moved[2]), (0.0, 0.0));
        // Clocks at 0.5 lower light's speed to α, so the same flow leaves
        // the camera farther out, where 1.5 f ≤ 0.9 (1 − 0.5 f): f ≤ 0.9/1.95,
        // past R. A clock rate read from another field misses it.
        let mut slow = fields;
        slow[9] = 0.5;
        let moved = static_point(&slow, [0.0; 3], [1.0, 0.0, 0.0]);
        let f: f64 = 0.9 / 1.95;
        let edge = 10.0 + (1.0 / f - 1.0).ln();
        assert!((moved[0] - edge).abs() < 5e-3, "{moved:?} vs {edge}");
    }

    // Value: protects=a bubble list the metric refuses (the validator's to report), or a point or direction that is not finite, leaves the camera where it is instead of panicking or spinning in the browser; fails_when=static_point unwraps FlatSlice::new, or walks from a point at infinity, whose reach is infinite; why_new=the helper takes raw numbers from the page; seam=none; no_claim=none
    #[test]
    fn bubbles_the_metric_refuses_leave_the_camera_alone() {
        let mut zero_wall = bubble(2.0, 1.0);
        zero_wall[4] = 0.0;
        for list in [vec![], zero_wall, vec![1.0, 2.0]] {
            assert_eq!(
                static_point(&list, [0.5, 0.0, 0.0], [1.0, 0.0, 0.0]),
                [0.5, 0.0, 0.0]
            );
        }
        let fast = bubble(2.0, 1.0);
        let far = [f64::INFINITY, 0.0, 0.0];
        assert_eq!(static_point(&fast, far, [1.0, 0.0, 0.0]), far);
        let moved = static_point(&fast, [0.5, 0.0, 0.0], [f64::NAN, 0.0, 0.0]);
        assert_eq!(moved, [0.5, 0.0, 0.0]);
    }

    // Value: protects=the walk out of a wide bubble with a thin wall stays bounded (at most MAX_WALK points walked and MAX_HALVINGS bisected) and still stops to a millimetre at the flow's edge; fails_when=the step cap is dropped (R = 10⁵ m with a 0.1 m wall would test 4 × 10⁶ points, seconds in the browser) or makes the walk skip the edge (the bisection's cap binds only beyond a reach of about 10¹² m, where f64's spacing passes a millimetre); why_new=red-team review of the helper's loops, and pass-2 review (the first version could not fail); seam=the tests' count of points tested; no_claim=how long the page waits (no timing asserted)
    #[test]
    fn a_wide_bubble_with_a_thin_wall_is_left_in_bounded_steps() {
        // 2c through the core: |β| = 2f falls to 0.9 where f = 0.45, at
        // R + (wall/2) ln(1/f − 1) on the line out.
        let wide = [0.0, 0.0, 0.0, 1e5, 0.1, 2.0, 0.0, 0.0, -1.0, 1.0, 0.0];
        TESTED.with(|n| n.set(0));
        let moved = static_point(&wide, [0.0; 3], [1.0, 0.0, 0.0]);
        let tested = TESTED.with(std::cell::Cell::get);
        assert!(
            tested <= MAX_WALK as usize + MAX_HALVINGS as usize + 2,
            "{tested} points tested"
        );
        let edge = 1e5 + 0.05 * (1.0f64 / 0.45 - 1.0).ln();
        assert!((moved[0] - edge).abs() < 2e-3, "{moved:?} vs {edge}");
    }
}
