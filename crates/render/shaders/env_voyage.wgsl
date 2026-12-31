// warp-sim voyage sky: what the ship's cockpit sees of the stars, the
// approaching spiral galaxy and the foreground stars, Doppler shifted and
// beamed by the ship's motion (RenderParams.voyage_*). A piece of the stars
// environment for voyage jobs only: render::shader::voyage_environment puts
// it after env_stars.wgsl, whose env_sky calls its `stars_sky`. Scenes
// without a voyage compile the plain `stars_sky` instead, so this code adds
// nothing to their integrator's register pressure.

const VOYAGE_ACTIVE: u32 = 1u;
const VOYAGE_DOPPLER: u32 = 2u;
const VOYAGE_GALAXY: u32 = 4u;
const VOYAGE_STARFIELD: u32 = 8u;
const VOYAGE_HDR: u32 = 16u;
const VOYAGE_BLOOM: u32 = 32u;
const VOYAGE_AUTO_EXPOSURE: u32 = 64u;
const VOYAGE_VIGNETTE: u32 = 128u;
// Cosmic Microwave Background rest-frame temperature (Fixsen 2009,
// doi:10.1088/0004-637X/707/2/916): T_obs = T_CMB_REST * g.
const T_CMB_REST: f32 = 2.7255;
// ln(Y) at which the full-sky (filling factor = 1) blackbody reaches unit
// linear radiance in the night-sky exposure (~1350 K, g ~ 495); above the
// Draper point (~800 K, g ~ 295) it emerges as a deep crimson glow and rises
// exponentially via Wien's law into amber and blazing white-blue HDR light.
const CMB_LN_Y_REF: f32 = -18.0;

// Precomputed 64-entry log-temperature spectral LUT (500 K .. 1,000,000 K),
// integrated at 1 nm resolution across the CIE 1931 2-deg visible window
// (380..740 nm, Wyman-Sloan-Shirley CMFs -> linear sRGB D65):
//   xyz = unit-luminance linear sRGB (r/Y, g/Y, b/Y)
//   w   = ln(Y) in relative Planck um^-4 units
// Because Liouville's theorem gives B_lambda_obs(wl) = B_lambda(wl, g*T),
// any blackbody at any relativistic frequency shift g is one O(1) LUT lookup.
const BB_LUT_SIZE: u32 = 64u;
const BB_LUT_LOG_MIN: f32 = 6.2146081; // ln(500 K)
const BB_LUT_INV_SPAN: f32 = 8.2884895; // 63 / ln(1e6 / 500)
const BB_LN_Y_REF_4000K: f32 = -5.773; // ln(Y) reference for emerging IR-only objects
const BB_LUT = array<vec4f, 64>(
    vec4f( 4.93051, -0.05797, -0.09278, -46.68304), //  0: 500 K
    vec4f( 5.12004, -0.11465, -0.08943, -41.69745), //  1: 564 K
    vec4f( 5.15125, -0.12400, -0.08865, -37.21583), //  2: 636 K
    vec4f( 5.04673, -0.09281, -0.08989, -33.18883), //  3: 718 K
    vec4f( 4.83721, -0.03029, -0.09224, -29.57213), //  4: 810 K
    vec4f( 4.55492,  0.05385, -0.09455, -26.32579), //  5: 914 K
    vec4f( 4.22923,  0.15074, -0.09531, -23.41374), //  6: 1031 K
    vec4f( 3.88440,  0.25298, -0.09271, -20.80332), //  7: 1163 K
    vec4f( 3.53887,  0.35487, -0.08459, -18.46496), //  8: 1313 K
    vec4f( 3.20559,  0.45233, -0.06867, -16.37184), //  9: 1481 K
    vec4f( 2.89289,  0.54266, -0.04267, -14.49961), // 10: 1671 K
    vec4f( 2.60550,  0.62424, -0.00462, -12.82619), // 11: 1885 K
    vec4f( 2.34547,  0.69634,  0.04691, -11.33150), // 12: 2127 K
    vec4f( 2.11307,  0.75878,  0.11263,  -9.99733), // 13: 2400 K
    vec4f( 1.90740,  0.81186,  0.19245,  -8.80716), // 14: 2707 K
    vec4f( 1.72684,  0.85614,  0.28547,  -7.74600), // 15: 3054 K
    vec4f( 1.56944,  0.89237,  0.39010,  -6.80022), // 16: 3446 K
    vec4f( 1.43308,  0.92138,  0.50418,  -5.95746), // 17: 3888 K
    vec4f( 1.31566,  0.94407,  0.62517,  -5.20642), // 18: 4387 K
    vec4f( 1.21515,  0.96132,  0.75027,  -4.53679), // 19: 4949 K
    vec4f( 1.12959,  0.97399,  0.87664,  -3.93917), // 20: 5584 K
    vec4f( 1.05715,  0.98291,  1.00158,  -3.40493), // 21: 6300 K
    vec4f( 0.99611,  0.98883,  1.12264,  -2.92625), // 22: 7107 K
    vec4f( 0.94487,  0.99244,  1.23784,  -2.49603), // 23: 8019 K
    vec4f( 0.90198,  0.99430,  1.34565,  -2.10790), // 24: 9047 K
    vec4f( 0.86613,  0.99492,  1.44511,  -1.75620), // 25: 10207 K
    vec4f( 0.83618,  0.99467,  1.53573,  -1.43592), // 26: 11516 K
    vec4f( 0.81113,  0.99387,  1.61744,  -1.14269), // 27: 12993 K
    vec4f( 0.79015,  0.99273,  1.69050,  -0.87270), // 28: 14659 K
    vec4f( 0.77253,  0.99141,  1.75539,  -0.62268), // 29: 16538 K
    vec4f( 0.75770,  0.99003,  1.81274,  -0.38982), // 30: 18659 K
    vec4f( 0.74517,  0.98866,  1.86323,  -0.17169), // 31: 21052 K
    vec4f( 0.73454,  0.98734,  1.90757,   0.03377), // 32: 23751 K
    vec4f( 0.72550,  0.98611,  1.94643,   0.22830), // 33: 26797 K
    vec4f( 0.71779,  0.98496,  1.98047,   0.41341), // 34: 30233 K
    vec4f( 0.71118,  0.98392,  2.01026,   0.59037), // 35: 34110 K
    vec4f( 0.70550,  0.98298,  2.03634,   0.76029), // 36: 38483 K
    vec4f( 0.70061,  0.98213,  2.05917,   0.92410), // 37: 43418 K
    vec4f( 0.69638,  0.98136,  2.07916,   1.08259), // 38: 48985 K
    vec4f( 0.69272,  0.98068,  2.09669,   1.23646), // 39: 55267 K
    vec4f( 0.68954,  0.98008,  2.11206,   1.38631), // 40: 62354 K
    vec4f( 0.68677,  0.97954,  2.12555,   1.53263), // 41: 70349 K
    vec4f( 0.68436,  0.97906,  2.13739,   1.67588), // 42: 79370 K
    vec4f( 0.68225,  0.97863,  2.14781,   1.81644), // 43: 89548 K
    vec4f( 0.68041,  0.97826,  2.15697,   1.95464), // 44: 101030 K
    vec4f( 0.67879,  0.97792,  2.16503,   2.09076), // 45: 113985 K
    vec4f( 0.67738,  0.97763,  2.17213,   2.22507), // 46: 128601 K
    vec4f( 0.67613,  0.97737,  2.17839,   2.35777), // 47: 145092 K
    vec4f( 0.67504,  0.97713,  2.18391,   2.48907), // 48: 163697 K
    vec4f( 0.67408,  0.97693,  2.18878,   2.61913), // 49: 184688 K
    vec4f( 0.67323,  0.97675,  2.19307,   2.74810), // 50: 208370 K
    vec4f( 0.67248,  0.97658,  2.19687,   2.87610), // 51: 235089 K
    vec4f( 0.67183,  0.97644,  2.20022,   3.00325), // 52: 265234 K
    vec4f( 0.67125,  0.97632,  2.20318,   3.12965), // 53: 299245 K
    vec4f( 0.67073,  0.97620,  2.20580,   3.25539), // 54: 337617 K
    vec4f( 0.67028,  0.97610,  2.20812,   3.38055), // 55: 380909 K
    vec4f( 0.66988,  0.97602,  2.21016,   3.50519), // 56: 429753 K
    vec4f( 0.66953,  0.97594,  2.21198,   3.62937), // 57: 484860 K
    vec4f( 0.66922,  0.97587,  2.21358,   3.75314), // 58: 547033 K
    vec4f( 0.66894,  0.97581,  2.21500,   3.87656), // 59: 617179 K
    vec4f( 0.66869,  0.97575,  2.21625,   3.99966), // 60: 696319 K
    vec4f( 0.66848,  0.97571,  2.21737,   4.12248), // 61: 785607 K
    vec4f( 0.66829,  0.97566,  2.21835,   4.24505), // 62: 886345 K
    vec4f( 0.66812,  0.97563,  2.21922,   4.36740), // 63: 1000000 K
);

