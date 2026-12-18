// The small vector and angle helpers the live views share. The angle
// wrappers stay with their modules: each wraps into its own range.

export type Vec3 = [number, number, number];

export const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Degrees in radians. */
export const rad = (deg: number) => (deg * Math.PI) / 180;

/** Radians in degrees. */
export const deg = (r: number) => (r * 180) / Math.PI;

export const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
