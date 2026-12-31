// warp-sim sky piece "star sky": the numbered grid of the validation
// figures and the showcase's star sky, as functions of a ray's exit
// direction. Shared by the environment modules (render::shader): the stars
// environment (env_stars.wgsl) paints it on every ray that leaves the scene,
// the desert (env_desert.wgsl) above the horizon at night. Reads the
// integrator's `render` parameters (the camera's pixel size).

// The Milky Way's faint-star density (galaxy_density), as the stars
// environment's fill_density_map writes it, once per renderer, in a
// pipeline of its own.
@group(0) @binding(7) var density_map: texture_2d_array<f32>;

// The numbered sky grid of crates/oracle/src/sky.rs: 10° cells, dark lines
// 0.35° either side of every cell edge, twelve hues by longitude cell,
// checkered by 0.55.
fn near_line(angle: f32) -> bool {
    let m = angle % 10.0;
    return m < 0.35 || 10.0 - m < 0.35;
}

fn sky_color(d: vec3f) -> vec3f {
    let theta = degrees(acos(clamp(d.z, -1.0, 1.0)));
    var phi = degrees(atan2(d.y, d.x));
    if (phi < 0.0) {
        phi += 360.0;
    }
    if (phi >= 360.0) {
        phi -= 360.0;
    }
    if (near_line(theta) || near_line(phi)) {
        return vec3f(20.0);
    }
    var palette = array<vec3f, 12>(
        vec3f(230.0, 25.0, 75.0),
        vec3f(245.0, 130.0, 48.0),
        vec3f(255.0, 225.0, 25.0),
        vec3f(210.0, 245.0, 60.0),
        vec3f(60.0, 180.0, 75.0),
        vec3f(70.0, 240.0, 240.0),
        vec3f(0.0, 130.0, 200.0),
        vec3f(145.0, 30.0, 180.0),
        vec3f(240.0, 50.0, 230.0),
        vec3f(250.0, 190.0, 212.0),
        vec3f(170.0, 255.0, 195.0),
        vec3f(255.0, 250.0, 200.0),
    );
    let lat = min(u32(theta / 10.0), 17u);
    let lon = min(u32(phi / 10.0), 35u);
    var scale = 0.55;
    if ((lat + lon) % 2u == 0u) {
        scale = 1.0;
    }
    return floor(palette[lon % 12u] * scale);
}

// ---- The star sky (render::Sky::Stars) ----
//
// The showcase's sky: stars down to magnitude 15 in about the counts of
// the real sky (star_count), with
// blackbody colours, and a Milky Way band with a bulge and dust lanes. It is
// procedural, a function of the exit direction alone (and of the pixel
// size, which sets how large a star is drawn and how faint a star still
// shows): every camera and every frame paints the same sky, and there is no
// texture to load and no seam to see. It is not the real sky. The one thing
// precomputed is the Milky Way's density of faint stars, which every star
// that might lie near a pixel needs: a cube map of it, computed by the GPU
// once per renderer from the same function as the glow (fill_density_map),
// costs a star four texel reads instead of the Milky Way's noise.
//
// Stars are discs of each pixel's own angular size. A ray samples one
// direction per pixel, so a star smaller than a pixel would be hit by chance;
// each star is a Gaussian of STAR_SIGMA pixels with its flux spread over it.
// On a pinhole camera, a pixel at angle θ off the axis spans δ cos²θ radially
// and δ cos θ across (solid angle δ² cos³θ), where δ is the centre pixel's
// angle. Sizing each pixel's disc by the geometric mean δ cos^(3/2)θ = √(dΩ)
// matches the pixel's solid angle so discs keep constant pixel area and flux
// everywhere on wide views: 100° corners stay well-sampled (~0.46 px across,
// vs ~0.29 px for δ cos²θ) without bloating radially by 1/cos θ (as δ or
// δ cos θ do), accepting mild tangential undersampling only at extreme
// 120°–150° corners (~0.42–0.27 px across). The sky is exposed for
// its radiance, as a camera of fixed f-number is: a star's light per pixel
// grows as the pixels shrink (exposure ∝ 1/dΩ), so a narrow field of view
// shows fainter stars, and a live view's preview, stretched over the full
// image, is the full image blurred and no brighter. Lensing stretches the
// discs into arcs and keeps their surface brightness, as it does for any
// extended source; where it shrinks them below a pixel they are hit by
// chance, which only averaging several rays per pixel removes. A disc ends
// at STAR_REACH standard deviations, faded to zero there, so the brightest
// stars, saturated far out, have no hard rim.
//
// Each magnitude class lives on a grid of cells over the six faces of an
// equi-angular cube map, at most one star per cell, placed at least
// STAR_MARGIN of the cell inside it, whatever the pixel size: a star is in
// the same place in every image, a preview and its full image alike. A pixel
// looks at the cell it lies in, and at its eight neighbours (across a cube
// edge on the next face) when a disc can reach past the margin. A class
// whose discs would reach past the neighbours, cells smaller than a star at
// the centre pixel's size, is left out: at a full-HD 60° view that starts at
// magnitude 11, whose stars show at about 4/255 at the image centre. Off-axis
// pixels keep the same class set via `star_span_reach` so wide views show no
// sudden density ring or GPU warp divergence, even though omitted classes
// would be brighter at 1/cos³θ towards wide corners.

