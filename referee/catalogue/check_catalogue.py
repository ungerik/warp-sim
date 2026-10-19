#!/usr/bin/env python3
"""Check the Catalogue of Spacetimes transcription in schwarzschild.json with SymPy.

Run:  python referee/catalogue/check_catalogue.py      (needs only sympy)

1. For every transcribed chart: the line element equals sum g_{mu nu} dx^mu dx^nu of the
   transcribed metric components, and the Christoffel symbols recomputed from that metric equal
   the transcribed ones symbolically; every symbol the catalogue does not list must vanish.
   An entry with an "erratum" is checked in its corrected form, and the printed form must fail.
2. For every derived chart (Kerr-Schild time forms, not printed in the catalogue): the stated
   metric equals the pullback of the catalogue metric under the stated coordinate map, and the
   catalogue's Christoffel symbols, transformed to the new chart, equal those computed directly
   from the new metric. Spherical charts are checked symbolically; Cartesian charts are checked
   exactly (rational arithmetic, c and r_s symbolic) at points with integer radius.

Exits with status 1 on any mismatch.
"""

import json
import sys
from pathlib import Path

import sympy as sp

HERE = Path(__file__).resolve().parent
C, RS = sp.symbols("c r_s", positive=True)
# Integer (x, y, z) with integer r = |(x, y, z)|, all coordinates nonzero so no chart degenerates.
CARTESIAN_POINTS = [(1, 2, 2), (2, 3, 6), (4, 4, 7), (6, 2, 9), (2, 6, 3)]

failures = []


def fail(msg):
    failures.append(msg)
    print("  FAIL " + msg)


def is_zero(expr):
    expr = sp.simplify(expr)
    if expr == 0:
        return True
    # simplify can leave trig/radical forms it cannot cancel; .equals tests numerically too.
    return bool(expr.equals(0))


def coord_symbols(names):
    return [sp.Symbol(n, real=True) for n in names]


def namespace(names):
    ns = {n: s for n, s in zip(names, coord_symbols(names))}
    ns.update({"c": C, "r_s": RS})
    ns.update({"d" + n: sp.Symbol("d" + n) for n in names})
    return ns


def parse(expr, ns):
    return sp.sympify(expr, locals=ns)


def metric_from_components(components, names, ns):
    g = sp.zeros(4, 4)
    index = {n: i for i, n in enumerate(names)}
    for key, expr in components.items():
        a, b = (index[k.strip()] for k in key.split(","))
        g[a, b] = g[b, a] = parse(expr, ns)
    return g


def metric_from_line_element(line, names, ns):
    ds2 = sp.expand(parse(line, ns))
    d = [ns["d" + n] for n in names]
    # The second derivative is 2 g_aa on the diagonal and g_ab + g_ba = 2 g_ab off it.
    return sp.Matrix(4, 4, lambda a, b: sp.diff(ds2, d[a], d[b]) / 2)


def christoffel(g, X, at=None):
    """Gamma[a][b][c] = 1/2 g^{ad} (d_c g_db + d_b g_dc - d_d g_bc), optionally evaluated at a point."""
    dg = [[[sp.diff(g[i, j], X[k]) for k in range(4)] for j in range(4)] for i in range(4)]
    gm = g
    if at is not None:
        dg = [[[e.subs(at) for e in row] for row in mat] for mat in dg]
        gm = g.subs(at)
    gi = gm.inv()
    G = [[[0] * 4 for _ in range(4)] for _ in range(4)]
    for a in range(4):
        for b in range(4):
            for c in range(b, 4):
                val = sum(gi[a, d] * (dg[d][b][c] + dg[d][c][b] - dg[b][c][d]) for d in range(4)) / 2
                G[a][b][c] = G[a][c][b] = sp.simplify(val)
    return G


def transcribed_christoffel(chart, ns, names, which="checked"):
    """Gamma from the JSON; 'checked' uses the erratum where present, 'printed' the printed form."""
    G = [[[sp.Integer(0)] * 4 for _ in range(4)] for _ in range(4)]
    index = {n: i for i, n in enumerate(names)}
    for entry in chart["christoffel"]:
        a = index[entry["upper"]]
        b, c = (index[x] for x in entry["lower"])
        expr = entry["sympy"]
        if which == "checked" and "erratum" in entry:
            expr = entry["erratum"]["sympy"]
        G[a][b][c] = G[a][c][b] = parse(expr, ns)
    return G


