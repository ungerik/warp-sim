# SPDX-License-Identifier: GPL-3.0-or-later
#
# This one script is GPL-3.0-or-later because it imports Gyoto's Python
# bindings (Gyoto is GPL-3.0-or-later). The JSON it writes is data. Nothing
# in the warp-sim Rust code links or includes Gyoto.
"""Generate schwarzschild_probe_rays.json, the Gyoto probe-ray fixture.

Equatorial Schwarzschild probe rays (M = 1, G = c = 1) are integrated with
Gyoto's KerrBL metric at Spin 0. Each ray starts on the sky sphere r = r_sky,
falls inwards, and either crosses r = r_sky outwards again (escaped) or falls
into the hole (captured). For escaped rays the exit event is located on the
sphere to machine precision and the observables Delta phi, Delta t, r_min and
the exit momentum are recorded, next to an independent mpmath quadrature of
the same orbit integrals.

Run (see BUILD.md for the Gyoto install):

    $HOME/.local/opt/gyoto/venv/bin/python fixtures/gyoto/generate_probe_rays.py

Options: --out PATH writes elsewhere; --study prints the integrator
convergence table used as accuracy evidence in README.md and writes nothing.
"""

import argparse
import importlib.metadata
import json
import math
import os
import sys
import time

import mpmath as mp
import numpy as np

import gyoto.core
import gyoto.std

# Provenance. Update these deliberately when regenerating with another build.
GENERATED_DATE = "2026-10-18"
GYOTO_GIT_DESCRIBE = "2.0.2-387-gb77286c"
GYOTO_GIT_COMMIT = "b77286cab809997d179506c5b871b3fd6f49ef45"
GYOTO_REPO = "https://github.com/gyoto/Gyoto"

# Integrator settings (see README.md, "Integrator settings", for the study).
INTEGRATOR = "runge_kutta_fehlberg78"
ABS_TOL = 1e-14
REL_TOL = 1e-14
DELTA_MAX_OVER_R = 0.01
DELTA_INITIAL = 0.01
MAX_ITER = 10_000_000
NORM_TOL = 1e-3  # Gyoto default; effectively inactive for null rays, see README

# Ray set.
R_SKY = (1e3, 1e4, 1e5)
B_C = 3.0 * math.sqrt(3.0)
B_ESCAPED = (B_C * (1 + 1e-3), 5.25, 5.5, 6.0, 7.0, 8.0, 10.0, 12.0, 15.0,
             20.0, 30.0, 50.0, 100.0, 200.0, 500.0, 1000.0)
B_CAPTURED = (2.0, 4.0, 5.0, B_C * (1 - 1e-3))

QUAD_DPS = 50
TWO_PI = 2.0 * math.pi
HALF_PI = 0.5 * math.pi

METRIC = gyoto.std.KerrBL()
METRIC.spin(0.0)


# --------------------------------------------------------------------------
# Gyoto integration
# --------------------------------------------------------------------------

def make_photon(settings, adaptive=True, delta=None):
    """A Gyoto Photon on Schwarzschild (KerrBL, Spin 0) with given settings."""
    ph = gyoto.core.Photon()
    ph.metric(METRIC)
    ph.integrator(settings["integrator"])
    ph.absTol(settings["abs_tol"])
    ph.relTol(settings["rel_tol"])
    ph.maxiter(MAX_ITER)
    ph.deltaMaxOverR(settings["delta_max_over_r"])
    ph.set("NormTol", NORM_TOL)
    ph.adaptive(adaptive)
    ph.delta(DELTA_INITIAL if delta is None else delta)
    return ph


def initial_state(r_sky, b):
    """Start event and contravariant BL momentum, E = 1, L = b, incoming."""
    f = 1.0 - 2.0 / r_sky
    kt = 1.0 / f
    kr = -math.sqrt(1.0 - f * b * b / (r_sky * r_sky))
    kphi = b / (r_sky * r_sky)
    return np.array([0.0, r_sky, HALF_PI, 0.0, kt, kr, 0.0, kphi])


def stored_states(ph):
    """All accepted integrator states as an 8 x n array, plus affine params."""
    x = np.array(ph.getCoord(None))
    lam = np.empty(x.shape[1])
    ph.get_tau(lam)
    return x, lam


