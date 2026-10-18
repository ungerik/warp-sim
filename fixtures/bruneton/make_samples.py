#!/usr/bin/env python3
"""Extract node samples from Bruneton's black_hole_shader tables and attach mpmath references.

Reads the two tables written by upstream's preprocessor
(https://github.com/ebruneton/black_hole_shader, black_hole/preprocess/preprocess_main.cc):

    deflection.dat      512 x 512 texels, [deflection Delta (rad), time t]
    inverse_radius.dat   64 x  32 texels, [inverse radius u, time t]

and writes deflection_samples.json and inverse_radius_samples.json. Every sample sits on an exact
texel (no interpolation). For each one it records the stored float32 values exactly, the node
parameters in Bruneton's units (r_s = 2M = 1, c = 1) and in the project's units (G = c = M = 1),
and an independent high-precision reference computed here with mpmath by two independent methods.

Usage (see README.md for how the .dat files are generated):

    python fixtures/bruneton/make_samples.py \
        --deflection PATH/deflection.dat --inverse-radius PATH/inverse_radius.dat \
        --upstream-commit e72b3f293409893a6fa25528b29572c96fc57f57

Only mpmath is needed (pinned in referee/requirements.txt).
"""

import argparse
import hashlib
import json
import struct
import sys
from decimal import Decimal
from pathlib import Path

import mpmath as mp

mp.mp.dps = 40
MU = mp.mpf(4) / 27  # max of u^2 (1 - u), reached at the photon sphere u = 2/3 (r_s = 1)
TWO3 = mp.mpf(2) / 3
U_T0 = mp.mpf("0.01")  # the generator only accumulates t once u > 1e-2 (functions.cc:129, :188)
SIG = 25  # significant digits written for mpmath values

DEFLECTION_COLS = [0, 1, 2, 4, 8, 16, 32, 64, 96, 128, 160, 192, 224, 240, 248, 252, 254, 255,
                   256, 257, 259, 263, 271, 287, 319, 351, 383, 415, 447, 479, 495, 503, 507, 509, 510, 511]
# Rows 299/300 straddle the photon sphere u = 2/3 on capture columns (v = 0.5858 there).
DEFLECTION_ROWS = [1, 32, 64, 128, 192, 256, 299, 300, 384, 448, 500, 510, 511]
INVERSE_RADIUS_COLS = [0, 1, 2, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60, 62, 63]
INVERSE_RADIUS_ROWS = [1, 4, 8, 16, 24, 31]


def s(x):
    return mp.nstr(x, SIG, strip_zeros=False, min_fixed=-mp.inf, max_fixed=mp.inf) if x is not None else None


def sci(x):
    return mp.nstr(x, SIG) if x is not None else None


def f32_entry(value):
    """Exact decimal of a stored float32 plus its bit pattern."""
    bits = struct.unpack("<I", struct.pack("<f", value))[0]
    return {"float32_bits": "0x%08x" % bits, "stored": str(Decimal(value))}


def load_dat(path):
    raw = Path(path).read_bytes()
    n = len(raw) // 4
    a = struct.unpack("<%df" % n, raw)
    nx, ny = int(a[0]), int(a[1])
    if n != 2 * nx * ny + 2:
        sys.exit(f"{path}: size {n} floats does not match header {nx}x{ny}")

    def texel(i, k):  # preprocess_main.cc:58: offset = 2 * (x + y * NX) + 2
        off = 2 * (i + k * nx) + 2
        return a[off], a[off + 1]

    return nx, ny, texel, hashlib.sha256(raw).hexdigest()


# ---------------------------------------------------------------------------------------------
# Orbit integrals, units r_s = 1, u = r_s / r, e = r_s / b:  (du/dphi)^2 = P(u) = e^2 - u^2 (1 - u)
# ---------------------------------------------------------------------------------------------

def P(e2, x):
    return e2 - x * x * (1 - x)


def u_apsis(e2):
    # Paper Eq. (9), functions.glsl:166-169: exact trigonometric root of u^3 - u^2 + e^2 = 0.
    return mp.mpf(1) / 3 + TWO3 * mp.sin(mp.asin(2 * e2 / MU - 1) / 3)


def roots_scatter(e2):
    """Real roots u1 < 0 < ua <= u3 of u^3 - u^2 + e^2 for e^2 < mu; u1, u3 by deflation from ua."""
    ua = u_apsis(e2)
    ssum, prod = 1 - ua, -e2 / ua
    disc = mp.sqrt(ssum * ssum - 4 * prod)
    return (ssum - disc) / 2, ua, (ssum + disc) / 2


