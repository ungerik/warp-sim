// warp-sim environment module "wormhole": the skies of the two universes a
// wormhole joins (Showcase Demo 5, `metric::Wormhole`), compiled only for
// wormhole jobs. Concatenated between the metric module and the integrator
// module by render::shader::integrator_source; the interface is described in
// env_stars.wgsl, the star-sky piece (sky_stars.wgsl) comes before it.
//
// A ray that leaves on the near side (CLASS_SKY) sees the showcase's star
// sky with a ringed gas giant and a blue planet, one that leaves on the far
// side (CLASS_FAR_SKY) the scene's destination: one of two skies, or a body
// to arrive at. The skies lie infinitely far away, so they move against the
// wormhole's mouth only as the light's bending makes them: what the mouth
// shows and the rings around it are the traced rays' work. The gas giant is
// a sphere at a finite distance, met by the straight line a ray follows
// once it has left the mouth, so it grows and shifts as the camera flies on.
// The black hole's rays are traced on through its own curved space
// (metric.wgsl, FAR_HOLE), and its disk is Demo 2's (accretion_disk.wgsl).
//
// With the numbered grid as the sky, the near side is the validation
// figures' grid and the far side the same grid in other colours
// (oracle::sky::far_sky_color).

// A pixel's footprint on the sky. A wormhole's mouth shows a whole sky, and
// its rim every direction again and again, each image thinner than the last:
// there one pixel covers a wide strip of the sky, and detail finer than that
// would flicker. So the clouds' noise fades to its mean and the edges soften
// with the footprint, estimated from the ray's impact parameter
// b = r |k⃗_⊥|/|kᵗ|, which it keeps along its way: a ray with b near the
// throat's ρ winds about the throat by an angle of about c ln(1/δ),
// δ = |1 − b/ρ|, c = 1/√(ρ r″(throat)), and one that runs through the tunnel
// by 2a/(ρ √(2δ)) more, so a pixel's width is stretched on the sky by the
// derivative of the two. A ray that starts out away from the mouth never comes
// nearer to it than the camera, whatever its b: it counts as the ray that
// starts sideways, b = r at the camera, and only what is left of the tunnel
// ahead of a camera inside it winds the ray.

// Whether the ray set out away from the mouth, and so never passed it.
fn set_out_outward(ray: ptr<function, Ray>) -> bool {
    let far = ((*ray).status & STATUS_FAR_SIDE) != 0u;
    return far == metric_starts_far()
        && (*ray).min_radius >= length(render.origin.yzw) * (1.0 - 1e-5);
}

// How far apart on the sky, in radians, two rays one pixel apart end.
fn sky_footprint(ray: ptr<function, Ray>) -> f32 {
    let p = scene.entities[WORMHOLE_SLOT].p0;
    let pixel = 2.0 * render.tan_half_fov / f32(render.height);
    let radius = length((*ray).x.yzw);
    let n = (*ray).x.yzw / radius;
    let across = length((*ray).k.yzw - dot(n, (*ray).k.yzw) * n);
    let r = wormhole_profile(radius - p.x).x;
    var energy = abs((*ray).k.x);
    // The impact parameter of the rays that wind without end, and how fast
    // those beside them do.
    var critical = p.x;
    var winding = 1.0;
    let distance = length(render.origin.yzw);
    let camera = wormhole_profile(distance - p.x).x;
    var sideways = camera;
    if (is_bounce()) {
        // With a mass the light circles outside the throat, and what a ray
        // keeps is r |k⃗_⊥| over its energy, not over |kᵗ|.
        let at = bounce_potential(radius - p.x, r);
        energy = abs(at.x * (*ray).k.x - at.y * dot(n, (*ray).k.yzw));
        let c = bounce_critical();
        critical = c.x;
        winding = c.y;
        sideways = camera / sqrt(max(bounce_f(distance - p.x, camera), 1e-4));
    } else if (p.w != 0.0) {
        // r″ = 4/(π² M) where the film's mouth begins to open.
        winding = sqrt(2.4674011 * p.z / p.x);
    }
    let b = r * across / energy;
    var off = max(abs(1.0 - b / critical), 1e-5);
    var nearest = max(b, p.x);
    // How much of the tunnel, −a < l < a, a ray with b < ρ runs through.
    var through = clamp(distance - p.x, 0.0, p.y) + p.y;
    if (set_out_outward(ray)) {
        off = max(off, sideways / critical - 1.0);
        nearest = camera;
        through = 2.0 * p.y - through;
    }
    // Only the rays with b < ρ go through the tunnel.
    let tunnel = select(0.0, through / (p.x * pow(2.0 * off, 1.5)), b < p.x);
    // Far off the rim both terms fall away as the light's bending does.
    let bend = (winding / off + tunnel) * p.x / nearest;
    return pixel * (1.0 + bend * camera / p.x);
}

// The star-sky piece's fbm whose features finer than `footprint` (in the
// units of p) fade to their mean.
fn soft_fbm(p: vec3f, footprint: f32) -> f32 {
    var sum = 0.0;
    var amplitude = 0.5;
    var q = p;
    var width = footprint;
    for (var i = 0u; i < 4u; i++) {
        let kept = 1.0 - smoothstep(0.25, 0.9, width);
        if (kept > 0.0) {
            sum += amplitude * mix(0.5, value_noise(q), kept);
        } else {
            sum += amplitude * 0.5;
        }
        q = q * 2.03 + vec3f(17.1, 31.7, 7.3);
        width *= 2.03;
        amplitude *= 0.5;
    }
    return sum / 0.9375;
}

fn env_wormhole_footprint(ray: ptr<function, Ray>) -> f32 {
    return sky_footprint(ray);
}

// The scene's destination (render::Destination::code).
const DESTINATION_NEBULA: u32 = 0u;
const DESTINATION_DEEP_SKY: u32 = 1u;
const DESTINATION_GAS_GIANT: u32 = 2u;
const DESTINATION_BLACK_HOLE: u32 = 3u;

fn destination() -> u32 {
    return u32(scene.entities[WORMHOLE_SLOT].p1.y);
}

// A ray's way on the far side in the flat coordinates there
// (metric::destination), for the bodies on it, as two straight pieces: from a
// camera there along `first` for `reach` to the ray's point nearest the mouth
// (0 if it starts away from the mouth or comes through it), and on from
// `origin` in its direction on the sky. A ray that a camera there sends through
// the mouth has the first piece only: it ends on the near side.
struct FarLine {
    camera: vec3f,
    first: vec3f,
    reach: f32,
    origin: vec3f,
}

