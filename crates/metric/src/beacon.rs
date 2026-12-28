//! A beacon dropped into a black bounce (the hole-to-wormhole demo): it drifts inward
//! with the river of space, and past the throat it turns round and tries to
//! fly back.
//!
//! The river is the family of observers that fall freely from rest far away
//! on the near side, the flowing space of [Hamilton and Lisle
//! 2008](https://doi.org/10.1119/1.2830526): in their time T the line element
//! is −dT² + (dl + v dT)² + r² dΩ² with v = √(2m/r), and something that moves
//! at speed u through the river has dl/dT = u − v and ages √(1 − u²) per T.
//!
//! The rays run in the chart of [`black_bounce`](crate::black_bounce), whose
//! time is dt = dT − (v/f) dl + (P/f) dl. Along the beacon's way
//!
//! - without a horizon dt/dT = (1 − u v)/f;
//! - with one, in the outgoing chart (P = −v²), (1 − v + v² − u v)/(1 − v),
//!   which grows without bound at the horizon: light from beyond it reaches
//!   no camera, so the chart's times all lie before the crossing.

use crate::BlackBounce;

/// The beacon's speed through the river on its way back, in units of c.
pub const RETURN_SPEED: f64 = 0.98;
/// How far beyond the throat it turns round, in masses.
pub const TURNS_AT: f64 = 5.0;
/// It flashes once in this much of its own time, in masses.
pub const FLASH_PERIOD: f64 = 2.0;
/// The radius of its glow's bright core, in masses.
pub const CORE_RADIUS: f64 = 0.16;
/// The largest time after the drop a scene may ask for, in masses.
pub const LONGEST_TIME: f64 = 1000.0;
/// Points of its way handed to the shader.
pub const SAMPLES: usize = 52;
/// The time they span, in masses, around the moment whose straight light
/// reaches the camera now. They start at the moment whose straight light came
/// `DETOUR` ago, about once round the light ring (2π·3√3): light that went the
/// other way round the hole shows the lamp as it was then or later. They end
/// at the lamp's present, but no more than `SPAN_AFTER` on. Neither is a fixed
/// part of its way, for on its way back it is almost as fast as its light: the
/// camera sees much of it at once, and light from one side of its glow left
/// much later than from the other.
const DETOUR: f64 = 33.0;
const SPAN_AFTER: f64 = 34.0;
/// The step of the river's time, in masses.
const STEP: f64 = 0.01;

/// Where the beacon is at one moment of the chart's time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeaconEvent {
    /// The chart's time since the drop.
    pub t: f64,
    /// The signed distance coordinate from the throat, negative beyond it.
    pub l: f64,
    /// The beacon's own time since the drop.
    pub tau: f64,
}

/// The stretch of its way the camera sees now, evenly spaced in the chart's
/// time, which is counted from the camera's present.
#[derive(Clone, Debug, PartialEq)]
pub struct BeaconWay {
    /// The first sample's time and the spacing.
    pub start: f64,
    pub spacing: f64,
    /// (l, own time) at the samples. Beyond the drop and the homecoming it
    /// goes on as it flew there: a sudden stop would be a kink in the way,
    /// and `life` says when there is something to see.
    pub samples: [[f64; 2]; SAMPLES],
    /// When it was dropped and when it came back to where it was dropped
    /// (infinite if it has not by then).
    pub life: [f64; 2],
}

/// The beacon's way from the drop at `from` (l, on the near side) to the chart's
/// time `until`: at most a hundredth of a mass of river time between events.
pub fn beacon_events(bounce: &BlackBounce, from: f64, until: f64) -> (Vec<BeaconEvent>, bool) {
    let m = bounce.mass;
    let river = |l: f64| (2.0 * m / bounce.throat.hypot(l)).sqrt();
    let horizon = bounce.has_horizon();
    // dl/dT and dt/dT at l for the speed u through the river.
    let rates = |l: f64, u: f64| {
        let v = river(l);
        let dt = if horizon {
            (1.0 - v + v * v - u * v) / (1.0 - v)
        } else {
            (1.0 - u * v) / bounce.lapse_squared(l)
        };
        (u - v, dt)
    };
    let mut now = BeaconEvent {
        t: 0.0,
        l: from,
        tau: 0.0,
    };
    let mut events = vec![now];
    let mut u = 0.0;
    // The chart's clock runs at least as fast as half the river's, so this
    // ends; a horizon ends it sooner, at the last event before it.
    while now.t < until {
        let mut step = STEP * m;
        if horizon {
            // Ever smaller steps towards the horizon the chart does not cross.
            let left = now.l - bounce.horizon().unwrap_or(0.0);
            step = step.min(0.05 * left);
            if left < 1e-9 * m {
                break;
            }
        }
        let (dl, _) = rates(now.l, u);
        // The midpoint rule.
        let (dl2, dt2) = rates(now.l + 0.5 * step * dl, u);
        now = BeaconEvent {
            t: now.t + step * dt2,
            l: now.l + step * dl2,
            tau: now.tau + step * (1.0 - u * u).sqrt(),
        };
        events.push(now);
        if u == 0.0 && now.l < -TURNS_AT * m {
            u = RETURN_SPEED;
        }
        if u > 0.0 && now.l >= from {
            return (events, true);
        }
    }
    (events, false)
}

