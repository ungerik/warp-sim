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
//!   quarter of the thinnest wall, then bisect to a millimetre: the nearest
//!   such point on that line (beyond every support sphere space is flat)
//! ```

use metric::{FlatSlice, MetricProvider, WarpBubble};

/// The flow the camera may stand in, as a share of the local speed of
/// light: a static observer exists wherever |β| < α, but next to that
/// boundary its frame, and every camera ray, grows without bound.
pub const STATIC_MARGIN: f64 = 0.9;

/// Numbers per bubble in [`static_point`]'s list: the centre (3), radius,
/// wall, speed, direction (3) and clock rate, the scene file's fields.
pub const BUBBLE_FIELDS: usize = 10;

/// Where a camera at `point` stands once out of a flow faster than
/// [`STATIC_MARGIN`] of light: `point` itself when it is out already, else
/// the nearest point beyond it along `direction` (a unit vector away from
/// the bubble's centre), to a millimetre. `bubbles` holds
/// [`BUBBLE_FIELDS`] numbers per bubble; a list the metric refuses, which
/// the scene validator reports, leaves the point where it is.
pub fn static_point(bubbles: &[f64], point: [f64; 3], direction: [f64; 3]) -> [f64; 3] {
    let list: Vec<WarpBubble> = bubbles
        .as_chunks::<BUBBLE_FIELDS>()
        .0
        .iter()
        .map(|b| WarpBubble {
            centre: [b[0], b[1], b[2]],
            radius: b[3],
            sigma: 1.0 / b[4],
            speed: b[5],
            direction: [b[6], b[7], b[8]],
            lapse: b[9],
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
        .fold(f64::INFINITY, f64::min);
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
    while outside - inside > 1e-3 {
        let middle = 0.5 * (inside + outside);
        if comfortable(&slice, at(middle)) {
            outside = middle;
        } else {
            inside = middle;
        }
    }
    at(outside)
}

/// |β| ≤ STATIC_MARGIN α at `p`, from g_tt = |β|² − α² and g^tt = −1/α².
fn comfortable(slice: &FlatSlice, p: [f64; 3]) -> bool {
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
        vec![0.0, 0.0, 0.0, 10.0, 1.0, speed, 0.0, 0.0, -1.0, lapse]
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

    // Value: protects=a bubble list the metric refuses (the validator's to report) leaves the camera where it is instead of panicking in the browser; fails_when=static_point unwraps FlatSlice::new; why_new=the helper takes raw numbers from the page; seam=none; no_claim=none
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
    }
}