const SKY_GRID: u32 = 0u;
const SKY_STARS: u32 = 1u;
// The star sky, with every captured ray in the colour of the hole that
// swallowed it (integrator.wgsl `captor_color`).
const SKY_CAPTOR: u32 = 2u;
// A picture (render::Sky::Image): the ray stores where it went, and the
// picture pass paints it (sky_image_code.wgsl, sky_image.wgsl).
const SKY_IMAGE: u32 = 3u;

const PI: f32 = 3.14159265;
// The brightest magnitude class and the number of classes; class c holds
// the stars of magnitude STAR_BRIGHTEST + c to STAR_BRIGHTEST + c + 1, so
// the faintest are of magnitude STAR_BRIGHTEST + STAR_CLASSES (15).
const STAR_BRIGHTEST: f32 = -1.0;
const STAR_CLASSES: u32 = 16u;
// A star's standard deviation in camera pixels, the radius its disc ends at
// in standard deviations, and how far inside its cell a star lies, as a
// share of the cell.
const STAR_SIGMA: f32 = 0.75;
const STAR_REACH: f32 = 3.0;
const STAR_MARGIN: f32 = 0.25;
// The magnitude whose star, centred on a pixel of STAR_REFERENCE_PIXEL
// radians (about a 770-row image at a 60° field of view, the demo's canvas
// and poster), fills it to 1 before tone mapping.
const STAR_FULL_PIXEL: f32 = 3.0;
const STAR_REFERENCE_PIXEL: f32 = 1.5e-3;
// Share of the cells of a class that hold a star, before the Milky Way's
// density.
const STAR_CELL_SHARE: f32 = 0.35;
// The magnitudes over which stars go from ignoring the Milky Way (bright,
// near) to following its density (faint, far).
const STAR_CROWDING_FROM: f32 = 3.0;
const STAR_CROWDING_FULL: f32 = 7.0;
// The Milky Way: its pole and its centre, unit vectors in the scene's
// coordinates, and the third axis of that frame (pole × centre). The band
// passes behind the hole of the demo's default view, its bulge just beside.
const GALACTIC_POLE: vec3f = vec3f(-0.54800342, 0.17934658, 0.81702329);
const GALACTIC_CENTRE: vec3f = vec3f(0.31305629, 0.94973339, 0.00149872);
const GALACTIC_EAST: vec3f = vec3f(-0.77568551, 0.25659559, -0.57660272);

// Chris Wellons' lowbias32 integer hash.
fn lowbias32(v: u32) -> u32 {
    var h = v;
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return h;
}

fn hash4(a: u32, b: u32, c: u32, d: u32) -> u32 {
    return lowbias32(a ^ lowbias32(b ^ lowbias32(c ^ lowbias32(d))));
}

// A uniform number in [0, 1) from 24 bits of a hash.
fn unit_float(h: u32) -> f32 {
    return f32(h >> 8u) * (1.0 / 16777216.0);
}

// A direction on the equi-angular cube map: its face and (u, v) in [0, 1]².
struct CubePoint {
    face: u32,
    uv: vec2f,
}

