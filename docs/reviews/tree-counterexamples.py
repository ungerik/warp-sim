"""Arithmetic witnesses for the spacetime-tree design review; no dependencies.

These demonstrate failure modes of possible implementations, not bugs in an
existing renderer (this repository has no renderer implementation yet).
"""
import math
import struct


def f32(value):
    return struct.unpack("f", struct.pack("f", value))[0]


# Lorentzian metric samples need not have a Lorentzian linear interpolant.
# ds^2 = -dt^2 + (dx - beta dt)^2 + dy^2 + dz^2.
for beta in (-2.0, 2.0):
    a, b, d = beta * beta - 1, -beta, 1.0
    eigenvalues = ((a + d - math.hypot(a - d, 2 * b)) / 2,
                   (a + d + math.hypot(a - d, 2 * b)) / 2)
    assert a * d - b * b == -1
    assert eigenvalues[0] < 0 < eigenvalues[1]
print("PASS: endpoint metrics are Lorentzian; their average is diag(3,1,1,1).")

# Generator g_xx = 1+x^2, sampled at x=0,1. Linear interpolation of the
# values gives 1+x; linear interpolation of the exact derivatives gives 2*x.
# In ds^2=-dt^2+g_xx dx^2+dy^2+dz^2, start with kx=1, kt=sqrt(g_xx).
# If Gamma is formed from the separately interpolated derivative,
# d(g_ab k^a k^b)/d lambda = actual_derivative - supplied_derivative.
x = 0.25
g = 1 + x
supplied_dg = 2 * x
gamma = supplied_dg / (2 * g)
null_drift = 1 - 2 * g * gamma
assert null_drift == 0.5
print("PASS: independent derivative interpolation produces null drift 0.5.")

# Matching values at interface nodes does not fix the trace between nodes.
fine_trace = lambda t: t * (t - 0.5) * (t - 1)
assert all(fine_trace(t) == 0 for t in (0, 0.5, 1))
assert fine_trace(0.25) == 0.046875
print("PASS: coarse trace 0 and cubic fine trace match nodes, differ between.")

# Rebase before losing precision, not after conversion to global f32.
assert f32(1e9 + 1) - f32(1e9) == 0
assert f32((1e9 + 1) - 1e9) == 1
print("PASS: late f32 rebasing loses a unit offset; early rebasing retains it.")

for label, count in (("stationary", 10 * (1 + 3 + 6)),
                     ("4D", 10 * (1 + 4 + 10))):
    size = 4 * count
    print(f"{label}: {size} bytes/sample, {256 * 2**20 // size} samples/256MiB")
print(f"16 unshared full 4D jets: {16 * 600} bytes/cell, "
      f"{256 * 2**20 // (16 * 600)} cells/256MiB before overhead")