// The mouth bends light within a few throat radii, where the space is not
// flat, and the pieces are its asymptotes: they fit where the bending is weak
// and put a strongly bent ray on the line it leaves along.
fn far_line(ray: ptr<function, Ray>, d: vec3f, far: bool) -> FarLine {
    let throat = scene.entities[WORMHOLE_SLOT].p0.x;
    let radius = length((*ray).x.yzw);
    let p = (*ray).x.yzw * (wormhole_profile(radius - throat).x / radius);
    let nearest = p - dot(p, d) * d;
    let distance = length(render.origin.yzw);
    let away = render.origin.yzw / distance;
    let camera = away * wormhole_profile(distance - throat).x;
    if (scene.entities[WORMHOLE_SLOT].p1.x == 0.0) {
        return FarLine(camera, d, 0.0, nearest);
    }
    // The line it leaves along misses a camera near the throat, where it
    // joins on to the rays that come through; farther out it starts there.
    let clear_of_mouth = smoothstep(1.0, 4.0, length(camera) / throat);
    if (set_out_outward(ray)) {
        return FarLine(camera, d, 0.0, mix(nearest + dot(camera, d) * d, camera, clear_of_mouth));
    }
    // The ray stays in one plane and keeps its impact parameter, the sine of
    // its angle to the radius times the distance: so it left the camera.
    let miss = length(nearest);
    let sine = min(miss / length(camera), 1.0);
    let cosine = sqrt(1.0 - sine * sine);
    var spin = cross(nearest, d);
    if (!far) {
        // The near side's coordinates are the far one's mirrored along x
        // (metric::Wormhole), which turns an axis of rotation round but for x.
        spin = vec3f(spin.x, -spin.y, -spin.z);
    }
    let sideways = cross(spin / max(length(spin), 1e-12), away);
    let first = sine * sideways - cosine * away;
    let reach = cosine * length(camera);
    let weak = clear_of_mouth * smoothstep(1.1, 1.6, miss / throat);
    return FarLine(camera, first, reach, mix(nearest, camera + reach * first, weak));
}

// The far side has the near one's star field without its Milky Way's glow.
const FAR_CROWDING: f32 = 1.5;

fn env_wormhole_sky(ray: ptr<function, Ray>, far: bool, pixel: f32) -> vec3f {
    let d = metric_exit_direction((*ray).k);
    if (render.sky != SKY_STARS) {
        if (far) {
            return far_sky_color(d) / 255.0;
        }
        return sky_color(d) / 255.0;
    }
    let centre_pixel = 2.0 * render.tan_half_fov / f32(render.height);
    var footprint = 0.0;
    // The place the ray is seen from, for the plane it moves in.
    var place = (*ray).x.yzw;
    var line = FarLine(vec3f(0.0), vec3f(0.0), 0.0, vec3f(0.0));
    if (FAR_HOLE && at_hole) {
        footprint = (*ray).trapped;
        place += scene.entities[WORMHOLE_SLOT].p2.xyz;
    } else {
        footprint = sky_footprint(ray);
        line = far_line(ray, d, far);
    }
    footprint = min(footprint, 6.2831853);
    // Stars in a sky shrunk below the pixels: fewer of them would hit a
    // pixel's centre, each at full brightness, so they dim instead, and go
    // before single ones would sparkle.
    let dimmed = min(2.0 * centre_pixel / footprint, 1.0)
        * (1.0 - smoothstep(8.0, 24.0, footprint / centre_pixel));
    // Each side has its own part of the star field.
    var stars = stars_over(vec3f(0.0), select(NEAR_SKY * d, vec3f(d.z, -d.x, -d.y), far), select(1e9, FAR_CROWDING, far), pixel);
    if (far) {
        // As many again, laid over the first at an angle.
        stars += stars_over(vec3f(0.0), NEAR_SKY * d.yzx, FAR_CROWDING, pixel);
    }
    stars *= dimmed;
    // The bending stretches a pixel along the plane the ray moves in, not
    // across it: a pixel wide on the sky is an arc, and sees the mean of it.
    let normal = cross(place, (*ray).k.yzw);
    let along = cross(normal / max(length(normal), 1e-12), d);
    // Pieces of one width side by side, the middle one on d; the outermost two
    // are cut where the arc ends and count as much as is left of them. So a
    // new pair starts from nothing where the arc outgrows the others: a
    // number of pieces that jumped would show as a shear in every edge, along
    // a circle round the mouth that wanders as the camera moves.
    let part = min(footprint, max(2.0 * centre_pixel, footprint / SKY_PARTS));
    let pairs = ceil(0.5 * (footprint / part - 1.0) - 1e-3);
    var light = vec3f(0.0);
    for (var i = -pairs; i <= pairs; i += 1.0) {
        let from_edge = max((i - 0.5) * part, -0.5 * footprint);
        let to_edge = min((i + 0.5) * part, 0.5 * footprint);
        let turn = 0.5 * (from_edge + to_edge);
        light += (to_edge - from_edge) * universe(line, cos(turn) * d + sin(turn) * along, part, far, stars);
    }
    light /= footprint;
    // The giant in front of the mouth, or of the sky beside it.
    if (destination() == DESTINATION_GAS_GIANT && line.reach > 0.0) {
        let before = banded_giant(line.camera, line.first, line.reach, centre_pixel, fold_over_ring(line, d));
        light = before.rgb + before.a * light;
    }
    return srgb_encode(1.0 - exp(-light));
}

// The most directions one pixel's arc of the sky is sampled in.
const SKY_PARTS: f32 = 9.0;

// One universe's light from direction d, `footprint` wide, over its stars'.
fn universe(line: FarLine, d: vec3f, footprint: f32, far: bool, stars: vec3f) -> vec3f {
    if (far) {
        switch destination() {
            case DESTINATION_DEEP_SKY, DESTINATION_BLACK_HOLE: {
                return deep_sky(d, footprint) + 1.9 * stars;
            }
            case DESTINATION_GAS_GIANT: {
                let giant = banded_giant(line.origin, d, 1e9 * scene.entities[WORMHOLE_SLOT].p0.x, footprint, fold_over_ring(line, d));
                return giant.rgb + giant.a * (deep_sky(d, footprint) + 1.6 * stars);
            }
            default: {
                return far_universe(d, footprint, 1.9 * stars);
            }
        }
    }
    // The near side's star field has the Milky Way's centre behind the mouth.
    let planet = ringed_planet(d, footprint);
    let home = home_planet(d, footprint);
    let beyond = 1.5 * galaxy(NEAR_SKY * d).glow + 1.4 * stars;
    return planet.rgb + planet.a * (home.rgb + home.a * beyond);
}

// The numbered grid of the far side, as 8-bit values.
fn far_sky_color(d: vec3f) -> vec3f {
    let c = vec3u(sky_color(d));
    if (all(c == vec3u(20u))) {
        return vec3f(235.0, 235.0, 245.0);
    }
    let grey = (c.r * 3u + c.g * 6u + c.b) / 10u;
    let ground = vec3u(10u, 16u, 60u) + grey * vec3u(25u, 30u, 60u) / 100u;
    return vec3f((c + 2u * ground) / 3u);
}

// The scene's directions in the star sky's frame, a rotation.
const NEAR_SKY: mat3x3f = mat3x3f(
    vec3f(-0.07991912, -0.92540405, 0.37045956),
    vec3f(0.31372114, 0.32941072, 0.89054344),
    vec3f(-0.94614586, 0.18739245, 0.26399260),
);

// Wormhole scenes ask env_wormhole_sky.
fn env_sky(d: vec3f, g: f32, pixel: f32) -> vec3f {
    return vec3f(0.0);
}

// ---- The near side's ringed gas giant ----
//
// A sphere of radius PLANET_RADIUS at unit distance along PLANET_AT, with
// flat rings between PLANET_RING.x and .y planet radii about PLANET_AXIS, lit
// from PLANET_SUN; each casts its shadow on the other.
const PLANET_AT: vec3f = vec3f(-0.84513673, -0.50911851, -0.16291792);
const PLANET_RADIUS: f32 = 0.115;
const PLANET_AXIS: vec3f = vec3f(0.41874564, -0.13958188, 0.89731209);
const PLANET_SUN: vec3f = vec3f(0.30167899, 0.85475714, 0.42235059);
const PLANET_RING: vec2f = vec2f(1.24, 2.27);

