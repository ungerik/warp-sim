// warp-sim voyage linear-HDR post-processing pass:
//   1. accum_sample       -- R2 sub-pixel jitter accumulation in linear f16 HDR
//                            (preserving exact horizon tags and failure flags)
//   2. exposure_reduce    -- stratified log-average luminance & smooth eye
//                            adaptation (auto-exposure; skips untraced & horizon)
//   3. bloom_prefilter    -- 13-tap Karis (2013) firefly-safe soft-knee prefilter
//   4. bloom_downsample   -- 13-tap Jimenez (2014) hierarchical downsample
//   5. bloom_upsample     -- 9-tap tent filter upsample with conservative blend
//   6. diffraction_spikes -- subtle 6-point hexagonal aperture spikes on intense
//                            blueshifted stars and the spiral galaxy core
//   7. post_composite     -- combines linear HDR + bloom + spikes + exposure +
//                            optional cos^4 lens vignette + chromaticity-
//                            preserving SDR / Extended-sRGB HDR tone mapping
//
// Non-GR camera-optics layers (bloom + diffraction spikes, auto-exposure,
// optical vignette) are gated independently by PostParams.flags (VOYAGE_BLOOM,
// VOYAGE_AUTO_EXPOSURE, VOYAGE_VIGNETTE) per docs/designs/warp-sim.md
// Premises 5-6. Captured/trapped horizons (alpha == 0.5) stay exact pitch
// black (0, 0, 0), and failed diagnostic flags (alpha == 0.25) bypass all
// optics and tone mapping.

const VOYAGE_HDR: u32 = 16u;
const VOYAGE_BLOOM: u32 = 32u;
const VOYAGE_AUTO_EXPOSURE: u32 = 64u;
const VOYAGE_VIGNETTE: u32 = 128u;

// Mirrored by render::post::PostParams (32 bytes).
struct PostParams {
    offset: u32,
    count: u32,
    sample: u32,
    flags: u32,
    dt_sec: f32,
    bloom_weight: f32,
    spike_weight: f32,
    vignette_str: f32,
}

// Persistent 16-byte eye-adaptation state shared across preview resizes and
// full-resolution refinement in LiveRender (mirrored by render::post::ExposureState).
struct ExposureState {
    current_ev: f32,
    target_ev: f32,
    avg_lum: f32,
    initialized: u32,
}

@group(0) @binding(0) var<uniform> post: PostParams;
@group(0) @binding(1) var src_a: texture_2d<f32>;
@group(0) @binding(2) var src_b: texture_2d<f32>;
@group(0) @binding(3) var src_c: texture_2d<f32>;
@group(0) @binding(4) var linear_sampler: sampler;
@group(0) @binding(5) var<storage, read> exposure_ro: ExposureState;
@group(0) @binding(6) var dst_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(7) var<storage, read_write> hdr_means: array<vec4f>;
@group(0) @binding(8) var<storage, read_write> exposure_rw: ExposureState;

fn luminance(c: vec3f) -> f32 {
    return dot(max(c, vec3f(0.0)), vec3f(0.2126, 0.7152, 0.0722));
}

