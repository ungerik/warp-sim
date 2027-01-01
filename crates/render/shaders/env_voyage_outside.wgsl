// warp-sim voyage from outside: what a camera at rest beside the track of a
// passing warp bubble sees besides the sky. A piece of the stars environment
// after env_voyage.wgsl, compiled only for voyages seen from outside
// (render::shader::passing_bubble_environment), so that the cockpit's kernels
// carry none of it. The oracle knows neither (as with the desert's hull,
// docs/designs/s4-demo.md, decision D10 A); `warp-sim diff` leaves them out.
//
//   the ship     sits at the bubble's centre, at rest in the coordinates the
//                rays are traced in, x' = x − v t. Space bends little there
//                (columns::ship_half_length), so a step's chord is the ray
//                and env_ship_hit marches the ship's distance function along
//                it. The bending, the delay and the shift of its light are the
//                ray's own.
//   the lights   are at rest outside, in rows along the track beyond the
//                bubble's support sphere. Light runs straight there: from the
//                camera to the sphere, and from the sphere to the sky. So the
//                two straight pieces are all of the ray that can meet a light,
//                and env_end_shade finds the lights on both once the ray has
//                ended. In the coordinates of the outside each light stands
//                still: x = x' + v t.

const TRACK_ROWS: u32 = 8u;
// Every fifth light of a row is a blue-white marker.
const TRACK_MARK: f32 = 5.0;
const TRACK_TEMP: f32 = 3300.0;
const TRACK_MARK_TEMP: f32 = 11000.0;
// A light's radius over the lights' spacing, and how far lights are drawn
// over it.
const TRACK_LIGHT_RADIUS: f32 = 0.013;
const TRACK_REACH: f32 = 30.0;
// The largest angular radius a light near the camera is drawn with: the rows
// are there to show the bend, not to outshine the ship.
const TRACK_LIGHT_ANGLE: f32 = 0.009;

const SHIP_TEMP: f32 = 5600.0;
const SHIP_DRIVE_TEMP: f32 = 12000.0;
const SHIP_MARCH: u32 = 56u;

const PART_HULL: u32 = 0u;
const PART_RING: u32 = 1u;
const PART_POD: u32 = 2u;

// The track's unit direction, and the ship's left and up.
fn track_axes() -> mat3x3f {
    let v = -scene.bg_shift.xyz;
    let speed = length(v);
    let ahead = select(vec3f(1.0, 0.0, 0.0), v / max(speed, 1e-20), speed > 1e-6);
    let above = select(vec3f(0.0, 0.0, 1.0), vec3f(0.0, 1.0, 0.0), abs(ahead.z) > 0.95);
    let left = normalize(cross(above, ahead));
    return mat3x3f(ahead, left, cross(ahead, left));
}

// ---- The ship ----
//
// Half its length is 1 here: x ahead, y left, z up. A slender hull, two rings
// around it on four struts each, and two drive pods at the stern.

fn round_cone(p: vec3f, a: f32, b: f32, ra: f32, rb: f32) -> f32 {
    // Around the x axis from a (radius ra) to b (radius rb), b > a.
    let q = vec2f(length(p.yz), p.x - a);
    let l = b - a;
    let s = (ra - rb) / l;
    let c = sqrt(1.0 - s * s);
    let k = dot(q, vec2f(-s, c));
    if (k < 0.0) {
        return length(q) - ra;
    }
    if (k > c * l) {
        return length(q - vec2f(0.0, l)) - rb;
    }
    return dot(q, vec2f(c, s)) - ra;
}

fn ring(p: vec3f, at: f32, radius: f32) -> f32 {
    let q = vec2f(length(p.yz) - radius, max(abs(p.x - at) - 0.075, 0.0));
    return length(q) - 0.034;
}

// Distance to the ship and the nearest part.
fn ship_distance(p: vec3f) -> vec2f {
    var hull = round_cone(p * vec3f(1.0, 0.86, 1.0), -0.62, 0.86, 0.15, 0.035);
    // A dorsal fairing that carries the bridge.
    hull = min(hull, round_cone(p - vec3f(0.0, 0.0, 0.085), 0.05, 0.42, 0.075, 0.045));
    var best = vec2f(hull, f32(PART_HULL));

    let fold = abs(p.yz);
    let across = min(fold.x, fold.y);
    let out = max(fold.x, fold.y);
    for (var i = 0u; i < 2u; i++) {
        let at = select(-0.36, 0.2, i == 1u);
        let radius = select(0.56, 0.5, i == 1u);
        let d = ring(p, at, radius);
        if (d < best.x) {
            best = vec2f(d, f32(PART_RING));
        }
        let strut = length(vec3f(across, max(p.x - at, 0.0) + max(at - p.x - 0.05, 0.0), max(out - radius, 0.0))) - 0.015;
        if (strut < best.x) {
            best = vec2f(strut, f32(PART_HULL));
        }
    }
    let pod = round_cone(vec3f(p.x, abs(p.y) - 0.2, p.z + 0.02), -0.8, -0.42, 0.062, 0.045);
    if (pod < best.x) {
        best = vec2f(pod, f32(PART_POD));
    }
    return best;
}