def single_step(state, h, settings):
    """Advance `state` by exactly h in affine parameter: one fixed RKF78 step.

    Uses Gyoto's own stepper in non-adaptive mode. The coordinate-time limit
    is the next double above the start time, so xFill stops after one step.
    """
    ph = make_photon(settings, adaptive=False, delta=h)
    ph.setInitCoord(np.asarray(state, dtype=float), 1)
    ph.xFill(float(np.nextafter(state[0], np.inf)))
    x, _ = stored_states(ph)
    if x.shape[1] != 2:
        raise RuntimeError(f"single_step produced {x.shape[1]} states")
    return x[:, 1].copy()


def unwrap_phi(phi):
    """Gyoto wraps phi into [0, 2 pi] after every step; phi is monotone here."""
    wraps = np.concatenate(([0], np.cumsum(np.diff(phi) < 0)))
    return phi + TWO_PI * wraps


def advance_phi(phi_unwrapped, phi_wrapped_from, phi_wrapped_to):
    return phi_unwrapped + (phi_wrapped_to - phi_wrapped_from) % TWO_PI


def locate_exit(x, lam, i, r_sky, settings):
    """Newton on h so that r(state_i advanced by h) = r_sky, k^r = dr/dh."""
    s = x[:, i]
    h = (lam[i + 1] - lam[i]) * (r_sky - x[1, i]) / (x[1, i + 1] - x[1, i])
    ulp = float(np.spacing(r_sky))
    best = None
    for it in range(1, 31):
        y = single_step(s, h, settings)
        res = abs(y[1] - r_sky)
        if best is None or res < best[0]:
            best = (res, y, h, it)
        if res <= 2 * ulp:
            break
        h -= (y[1] - r_sky) / y[5]
    if best[0] > 4 * ulp:
        raise RuntimeError(f"exit Newton stalled at |r - r_sky| = {best[0]}")
    return best[1], best[2], best[3]


def locate_periapsis(x, lam, i, settings):
    """Illinois regula falsi on k^r(h) = 0 between stored states i and i+1."""
    s = x[:, i]
    a, fa = 0.0, x[5, i]
    c, fc = lam[i + 1] - lam[i], x[5, i + 1]
    y, side = s, 0
    for it in range(1, 201):
        h = (a * fc - c * fa) / (fc - fa)
        y = single_step(s, h, settings)
        fh = y[5]
        if fh == 0.0 or (c - a) <= 1e-15 * c:
            break
        if fh * fc > 0:
            c, fc = h, fh
            if side == -1:
                fa *= 0.5
            side = -1
        else:
            a, fa = h, fh
            if side == 1:
                fc *= 0.5
            side = 1
    return y, it


def ray_diagnostics(x, b):
    r, kt, kr, kphi = x[1], x[4], x[5], x[7]
    f = 1.0 - 2.0 / r
    energy = f * kt
    ang_mom = r * r * kphi
    null = -f * kt * kt + kr * kr / f + r * r * kphi * kphi
    return {
        "accepted_steps": int(x.shape[1] - 1),
        "max_abs_energy_drift": float(np.max(np.abs(energy - 1.0))),
        "max_rel_angular_momentum_drift": float(np.max(np.abs(ang_mom - b)) / b),
        "max_abs_null_norm_over_kt2": float(np.max(np.abs(null) / (kt * kt))),
        "max_abs_theta_minus_half_pi": float(np.max(np.abs(x[2] - HALF_PI))),
    }


