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
//! cargo run --release -p web --example s4_profile -- --scene FILE    # another scene's view
//! ```
//!
//! `--save` before a change and `--compare` after it tell an optimisation
//! that keeps every pixel from one that does not; `--budget N` traces with
//! another right-hand-side budget per dispatch of the full image's batch (a
//! preview is traced as the live canvas traces it: with that batch as its
//! budget's reference, it spends as many times more per ray as it has fewer
//! rays, up to 8 times, `SessionOptions::budget_batch`), `--budget-scale N`
//! caps that at N times (1: every dispatch at the budget, as before the
//! scaling), `--runs N` takes the fastest
//! of N previews and of at most three full images (the GPU is shared with
//! the desktop: the spread is a few per cent). `--scene FILE` (repeatable)
//! profiles the views of other scene files after the six: the six are all
//! Papoose's, so the Arizona site's for a change to the ground or the
//! plants (a desert's height assets are the S4 page's or none), a black
//! hole's for one to the integrator or the dispatches.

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

    use diff::heatmap::{LogRamp, ramp};
    use render::environment::AssetBytes;
    use render::{DEFAULT_MAX_BATCH, GpuJob, Renderer, SessionOptions};
    use serde_json::{Value, json};
    use web::{Grounds, PREVIEW_PIXELS, live_jobs};

    const DEMO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../site/public/demo/s4");

    /// The most renders a full image is timed over, whatever `--runs` says:
    /// each takes a few hundred milliseconds.
    const FULL_RUNS: usize = 3;

    /// The doc's figures: 640×360.
    const FIGURE_PIXELS: u64 = 640 * 360;

    struct Options {
        runs: usize,
        full: bool,
        budget: Option<u32>,
        budget_scale: Option<u32>,
        save: Option<PathBuf>,
        compare: Option<PathBuf>,
        figures: Option<PathBuf>,
        scenes: Vec<PathBuf>,
    }

    fn options() -> Options {
        let mut o = Options {
            runs: 5,
            full: false,
            budget: None,
            budget_scale: None,
            save: None,
            compare: None,
            figures: None,
            scenes: Vec::new(),
        };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));
            match arg.as_str() {
                "--runs" => o.runs = value().parse().expect("--runs N"),
                "--full" => o.full = true,
                "--budget" => o.budget = Some(value().parse().expect("--budget N")),
                "--budget-scale" => {
                    o.budget_scale = Some(value().parse().expect("--budget-scale N"));
                }
                "--save" => o.save = Some(value().into()),
                "--compare" => o.compare = Some(value().into()),
                "--figures" => o.figures = Some(value().into()),
                "--scene" => o.scenes.push(value().into()),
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
    fn views(grounds: &Grounds) -> Vec<(String, String)> {
        vec![
            ("start (time distortion)".into(), scene(|_| {})),
            ("start, no bubble".into(), scene(without_bubble)),
            (
                "start, hover bubble".into(),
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
                "yard, looking west".into(),
                scene(|v| walking(grounds, v, (46.0, 2.0), 268.0, 3.0, 60.0)),
            ),
            (
                "yard, no bubble".into(),
                scene(|v| {
                    walking(grounds, v, (46.0, 2.0), 268.0, 3.0, 60.0);
                    without_bubble(v);
                }),
            ),
            (
                "under the craft".into(),
                scene(|v| walking(grounds, v, (1.5, -2.5), 20.0, 70.0, 90.0)),
            ),
        ]
    }

    /// The view of the scene file at `path`, named after the file.
    fn scene_file(path: &Path) -> (String, String) {
        let name = path.file_stem().expect("a scene file").to_string_lossy();
        let json = std::fs::read_to_string(path).expect("a readable scene file");
        (name.into_owned(), json)
    }

    /// The view's job at about `pixels` pixels (the full image when it
    /// holds them all), one sample. Its terrain stays built for the view's
    /// next job, as on the page.
    fn job(json: &str, grounds: &mut Grounds, pixels: Option<u64>) -> GpuJob {
        let jobs = live_jobs(json, pixels, grounds).expect("a scene the live canvas renders");
        grounds.commit(&jobs);
        let mut job = match pixels {
            Some(_) => jobs.preview.expect("a preview"),
            None => jobs.full,
        };
        if let Some(desert) = job.desert.as_mut() {
            desert.samples = 1;
        }
        if let Some(voyage) = job.voyage.as_mut() {
            voyage.samples = 1;
        }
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
    /// largest difference in a channel; a frame of another size differs
    /// whole.
    fn differences(path: &Path, rgba: &[u8]) -> String {
        let Ok(saved) = std::fs::read(path) else {
            return format!("no frame at {}", path.display());
        };
        if saved.len() != rgba.len() {
            return format!(
                "another size: {} saved bytes against {} now",
                saved.len(),
                rgba.len()
            );
        }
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
        if let Some(scale) = o.budget_scale {
            session.max_budget_scale = scale;
        }
        let diagnosed = SessionOptions {
            read_diagnostics: true,
            ..session.clone()
        };
        for dir in [&o.save, &o.figures].into_iter().flatten() {
            std::fs::create_dir_all(dir).expect("an output folder");
        }
        let (mut previews, mut fulls) = (Duration::ZERO, Duration::ZERO);
        let mut all = views(&grounds);
        all.extend(o.scenes.iter().map(|path| scene_file(path)));
        for (k, (name, json)) in all.iter().enumerate() {
            let preview = job(json, &mut grounds, Some(PREVIEW_PIXELS));
            let full = job(json, &mut grounds, None);
            // As render::LiveRender traces a preview: its budget is for the
            // batch of the image it previews.
            let image_batch = render::preview_budget_batch(
                (full.camera.width * full.camera.height).min(DEFAULT_MAX_BATCH),
            );
            let previewing = |options: &SessionOptions| SessionOptions {
                budget_batch: Some(image_batch),
                ..options.clone()
            };
            let frame = r
                .render(&preview, previewing(&diagnosed), |_| {})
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
            let tp = fastest(&r, &preview, &previewing(&session), o.runs);
            previews += tp;
            let mut line = format!(
                "{name:24} preview {}×{} {:6.2} ms | steps {steps:5.1}, rhs {rhs:6.1} (most {most:5})",
                preview.camera.width,
                preview.camera.height,
                ms(tp)
            );
            let mut frames = vec![("preview", frame.rgba)];
            if o.full {
                let tf = fastest(&r, &full, &session, o.runs.min(FULL_RUNS));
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
            figures(&r, &mut grounds, &all, &diagnosed, dir);
        }
    }

    /// The figures' heatmaps: right-hand-side evaluations on the validation
    /// page's logarithmic viridis ramp, 10 and below to 3000 and above.
    const HEAT: LogRamp = LogRamp {
        floor: 10.0,
        ceiling: 3000.0,
    };

    /// The doc's figures at 640×360: the scene file's view, and the
    /// heatmaps of the right-hand-side evaluations its rays took with and
    /// without its bubble.
    /// `views` are main's: a scene file's job made after them moves the
    /// walker onto its ground.
    fn figures(
        r: &Renderer,
        grounds: &mut Grounds,
        views: &[(String, String)],
        options: &SessionOptions,
        dir: &Path,
    ) {
        for (k, file) in [(0, "s4-start"), (1, "s4-start-no-bubble")] {
            let job = job(&views[k].1, grounds, Some(FIGURE_PIXELS));
            let frame = r.render(&job, options.clone(), |_| {}).expect("GPU render");
            let (w, h) = (frame.width, frame.height);
            let heat: Vec<u8> = frame
                .diagnostics
                .iter()
                .flat_map(|d| {
                    let [r, g, b] = ramp(HEAT.position(f64::from(d[2])));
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