fn cube_point(d: vec3f) -> CubePoint {
    let a = abs(d);
    var face = 0u;
    var p = d.yz;
    var m = a.x;
    if (a.x >= a.y && a.x >= a.z) {
        face = select(1u, 0u, d.x > 0.0);
    } else if (a.y >= a.z) {
        face = select(3u, 2u, d.y > 0.0);
        p = d.zx;
        m = a.y;
    } else {
        face = select(5u, 4u, d.z > 0.0);
        p = d.xy;
        m = a.z;
    }
    let w = atan(p / m) * (4.0 / PI);
    return CubePoint(face, clamp(0.5 * (w + 1.0), vec2f(0.0), vec2f(1.0)));
}

// The unit direction of a point of the cube map (cube_point's inverse).
fn cube_direction(face: u32, uv: vec2f) -> vec3f {
    let q = tan((2.0 * uv - 1.0) * (PI / 4.0));
    switch face {
        case 0u: { return normalize(vec3f(1.0, q.x, q.y)); }
        case 1u: { return normalize(vec3f(-1.0, q.x, q.y)); }
        case 2u: { return normalize(vec3f(q.y, 1.0, q.x)); }
        case 3u: { return normalize(vec3f(q.y, -1.0, q.x)); }
        case 4u: { return normalize(vec3f(q.x, q.y, 1.0)); }
        default: { return normalize(vec3f(q.x, q.y, -1.0)); }
    }
}

// Smooth value noise on the integer lattice, in [0, 1].
fn lattice(c: vec3i) -> f32 {
    return unit_float(hash4(bitcast<u32>(c.x), bitcast<u32>(c.y), bitcast<u32>(c.z), 0x5bd1e995u));
}

fn value_noise(p: vec3f) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let c = vec3i(i);
    let x00 = mix(lattice(c), lattice(c + vec3i(1, 0, 0)), u.x);
    let x10 = mix(lattice(c + vec3i(0, 1, 0)), lattice(c + vec3i(1, 1, 0)), u.x);
    let x01 = mix(lattice(c + vec3i(0, 0, 1)), lattice(c + vec3i(1, 0, 1)), u.x);
    let x11 = mix(lattice(c + vec3i(0, 1, 1)), lattice(c + vec3i(1, 1, 1)), u.x);
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}

// Four octaves of value noise, in [0, 1].
fn fbm(p: vec3f) -> f32 {
    var sum = 0.0;
    var amplitude = 0.5;
    var q = p;
    for (var i = 0u; i < 4u; i++) {
        sum += amplitude * value_noise(q);
        q = q * 2.03 + vec3f(17.1, 31.7, 7.3);
        amplitude *= 0.5;
    }
    return sum / 0.9375;
}

// The Milky Way at a direction: its glow (linear RGB) and the density of
// faint stars there relative to the sky's mean.
struct Galaxy {
    glow: vec3f,
    density: f32,
}

fn galaxy(d: vec3f) -> Galaxy {
    let b = asin(clamp(dot(d, GALACTIC_POLE), -1.0, 1.0));
    let l = atan2(dot(d, GALACTIC_EAST), dot(d, GALACTIC_CENTRE));
    let deg = 180.0 / PI;
    let bd = b * deg;
    let ld = l * deg;
    // A thin disk, thicker and brighter towards the centre, and the bulge,
    // both broken into star clouds.
    let thickness = 3.0 + 4.0 * exp(-(ld * ld) / 1600.0);
    let disk = exp(-(bd * bd) / (thickness * thickness)) * (0.3 + 0.7 * exp(-(ld * ld) / 3600.0));
    let bulge = exp(-(ld * ld + 2.5 * bd * bd) / 196.0);
    let cloud = fbm(d * 6.0) * (0.45 + 0.9 * fbm(d * 24.0 + vec3f(3.7, 6.1, 2.2)));
    let clumps = 0.1 + 2.2 * cloud * cloud;
    // Dust: patchy lanes along the plane, redder light through them.
    let lane = exp(-((bd + 0.6) * (bd + 0.6)) / 6.0);
    let patches = smoothstep(0.35, 0.7, fbm(d * 13.0 + vec3f(5.2, 1.3, 9.1)));
    let tau = 2.4 * lane * patches + 0.9 * disk * smoothstep(0.5, 0.8, fbm(d * 27.0 + vec3f(2.9, 8.4, 3.3)));
    let extinction = exp(-tau * vec3f(1.3, 1.0, 0.75));
    // Faint emission nebulae along the plane.
    let nebula = disk * smoothstep(0.62, 0.85, fbm(d * 17.0 + vec3f(9.7, 4.1, 0.6)));
    let disk_colour = vec3f(1.0, 0.94, 0.86);
    let bulge_colour = vec3f(1.0, 0.78, 0.52);
    let nebula_colour = vec3f(1.0, 0.32, 0.42);
    let glow = (0.06 * disk * clumps * disk_colour + 0.16 * bulge * clumps * bulge_colour
        + 0.035 * nebula * nebula_colour) * extinction;
    let density = (0.45 + 3.0 * disk * clumps + 2.0 * bulge) * exp(-tau);
    return Galaxy(glow, density);
}

