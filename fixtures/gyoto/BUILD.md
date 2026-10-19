# Building Gyoto locally (macOS arm64, Homebrew)

Gyoto is needed once, to regenerate `schwarzschild_probe_rays.json`. It is
GPL-3.0, so it is built and installed outside the repository and nothing in
the repository links it. These are the exact steps used on 2026-10-18.

| Item | Value |
| --- | --- |
| Machine | Apple M5 Pro, macOS 27.0.1 (Darwin 27.0.0) |
| Compiler | Apple clang 21.0.0 (Xcode), the default `gcc`/`g++` shims |
| Homebrew | 7.0.9 at `/opt/homebrew` |
| Gyoto | `master` at `b77286cab809997d179506c5b871b3fd6f49ef45` (`git describe`: `2.0.2-387-gb77286c`, package version `2.0.2`) |
| Python | Homebrew `python@3.15` 3.15.0 in a `uv` venv; SWIG 4.5.1 handles 3.15, so the 3.13 fallback was not needed |
| Source | `$HOME/.local/src/gyoto` |
| Install prefix | `$HOME/.local/opt/gyoto` |
| Python venv | `$HOME/.local/opt/gyoto/venv` |

Why `master` and not tag `2.0.2`: the tag dates from January 2024 and
predates the upstream support for Python 3.14 and NumPy 2 that this
toolchain needs. `master` built with two small local patches (step 3).

## 1. Build dependencies

```sh
brew install boost eigen xerces-c cfitsio udunits swig doxygen pkgconf
```

Versions used: boost 1.92.0, eigen 5.0.1, xerces-c 3.3.0, cfitsio 4.7.0,
udunits 2.2.28, swig 4.5.1, doxygen 1.18.0, pkgconf 3.0.8. Optional Gyoto
features left out: MPI, LORENE, FLINT/ARB (only `Astrobj::Jet` needs it),
Yorick.

## 2. Source

```sh
export GYOTO_SRC="$HOME/.local/src/gyoto"
export GYOTO_PREFIX="$HOME/.local/opt/gyoto"

mkdir -p "$(dirname "$GYOTO_SRC")"
git clone https://github.com/gyoto/Gyoto.git "$GYOTO_SRC"
cd "$GYOTO_SRC"
git checkout b77286cab809997d179506c5b871b3fd6f49ef45
./git-post-merge   # fixes autotools timestamps after a git checkout
```

## 3. Patches for macOS (libc++, BSD libc)

Two build errors on macOS, both outside the geodesic code:

1. `lib/StochasticThinDisk.C` calls `std::cyl_bessel_j`, a C++17
   special-math function that Apple's libc++ does not provide. The file
   already includes Boost's Bessel header, so call Boost's version.
2. The SWIG interface `python/include/gyoto.i` exports the glob flags
   `GLOB_PERIOD`, `GLOB_ONLYDIR` and `GLOB_TILDE_CHECK`, which are GNU
   extensions missing from macOS `<glob.h>`. Define them as 0 (no-op
   flags) when absent.

```sh
cd "$GYOTO_SRC"
sed -i '' 's/std::cyl_bessel_j(/boost::math::cyl_bessel_j(/' lib/StochasticThinDisk.C
perl -0pi -e 's/^(%constant int GLOB_NOCHECK;)/%{\n#include <glob.h>\n\/\/ GNU extensions, absent from BSD\/macOS glob.h: expose them as no-op flags.\n#ifndef GLOB_PERIOD\n#define GLOB_PERIOD 0\n#endif\n#ifndef GLOB_ONLYDIR\n#define GLOB_ONLYDIR 0\n#endif\n#ifndef GLOB_TILDE_CHECK\n#define GLOB_TILDE_CHECK 0\n#endif\n%}\n$1/m' python/include/gyoto.i
git diff --stat   # expect: 2 files changed, 14 insertions(+), 1 deletion(-)
```

## 4. Python venv

Gyoto's Python build runs `$PYTHON -m build --wheel --no-isolation` and
installs the wheel with `$PYTHON -m pip`, so the venv needs pip (`--seed`),
`build`, `setuptools` and `numpy` before configuring. `matplotlib` is a
runtime dependency that `make install` does not pull in (it installs with
`--no-deps`), and `gyoto/__init__.py` imports it. `mpmath` is for the
fixture generator.