fn bb_lut_sample(temp: f32) -> vec4f {
    if (temp <= 500.0) {
        return vec4f(4.93051, -0.05797, -0.09278, -60.0);
    }
    if (temp >= 1000000.0) {
        // Exact Rayleigh-Jeans high-T asymptotic limit: Y(T) proportional to T.
        let top = BB_LUT[63u];
        return vec4f(top.xyz, top.w + log(temp * 1e-6));
    }
    let u = clamp((log(temp) - BB_LUT_LOG_MIN) * BB_LUT_INV_SPAN, 0.0, f32(BB_LUT_SIZE - 1u));
    let i0 = min(u32(floor(u)), BB_LUT_SIZE - 2u);
    let f = u - f32(i0);
    return mix(BB_LUT[i0], BB_LUT[i0 + 1u], f);
}

// Monochromatic CIE 1931 2-deg colour matching functions (Wyman, Sloan &
// Shirley 2013) converted to linear sRGB (D65), for discrete emission lines.
fn cie_monochrome_rgb(wl_nm: f32) -> vec3f {
    if (wl_nm < 375.0 || wl_nm > 750.0) {
        return vec3f(0.0);
    }
    let t1 = (wl_nm - 442.0) * select(0.0374, 0.0624, wl_nm < 442.0);
    let t2 = (wl_nm - 599.8) * select(0.0323, 0.0264, wl_nm < 599.8);
    let t3 = (wl_nm - 501.1) * select(0.0382, 0.0490, wl_nm < 501.1);
    let x = 0.362 * exp(-0.5 * t1 * t1) + 1.056 * exp(-0.5 * t2 * t2) - 0.065 * exp(-0.5 * t3 * t3);
    let u1 = (wl_nm - 568.8) * select(0.0247, 0.0213, wl_nm < 568.8);
    let u2 = (wl_nm - 530.9) * select(0.0322, 0.0613, wl_nm < 530.9);
    let y = 0.821 * exp(-0.5 * u1 * u1) + 0.286 * exp(-0.5 * u2 * u2);
    let v1 = (wl_nm - 437.0) * select(0.0278, 0.0845, wl_nm < 437.0);
    let v2 = (wl_nm - 459.0) * select(0.0725, 0.0385, wl_nm < 459.0);
    let z = 1.217 * exp(-0.5 * v1 * v1) + 0.681 * exp(-0.5 * v2 * v2);
    return vec3f(
         3.2406 * x - 1.5372 * y - 0.4986 * z,
        -0.9689 * x + 1.8758 * y + 0.0415 * z,
         0.0557 * x - 0.2040 * y + 1.0570 * z,
    );
}