// The hull's normal at p, and in w the part there. The distance is taken in
// one place, in a loop: with five calls written out, Chrome on Metal gave
// other pixels' sky a different colour from one run to the next
// (docs/performance.md).
fn ship_surface(p: vec3f) -> vec4f {
    var slope = vec3f(0.0);
    var part = 0.0;
    for (var i = 0u; i < 5u; i++) {
        // The four corners of a tetrahedron, then p itself.
        let corner = select(
            vec3f(0.0),
            vec3f(select(-1.0, 1.0, i == 0u || i == 3u), select(-1.0, 1.0, i >= 2u), select(-1.0, 1.0, (i & 1u) == 1u)),
            i < 4u,
        );
        let there = ship_distance(p + 0.0015 * corner);
        slope += corner * there.x;
        part = there.y;
    }
    return vec4f(normalize(slope), part);
}

fn env_has_ship() -> bool {
    return render.voyage_track.w > 0.0;
}

// The fraction of the chord from a to b at which it meets the ship, or 2.
fn env_ship_hit(a: vec3f, b: vec3f) -> f32 {
    let size = render.voyage_track.w;
    let from_ = (a - scene.entities[0].p0.xyz) / size;
    let along = (b - a) / size;
    let l2 = dot(along, along);
    if (l2 == 0.0) {
        return 2.0;
    }
    // Where the chord is inside the ship's bounding sphere.
    let mid = -dot(from_, along) / l2;
    let near = from_ + mid * along;
    let room = 1.0 - dot(near, near);
    if (room <= 0.0) {
        return 2.0;
    }
    let half = sqrt(room / l2);
    let end = min(mid + half, 1.0);
    var s = max(mid - half, 0.0);
    if (s >= end) {
        return 2.0;
    }
    let axes = track_axes();
    let p0 = from_ * axes;
    let dir = along * axes;
    let inv = inverseSqrt(l2);
    for (var i = 0u; i < SHIP_MARCH; i++) {
        let d = ship_distance(p0 + s * dir).x;
        if (d < 0.0012) {
            return s;
        }
        s += d * inv;
        if (s > end) {
            break;
        }
    }
    return 2.0;
}

// 1 below lo, falling to 0 at hi (smoothstep's edges may not run backwards).
fn falling(lo: f32, hi: f32, x: f32) -> f32 {
    return 1.0 - smoothstep(lo, hi, x);
}