def phi_carlson(e2, u):
    """int_0^u dx / sqrt((x - u1)(ua - x)(u3 - x)) as 2 R_F(...) (DLMF 19.29.4 with a4 = 1, b4 = 0)."""
    if u == 0:
        return mp.mpf(0)
    u1, ua, u3 = roots_scatter(e2)
    fac = [(-u1, 1), (ua, -1), (u3, -1)]
    X = [mp.sqrt(max(a + b * u, 0)) for a, b in fac]
    Y = [mp.sqrt(a) for a, _ in fac]
    U12 = (X[0] * X[1] * Y[2] + Y[0] * Y[1] * X[2]) / u
    U13 = (X[0] * X[2] * Y[1] + Y[0] * Y[2] * X[1]) / u
    U14 = (X[0] * Y[1] * Y[2] + Y[0] * X[1] * X[2]) / u
    return 2 * mp.elliprf(U12 ** 2, U13 ** 2, U14 ** 2)


def phi_quad(e2, u, method="tanh-sinh"):
    """Same integral by quadrature, split at the photon sphere where the integrand peaks."""
    if u == 0:
        return mp.mpf(0)
    if e2 < MU:
        # x = ua - t^2 removes the 1/sqrt(ua - x) endpoint singularity.
        u1, ua, u3 = roots_scatter(e2)
        g = lambda t: 2 / mp.sqrt((ua - t * t - u1) * (u3 - ua + t * t))
        return mp.quad(g, [mp.sqrt(max(ua - u, 0)), mp.sqrt(ua)], method=method)
    pts = [mp.mpf(0)] + ([TWO3] if u > TWO3 else []) + [u]
    return mp.quad(lambda x: 1 / mp.sqrt(P(e2, x)), pts, method=method)


def phi_of_u(e2, u):
    """Two independent evaluations of phi(u): (primary, secondary)."""
    if e2 < MU:
        return phi_carlson(e2, u), phi_quad(e2, u)
    return phi_quad(e2, u), phi_quad(e2, u, method="gauss-legendre")


def deflection_from_phi(e2, u, phi):
    """Delta(e,u) = phi(u) - atan2(u, du/dphi) on the incoming branch (du/dphi >= 0)."""
    if u == 0:
        return mp.mpf(0)
    return phi - mp.atan2(u, mp.sqrt(max(P(e2, u), 0)))


def time_in(e2, u):
    """Continuum limit of the generator's t on the incoming branch (units r_s / c):
    t(e,u) = int_{0.01}^{u} e dx / (x^2 (1 - x) sqrt(P(x))), and 0 for u <= 0.01."""
    if u <= U_T0:
        return mp.mpf(0)
    e = mp.sqrt(e2)
    if e2 < MU:
        u1, ua, u3 = roots_scatter(e2)
        g = lambda t: 2 * e / ((ua - t * t) ** 2 * (1 - ua + t * t) * mp.sqrt((ua - t * t - u1) * (u3 - ua + t * t)))
        return mp.quad(g, [mp.sqrt(max(ua - u, 0)), mp.sqrt(ua - U_T0)])
    pts = [U_T0] + ([TWO3] if u > TWO3 else []) + [u]
    return mp.quad(lambda x: e / (x * x * (1 - x) * mp.sqrt(P(e2, x))), pts)


# ---------------------------------------------------------------------------------------------
# Texture-coordinate mappings
# ---------------------------------------------------------------------------------------------

def deflection_e2(i, nx):
    # functions.cc:86-89 (inverse of functions.glsl:99-105), called with tex_u = i / (NX - 1).
    tex_u = mp.mpf(i) / (nx - 1)
    x = 1 - mp.exp(-50 * (tex_u - mp.mpf(1) / 2) ** 2)
    return MU * x if tex_u < mp.mpf(1) / 2 else MU / x


def deflection_u(e2, k, ny):
    # Inverse of functions.glsl:171-179; node k sits at v = k / (NY - 1) (functions.cc:114-118).
    v = mp.mpf(k) / (ny - 1)
    if e2 > MU:
        x = v * (mp.sqrt(TWO3) + mp.sqrt(mp.mpf(1) / 3)) - mp.sqrt(TWO3)
        return TWO3 - x * x if x < 0 else TWO3 + x * x
    return u_apsis(e2) * (1 - (1 - v) ** 2)