// Exact 1 nm CIE 1931 relativistic blackbody colour and radiance via BB_LUT
// for an optical star/galaxy source of rest temperature `temp` K observed with
// frequency ratio g = ω_obs / ω_emit (strictly observed 380–740 nm light).
//
// Because thermal blackbodies radiate across all infrared wavelengths, already-
// visible stars NEVER vanish when blueshifted: their IR heat shifts into
// 380–740 nm, brightening them along the CIE Planckian locus toward sky-blue.
fn spectral_blackbody(temp: f32, g: f32, flags: u32) -> vec3f {
    let hdr = (flags & VOYAGE_HDR) != 0u;
    let t0 = max(temp, 1200.0);
    let s0 = bb_lut_sample(t0);
    let rest_peak = max(s0.x, max(s0.y, max(s0.z, 1e-6)));
    let rest_lum = 1.0 / rest_peak;

    if (abs(g - 1.0) < 1e-5) {
        return max(s0.xyz * rest_lum, vec3f(0.0));
    }

    let t1 = max(t0 * g, 120.0);
    let s1 = bb_lut_sample(t1);
    let lum_rat = exp(clamp(s1.w - s0.w, -40.0, 18.0));

    if (g < 1.0) {
        // Redshift: cools along Planckian locus (white -> amber -> deep red -> dark IR).
        let atten = pow(clamp(lum_rat, 0.0, 1.0), 0.70) * smoothstep(0.015, 0.14, g);
        return s1.xyz * (atten * rest_lum);
    }

    // Blueshift: infrared thermal tail shifts into 380–740 nm visible light!
    // Stars stay visible and brighten toward Rayleigh-Jeans sky-blue.
    let vis_boost = 1.0 + select(0.85, 1.85, hdr) * log(1.0 + max(lum_rat - 1.0, 0.0));
    return s1.xyz * (vis_boost * rest_lum);
}

// Emerging infrared-only blackbody source (high-redshift distant IR galaxies
// and cold interstellar brown dwarfs, T_rest in ~110..1150 K). Invisible at
// rest (g = 1), emerging out of dark space as ember-red -> amber -> gold ->
// white -> blue-white as blueshift lifts T_eff = g * T_rest into 380–740 nm.
fn spectral_blackbody_ir(t_rest: f32, g: f32, flags: u32) -> vec3f {
    let t_eff = t_rest * g;
    if (t_eff < 950.0) {
        return vec3f(0.0);
    }
    let hdr = (flags & VOYAGE_HDR) != 0u;
    let s1 = bb_lut_sample(t_eff);
    let rel_lum = exp(clamp(s1.w - BB_LN_Y_REF_4000K, -30.0, 16.0));
    if (rel_lum <= 1e-5) {
        return vec3f(0.0);
    }
    // Smooth emergence from invisible dark IR into crisp visible/HDR radiance.
    let disp_lum = select(
        pow(rel_lum, 0.72),
        1.0 + select(0.70, 1.45, hdr) * log(1.0 + (rel_lum - 1.0)),
        rel_lum > 1.0,
    );
    return s1.xyz * (disp_lum * 0.65);
}

// Cosmic Microwave Background (2.7255 K blackbody, Fixsen 2009) shifted to
// T_obs = 2.7255 * g via Liouville's theorem (I_nu / nu^3 = const). Returns
// exact zero at ordinary speeds (T_obs <= 500 K, g <= 183), turns on softly
// past the Draper point (~800 K, g ~ 295) in deep crimson, and rises smoothly
// into amber-gold and white-blue HDR radiance at extreme blueshift (g >> 100).
fn voyage_cmb(g: f32, flags: u32) -> vec3f {
    let t_obs = T_CMB_REST * g;
    if (t_obs <= 500.0) {
        return vec3f(0.0);
    }
    let s1 = bb_lut_sample(t_obs);
    let rel_lum = exp(clamp(s1.w - CMB_LN_Y_REF, -30.0, 20.0));
    if (rel_lum <= 1e-6) {
        return vec3f(0.0);
    }
    let hdr = (flags & VOYAGE_HDR) != 0u;
    let fade = smoothstep(500.0, 640.0, t_obs);
    let disp_lum = select(
        rel_lum,
        1.0 + select(4.5, 9.0, hdr) * log(1.0 + (rel_lum - 1.0)),
        rel_lum > 1.0,
    );
    return s1.xyz * (disp_lum * fade);
}

// Relativistic shift for a discrete nebular emission line (optical Balmer /
// [O III] or infrared Paschen / Brackett / Pfund hydrogen lines), strictly in
// the observed visible 375–750 nm band.
fn emission_line_shifted(wl_emit: f32, g: f32, flags: u32) -> vec3f {
    let hdr = (flags & VOYAGE_HDR) != 0u;
    let wl_obs = wl_emit / max(g, 1e-4);
    if (wl_obs >= 375.0 && wl_obs <= 750.0) {
        let rgb = cie_monochrome_rgb(wl_obs);
        let gain = select(
            pow(g, 0.7),
            1.0 + select(0.6, 1.4, hdr) * log(1.0 + (g - 1.0)),
            g > 1.0,
        );
        return rgb * gain;
    }
    return vec3f(0.0);
}

// H-II emission nebula colour: optical Balmer + [O III] lines PLUS real
// infrared hydrogen lines (Paschen, Brackett, Pfund) that shift into the
// visible spectrum when blueshifted!
fn hii_nebula_shifted(g: f32, flags: u32) -> vec3f {
    var col = emission_line_shifted(656.3, g, flags) * 1.15  // H-alpha
        + emission_line_shifted(500.7, g, flags) * 0.28      // [O III]
        + emission_line_shifted(486.1, g, flags) * 0.34;     // H-beta
    if (g > 1.5) {
        // Real IR hydrogen recombination lines shifting into 380–740 nm:
        col += emission_line_shifted(1281.8, g, flags) * 0.42  // Paschen-beta
            + emission_line_shifted(1875.1, g, flags) * 0.65   // Paschen-alpha
            + emission_line_shifted(2165.5, g, flags) * 0.28   // Brackett-gamma
            + emission_line_shifted(4051.2, g, flags) * 0.36   // Brackett-alpha
            + emission_line_shifted(7459.9, g, flags) * 0.24;  // Pfund-alpha
    }
    return col;
}