// The light the ship sends towards the camera from the point x, met by a ray
// going back in time with momentum k: its own lamps' light on the hull, its
// windows and its drive, at the frequency ratio g the ray says.
fn ship_shade(x: vec4f, k: vec4f, flags: u32) -> vec3f {
    let axes = track_axes();
    let p = (x.yzw - scene.entities[0].p0.xyz) / render.voyage_track.w * axes;
    let ab = bubble_alpha_beta(x);
    let m = k.yzw - ab.yzw * k.x;
    // An observer at rest with the ship, u ∝ (1, 0): its frequency for the
    // ray is −k_t/√(α² − β²) with −k_t = α² kᵗ + β·m, the camera's is 1.
    // columns::ship_half_length keeps β well below α on the ship.
    let own = abs(ab.x * ab.x * k.x + dot(ab.yzw, m)) / sqrt(max(ab.x * ab.x - dot(ab.yzw, ab.yzw), 1e-6));
    let g = select(1.0, clamp(1.0 / max(own, 1e-30), 0.01, 10000.0), (flags & VOYAGE_DOPPLER) != 0u);
    let along = normalize(m) * axes;
    let surface = ship_surface(p);
    let n = surface.xyz;
    let part = u32(surface.w);

    let key = max(dot(n, normalize(vec3f(0.35, -0.55, 0.75))), 0.0);
    let fill = 0.5 + 0.5 * dot(n, normalize(vec3f(-0.3, 0.7, 0.2)));
    let rim = pow(1.0 - max(dot(n, -along), 0.0), 3.0);
    let half_way = normalize(normalize(vec3f(0.35, -0.55, 0.75)) - along);
    let gloss = pow(max(dot(n, half_way), 0.0), 48.0);

    // Plating: seams along and around the hull.
    let turn = atan2(p.z, p.y) * 2.5464791;
    let seam = max(
        smoothstep(0.90, 0.98, abs(fract(p.x * 9.0) * 2.0 - 1.0)),
        smoothstep(0.94, 0.99, abs(fract(turn) * 2.0 - 1.0)),
    );
    var paint = vec3f(0.74, 0.77, 0.82) * (1.0 - 0.45 * seam);
    var glow = vec3f(0.0);
    let drive = spectral_blackbody(SHIP_DRIVE_TEMP, g, flags);
    let lamp = blackbody_shift_ratio(SHIP_TEMP, g, flags);

    if (part == PART_RING) {
        paint = vec3f(0.36, 0.39, 0.46);
        // The rings' inner faces glow, coil by coil; a thin line runs along
        // their outer faces.
        let inward = -dot(n.yz, normalize(p.yz + vec2f(1e-6)));
        let at = select(-0.36, 0.2, p.x > -0.08);
        let coil = falling(0.55, 0.80, abs(fract(turn * 4.0) * 2.0 - 1.0));
        let middle = falling(0.02, 0.095, abs(p.x - at));
        glow += drive * vec3f(0.16, 0.50, 1.0)
            * (smoothstep(0.35, 0.9, inward) * (0.45 + 2.6 * coil * middle));
        glow += drive * vec3f(0.2, 0.6, 1.0)
            * (1.6 * falling(-0.95, -0.6, inward) * falling(0.006, 0.012, abs(p.x - at)));
        paint *= 1.0 - 0.35 * smoothstep(0.90, 0.98, abs(fract(turn * 2.0) * 2.0 - 1.0));
    } else if (part == PART_POD) {
        paint = vec3f(0.42, 0.45, 0.50);
        glow += drive * vec3f(0.35, 0.7, 1.0) * (5.0 * falling(-0.835, -0.79, p.x));
    } else {
        // Windows: a row on either side, and the bridge's.
        let row = falling(0.007, 0.012, abs(p.z - 0.028)) * step(-0.5, p.x) * step(p.x, 0.62);
        let cell = falling(0.55, 0.75, abs(fract(p.x * 22.0) * 2.0 - 1.0));
        let bridge = falling(0.009, 0.016, abs(p.z - 0.12)) * smoothstep(0.36, 0.39, p.x);
        glow += lamp * vec3f(1.0, 0.78, 0.45) * (1.9 * max(row * cell, bridge));
    }
    let lit = paint * (0.10 + 0.95 * key + 0.16 * fill + 0.22 * rim) + vec3f(0.5 * gloss);
    return lit * lamp + glow;
}

// ---- The lights along the track ----

// The light of the rows on the straight piece from s0 to s1 of a ray that is
// at `at` (counted from the bubble's centre at the camera's time, in the
// outside's coordinates) for s = 0 and runs along the unit vector d; it has
// come `behind` + s from the camera, and its light arrives shifted by g, in a
// pixel spanning `pixel` radians.
fn track_light(at: vec3f, d: vec3f, s0: f32, s1: f32, behind: f32, g: f32, pixel: f32, flags: u32) -> vec3f {
    let spacing = render.voyage_track.y;
    let axes = track_axes();
    let b = dot(d, axes[0]);
    let steep = max(1.0 - b * b, 1e-4);
    var plain = 0.0;
    var marked = 0.0;
    for (var row = 0u; row < TRACK_ROWS; row++) {
        let turn = (f32(row) + 0.5) * 6.2831853 / f32(TRACK_ROWS);
        let line = render.voyage_track.z * (cos(turn) * axes[1] + sin(turn) * axes[2]);
        let w = at - line;
        // Where the ray passes nearest to the row, and the light there with
        // its neighbours.
        let s = clamp((b * dot(axes[0], w) - dot(d, w)) / steep, s0, min(s1, s0 + 60.0 * spacing));
        let nearest = round((dot(axes[0], w + s * d) + render.voyage_track.x) / spacing);
        for (var i = -1.0; i <= 1.0; i += 1.0) {
            let number = nearest + i;
            let to = w - (number * spacing - render.voyage_track.x) * axes[0];
            let sl = -dot(to, d);
            if (sl <= s0 || sl >= s1) {
                continue;
            }
            let far = max(behind + sl, 1e-3);
            // Gone before it could fill the picture, and in the far haze.
            let fade = smoothstep(0.3, 0.8, far / spacing)
                * (1.0 - smoothstep(0.6, 1.0, far / (TRACK_REACH * spacing)));
            // Never thinner than a pixel, and then dimmer in proportion.
            let size = min(TRACK_LIGHT_RADIUS * spacing, TRACK_LIGHT_ANGLE * far);
            let wide = max(size, 0.8 * pixel * far);
            let q = length(to + sl * d) / wide;
            if (fade <= 0.0 || q > 9.0) {
                continue;
            }
            let thin = size / wide;
            // The halo ends at the cut above.
            let halo = 0.045 * (exp(-0.55 * q) - exp(-0.55 * 9.0));
            let shine = fade * thin * thin * (exp(-q * q) + halo);
            let marker = abs(number - TRACK_MARK * round(number / TRACK_MARK)) < 0.5;
            if (marker) {
                marked += shine;
            } else {
                plain += shine;
            }
        }
    }
    var light = vec3f(0.0);
    if (plain > 1e-5) {
        light += 4.0 * plain * spectral_blackbody(TRACK_TEMP, g, flags);
    }
    if (marked > 1e-5) {
        light += 4.5 * marked * spectral_blackbody(TRACK_MARK_TEMP, g, flags);
    }
    return light;
}

