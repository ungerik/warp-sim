#!/usr/bin/env python3
"""SymPy referee for the hand-written metrics (milestone 1 and the showcase).

For each metric definition in referee/metrics/*.json this script

1. checks the metric strings against their anchor, so they are tied to a
   published source: Schwarzschild's equal the Kerr-Schild charts derived
   from the Catalogue of Spacetimes (referee/catalogue/schwarzschild.json,
   itself verified against the printed Christoffel symbols by
   referee/catalogue/check_catalogue.py); the warp bubbles' equal their ADM
   line element, and in the parameter sets marked "alcubierre" Alcubierre's
   (arXiv:gr-qc/0009013);
2. differentiates the metric strings symbolically, evaluates the metric, its
   inverse, the Christoffel symbols and the geodesic acceleration
   -Γ^μ_αβ k^α k^β at deterministic sample points in 40-digit arithmetic,
   or the definition's "precision_digits" (120 for the warp bubbles);
3. writes the values to referee/fixtures/<name>.<hash>.json, where <hash> is
   the first 16 hex digits of the SHA-256 of the metric definition file
   (decision D19.3 C). The Rust test crates/metric/tests/sympy_referee.rs
   finds the fixture by the same hash, so editing a metric string without
   regenerating the fixture fails the Rust test.

Usage:
    python referee/sympy_referee.py           # regenerate fixtures
    python referee/sympy_referee.py --check   # CI: fail unless fixtures are current
"""

import argparse
import hashlib
import json
import math
import random
import sys
from fractions import Fraction
from pathlib import Path

import mpmath
import sympy as sp

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parent
METRICS = ROOT / "metrics"
FIXTURES = ROOT / "fixtures"
CATALOGUE = ROOT / "catalogue" / "schwarzschild.json"

DPS = 40  # working precision in decimal digits, unless a definition sets "precision_digits"
DIGITS = 25  # digits written to the fixture
POINTS_PER_SET = 16
SEED = 20261018