// How much of the light the rings stop at r planet radii from the axis:
// ringlets, thin inside, with a dark gap at two thirds of the way (Cassini's
// division). `blur` is the width of a pixel there, in planet radii.
fn ring_opacity(r: f32, blur: f32) -> f32 {
    let inside = smoothstep(PLANET_RING.x - blur, PLANET_RING.x + 0.05 + blur, r)
        * (1.0 - smoothstep(PLANET_RING.y - 0.02 - blur, PLANET_RING.y + blur, r));
    if (inside <= 0.0) {
        return 0.0;
    }
    let gap = smoothstep(0.0, 0.035 + blur, abs(r - 1.98) - 0.03);
    let dense = mix(0.35, 0.95, smoothstep(1.4, 1.6, r));
    // Ringlets narrower than a pixel fade to their mean.
    let fine = 1.0 - smoothstep(0.004, 0.02, blur);
    let coarse = 1.0 - smoothstep(0.02, 0.1, blur);
    let ringlets = 1.0 + 0.35 * coarse * (value_noise(vec3f(14.0 * r, 0.5, 0.5)) - 0.5)
        + 0.5 * fine * (value_noise(vec3f(70.0 * r, 7.5, 0.5)) - 0.5);
    return clamp(inside * gap * dense * ringlets, 0.0, 0.97);
}

// The light of the planet and its rings along d, and in .a the share of the
// sky's light that passes them; `pixel` is the footprint.
fn ringed_planet(d: vec3f, pixel: f32) -> vec4f {
    let along = dot(d, PLANET_AT);
    // The rings end 15.3° from the centre.
    if (along < 0.955) {
        return vec4f(0.0, 0.0, 0.0, 1.0);
    }
    var light = vec3f(0.0);
    var clear = 1.0;

    let miss = length(d * along - PLANET_AT);
    let disc = 1.0 - smoothstep(PLANET_RADIUS - pixel, PLANET_RADIUS + pixel, miss);
    let depth = sqrt(max(PLANET_RADIUS * PLANET_RADIUS - miss * miss, 0.0));
    if (disc > 0.0) {
        let n = normalize(d * (along - depth) - PLANET_AT);
        // Cloud bands along the latitudes, their edges stirred by eddies.
        let latitude = dot(n, PLANET_AXIS);
        let eddies = soft_fbm(n * vec3f(7.0, 7.0, 16.0), 16.0 * pixel / PLANET_RADIUS) - 0.5;
        let y = latitude + 0.045 * eddies;
        let band = 0.5 + 0.5 * sin(23.0 * y + 2.5 * sin(9.0 * y));
        let thin = value_noise(vec3f(46.0 * y, 3.1, 8.7));
        var tint = mix(vec3f(0.62, 0.40, 0.22), vec3f(1.0, 0.84, 0.60), 0.65 * band + 0.35 * thin);
        tint = mix(tint, vec3f(0.55, 0.60, 0.62), smoothstep(0.72, 0.98, abs(latitude)));
        // The rings' shadow: where the way to the sun crosses their plane.
        let climb = -latitude / dot(PLANET_SUN, PLANET_AXIS);
        var sunlight = smoothstep(-0.06, 0.25, dot(n, PLANET_SUN)) * max(dot(n, PLANET_SUN), 0.0);
        if (climb > 0.0) {
            // Towards the limb a pixel covers more and more of the ground.
            let ground = min(pixel / max(depth, 0.1 * PLANET_RADIUS), 0.3);
            sunlight *= 1.0 - 0.8 * ring_opacity(length(n + climb * PLANET_SUN), 0.02 + ground);
        }
        light = 1.5 * disc * sunlight * tint;
        clear = 1.0 - disc;
    }

    let across = dot(d, PLANET_AXIS);
    let reach = dot(PLANET_AT, PLANET_AXIS) / across;
    if (reach > 0.0 && abs(across) > 1e-4) {
        let q = (d * reach - PLANET_AT) / PLANET_RADIUS;
        let blur = min(pixel / (PLANET_RADIUS * abs(across)), 0.5);
        var opacity = ring_opacity(length(q), blur);
        // Behind the planet's disc unless it lies in front.
        if (reach > along) {
            opacity *= 1.0 - disc;
        }
        // The planet's shadow on the rings.
        let sunward = dot(q, PLANET_SUN);
        let off_axis = length(q - sunward * PLANET_SUN);
        let lit = select(1.0, smoothstep(0.97, 1.03, off_axis), sunward < 0.0);
        let shine = mix(vec3f(0.80, 0.62, 0.44), vec3f(1.0, 0.90, 0.74), smoothstep(1.4, 2.2, length(q)));
        light = light * (1.0 - opacity) + 1.1 * opacity * (0.02 + 0.98 * lit) * shine;
        clear *= 1.0 - opacity;
    }
    return vec4f(light, clear);
}

// ---- The near side's blue planet ----
//
// Behind a camera that flies at the mouth, so that a look back from the far
// side has a home to find in the ball: a sphere at unit distance along
// HOME_AT, lit from the gas giant's sun.
const HOME_AT: vec3f = vec3f(0.88336, -0.46176, -0.08031);
const HOME_RADIUS: f32 = 0.26;

// The blue planet's light along d, and in .a the share of the sky's light
// that passes it; `pixel` is the footprint.
fn home_planet(d: vec3f, pixel: f32) -> vec4f {
    let along = dot(d, HOME_AT);
    // The haze ends 17.5° from the centre.
    if (along < 0.95) {
        return vec4f(0.0, 0.0, 0.0, 1.0);
    }
    let miss = length(d * along - HOME_AT);
    let disc = 1.0 - smoothstep(HOME_RADIUS - pixel, HOME_RADIUS + pixel, miss);
    let depth = sqrt(max(HOME_RADIUS * HOME_RADIUS - miss * miss, 0.0));
    let n = normalize(d * (along - depth) - HOME_AT);
    let sun = dot(n, PLANET_SUN);
    let day = smoothstep(-0.08, 0.3, sun) * (0.25 + 0.75 * max(sun, 0.0));
    let fine = pixel / HOME_RADIUS;
    let land = smoothstep(0.51, 0.56, soft_fbm(2.3 * n + vec3f(3.7, 1.9, 6.4), 2.3 * fine));
    let swirl = vec3f(soft_fbm(3.0 * n, 3.0 * fine), soft_fbm(3.0 * n + 5.2, 3.0 * fine), 0.0) - 0.5;
    let clouds = smoothstep(0.50, 0.72, soft_fbm(4.2 * n + 2.4 * swirl, 9.0 * fine));
    var tint = mix(vec3f(0.015, 0.09, 0.30), vec3f(0.16, 0.20, 0.07), land);
    tint = mix(tint, vec3f(0.95), clouds);
    // The air: a blue veil towards the limb, and a thin glow beyond it.
    let limb = smoothstep(0.55, 1.0, miss / HOME_RADIUS);
    tint = mix(tint, vec3f(0.25, 0.52, 1.0), 0.6 * limb * limb);
    let haze = (1.0 - disc) * exp(-max(miss - HOME_RADIUS, 0.0) / 0.009);
    let light = 1.7 * disc * day * tint + 0.5 * haze * day * vec3f(0.25, 0.52, 1.0);
    return vec4f(light, 1.0 - disc);
}

// ---- The far side, nebula: clouds of glowing gas and a spiral galaxy ----