/// The chart's time light takes from l on the beacon's radius to `camera`, both
/// on the straight line through the throat: outwards while the beacon is
/// deeper than the camera, inwards while it is still further out.
fn light_time(bounce: &BlackBounce, l: f64, camera: f64) -> f64 {
    let horizon = bounce.horizon();
    if horizon.is_some() && l <= camera {
        // The outgoing chart's own rays: dl/dt = 1.
        return camera - l;
    }
    // Even steps of s, which are short in l where light is slowest: at the
    // horizon (l = horizon + eˢ), or at the throat (l = a sinh s).
    let a = bounce.throat;
    let s_of = |l: f64| match horizon {
        Some(h) => (l - h).ln(),
        None => (l / a).asinh(),
    };
    let (from, to) = (s_of(l.min(camera)), s_of(l.max(camera)));
    let steps = 400;
    let ds = (to - from) / f64::from(steps);
    (0..steps)
        .map(|i| {
            let s = from + (f64::from(i) + 0.5) * ds;
            match horizon {
                // Inward light of the outgoing chart: dt/dl = −(1 + v²)/f.
                Some(h) => {
                    let f = bounce.lapse_squared(h + s.exp());
                    ds * s.exp() * (2.0 - f) / f
                }
                None => ds * a * s.cosh() / bounce.lapse_squared(a * s.sinh()),
            }
        })
        .sum()
}