def inverse_radius_e2(i, nx):
    # functions.cc:148-156: tex_u = clamp(i / (NX - 1), 0.001, 0.999), e^2 = (1/tex_u - 1) / 6.
    tex_u = min(max(mp.mpf(i) / (nx - 1), mp.mpf("0.001")), mp.mpf("0.999"))
    return tex_u, (1 / tex_u - 1) / 6


def phi_ub(e2):
    # functions.glsl:236-238.
    return (1 + e2) / (mp.mpf(1) / 3 + 2 * e2 * mp.sqrt(e2))


def unit_params(e2, u):
    e = mp.sqrt(e2)
    br = {"e2": s(e2), "e": s(e), "b": s(1 / e), "u": s(u), "r": s(1 / u) if u != 0 else None}
    m1 = {"b": s(2 / e), "u": s(u / 2), "r": s(2 / u) if u != 0 else None}
    return br, m1


def error_fields(stored, ref):
    if ref is None:
        return {"reference": None, "abs_err": None, "rel_err": None}
    err = mp.mpf(stored) - ref
    return {"reference": s(ref), "abs_err": float(err), "rel_err": float(abs(err) / abs(ref)) if ref != 0 else None}


# ---------------------------------------------------------------------------------------------
# Samplers
# ---------------------------------------------------------------------------------------------

def sample_deflection(path):
    nx, ny, texel, sha = load_dat(path)
    out, method_gap = [], mp.mpf(0)
    for i in DEFLECTION_COLS:
        e2 = deflection_e2(i, nx)
        branch = "scatter" if e2 < MU else "capture"
        for k in DEFLECTION_ROWS:
            u = deflection_u(e2, k, ny)
            p1, p2 = phi_of_u(e2, u)
            method_gap = max(method_gap, abs(p1 - p2) / abs(p1))
            d_ref = deflection_from_phi(e2, u, p1)
            d_st, t_st = texel(i, k)
            # t diverges logarithmically at the horizon, so the capture row k = NY-1 has no reference.
            t_ref = None if (branch == "capture" and k == ny - 1) else time_in(e2, u)
            br, m1 = unit_params(e2, u)
            out.append({
                "i": i, "k": k, "branch": branch,
                "tex_u": f"{i}/{nx - 1}", "tex_v": f"{k}/{ny - 1}",
                "at_apsis": branch == "scatter" and k == ny - 1,
                "at_horizon": branch == "capture" and k == ny - 1,
                "bruneton_units": br, "m_units": m1,
                "deflection": {**f32_entry(d_st), **error_fields(d_st, d_ref)},
                "time": {**f32_entry(t_st), **error_fields(t_st, t_ref),
                         "reference_m_units": s(2 * t_ref) if t_ref is not None else None},
            })
    return out, sha, method_gap


def u_of_phi(e2, phi):
    """Inverse radius at swept azimuth phi along the ray from infinity, plus its branch."""
    if phi == 0:
        return mp.mpf(0), "incoming"
    if e2 < MU:
        ua = u_apsis(e2)
        phi_a = phi_carlson(e2, ua)
        target, branch = (phi, "incoming") if phi <= phi_a else (2 * phi_a - phi, "outgoing")
        if target <= 0:
            raise ValueError("node beyond the outgoing asymptote")
        u = mp.findroot(lambda x: phi_carlson(e2, x) - target, (mp.mpf(0), ua), solver="anderson")
        return u, branch
    u = mp.findroot(lambda x: phi_quad(e2, x) - phi, (mp.mpf(0), mp.mpf(1)), solver="anderson")
    return u, "incoming"


def sample_inverse_radius(path):
    nx, ny, texel, sha = load_dat(path)
    out, method_gap = [], mp.mpf(0)
    for i in INVERSE_RADIUS_COLS:
        tex_u, e2 = inverse_radius_e2(i, nx)
        e = mp.sqrt(e2)
        pub = phi_ub(e2)
        # Secondary method: Taylor-series ODE integration of u'' = 3/2 u^2 - u, u(0) = 0, u'(0) = e.
        ode = mp.odefun(lambda _phi, y: [y[1], mp.mpf(3) / 2 * y[0] ** 2 - y[0]], 0, [mp.mpf(0), e])
        for k in INVERSE_RADIUS_ROWS:
            phi = mp.mpf(k) / (ny - 1) * pub
            u_ref, branch = u_of_phi(e2, phi)
            u_ode = ode(phi)[0]
            method_gap = max(method_gap, abs(u_ref - u_ode) / abs(u_ref))
            if branch == "incoming":
                t_ref = time_in(e2, u_ref)
            else:  # TraceRay's symmetry: t = 2 t_apsis - t_in(u) (functions.glsl:387)
                t_ref = 2 * time_in(e2, u_apsis(e2)) - time_in(e2, u_ref)
            u_st, t_st = texel(i, k)
            br, m1 = unit_params(e2, u_ref)
            out.append({
                "i": i, "k": k, "branch": "scatter" if e2 < MU else "capture", "orbit_side": branch,
                "tex_u": s(tex_u), "tex_v": f"{k}/{ny - 1}",
                "bruneton_units": {**br, "phi": s(phi), "phi_ub": s(pub)},
                "m_units": {**m1, "phi": s(phi)},
                "inverse_radius": {**f32_entry(u_st), **error_fields(u_st, u_ref),
                                   "reference_m_units": s(u_ref / 2)},
                "time": {**f32_entry(t_st), **error_fields(t_st, t_ref), "reference_m_units": s(2 * t_ref)},
            })
    return out, sha, method_gap


