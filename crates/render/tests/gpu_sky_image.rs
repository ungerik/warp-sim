//! GPU tests of the picture sky (`render::sky_image`), local only:
//! `WARP_GPU_TESTS=1 cargo test -p render --test gpu_sky_image`.
//!
//! - every sky pixel shows the picture where its ray went, the right way
//!   round, for a panorama and for a mirrored photo, behind one black hole
//!   and behind two charged ones;
//! - the filter: close to the edge of the shadow, where one pixel covers
//!   the sky many times over, the image is near the mean of many rays per
//!   pixel, and hardly changes when the camera turns by half a pixel;
//! - how the image is cut into batches does not show, nor do the rays of the
//!   picture before.
//!
//! With `WARP_SIM_UPDATE_DOCS=1` the filter test also writes
//! `docs/photo-sky/ring.png`, the figure of README's photo-sky section.

use std::f64::consts::{PI, TAU};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use geodesic::TerminationClass;
use metric::{Analytic, ChargedHole, MajumdarPapapetrou};
use oracle::{Camera, Job, Settings};
use render::{
    CameraRays, EditPolicy, GpuJob, GpuSettings, Renderer, SessionOptions, Sky, SkyImage,
    SkyPixels, SkyProjection,
};

fn renderer() -> Option<&'static Renderer> {
    static RENDERER: OnceLock<Renderer> = OnceLock::new();
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return None;
    }
    Some(RENDERER.get_or_init(|| {
        Renderer::new().unwrap_or_else(|err| panic!("WARP_GPU_TESTS=1 needs a GPU: {err}"))
    }))
}

/// A black hole of mass 1 seen from (0, −30, 0), looking `turn` radians
/// right of it, with `image` as its sky.
fn job(size: [u32; 2], fov_deg: f64, turn: f64, image: &SkyImage) -> GpuJob {
    job_in(
        Analytic::Schwarzschild { mass: 1.0 },
        size,
        fov_deg,
        turn,
        image,
    )
}

/// [`job`] in another spacetime.
fn job_in(metric: Analytic, size: [u32; 2], fov_deg: f64, turn: f64, image: &SkyImage) -> GpuJob {
    let job = Job::new(
        metric,
        Camera {
            position: [0.0, 0.0, -30.0, 0.0],
            forward: [turn.sin(), turn.cos(), 0.0],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: fov_deg,
            width: size[0],
            height: size[1],
        },
        Settings::default(),
        [7; 32],
    )
    .expect("valid job");
    let t = job.camera_tetrad();
    GpuJob {
        metric: *job.metric(),
        camera: CameraRays {
            position: t.position,
            u: t.u,
            forward: t.forward,
            right: t.right,
            up: t.up,
            tan_half_fov: t.tan_half_fov,
            aspect: t.aspect,
            width: size[0],
            height: size[1],
        },
        r_sky: job.settings().r_sky,
        sky: Sky::Image(image.clone()),
        desert: None,
        voyage: None,
        disk: None,
        lattice: None,
        destination: Default::default(),
        beacon: None,
        capture_delta: job.settings().capture_delta,
        length_unit: job.length_unit(),
        revision: job.revision(),
        settings: GpuSettings::default(),
    }
}

/// The image of `job` and each pixel's exit direction (`None` off the sky).
fn render(r: &Renderer, job: &GpuJob, batch: Option<u32>) -> (Vec<u8>, Vec<Option<[f64; 3]>>) {
    let mut directions = vec![None; job.pixel_count() as usize];
    let options = SessionOptions {
        read_back_rays: true,
        batch_size: batch,
        ..Default::default()
    };
    let frame = r
        .render(job, options, |batch| {
            for (i, ray) in batch.rays.iter().enumerate() {
                if ray.status & 0xff == TerminationClass::Sky.code() {
                    let k: [f64; 3] = std::array::from_fn(|j| f64::from(ray.k[j + 1]));
                    let n = (k[0] * k[0] + k[1] * k[1] + k[2] * k[2]).sqrt();
                    directions[batch.offset as usize + i] = Some(k.map(|c| c / n));
                }
            }
        })
        .expect("render");
    (frame.rgba, directions)
}

fn image(pixels: SkyPixels, projection: SkyProjection) -> SkyImage {
    let mut image = SkyImage::named("0".repeat(64), projection);
    image.pixels = Some(Arc::new(pixels));
    image
}