def trace_ray(r_sky, b, settings):
    ph = make_photon(settings)
    ph.setInitCoord(initial_state(r_sky, b), 1)
    t_limit = 3.0 * r_sky + 1e4
    ph.xFill(t_limit)
    x, lam = stored_states(ph)
    phi_u = unwrap_phi(x[3])
    if not np.all(np.diff(phi_u) > 0):
        raise RuntimeError("phi is not monotone after unwrapping")
    out = {"r_sky": r_sky, "b": b}
    diag = ray_diagnostics(x, b)
    outward = np.nonzero((x[5] > 0) & (x[1] >= r_sky))[0]
    if len(outward):
        j = int(outward[0])
        i = j - 1
        y, h, newton_iters = locate_exit(x, lam, i, r_sky, settings)
        k = int(np.nonzero(x[5] > 0)[0][0]) - 1
        p, peri_iters = locate_periapsis(x, lam, k, settings)
        out.update({
            "outcome": "escaped",
            "dphi": float(advance_phi(phi_u[i], x[3, i], y[3])),
            "dt": float(y[0]),
            "r_min": float(p[1]),
            "exit_kr": float(y[5]),
            "exit_kphi": float(y[7]),
            "exit_r_residual": float(abs(y[1] - r_sky) / r_sky),
        })
        diag.update({
            "exit_substep_affine": float(h),
            "exit_newton_iterations": newton_iters,
            "periapsis_iterations": peri_iters,
            "exit_kt": float(y[4]),
            "exit_theta_minus_half_pi": float(y[2] - HALF_PI),
        })
    else:
        last = x.shape[1] - 1
        if not (x[1, last] < 3.0 and x[0, last] < t_limit):
            raise RuntimeError(f"ray r_sky={r_sky} b={b} neither escaped nor captured")
        out.update({
            "outcome": "captured",
            "dphi": None, "dt": None, "r_min": None,
            "exit_kr": None, "exit_kphi": None, "exit_r_residual": None,
            "stop": {
                "reason": "KerrBL stop condition r < 2 + HorizonSecurity = 2.01; "
                          "this is the last accepted state before it fired",
                "r": float(x[1, last]),
                "t": float(x[0, last]),
                "phi": float(phi_u[last]),
                "kr": float(x[5, last]),
            },
        })
    out["diagnostics"] = diag
    return out


# --------------------------------------------------------------------------
# Independent reference: mpmath quadrature of the orbit integrals
# --------------------------------------------------------------------------

def u_roots(b):
    """Roots u1 < 0 < u2 = 1/r_min < u3 of 2u^3 - u^2 + 1/b^2 (b > b_c)."""
    roots = mp.polyroots([2, -1, 0, 1 / b**2], maxsteps=200, extraprec=200)
    for z in roots:
        if abs(mp.im(z)) > mp.mpf(10) ** (-QUAD_DPS + 10):
            raise ValueError("complex root: ray does not have a periapsis")
    return sorted(mp.re(z) for z in roots)


def geometric_breaks(hi, scale):
    pts = [mp.mpf(0)]
    x = scale
    while x < hi:
        pts.append(x)
        x *= 4
    pts.append(hi)
    return pts


def quad_dphi(r_sky, b):
    """2 int_{u_sky}^{u_min} du / sqrt(1/b^2 - u^2 + 2u^3), u = u_min - w^2."""
    u1, u2, u3 = u_roots(b)
    w_max = mp.sqrt(u2 - 1 / r_sky)

    def f(w):
        u = u2 - w * w
        return 2 / mp.sqrt(2 * (u - u1) * (u3 - u))

    return 2 * mp.quad(f, geometric_breaks(w_max, mp.sqrt(u3 - u2) / 8))


def quad_dt(r_sky, b):
    """2 int_{r_min}^{r_sky} dr / ((1 - 2/r) |k^r|), r = r_min + s^2.

    |k^r|^2 = (r^3 - b^2 r + 2 b^2) / r^3 = (r - r_min) R(r) / r^3 with
    R(r) = r^2 + r_min r + r_min^2 - b^2, so the integrand in s is smooth.
    """
    r_min = 1 / u_roots(b)[1]
    s_max = mp.sqrt(r_sky - r_min)

    def f(s):
        r = r_min + s * s
        big_r = r * r + r_min * r + r_min * r_min - b * b
        return 4 * r * mp.sqrt(r) / ((1 - 2 / r) * mp.sqrt(big_r))

    scale = mp.sqrt(3 * r_min * r_min - b * b) / 8
    return mp.quad(f, geometric_breaks(s_max, scale))