// Multiplicative shift relative to rest-frame blackbody(temp) for pre-coloured
// sources such as the procedural Milky Way and background starfield.
fn blackbody_shift_ratio(temp: f32, g: f32, flags: u32) -> vec3f {
    let rest = max(spectral_blackbody(temp, 1.0, flags), vec3f(0.05));
    return spectral_blackbody(temp, g, flags) / rest;
}

// Hidden infrared deep-field sky: distant cosmologically-redshifted IR galaxies
// (z ~ 4..30+, T_rest ~ 110..1100 K) and cool distant IR-only stars that are
// completely invisible at rest (g = 1) and materialize ahead of the ship when
// traveling fast (g > 1.25) as blueshift lifts their IR spectra into visible.
fn voyage_ir_deep_field(d: vec3f, point: CubePoint, g: f32, pixel: f32, flags: u32) -> vec3f {
    if (g <= 1.25) {
        return vec3f(0.0);
    }
    var acc = vec3f(0.0);

    // 1. Distant high-redshift IR galaxies (elliptical & tilted micro-disks).
    // Intrinsic angular radius rad_phys is resolution-independent; when preview
    // pixels exceed it, the rendered disk widens to 1.35 * pixel and scales its
    // surface brightness by (rad_phys / rad)^2 to conserve total integrated flux.
    {
        const N_GAL: f32 = 46.0;
        let max_rad = max(0.0014 * 2.65, 1.35 * pixel);
        let max_reach = 3.6 * max_rad;
        let max_reach2 = max_reach * max_reach;
        let uv_bound = max_reach * (1.0 / 1.05);
        let span = select(0, 1, max_reach > 0.18 * (1.11 / N_GAL));
        let own = min(floor(point.uv * N_GAL), vec2f(N_GAL - 1.0));
        let near = star_cells(point.face, own, N_GAL, span);
        for (var k = 0u; k < near.count; k++) {
            let cell = near.cells[k];
            let h0 = hash4(cell.x, cell.y, cell.z, 0x51a7e41du);
            if (unit_float(h0) < 0.46) {
                let h1 = lowbias32(h0 ^ 0x68e31da4u);
                let h2 = lowbias32(h1 ^ 0xb5297a4du);
                let at = vec2f(0.18) + 0.64 * vec2f(unit_float(h1), unit_float(h2));
                let uv_star = (vec2f(f32(cell.y), f32(cell.z)) + at) / N_GAL;
                if (cell.x == point.face && any(abs(uv_star - point.uv) > vec2f(uv_bound))) {
                    continue;
                }
                let s = cube_direction(cell.x, uv_star);
                let diff = d - s;
                let dist2 = dot(diff, diff);
                if (dist2 < max_reach2) {
                    let h3 = lowbias32(h2 ^ 0x1b873593u);
                    let rad_phys = 0.0014 * (1.0 + 1.65 * unit_float(h3));
                    let rad = max(rad_phys, 1.35 * pixel);
                    let rlim = 3.6 * rad;
                    if (dist2 < rlim * rlim) {
                        let dist = sqrt(dist2);
                        let h4 = lowbias32(h3 ^ 0xcc9e2d51u);
                        let h5 = lowbias32(h4 ^ 0x85ebca6bu);
                        let h6 = lowbias32(h5 ^ 0xc2b2ae35u);
                        // Build local tangent basis for tiny tilted galaxy disk.
                        let up_ref = select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(s.z) > 0.9);
                        let t_u = normalize(cross(up_ref, s));
                        let t_v = cross(s, t_u);
                        let ang = unit_float(h4) * 3.14159265;
                        let ca = cos(ang);
                        let sa = sin(ang);
                        let lx = dot(diff, t_u);
                        let ly = dot(diff, t_v);
                        let rx = ca * lx + sa * ly;
                        let ry = (-sa * lx + ca * ly) * (1.0 + 1.8 * unit_float(h5));
                        let r_ell = length(vec2f(rx, ry)) / rad;
                        let w = smoothstep(3.6, 1.0, dist / rad);
                        let prof = (exp(-r_ell * 2.2) + 0.35 * exp(-r_ell * 0.9)) * w;
                        // Log-spaced T_rest in [115 K, 1120 K] (z ~ 4..30+).
                        let t_rest = 115.0 * pow(9.74, unit_float(h6));
                        let area_scale = (rad_phys / rad) * (rad_phys / rad);
                        let lum = (0.26 + 0.72 * pow(unit_float(h3), 1.6)) * area_scale;
                        acc += lum * prof * spectral_blackbody_ir(t_rest, g, flags);
                    }
                }
            }
        }
    }

    // 2. Hidden distant IR-only stars (two dense cube-map layers emerging as
    //    thousands of crisp pinpoint stars when looking forward at high speed).
    // Pixel-footprint Gaussian with exact (sigma_ref / sigma)^2 energy conservation
    // keeps integrated star flux invariant between preview and full resolution.
    const IR_STAR_SIGMA_REF: f32 = 0.0009;
    let sigma = max(0.85 * pixel, IR_STAR_SIGMA_REF);
    let ir_energy = (IR_STAR_SIGMA_REF / sigma) * (IR_STAR_SIGMA_REF / sigma);
    let reach = 3.2 * sigma;
    let reach2 = reach * reach;
    let uv_bound_s = reach * (1.0 / 1.05);
    for (var layer = 0u; layer < 2u; layer++) {
        let n = select(76.0, 116.0, layer == 1u);
        let seed = select(0x7f4a7c15u, 0x3c6ef372u, layer == 1u);
        let span = select(0, 1, reach > 0.18 * (1.11 / n));
        let own = min(floor(point.uv * n), vec2f(n - 1.0));
        let near = star_cells(point.face, own, n, span);
        for (var k = 0u; k < near.count; k++) {
            let cell = near.cells[k];
            let h0 = hash4(cell.x, cell.y, cell.z, seed);
            if (unit_float(h0) < 0.58) {
                let h1 = lowbias32(h0 ^ 0x68e31da4u);
                let h2 = lowbias32(h1 ^ 0xb5297a4du);
                let at = vec2f(0.18) + 0.64 * vec2f(unit_float(h1), unit_float(h2));
                let uv_star = (vec2f(f32(cell.y), f32(cell.z)) + at) / n;
                if (cell.x == point.face && any(abs(uv_star - point.uv) > vec2f(uv_bound_s))) {
                    continue;
                }
                let s = cube_direction(cell.x, uv_star);
                let diff = d - s;
                let dist2 = dot(diff, diff);
                if (dist2 < reach2) {
                    let dist = sqrt(dist2);
                    let h3 = lowbias32(h2 ^ 0x1b873593u);
                    let h4 = lowbias32(h3 ^ 0xcc9e2d51u);
                    let q = dist / sigma;
                    let x = dist / reach;
                    let win = (1.0 - x * x) * (1.0 - x * x);
                    let prof = exp(-0.5 * q * q) * win;
                    // Log-spaced T_rest in [140 K, 1150 K] (cool dwarfs / high-z IR stars).
                    let t_rest = 140.0 * pow(8.2, unit_float(h3));
                    let lum = select(0.55, 0.34, layer == 1u)
                        * (0.4 + 2.4 * pow(unit_float(h4), 2.2))
                        * ir_energy;
                    acc += lum * prof * spectral_blackbody_ir(t_rest, g, flags);
                }
            }
        }
    }

    return acc;
}