const FAR_GALAXY_AT: vec3f = vec3f(-0.91242113, 0.35093120, 0.21055872);
// The galaxy's plane: its long axis on the sky and the one across it,
// foreshortened.
const FAR_GALAXY_LONG: vec3f = vec3f(0.37564017, 0.92233077, 0.09055611);
const FAR_GALAXY_SHORT: vec3f = vec3f(-0.16242582, 0.16171962, -0.97337794);

// Where its gas has gathered: directions, and how far each cloud reaches in
// radians. The rest of the sky is all but empty.
const GAS_CLOUDS: u32 = 5u;
const GAS_AT = array<vec4f, 5>(
    vec4f(-0.86, -0.44, 0.24, 0.52),
    vec4f(-0.78, 0.40, -0.48, 0.44),
    vec4f(0.52, -0.58, 0.63, 0.60),
    vec4f(0.35, 0.80, 0.49, 0.50),
    vec4f(0.62, 0.05, -0.78, 0.55),
);

// The light of the far universe's gas and galaxy over its stars', linear RGB.
// Glowing gas as telescopes show it: soft clouds, reddish from hydrogen and
// paler blue-green where hot stars light their hearts, thin enough for the
// stars to shine through, with lanes of dust that dim what is behind them.
fn far_universe(d: vec3f, footprint: f32, stars: vec3f) -> vec3f {
    // Bent only a little: strong stirring makes marble of the clouds.
    let stir = vec3f(value_noise(2.3 * d + 1.7), value_noise(2.3 * d + 9.2), value_noise(2.3 * d + 17.1)) - 0.5;
    let p = d + 0.16 * stir;
    let coarse = soft_fbm(3.1 * p + vec3f(4.2, 0.3, 7.7), 3.3 * footprint);
    let fine = soft_fbm(23.0 * p + vec3f(2.9, 8.1, 5.3), 25.0 * footprint);
    let veins = soft_fbm(6.7 * p + vec3f(12.1, 5.5, 2.4), 7.2 * footprint);
    // How deep inside a cloud, and how near its heart.
    var inside = 0.0;
    var heart = 0.0;
    for (var i = 0u; i < GAS_CLOUDS; i++) {
        let away = length(d - normalize(GAS_AT[i].xyz) + 0.5 * GAS_AT[i].w * stir) / GAS_AT[i].w;
        inside = max(inside, exp(-1.3 * away * away));
        heart = max(heart, exp(-3.4 * away * away));
    }
    let density = 0.50 * coarse + 0.28 * veins + 0.22 * fine;
    let cloud = inside * smoothstep(0.33, 0.72, density + 0.10 * inside);
    // Faint bright rims, where one layer of gas runs into another.
    let rim = pow(1.0 - min(abs(2.0 * veins - 1.0) * 2.2, 1.0), 2.0) * (0.4 + 1.2 * fine);
    let glow = cloud * (0.25 + 1.0 * cloud + 0.6 * rim);
    let lanes = smoothstep(0.47, 0.68, 0.45 * veins + 0.27 * coarse + 0.28 * fine);
    // Dust takes blue light first.
    let through = exp(-1.7 * lanes * smoothstep(0.05, 0.5, inside) * vec3f(0.75, 1.0, 1.3));
    var light = vec3f(0.0028, 0.0032, 0.0050)
        + 0.27 * glow * mix(vec3f(0.62, 0.25, 0.24), vec3f(0.44, 0.50, 0.53), 0.9 * heart * smoothstep(0.30, 0.65, coarse))
        + 0.12 * heart * heart * cloud * vec3f(0.85, 0.72, 0.64);

    // The galaxy, on the plane touching the sky at its centre.
    let along = dot(d, FAR_GALAXY_AT);
    if (along > 0.8) {
        let q = vec2f(dot(d, FAR_GALAXY_LONG), dot(d, FAR_GALAXY_SHORT) * 1.9) / (0.30 * along);
        let r = length(q);
        let fade = 1.0 - smoothstep(0.75, 1.25, r);
        // Two logarithmic arms, broken into star clouds.
        let turn = atan2(q.y, q.x) - 3.4 * log(max(r, 0.02));
        let clumps = soft_fbm(vec3f(9.0 * q, 2.6), 40.0 * footprint);
        let arm = pow(max(0.5 + 0.5 * cos(2.0 * turn + 2.2 * (clumps - 0.5)), 0.0), 2.2);
        let disk = exp(-3.0 * r) * fade * (0.16 + 1.5 * arm * (0.35 + 1.3 * clumps));
        let nurseries = arm * fade * smoothstep(0.58, 0.8, clumps) * exp(-2.0 * r);
        let core = exp(-r * r * 60.0) + 0.45 * exp(-10.0 * r);
        light += 1.5 * disk * mix(vec3f(1.0, 0.80, 0.58), vec3f(0.55, 0.72, 1.0), smoothstep(0.1, 0.55, r))
            + 0.9 * nurseries * vec3f(1.0, 0.35, 0.50)
            + 2.4 * core * vec3f(1.0, 0.82, 0.58);
    }
    return (light + stars) * through;
}

// ---- The far side, deep sky: dark, with two small nebulae; behind the giant
// and the black hole too ----

// A cloud of glowing gas around `at`, about `size` radians across: ragged,
// brightest inside, veined with dust. The amounts of its two glows.
fn small_nebula(d: vec3f, at: vec3f, size: f32, footprint: f32) -> vec2f {
    let along = dot(d, at);
    if (along < 1.0 - 1.9 * size * size) {
        return vec2f(0.0);
    }
    let q = (d - at) / size;
    let width = footprint / size;
    let stir = vec3f(value_noise(1.3 * q + 3.1), value_noise(1.3 * q + 11.7), value_noise(1.3 * q + 23.9)) - 0.5;
    let broad = soft_fbm(1.1 * q + 1.5 * stir + 5.3, 2.0 * width);
    let fine = soft_fbm(3.2 * q + 2.2 * stir + 2.4 * broad, 6.0 * width);
    let grain = soft_fbm(9.0 * q + 3.0 * stir + 3.0 * fine, 16.0 * width);
    // Thins out with the distance from its heart, unevenly.
    let r = length(q * vec3f(1.0, 0.85, 1.25) + 0.9 * stir);
    let body = exp(-2.6 * r * r) * smoothstep(0.22, 0.75, 0.6 * broad + 0.4 * fine);
    let wisps = 0.45 + 1.5 * smoothstep(0.42, 0.78, 0.55 * fine + 0.45 * grain);
    let dust = exp(-3.2 * smoothstep(0.50, 0.72, 0.6 * fine + 0.4 * broad) * exp(-1.5 * r * r));
    return vec2f(body * wisps, 1.6 * body * body * wisps) * dust;
}

const ROSE_NEBULA_AT: vec3f = vec3f(-0.84615, -0.42308, 0.32390);
const BLUE_NEBULA_AT: vec3f = vec3f(-0.77190, 0.56614, -0.28931);

fn deep_sky(d: vec3f, footprint: f32) -> vec3f {
    let rose = small_nebula(d, ROSE_NEBULA_AT, 0.40, footprint);
    let blue = small_nebula(d, BLUE_NEBULA_AT, 0.24, footprint);
    // Just enough glow, in one broad band, for the rings round the mouth to
    // have something to bend.
    let height = dot(d, vec3f(0.30, 0.55, 0.78));
    let band = exp(-height * height * 14.0) * (0.3 + 1.4 * soft_fbm(3.1 * d + 8.8, 3.1 * footprint));
    return vec3f(0.0022, 0.0028, 0.0050)
        + 0.020 * band * vec3f(0.62, 0.74, 1.0)
        + 0.42 * rose.x * vec3f(0.78, 0.17, 0.20) + 0.75 * rose.y * vec3f(1.0, 0.50, 0.36)
        + 0.30 * blue.x * vec3f(0.14, 0.36, 0.80) + 0.60 * blue.y * vec3f(0.45, 0.80, 1.0);
}

