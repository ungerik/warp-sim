//! Dormand-Prince 5(4) with FSAL, Hairer's error norm, PI step control and
//! initial step selection (Hairer, Nørsett and Wanner, Solving Ordinary
//! Differential Equations I, section II.4 and the DOPRI5 code).
//!
//! Hand-written rather than taken from a crate so that milestone 2 can clip
//! steps and stages to brick faces and the WGSL integrator can mirror the
//! same tableau. `ode_solvers::Dop853` referees it in the tests (D6).

/// Length of the integrated state: x^μ and k^μ.
pub const N: usize = 8;

/// An integrator state vector (x^0..x^3, k^0..k^3).
pub type State = [f64; N];

// The system is autonomous (coordinate time is carried in the state as x^0),
// so the stage nodes c_i of the tableau never appear.
const A21: f64 = 1.0 / 5.0;
const A31: f64 = 3.0 / 40.0;
const A32: f64 = 9.0 / 40.0;
const A41: f64 = 44.0 / 45.0;
const A42: f64 = -56.0 / 15.0;
const A43: f64 = 32.0 / 9.0;
const A51: f64 = 19372.0 / 6561.0;
const A52: f64 = -25360.0 / 2187.0;
const A53: f64 = 64448.0 / 6561.0;
const A54: f64 = -212.0 / 729.0;
const A61: f64 = 9017.0 / 3168.0;
const A62: f64 = -355.0 / 33.0;
const A63: f64 = 46732.0 / 5247.0;
const A64: f64 = 49.0 / 176.0;
const A65: f64 = -5103.0 / 18656.0;
const A71: f64 = 35.0 / 384.0;
const A73: f64 = 500.0 / 1113.0;
const A74: f64 = 125.0 / 192.0;
const A75: f64 = -2187.0 / 6784.0;
const A76: f64 = 11.0 / 84.0;

// Error coefficients: fifth-order weights minus the embedded fourth-order ones.
const E1: f64 = 71.0 / 57600.0;
const E3: f64 = -71.0 / 16695.0;
const E4: f64 = 71.0 / 1920.0;
const E5: f64 = -17253.0 / 339200.0;
const E6: f64 = 22.0 / 525.0;
const E7: f64 = -1.0 / 40.0;

/// Step-control constants of DOPRI5.
const SAFE: f64 = 0.9;
const BETA: f64 = 0.04;
const EXPO1: f64 = 0.2 - BETA * 0.75;
/// 1/FAC1 and 1/FAC2: the step may shrink by at most 5 and grow by at most 10.
const FACC1: f64 = 5.0;
const FACC2: f64 = 0.1;

/// Absolute and relative error tolerances.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerances {
    pub rtol: f64,
    pub atol: f64,
}

/// The result of one trial step.
#[derive(Clone, Copy, Debug)]
pub struct Trial {
    /// Fifth-order solution at t + h.
    pub y: State,
    /// Derivative at the new state (the first stage of the next step, FSAL).
    pub dydt: State,
    /// Error norm; the step is acceptable when it is at most 1. NaN or
    /// infinity when a stage left the region where the metric is finite.
    pub err: f64,
}