fn srgb_encode(c: vec3f) -> vec3f {
    let low = 12.92 * c;
    let high = 1.055 * pow(max(c, vec3f(0.0)), vec3f(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3f(0.0031308));
}

// Extended-range sRGB transfer function (IEC 61966-2-1 / W3C ExtendedSrgb):
// matches standard sRGB identically on [0, 1], drives HDR peak brightness for
// values > 1, and preserves wide-gamut (P3) chromaticity for negative channels.
fn srgb_encode_extended(c: vec3f) -> vec3f {
    let a = abs(c);
    let low = 12.92 * a;
    let high = 1.055 * pow(max(a, vec3f(1e-7)), vec3f(1.0 / 2.4)) - 0.055;
    return sign(c) * select(high, low, a <= vec3f(0.0031308));
}

// Chromaticity-preserving tone map for voyage scenes.
// - SDR (hdr = false): compresses smoothly into [0, 1] sRGB, desaturating
//   out-of-gamut spectral violet/crimson toward luminance instead of distorting hue.
// - HDR (hdr = true): maps highlights smoothly up to HDR_PEAK (6.5x SDR white)
//   in extended sRGB (Rgba16Float + ExtendedSrgb), preserving wide-gamut P3
//   spectral saturation while letting bright blueshifted cores blaze in HDR.
fn voyage_tonemap(c: vec3f, hdr: bool) -> vec3f {
    let lum = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    let peak_in = max(c.x, max(c.y, c.z));
    if (peak_in <= 1e-7) {
        return vec3f(0.0);
    }
    // Deep spectral violet (395-430 nm) has tiny CIE Y but strong blue energy;
    // floor effective luminance so spectral violet stays visibly luminous.
    let eff_lum = max(lum, peak_in * 0.14);

    if (hdr) {
        const HDR_PEAK: f32 = 6.5;
        let mapped_lum = HDR_PEAK * (1.0 - exp(-eff_lum / HDR_PEAK));
        var out = c * (mapped_lum / eff_lum);
        // Keep out-of-sRGB-gamut spectral violet/crimson inside P3 range.
        out = max(out, vec3f(-0.32 * mapped_lum));
        let max_ch = max(out.x, max(out.y, out.z));
        let ch_cap = HDR_PEAK * 1.15;
        if (max_ch > ch_cap) {
            out = out * (ch_cap / max_ch);
        }
        // Roll only extreme star/galaxy cores gently toward neutral HDR white.
        let core_roll = smoothstep(4.0, 24.0, eff_lum) * 0.45;
        out = mix(out, vec3f(mapped_lum), core_roll);
        return srgb_encode_extended(out);
    }

    // SDR path: bring negative out-of-sRGB-gamut components back to gamut
    // along constant luminance before shoulder compression.
    var sdr_c = c;
    let min_ch = min(sdr_c.x, min(sdr_c.y, sdr_c.z));
    if (min_ch < 0.0) {
        let l_safe = max(eff_lum, 1e-6);
        let t = l_safe / (l_safe - min_ch);
        sdr_c = vec3f(l_safe) + t * (sdr_c - vec3f(l_safe));
    }
    let mapped_lum = 1.0 - exp(-eff_lum);
    var out = sdr_c * (mapped_lum / eff_lum);
    let peak = max(out.x, max(out.y, out.z));
    if (peak > 1.0) {
        out = out / peak;
    }
    let white_blend = smoothstep(2.4, 16.0, eff_lum) * 0.45;
    out = mix(out, vec3f(mapped_lum), white_blend);
    return srgb_encode(clamp(out, vec3f(0.0), vec3f(1.0)));
}

// ---- 1. Linear-HDR sub-pixel jitter accumulation ----
// Blends batch pixels [post.offset, post.offset + post.count) from hdr_sample
// (src_a) into hdr_means and writes hdr_accum (dst_tex). Only dispatched when
// samples > 1; live 1-sample previews read hdr_sample directly.
@compute @workgroup_size(64, 1, 1)
fn accum_sample(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    if (i >= post.count) {
        return;
    }
    let dims = textureDimensions(src_a);
    let p = post.offset + i;
    let coord = vec2u(p % dims.x, p / dims.x);
    let cur = textureLoad(src_a, coord, 0);

    var mean_rgb = cur.rgb;
    var mean_a = cur.a;

    if (post.sample > 0u) {
        let prev = hdr_means[p];
        let prev_rgb = prev.rgb;
        let prev_a = prev.a;

        if (prev_a < 0.375) {
            // A previous sample recorded a failure flag: never average it away.
            mean_rgb = prev_rgb;
            mean_a = prev_a;
        } else if (cur.a < 0.375) {
            // This sample recorded a failure flag: keep it.
            mean_rgb = cur.rgb;
            mean_a = cur.a;
        } else {
            let w = 1.0 / f32(post.sample + 1u);
            mean_rgb = mix(prev_rgb, cur.rgb, w);
            // Keep exact horizon tag (0.5) when every sample hit a horizon;
            // promote boundary pixels that mixed sky and horizon to sky (1.0)
            // so their silhouette antialiases smoothly.
            mean_a = select(1.0, 0.5, prev_a < 0.75 && cur.a < 0.75);
        }
    }

    let safe_rgb = clamp(mean_rgb, vec3f(-1000.0), vec3f(4000.0));
    hdr_means[p] = vec4f(safe_rgb, mean_a);
    textureStore(dst_tex, coord, vec4f(safe_rgb, mean_a));
}

// ---- 2. Auto-exposure (eye adaptation) reduction ----
var<workgroup> exp_log_sum: array<f32, 256>;
var<workgroup> exp_w_sum: array<f32, 256>;

@compute @workgroup_size(16, 16, 1)
fn exposure_reduce(
    @builtin(local_invocation_id) lid: vec3u,
    @builtin(local_invocation_index) lidx: u32,
) {
    if ((post.flags & VOYAGE_AUTO_EXPOSURE) == 0u) {
        if (lidx == 0u) {
            exposure_rw.current_ev = 1.0;
            exposure_rw.target_ev = 1.0;
            exposure_rw.avg_lum = 0.085;
            exposure_rw.initialized = 0u;
        }
        return;
    }

    let dims = textureDimensions(src_a);
    let wf = f32(dims.x);
    let hf = f32(dims.y);
    var lsum = 0.0;
    var wsum = 0.0;

    // 16x16 threads x 4x3 taps = 64x48 (3,072) stratified samples across the frame.
    for (var sy = 0u; sy < 3u; sy++) {
        let v = (f32(lid.y * 3u + sy) + 0.5) / 48.0;
        let py = min(u32(v * hf), dims.y - 1u);
        for (var sx = 0u; sx < 4u; sx++) {
            let u = (f32(lid.x * 4u + sx) + 0.5) / 64.0;
            let px = min(u32(u * wf), dims.x - 1u);
            let tex = textureLoad(src_a, vec2u(px, py), 0);
            // Skip untraced pixels (0.0), failure flags (0.25), and black
            // horizons (0.5) so a shadow does not overexpose the sky.
            if (tex.a < 0.75) {
                continue;
            }
            let lum = luminance(tex.rgb);
            let dc = vec2f(u - 0.5, v - 0.5) * 2.0;
            let w_center = 0.55 + 0.45 * exp(-1.2 * dot(dc, dc));
            // Downweight deep black space slightly so bright forward headlights
            // and galaxies steer adaptation while dim rear fields still lift.
            let w_dark = mix(0.22, 1.0, smoothstep(0.002, 0.04, lum));
            let w = w_center * w_dark;
            lsum += w * log2(clamp(lum, 0.0015, 512.0));
            wsum += w;
        }
    }

    exp_log_sum[lidx] = lsum;
    exp_w_sum[lidx] = wsum;
    workgroupBarrier();

    for (var stride = 128u; stride > 0u; stride >>= 1u) {
        if (lidx < stride) {
            exp_log_sum[lidx] += exp_log_sum[lidx + stride];
            exp_w_sum[lidx] += exp_w_sum[lidx + stride];
        }
        workgroupBarrier();
    }

    if (lidx == 0u) {
        let total_w = exp_w_sum[0];
        if (total_w > 1e-4) {
            let avg_lum = exp2(exp_log_sum[0] / total_w);
            let hdr = (post.flags & VOYAGE_HDR) != 0u;
            let key = select(0.085, 0.12, hdr);
            // Sub-linear adaptation (exponent 0.55) preserves perceived energy
            // contrast between bright forward blueshift and dim redshifted rear
            // while preventing headlight blowout and keeping rear stars legible.
            let target_ev = clamp(pow(key / max(avg_lum, 1e-4), 0.55), 0.06, 3.2);
            var cur_ev = target_ev;
            if (post.dt_sec > 0.0 && exposure_rw.initialized != 0u) {
                // Asymmetric eye adaptation: faster to bright light (0.22 s),
                // slower to darkness (0.55 s), interpolated in log2 stops.
                let tau = select(0.55, 0.22, target_ev < exposure_rw.current_ev);
                let alpha = 1.0 - exp(-clamp(post.dt_sec, 0.0, 0.5) / tau);
                let log_cur = log2(clamp(exposure_rw.current_ev, 0.01, 16.0));
                let log_tgt = log2(target_ev);
                cur_ev = exp2(mix(log_cur, log_tgt, alpha));
            }
            exposure_rw.current_ev = cur_ev;
            exposure_rw.target_ev = target_ev;
            exposure_rw.avg_lum = avg_lum;
            exposure_rw.initialized = 1u;
        } else if (exposure_rw.initialized == 0u) {
            exposure_rw.current_ev = 1.0;
            exposure_rw.target_ev = 1.0;
            exposure_rw.avg_lum = 0.085;
        }
    }
}

// ---- 3. Hierarchical Karis / Jimenez bloom pyramid ----

fn soft_threshold(c: vec3f, threshold: f32, knee: f32) -> vec3f {
    let pos = max(c, vec3f(0.0));
    let br = max(pos.x, max(pos.y, pos.z));
    if (br <= 1e-6) {
        return vec3f(0.0);
    }
    let rq = clamp(br - threshold + knee, 0.0, 2.0 * knee);
    let soft = (rq * rq) / max(4.0 * knee, 1e-5);
    let contrib = max(soft, br - threshold) / br;
    let out = pos * contrib;
    // Softly cap extreme single-texel radiance so a blazing star cannot flood
    // the entire pyramid with NaN or white wash.
    let l = luminance(out);
    if (l > 24.0) {
        return out * (24.0 / l);
    }
    return out;
}

fn sample_sky_exposed(uv: vec2f, ev: f32) -> vec3f {
    let s = textureSampleLevel(src_a, linear_sampler, uv, 0.0);
    // Exclude untraced pixels (0.0), diagnostic flags (0.25) and horizons (0.5).
    let valid = smoothstep(0.55, 0.85, s.a);
    return max(s.rgb, vec3f(0.0)) * (ev * valid);
}

fn karis_group(a: vec3f, b: vec3f, c: vec3f, d: vec3f, thresh: f32, knee: f32) -> vec4f {
    let avg = 0.25 * (
        soft_threshold(a, thresh, knee)
        + soft_threshold(b, thresh, knee)
        + soft_threshold(c, thresh, knee)
        + soft_threshold(d, thresh, knee)
    );
    let w = 1.0 / (1.0 + luminance(avg));
    return vec4f(avg * w, w);
}

// First downsample (full -> mip 0 at W/2 x H/2): 13-tap Jimenez pattern with
// Karis (2013) inverse-luminance group weights to suppress sub-pixel star
// fireflies and keep temporal bloom rock-steady.
@compute @workgroup_size(8, 8, 1)
fn bloom_prefilter(@builtin(global_invocation_id) gid: vec3u) {
    let dst_dims = textureDimensions(dst_tex);
    if (gid.x >= dst_dims.x || gid.y >= dst_dims.y) {
        return;
    }
    let src_dims = textureDimensions(src_a);
    let texel = vec2f(1.0) / vec2f(src_dims);
    let uv = (vec2f(gid.xy) + vec2f(0.5)) / vec2f(dst_dims);
    let ev = select(1.0, exposure_ro.current_ev, (post.flags & VOYAGE_AUTO_EXPOSURE) != 0u);

    let a = sample_sky_exposed(uv + texel * vec2f(-2.0,  2.0), ev);
    let b = sample_sky_exposed(uv + texel * vec2f( 0.0,  2.0), ev);
    let c = sample_sky_exposed(uv + texel * vec2f( 2.0,  2.0), ev);
    let d = sample_sky_exposed(uv + texel * vec2f(-1.0,  1.0), ev);
    let e = sample_sky_exposed(uv + texel * vec2f( 1.0,  1.0), ev);
    let f = sample_sky_exposed(uv + texel * vec2f(-2.0,  0.0), ev);
    let g = sample_sky_exposed(uv,                             ev);
    let h = sample_sky_exposed(uv + texel * vec2f( 2.0,  0.0), ev);
    let i = sample_sky_exposed(uv + texel * vec2f(-1.0, -1.0), ev);
    let j = sample_sky_exposed(uv + texel * vec2f( 1.0, -1.0), ev);
    let k = sample_sky_exposed(uv + texel * vec2f(-2.0, -2.0), ev);
    let l = sample_sky_exposed(uv + texel * vec2f( 0.0, -2.0), ev);
    let m = sample_sky_exposed(uv + texel * vec2f( 2.0, -2.0), ev);

    const THRESH: f32 = 1.05;
    const KNEE: f32 = 0.65;

    let g0 = karis_group(d, e, i, j, THRESH, KNEE) * 0.5;
    let g1 = karis_group(a, b, g, f, THRESH, KNEE) * 0.125;
    let g2 = karis_group(b, c, h, g, THRESH, KNEE) * 0.125;
    let g3 = karis_group(f, g, l, k, THRESH, KNEE) * 0.125;
    let g4 = karis_group(g, h, m, l, THRESH, KNEE) * 0.125;

    let sum_rgb = g0.rgb + g1.rgb + g2.rgb + g3.rgb + g4.rgb;
    let sum_w = g0.w + g1.w + g2.w + g3.w + g4.w;
    let out = sum_rgb / max(sum_w, 1e-5);
    textureStore(dst_tex, gid.xy, vec4f(out, 1.0));
}

// Subsequent pyramid downsamples (mip k -> mip k+1): 13-tap Jimenez filter.
@compute @workgroup_size(8, 8, 1)
fn bloom_downsample(@builtin(global_invocation_id) gid: vec3u) {
    let dst_dims = textureDimensions(dst_tex);
    if (gid.x >= dst_dims.x || gid.y >= dst_dims.y) {
        return;
    }
    let src_dims = textureDimensions(src_a);
    let texel = vec2f(1.0) / vec2f(src_dims);
    let uv = (vec2f(gid.xy) + vec2f(0.5)) / vec2f(dst_dims);

    let a = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f(-2.0,  2.0), 0.0).rgb;
    let b = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f( 0.0,  2.0), 0.0).rgb;
    let c = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f( 2.0,  2.0), 0.0).rgb;
    let d = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f(-1.0,  1.0), 0.0).rgb;
    let e = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f( 1.0,  1.0), 0.0).rgb;
    let f = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f(-2.0,  0.0), 0.0).rgb;
    let g = textureSampleLevel(src_a, linear_sampler, uv,                             0.0).rgb;
    let h = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f( 2.0,  0.0), 0.0).rgb;
    let i = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f(-1.0, -1.0), 0.0).rgb;
    let j = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f( 1.0, -1.0), 0.0).rgb;
    let k = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f(-2.0, -2.0), 0.0).rgb;
    let l = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f( 0.0, -2.0), 0.0).rgb;
    let m = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f( 2.0, -2.0), 0.0).rgb;

    let out = g * 0.125
        + (a + c + k + m) * 0.03125
        + (b + f + h + l) * 0.0625
        + (d + e + i + j) * 0.125;
    textureStore(dst_tex, gid.xy, vec4f(max(out, vec3f(0.0)), 1.0));
}