// ---- The far side's banded gas giant, to arrive at ----
//
// A giant of Jupiter's kind but not Jupiter: dark teal and burnt-red belts
// between amber zones, a turquoise storm with a white collar and a train of
// small ones, a thin ring, and a moon whose shadow falls on the clouds.
// Its centre is the scene's p2 (metric::destination::GAS_GIANT_AT), lengths
// below are in its radii. A picture, not a simulation: noise stirred by
// noise, drawn out along the latitudes.

const GIANT_RADIUS: f32 = 13.0; // throat radii, GAS_GIANT_RADIUS
const GIANT_SUN: vec3f = vec3f(-0.10021, -0.90190, 0.42015);
// The axis, and the two directions of longitude 0° (towards the arriving
// camera) and 90°. The mouth hangs over the ring beside the planet, and the
// flight along −x leaves it 9° steeper than the plane of the equator, down to
// close above the ring.
const GIANT_AXIS: vec3f = vec3f(0.15994, -0.19993, 0.96667);
const GIANT_ZERO: vec3f = vec3f(0.98713, 0.03240, -0.15663);
const GIANT_EAST: vec3f = vec3f(0.0, 0.97927, 0.20254);
// The ring's inner and outer edge, in the giant's radii.
const GIANT_RING: vec2f = vec2f(1.28, 1.55);
// Just ahead of the mouth, so that a camera coming out has it and its shadow
// on the clouds before it.
const MOON_AT: vec3f = vec3f(-0.65, -1.10, 0.10);
const MOON_RADIUS: f32 = 0.044;

// How far along d from `origin` the sphere is met, or −1; and how near its
// centre the line passes, in its radii.
fn sphere_met(origin: vec3f, d: vec3f, centre: vec3f, radius: f32) -> vec2f {
    let q = centre - origin;
    let along = dot(q, d);
    let miss = length(q - along * d);
    if (along <= 0.0) {
        return vec2f(-1.0, 1e9);
    }
    return vec2f(along - sqrt(max(radius * radius - miss * miss, 0.0)), miss / radius);
}

// One storm: how far `n` lies inside the oval around longitude and latitude
// `at` (sines), 1 at its centre, 0 on its edge and below outside.
fn oval(lon: f32, lat: f32, at: vec2f, size: vec2f) -> f32 {
    let across = atan2(sin(lon - at.x), cos(lon - at.x));
    return 1.0 - length(vec2f(across, lat - at.y) / size);
}

// The clouds' colour at the point n of the unit sphere, a pixel there
// `width` wide.
fn giant_clouds(n: vec3f, width: f32) -> vec3f {
    let up = dot(n, GIANT_AXIS);
    var lon = atan2(dot(n, GIANT_EAST), dot(n, GIANT_ZERO));
    var lat = up;
    // The great storm turns the clouds round with it.
    let eye_at = vec2f(-1.50, 0.30);
    let eye_size = vec2f(0.27, 0.105);
    let eye = oval(lon, lat, eye_at, eye_size);
    let swirl = 2.6 * smoothstep(-0.9, 0.6, eye);
    let rel = (vec2f(lon, lat) - eye_at) / eye_size;
    let turned = vec2f(cos(swirl) * rel.x - sin(swirl) * rel.y, sin(swirl) * rel.x + cos(swirl) * rel.y);
    let near_eye = smoothstep(-1.1, 0.0, eye);
    lon = mix(lon, eye_at.x + turned.x * eye_size.x, near_eye);
    lat = mix(lat, eye_at.y + turned.y * eye_size.y, near_eye);
    // Winds: each latitude blows at its own speed, which shears the eddies.
    let wind = lon + 0.8 * sin(7.0 * lat) + 0.22 * sin(19.0 * lat + 1.0);
    let shear = 1.0 + abs(5.6 * cos(7.0 * lat) + 4.2 * cos(19.0 * lat + 1.0));
    let ring = sqrt(max(1.0 - lat * lat, 0.0));
    let p = vec3f(ring * cos(wind), ring * sin(wind), lat);
    let w1 = soft_fbm(p * vec3f(2.6, 2.6, 9.0) + 3.7, max(9.0, 2.6 * shear) * width);
    let w2 = soft_fbm(p * vec3f(7.0, 7.0, 24.0) + 4.2 * w1 + 1.9, max(28.0, 11.0 * shear) * width);
    let w3 = soft_fbm(p * vec3f(19.0, 19.0, 62.0) + 5.5 * w2 + 8.3, max(90.0, 34.0 * shear) * width);
    let y = lat + 0.085 * (w1 - 0.5) + 0.060 * (w2 - 0.5) + 0.018 * (w3 - 0.5);
    // Belts and zones of uneven width, the same all the way round.
    let belts = 0.55 * value_noise(vec3f(8.7 * y + 20.0, 2.5, 7.5)) + 0.45 * value_noise(vec3f(21.0 * y + 40.0, 5.5, 1.5));
    let thin = value_noise(vec3f(44.0 * y + 60.0, 8.5, 3.5));
    let zone = smoothstep(0.38, 0.62, belts + 0.22 * (thin - 0.5));
    let which = smoothstep(0.35, 0.65, value_noise(vec3f(4.1 * y + 9.0, 1.5, 4.5)));
    let belt = mix(vec3f(0.27, 0.075, 0.030), vec3f(0.035, 0.125, 0.140), which);
    let pearl = mix(vec3f(0.78, 0.53, 0.29), vec3f(0.60, 0.64, 0.50), which);
    var c = mix(belt, pearl, zone);
    // Festoons and mottling.
    c *= 0.45 + 1.1 * w2;
    c = mix(c, vec3f(0.90, 0.80, 0.62), 0.55 * smoothstep(0.54, 0.72, w3) * (0.35 + 0.65 * zone));
    c = mix(c, belt * 0.6, 0.75 * smoothstep(0.50, 0.68, w2) * smoothstep(0.38, 0.62, w3));
    // Towards the poles the bands give way to a slate haze.
    c = mix(c, vec3f(0.040, 0.105, 0.125) * (0.5 + w2), smoothstep(0.66, 0.93, abs(up)));
    // The storm: a white collar, turquoise inside, a dark heart.
    let collar = smoothstep(-0.42, -0.08, eye) * (1.0 - smoothstep(0.02, 0.24, eye));
    c = mix(c, vec3f(0.92, 0.86, 0.72), 0.80 * collar);
    let inside = smoothstep(0.02, 0.22, eye);
    let arms = 0.65 + 0.7 * w2;
    c = mix(c, mix(vec3f(0.07, 0.42, 0.44), vec3f(0.42, 0.78, 0.72), smoothstep(0.40, 0.62, w3)) * arms, inside);
    c = mix(c, vec3f(0.03, 0.15, 0.20), 0.75 * smoothstep(0.62, 0.95, eye));
    // The small ones behind it, in a row along the next belt.
    for (var i = 0; i < 6; i++) {
        let at = vec2f(-1.55 + 0.47 * f32(i) + 0.09 * sin(5.0 * f32(i)), -0.565);
        let spot = oval(lon, lat, at, vec2f(0.082, 0.034));
        c = mix(c, vec3f(0.93, 0.90, 0.85), 0.85 * smoothstep(0.0, 0.35, spot));
    }
    return c;
}