// Same star_light formula as sky_stars.wgsl with an exact equi-angular face-UV
// early reject before cube_direction (tan + normalize), skipping ~85% of cell work.
fn voyage_star_light(
    face: u32,
    cell: vec2f,
    n: f32,
    c: u32,
    m: f32,
    share: f32,
    d: vec3f,
    point: CubePoint,
    sigma: f32,
    reach: f32,
    uv_bound: f32,
) -> vec3f {
    let h = hash4(face, u32(cell.x), u32(cell.y), c);
    let h1 = lowbias32(h ^ 0x68e31da4u);
    let h2 = lowbias32(h1 ^ 0xb5297a4du);
    let at = STAR_MARGIN + (1.0 - 2.0 * STAR_MARGIN) * vec2f(unit_float(h1), unit_float(h2));
    let uv = (cell + at) / n;
    if (face == point.face && any(abs(uv - point.uv) > vec2f(uv_bound))) {
        return vec3f(0.0);
    }
    let s = cube_direction(face, uv);
    let diff = d - s;
    let chord2 = dot(diff, diff);
    if (chord2 >= reach * reach) {
        return vec3f(0.0);
    }
    var crowding = 1.0;
    if (m > STAR_CROWDING_FROM) {
        let follows = smoothstep(STAR_CROWDING_FROM, STAR_CROWDING_FULL, m);
        crowding = mix(1.0, galaxy_density(face, uv), follows);
    }
    if (unit_float(h) >= share * crowding) {
        return vec3f(0.0);
    }
    let chord = sqrt(chord2);
    let h3 = lowbias32(h2 ^ 0x1b873593u);
    let h4 = lowbias32(h3 ^ 0xcc9e2d51u);
    let magnitude = m + unit_float(h3);
    let r = unit_float(h4);
    var t = 3300.0 + 6500.0 * r * r;
    if (r > 0.93) {
        t = 10000.0 + 200000.0 * (r - 0.93);
    }
    let x = chord / reach;
    let window = (1.0 - x * x) * (1.0 - x * x);
    let profile = exp(-0.5 * chord2 / (sigma * sigma)) * window;
    return pow(10.0, -0.4 * magnitude) * profile * blackbody(min(t, 25000.0));
}

// Distant background stars + Milky Way with relativistic frequency shift g.
// Uses a slightly wider 0.85-pixel Gaussian footprint for temporal stability
// across dynamic preview resolution scaling, with exact 1 / sigma^2 flux
// conservation so integrated star brightness never shifts between preview and
// full resolution.
fn voyage_background_sky(d: vec3f, point: CubePoint, g: f32, pixel: f32, flags: u32) -> vec3f {
    let sigma = max(0.85, STAR_SIGMA) * pixel;
    let reach = STAR_REACH * sigma;
    let centre_reach = STAR_REACH * max(0.85, STAR_SIGMA) * (2.0 * render.tan_half_fov / f32(render.height));
    let span_reach = max(reach, centre_reach);
    let uv_bound = reach * (1.0 / 1.05);
    let sigma_ref = STAR_REFERENCE_PIXEL * STAR_SIGMA;
    let exposure = pow(10.0, 0.4 * STAR_FULL_PIXEL)
        * (sigma_ref / sigma)
        * (sigma_ref / sigma);
    let mw_glow = galaxy_glow(point.face, point.uv) * blackbody_shift_ratio(5400.0, g, flags);
    var stars = vec3f(0.0);
    // Geometric progression of star_count(m) avoids 2 pow(10, ...) calls per class:
    // 10^(0.5 m + 0.6) for m <= 9 (ratio sqrt(10)), 10^(5.1 + 0.38(m - 9)) above.
    var c_lo = 1.25892541; // pow(10.0, 0.5 * (-1.0) + 0.6) = 10^0.1
    for (var c = 0u; c < STAR_CLASSES; c++) {
        let m = STAR_BRIGHTEST + f32(c);
        let c_hi = c_lo * select(2.39883292, 3.16227766, m < 9.0);
        let count = c_hi - c_lo;
        c_lo = c_hi;
        let n = max(1.0, floor(sqrt(count / (6.0 * STAR_CELL_SHARE))));
        let share = count / (6.0 * n * n);
        let cell_size = 1.11 / n;
        if (span_reach > (1.0 + STAR_MARGIN) * cell_size) {
            break;
        }
        let own = min(floor(point.uv * n), vec2f(n - 1.0));
        var span = 0;
        if (span_reach > STAR_MARGIN * cell_size) {
            span = 1;
        }
        let near = star_cells(point.face, own, n, span);
        for (var k = 0u; k < near.count; k++) {
            let cell = near.cells[k];
            stars += voyage_star_light(
                cell.x,
                vec2f(f32(cell.y), f32(cell.z)),
                n,
                c,
                m,
                share,
                d,
                point,
                sigma,
                reach,
                uv_bound,
            );
        }
    }
    if (any(stars > vec3f(0.0))) {
        return mw_glow + exposure * stars * blackbody_shift_ratio(6200.0, g, flags);
    }
    return mw_glow;
}