/// The way of a beacon dropped at `from` as the rays of a camera at `camera`
/// (both l on the near side) meet it `time` after the drop.
pub fn beacon_way(bounce: &BlackBounce, from: f64, camera: f64, time: f64) -> BeaconWay {
    let m = bounce.mass;
    let (events, home) = beacon_events(bounce, from, time);
    // The event whose light arrives now, by bisection: arrival times grow
    // along the way.
    let sent = |arrival: f64| {
        let i = events.partition_point(|e| e.t + light_time(bounce, e.l, camera) < arrival);
        events[i.min(events.len() - 1)].t
    };
    let start = sent(time - DETOUR * m) - 2.0 * m;
    let end = (events[events.len() - 1].t + 2.0 * m).min(sent(time) + SPAN_AFTER * m);
    let spacing = (end - start) / (SAMPLES - 1) as f64;
    // (l, own time) at t on the line through two events.
    let on = |a: BeaconEvent, b: BeaconEvent, t: f64| {
        let s = (t - a.t) / (b.t - a.t);
        [a.l + s * (b.l - a.l), a.tau + s * (b.tau - a.tau)]
    };
    let samples = std::array::from_fn(|i| {
        let t = start + i as f64 * spacing;
        let next = events.partition_point(|e| e.t < t);
        match (next.checked_sub(1).map(|i| events[i]), events.get(next)) {
            (None, _) if events.len() > 1 => on(events[0], events[1], t),
            (Some(a), Some(b)) => on(a, *b, t),
            (Some(a), None) if home => on(events[events.len() - 2], a, t),
            (Some(a), None) => [a.l, a.tau],
            (None, Some(e)) => [e.l, e.tau],
            (None, None) => unreachable!("the way starts with the drop"),
        }
    });
    BeaconWay {
        start: start - time,
        spacing,
        samples,
        life: [
            -time,
            if home {
                events[events.len() - 1].t - time
            } else {
                f64::INFINITY
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::KerrSchildOrientation;

    fn bounce(throat: f64) -> BlackBounce {
        BlackBounce {
            throat,
            mass: 1.0,
            orientation: KerrSchildOrientation::Outgoing,
        }
    }

    /// The way is a timelike curve of the chart the rays run in, with the
    /// beacon's own time as its proper time: g(u, u) = −1.
    #[test]
    fn the_way_is_timelike_in_the_rays_chart() {
        for throat in [0.01, 1.0, 2.0, 2.2, 3.5] {
            let b = bounce(throat);
            let (events, _) = beacon_events(&b, 7.0, 60.0);
            assert!(events.len() > 500);
            for e in events.windows(2).step_by(37) {
                let (dt, dl) = (e[1].t - e[0].t, e[1].l - e[0].l);
                let dtau = e[1].tau - e[0].tau;
                let p = b.potential(0.5 * (e[0].l + e[1].l));
                let ds2 = -p.f.v * dt * dt + 2.0 * p.p.v * dt * dl + p.q.v * dl * dl;
                let scale = p.f.v * dt * dt + dtau * dtau;
                assert!(
                    (ds2 + dtau * dtau).abs() < 2e-3 * scale,
                    "a = {throat}, l = {}: {ds2} vs {}",
                    e[0].l,
                    -dtau * dtau
                );
            }
        }
    }

    /// One way or both: with a horizon the chart never sees it pass, without
    /// one it comes home, if the river through the throat is slower than it.
    #[test]
    fn it_returns_only_where_there_is_no_horizon() {
        for (throat, returns) in [(1.0, false), (2.0, false), (2.5, true), (3.5, true)] {
            let (events, home) = beacon_events(&bounce(throat), 7.0, 900.0);
            assert_eq!(home, returns, "a = {throat}");
            let deepest = events.iter().map(|e| e.l).fold(f64::INFINITY, f64::min);
            if returns {
                assert!((deepest + TURNS_AT).abs() < 0.02, "{deepest}");
            } else {
                let horizon = bounce(throat).horizon().unwrap();
                // A horizon on the throat itself (a = 2m) is approached as
                // 1/t, the others exponentially.
                let near = if throat == 2.0 { 0.03 } else { 1e-3 };
                assert!(deepest > horizon && deepest < horizon + near, "{deepest}");
            }
        }
    }

    /// Light obeys g(k, k) = 0 in the chart, both ways, and the steps resolve
    /// how slow it is at the throat of a tunnel just wide enough.
    #[test]
    fn light_time_is_that_of_null_rays() {
        for throat in [0.01, 1.0, 2.0, 2.01, 2.5, 3.5] {
            let b = bounce(throat);
            for (l, camera) in [(4.0, 20.0), (3.0, 100.0), (80.0, 5.0), (20.0, 3.0)] {
                // From a little further on, the light needs that much less.
                let on = 1e-3 * f64::signum(camera - l);
                let dt = light_time(&b, l, camera) - light_time(&b, l + on, camera);
                let p = b.potential(l + 0.5 * on);
                let ds2 = -p.f.v * dt * dt + 2.0 * p.p.v * dt * on + p.q.v * on * on;
                assert!(dt > 0.0, "a = {throat}, {l} to {camera}: {dt}");
                assert!(
                    ds2.abs() < 2e-3 * p.q.v * on * on,
                    "a = {throat}, {l} to {camera}: {ds2}"
                );
            }
        }
        for (l, camera) in [(-5.0, 20.0), (-5.0, 100.0), (-3.0, 300.0)] {
            let b = bounce(2.01);
            let steps = 2_000_000;
            let h = (camera - l) / f64::from(steps);
            let fine: f64 = (0..steps)
                .map(|i| h / b.lapse_squared(l + (f64::from(i) + 0.5) * h))
                .sum();
            let got = light_time(&b, l, camera);
            assert!((got - fine).abs() < 1e-3 * fine, "{got} vs {fine}");
        }
    }

    /// The samples hold the moment whose light arrives now, also for a camera
    /// far away or closer in than the drop, and all of the way back that
    /// follows it.
    #[test]
    fn the_samples_span_what_the_camera_sees_now() {
        for (throat, from, camera, time) in [
            (1.0, 6.5, 7.5, 40.0),
            (2.05, 6.5, 7.5, 90.0),
            (2.5, 6.5, 7.5, 45.0),
            (2.01, 6.5, 100.0, 330.0),
            (1.0, 80.0, 5.0, 200.0),
            (2.5, 80.0, 5.0, 200.0),
        ] {
            let b = bounce(throat);
            let way = beacon_way(&b, from, camera, time);
            let at = |i: usize| way.start + i as f64 * way.spacing;
            let late = |i: usize| at(i) + light_time(&b, way.samples[i][0], camera);
            assert!(late(SAMPLES - 1) > 0.0 && late(0) < 0.0, "a = {throat}");
            assert_eq!(way.life[0], -time);
        }
        // Seen while it turns round, at 90; home by then.
        let way = beacon_way(&bounce(2.5), 6.147, 17.344, 90.5);
        let last = way.start + (SAMPLES - 1) as f64 * way.spacing;
        assert!(way.life[1] < 0.0 && last > way.life[1], "{way:?}");
    }
}