// How far from the camera a ray whose way on is `d` turns back from the plane
// of the giant's ring, where its two pieces meet (FarLine): 0 if it goes on
// towards the plane, or away from it, all along.
fn fold_over_ring(line: FarLine, d: vec3f) -> f32 {
    return select(0.0, line.reach, dot(line.first, GIANT_AXIS) * dot(d, GIANT_AXIS) < 0.0);
}

// The light of the giant, its ring and its moon along d, from `place` (flat
// coordinates of the far side) as far as `limit`, and in .a the share of the
// light from beyond that passes them. `joint` is fold_over_ring's.
fn banded_giant(place: vec3f, d: vec3f, limit: f32, footprint: f32, joint: f32) -> vec4f {
    let throat = scene.entities[WORMHOLE_SLOT].p0.x;
    let unit = GIANT_RADIUS * throat;
    let end = limit / unit;
    // In the giant's radii about its centre.
    let origin = (place - scene.entities[WORMHOLE_SLOT].p2.xyz) / unit;
    let along = -dot(origin, d);
    // Rays that miss it all; from above the ring, those away from the planet
    // may still meet the ring.
    if (length(origin) > 2.1 && (along <= 0.0 || length(origin + along * d) > 2.1)) {
        return vec4f(0.0, 0.0, 0.0, 1.0);
    }
    var light = vec3f(0.0);
    var clear = 1.0;

    let met = sphere_met(origin, d, vec3f(0.0), 1.0);
    let width = footprint * max(met.x, 0.0);
    let disc = 1.0 - smoothstep(1.0 - width, 1.0 + width, met.y);
    let struck = met.x > 0.0 && met.x <= end && disc > 0.0;
    if (struck) {
        let n = normalize(origin + met.x * d);
        let slant = max(-dot(n, d), 0.0);
        let sun = dot(n, GIANT_SUN);
        var lit = smoothstep(-0.07, 0.16, sun) * (0.10 + 0.90 * max(sun, 0.0));
        // The moon's shadow.
        let moonward = dot(MOON_AT - n, GIANT_SUN);
        let off = length(MOON_AT - n - moonward * GIANT_SUN);
        lit *= smoothstep(0.75 * MOON_RADIUS, 1.25 * MOON_RADIUS, off);
        // The ring's, a band beside the equator.
        let climb = -dot(n, GIANT_AXIS) / dot(GIANT_SUN, GIANT_AXIS);
        if (climb > 0.0) {
            lit *= 1.0 - min(1.7 * thin_ring(length(n + climb * GIANT_SUN), 0.02), 0.8);
        }
        // Clouds are seen through more air towards the limb.
        let clouds = giant_clouds(n, width / max(slant, 0.15));
        // Not below 0, where pow is undefined: slant may round to above 1.
        let limb = pow(max(1.0 - slant, 0.0), 3.0);
        light = 1.7 * lit * mix(clouds * (0.35 + 0.65 * slant), vec3f(0.16, 0.36, 0.44), 0.5 * limb);
        // Warm where the sun sets.
        light *= mix(vec3f(1.0, 0.52, 0.30), vec3f(1.0), smoothstep(-0.05, 0.30, sun));
        light *= disc;
        clear = 1.0 - disc;
    }
    // A thin veil of air over the limb.
    let edge = normalize(origin + along * d);
    let day = smoothstep(-0.15, 0.4, dot(edge, GIANT_SUN));
    if (along > 0.0 && along <= end) {
        light += 0.16 * (1.0 - disc) * exp(-max(met.y - 1.0, 0.0) / 0.008) * day * vec3f(0.25, 0.62, 0.72);
    }

    // The ring, in the plane of the equator.
    let across = dot(d, GIANT_AXIS);
    let reach = -dot(origin, GIANT_AXIS) / across;
    if (reach > 0.0 && reach <= end && abs(across) > 1e-4 && (!struck || disc < 1.0 || reach < met.x)) {
        let q = origin + reach * d;
        let blur = min(footprint * reach / abs(across), 0.3);
        var opacity = thin_ring(length(q), blur);
        if (struck && reach > along) {
            opacity *= 1.0 - disc;
        }
        // A ray that turns back dips through the ring and out again, or stays
        // on its side: the edge between the two, rays that turn in the ring's
        // plane, is two pixels soft.
        let grain = 2.0 * render.tan_half_fov / f32(render.height) * joint / unit;
        if (grain > 0.0) {
            opacity *= smoothstep(0.0, 2.0 * grain, min(reach, end - reach) * abs(across));
        }
        let sunward = dot(q, GIANT_SUN);
        let off = length(q - sunward * GIANT_SUN);
        let lit = select(1.0, smoothstep(0.97, 1.03, off), sunward < 0.0);
        light = light * (1.0 - opacity) + 0.62 * opacity * (0.02 + 0.98 * lit) * vec3f(0.95, 0.86, 0.72);
        clear *= 1.0 - opacity;
    }

    let moon = sphere_met(origin, d, MOON_AT, MOON_RADIUS);
    let soft = footprint * max(moon.x, 0.0) / MOON_RADIUS;
    let ball = 1.0 - smoothstep(1.0 - soft, 1.0 + soft, moon.y);
    if (ball > 0.0 && moon.x > 0.0 && moon.x <= end) {
        let n = (origin + moon.x * d - MOON_AT) / MOON_RADIUS;
        let sun = max(dot(n, GIANT_SUN), 0.0);
        let ice = soft_fbm(2.6 * n + 4.4, 2.6 * soft);
        let cracks = pow(1.0 - min(abs(2.0 * soft_fbm(3.4 * n + 9.1, 3.4 * soft) - 1.0) * 5.0, 1.0), 2.0);
        let ground = mix(vec3f(0.80, 0.70, 0.52), vec3f(0.45, 0.30, 0.20), smoothstep(0.42, 0.62, ice));
        // Its night side is lit by the giant.
        let shine = 1.6 * sun * (1.0 - 0.45 * cracks) + 0.05 * max(dot(n, -normalize(MOON_AT)), 0.0);
        light = mix(light, shine * ground, ball);
        clear *= 1.0 - ball;
    }
    return vec4f(light, clear);
}

// How much of the light the giant's ring stops at r giant radii from the axis.
fn thin_ring(r: f32, blur: f32) -> f32 {
    let sheet = smoothstep(GIANT_RING.x - blur, GIANT_RING.x + 0.04 + blur, r)
        * (1.0 - smoothstep(GIANT_RING.y - 0.01 - blur, GIANT_RING.y + 0.02 + blur, r));
    let bright = 1.0 - smoothstep(0.0, 0.018 + blur, abs(r - GIANT_RING.y));
    let fine = 1.0 - smoothstep(0.005, 0.03, blur);
    // Ringlets within ringlets, the finer ones seen only from close by.
    let ringlets = 1.0 + fine * (value_noise(vec3f(60.0 * r, 3.5, 9.5)) - 0.5)
        + 0.9 * (1.0 - smoothstep(0.001, 0.006, blur)) * (value_noise(vec3f(310.0 * r, 6.5, 2.5)) - 0.5)
        + 0.7 * (1.0 - smoothstep(0.0002, 0.0012, blur)) * (value_noise(vec3f(1500.0 * r, 1.5, 4.5)) - 0.5);
    let outwards = smoothstep(GIANT_RING.x - 0.1, GIANT_RING.y, r);
    return clamp(0.40 * sheet * ringlets * outwards + 0.38 * bright * min(0.018 / (0.018 + blur) * 2.0, 1.0), 0.0, 0.9);
}