/// One Dormand-Prince step of size `h` from `y` with derivative `f0`.
/// Performs six right-hand-side evaluations.
pub fn step(
    rhs: &mut impl FnMut(&State) -> State,
    y: &State,
    f0: &State,
    h: f64,
    tol: Tolerances,
) -> Trial {
    let mut tmp = [0.0; N];

    for i in 0..N {
        tmp[i] = y[i] + h * A21 * f0[i];
    }
    let k2 = rhs(&tmp);
    for i in 0..N {
        tmp[i] = y[i] + h * (A31 * f0[i] + A32 * k2[i]);
    }
    let k3 = rhs(&tmp);
    for i in 0..N {
        tmp[i] = y[i] + h * (A41 * f0[i] + A42 * k2[i] + A43 * k3[i]);
    }
    let k4 = rhs(&tmp);
    for i in 0..N {
        tmp[i] = y[i] + h * (A51 * f0[i] + A52 * k2[i] + A53 * k3[i] + A54 * k4[i]);
    }
    let k5 = rhs(&tmp);
    for i in 0..N {
        tmp[i] = y[i] + h * (A61 * f0[i] + A62 * k2[i] + A63 * k3[i] + A64 * k4[i] + A65 * k5[i]);
    }
    let k6 = rhs(&tmp);
    let mut y1 = [0.0; N];
    for i in 0..N {
        y1[i] = y[i] + h * (A71 * f0[i] + A73 * k3[i] + A74 * k4[i] + A75 * k5[i] + A76 * k6[i]);
    }
    let k7 = rhs(&y1);

    let mut sum = 0.0;
    for i in 0..N {
        let e = h * (E1 * f0[i] + E3 * k3[i] + E4 * k4[i] + E5 * k5[i] + E6 * k6[i] + E7 * k7[i]);
        let sc = tol.atol + tol.rtol * y[i].abs().max(y1[i].abs());
        sum += (e / sc) * (e / sc);
    }
    let err = (sum / N as f64).sqrt();
    let err = if err.is_finite() && y1.iter().all(|v| v.is_finite()) {
        err
    } else {
        f64::INFINITY
    };
    Trial {
        y: y1,
        dydt: k7,
        err,
    }
}

/// PI step-size controller state.
///
/// The PI factor err^EXPO1 / facold^BETA is evaluated as
/// exp(EXPO1 ln err − BETA ln facold) with ln facold cached from the previous
/// accepted step: one libm `log` and one `exp` per decision instead of two
/// `pow` calls (about 15% of an oracle ray's time), still deterministic
/// across platforms.
#[derive(Clone, Copy, Debug)]
pub struct Controller {
    /// ln of the previous accepted error, floored at 1e-4.
    ln_facold: f64,
    last_rejected: bool,
}

/// The floor of the previous accepted error (DOPRI5's FACOLD start value).
const FACOLD_FLOOR: f64 = 1e-4;

impl Default for Controller {
    fn default() -> Self {
        Self {
            ln_facold: libm::log(FACOLD_FLOOR),
            last_rejected: false,
        }
    }
}

impl Controller {
    /// Decides on a trial with error `err` taken with step `h`. Returns
    /// whether the step is accepted and the next step size.
    pub fn decide(&mut self, err: f64, h: f64) -> (bool, f64) {
        if !err.is_finite() {
            self.last_rejected = true;
            return (false, h * FACC2);
        }
        let ln_err = libm::log(err);
        if err <= 1.0 {
            let fac =
                (libm::exp(EXPO1 * ln_err - BETA * self.ln_facold) / SAFE).clamp(FACC2, FACC1);
            let mut h_new = h / fac;
            if self.last_rejected && h_new.abs() > h.abs() {
                h_new = h;
            }
            self.ln_facold = if err > FACOLD_FLOOR {
                ln_err
            } else {
                libm::log(FACOLD_FLOOR)
            };
            self.last_rejected = false;
            (true, h_new)
        } else {
            self.last_rejected = true;
            (false, h / FACC1.min(libm::exp(EXPO1 * ln_err) / SAFE))
        }
    }
}