// Pyramid upsample (src_a = coarser mip, src_b = finer down mip -> dst_tex):
// 9-tap 3x3 tent filter (Jimenez 2014) with conservative 0.72 octave decay.
@compute @workgroup_size(8, 8, 1)
fn bloom_upsample(@builtin(global_invocation_id) gid: vec3u) {
    let dst_dims = textureDimensions(dst_tex);
    if (gid.x >= dst_dims.x || gid.y >= dst_dims.y) {
        return;
    }
    let low_dims = textureDimensions(src_a);
    let texel = vec2f(1.0) / vec2f(low_dims);
    let uv = (vec2f(gid.xy) + vec2f(0.5)) / vec2f(dst_dims);

    let t0 = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f(-1.0,  1.0), 0.0).rgb;
    let t1 = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f( 0.0,  1.0), 0.0).rgb;
    let t2 = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f( 1.0,  1.0), 0.0).rgb;
    let t3 = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f(-1.0,  0.0), 0.0).rgb;
    let t4 = textureSampleLevel(src_a, linear_sampler, uv,                             0.0).rgb;
    let t5 = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f( 1.0,  0.0), 0.0).rgb;
    let t6 = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f(-1.0, -1.0), 0.0).rgb;
    let t7 = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f( 0.0, -1.0), 0.0).rgb;
    let t8 = textureSampleLevel(src_a, linear_sampler, uv + texel * vec2f( 1.0, -1.0), 0.0).rgb;

    let tent = (t0 + t2 + t6 + t8) * (1.0 / 16.0)
        + (t1 + t3 + t5 + t7) * (2.0 / 16.0)
        + t4 * (4.0 / 16.0);
    let fine = textureLoad(src_b, gid.xy, 0).rgb;
    textureStore(dst_tex, gid.xy, vec4f(fine + tent * 0.72, 1.0));
}