def check_chart(chart):
    names = chart["coordinates"]
    ns = namespace(names)
    X = [ns[n] for n in names]
    print(f"[{chart['id']}] Sec. {chart['section']}, p. {chart['page']}")

    g = metric_from_components(chart["metric"]["components"], names, ns)
    g_line = metric_from_line_element(chart["line_element"]["sympy"], names, ns)
    if all(is_zero(g[a, b] - g_line[a, b]) for a in range(4) for b in range(4)):
        print(f"  ok   line element (Eq. {chart['line_element']['equation']}) == metric components")
    else:
        fail(f"{chart['id']}: line element and metric components disagree")

    G = christoffel(g, X)
    T = transcribed_christoffel(chart, ns, names)
    listed = {(e["upper"], tuple(e["lower"])) for e in chart["christoffel"]}
    for entry in chart["christoffel"]:
        a = names.index(entry["upper"])
        b, c = (names.index(x) for x in entry["lower"])
        tag = "erratum" if "erratum" in entry else "printed"
        label = f"Gamma^{entry['upper']}_{entry['lower'][0]}{entry['lower'][1]} (Eq. {entry['equation']}, {tag})"
        if is_zero(G[a][b][c] - T[a][b][c]):
            print(f"  ok   {label} = {T[a][b][c]}")
        else:
            fail(f"{chart['id']}: {label}: transcribed {T[a][b][c]} != computed {sp.factor(G[a][b][c])}")
        if "erratum" in entry:
            printed = parse(entry["sympy"], ns)
            if is_zero(G[a][b][c] - printed):
                fail(f"{chart['id']}: {label}: printed form is already correct, erratum not needed")
    for a in range(4):
        for b in range(4):
            for c in range(b, 4):
                if (names[a], (names[b], names[c])) in listed or (names[a], (names[c], names[b])) in listed:
                    continue
                if not is_zero(G[a][b][c]):
                    fail(f"{chart['id']}: Gamma^{names[a]}_{names[b]}{names[c]} = {sp.factor(G[a][b][c])} is non-zero but not transcribed")
    n_zero = sum(1 for a in range(4) for b in range(4) for c in range(b, 4)) - len(listed)
    print(f"  ok   {len(listed)} listed symbols checked, {n_zero} unlisted symbols verified zero")
    return g, T


def transform(G_cat, cat_names, cat_ns, new_X, mapping, at=None):
    """Christoffels of the catalogue chart expressed in new coordinates via the tensor transformation
    Gamma'^a_bc = (dx'^a/dx^m) [(dx^n/dx'^b)(dx^p/dx'^c) Gamma^m_np + d^2 x^m / dx'^b dx'^c]."""
    old_of_new = [mapping[n] for n in cat_names]
    J = sp.Matrix(4, 4, lambda m, b: sp.diff(old_of_new[m], new_X[b]))  # dx^m / dx'^b
    H = [[[sp.diff(old_of_new[m], new_X[b], new_X[c]) for c in range(4)] for b in range(4)] for m in range(4)]
    subs_old = {cat_ns[n]: old_of_new[i] for i, n in enumerate(cat_names)}
    Gc = [[[sp.sympify(G_cat[m][n][p]).subs(subs_old, simultaneous=True) for p in range(4)] for n in range(4)] for m in range(4)]
    if at is not None:
        J = J.subs(at)
        H = [[[e.subs(at) for e in row] for row in mat] for mat in H]
        Gc = [[[e.subs(at) for e in row] for row in mat] for mat in Gc]
    Ji = sp.simplify(J.inv())  # dx'^a / dx^m
    out = [[[0] * 4 for _ in range(4)] for _ in range(4)]
    for a in range(4):
        for b in range(4):
            for c in range(b, 4):
                val = 0
                for m in range(4):
                    inner = H[m][b][c]
                    for n in range(4):
                        for p in range(4):
                            if Gc[m][n][p] != 0:
                                inner += J[n, b] * J[p, c] * Gc[m][n][p]
                    val += Ji[a, m] * inner
                out[a][b][c] = out[a][c][b] = val
    return out, J