def quad_direct(r_sky, b):
    """Cross-check: the same integrals in r without substitution (tanh-sinh
    handles the 1/sqrt endpoint singularity at r_min)."""
    r_min = 1 / u_roots(b)[1]

    def kr(r):
        return mp.sqrt(1 - (1 - 2 / r) * b * b / r**2)

    pts = [r_min + d for d in (0, mp.mpf("1e-6"), mp.mpf("1e-3"), 1, 10, 100, 1000, 10000)]
    pts = [p for p in pts if p < r_sky] + [r_sky]
    dphi = 2 * mp.quad(lambda r: (b / r**2) / kr(r), pts)
    dt = 2 * mp.quad(lambda r: 1 / ((1 - 2 / r) * kr(r)), pts)
    return mp.re(dphi), mp.re(dt)


def reference_captured(r_sky, b, r_stop):
    """Inbound leg only, r_sky down to r_stop > 2: no turning point, smooth."""
    with mp.workdps(QUAD_DPS):
        r_sky_m, b_m, r_stop_m = mp.mpf(r_sky), mp.mpf(b), mp.mpf(r_stop)

        def kr(r):
            return mp.sqrt(1 - (1 - 2 / r) * b_m * b_m / r**2)

        pts = [p for p in (r_stop_m, mp.mpf(3), mp.mpf(10), mp.mpf(100), mp.mpf(1000),
                           mp.mpf(10000)) if p >= r_stop_m and p < r_sky_m] + [r_sky_m]
        phi = mp.quad(lambda r: (b_m / r**2) / kr(r), pts)
        t = mp.quad(lambda r: 1 / ((1 - 2 / r) * kr(r)), pts)
        return float(phi), float(t)


def reference(r_sky, b):
    with mp.workdps(QUAD_DPS):
        r_sky_m, b_m = mp.mpf(r_sky), mp.mpf(b)  # exact binary64 values
        dphi = quad_dphi(r_sky_m, b_m)
        dt = quad_dt(r_sky_m, b_m)
        dphi2, dt2 = quad_direct(r_sky_m, b_m)
        r_min = 1 / u_roots(b_m)[1]
        kr_exit = mp.sqrt(1 - (1 - 2 / r_sky_m) * b_m**2 / r_sky_m**2)
        cross = max(abs(dphi - dphi2) / dphi, abs(dt - dt2) / dt)
        return {
            "quadrature_dphi": float(dphi),
            "quadrature_dt": float(dt),
            "analytic_r_min": float(r_min),
            "analytic_exit_kr": float(kr_exit),
            "analytic_exit_kphi": float(b_m / r_sky_m**2),
        }, float(cross)


# --------------------------------------------------------------------------
# Driver
# --------------------------------------------------------------------------

def ray_set():
    for r_sky in R_SKY:
        for b in B_ESCAPED:
            if b < r_sky / 2:
                yield r_sky, b
        for b in B_CAPTURED:
            yield r_sky, b


def rel(a, b):
    return abs(a - b) / abs(b)


def default_settings():
    return {"integrator": INTEGRATOR, "abs_tol": ABS_TOL, "rel_tol": REL_TOL,
            "delta_max_over_r": DELTA_MAX_OVER_R}