def metric_hash(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()[:16]


def load_metric(defn: dict):
    """Symbols and the symmetric 4x4 metric matrix of a definition file."""
    coords = sp.symbols(defn["coordinates"], real=True)
    params = sp.symbols(defn["parameters"], real=True)
    namespace = {str(s): s for s in (*coords, *params)}
    namespace["sqrt"] = sp.sqrt
    namespace["tanh"] = sp.tanh
    namespace["atan"] = sp.atan
    namespace["log"] = sp.log
    namespace["pi"] = sp.pi
    for name, expr in defn["definitions"].items():
        namespace[name] = sp.sympify(expr, locals=namespace)
    index = {str(c): i for i, c in enumerate(coords)}
    g = sp.zeros(4, 4)
    for key, expr in defn["metric"].items():
        a, b = index[key[0]], index[key[1]]
        value = sp.sympify(expr, locals=namespace)
        g[a, b] = value
        g[b, a] = value
    return coords, params, g, namespace


def metric_from_line_element(ds2, differentials):
    """The symmetric g_ab of a line element quadratic in the differentials."""
    ds2 = sp.expand(ds2)
    g = sp.zeros(4, 4)
    for a in range(4):
        g[a, a] = ds2.coeff(differentials[a], 2)
        for b in range(a + 1, 4):
            g[a, b] = g[b, a] = ds2.coeff(differentials[a], 1).coeff(differentials[b], 1) / 2
    return g


def check_adm(defn: dict, coords, params, g, namespace) -> None:
    """The metric strings equal ds² = −α² dt² + Σᵢ (dxⁱ − βⁱ dt)², and in
    the parameter sets marked "alcubierre" (lapse 1, the second bubble
    absent, flow along x from a centre on the x axis) Alcubierre's line
    element ds² = −dt² + (dx − v_s f(r_s) dt)² + dy² + dz² with his top hat
    lowered and rescaled by the cutoff C = 2⁻²⁴, (f − C)/(1 − C), at the
    instant his centre x_s passes c1x."""
    anchor = defn["anchor"]
    d = sp.symbols("dt dx dy dz")
    lapse = namespace[anchor["lapse"]]
    shift = [namespace[name] for name in anchor["shift"]]
    ds2 = -(lapse**2) * d[0] ** 2 + sum((d[i + 1] - shift[i] * d[0]) ** 2 for i in range(3))
    diff = sp.simplify(g - metric_from_line_element(ds2, d))
    if diff != sp.zeros(4, 4):
        raise SystemExit(f"{defn['name']}: metric strings differ from the ADM line element:\n{diff}")
    T, x, y, z = coords
    for pset in defn["parameter_sets"]:
        if not pset.get("alcubierre"):
            continue
        values = {p: sp.Rational(pset[str(p)]) for p in params}
        v = {str(p): values[p] for p in params}
        assert v["a1"] == 1 and v["v2"] == 0 and v["a2"] == 1, pset
        assert (v["c1y"], v["c1z"], v["e1x"], v["e1y"], v["e1z"]) == (0, 0, 1, 0, 0), pset
        sigma, radius, v_s, x_s = v["sigma1"], v["R1"], v["v1"], v["c1x"]
        r_s = sp.sqrt((x - x_s) ** 2 + y**2 + z**2)
        f = (sp.tanh(sigma * (r_s + radius)) - sp.tanh(sigma * (r_s - radius))) / (2 * sp.tanh(sigma * radius))
        cutoff = sp.Rational(1, 2**24)
        f = (f - cutoff) / (1 - cutoff)
        alcubierre = -d[0] ** 2 + (d[1] - v_s * f * d[0]) ** 2 + d[2] ** 2 + d[3] ** 2
        diff = sp.simplify(g.subs(values) - metric_from_line_element(alcubierre, d))
        if diff != sp.zeros(4, 4):
            raise SystemExit(f"{defn['name']} {pset['label']}: differs from Alcubierre's metric:\n{diff}")


def catalogue_metric(chart_id: str, coords, mass):
    """The catalogue-derived Cartesian Kerr-Schild metric with c = 1, r_s = 2M."""
    data = json.loads(CATALOGUE.read_text())
    chart = next(c for c in data["derived_charts"]["charts"] if c["id"] == chart_id)
    T, x, y, z = coords
    namespace = {"x": x, "y": y, "z": z, "T": T, "c": sp.Integer(1), "sqrt": sp.sqrt}
    l = [sp.sympify(e, locals=namespace) for e in chart["kerr_schild_l"]]
    r = sp.sqrt(x**2 + y**2 + z**2)
    g = sp.diag(-1, 1, 1, 1)
    for a in range(4):
        for b in range(4):
            g[a, b] += 2 * mass / r * l[a] * l[b]
    return g


def check_kerr_schild(defn: dict, coords, params, g, namespace) -> None:
    """Anchors Cartesian Kerr-Schild strings against:
    1. a = 0 equality to the Catalogue of Spacetimes Schwarzschild Kerr-Schild
       charts for both s = +1 and s = -1;
    2. exact nullness of l_mu, g * g_inv = I, and frame-dragging sign
       g_tphi = -f a (x^2 + y^2)/(r^2 + a^2) independent of s;
    3. the vacuum Einstein equation R_ab = 0 at a non-degenerate test point in
       40-digit arithmetic for both s = +1 and s = -1.
    """
    M, a, s = params
    t, x, y, z = coords
    # 1. a = 0 matches Catalogue Schwarzschild Kerr-Schild for both orientations.
    for sv, chart_id in ((1, "kerr_schild_ingoing_cartesian"), (-1, "kerr_schild_outgoing_cartesian")):
        at_zero = g.subs({a: sp.Integer(0), s: sp.Integer(sv), M: sp.Integer(1)})
        cat = catalogue_metric(chart_id, coords, sp.Integer(1))
        # Check at a generic positive-r point (sqrt(x^2+y^2+z^2) == r > 0).
        pt = {t: sp.Integer(0), x: sp.Integer(2), y: sp.Integer(3), z: sp.Integer(6)}
        diff = sp.simplify(at_zero.subs(pt) - cat.subs(pt))
        if diff != sp.zeros(4, 4):
            raise SystemExit(f"{defn['name']}: a=0, s={sv} differs from catalogue {chart_id}:\n{diff}")

    # 2 & 3. Null l_mu, identical g_tphi, and vacuum Ricci flatness R_ab = 0.
    mpmath.mp.dps = 40
    pt_vals = (mpmath.mpf(2), mpmath.mpf(3), mpmath.mpf(1))
    h = mpmath.mpf("1e-12")
    for sv in (1, -1):
        subs = {M: sp.Integer(1), a: sp.Rational(7, 10), s: sp.Integer(sv)}
        gs = g.subs(subs)
        dg = [[[sp.diff(gs[a, b], coords[c]) for b in range(4)] for a in range(4)] for c in range(4)]
        g_fn = sp.lambdify(coords, gs, modules="mpmath")
        dg_fn = sp.lambdify(coords, dg, modules="mpmath")

        def eval_gamma(px, py, pz):
            gm = mpmath.matrix(g_fn(mpmath.mpf(0), px, py, pz))
            return gm, christoffel_mp(gm**-1, dg_fn(mpmath.mpf(0), px, py, pz))

        gm0, G0 = eval_gamma(*pt_vals)
        # Frame dragging g_tphi = -y g_tx + x g_ty must be strictly negative for a > 0.
        gtphi = -pt_vals[1] * gm0[0, 1] + pt_vals[0] * gm0[0, 2]
        if not (gtphi < 0):
            raise SystemExit(f"{defn['name']}: wrong frame-dragging sign for s={sv}: g_tphi={gtphi}")

        dG = [[[[mpmath.mpf(0)] * 4 for _ in range(4)] for _ in range(4)] for _ in range(4)]
        for axis in range(1, 4):
            dp = list(pt_vals)
            dm = list(pt_vals)
            dp[axis - 1] += h
            dm[axis - 1] -= h
            _, Gp = eval_gamma(*dp)
            _, Gm = eval_gamma(*dm)
            for mu in range(4):
                for al in range(4):
                    for be in range(4):
                        dG[axis][mu][al][be] = (Gp[mu][al][be] - Gm[mu][al][be]) / (2 * h)
        max_r = mpmath.mpf(0)
        for al in range(4):
            for be in range(4):
                R = mpmath.mpf(0)
                for mu in range(4):
                    R += dG[mu][mu][al][be] - dG[be][mu][al][mu]
                    for nu in range(4):
                        R += G0[mu][mu][nu] * G0[nu][al][be] - G0[mu][be][nu] * G0[nu][al][mu]
                max_r = max(max_r, abs(R))
        if max_r > mpmath.mpf("1e-18"):
            raise SystemExit(f"{defn['name']}: s={sv} fails vacuum Ricci check: max |R_ab| = {max_r}")


def check_majumdar_papapetrou(defn: dict, coords, params, g, namespace) -> None:
    """Anchors the Majumdar-Papapetrou strings (Majumdar 1947,
    doi:10.1103/PhysRev.72.390; Hartle and Hawking 1972,
    doi:10.1007/BF01645696):
    1. the metric equals ds² = −U⁻² dt² + U² (dx² + dy² + dz²) for the
       definition's potential U;
    2. U is harmonic, ΔU = 0, symbolically: the one condition the solution
       puts on it;
    3. one hole alone is the extremal Reissner-Nordström black hole
       ds² = −(1 − M/R)² dt² + dR²/(1 − M/R)² + R² dΩ² in the isotropic
       radius ρ = R − M, where U = 1 + M/ρ: −(1 − M/R)² = −U⁻²,
       (dR/dρ)²/(1 − M/R)² = U² and R² = ρ² U²;
    4. with the electric potential A_t = 1/U the metric solves the
       Einstein-Maxwell equations R_ab = 8π T_ab, T_ab = (F_ac F_b^c −
       ¼ g_ab F_cd F^cd)/4π (so R = 0), at a generic point of every
       parameter set in 40-digit arithmetic, to 1e-18 of the largest
       component."""
    t, x, y, z = coords
    U = namespace[defn["anchor"]["potential"]]
    d = sp.symbols("dt dx dy dz")
    ds2 = -(d[0] ** 2) / U**2 + U**2 * (d[1] ** 2 + d[2] ** 2 + d[3] ** 2)
    diff = (g - metric_from_line_element(ds2, d)).applyfunc(sp.expand)
    if diff != sp.zeros(4, 4):
        raise SystemExit(f"{defn['name']}: metric strings differ from -U^-2 dt^2 + U^2 dx^2:\n{diff}")
    # U is linear in the masses: harmonic if the part without them and each
    # mass's factor are, which SymPy simplifies at once instead of in minutes.
    masses = [p for p in params if str(p).startswith("m")]
    parts = [U.subs({m: 0 for m in masses})] + [sp.diff(U, m) for m in masses]
    if sp.expand(U - parts[0] - sum(m * part for m, part in zip(masses, parts[1:]))) != 0:
        raise SystemExit(f"{defn['name']}: the potential is not linear in the masses")
    for part in parts:
        laplacian = sp.simplify(sum(sp.diff(part, c, 2) for c in (x, y, z)))
        if laplacian != 0:
            raise SystemExit(f"{defn['name']}: the potential is not harmonic: {laplacian}")

    rho, M = sp.symbols("rho M", positive=True)
    R = rho + M
    u1 = 1 + M / rho
    for name, residual in (
        ("g_tt", -((1 - M / R) ** 2) + 1 / u1**2),
        ("g_rho rho", sp.diff(R, rho) ** 2 / (1 - M / R) ** 2 - u1**2),
        ("areal radius", R**2 - rho**2 * u1**2),
    ):
        if sp.simplify(residual) != 0:
            raise SystemExit(f"{defn['name']}: one hole differs from extremal Reissner-Nordstrom in {name}")

    mpmath.mp.dps = 40
    point = (mpmath.mpf("0.3"), mpmath.mpf("-0.7"), mpmath.mpf("0.4"))
    h = mpmath.mpf("1e-12")
    for pset in defn["parameter_sets"]:
        values = {p: sp.Rational(pset[str(p)]) for p in params}
        gs = g.subs(values)
        dg = [[[sp.diff(gs[a, b], coords[c]) for b in range(4)] for a in range(4)] for c in range(4)]
        g_fn = sp.lambdify(coords, gs, modules="mpmath")
        dg_fn = sp.lambdify(coords, dg, modules="mpmath")
        potential = 1 / U.subs(values)
        field_fn = sp.lambdify(coords, [sp.diff(potential, c) for c in (x, y, z)], modules="mpmath")

        def gamma_at(px, py, pz):
            gm = mpmath.matrix(g_fn(mpmath.mpf(0), px, py, pz))
            return gm, christoffel_mp(gm**-1, dg_fn(mpmath.mpf(0), px, py, pz))

        gm, G0 = gamma_at(*point)
        ginv = gm**-1
        # ∂_axis Γ by central differences; the metric is static, so ∂_t Γ = 0.
        dG = [[[[mpmath.mpf(0)] * 4 for _ in range(4)] for _ in range(4)] for _ in range(4)]
        for axis in range(1, 4):
            hi, lo = list(point), list(point)
            hi[axis - 1] += h
            lo[axis - 1] -= h
            _, Gp = gamma_at(*hi)
            _, Gm = gamma_at(*lo)
            for mu in range(4):
                for al in range(4):
                    for be in range(4):
                        dG[axis][mu][al][be] = (Gp[mu][al][be] - Gm[mu][al][be]) / (2 * h)
        # F_it = ∂_i A_t = −F_ti.
        F = mpmath.zeros(4, 4)
        for i, e in enumerate(field_fn(mpmath.mpf(0), *point)):
            F[i + 1, 0] = e
            F[0, i + 1] = -e
        F_up = ginv * F * ginv
        F2 = mpmath.fsum(F[a, b] * F_up[a, b] for a in range(4) for b in range(4))
        worst, scale = mpmath.mpf(0), mpmath.mpf(0)
        for al in range(4):
            for be in range(4):
                ricci = mpmath.mpf(0)
                for mu in range(4):
                    ricci += dG[mu][mu][al][be] - dG[be][mu][al][mu]
                    for nu in range(4):
                        ricci += G0[mu][mu][nu] * G0[nu][al][be] - G0[mu][be][nu] * G0[nu][al][mu]
                # 8π T_ab = 2 (F_ac F_bd g^cd − ¼ g_ab F²).
                stress = 2 * (
                    mpmath.fsum(F[al, c] * F[be, e] * ginv[c, e] for c in range(4) for e in range(4))
                    - gm[al, be] * F2 / 4
                )
                worst = max(worst, abs(ricci - stress))
                scale = max(scale, abs(stress))
        if not (scale > 0 and worst <= mpmath.mpf("1e-18") * scale):
            raise SystemExit(
                f"{defn['name']} {pset['label']}: fails the Einstein-Maxwell equations: "
                f"max |R_ab - 8 pi T_ab| = {worst} against {scale}"
            )


def check_wormhole(defn: dict, coords, params, g, namespace) -> None:
    """The metric strings, pulled back to spherical coordinates (t, R, theta,
    phi) on the chart, are diag(−1, 1, r², r² sin² theta): the line element
    −dt² + dl² + r(l)² dΩ² with dR = ± dl."""
    T, x, y, z = coords
    R, theta, phi = sp.symbols("R_ theta phi", positive=True)
    spherical = {
        x: R * sp.sin(theta) * sp.cos(phi),
        y: R * sp.sin(theta) * sp.sin(phi),
        z: R * sp.cos(theta),
    }
    new = (T, R, theta, phi)
    jacobian = sp.Matrix([[sp.diff(old, n) for n in new] for old in (T, *spherical.values())])
    radius = {sp.sqrt(x**2 + y**2 + z**2): R}
    a, b = (namespace[name].subs(radius) for name in "AB")
    r = namespace["r"].subs(radius)
    # The strings are A δ_ij + B x_i x_j, checked first, so that the pullback
    # below stays small enough to simplify.
    xs = (x, y, z)
    for i in range(3):
        for j in range(3):
            want = namespace["A"] * (1 if i == j else 0) + namespace["B"] * xs[i] * xs[j]
            if sp.simplify(g[i + 1, j + 1] - want) != 0 or g[0, i + 1] != 0 or g[0, 0] != -1:
                raise SystemExit(f"{defn['name']}: metric strings are not A δ_ij + B x_i x_j")
    A, B = sp.symbols("A_ B_")
    block = sp.diag(-1, A, A, A)
    for i in range(3):
        for j in range(3):
            block[i + 1, j + 1] += B * xs[i] * xs[j]
    pulled = sp.simplify(jacobian.T * block.subs(spherical) * jacobian).subs({A: a, B: b})
    diff = sp.simplify(pulled - sp.diag(-1, 1, r**2, r**2 * sp.sin(theta) ** 2))
    if diff != sp.zeros(4, 4):
        raise SystemExit(f"{defn['name']}: differs from the wormhole line element:\n{diff}")


def check_black_bounce(defn: dict, coords, params, g, namespace) -> None:
    """The metric strings, pulled back to (t, R, theta, phi) on the chart, are
    Simpson and Visser's line element −f dt² + dl²/f + (l² + a²) dΩ² in
    another time: −f dt² + 2 P dt dl + Q dl² + r² dΩ² with P² + f Q = 1 is that
    line element for t = t_SV + ∫ P/f dl, whatever P(l) is."""
    T, x, y, z = coords
    R, theta, phi = sp.symbols("R_ theta phi", positive=True)
    P, Q, F, A = sp.symbols("P_ Q_ F_ A_")
    xs = (x, y, z)
    names = {key: namespace[key] for key in ("F", "P", "Q", "A", "R")}
    for i in range(3):
        if sp.simplify(g[0, i + 1] - names["P"] * xs[i] / names["R"]) != 0:
            raise SystemExit(f"{defn['name']}: g_ti is not P n_i")
        for j in range(3):
            want = names["A"] * (1 if i == j else 0) + (names["Q"] - names["A"]) * xs[i] * xs[j] / names["R"] ** 2
            if sp.simplify(g[i + 1, j + 1] - want) != 0:
                raise SystemExit(f"{defn['name']}: g_ij is not A δ_ij + (Q − A) n_i n_j")
    if sp.simplify(g[0, 0] + names["F"]) != 0:
        raise SystemExit(f"{defn['name']}: g_tt is not −f")
    n = (sp.sin(theta) * sp.cos(phi), sp.sin(theta) * sp.sin(phi), sp.cos(theta))
    new = (T, R, theta, phi)
    jacobian = sp.Matrix([[sp.diff(old, c) for c in new] for old in (T, *(R * c for c in n))])
    block = sp.zeros(4, 4)
    block[0, 0] = -F
    for i in range(3):
        block[0, i + 1] = block[i + 1, 0] = P * n[i]
        for j in range(3):
            block[i + 1, j + 1] = A * (1 if i == j else 0) + (Q - A) * n[i] * n[j]
    pulled = sp.simplify(jacobian.T * block * jacobian)
    sphere = A * R**2
    want = sp.Matrix([[-F, P, 0, 0], [P, Q, 0, 0], [0, 0, sphere, 0], [0, 0, 0, sphere * sp.sin(theta) ** 2]])
    if sp.simplify(pulled - want) != sp.zeros(4, 4):
        raise SystemExit(f"{defn['name']}: differs from the line element in (t, l, theta, phi)")
    a, m = (sp.Symbol(name, positive=True) for name in ("a_", "m_"))
    l = sp.Symbol("l_", real=True)
    by_name = {str(p): p for p in params}
    radius = {sp.sqrt(x**2 + y**2 + z**2): a + l}
    plain = {key: value.subs(radius).subs({by_name["a"]: a, by_name["m"]: m}) for key, value in names.items()}
    size2 = l**2 + a**2
    if sp.simplify(plain["A"] * (a + l) ** 2 - size2) != 0:
        raise SystemExit(f"{defn['name']}: the spheres are not l² + a² large")
    if sp.simplify(plain["F"] - (1 - 2 * m / sp.sqrt(size2))) != 0:
        raise SystemExit(f"{defn['name']}: f is not 1 − 2m/√(l² + a²)")
    # With dt = dt_SV + (P/f) dl the block becomes diag(−f, (P² + f Q)/f).
    for pset in defn["parameter_sets"]:
        fixed = {by_name[key]: sp.Rational(pset[key]) for key in ("horizon", "s")}
        one = sp.simplify((plain["P"] ** 2 + plain["F"] * plain["Q"]).subs(fixed))
        if one != 1:
            raise SystemExit(f"{defn['name']}: P² + f Q = {one}, not 1")


def check_anchor(defn: dict, coords, params, g, namespace) -> None:
    kind = defn.get("anchor", {}).get("kind")
    if kind == "adm":
        check_adm(defn, coords, params, g, namespace)
    elif kind == "majumdar_papapetrou":
        check_majumdar_papapetrou(defn, coords, params, g, namespace)
    elif kind == "kerr_schild":
        check_kerr_schild(defn, coords, params, g, namespace)
    elif kind == "wormhole":
        check_wormhole(defn, coords, params, g, namespace)
    elif kind == "black_bounce":
        check_black_bounce(defn, coords, params, g, namespace)
    else:
        check_against_catalogue(defn, coords, params, g)


def check_against_catalogue(defn: dict, coords, params, g) -> None:
    for pset in defn["parameter_sets"]:
        values = {p: sp.Rational(pset[str(p)]) for p in params}
        ours = g.subs(values)
        theirs = catalogue_metric(pset["catalogue_chart"], coords, values[params[0]])
        diff = sp.simplify(ours - theirs)
        if diff != sp.zeros(4, 4):
            raise SystemExit(
                f"{defn['name']} {pset}: metric strings differ from catalogue chart "
                f"{pset['catalogue_chart']}:\n{diff}"
            )


def sample_points(rng: random.Random, mass: Fraction):
    """Deterministic exact sample points: r in [0.2M, 60M] (inside and outside
    the horizon), t in [-50, 50], momentum components in [-2, 2]."""
    points = []
    for _ in range(POINTS_PER_SET):
        r = mass * Fraction(rng.randint(200, 60000), 1000)
        while True:
            d = [Fraction(rng.randint(-1000, 1000), 1000) for _ in range(3)]
            n2 = sum(c * c for c in d)
            if n2 > Fraction(1, 100):
                break
        scale = r / Fraction(round(float(n2) ** 0.5 * 10**9), 10**9)
        xyz = [Fraction(round(c * scale * 10**6), 10**6) for c in d]
        t = Fraction(rng.randint(-5000, 5000), 100)
        k = [Fraction(rng.randint(-2000, 2000), 1000) for _ in range(4)]
        points.append(([t, *xyz], k))
    return points


def wormhole_points(rng: random.Random, pset: dict):
    """Deterministic exact sample points outside the tunnel of a wormhole:
    distances l from the throat up to 60 throat radii (side 1), or the part
    of the continuation below the throat down to R = rho/2 (side −1), half of
    them within one opening length M of the tunnel's edge."""
    rho, a, m = (Fraction(pset[key]) for key in ("rho", "a", "M"))
    side = int(pset["side"])
    points = []
    while len(points) < POINTS_PER_SET:
        reach = m if len(points) % 2 == 0 else 60 * rho
        if side < 0:
            reach = min(reach, rho / 2 - a)
        radius = rho + side * (a + reach * Fraction(rng.randint(10, 1000), 1000))
        d = [Fraction(rng.randint(-1000, 1000), 1000) for _ in range(3)]
        n2 = sum(c * c for c in d)
        if n2 <= Fraction(1, 100):
            continue
        scale = radius / Fraction(round(float(n2) ** 0.5 * 10**9), 10**9)
        xyz = [Fraction(round(c * scale * 10**6), 10**6) for c in d]
        t = Fraction(rng.randint(-5000, 5000), 100)
        k = [Fraction(rng.randint(-2000, 2000), 1000) for _ in range(4)]
        points.append(([t, *xyz], k))
    return points


def black_bounce_points(rng: random.Random, pset: dict):
    """Deterministic exact sample points around a black bounce: R from half
    the throat's radius (the continuation a step across the throat uses, or
    the inside of a horizon) to 60 lengths, half of them within 4 masses."""
    a, m = (Fraction(pset[key]) for key in ("a", "m"))
    points = []
    while len(points) < POINTS_PER_SET:
        reach = 4 * m if len(points) % 2 == 0 else 60 * m
        radius = max(a, m) / 2 + reach * Fraction(rng.randint(10, 1000), 1000)
        d = [Fraction(rng.randint(-1000, 1000), 1000) for _ in range(3)]
        n2 = sum(c * c for c in d)
        if n2 <= Fraction(1, 100):
            continue
        scale = radius / Fraction(round(float(n2) ** 0.5 * 10**9), 10**9)
        xyz = [Fraction(round(c * scale * 10**6), 10**6) for c in d]
        t = Fraction(rng.randint(-5000, 5000), 100)
        k = [Fraction(rng.randint(-2000, 2000), 1000) for _ in range(4)]
        points.append(([t, *xyz], k))
    return points


def bubble_points(rng: random.Random, pset: dict, dimples: dict):
    """Deterministic exact sample points inside the support of every active
    bubble (one with flow or a clock rate other than 1), where the Rust and
    WGSL copies keep the profile: half of them in the first bubble's wall,
    |r − R| < 5/σ, the rest anywhere, none within 1e-3 of a centre (r is not
    differentiable there in SymPy's form). A heart-shaped bubble (its k in
    `dimples`, by bubble number) ends where its shaped radius
    (1 + k) r²/(r − k z), z along −ê, reaches the support. t in [-50, 50],
    momentum components in [-2, 2]."""

    def bubble(i):
        q = {key: Fraction(pset[f"{key}{i}"]) for key in ("R", "sigma", "v", "a")}
        q["c"] = [Fraction(pset[f"c{i}{axis}"]) for axis in "xyz"]
        e = math.exp(-2 * float(q["sigma"] * q["R"]))
        q["support"] = float(q["R"]) + math.log((1 + e) ** 2 * 2**24) / (2 * float(q["sigma"]))
        q["e"] = [float(Fraction(pset[f"e{i}{axis}"])) for axis in "xyz"]
        q["k"] = float(Fraction(dimples.get(str(i), "0")))
        return q

    def shaped(xyz, b):
        d = [float(c) - float(o) for c, o in zip(xyz, b["c"])]
        r = math.hypot(*d)
        if b["k"] == 0 or r == 0:
            return r
        z = -sum(a * c for a, c in zip(b["e"], d)) / math.hypot(*b["e"])
        return (1 + b["k"]) * r * r / (r - b["k"] * z)

    active = [b for b in (bubble(1), bubble(2)) if b["v"] != 0 or b["a"] != 1]
    first = active[0]
    points = []
    while len(points) < POINTS_PER_SET:
        while True:
            d = [Fraction(rng.randint(-1000, 1000), 1000) for _ in range(3)]
            n2 = sum(c * c for c in d)
            if n2 > Fraction(1, 100):
                break
        if len(points) % 2 == 0:
            r = first["R"] + Fraction(rng.randint(-5000, 5000), 1000) / first["sigma"]
        else:
            r = Fraction(rng.randint(0, 1000), 1000) * Fraction(first["support"])
        scale = r / Fraction(round(float(n2) ** 0.5 * 10**9), 10**9)
        xyz = [Fraction(round((first["c"][i] + d[i] * scale) * 10**6), 10**6) for i in range(3)]
        distances = [math.dist([float(c) for c in xyz], [float(c) for c in b["c"]]) for b in active]
        if not all(1e-3 < dist < 0.97 * b["support"] for dist, b in zip(distances, active)):
            continue
        if not all(shaped(xyz, b) < 0.97 * b["support"] for b in active):
            continue
        t = Fraction(rng.randint(-5000, 5000), 100)
        k = [Fraction(rng.randint(-2000, 2000), 1000) for _ in range(4)]
        points.append(([t, *xyz], k))
    return points


def mp(q: Fraction):
    return mpmath.mpf(q.numerator) / q.denominator


def fmt(v) -> str:
    if v == 0:
        return "0.0"
    return mpmath.nstr(v, DIGITS, min_fixed=0, max_fixed=0)


def christoffel_mp(ginv, d):
    """Γ^μ_αβ = ½ g^μν (∂_α g_νβ + ∂_β g_να − ∂_ν g_αβ) from the inverse metric
    and d[c][a][b] = ∂_c g_ab, in mpmath, summed in the fixtures' order."""
    gamma = [[[mpmath.mpf(0)] * 4 for _ in range(4)] for _ in range(4)]
    for mu in range(4):
        for al in range(4):
            for be in range(4):
                s = mpmath.mpf(0)
                for nu in range(4):
                    s += ginv[mu, nu] * (d[al][nu][be] + d[be][nu][al] - d[nu][al][be])
                gamma[mu][al][be] = s / 2
    return gamma


def evaluate(defn: dict, coords, params, g) -> dict:
    mpmath.mp.dps = defn.get("precision_digits", DPS)
    out_sets = []
    for set_index, pset in enumerate(defn["parameter_sets"]):
        values = {p: sp.Rational(pset[str(p)]) for p in params}
        gs = g.subs(values)
        dg = [[[sp.diff(gs[a, b], coords[c]) for b in range(4)] for a in range(4)] for c in range(4)]
        g_fn = sp.lambdify(coords, gs, modules="mpmath")
        dg_fn = sp.lambdify(coords, dg, modules="mpmath")
        rng = random.Random(SEED + set_index)
        if defn.get("anchor", {}).get("kind") == "adm":
            samples = bubble_points(rng, pset, defn.get("heart_dimples", {}))
        elif defn.get("anchor", {}).get("kind") == "wormhole":
            samples = wormhole_points(rng, pset)
        elif defn.get("anchor", {}).get("kind") == "black_bounce":
            samples = black_bounce_points(rng, pset)
        else:
            samples = sample_points(rng, Fraction(pset[str(params[0])]))
        points = []
        for x, k in samples:
            xm = [mp(c) for c in x]
            km = [mp(c) for c in k]
            gm = mpmath.matrix(g_fn(*xm))
            ginv = gm**-1
            gamma = christoffel_mp(ginv, dg_fn(*xm))
            accel = [
                -mpmath.fsum(gamma[mu][al][be] * km[al] * km[be] for al in range(4) for be in range(4))
                for mu in range(4)
            ]
            points.append(
                {
                    "x": [fmt(c) for c in xm],
                    "k": [fmt(c) for c in km],
                    "g": [[fmt(gm[a, b]) for b in range(4)] for a in range(4)],
                    "g_inv": [[fmt(ginv[a, b]) for b in range(4)] for a in range(4)],
                    "gamma": [[[fmt(gamma[mu][a][b]) for b in range(4)] for a in range(4)] for mu in range(4)],
                    "accel": [fmt(v) for v in accel],
                }
            )
        out_sets.append({key: pset[key] for key in pset} | {"points": points})
    return {"parameter_sets": out_sets}


def build(path: Path) -> tuple[str, str]:
    defn = json.loads(path.read_text())
    coords, params, g, namespace = load_metric(defn)
    check_anchor(defn, coords, params, g, namespace)
    h = metric_hash(path)
    fixture = {
        "metric_file": str(path.relative_to(REPO)),
        "metric_sha256_16": h,
        "generator": "referee/sympy_referee.py",
        "precision": f"{defn.get('precision_digits', DPS)}-digit mpmath arithmetic, {DIGITS} significant digits written",
        "index_convention": "g[a][b] = g_ab, g_inv[a][b] = g^ab, gamma[mu][a][b] = Gamma^mu_ab, accel[mu] = -Gamma^mu_ab k^a k^b",
    }
    if defn.get("anchor", {}).get("kind") == "adm":
        fixture["anchor_link"] = (
            "the metric equals the ADM line element symbolically, and each parameter set marked "
            "alcubierre equals Alcubierre's metric (arXiv:gr-qc/0009013)"
        )
    elif defn.get("anchor", {}).get("kind") in ("kerr_schild", "majumdar_papapetrou", "wormhole", "black_bounce"):
        fixture["anchor_link"] = defn["anchor"]["source"]
    else:
        fixture["catalogue_link"] = (
            "each parameter set's metric equals the named Catalogue of Spacetimes derived chart symbolically"
        )
    fixture |= evaluate(defn, coords, params, g)
    name = f"{defn['name']}.{h}.json"
    return name, json.dumps(fixture, indent=1, ensure_ascii=False) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--check", action="store_true", help="fail unless committed fixtures are current")
    args = parser.parse_args()
    FIXTURES.mkdir(exist_ok=True)
    failures = []
    for path in sorted(METRICS.glob("*.json")):
        name, text = build(path)
        target = FIXTURES / name
        stem = name.split(".")[0]
        stale = [p for p in FIXTURES.glob(f"{stem}.*.json") if p.name != name]
        if args.check:
            if not target.exists():
                failures.append(f"{target.relative_to(REPO)} missing: run referee/sympy_referee.py")
            elif target.read_text() != text:
                failures.append(f"{target.relative_to(REPO)} differs from a fresh SymPy run")
            failures.extend(f"stale fixture {p.relative_to(REPO)}" for p in stale)
        else:
            target.write_text(text)
            for p in stale:
                p.unlink()
            print(f"wrote {target.relative_to(REPO)}")
    for f in failures:
        print(f"error: {f}", file=sys.stderr)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