// The colour of a blackbody of temperature t (kelvin, 1667 to 25000) in
// linear sRGB, its largest channel 1: the cubic-spline Planckian locus of
// Kang, Moon, Hong, Lee, Cho & Kim (2002), "Design of Advanced
// Color-Temperature Control System for HDTV Applications", J. Korean Phys.
// Soc. 41(6), 865–871 (CrossRef lists no DOI for vol. 41; also US Patent
// 7,024,034, https://patents.google.com/patent/US7024034B2/en, where Kim is
// first inventor, which is why the fit is often cited as "Kim et al. 2002"),
// in CIE 1931 xy, to XYZ, to sRGB (D65).
fn blackbody(t: f32) -> vec3f {
    let k = 1000.0 / t;
    var x: f32;
    if (t <= 4000.0) {
        x = ((-0.2661239 * k - 0.2343589) * k + 0.8776956) * k + 0.179910;
    } else {
        x = ((-3.0258469 * k + 2.1070379) * k + 0.2226347) * k + 0.240390;
    }
    var y: f32;
    if (t <= 2222.0) {
        y = ((-1.1063814 * x - 1.34811020) * x + 2.18555832) * x - 0.20219683;
    } else if (t <= 4000.0) {
        y = ((-0.9549476 * x - 1.37418593) * x + 2.09137015) * x - 0.16748867;
    } else {
        y = ((3.0817580 * x - 5.87338670) * x + 3.75112997) * x - 0.37001483;
    }
    let xyz = vec3f(x / y, 1.0, (1.0 - x - y) / y);
    let rgb = max(vec3f(
        3.2406 * xyz.x - 1.5372 * xyz.y - 0.4986 * xyz.z,
        -0.9689 * xyz.x + 1.8758 * xyz.y + 0.0415 * xyz.z,
        0.0557 * xyz.x - 0.2040 * xyz.y + 1.0570 * xyz.z,
    ), vec3f(0.0));
    return rgb / max(max(rgb.r, rgb.g), rgb.b);
}

// The sRGB encoding of a linear value in [0, 1].
fn srgb_encode(c: vec3f) -> vec3f {
    let low = 12.92 * c;
    let high = 1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3f(0.0031308));
}

// Stars brighter than magnitude m over the whole sky, about as many as the
// real sky has: log10 N = 0.5 m + 0.6 to magnitude 9, then flattening.
fn star_count(m: f32) -> f32 {
    if (m <= 9.0) {
        return pow(10.0, 0.5 * m + 0.6);
    }
    return pow(10.0, 5.1 + 0.38 * (m - 9.0));
}