def study():
    """Convergence of Gyoto against quadrature over integrator settings."""
    refs = {(r, b): reference(r, b)[0] for r, b in ray_set() if b > B_C}
    rows = []
    for integ in ("runge_kutta_fehlberg78", "runge_kutta_dopri5"):
        for tol in (1e-12, 1e-13, 1e-14, 1e-15):
            for dmor in (1.0, 0.1, 0.01, 0.003, 0.001):
                if integ == "runge_kutta_dopri5" and dmor > 0.01:
                    continue
                s = {"integrator": integ, "abs_tol": tol, "rel_tol": tol,
                     "delta_max_over_r": dmor}
                worst = {r: [0.0, 0.0] for r in R_SKY}
                steps, t0 = 0, time.time()
                for (r_sky, b), q in refs.items():
                    ray = trace_ray(r_sky, b, s)
                    w = worst[r_sky]
                    w[0] = max(w[0], rel(ray["dphi"], q["quadrature_dphi"]))
                    w[1] = max(w[1], rel(ray["dt"], q["quadrature_dt"]))
                    steps = max(steps, ray["diagnostics"]["accepted_steps"])
                cells = "  ".join(f"{worst[r][0]:8.1e} {worst[r][1]:8.1e}" for r in R_SKY)
                rows.append(f"{integ:24s} {tol:7.0e} {dmor:6g}  {cells}  {steps:7d} {time.time() - t0:6.1f}s")
                print(rows[-1], flush=True)
    return rows


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--out", default=os.path.join(here, "schwarzschild_probe_rays.json"))
    ap.add_argument("--study", action="store_true",
                    help="print the integrator convergence table, write nothing")
    args = ap.parse_args()

    if args.study:
        print(f"{'integrator':24s} {'tol':>7s} {'dMax/r':>6s}  " + "  ".join(
            f"dphi@{r:.0e} dt@{r:.0e}" for r in R_SKY) + "  maxsteps   time")
        study()
        return

    settings = default_settings()
    rays, summary, cross_max = [], {}, 0.0
    for r_sky, b in ray_set():
        ray = trace_ray(r_sky, b, settings)
        if ray["outcome"] == "escaped":
            ref, cross = reference(r_sky, b)
            cross_max = max(cross_max, cross)
            ray.update(ref)
            s = summary.setdefault(repr(r_sky), {
                "escaped_rays": 0, "captured_rays": 0,
                "max_rel_diff_dphi": 0.0, "max_rel_diff_dt": 0.0,
                "max_rel_diff_r_min": 0.0, "max_rel_diff_exit_kr": 0.0,
                "max_rel_diff_exit_kphi": 0.0, "max_exit_r_residual": 0.0})
            s["escaped_rays"] += 1
            for key, a, q in (("dphi", ray["dphi"], ref["quadrature_dphi"]),
                              ("dt", ray["dt"], ref["quadrature_dt"]),
                              ("r_min", ray["r_min"], ref["analytic_r_min"]),
                              ("exit_kr", ray["exit_kr"], ref["analytic_exit_kr"]),
                              ("exit_kphi", ray["exit_kphi"], ref["analytic_exit_kphi"])):
                s["max_rel_diff_" + key] = max(s["max_rel_diff_" + key], rel(a, q))
            s["max_exit_r_residual"] = max(s["max_exit_r_residual"], ray["exit_r_residual"])
        else:
            ray.update({"quadrature_dphi": None, "quadrature_dt": None})
            stop = ray["stop"]
            stop["quadrature_phi"], stop["quadrature_t"] = reference_captured(r_sky, b, stop["r"])
            s = summary[repr(r_sky)]
            s["captured_rays"] += 1
            for key in ("phi", "t"):
                name = "max_rel_diff_captured_stop_" + key
                s[name] = max(s.get(name, 0.0), rel(stop[key], stop["quadrature_" + key]))
        order = ["r_sky", "b", "outcome", "dphi", "dt", "r_min", "exit_kr",
                 "exit_kphi", "exit_r_residual", "quadrature_dphi", "quadrature_dt",
                 "analytic_r_min", "analytic_exit_kr", "analytic_exit_kphi", "stop",
                 "diagnostics"]
        rays.append({k: ray[k] for k in order if k in ray})
        print(f"r_sky={r_sky:.0e} b={b!r:22s} {ray['outcome']}", file=sys.stderr, flush=True)

    doc = {"conventions": conventions(settings, summary, cross_max), "rays": rays}
    with open(args.out, "w") as fh:
        json.dump(doc, fh, indent=2, allow_nan=False)
        fh.write("\n")
    print(json.dumps(summary, indent=2), file=sys.stderr)