// Approaching grand-design 3D spiral galaxy: oblate golden volumetric bulge,
// logarithmic 2-arm + flocculent spiral disk, blue-white star-forming knots,
// rose-pink H-II nebulae, resolved sparkling arm clusters, and dark dust lanes
// that also attenuate the background sky. Returns (rgb, transmittance).
struct GalaxyHit {
    rgb: vec3f,
    transmittance: f32,
}

fn spiral_galaxy(origin: vec3f, d: vec3f, g: f32, flags: u32) -> GalaxyHit {
    let gal_pos = render.voyage_gal.xyz;
    let gal_r = max(render.voyage_gal.w, 0.1);
    let rel = gal_pos - origin;
    let sc = dot(rel, d);
    if (sc < -gal_r * 1.2) {
        return GalaxyHit(vec3f(0.0), 1.0);
    }
    let b2 = max(dot(rel, rel) - sc * sc, 0.0);
    if (b2 > gal_r * gal_r * 1.56) {
        return GalaxyHit(vec3f(0.0), 1.0);
    }

    // Inclined grand-design orientation facing the approaching ship (+x) at a
    // dramatic ~52 deg tilt with a gentle roll.
    let gal_n = normalize(vec3f(-0.56, 0.24, 0.79));
    let gal_u = normalize(cross(vec3f(0.0, 0.0, 1.0), gal_n));
    let gal_v = cross(gal_n, gal_u);

    var light = vec3f(0.0);
    var trans = 1.0;

    // 1. 3D oblate volumetric core, bulge and soft outer stellar halo.
    // Smoothly window to exact zero well inside the bounding sphere (b = 1.25 * gal_r).
    if (sc > 0.0) {
        let p_close = origin + sc * d - gal_pos;
        let h_n = dot(p_close, gal_n);
        let r_ell = length(p_close + gal_n * (1.35 * h_n)) / gal_r;
        let b_norm = sqrt(b2) / gal_r;
        let env_win = smoothstep(1.18, 0.25, b_norm);
        let fade_near = smoothstep(0.4, 1.8, sc);
        let core = exp(-pow(max(r_ell / 0.048, 0.0), 0.92)) * 2.8;
        let bulge = exp(-pow(max(r_ell / 0.155, 0.0), 0.78)) * 0.72 * env_win;
        let halo = exp(-r_ell * 4.2) * 0.045 * env_win * env_win;
        let core_c = spectral_blackbody(5800.0, g, flags);
        let bulge_c = spectral_blackbody(3900.0, g, flags);
        let halo_c = spectral_blackbody(4800.0, g, flags);
        light += fade_near * (core * core_c + bulge * bulge_c + halo * halo_c);
    }

    // 2. Analytic intersection with the spiral disk plane.
    let denom = dot(d, gal_n);
    if (abs(denom) > 1e-4) {
        let s_hit = dot(rel, gal_n) / denom;
        if (s_hit > 0.4) {
            let p = origin + s_hit * d - gal_pos;
            let u = dot(p, gal_u) / gal_r;
            let v = dot(p, gal_v) / gal_r;
            let rho = length(vec2f(u, v));
            if (rho < 1.05) {
                let phi = atan2(v, u);
                let radial = exp(-2.15 * rho) * smoothstep(1.05, 0.42, rho);
                let n1 = fbm(vec3f(u * 3.8, v * 3.8, 1.7));
                let n2 = fbm(vec3f(u * 9.6 + 4.1, v * 9.6 - 2.3, 5.2));
                let n3 = fbm(vec3f(u * 23.0 - 1.9, v * 23.0 + 7.4, 9.1));

                // Logarithmic 2-arm grand-design spiral + flocculent spurs.
                let psi = 2.0 * phi - 5.3 * log(rho + 0.075) + 1.15 * (n1 - 0.5);
                let arm_main = pow(max(0.5 + 0.5 * cos(psi), 0.0), 2.5);
                let arm_spur = pow(max(0.5 + 0.5 * cos(2.0 * psi + 1.9 * (n1 - 0.5)), 0.0), 2.8) * 0.42;
                let filaments = 0.42 + 1.25 * n2 * (0.65 + 0.7 * n3);
                let disk_body = radial * (0.14 + 0.92 * arm_main + arm_spur) * filaments;

                // Inner warm disk transitioning to young blue-white outer arms.
                let outer_mix = smoothstep(0.08, 0.34, rho);
                let warm_c = spectral_blackbody(4500.0, g, flags);
                let arm_c = spectral_blackbody(11500.0, g, flags);
                let disk_col = mix(warm_c, arm_c, outer_mix);

                // Bright young O/B star-forming knots along the spiral ridge.
                let knots = arm_main
                    * smoothstep(0.45, 0.80, 0.5 * n2 + 0.5 * n3)
                    * smoothstep(0.07, 0.22, rho)
                    * smoothstep(0.98, 0.38, rho);
                let knot_c = spectral_blackbody(16500.0, g, flags);

                // H-II emission nebulae: true spectral line shifting (H-alpha,
                // [O III], H-beta) that vanishes into UV when UV is omitted or
                // flares into HDR whitish-blue when UV saturates.
                let hii = arm_main
                    * smoothstep(0.60, 0.86, n3)
                    * smoothstep(0.09, 0.25, rho)
                    * smoothstep(0.90, 0.36, rho);
                var hii_c = vec3f(0.0);
                if (hii > 1e-4) {
                    hii_c = hii_nebula_shifted(g, flags);
                }

                // Sparkling resolved star clusters visible on close approach.
                let cg = vec2f(u, v) * 28.0;
                let ci = floor(cg);
                let cf = cg - ci;
                let ch = hash4(bitcast<u32>(i32(ci.x)), bitcast<u32>(i32(ci.y)), 0x9e3779b9u, 7u);
                let cpos = vec2f(unit_float(ch), unit_float(lowbias32(ch ^ 0x85ebca6bu)));
                let cdist = length(cf - (0.2 + 0.6 * cpos));
                let cshow = select(0.0, 1.0, unit_float(lowbias32(ch ^ 0xc2b2ae35u)) < 0.45);
                let cluster = cshow
                    * exp(-cdist * cdist * 58.0)
                    * (0.25 + 0.9 * arm_main)
                    * radial;

                // Dark absorbing dust lanes winding inside each bright arm.
                let dust_ridge = pow(max(0.5 + 0.5 * cos(psi + 0.62), 0.0), 3.0);
                let tau = 1.75
                    * dust_ridge
                    * smoothstep(0.30, 0.72, n2)
                    * smoothstep(0.05, 0.18, rho)
                    * smoothstep(0.94, 0.36, rho);
                let dust_ext = exp(-tau * vec3f(1.25, 1.0, 0.78));
                trans = exp(-tau * 0.85);

                let fade_near = smoothstep(0.4, 1.8, s_hit);
                let disk_light = (0.78 * disk_body * disk_col
                    + 0.85 * knots * knot_c
                    + 0.42 * hii * hii_c
                    + 1.35 * cluster * knot_c) * dust_ext;
                light += fade_near * disk_light;
            }
        }
    }

    return GalaxyHit(light, trans);
}