// The light the star of class c (magnitudes m to m + 1, `share` of the
// cells holding one) in `cell` of `face` (n cells a side) sends into
// direction d, for discs of standard deviation sigma.
fn star_light(face: u32, cell: vec2f, n: f32, c: u32, m: f32, share: f32, most: f32, d: vec3f, sigma: f32) -> vec3f {
    let h = hash4(face, u32(cell.x), u32(cell.y), c);
    let h1 = lowbias32(h ^ 0x68e31da4u);
    let h2 = lowbias32(h1 ^ 0xb5297a4du);
    let at = STAR_MARGIN + (1.0 - 2.0 * STAR_MARGIN) * vec2f(unit_float(h1), unit_float(h2));
    let s = cube_direction(face, (cell + at) / n);
    let chord = length(d - s);
    let reach = STAR_REACH * sigma;
    if (chord >= reach) {
        return vec3f(0.0);
    }
    // Bright stars are near and lie anywhere; faint ones follow the Milky
    // Way (its density at the star, so a star is whole or absent).
    var crowding = 1.0;
    if (m > STAR_CROWDING_FROM) {
        let follows = smoothstep(STAR_CROWDING_FROM, STAR_CROWDING_FULL, m);
        crowding = min(mix(1.0, galaxy_density(face, (cell + at) / n), follows), most);
    }
    if (unit_float(h) >= share * crowding) {
        return vec3f(0.0);
    }
    let h3 = lowbias32(h2 ^ 0x1b873593u);
    let h4 = lowbias32(h3 ^ 0xcc9e2d51u);
    let magnitude = m + unit_float(h3);
    // Mostly F to K stars, some M dwarfs and a few hot blue ones.
    let r = unit_float(h4);
    var t = 3300.0 + 6500.0 * r * r;
    if (r > 0.93) {
        t = 10000.0 + 200000.0 * (r - 0.93);
    }
    let x = chord / reach;
    let window = (1.0 - x * x) * (1.0 - x * x);
    let profile = exp(-0.5 * chord * chord / (sigma * sigma)) * window;
    return pow(10.0, -0.4 * magnitude) * profile * blackbody(min(t, 25000.0));
}

// The cells whose stars can light a pixel in cell `own` of `face`, of n
// cells a side: its own and, `span` deep, its neighbours, a neighbour across
// a cube edge as the cell of the next face there; each as (face, x, y), in
// rows from the lowest. Each cell once: near a corner two neighbours beyond
// the edges can fall in one cell of the next face. Cells on the pixel's own
// face are always distinct.
struct StarCells {
    cells: array<vec3u, 9>,
    count: u32,
}

fn star_cells(face: u32, own: vec2f, n: f32, span: i32) -> StarCells {
    var near: StarCells;
    near.count = 0u;
    for (var dy = -span; dy <= span; dy++) {
        for (var dx = -span; dx <= span; dx++) {
            var f = face;
            var cell = own + vec2f(f32(dx), f32(dy));
            if (any(cell < vec2f(0.0)) || any(cell >= vec2f(n))) {
                // Across a cube edge: the cell of the next face there.
                let next = cube_point(cube_direction(f, (cell + 0.5) / n));
                f = next.face;
                cell = min(floor(next.uv * n), vec2f(n - 1.0));
                let key = vec3u(f, u32(cell.x), u32(cell.y));
                var counted = false;
                for (var k = 0u; k < near.count; k++) {
                    counted = counted || all(near.cells[k] == key);
                }
                if (counted) {
                    continue;
                }
            }
            near.cells[near.count] = vec3u(f, u32(cell.x), u32(cell.y));
            near.count += 1u;
        }
    }
    return near;
}

// Search span and faint-class cutoff reach: keeps both on the largest star
// size (the centre pixel's), so every pixel evaluates the same magnitude
// classes (no pop-in ring across wide views, no extra corner iterations or
// warp divergence) and no star disc is cut off. Shared by `stars_over` and
// `voyage_background_sky`.
fn star_span_reach(reach: f32, sigma_px: f32) -> f32 {
    let centre_reach = STAR_REACH * sigma_px * (2.0 * render.tan_half_fov / f32(render.height));
    return max(reach, centre_reach);
}

