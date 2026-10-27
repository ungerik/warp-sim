//! Where Showcase Demo 6's GPU time goes (`docs/performance.md`): the S4
//! scene traced on the local GPU in six views, as the live canvas traces
//! them (`web::live_jobs`, one anti-aliasing sample), each timed as the
//! fastest of several renders, with its rays' mean steps and right-hand-side
//! evaluations from the diagnostics texture.
//!
//! ```sh
//! cargo run --release -p web --example s4_profile                    # previews
//! cargo run --release -p web --example s4_profile -- --full          # and the full image
//! cargo run --release -p web --example s4_profile -- --save DIR      # keep the frames
//! cargo run --release -p web --example s4_profile -- --compare DIR   # pixels against them
//! cargo run --release -p web --example s4_profile -- --figures docs/performance
//! ```
//!
//! `--save` before a change and `--compare` after it tell an optimisation
//! that keeps every pixel from one that does not; `--budget N` traces with
//! another right-hand-side budget per dispatch, `--runs N` takes the fastest
//! of N (the GPU is shared with the desktop: the spread is a few per cent).

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    profile::main();
}

#[cfg(not(target_arch = "wasm32"))]
mod profile {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use render::environment::AssetBytes;
    use render::{GpuJob, Renderer, SessionOptions};
    use serde_json::{Value, json};
    use web::{Grounds, live_jobs};

    const DEMO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../site/public/demo/s4");

    /// The preview size the profile times: `web::PREVIEW_PIXELS`, 421×237.
    const PREVIEW_PIXELS: u64 = 100_000;

    /// The doc's figures: 640×360.
    const FIGURE_PIXELS: u64 = 640 * 360;

    struct Options {
        runs: usize,
        full: bool,
        budget: Option<u32>,
        save: Option<PathBuf>,
        compare: Option<PathBuf>,
        figures: Option<PathBuf>,
    }