// ---- No surfaces, one ray a pixel ----

fn env_hit(x0: vec3f, x1: vec3f) -> EnvHit {
    return EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, 0u, vec3f(0.0, 0.0, 1.0), 0u);
}

fn env_hit_masked(x0: vec3f, x1: vec3f, mask: u32) -> EnvHit {
    return EnvHit(1.0, ENV_MISS, CLASS_ACTIVE, 0u, vec3f(0.0, 0.0, 1.0), 0u);
}

fn env_shade(hit: EnvHit, p: vec3f, d: vec3f) -> vec3f {
    return class_color(hit.code) / 255.0;
}

fn env_max_step(x: vec3f, v: vec3f) -> f32 {
    return 3.0e38;
}

// The accretion disk of the hole a wormhole leads to, in the hole's region.
fn env_glow(x0: vec4f, k0: vec4f, x1: vec4f, k1: vec4f, sums: vec2f) -> vec2f {
    if (has_beacon()) {
        return beacon_glow(x0, k0, x1, k1, sums);
    }
    if (!FAR_HOLE || !at_hole) {
        return sums;
    }
    return disk_glow(x0, k0, x1, k1, sums);
}

fn env_add_glow(code: u32, c: vec3f, glow: vec2f) -> vec3f {
    if (has_beacon()) {
        return beacon_over(code, c, glow);
    }
    if (!FAR_HOLE) {
        return c;
    }
    return disk_over(code, c, glow);
}

// ---- The lamp falling into a black bounce (metric::beacon) ----
//
// A small round glow on the lamp's way through spacetime. A backward ray sees
// it where the two pass each other: not in space, but at the same event. So
// the ray's position is compared with the lamp's at the ray's own time, and
// the light bends round the hole, comes through the throat, reddens and slows
// down with the ray, without a rule of its own for any of it.
//
// Ray and lamp are compared in the coordinates (l, direction from the
// centre) that run through both sides, the direction being the near side's.

const BEACON_TEMPERATURE: f32 = 13000.0;
// How the brightness follows the shift g; 4 is the true one.
const BEACON_CONTRAST: f32 = 1.1;
// The glow ends this many core radii out.
const BEACON_REACH: f32 = 9.0;
// metric::beacon::SAMPLES and FLASH_PERIOD (in masses).
const BEACON_SAMPLES: u32 = 52u;
const BEACON_FLASH_PERIOD: f32 = 2.0;
// It fades over this much of the chart's time before it is home (in masses).
const BEACON_FADE: f32 = 6.0;

fn beacon_sample(i: u32) -> vec2f {
    let slot = i / 2u + 2u;
    let e = scene.entities[1u + slot / 4u];
    var pair = e.p0;
    switch slot % 4u {
        case 1u: { pair = e.p1; }
        case 2u: { pair = e.p2; }
        case 3u: { pair = e.p3; }
        default: {}
    }
    return select(pair.xy, pair.zw, i % 2u == 1u);
}

// The lamp at the chart's time t: l, its own time, and dl/dt, on cubics
// through the samples, and straight on beyond them: rays that chase a lamp
// almost as fast as they are meet different parts of its glow at very
// different times.
fn beacon_at(t: f32) -> vec3f {
    let head = scene.entities[1].p0;
    let at = (t - head.x) / head.y;
    let s = clamp(at, 0.0, f32(BEACON_SAMPLES) - 1.001);
    let i = u32(s);
    let u = s - f32(i);
    let a = beacon_sample(max(i, 1u) - 1u);
    let b = beacon_sample(i);
    let c = beacon_sample(i + 1u);
    let d = beacon_sample(min(i + 2u, BEACON_SAMPLES - 1u));
    // At the first and last sample the slope of the only interval there is.
    let p = select(0.5 * (c - a), c - b, i == 0u);
    let q = select(0.5 * (d - b), c - b, i + 2u == BEACON_SAMPLES);
    let e = c - b;
    let place = b + u * (p + u * ((3.0 * e - 2.0 * p - q) + u * (p + q - 2.0 * e)));
    let rate = p + u * (2.0 * (3.0 * e - 2.0 * p - q) + 3.0 * u * (p + q - 2.0 * e));
    return vec3f(place + (at - s) * rate, rate.x / head.y);
}

// Where the lamp is as seen from the ray's event x: along l in .x, across it
// in .yzw, as lengths of the sphere there.
fn beacon_gap(x: vec4f) -> vec4f {
    let throat = scene.entities[WORMHOLE_SLOT].p0.x;
    let radius = length(x.yzw);
    var n = x.yzw / radius;
    var l = radius - throat;
    if (on_far_side) {
        n.x = -n.x;
        l = -l;
    }
    let lamp = beacon_at(x.x).x;
    let r = 0.5 * (length(vec2f(throat, l)) + length(vec2f(throat, lamp)));
    return vec4f(lamp - l, r * (scene.entities[1].p1.xyz - n));
}

// The step from (x0, k0) to (x1, k1) at the share s of its way, dx = h k at
// its start.
fn beacon_ray(x0: vec4f, k0: vec4f, x1: vec4f, k1: vec4f, h: f32, s: f32) -> vec4f {
    let e = x1 - x0;
    let p = h * k0;
    let q = h * k1;
    return x0 + s * (p + s * ((3.0 * e - 2.0 * p - q) + s * (p + q - 2.0 * e)));
}

// A ray at the event x with momentum k as the lamp, there at the same time,
// sees it in its own rest frame.
struct BeaconPass {
    // How far past its nearest point to the lamp the ray is, along itself.
    past: f32,
    // The square of the distance at which it passes there.
    miss2: f32,
    // The ray's energy: conserved, and what the lamp measures of it.
    energy: f32,
    omega: f32,
    // The lamp's own time.
    clock: f32,
}

fn beacon_pass(x: vec4f, k: vec4f) -> BeaconPass {
    let throat = scene.entities[WORMHOLE_SLOT].p0.x;
    let gap = beacon_gap(x);
    // The ray's momentum in the coordinates of the gap, and its energy.
    let radius = length(x.yzw);
    let n = x.yzw / radius;
    let r = wormhole_profile(radius - throat).x;
    var along = dot(n, k.yzw);
    var across = (k.yzw - along * n) * r / radius;
    var l = radius - throat;
    if (on_far_side) {
        along = -along;
        across.x = -across.x;
        l = -l;
    }
    let here = bounce_potential(l, r);
    let energy = here.x * k.x - here.y * along;
    // On the lamp's sphere, which may lie a glow's reach away, the same
    // energy and angular momentum make another k: the ray's own would not be
    // light there, and seem to pass at no distance at all.
    let lamp = beacon_at(x.x);
    let lamp_r = length(vec2f(throat, lamp.x));
    let g = bounce_potential(lamp.x, lamp_r);
    across *= r / lamp_r;
    across *= min(1.0, abs(energy) / max(sqrt(max(g.x, 0.0)) * length(across), 1e-20));
    along = select(-1.0, 1.0, along > 0.0) * sqrt(max(energy * energy - g.x * dot(across, across), 0.0));
    // (energy + P along)/f, without the 0/0 at the horizon.
    let kt = (g.z * energy * energy + g.y * g.y * dot(across, across)) / (energy - g.y * along);
    // The lamp's 4-velocity u, of length −1.
    let v = lamp.z;
    let ut = inverseSqrt(max(g.x - 2.0 * g.y * v - g.z * v * v, 1e-9));
    let ul = v * ut;
    let omega = g.x * kt * ut - g.y * (kt * ul + along * ut) - g.z * along * ul;
    let kd = (g.y * kt + g.z * along) * gap.x + dot(across, gap.yzw);
    let ud = (g.y * ut + g.z * ul) * gap.x;
    // Of the vector from ray to lamp the part along the ray, and the rest.
    let ahead = kd / omega - ud;
    let miss2 = g.z * gap.x * gap.x + dot(gap.yzw, gap.yzw) + ud * ud - ahead * ahead;
    return BeaconPass(-ahead, miss2, energy, omega, lamp.y);
}