/// Where a panorama shows direction `d`: (0, 0) its top-left corner, (1, 1)
/// its bottom-right, the direction +y in the middle.
fn panorama_uv(d: [f64; 3]) -> [f64; 2] {
    // To the right of +y as seen from inside, with +z up, lies +x.
    [
        (0.5 + d[0].atan2(d[1]) / TAU).rem_euclid(1.0),
        d[2].clamp(-1.0, 1.0).acos() / PI,
    ]
}

/// A picture whose red grows to the right and whose green grows downwards.
fn ramps(width: u32, height: u32) -> SkyPixels {
    let level = |i: u32, n: u32| ((f64::from(i) + 0.5) / f64::from(n) * 255.0).round() as u8;
    let rgba = (0..height)
        .flat_map(|y| (0..width).flat_map(move |x| [level(x, width), level(y, height), 90, 255]))
        .collect();
    SkyPixels::new(width, height, rgba).unwrap()
}

/// Each sky pixel shows the picture at its ray's exit direction. Checked
/// where the direction changes slowly (elsewhere the pixel is a mean over a
/// patch) and away from the ramps' own edges.
#[test]
fn a_picture_lies_on_the_sky_the_right_way_round() {
    let Some(r) = renderer() else { return };
    let triangle = |t: f64| 1.0 - (t.rem_euclid(2.0) - 1.0).abs();
    // A 3:2 photo spans 180° of longitude and 120° of latitude.
    let photo_uv = |d: [f64; 3]| {
        let [u, v] = panorama_uv(d);
        [
            triangle((u - 0.5) * 2.0 + 0.5),
            triangle((v - 0.5) * 1.5 + 0.5),
        ]
    };
    type Uv<'a> = &'a dyn Fn([f64; 3]) -> [f64; 2];
    let one = Analytic::Schwarzschild { mass: 1.0 };
    let hole = |x: f64| ChargedHole {
        mass: 0.5,
        position: [x, 0.0, 0.0],
    };
    let two = Analytic::ChargedHoles(MajumdarPapapetrou::new(&[hole(-1.2), hole(1.2)]).unwrap());
    let panorama = || (SkyProjection::Panorama, ramps(1024, 512));
    let photo = || (SkyProjection::Mirrored, ramps(768, 512));
    let cases: [(Analytic, (SkyProjection, SkyPixels), Uv); 3] = [
        (one, panorama(), &panorama_uv),
        (one, photo(), &photo_uv),
        (two, panorama(), &panorama_uv),
    ];
    for (metric, (projection, pixels), uv) in cases {
        let (w, h) = (256usize, 256usize);
        let job = job_in(
            metric,
            [w as u32, h as u32],
            120.0,
            0.6,
            &image(pixels, projection),
        );
        let (rgba, directions) = render(r, &job, None);
        let (mut checked, mut black, mut worst) = (0, 0, 0.0f64);
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                let shown = &rgba[4 * i..4 * i + 4];
                assert_eq!(shown[3], 255, "every pixel is painted");
                let Some(d) = directions[i] else {
                    assert_eq!(shown[..3], [0, 0, 0], "the shadow stays black");
                    black += 1;
                    continue;
                };
                let slow = [i - 1, i + 1, i - w, i + w].iter().all(|&j| {
                    directions[j].is_some_and(|e| {
                        (0..3).map(|c| (e[c] - d[c]).powi(2)).sum::<f64>().sqrt() < 0.03
                    })
                });
                let at = uv(d);
                if !slow || at.iter().any(|&t| !(0.04..=0.96).contains(&t)) {
                    continue;
                }
                checked += 1;
                for c in 0..2 {
                    worst = worst.max((f64::from(shown[c]) - 255.0 * at[c]).abs());
                }
            }
        }
        eprintln!("{projection:?}: {checked} sky pixels, worst {worst:.2} levels, {black} black");
        assert!(checked > 20_000 && black > 50, "{checked} {black}");
        assert!(worst < 3.0, "{projection:?}: {worst} levels off");
    }
}