```sh
uv venv --python /opt/homebrew/bin/python3.15 --seed "$GYOTO_PREFIX/venv"
uv pip install --python "$GYOTO_PREFIX/venv/bin/python" \
    numpy setuptools build pip wheel matplotlib mpmath
```

Versions resolved: numpy 2.5.4, setuptools 84.0.0, build 1.6.1, pip 26.2.1,
mpmath 1.4.1.

## 5. Configure

```sh
cd "$GYOTO_SRC"
./configure --prefix="$GYOTO_PREFIX" \
  --with-udunits-headers=/opt/homebrew/opt/udunits/include \
  --with-udunits-libs=/opt/homebrew/opt/udunits/lib \
  --with-boost=/opt/homebrew/opt/boost \
  --with-boost-stacktrace-backend=basic \
  --with-eigen-headers=/opt/homebrew/opt/eigen/include/eigen3 \
  PYTHON="$GYOTO_PREFIX/venv/bin/python" \
  PYTHON_CONFIG=/opt/homebrew/bin/python3.15-config \
  CPPFLAGS="-I/opt/homebrew/include -DBOOST_STACKTRACE_GNU_SOURCE_NOT_REQUIRED" \
  LDFLAGS=-L/opt/homebrew/lib
```

Notes on the flags:

- `-DBOOST_STACKTRACE_GNU_SOURCE_NOT_REQUIRED`: without it Boost.Stacktrace
  refuses to compile on macOS ("requires `_Unwind_Backtrace`... define
  `_GNU_SOURCE`") and configure stops with "Boost.Stacktrace not found".
  macOS provides `_Unwind_Backtrace` without `_GNU_SOURCE`.
- `--with-boost-stacktrace-backend=basic`: no libbacktrace on macOS.
- `PYTHON` is the venv interpreter, so the module installs into the venv's
  `site-packages` (configure picks the `venv` install scheme). A venv has no
  `python3-config`, so `PYTHON_CONFIG` points at the base Homebrew one.
- Expected warnings: "Building without 2F1" (FLINT/ARB, only for
  `Astrobj::Jet`). Configure reports `fenv.h... no`: macOS has no
  `feenableexcept`, so Gyoto builds without SIGFPE trapping. Gyoto's
  BUGS.md discourages clang only because of that trapping; it does not
  affect geodesic integration.

## 6. Build and install

```sh
cd "$GYOTO_SRC"
make -j"$(sysctl -n hw.ncpu)"
make install
```

This installs `libgyoto-unreleased-nompi.9.dylib`, the `stdplug` and
`python` plug-ins and the `gyoto` CLI under `$GYOTO_PREFIX`, and pip-installs
the wheel (`gyoto-2.0.2-cp315-cp315-macosx_27_0_arm64.whl`) into the venv.
The extension modules reference the library by absolute install name, so no
`DYLD_LIBRARY_PATH` is needed.

Optional: `make check` runs Gyoto's own test suite. On this build all the
CLI example renders succeed. The Python suite runs 38 tests with one failure
and four errors, none in geodesic code. The failure is `test_scenery`, where
multithreaded and single-threaded images differ by 3e-14 against a 1e-15
bound. The errors are four modules that import `tests/helpers.py`, a file
missing from upstream at this commit. `make check` exits non-zero because of
these.

## 7. Verify

```sh
cd /tmp && "$GYOTO_PREFIX/venv/bin/python" -I - <<'EOF'
import math, numpy as np, gyoto.core, gyoto.std
m = gyoto.std.KerrBL(); m.spin(0.0)
ph = gyoto.core.Photon(); ph.metric(m)
r, b = 1000.0, 6.0
f = 1 - 2 / r
ph.setInitCoord(np.array([0, r, math.pi / 2, 0, 1 / f,
                          -math.sqrt(1 - f * b * b / r**2), 0, b / r**2]), 1)
ph.xFill(3000.0)
t, r_, th, phi, *_ = ph.getCoord(None)
print("steps", len(t), "r_min", r_.min(), "t_end", t[-1])
EOF
```

Expected with Gyoto's default tolerances: `steps 41 r_min 4.48... t_end
3230.19...`. The true periapsis is 4.4534; the stored states only sample
it. `t_end` overshoots 3000 because `xFill` stops after the first step past
the limit.

Then regenerate the fixture from the repository root:

```sh
"$GYOTO_PREFIX/venv/bin/python" fixtures/gyoto/generate_probe_rays.py
git diff --stat fixtures/gyoto/   # no change expected on the same build
```