/// Hairer's initial step guess for a fifth-order method, signed by
/// `direction` and capped at `h_max`. Its fallback steps (1e-6 in Hairer's
/// code) are multiples of the length unit `unit`. Performs one
/// right-hand-side evaluation.
pub fn initial_step(
    rhs: &mut impl FnMut(&State) -> State,
    y0: &State,
    f0: &State,
    direction: f64,
    h_max: f64,
    unit: f64,
    tol: Tolerances,
) -> f64 {
    let mut dnf = 0.0;
    let mut dny = 0.0;
    for i in 0..N {
        let sk = tol.atol + tol.rtol * y0[i].abs();
        dnf += (f0[i] / sk) * (f0[i] / sk);
        dny += (y0[i] / sk) * (y0[i] / sk);
    }
    let mut h = if dnf <= 1e-10 || dny <= 1e-10 {
        1e-6 * unit
    } else {
        (dny / dnf).sqrt() * 0.01
    };
    h = h.min(h_max) * direction;

    let mut y1 = [0.0; N];
    for i in 0..N {
        y1[i] = y0[i] + h * f0[i];
    }
    let f1 = rhs(&y1);
    let mut der2 = 0.0;
    for i in 0..N {
        let sk = tol.atol + tol.rtol * y0[i].abs();
        der2 += ((f1[i] - f0[i]) / sk) * ((f1[i] - f0[i]) / sk);
    }
    let der2 = der2.sqrt() / h.abs();
    let der12 = der2.max(dnf.sqrt());
    let h1 = if der12 <= 1e-15 {
        (h.abs() * 1e-3).max(1e-6 * unit)
    } else {
        libm::pow(0.01 / der12, 0.2)
    };
    let h = (100.0 * h.abs()).min(h1).min(h_max);
    if h.is_finite() && h > 0.0 {
        h * direction
    } else {
        1e-6 * unit * direction
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The controller's accept/reject transitions: shrink on rejection (at
    /// most 5×, never growing), no growth on the step right after a
    /// rejection, growth of at most 10× otherwise, and a tenfold cut on a
    /// non-finite error, with the sign of h kept throughout.
    #[test]
    fn controller_accept_and_reject_rows() {
        let mut c = Controller::default();
        let (ok, h1) = c.decide(2.0, 1.0);
        assert!(!ok && (0.2..1.0).contains(&h1), "first rejection: {h1}");
        let (ok, h2) = c.decide(4.0, h1);
        assert!(!ok && h2 < h1 && h2 >= 0.2 * h1, "second rejection: {h2}");
        let (ok, h3) = c.decide(1e-9, h2);
        assert!(ok && h3 == h2, "accept right after a rejection grew: {h3}");
        let (ok, h4) = c.decide(1e-9, h3);
        assert!(
            ok && h4 > h3 && h4 <= 10.0 * h3,
            "growth after an accept: {h4}"
        );
        let (ok, h5) = c.decide(f64::NAN, -h4);
        assert!(!ok && h5 == -0.1 * h4, "non-finite error: {h5}");
        let (ok, h6) = c.decide(1e-9, h5);
        assert!(ok && h6 == h5, "negative h after a rejection grew: {h6}");
    }

    /// The cached-log controller against the DOPRI5 formula written with
    /// `pow`: h_new = h / clamp(err^EXPO1 / facold^BETA / SAFE, FACC2, FACC1)
    /// with facold = max(err, 1e-4) of the previous accepted step, through
    /// accepts above and below the floor, rejections and a non-finite error
    /// right after a rejection.
    #[test]
    fn controller_matches_the_textbook_formula() {
        let mut c = Controller::default();
        let (mut facold, mut rejected, mut h) = (FACOLD_FLOOR, false, 0.7_f64);
        for err in [
            0.5,
            0.9,
            2.0,
            f64::NAN,
            0.8,
            0.3,
            1e-5,
            0.6,
            3.0,
            0.2,
            1e-9,
            0.05,
        ] {
            let (ok, h_ref) = if !err.is_finite() {
                rejected = true;
                (false, h * FACC2)
            } else if err <= 1.0 {
                let fac =
                    (libm::pow(err, EXPO1) / libm::pow(facold, BETA) / SAFE).clamp(FACC2, FACC1);
                let mut h_new = h / fac;
                if rejected && h_new.abs() > h.abs() {
                    h_new = h;
                }
                facold = err.max(FACOLD_FLOOR);
                rejected = false;
                (true, h_new)
            } else {
                rejected = true;
                (false, h / FACC1.min(libm::pow(err, EXPO1) / SAFE))
            };
            let (got_ok, got_h) = c.decide(err, h);
            assert_eq!(got_ok, ok, "err {err}");
            assert!(
                (got_h - h_ref).abs() <= 1e-14 * h_ref.abs(),
                "err {err}: {got_h} vs {h_ref}"
            );
            h = got_h;
        }
    }
}