// ---- 4. Subtle 6-point hexagonal aperture diffraction spikes ----
// Evaluates 3 aperture axes (0, 60, 120 deg) on Karis-prefiltered mip 0
// (src_a) with a higher bright-source threshold so only intensely bright /
// blueshifted stars and the spiral galaxy core acquire crisp optical spikes.
@compute @workgroup_size(8, 8, 1)
fn diffraction_spikes(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(dst_tex);
    if (gid.x >= dims.x || gid.y >= dims.y) {
        return;
    }
    let inv_dims = vec2f(1.0) / vec2f(dims);
    let uv = (vec2f(gid.xy) + vec2f(0.5)) * inv_dims;

    // Three hexagonal-vane axes rotated 15 deg from horizontal so spikes sit
    // slightly off the pixel grid and avoid stair-stepping.
    var axes = array<vec2f, 3>(
        vec2f(0.9659258, 0.2588190),   //  15 deg
        vec2f(0.2588190, 0.9659258),   //  75 deg
        vec2f(-0.7071068, 0.7071068),  // 135 deg
    );

    const SPIKE_THRESH: f32 = 1.4;
    const SPIKE_KNEE: f32 = 0.8;
    var acc = vec3f(0.0);

    for (var a = 0u; a < 3u; a++) {
        let dir = axes[a] * inv_dims;
        for (var k = 1u; k <= 7u; k++) {
            let kf = f32(k);
            // Quadratic step growth reaches ~38 half-res texels (~76 full-res px).
            let dist = kf * (1.0 + 0.62 * kf);
            let w = exp(-0.36 * kf) * 0.14;
            let off = dir * dist;
            // Subtle wavelength dispersion along the diffraction vane (theta ~ lambda/D).
            let tint = mix(vec3f(1.0), vec3f(1.08, 1.0, 0.92), kf * (1.0 / 7.0));
            let s_pos = soft_threshold(
                textureSampleLevel(src_a, linear_sampler, uv + off, 0.0).rgb,
                SPIKE_THRESH,
                SPIKE_KNEE,
            );
            let s_neg = soft_threshold(
                textureSampleLevel(src_a, linear_sampler, uv - off, 0.0).rgb,
                SPIKE_THRESH,
                SPIKE_KNEE,
            );
            acc += (s_pos + s_neg) * (w * tint);
        }
    }

    textureStore(dst_tex, gid.xy, vec4f(acc, 1.0));
}