// The ray's brightest pass so far (.x) and its frequency shift there (.y).
fn beacon_glow(x0: vec4f, k0: vec4f, x1: vec4f, k1: vec4f, sums: vec2f) -> vec2f {
    let head = scene.entities[1].p0;
    let core = scene.entities[1].p1.w;
    let reach = BEACON_REACH * core;
    if (min(x0.x, x1.x) > head.w || max(x0.x, x1.x) < head.z) {
        return sums;
    }
    let gap0 = beacon_gap(x0);
    let moved = beacon_gap(x1) - gap0;
    let near = clamp(-dot(gap0, moved) / max(dot(moved, moved), 1e-20), 0.0, 1.0);
    // The way bends within a step by a small part of its length.
    if (length(gap0 + near * moved) > reach + 0.3 * length(moved)) {
        return sums;
    }
    // The nearest pass, in the lamp's rest frame, where the way along the ray
    // to it shrinks evenly. (The least gap at one time of the chart is no
    // measure: a lamp that flies almost as fast as the light beside it keeps
    // its gap for long.) If it lies on another step, that one draws it.
    var past0 = beacon_pass(x0, k0).past;
    var past1 = beacon_pass(x1, k1).past;
    if ((past0 > 0.0) == (past1 > 0.0)) {
        return sums;
    }
    let mean = 0.5 * (k0 + k1);
    let h = dot(x1 - x0, mean) / dot(mean, mean);
    var low = 0.0;
    var high = 1.0;
    var x = x0;
    var ray: BeaconPass;
    for (var i = 0; i < 4; i++) {
        let s = clamp(low + (high - low) * past0 / (past0 - past1), 0.0, 1.0);
        x = beacon_ray(x0, k0, x1, k1, h, s);
        ray = beacon_pass(x, mix(k0, k1, s));
        if ((ray.past > 0.0) == (past0 > 0.0)) {
            low = s;
            past0 = ray.past;
        } else {
            high = s;
            past1 = ray.past;
        }
    }
    if (x.x < head.z || x.x > head.w) {
        return sums;
    }
    let q = max(ray.miss2, 0.0) / (core * core);
    if (q > BEACON_REACH * BEACON_REACH) {
        return sums;
    }
    // The energy a ray keeps, over what the camera at rest measures of it.
    let throat = scene.entities[WORMHOLE_SLOT].p0.x;
    let origin = length(render.origin.yzw) - throat;
    let camera_f = bounce_f(origin, length(vec2f(throat, origin)));
    let shift = abs(ray.energy) / (sqrt(camera_f) * max(abs(ray.omega), 1e-12));
    // Smooth pulses: a sudden one would be seen to sweep across the glow, as
    // its parts are seen at slightly different times.
    let period = BEACON_FLASH_PERIOD * scene.entities[WORMHOLE_SLOT].p0.z;
    let flash = exp(6.0 * (cos(6.2831853 * fract(ray.clock / period)) - 1.0));
    let edge = 1.0 - sqrt(q) / BEACON_REACH;
    let glow = 5.0 * exp(-q) + 0.35 * edge * edge / (1.0 + q);
    // Its light is received g⁴ times as bright, 10⁻⁴ from a throat just wide
    // enough: a true picture of it would show nothing where the story is. So
    // the exponent is compressed; the shift itself, the flashes' rhythm and
    // where it fades for good stay the metric's. The colour is the shift's
    // too, down to the deepest orange of beacon_over.
    // Home again it is put out, softly for the same reason as the flashes.
    let out = smoothstep(0.0, BEACON_FADE * scene.entities[WORMHOLE_SLOT].p0.z, head.w - x.x);
    let light = glow * out * (0.3 + 1.7 * flash) * pow(min(shift, 2.5), BEACON_CONTRAST);
    if (light > sums.x) {
        return vec2f(light, shift);
    }
    return sums;
}

fn beacon_over(code: u32, c: vec3f, glow: vec2f) -> vec3f {
    if (class_failed(code) || !(glow.x > 0.0)) {
        return c;
    }
    let colour = blackbody(clamp(BEACON_TEMPERATURE * glow.y, 1700.0, 25000.0));
    let through = exp(-glow.x * colour);
    let behind = disk_srgb_decode(c);
    return srgb_encode(1.0 - (1.0 - behind) * through);
}

// A pixel's angle at the distance of the camera, or of the mouth from which
// the rays of a camera inside it spread.
fn env_pixel_width(p: vec3f) -> f32 {
    let e = scene.entities[WORMHOLE_SLOT];
    let pixel = 2.0 * render.tan_half_fov / f32(render.height);
    var origin = -e.p2.xyz;
    if (metric_starts_far()) {
        origin += render.origin.yzw;
    }
    return length(p - origin) * pixel;
}

fn env_shade_begin(i: u32, hit: EnvHit, p: vec3f, d: vec3f) -> bool { return false; }
fn env_shade_continue(i: u32, budget: u32) -> ShadeStep {
    return ShadeStep(true, CLASS_ACTIVE, vec3f(0.0), 0u);
}
fn env_shade_can_wait(i: u32) -> bool { return false; }
fn env_shade_wants_shadow(i: u32) -> bool { return false; }
fn env_shade_wants_reflect(i: u32) -> bool { return false; }
fn env_shade_shadow_done(i: u32) -> bool { return true; }
fn env_shade_shadow_lit(i: u32) -> bool { return false; }
fn env_shade_reflect_done(i: u32) -> bool { return true; }
fn env_shade_compatible(i: u32, anchor: u32) -> bool { return false; }
fn env_shade_seed_aim(i: u32, anchor: u32) {}
fn env_shade_set_shadow(i: u32, lit: bool) {}
fn env_shade_try_bilinear_reflect(i: u32, a00: u32, a10: u32, a01: u32, a11: u32, fx: f32, fy: f32) -> bool { return false; }
fn env_shade_finish_if_done(i: u32) -> ShadeStep {
    return ShadeStep(true, CLASS_ACTIVE, vec3f(0.0), 0u);
}

fn env_sag() -> f32 { return 3.0e38; }
fn env_sag_at(p: vec3f) -> f32 { return 3.0e38; }
fn env_step_can_hit_mask(x0: vec3f, x1: vec3f, sag: f32) -> u32 { return 0u; }
fn env_step_can_hit(x0: vec3f, x1: vec3f, sag: f32) -> bool { return false; }

fn env_pixel(px: u32, py: u32) -> vec2f { return vec2f(0.5); }
fn env_pixel_alpha(code: u32) -> f32 { return 1.0; }
fn env_resolve(p: u32, code: u32, colour: vec3f) -> vec3f { return colour; }
fn env_sky_deferred() -> bool { return false; }
fn env_sky_shade(d: vec3f, g: f32, pixel: f32) -> vec3f { return env_sky(d, g, pixel); }
fn env_use_hamiltonian_bubbles() -> bool { return false; }