// 3D foreground starfield streaming past the ship: fast 24-cell 3D DDA along
// the geodesic exit ray (origin + s * d). Every star is automatically lensed by
// the warp bubble, aberrated in SR, and Doppler shifted by the pixel's g.
fn foreground_stars(origin: vec3f, d: vec3f, g: f32, pixel: f32, flags: u32) -> vec3f {
    const CELL: f32 = 3.2;
    const MARGIN: f32 = 0.16;
    const STEPS: i32 = 36;

    let pos_g = origin / CELL;
    var cell = vec3i(floor(pos_g));
    let step_i = vec3i(
        select(-1, 1, d.x >= 0.0),
        select(-1, 1, d.y >= 0.0),
        select(-1, 1, d.z >= 0.0),
    );
    let inv_d = vec3f(
        select(1e30, 1.0 / abs(d.x), abs(d.x) > 1e-6),
        select(1e30, 1.0 / abs(d.y), abs(d.y) > 1e-6),
        select(1e30, 1.0 / abs(d.z), abs(d.z) > 1e-6),
    );
    let frac = pos_g - floor(pos_g);
    var t_max = vec3f(
        select(frac.x, 1.0 - frac.x, d.x >= 0.0) * inv_d.x,
        select(frac.y, 1.0 - frac.y, d.y >= 0.0) * inv_d.y,
        select(frac.z, 1.0 - frac.z, d.z >= 0.0) * inv_d.z,
    );

    var acc = vec3f(0.0);
    // Nyquist-safe pixel-footprint Gaussian with exact (sigma_ref / base_sigma)^2
    // energy conservation across dynamic preview resolution scaling.
    const FG_STAR_SIGMA_REF: f32 = 0.0009;
    let base_sigma = max(0.88 * pixel, FG_STAR_SIGMA_REF);
    let fg_energy = (FG_STAR_SIGMA_REF / base_sigma) * (FG_STAR_SIGMA_REF / base_sigma);
    // Conservative upper bound on reach (near_bloom <= 1 + 1.35 * exp(-0.55 * 0.24) < 2.2)
    // so ~99.5% of DDA slots reject on squared distance without sqrt, exp, or h4/h5.
    let max_reach = 4.2 * 2.2 * base_sigma;
    // Include a 3rd slot for cold interstellar brown dwarfs (T_rest 170..1150 K)
    // once blueshift is strong enough to bring them into visible light.
    let slots = select(2u, 3u, g > 1.35);

    for (var step = 0; step < STEPS; step++) {
        // Two optical star slots + one cold IR-only brown-dwarf slot per 3D cell.
        for (var slot = 0u; slot < slots; slot++) {
            let h0 = hash4(
                bitcast<u32>(cell.x),
                bitcast<u32>(cell.y),
                bitcast<u32>(cell.z),
                0x243f6a88u ^ (slot * 0x9e3779b9u),
            );
            let chance = select(0.62, 0.52, slot == 2u);
            if (unit_float(h0) < chance) {
                let h1 = lowbias32(h0 ^ 0x68e31da4u);
                let h2 = lowbias32(h1 ^ 0xb5297a4du);
                let h3 = lowbias32(h2 ^ 0x1b873593u);
                let local = vec3f(MARGIN) + (1.0 - 2.0 * MARGIN)
                    * vec3f(unit_float(h1), unit_float(h2), unit_float(h3));
                let p = (vec3f(cell) + local) * CELL;
                let rel = p - origin;
                let s = dot(rel, d);
                if (s > 0.55 && s < 56.0) {
                    let perp_v = rel - s * d;
                    let perp2 = dot(perp_v, perp_v);
                    let max_p = max_reach * s;
                    if (perp2 < max_p * max_p) {
                        // Close passing stars swell slightly for crisp 3D depth cue.
                        let near_bloom = 1.0 + 1.35 * exp(-s * 0.24);
                        let sigma = base_sigma * near_bloom;
                        let reach = 4.2 * sigma;
                        let r_p = reach * s;
                        if (perp2 < r_p * r_p) {
                            let ang = sqrt(perp2) / s;
                            let h4 = lowbias32(h3 ^ 0xcc9e2d51u);
                            let h5 = lowbias32(h4 ^ 0x85ebca6bu);
                            let q = ang / sigma;
                            let x = ang / reach;
                            let win = (1.0 - x * x) * (1.0 - x * x);
                            let profile = (exp(-0.5 * q * q) + 0.16 * exp(-0.08 * q * q)) * win;
                            let lum = 1.8 + 26.0 * pow(unit_float(h4), 2.8);
                            let fade = smoothstep(0.55, 2.0, s) * smoothstep(56.0, 32.0, s);
                            let flux = fade * lum * fg_energy / (s * s + 1.1);
                            let r_temp = unit_float(h5);
                            if (slot == 2u) {
                                // Cold brown dwarf (170..1150 K): invisible at rest,
                                // ignites crimson -> gold -> white when blueshifted.
                                let t_ir = 170.0 * pow(6.76, r_temp);
                                acc += flux * 0.85 * profile * spectral_blackbody_ir(t_ir, g, flags);
                            } else {
                                var temp = 3300.0 + 7200.0 * r_temp * r_temp;
                                if (r_temp > 0.90) {
                                    temp = 10500.0 + 110000.0 * (r_temp - 0.90);
                                }
                                temp = min(temp, 24000.0);
                                acc += flux * profile * spectral_blackbody(temp, g, flags);
                            }
                        }
                    }
                }
            }
        }
        // Advance 3D DDA to the next cell along d.
        if (t_max.x <= t_max.y && t_max.x <= t_max.z) {
            if (t_max.x * CELL > 58.0) {
                break;
            }
            t_max.x += inv_d.x;
            cell.x += step_i.x;
        } else if (t_max.y <= t_max.z) {
            if (t_max.y * CELL > 58.0) {
                break;
            }
            t_max.y += inv_d.y;
            cell.y += step_i.y;
        } else {
            if (t_max.z * CELL > 58.0) {
                break;
            }
            t_max.z += inv_d.z;
            cell.z += step_i.z;
        }
    }
    return acc;
}