// ---- 5. Final linear-HDR composite & SDR/Extended-sRGB tone map ----
// src_a = linear HDR (hdr_accum or hdr_sample), src_b = bloom (up[0]),
// src_c = diffraction spikes, dst_tex = Session::image.
@compute @workgroup_size(8, 8, 1)
fn post_composite(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(dst_tex);
    if (gid.x >= dims.x || gid.y >= dims.y) {
        return;
    }
    let raw = textureLoad(src_a, gid.xy, 0);

    // Untraced pixel: stay transparent so live preview shows through underneath.
    if (raw.a < 0.125) {
        textureStore(dst_tex, gid.xy, vec4f(0.0, 0.0, 0.0, 0.0));
        return;
    }
    // Failed / cancelled diagnostic flag: preserve exact flag colour untouched.
    if (raw.a < 0.375) {
        textureStore(dst_tex, gid.xy, vec4f(raw.rgb, 1.0));
        return;
    }
    // Captured / trapped black horizon: stay exact pitch black (0, 0, 0).
    if (raw.a < 0.75) {
        textureStore(dst_tex, gid.xy, vec4f(0.0, 0.0, 0.0, 1.0));
        return;
    }

    let ev = select(1.0, exposure_ro.current_ev, (post.flags & VOYAGE_AUTO_EXPOSURE) != 0u);
    var linear = raw.rgb * ev;

    if ((post.flags & VOYAGE_BLOOM) != 0u) {
        let uv = (vec2f(gid.xy) + vec2f(0.5)) / vec2f(dims);
        let bloom = textureSampleLevel(src_b, linear_sampler, uv, 0.0).rgb;
        let spikes = textureSampleLevel(src_c, linear_sampler, uv, 0.0).rgb;
        linear += bloom * post.bloom_weight + spikes * post.spike_weight;
    }

    if ((post.flags & VOYAGE_VIGNETTE) != 0u) {
        let ndc = (vec2f(gid.xy) + vec2f(0.5)) / vec2f(dims) * 2.0 - vec2f(1.0);
        let aspect = f32(dims.x) / max(f32(dims.y), 1.0);
        let r2 = dot(ndc * vec2f(aspect, 1.0), ndc * vec2f(aspect, 1.0))
            / (aspect * aspect + 1.0);
        let cos2 = 1.0 / (1.0 + post.vignette_str * r2);
        linear *= cos2 * cos2;
    }

    let hdr = (post.flags & VOYAGE_HDR) != 0u;
    let mapped = voyage_tonemap(linear, hdr);
    textureStore(dst_tex, gid.xy, vec4f(mapped, 1.0));
}