    fn options() -> Options {
        let mut o = Options {
            runs: 5,
            full: false,
            budget: None,
            save: None,
            compare: None,
            figures: None,
        };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));
            match arg.as_str() {
                "--runs" => o.runs = value().parse().expect("--runs N"),
                "--full" => o.full = true,
                "--budget" => o.budget = Some(value().parse().expect("--budget N")),
                "--save" => o.save = Some(value().into()),
                "--compare" => o.compare = Some(value().into()),
                "--figures" => o.figures = Some(value().into()),
                other => panic!("unknown option {other} (see the example's header)"),
            }
        }
        o
    }

    fn scene(edit: impl FnOnce(&mut Value)) -> String {
        let text =
            std::fs::read_to_string(format!("{DEMO}/papoose.json")).expect("the S4 scene file");
        let mut value: Value = serde_json::from_str(&text).expect("JSON");
        edit(&mut value);
        value.to_string()
    }

    fn assets() -> AssetBytes {
        std::fs::read_dir(format!("{DEMO}/assets"))
            .expect("the S4 height assets")
            .map(|entry| entry.expect("an asset").path())
            .filter(|path| path.extension().is_some_and(|e| e == "png"))
            .map(|path| {
                let name = path
                    .file_stem()
                    .expect("a name")
                    .to_string_lossy()
                    .into_owned();
                (name, std::fs::read(&path).expect("readable"))
            })
            .collect()
    }

    /// The camera at (x, y) on the ground, eye 1.7 m up, looking along
    /// `heading_deg` (clockwise from north) and `pitch_deg` up, as the
    /// page's walking camera does.
    fn walking(
        grounds: &Grounds,
        v: &mut Value,
        (x, y): (f64, f64),
        heading_deg: f64,
        pitch_deg: f64,
        fov_deg: f64,
    ) {
        let z = grounds.terrain().expect("a desert").height(x, y) + 1.7;
        let (h, p) = (heading_deg.to_radians(), pitch_deg.to_radians());
        let look = [x + h.sin() * p.cos(), y + h.cos() * p.cos(), z + p.sin()];
        v["camera"]["position"] = json!([x, y, z]);
        v["camera"]["look_at"] = json!(look);
        v["camera"]["vertical_fov_deg"] = json!(fov_deg);
    }

    fn without_bubble(v: &mut Value) {
        v["entities"]
            .as_array_mut()
            .expect("entities")
            .retain(|e| e["kind"] != "warp_bubble");
    }

    /// The six views: the scene file's (the "Time distortion" bubble), it
    /// without the bubble and with the "Hover" preset's, the page's
    /// "Outside the hangar" preset with and without the bubble, and "Under
    /// the craft".
    fn views(grounds: &Grounds) -> Vec<(&'static str, String)> {
        vec![
            ("start (time distortion)", scene(|_| {})),
            ("start, no bubble", scene(without_bubble)),
            (
                "start, hover bubble",
                scene(|v| {
                    for e in v["entities"].as_array_mut().expect("entities") {
                        if e["kind"] == "warp_bubble" {
                            e["wall"] = json!(1.5);
                            e["speed"] = json!(0.6);
                            e["clock_rate"] = json!(0.7);
                        }
                    }
                }),
            ),
            (
                "yard, looking west",
                scene(|v| walking(grounds, v, (46.0, 2.0), 268.0, 3.0, 60.0)),
            ),
            (
                "yard, no bubble",
                scene(|v| {
                    walking(grounds, v, (46.0, 2.0), 268.0, 3.0, 60.0);
                    without_bubble(v);
                }),
            ),
            (
                "under the craft",
                scene(|v| walking(grounds, v, (1.5, -2.5), 20.0, 70.0, 90.0)),
            ),
        ]
    }

    /// The view's job at about `pixels` pixels (the full image when it
    /// holds them all), one sample.
    fn job(json: &str, grounds: &Grounds, pixels: Option<u64>) -> GpuJob {
        let jobs = live_jobs(json, pixels, grounds).expect("a scene the live canvas renders");
        let mut job = match pixels {
            Some(_) => jobs.preview.expect("a preview"),
            None => jobs.full,
        };
        job.desert.as_mut().expect("a desert").samples = 1;
        job
    }

    fn fastest(r: &Renderer, job: &GpuJob, options: &SessionOptions, runs: usize) -> Duration {
        let once = || {
            let start = Instant::now();
            r.render(job, options.clone(), |_| {}).expect("GPU render");
            start.elapsed()
        };
        once();
        (0..runs).map(|_| once()).min().expect("at least one run")
    }

    fn ms(d: Duration) -> f64 {
        d.as_secs_f64() * 1e3
    }

    /// Pixels whose colour differs from the frame saved at `path`, and the
    /// largest difference in a channel.
    fn differences(path: &Path, rgba: &[u8]) -> String {
        let Ok(saved) = std::fs::read(path) else {
            return format!("no frame at {}", path.display());
        };
        let pixels = saved
            .chunks(4)
            .zip(rgba.chunks(4))
            .filter(|(a, b)| a != b)
            .count();
        let most = saved
            .iter()
            .zip(rgba)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap_or(0);
        format!("{pixels} px differ (at most {most}/255)")
    }

    pub fn main() {
        let o = options();
        let started = Instant::now();
        let mut grounds = Grounds::new(assets());
        let first = live_jobs(&scene(|_| {}), None, &grounds).expect("the S4 scene");
        let built = started.elapsed();
        grounds.commit(&first);
        let started = Instant::now();
        let r = Renderer::new().expect("a GPU");
        let device = started.elapsed();
        println!(
            "terrain built in {:.1} ms, renderer in {:.1} ms; {}",
            ms(built),
            ms(device),
            r.adapter().name
        );

        let mut session = SessionOptions {
            read_diagnostics: false,
            ..Default::default()
        };
        if let Some(budget) = o.budget {
            session.rhs_budget = budget;
        }
        let diagnosed = SessionOptions {
            read_diagnostics: true,
            ..session.clone()
        };
        for dir in [&o.save, &o.figures].into_iter().flatten() {
            std::fs::create_dir_all(dir).expect("an output folder");
        }
        let (mut previews, mut fulls) = (Duration::ZERO, Duration::ZERO);
        for (k, (name, json)) in views(&grounds).iter().enumerate() {
            let preview = job(json, &grounds, Some(PREVIEW_PIXELS));
            let frame = r
                .render(&preview, diagnosed.clone(), |_| {})
                .expect("GPU render");
            let n = frame.diagnostics.len() as f64;
            let steps = frame
                .diagnostics
                .iter()
                .map(|d| f64::from(d[1]))
                .sum::<f64>()
                / n;
            let rhs = frame
                .diagnostics
                .iter()
                .map(|d| f64::from(d[2]))
                .sum::<f64>()
                / n;
            let most = frame.diagnostics.iter().map(|d| d[2]).max().unwrap_or(0);
            let tp = fastest(&r, &preview, &session, o.runs);
            previews += tp;
            let mut line = format!(
                "{name:24} preview {}×{} {:6.2} ms | steps {steps:5.1}, rhs {rhs:6.1} (most {most:5})",
                preview.camera.width,
                preview.camera.height,
                ms(tp)
            );
            let mut frames = vec![("preview", frame.rgba)];
            if o.full {
                let full = job(json, &grounds, None);
                let tf = fastest(&r, &full, &session, o.runs.min(3));
                fulls += tf;
                line += &format!(
                    " | full {}×{} {:7.2} ms",
                    full.camera.width,
                    full.camera.height,
                    ms(tf)
                );
                frames.push((
                    "full",
                    r.render(&full, session.clone(), |_| {})
                        .expect("GPU render")
                        .rgba,
                ));
            }
            println!("{line}");
            for (tier, rgba) in &frames {
                let file = format!("view{k}-{tier}.rgba");
                if let Some(dir) = &o.save {
                    std::fs::write(dir.join(&file), rgba).expect("writable");
                }
                if let Some(dir) = &o.compare {
                    println!("  {tier}: {}", differences(&dir.join(&file), rgba));
                }
            }
        }
        println!(
            "total: previews {:.2} ms{}",
            ms(previews),
            if o.full {
                format!(", full images {:.2} ms", ms(fulls))
            } else {
                String::new()
            }
        );
        if let Some(dir) = &o.figures {
            figures(&r, &grounds, &diagnosed, dir);
        }
    }

    /// Lowest and highest right-hand-side evaluations a ray of the figures'
    /// heatmaps shows, black to pale yellow on a logarithmic scale.
    const HEAT_RANGE: (f64, f64) = (10.0, 3000.0);

    /// The doc's figures at 640×360: the scene file's view, and the
    /// heatmaps of the right-hand-side evaluations its rays took with and
    /// without its bubble.
    fn figures(r: &Renderer, grounds: &Grounds, options: &SessionOptions, dir: &Path) {
        let all = views(grounds);
        for (k, file) in [(0, "s4-start"), (1, "s4-start-no-bubble")] {
            let job = job(&all[k].1, grounds, Some(FIGURE_PIXELS));
            let frame = r.render(&job, options.clone(), |_| {}).expect("GPU render");
            let (w, h) = (frame.width, frame.height);
            let (lo, hi) = (HEAT_RANGE.0.ln(), HEAT_RANGE.1.ln());
            let heat: Vec<u8> = frame
                .diagnostics
                .iter()
                .flat_map(|d| {
                    let t = ((f64::from(d[2].max(1)).ln() - lo) / (hi - lo)).clamp(0.0, 1.0);
                    let [r, g, b] = inferno(t);
                    [r, g, b, 255]
                })
                .collect();
            if k == 0 {
                write_png(&dir.join(format!("{file}.png")), w, h, &frame.rgba);
            }
            write_png(&dir.join(format!("{file}-rhs.png")), w, h, &heat);
            println!("wrote {}/{file}-rhs.png ({w}×{h})", dir.display());
        }
    }

    /// Matt Zucker's polynomial fit of matplotlib's inferno colour map
    /// (CC0, <https://www.shadertoy.com/view/WlfXRN>), t in [0, 1].
    fn inferno(t: f64) -> [u8; 3] {
        const C: [[f64; 3]; 7] = [
            [
                0.000_218_940_369_119_226_5,
                0.001_651_004_631_001_012,
                -0.019_480_898_437_091_84,
            ],
            [
                0.106_513_419_485_611_6,
                0.563_956_436_788_409_1,
                3.932_712_388_889_277,
            ],
            [
                11.602_493_082_471_87,
                -3.972_853_965_665_698,
                -15.942_394_106_291_4,
            ],
            [
                -41.703_996_131_394_59,
                17.436_398_882_053_13,
                44.354_145_198_728_13,
            ],
            [
                77.162_935_699_427,
                -33.402_358_942_100_92,
                -81.807_309_257_389_93,
            ],
            [
                -71.319_428_244_992_14,
                32.626_064_263_977_23,
                73.209_519_858_032_02,
            ],
            [
                25.131_126_224_773_41,
                -12.242_668_952_385_67,
                -23.070_325_002_871_72,
            ],
        ];
        std::array::from_fn(|c| {
            let v = C.iter().rev().fold(0.0, |acc, row| acc * t + row[c]);
            (v.clamp(0.0, 1.0) * 255.0).round() as u8
        })
    }

    fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
        let file = std::fs::File::create(path).expect("writable");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut w| w.write_image_data(rgba))
            .expect("a PNG");
    }
}
