# Gyoto probe-ray fixture (Schwarzschild)

`schwarzschild_probe_rays.json` holds 58 equatorial Schwarzschild null
geodesics traced by [Gyoto](https://github.com/gyoto/Gyoto) and is the Gyoto
referee for the CPU f64 oracle at milestone 1 (design doc premise 2, D2,
D16). CI compares the oracle with it at a relative 1e-6. Gyoto was built
locally once (see `BUILD.md`). The escaped-ray observables agree with an
independent high-precision quadrature to a relative 6.1e-13 or better, more
than a million times tighter than the CI tolerance.

| File | What |
| --- | --- |
| `schwarzschild_probe_rays.json` | The fixture: a `conventions` object and a `rays` array |
| `generate_probe_rays.py` | Generator (GPL-3.0-or-later, imports Gyoto's Python bindings) |
| `BUILD.md` | Exact steps to build and install Gyoto with Python bindings on macOS |

## Conventions

The authoritative copy is the `conventions` object in the JSON. In short:

- **Spacetime and units.** Schwarzschild with M = 1, G = c = 1, signature
  (−,+,+,+). Gyoto metric `KerrBL` with `Spin` 0, so the chart is
  Boyer-Lindquist, which is the Schwarzschild chart. KerrBL hard-codes M = 1
  in its metric functions (g_tt = −1 + 2r/Σ), so r, t and the affine
  parameter are all in units of M. The Metric `Mass` property (default 1 kg)
  only sets the SI conversion `unitLength = G Mass / c²` and never enters the
  integration.
- **Start state.** t = 0, r = r_sky, θ = π/2, φ = 0, on the incoming leg.
  E = −k_t = 1, L = k_φ = b. Contravariant components, computed in binary64
  in this order: f = 1 − 2/r_sky, k^t = 1/f,
  k^r = −sqrt(1 − f·b·b/(r_sky·r_sky)), k^θ = 0, k^φ = b/(r_sky·r_sky).
- **Integration.** Future-directed (Gyoto `dir = +1`), affine parameter,
  generic geodesic equation with KerrBL Christoffels through Gyoto's Boost
  odeint driver. `runge_kutta_fehlberg78`, AbsTol = RelTol = 1e-14,
  DeltaMaxOverR = 0.01, initial Delta 0.01, MaxIter 1e7, NormTol 1e-3
  (default).
- **Exit on the sphere.** Gyoto integrates to a coordinate-time limit and
  stops after the first step past it, so the stored trajectory overshoots
  r_sky. The generator takes the last accepted state inside the sphere and
  uses Gyoto's own RKF78 stepper in non-adaptive mode to take one step of
  exactly h in affine parameter. Newton iteration on r(h) − r_sky
  (dr/dh = k^r) finds h. The end state of that step is the exit event. The
  periapsis is located the same way, by regula falsi on k^r(h) = 0.
- **φ.** Gyoto wraps φ into [0, 2π] after every step. φ is strictly
  increasing (k^φ = b/r² > 0), so the generator adds 2π at each decrease.
  `dphi` is the unwrapped total swept azimuth.

### Ray fields

| Field | Meaning |
| --- | --- |
| `r_sky`, `b` | Sky radius and impact parameter (binary64 values used everywhere) |
| `outcome` | `escaped` (crossed r = r_sky outwards) or `captured` (Gyoto's horizon stop fired) |
| `dphi` | φ_exit − φ_entry, unwrapped, radians |
| `dt` | t_exit − t_entry, Boyer-Lindquist coordinate time, units of M |
| `r_min` | Periapsis radius located on the Gyoto trajectory |
| `exit_kr`, `exit_kphi` | Contravariant BL k^r, k^φ at the exit event (E = 1 normalisation) |
| `exit_r_residual` | \|r_exit − r_sky\| / r_sky |
| `quadrature_dphi`, `quadrature_dt` | Independent mpmath quadrature of the same observables, see below |
| `analytic_r_min`, `analytic_exit_kr`, `analytic_exit_kphi` | Closed-form values: largest root of r³ − b²r + 2b² = 0, and the time-reversed start momentum |
| `stop` | Captured rays only: last accepted state before Gyoto's stop condition, plus quadrature of φ and t down to that radius |
| `diagnostics` | Accepted steps, max \|E − 1\|, max relative \|L − b\|, max \|g(k,k)\|/(k^t)², max \|θ − π/2\|, root-finder iteration counts |

Captured rays have `dphi`, `dt`, `r_min`, `exit_*` and `quadrature_*` set
to `null`. Their `stop.t` is Boyer-Lindquist time near the horizon, where it
diverges, so it is not comparable with a Kerr-Schild oracle. Only the
outcome is meant for comparison.

### Comparing with the Kerr-Schild oracle

r, θ, φ and k^r, k^θ, k^φ are the same in Boyer-Lindquist and Kerr-Schild
coordinates for Schwarzschild. t_KS = t_BL ± 2 ln|r/2 − 1| differs only by
a function of r, so `dt` between two events at the same r = r_sky is also
the same in both charts. Only k^t changes:
k^t_KS = k^t_BL ± 2 k^r / (r − 2), with the sign matching the chart (+ for
ingoing, − for outgoing Kerr-Schild). The comparable observables are
therefore `dphi`, `dt`, `r_min`, `exit_kr` and `exit_kphi`. The oracle
traces backward rays. The time reverse of a fixture ray, started at the exit
event with the momentum negated, has the same `dphi`, `r_min` and |`dt`|.

JSON numbers are Python `repr()` of binary64 values, the shortest decimal
that round-trips. A correctly rounded parser recovers the identical double.
serde_json guarantees that only with its `float_roundtrip` feature. Without
it, a value can be off by one ulp, which is irrelevant at 1e-6.

## Ray set

- r_sky ∈ {1e3, 1e4, 1e5}.
- Escaped: b ∈ {3√3·(1 + 1e-3), 5.25, 5.5, 6, 7, 8, 10, 12, 15, 20, 30, 50,
  100, 200, 500, 1000}, dropping b ≥ r_sky/2. That gives 14 rays at 1e3 and
  16 each at 1e4 and 1e5.
- Captured: b ∈ {2, 4, 5, 3√3·(1 − 1e-3)} at every r_sky, 12 in total.

## Regenerating

Build Gyoto as in `BUILD.md`, then from the repository root:

```sh
$HOME/.local/opt/gyoto/venv/bin/python fixtures/gyoto/generate_probe_rays.py
```

This takes about 6 seconds and writes the JSON. On the same build it
reproduces the committed file byte for byte. The generation date and the
Gyoto commit are constants at the top of the script, so update them
deliberately when regenerating with another build. A different compiler or
CPU can change the last digits (differences of order 1e-13). Pass `--out`
to write elsewhere. `--study` prints the integrator convergence table below
and writes nothing.

## Accuracy evidence

### Gyoto compared with the independent reference

The reference is mpmath quadrature at 50 significant digits of the orbit
integrals, taken for the same binary64 r_sky and b:

- Δφ = 2∫ du / sqrt(1/b² − u² + 2u³) from u_sky = 1/r_sky to u_min = 1/r_min,
  with u = u_min − w² removing the endpoint singularity.
- Δt = 2∫ dr (1/(1 − 2/r)) / |k^r| from r_min to r_sky, with r = r_min + s²
  and |k^r|² = (r − r_min)(r² + r_min r + r_min² − b²)/r³.

As a self-check, the same integrals taken directly in r with tanh-sinh
quadrature agree with the substituted ones to 7e-26.

Maximum relative difference, Gyoto against the reference (from
`conventions.independent_check.gyoto_vs_reference_by_r_sky`):

| r_sky | Δφ | Δt | r_min | exit k^r | exit k^φ | exit \|r − r_sky\|/r_sky | captured stop φ | captured stop t |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1e3 | 1.1e-13 | 8.2e-15 | 1.6e-14 | 1.6e-14 | 2.3e-14 | 1.1e-16 | 1.7e-12 | 6.2e-14 |
| 1e4 | 3.3e-13 | 1.2e-14 | 4.4e-14 | 1.6e-14 | 2.6e-14 | 3.6e-16 | 2.4e-13 | 3.1e-15 |
| 1e5 | 6.1e-13 | 1.0e-14 | 7.6e-14 | 1.7e-14 | 2.5e-14 | 1.5e-16 | 1.5e-12 | 4.9e-15 |

The target was a relative 1e-9 on Δφ and Δt. The fixture meets it with a
margin of more than 1000. Conservation along every ray: |E − 1| ≤ 2.5e-13,
relative |L − b| ≤ 2.7e-14, |g(k,k)|/(k^t)² ≤ 5.2e-14, and θ stays exactly
π/2. At most 2602 accepted steps per ray.

### Integrator settings

Output of `--study`: the maximum relative difference from quadrature over
all escaped rays at each r_sky (Δφ / Δt).

| Integrator | Tol | DeltaMaxOverR | r_sky 1e3 | r_sky 1e4 | r_sky 1e5 | Max steps |
| --- | --- | --- | --- | --- | --- | --- |
| RKF78 | 1e-12 | 1 (Gyoto default) | 6.6e-09 / 1.6e-10 | 4.8e-08 / 1.2e-10 | 3.9e-07 / 9.4e-11 | 200 |
| RKF78 | 1e-15 | 1 | 1.0e-11 / 2.5e-13 | 1.1e-10 / 2.7e-13 | 8.6e-10 / 2.2e-13 | 463 |
| RKF78 | 1e-14 | 0.1 | 1.2e-10 / 2.8e-12 | 8.8e-10 / 2.2e-12 | 4.8e-09 / 1.2e-12 | 364 |
| RKF78 | 1e-12 | 0.01 | 3.2e-13 / 9.3e-15 | 1.9e-13 / 1.2e-14 | 4.9e-13 / 1.0e-14 | 2598 |
| **RKF78** | **1e-14** | **0.01** | **1.1e-13 / 8.2e-15** | **3.3e-13 / 1.2e-14** | **6.1e-13 / 1.0e-14** | **2602** |
| RKF78 | 1e-14 | 0.001 | 5.8e-13 / 3.2e-14 | 4.6e-12 / 4.3e-14 | 8.9e-13 / 2.8e-14 | 25902 |
| Dopri5 | 1e-14 | 0.003 | 1.5e-13 / 2.8e-14 | 2.7e-12 / 1.6e-14 | 6.2e-12 / 1.7e-14 | 8639 |

The step cap, not the tolerance, controls the Δφ error. With Gyoto's
default DeltaMaxOverR = 1, Δφ is off by up to 4e-7 at tolerance 1e-12 and
by 9e-10 even at 1e-15. The most likely cause, not isolated here, is
RKF7(8)'s embedded error estimate. Its estimator stages share abscissae
(c₁ = c₁₂ = 0, c₁₁ = c₁₃ = 1), so the estimate vanishes for pure quadrature
and under-reports the error in t and φ, which only accumulate along the path
(dt/dλ = k^t, dφ/dλ = b/r²). The absolute Δt error at DeltaMaxOverR = 1 is
similarly large, about 2e-5; it looks small only relative to Δt ≈ 2·r_sky.
From DeltaMaxOverR = 0.01 down, every setting, including the independent
Dormand-Prince 5(4) integrator, plateaus at the round-off floor of about
1e-13 to 1e-12 on Δφ and 1e-14 on Δt. The chosen setting (bold) sits on that
plateau with the fewest steps.

## Gyoto behaviour worth knowing

- **Units.** `Metric.Mass` is in kg (default 1). Coordinates are in units
  of M regardless of `Mass`. It only matters when converting to SI or to
  observer distances.
- **Time direction.** Without an explicit direction, `setInitCoord` lays
  out a Photon's arrays for backward integration, and `Photon::hit()` (used
  by Scenery ray tracing) integrates backwards towards `MinimumTime`
  (default −DBL_MAX). `xFill(tlim)` integrates towards `tlim` in either
  direction. The generator passes `dir = +1` and a future `tlim`.
- **Stopping.** `xFill(tlim)` stops after the first step whose coordinate
  time exceeds `tlim`, with no interpolation back to `tlim`. `KerrBL` stops
  a ray when r < 2 + HorizonSecurity (0.01) and discards the step that
  crossed. The geodesic right-hand side also stops if k^t < 1e-6. Reaching
  MaxIter raises an error.
- **Interpolation.** `Worldline.getCoord(dates)` evaluates arbitrary dates
  by taking one unchecked step from each neighbouring stored state and
  blending linearly. It also wraps φ, which would break a blend across the
  wrap. The generator does not use it for the exit.
- **Norm guard.** `NormTol` compares g(k,k) with the signed square root of
  the initial g(k,k). For null rays that compares about 1e-16 with about
  1e-8. It is harmless at the default 1e-3 but stalls integration if set
  below about 1e-8, so the null drift is reported per ray instead.
- **Threads.** On this build, Gyoto's own `test_scenery` finds that
  multithreaded and single-threaded images differ by 3e-14, above its 1e-15
  bound. The cause was not investigated. The generator is single-threaded,
  uses a fresh Photon for every ray, and reruns are byte-identical.
  (`make check` also reports 4 Python test modules that fail to import
  `tests.helpers`, a file missing from upstream at this commit.)

## Licence

Gyoto is GPL-3.0-or-later. `generate_probe_rays.py` imports Gyoto's Python
bindings and is therefore GPL-3.0-or-later as well, as its SPDX header
states. It is the only GPL file in this repository and is never built or
linked into warp-sim. `schwarzschild_probe_rays.json` is data computed by
that program, not Gyoto source. `BUILD.md` and this README contain no Gyoto
source. The Rust code never links Gyoto. The design doc's licence rule is
that GPL tools run as separate processes with file exchange.