// The light of the stars in direction d (a unit vector) over a background
// `glow`, linear RGB before tone mapping, for a pixel spanning `pixel`
// radians (its equal-solid-angle angular width √dΩ). Nowhere are the faint
// ones more than `most` times as dense as on average: where nearly every
// cell has its star, their grid shows unless the Milky Way's own glow is
// over it.
fn stars_over(glow: vec3f, d: vec3f, most: f32, pixel: f32) -> vec3f {
    // This pixel's star standard deviation on the sky.
    let sigma = STAR_SIGMA * pixel;
    let reach = STAR_REACH * sigma;
    let span_reach = star_span_reach(reach, STAR_SIGMA);
    // A star of STAR_FULL_PIXEL centred on a pixel of STAR_REFERENCE_PIXEL
    // fills it to 1; on smaller pixels its flux concentrates into less sky
    // (exposure ∝ 1/pixel² = 1/dΩ), keeping integrated flux invariant.
    let exposure = pow(10.0, 0.4 * STAR_FULL_PIXEL) * (STAR_REFERENCE_PIXEL / pixel) * (STAR_REFERENCE_PIXEL / pixel);
    let point = cube_point(d);
    var stars = vec3f(0.0);
    for (var c = 0u; c < STAR_CLASSES; c++) {
        let m = STAR_BRIGHTEST + f32(c);
        // Stars of the class over the whole sky, and cells per face side
        // so that about STAR_CELL_SHARE of them hold one.
        let count = star_count(m + 1.0) - star_count(m);
        let n = max(1.0, floor(sqrt(count / (6.0 * STAR_CELL_SHARE))));
        let share = count / (6.0 * n * n);
        // The cell's smallest angular size on the equi-angular map is
        // about 1.11 / n. Classes get finer cells as they get fainter.
        let cell_size = 1.11 / n;
        if (span_reach > (1.0 + STAR_MARGIN) * cell_size) {
            break;
        }
        let own = min(floor(point.uv * n), vec2f(n - 1.0));
        // A disc reaches past the margin into the neighbouring cells.
        var span = 0;
        if (span_reach > STAR_MARGIN * cell_size) {
            span = 1;
        }
        let near = star_cells(point.face, own, n, span);
        for (var k = 0u; k < near.count; k++) {
            let cell = near.cells[k];
            stars += star_light(cell.x, vec2f(f32(cell.y), f32(cell.z)), n, c, m, share, most, d, sigma);
        }
    }
    return glow + exposure * stars;
}

// The star sky in direction d (a unit vector) for a pixel spanning `pixel`
// radians, as sRGB values in [0, 1].
fn star_sky(d: vec3f, pixel: f32) -> vec3f {
    return srgb_encode(1.0 - exp(-stars_over(galaxy(d).glow, d, 1e9, pixel)));
}

// Texels a side of each face of the density map, corner-aligned: texel
// (i, j) of a face holds the density at uv = (i, j) / (DENSITY_MAP_SIZE − 1),
// so the texels on a cube edge hold the same directions on both faces and
// the map is continuous across the edges. About 0.18° a texel: the
// density's finest noise is about 0.25° across.
const DENSITY_MAP_SIZE: u32 = 512u;

// The faint-star density of the Milky Way at point uv of a face of the cube
// map, relative to the sky's mean: the density map, interpolated bilinearly.
fn galaxy_density(face: u32, uv: vec2f) -> f32 {
    let last = f32(DENSITY_MAP_SIZE - 1u);
    let x = clamp(uv, vec2f(0.0), vec2f(1.0)) * last;
    let i = min(vec2u(x), vec2u(DENSITY_MAP_SIZE - 2u));
    let f = x - vec2f(i);
    let d00 = textureLoad(density_map, i, face, 0).r;
    let d10 = textureLoad(density_map, i + vec2u(1u, 0u), face, 0).r;
    let d01 = textureLoad(density_map, i + vec2u(0u, 1u), face, 0).r;
    let d11 = textureLoad(density_map, i + vec2u(1u, 1u), face, 0).r;
    return mix(mix(d00, d10, f.x), mix(d01, d11, f.x), f.y);
}

// The Milky Way's pre-baked linear RGB glow from channels .gba of the cube map,
// interpolated bilinearly (4 texture loads instead of 5×4-octave 3D fbm).
fn galaxy_glow(face: u32, uv: vec2f) -> vec3f {
    let last = f32(DENSITY_MAP_SIZE - 1u);
    let x = clamp(uv, vec2f(0.0), vec2f(1.0)) * last;
    let i = min(vec2u(x), vec2u(DENSITY_MAP_SIZE - 2u));
    let f = x - vec2f(i);
    let g00 = textureLoad(density_map, i, face, 0).gba;
    let g10 = textureLoad(density_map, i + vec2u(1u, 0u), face, 0).gba;
    let g01 = textureLoad(density_map, i + vec2u(0u, 1u), face, 0).gba;
    let g11 = textureLoad(density_map, i + vec2u(1u, 1u), face, 0).gba;
    return mix(mix(g00, g10, f.x), mix(g01, g11, f.x), f.y);
}