/// How the pixels are cut into batches, whose edges the picture pass meets
/// before the neighbouring rays have ended, does not change the image.
#[test]
fn batches_do_not_show_in_a_picture_sky() {
    let Some(r) = renderer() else { return };
    let job = job(
        [160, 90],
        60.0,
        0.0,
        &image(ramps(512, 256), SkyProjection::Panorama),
    );
    let (whole, _) = render(r, &job, None);
    for batch in [64, 1000, 160 * 7] {
        let (cut, _) = render(r, &job, Some(batch));
        assert!(whole == cut, "batches of {batch} pixels show");
    }
}

/// A revision with another picture, published over a finished image, repaints
/// the pixels it has traced and no others: the rows beside its first batch
/// keep the old picture, not the new one where the old rays went.
#[test]
fn a_new_picture_shows_only_where_its_own_rays_ended() {
    let Some(r) = renderer() else { return };
    let plain = |colour: [u8; 4]| {
        let pixels = SkyPixels::new(4, 2, colour.repeat(8)).unwrap();
        job([64, 36], 60.0, 0.0, &image(pixels, SkyProjection::Panorama))
    };
    let (red, mut blue) = (plain([255, 0, 0, 255]), plain([0, 0, 255, 255]));
    blue.revision = [8; 32];
    for policy in [EditPolicy::Finish, EditPolicy::Cancel] {
        let options = SessionOptions {
            batch_size: Some(64 * 4),
            ..Default::default()
        };
        let mut session = r.session(&red, options).unwrap();
        while !session.step().unwrap().done {}
        session.publish(&blue, policy).unwrap();
        // The first batch to end is four rows of sky.
        let new = loop {
            let progress = session.step().unwrap();
            let shown = session.read_frame().unwrap().rgba;
            let new = shown.chunks(4).filter(|p| p[2] == 255).count();
            if new > 0 || progress.done {
                break new;
            }
        };
        assert_eq!(new, 64 * 4, "{policy:?}");
    }
}

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

/// The desert panorama the site offers.
fn desert() -> SkyPixels {
    let dir = repo("site/public/demo/photo-sky");
    let scene = std::fs::read_to_string(dir.join("panorama.json")).unwrap();
    let asset = scene.split("\"asset\": \"").nth(1).unwrap()[..64].to_owned();
    let bytes = std::fs::read(dir.join(format!("assets/{asset}.jpg"))).unwrap();
    SkyPixels::decode(&bytes).unwrap()
}