UPSTREAM = "https://github.com/ebruneton/black_hole_shader"

CONVENTIONS = {
    "common": {
        "source": {
            "repository": UPSTREAM,
            "paper": "E. Bruneton, Real-time high-quality rendering of non-rotating black holes, arXiv:2010.08735",
            "license": "BSD-3-Clause, Copyright (c) 2020 Eric Bruneton; notice kept in fixtures/bruneton/LICENSE",
            "submodule_dimensional_types_commit": "1bf62b699f91d380ae9cfe6516891a89af77186d",
            "tables_committed_upstream": False,
        },
        "generation": [
            "git clone https://github.com/ebruneton/black_hole_shader && git checkout <upstream_commit>",
            "git submodule update --init submodules/dimensional_types",
            "make output/black_hole/demo/deflection.dat   # builds preprocess (Makefile flags -std=c++11 -DNDEBUG -O3) and runs it; writes deflection.dat and inverse_radius.dat",
            "toolchain used: Apple clang 21.0.0, arm64; rebuilding with -ffp-contract=off gives bit-identical tables",
            "python fixtures/bruneton/make_samples.py --deflection .../deflection.dat --inverse-radius .../inverse_radius.dat --upstream-commit <upstream_commit>",
        ],
        "file_layout": "little-endian float32; [0] = NX, [1] = NY (stored as floats); texel (x = i, y = k) at float offset 2*(i + k*NX) + 2, two components (preprocess_main.cc:49-68)",
        "units": "Bruneton units: r_s = 2GM/c^2 = 1, c = 1 (paper.tex:154-162). Angles in radians.",
        "conversion_to_m_units": "M = 1 (G = c = 1), so r_s = 2: r = 2 r_B, b = 2 b_B = 2/e, u_M = 1/r = u_B/2, t_M = 2 t_B; angles unchanged",
        "orbit_equation": "(du/dphi)^2 = e^2 - u^2 (1 - u), u = r_s/r, e = r_s/b = 1/b_B (paper Eq. 8, paper.tex:277-289); with M = 1: (du/dphi)^2 = 1/b^2 - u^2 + 2 u^3",
        "branches": "e^2 < mu = 4/27 (b > 3 sqrt(3) M): scatter, apsis u_a = 1/3 + (2/3) sin(asin(2 e^2/mu - 1)/3) (paper Eq. 9, functions.glsl:166-169). e^2 > mu: capture, the ray reaches the horizon u = 1 (r = 2M)",
        "chart": "Only the spatial orbit (r, phi) enters. Schwarzschild and Kerr-Schild charts share r, theta, phi (Kerr-Schild changes only the time coordinate), so the tabulated angles and radii apply unchanged in the project's Cartesian Kerr-Schild coordinates with (x, y) = (r cos phi, r sin phi). Bruneton's paper writes the metric with signature (+,-,-,-); irrelevant here.",
        "generator_accuracy": "Upstream integrates u'' = 3/2 u^2 - u with semi-implicit (symplectic) Euler at dphi = 1e-5 (functions.cc:100, :132-134, :163, :191-193) and linearly interpolates between steps onto the nodes. The error is first order in dphi: rebuilding with dphi = 1e-6 and 1e-7 reduces the deflection error by 10x per decade (survey of 1386 nodes: max abs error 2.50e-5, 1.67e-6, 7.4e-7 rad; median relative error 1.9e-5, 1.8e-6, 1.9e-7). Upstream's own tests accept 1e-3 (functions_test.cc:58). Error model: semi-implicit Euler is leapfrog with du/dphi staggered half a step behind u, so u itself is second-order accurate (inverse_radius.dat agrees to float32 precision) but Delta = phi - atan2(u, du/dphi) picks up a first-order bias of about (dphi/2) u^2 (1 - 3u/2) / (e^2 + u^3); this predicts the stored deflection error within 10% at 75% of the sampled interior nodes. The largest errors (up to 2.5e-5 rad) sit on near-critical columns at rows 510-511. The stored deflections are therefore NOT accurate to float32 precision; use the per-sample 'reference' (mpmath) for tight checks and the stored value with the tolerances in 'agreement'.",
        "reference": "mpmath at 40 digits. phi(u) = int_0^u dx/sqrt(e^2 - x^2 (1 - x)): scatter by Carlson R_F (DLMF 19.29.4) cross-checked by tanh-sinh after x = u_a - s^2; capture by tanh-sinh cross-checked by Gauss-Legendre, split at u = 2/3. Node parameters are evaluated exactly from the mappings; the generator used double precision (difference ~1e-16 relative).",
        "number_format": "High-precision values are decimal strings (parse with str::parse::<f64>()); 'stored' is the exact decimal expansion of the float32; abs_err = stored - reference; rel_err = |abs_err| / |reference|.",
    },
    "deflection": {
        "table": "deflection.dat, 512 x 512 (definitions.h:58-59), texel = TimedAngle [Delta (rad), t] (definitions.h:86)",
        "quantity": "Delta(e,u) = phi(u) - atan2(u, du/dphi) for the ray that comes from infinity (u = 0 at phi = 0, du/dphi = e), evaluated on its incoming branch du/dphi >= 0, i.e. between infinity and the first apsis or the horizon (functions.cc:113; paper Algorithm 1, paper.tex:333-334; Delta = phi + delta - pi with delta = pi - atan2(u, du/dphi), paper.tex:104-106)",
        "geometric_meaning": "In the coordinate plane (x, y) = (r cos phi, r sin phi) the incoming ray has asymptote y = b travelling towards -x; its coordinate tangent direction at radius r is chi = pi + Delta(e,u). Delta >= 0 is the rotation of the coordinate tangent towards the hole accumulated between infinity and radius r. It is a coordinate angle, not the angle a static observer measures at finite r (the two agree as r -> infinity).",
        "use_in_ray_tracer": "A ray at radius r = 1/u moving outward escapes with its direction rotated by Delta(e,u) towards the hole. A ray moving inward with e^2 < mu escapes rotated by 2 Delta(e,u_a) - Delta(e,u); with e^2 > mu it is captured (TraceRay, functions.glsl:357-364; paper.tex:393-396). Infinity-to-infinity deflection = 2 Delta(e, u_a) = 2 phi_a - pi (row k = 511 of a scatter column).",
        "weak_field_tail": "Delta(e,u) = 3 u^4 / (8 e^3) + O(u^5) in Bruneton units = (3/4) M b^3 / r^4 in M = 1 units (checked against the quadrature: relative difference 2e-8 at u_B = 1e-4)",
        "column_mapping": "i = 0..511, tex_u = i/511; x = 1 - exp(-50 (tex_u - 1/2)^2); e^2 = mu x if tex_u < 1/2 else mu / x (functions.cc:86-89, :92-94; Appendix A, paper.tex:737-745). Columns 0..255 scatter (e^2 from mu (1 - 3.7e-6) at i = 0 down to 7.1e-6 at i = 255), columns 256..511 capture (e^2 from 3095 at i = 256 down to mu (1 + 3.7e-6) at i = 511).",
        "row_mapping": "k = 0..511, v = k/511 (functions.cc:114-118). Scatter: v = 1 - sqrt(1 - u/u_a), so u = u_a (1 - (1 - v)^2). Capture: v = (sqrt(2/3) + s sqrt(|u - 2/3|)) / (sqrt(2/3) + sqrt(1/3)), s = sign(u - 2/3) (functions.glsl:171-179).",
        "special_rows": "k = 0 is u = 0 and stored as exactly 0 (functions.cc:105); not sampled. k = 511 is not an interpolated node: it holds the state at the last Euler step before du/dphi < 0 (scatter: the apsis) or u >= 1 (capture: the horizon) (functions.cc:107-111).",
        "time_channel": "t = Schwarzschild coordinate time (units r_s/c; t_M = 2 t_B) elapsed since the ray crossed u = 0.01 (r = 100 r_s = 200 M): t(e,u) = int_{0.01}^{u} e dx / (x^2 (1 - x) sqrt(e^2 - x^2 (1 - x))), 0 for u <= 0.01 (functions.cc:129-131; paper.tex:486-491). The threshold is tested once per Euler step, so each column carries a nearly constant start offset of up to e dphi / 0.01^2 = 0.1 e (r_s/c): about 1e-2 for scatter columns and up to 2.7 on column 256 where e = 55.6. t differences along a column are far more accurate than t itself. t diverges at the horizon, so capture row k = 511 has no reference. Secondary quantity: do not use as a referee for coordinate time.",
    },
    "inverse_radius": {
        "table": "inverse_radius.dat, 64 x 32 (definitions.h:61-62), texel = TimedInverseDistance [u, t] (definitions.h:88)",
        "quantity": "U(e,phi) = u(phi): inverse radius (r_s/r) of the ray from infinity (u(0) = 0, du/dphi(0) = e) after it has swept azimuth phi from its incoming asymptote; for scatter rays this continues past the apsis onto the outgoing branch, u(phi) = u(2 phi_a - phi) (functions.cc:152-196; paper Algorithm 1, paper.tex:335). A plain Schwarzschild orbit quantity; only the grid is tuned for the shader's disc lookups.",
        "column_mapping": "i = 0..63, tex_u = clamp(i/63, 0.001, 0.999), e^2 = (1/tex_u - 1)/6 (functions.cc:148-156). Columns 0 and 63 are clamped (e^2 = 166.5 and 1.668e-4). Columns with e^2 > mu = 4/27 are capture rays.",
        "row_mapping": "k = 0..31, phi = (k/31) phi_ub(e), phi_ub = (1 + e^2) / (1/3 + 2 e^3) rad (functions.cc:171; functions.glsl:236-238; Appendix A, paper.tex:746-750). On every column phi_ub stays below the horizon crossing (capture) and below the outgoing asymptote 2 phi_a (scatter), so all nodes are physical, u in [0, 0.93).",
        "time_channel": "Same t as in deflection.dat (start at u = 0.01, units r_s/c). On the outgoing branch t = 2 t(e,u_a) - t_in(u), matching TraceRay (functions.glsl:387). Secondary quantity.",
        "reference_secondary": "u(phi) is computed by root-finding on phi(u) and cross-checked by mpmath's Taylor-series ODE solver on u'' = 3/2 u^2 - u.",
    },
}