def conventions(settings, summary, cross_max):
    return {
        "description": (
            "Gyoto probe-ray fixture for the warp-sim CPU f64 oracle: equatorial "
            "Schwarzschild null geodesics from the sky sphere r = r_sky through "
            "periapsis back to r = r_sky, integrated by Gyoto, with an independent "
            "mpmath quadrature of the same observables."),
        "spacetime": "Schwarzschild, M = 1, G = c = 1, metric signature (-,+,+,+)",
        "chart": (
            "Boyer-Lindquist (t, r, theta, phi), which for Spin 0 are Schwarzschild "
            "coordinates. Momenta are contravariant components k^mu = dx^mu/dlambda."),
        "units": (
            "Geometric units with M = 1: r, t and the affine parameter are in units "
            "of M. Gyoto's KerrBL hard-codes M = 1 in its metric functions "
            "(g_tt = -1 + 2r/Sigma); the Metric 'Mass' property (left at its default "
            "of 1 kg) only sets the SI conversion unitLength = G Mass / c^2 and does "
            "not enter the integration."),
        "gyoto_metric": {"kind": "KerrBL", "Spin": 0.0, "HorizonSecurity": 0.01},
        "start_state": {
            "event": "t = 0, r = r_sky, theta = pi/2, phi = 0, on the incoming leg",
            "normalisation": "E = -k_t = 1, L = k_phi = b (phi increases)",
            "k_t": "k^t = E / (1 - 2/r_sky)",
            "k_r": "k^r = -sqrt(E^2 - (1 - 2/r_sky) L^2 / r_sky^2)",
            "k_theta": "k^theta = 0",
            "k_phi": "k^phi = L / r_sky^2",
            "evaluation": (
                "binary64, in this order: f = 1 - 2/r_sky; k^t = 1/f; "
                "k^r = -sqrt(1 - f*b*b/(r_sky*r_sky)); k^theta = 0; k^phi = b/(r_sky*r_sky); "
                "theta = pi/2 is the binary64 value of pi/2"),
        },
        "float_format": (
            "JSON numbers are Python repr() of binary64 values: the shortest decimal "
            "that round-trips, so a correctly rounded parser recovers the identical "
            "double (serde_json guarantees this only with its float_roundtrip feature)"),
        "integration": {
            "direction": "future-directed (Gyoto setInitCoord dir = +1), increasing affine parameter",
            "equations": (
                "generic geodesic equation with KerrBL Christoffel symbols "
                "(Metric::Generic::diff via the Boost odeint integrator), "
                "8-component state (t, r, theta, phi, k^t, k^r, k^theta, k^phi)"),
            "driver": "Worldline::xFill with coordinate-time limit 3 r_sky + 1e4, past the exit",
            "integrator": settings["integrator"],
            "AbsTol": settings["abs_tol"],
            "RelTol": settings["rel_tol"],
            "DeltaMaxOverR": settings["delta_max_over_r"],
            "DeltaMax": "Gyoto default (DBL_MAX)",
            "DeltaMin": "Gyoto default (DBL_MIN)",
            "Delta_initial": DELTA_INITIAL,
            "MaxIter": MAX_ITER,
            "NormTol": NORM_TOL,
            "notes": (
                "DeltaMaxOverR = 0.01 caps every affine step at 0.01 r. It, not the "
                "tolerance, controls the Delta phi error: with Gyoto's default "
                "DeltaMaxOverR = 1, Delta phi is off by up to 4e-7 at tolerance 1e-12 "
                "and 9e-10 at 1e-15, most likely because the RKF7(8) embedded error "
                "estimate vanishes for pure quadrature and so under-reports the error "
                "in t and phi. Gyoto's NormTol guard compares "
                "g(k,k) with the signed square root of the initial g(k,k), so for "
                "null rays it is left at the default and the null drift is reported "
                "per ray instead."),
        },
        "exit_location": (
            "The first accepted step that ends with k^r > 0 and r >= r_sky brackets "
            "the outward crossing. From the accepted state i before it, Gyoto's own "
            "RKF78 stepper in non-adaptive mode takes one step of exactly h in affine "
            "parameter; h is found by Newton iteration on r(h) - r_sky with dr/dh = k^r "
            "until |dh| <= 1e-15 h. The exit event is that single step's end state. "
            "exit_r_residual = |r_exit - r_sky| / r_sky."),
        "periapsis_location": (
            "Same single-step technique, Illinois regula falsi on k^r(h) = 0 between "
            "the accepted states on either side of the k^r sign change."),
        "phi_unwrapping": (
            "Gyoto wraps phi into [0, 2 pi] after every step. phi is strictly "
            "increasing (k^phi = b/r^2 > 0), so 2 pi is added at every decrease. "
            "dphi is the unwrapped total swept azimuth phi_exit - phi_entry."),
        "outcomes": {
            "escaped": "crossed r = r_sky outwards; all observables recorded",
            "captured": (
                "Gyoto's KerrBL stop condition r < 2 + HorizonSecurity = 2.01 fired. "
                "Observables are null; 'stop' records the last accepted state before "
                "the stop (BL t diverges at the horizon, so stop.t is not comparable "
                "with a Kerr-Schild oracle)."),
        },
        "observables": {
            "dphi": "phi_exit - phi_entry, unwrapped, radians",
            "dt": "t_exit - t_entry, Boyer-Lindquist coordinate time, units of M",
            "r_min": "periapsis radius located on the Gyoto trajectory",
            "exit_kr": "k^r at the exit event (contravariant BL, E = 1 normalisation)",
            "exit_kphi": "k^phi at the exit event (contravariant BL, E = 1 normalisation)",
            "chart_independence": (
                "For Schwarzschild, r, theta, phi and k^r, k^theta, k^phi are the same "
                "in Boyer-Lindquist and Kerr-Schild coordinates; t_KS = t_BL +/- 2 ln|r/2 - 1| "
                "differs by a function of r alone, so dt between two events at the same "
                "r = r_sky is the same in both charts. These are the comparable "
                "observables for the Kerr-Schild oracle."),
            "diagnostics": (
                "per-ray Gyoto diagnostics: accepted steps, max |E - 1|, max relative "
                "|L - b|, max |g(k,k)| / (k^t)^2, max |theta - pi/2|, exit substep and "
                "root-finder iteration counts"),
        },
        "independent_check": {
            "description": (
                "mpmath quadrature at 50 significant digits, rounded to binary64, of the "
                "orbit integrals for the same binary64 values of r_sky and b. Stored under "
                "keys prefixed 'quadrature_' and 'analytic_'; never used to produce the "
                "Gyoto values."),
            "quadrature_dphi": (
                "2 int_{u_sky}^{u_min} du / sqrt(1/b^2 - u^2 + 2u^3), u = 1/r, "
                "substitution u = u_min - w^2"),
            "quadrature_dt": (
                "2 int_{r_min}^{r_sky} dr (E/(1 - 2/r)) / |k^r|, substitution r = r_min + s^2"),
            "analytic_r_min": "largest real root of r^3 - b^2 r + 2 b^2 = 0",
            "analytic_exit_kr": "+sqrt(1 - (1 - 2/r_sky) b^2 / r_sky^2) (time-reversal of the start)",
            "analytic_exit_kphi": "b / r_sky^2",
            "stop.quadrature_phi": (
                "captured rays: int_{r_stop}^{r_sky} dr (b/r^2) / |k^r| for the inbound leg "
                "down to Gyoto's stop radius (no turning point)"),
            "stop.quadrature_t": "captured rays: int_{r_stop}^{r_sky} dr (1/(1 - 2/r)) / |k^r|",
            "quadrature_self_check_max_rel": cross_max,
            "quadrature_self_check": (
                "max relative difference between the substituted integrals and the same "
                "integrals taken directly in r with tanh-sinh quadrature"),
            "gyoto_vs_reference_by_r_sky": summary,
        },
        "ray_set": {
            "r_sky": list(R_SKY),
            "b_escaped": list(B_ESCAPED),
            "b_escaped_rule": "b >= r_sky / 2 is dropped",
            "b_captured": list(B_CAPTURED),
            "b_c": "3 sqrt(3); the near-critical b are 3 sqrt(3) (1 +/- 1e-3) in binary64",
        },
        "gyoto": {
            "version": importlib.metadata.version("gyoto"),
            "git_describe": GYOTO_GIT_DESCRIBE,
            "git_commit": GYOTO_GIT_COMMIT,
            "repository": GYOTO_REPO,
            "licence": "GPL-3.0-or-later",
            "build": "local build on macOS arm64, see fixtures/gyoto/BUILD.md",
        },
        "generated": {
            "date": GENERATED_DATE,
            "generator": "fixtures/gyoto/generate_probe_rays.py",
            "command": "$HOME/.local/opt/gyoto/venv/bin/python fixtures/gyoto/generate_probe_rays.py",
            "python": sys.version.split()[0],
            "numpy": np.__version__,
            "mpmath": mp.__version__,
        },
    }


if __name__ == "__main__":
    main()