fn linear(byte: u8) -> f64 {
    let v = f64::from(byte) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb(v: f64) -> f64 {
    255.0
        * if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
}

/// The image one ray per pixel gives when each takes the one texel it hits,
/// which is what sampling a photo without a level of detail does.
fn one_texel(picture: &SkyPixels, directions: &[Option<[f64; 3]>]) -> Vec<[f64; 3]> {
    let (w, h) = (picture.width(), picture.height());
    directions
        .iter()
        .map(|d| {
            d.map_or([0.0; 3], |d| {
                let [u, v] = panorama_uv(d);
                let x = ((u * f64::from(w)) as u32).min(w - 1);
                let y = ((v * f64::from(h)) as u32).min(h - 1);
                let at = 4 * (y * w + x) as usize;
                std::array::from_fn(|c| linear(picture.rgba()[at + c]))
            })
        })
        .collect()
}

/// Root mean square difference in sRGB levels over the pixels `of`.
fn rms(a: &[[f64; 3]], b: &[[f64; 3]], of: &[usize]) -> f64 {
    let sum: f64 = of
        .iter()
        .flat_map(|&i| (0..3).map(move |c| (srgb(a[i][c]) - srgb(b[i][c])).powi(2)))
        .sum();
    (sum / (3 * of.len()) as f64).sqrt()
}

/// The strip of sky along the edge of the shadow, 3° high, three ways: one
/// texel per ray, the renderer, and 64 rays per pixel, the closest to the
/// truth. The renderer's image must be much nearer to the truth than the
/// naive one, and when the camera turns by half a pixel it must change
/// about as little as the truth does: that is what "it does not shimmer"
/// means.
#[test]
fn the_picture_does_not_shimmer_at_the_edge_of_the_shadow() {
    const FINE: usize = 8;
    let Some(r) = renderer() else { return };
    let picture = desert();
    let sky = image(picture.clone(), SkyProjection::Panorama);
    let (w, h) = (300usize, 180usize);
    let fov = 3.0f64;
    let half_pixel = (fov / h as f64 / 2.0).to_radians();
    // The shadow's edge as a static observer at 30 M sees it.
    let edge = (27.0f64.sqrt() * (1.0 - 2.0 / 30.0f64).sqrt() / 30.0).asin();
    let turn = edge + 0.9f64.to_radians();
    let views = |turn: f64| {
        let (rgba, directions) = render(r, &job([w as u32, h as u32], fov, turn, &sky), None);
        let ours: Vec<[f64; 3]> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| std::array::from_fn(|c| linear(p[c])))
            .collect();
        let naive = one_texel(&picture, &directions);
        let fine = [w as u32 * FINE as u32, h as u32 * FINE as u32];
        let (_, rays) = render(r, &job(fine, fov, turn, &sky), None);
        let fine = one_texel(&picture, &rays);
        let truth: Vec<[f64; 3]> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let mut sum = [0.0; 3];
                for dy in 0..FINE {
                    for dx in 0..FINE {
                        let texel = fine[(y * FINE + dy) * w * FINE + x * FINE + dx];
                        (0..3).for_each(|c| sum[c] += texel[c]);
                    }
                }
                sum.map(|s| s / (FINE * FINE) as f64)
            })
            .collect();
        // Pixels whole on the sky, as the shadow's outline is one ray per
        // pixel in every way of sampling the sky.
        let whole: Vec<bool> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                (0..FINE * FINE)
                    .all(|j| rays[(y * FINE + j / FINE) * w * FINE + x * FINE + j % FINE].is_some())
                    && directions[i].is_some()
            })
            .collect();
        (naive, ours, truth, whole)
    };
    let (naive, ours, truth, whole) = views(turn);
    let (naive2, ours2, truth2, whole2) = views(turn + half_pixel);
    // Beside the shadow: within 40 pixels of it along the row.
    let near: Vec<usize> = (0..w * h)
        .filter(|&i| whole[i] && whole2[i])
        .filter(|&i| {
            let row = i / w * w;
            (row..i).rev().take(40).any(|j| truth[j] == [0.0; 3])
        })
        .collect();
    assert!(near.len() > 3000, "{} pixels beside the shadow", near.len());
    let error = [rms(&naive, &truth, &near), rms(&ours, &truth, &near)];
    let change = [
        rms(&naive, &naive2, &near),
        rms(&ours, &ours2, &near),
        rms(&truth, &truth2, &near),
    ];
    eprintln!(
        "{} pixels beside the shadow, RMS in 8-bit levels.\n\
         error against 64 rays a pixel: one texel {:.1}, the renderer {:.1}\n\
         change when the camera turns half a pixel: one texel {:.1}, the renderer {:.1}, 64 rays {:.1}",
        near.len(),
        error[0],
        error[1],
        change[0],
        change[1],
        change[2],
    );
    if std::env::var("WARP_SIM_UPDATE_DOCS").as_deref() == Ok("1") {
        figure(&[&naive, &ours, &truth], w, h);
    }
    assert!(error[1] < 0.5 * error[0], "error {error:?}");
    assert!(change[1] < 0.5 * change[0], "change {change:?}");
    assert!(change[1] < 1.5 * change[2] + 1.0, "change {change:?}");
}

/// Writes the panels side by side, every pixel 3 × 3, white lines between.
fn figure(panels: &[&Vec<[f64; 3]>], w: usize, h: usize) {
    const ZOOM: usize = 3;
    const GAP: usize = 6;
    // The left 150 columns, where the edge is.
    let shown = w / 2;
    let width = panels.len() * shown * ZOOM + (panels.len() - 1) * GAP;
    let mut rgb = vec![255u8; 3 * width * h * ZOOM];
    for (p, panel) in panels.iter().enumerate() {
        let left = p * (shown * ZOOM + GAP);
        for y in 0..h * ZOOM {
            for x in 0..shown * ZOOM {
                let texel = panel[y / ZOOM * w + x / ZOOM];
                for (c, v) in texel.iter().enumerate() {
                    rgb[3 * (y * width + left + x) + c] = srgb(*v).round() as u8;
                }
            }
        }
    }
    let path = repo("docs/photo-sky/ring.png");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, width as u32, (h * ZOOM) as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&rgb).unwrap();
}