def summarise(samples, key):
    rows = [x[key] for x in samples if x[key]["abs_err"] is not None]
    rel = sorted(r["rel_err"] for r in rows if r["rel_err"] is not None)
    return {
        "count": len(rows),
        "max_abs_err": max(abs(r["abs_err"]) for r in rows),
        "max_rel_err": rel[-1] if rel else None,
        "median_rel_err": rel[len(rel) // 2] if rel else None,
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--deflection", required=True)
    ap.add_argument("--inverse-radius", required=True)
    ap.add_argument("--upstream-commit", required=True)
    ap.add_argument("--out-dir", default=str(Path(__file__).resolve().parent))
    args = ap.parse_args()

    conv = CONVENTIONS
    out_dir = Path(args.out_dir)

    samples, sha, gap = sample_deflection(args.deflection)
    doc = {
        "conventions": {**conv["common"], **conv["deflection"],
                        "upstream_commit": args.upstream_commit, "table_sha256": sha,
                        "reference_two_method_max_rel_gap": sci(gap),
                        "agreement": {
                            "deflection_all": summarise(samples, "deflection"),
                            "deflection_abs_ge_0.1rad": summarise([x for x in samples if mp.mpf(x["deflection"]["reference"]) >= mp.mpf("0.1")], "deflection"),
                            "time": summarise(samples, "time"),
                        }},
        "samples": samples,
    }
    (out_dir / "deflection_samples.json").write_text(json.dumps(doc, indent=1, ensure_ascii=False) + "\n")

    samples, sha, gap = sample_inverse_radius(args.inverse_radius)
    doc = {
        "conventions": {**conv["common"], **conv["inverse_radius"],
                        "upstream_commit": args.upstream_commit, "table_sha256": sha,
                        "reference_two_method_max_rel_gap": sci(gap),
                        "agreement": {"inverse_radius": summarise(samples, "inverse_radius"),
                                      "time": summarise(samples, "time")}},
        "samples": samples,
    }
    (out_dir / "inverse_radius_samples.json").write_text(json.dumps(doc, indent=1, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