def check_derived(derived, charts_by_id, transcribed):
    src = charts_by_id[derived["from_chart"]]
    cat_names = src["coordinates"]
    cat_ns = namespace(cat_names)
    g_cat, G_cat = transcribed[src["id"]]
    names = derived["coordinates"]
    ns = namespace(names)
    X = [ns[n] for n in names]
    mapping = {k: parse(v, ns) for k, v in derived["map_to_catalogue_coordinates"].items()}
    print(f"[{derived['id']}] derived from {src['id']} (not printed in the catalogue)")

    if "line_element_sympy" in derived:
        g_new = metric_from_line_element(derived["line_element_sympy"], names, ns)
    else:
        lvec = [parse(e, ns) for e in derived["kerr_schild_l"]]
        r = sp.sqrt(ns["x"] ** 2 + ns["y"] ** 2 + ns["z"] ** 2)
        g_new = sp.diag(-C ** 2, 1, 1, 1) + (RS / r) * sp.Matrix(4, 4, lambda i, j: lvec[i] * lvec[j])

    points = [None] if "line_element_sympy" in derived else [
        {ns["T"]: 0, ns["x"]: p[0], ns["y"]: p[1], ns["z"]: p[2]} for p in CARTESIAN_POINTS]
    where = "symbolically" if points == [None] else f"exactly at {len(points)} points (x, y, z) = {CARTESIAN_POINTS}"

    subs_old = {cat_ns[n]: mapping[n] for n in cat_names}
    G_direct_sym = None
    ok_metric = ok_gamma = True
    for at in points:
        G_tr, J = transform(G_cat, cat_names, cat_ns, X, mapping, at=at)
        g_cat_new = g_cat.subs(subs_old, simultaneous=True)
        if at is not None:
            g_cat_new = g_cat_new.subs(at)
        pull = J.T * g_cat_new * J
        g_cmp = g_new if at is None else g_new.subs(at)
        if not all(is_zero(pull[a, b] - g_cmp[a, b]) for a in range(4) for b in range(4)):
            ok_metric = False
            fail(f"{derived['id']}: metric is not the pullback of the catalogue metric (point {at})")

        if at is None:
            G_direct_sym = G_direct = christoffel(g_new, X)
        else:
            G_direct = christoffel(g_new, X, at=at)
        for a in range(4):
            for b in range(4):
                for c in range(b, 4):
                    if not is_zero(G_tr[a][b][c] - G_direct[a][b][c]):
                        ok_gamma = False
                        fail(f"{derived['id']}: Gamma^{names[a]}_{names[b]}{names[c]}: transformed catalogue "
                             f"{sp.simplify(G_tr[a][b][c])} != direct {G_direct[a][b][c]} (point {at})")
    metric_eq = src["metric"]["equation"]
    gamma_eq = src["christoffel"][0]["equation"].rstrip("abcdefghijklmnopqrstuvwxyz")
    if ok_metric:
        print(f"  ok   metric == pullback of catalogue Eq. {metric_eq}, {where}")
    if ok_gamma:
        print(f"  ok   all 40 Christoffel symbols == catalogue Eq. {gamma_eq} transformed, {where}")
    if G_direct_sym is not None:
        nonzero = [(names[a], names[b], names[c], sp.factor(G_direct_sym[a][b][c]))
                   for a in range(4) for b in range(4) for c in range(b, 4) if G_direct_sym[a][b][c] != 0]
        for a, b, c, e in nonzero:
            print(f"       Gamma^{a}_{b}{c} = {e}")


def main():
    data = json.loads((HERE / "schwarzschild.json").read_text(encoding="utf-8"))
    print(f"Catalogue of Spacetimes arXiv:{data['source']['arxiv']}{data['source']['version']}, sympy {sp.__version__}\n")
    charts_by_id = {ch["id"]: ch for ch in data["charts"]}
    transcribed = {}
    for chart in data["charts"]:
        transcribed[chart["id"]] = check_chart(chart)
        print()
    for derived in data["derived_charts"]["charts"]:
        check_derived(derived, charts_by_id, transcribed)
        print()
    if failures:
        print(f"FAILED: {len(failures)} mismatch(es)")
        sys.exit(1)
    print("PASSED: transcription matches SymPy; derived Kerr-Schild forms are consistent with the catalogue")


if __name__ == "__main__":
    main()