// The unit direction, in the outside's coordinates, pixel p's ray starts in.
fn outside_pixel_direction(p: u32) -> vec3f {
    let px = p % render.width;
    let py = p / render.width;
    let at = env_pixel(px, py);
    let a = (2.0 * ((f32(px) + at.x) / f32(render.width)) - 1.0) * render.tan_half_fov * render.aspect;
    let b = (1.0 - 2.0 * ((f32(py) + at.y) / f32(render.height))) * render.tan_half_fov;
    return normalize((render.forward + a * render.right + b * render.up).yzw);
}

// Every end of a ray is shaded in the compacted pass, because a light may
// stand in front of the ship or the horizon too.
fn env_ends_deferred() -> bool {
    return true;
}

// The colour of pixel p, whose ray ended in class `code` at (x, k), and what
// stars_pixel_alpha says of it.
fn env_end_shade(p: u32, code: u32, x: vec4f, k: vec4f) -> vec4f {
    let flags = render.voyage_flags;
    let pixel = pixel_angle(p);
    var colour = vec3f(0.0);
    var g = 1.0;
    if (code == CLASS_SKY) {
        g = metric_frequency_shift(k);
        colour = env_sky_shade(metric_exit_direction(k), g, pixel);
    } else if (code == CLASS_HULL) {
        colour = ship_shade(x, k, flags);
    }
    if (render.sky != SKY_STARS) {
        // The numbered grid of the validation figures stays as it is, a
        // hull in its flat colour.
        return vec4f(select(colour, class_color(code) / 255.0, code != CLASS_SKY), stars_pixel_alpha(code));
    }
    var seen = 0.0;
    if (render.voyage_track.y > 0.0) {
        let flow = -scene.bg_shift.xyz;
        let sphere = scene.entities[0];
        let d = outside_pixel_direction(p);
        let start = render.origin.yzw;
        // Going back in time by s the ray is at start + s (d + v⃗) as the
        // bubble moves along, and at start + s d for the outside.
        let enters = time_to_sphere(start - sphere.p0.xyz, d + flow, sphere.p2.w, false);
        // A camera among the bent space sees only what lies past it.
        let off = start - sphere.p0.xyz;
        let within = dot(off, off) < sphere.p2.w * sphere.p2.w;
        var light = vec3f(0.0);
        if (!within) {
            light = track_light(off, d, 0.0, enters, 0.0, 1.0, pixel, flags);
        }
        if (code == CLASS_SKY && (within || enters < NO_STEP_CAP)) {
            let out = metric_exit_direction(k);
            let back = time_to_sphere(x.yzw - sphere.p0.xyz, -(out + flow), sphere.p2.w, false);
            if (back < NO_STEP_CAP) {
                // Counted from where it left the bubble, so that f32 keeps
                // the digits of a place near the track.
                let left_at = x.yzw - sphere.p0.xyz - back * (out + flow) + flow * (x.x + back);
                let shift = select(1.0, clamp(g, 0.01, 10000.0), (flags & VOYAGE_DOPPLER) != 0u);
                // The way to there as the outside measures it: light takes
                // longer for it where the bubble's clocks run slow.
                light += track_light(left_at, out, 0.0, NO_STEP_CAP, length(left_at - off), shift, pixel, flags);
            }
        }
        colour += light;
        seen = max(light.r, max(light.g, light.b));
    }
    if (code == CLASS_SKY || code == CLASS_HULL || seen > 0.002) {
        return vec4f(clamp(colour, vec3f(-1000.0), vec3f(4000.0)), 1.0);
    }
    return vec4f(0.0, 0.0, 0.0, stars_pixel_alpha(code));
}