// Evaluates linear HDR radiance for a voyage sky ray; final SDR/HDR tone
// mapping, bloom + diffraction spikes, auto-exposure and optional vignette
// run in the separate post_voyage.wgsl pass on rgba16float so post-processing
// operates in linear light without adding register pressure to the integrator.
fn voyage_sky(d: vec3f, g: f32, pixel: f32) -> vec3f {
    let flags = render.voyage_flags;
    let doppler_on = (flags & VOYAGE_DOPPLER) != 0u;
    let g_eff = select(1.0, clamp(g, 0.01, 10000.0), doppler_on);
    let origin = render.voyage_pos.xyz;
    let point = cube_point(d);

    var linear = voyage_background_sky(d, point, g_eff, pixel, flags);
    if (doppler_on) {
        linear += voyage_ir_deep_field(d, point, g_eff, pixel, flags);
        linear += voyage_cmb(g_eff, flags);
    }
    if ((flags & VOYAGE_GALAXY) != 0u) {
        let gal = spiral_galaxy(origin, d, g_eff, flags);
        linear = linear * gal.transmittance + gal.rgb;
    }
    if ((flags & VOYAGE_STARFIELD) != 0u) {
        linear += foreground_stars(origin, d, g_eff, pixel, flags);
    }
    // Keep values strictly finite inside f16 range (max 65504) for rgba16float.
    return clamp(linear, vec3f(-1000.0), vec3f(4000.0));
}

// Sub-pixel R2 quasi-random jitter (Roberts 2018) across refinement samples;
// sample 0 lands on the exact pixel centre (0.5, 0.5) so interactive single-
// sample previews and sample-0 diagnostic probes stay centred.
fn stars_pixel(px: u32, py: u32) -> vec2f {
    return fract(vec2f(0.5) + f32(batch.sample) * vec2f(0.7548776662, 0.5698402910));
}

// Encodes ray classification in the linear-HDR target's alpha channel for
// post_voyage.wgsl so trapped/captured horizons stay exact pitch black and
// diagnostic failure flags bypass exposure/bloom/tonemapping even when
// read_diagnostics is false:
//   0.0  untraced (cleared)
//   0.25 failed / cancelled diagnostic flag
//   0.5  captured / trapped black horizon
//   1.0  sky (linear HDR radiance)
fn stars_pixel_alpha(code: u32) -> f32 {
    if (render.sky != SKY_STARS || (render.voyage_flags & VOYAGE_ACTIVE) == 0u) {
        return 1.0;
    }
    if (code == CLASS_CAPTURED || code == CLASS_TRAPPED) {
        return 0.5;
    }
    if (class_failed(code) || code == CLASS_CANCELLED) {
        return 0.25;
    }
    return 1.0;
}

// Voyage sky shading runs in its own compacted advance_shade pass
// (env_sky_deferred = true), so advance never compiles voyage_sky or BB_LUT
// into its geodesic integration kernel.
fn stars_sky(d: vec3f, g: f32, pixel: f32) -> vec3f {
    return vec3f(0.0);
}

fn env_sky_deferred() -> bool {
    return true;
}

fn env_sky_shade(d: vec3f, g: f32, pixel: f32) -> vec3f {
    if (render.sky == SKY_STARS) {
        if ((render.voyage_flags & VOYAGE_ACTIVE) != 0u) {
            return voyage_sky(d, g, pixel);
        }
        return star_sky(d, pixel);
    }
    return sky_color(d) / 255.0;
}

fn env_use_hamiltonian_bubbles() -> bool {
    return true;
}
