//! `warp-sim render`: scene file in, PNG still and probe-ray dump out.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Args;
use geodesic::TerminationClass;
use render::RenderError;
use scene::RevisionId;

use crate::adapter::{self, AdapterStatus, GpuColumn};
use crate::agent_cmd::SceneOverrides;
use crate::checkpoint::{self, CheckpointStore};
use crate::error::CliError;
use crate::files;
use crate::job::{self, JobInputs};
use crate::output::{self, DumpHeader};
use crate::pipeline::{self, Event, Options, PipelineError, Plan, TileSource};
use crate::report::{Reporter, shown};

#[derive(Args, Clone, Debug)]
pub struct RenderArgs {
    /// Scene file (JSON, schema_version 1).
    pub scene: PathBuf,
    /// Output PNG [default: <scene-stem>.png in the current directory].
    #[arg(short = 'o', long = "output", value_name = "PNG")]
    pub output: Option<PathBuf>,
    /// Probe-ray dump [default: <output-stem>.probes.json next to the PNG].
    #[arg(long, value_name = "JSON")]
    pub probes: Option<PathBuf>,
    /// Tile edge in pixels; each tile renders on one thread and is one
    /// checkpoint file.
    #[arg(long, value_name = "PIXELS", default_value_t = DEFAULT_TILE_SIZE,
          value_parser = clap::value_parser!(u32).range(MIN_TILE_SIZE as i64..=scene::MAX_IMAGE_SIDE as i64))]
    pub tile_size: u32,
    /// Checkpoint directory for finished tiles [default: <output>.tiles].
    /// Each render keeps its tiles in its own subdirectory and deletes them
    /// after it succeeds. Put it where only you can rename entries, not
    /// under a shared, writable parent.
    #[arg(long, value_name = "DIR")]
    pub checkpoint_dir: Option<PathBuf>,
    /// Worker threads [default: one per CPU].
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=4096))]
    pub threads: Option<u32>,
    /// Ignore (and overwrite) existing checkpointed tiles.
    #[arg(long)]
    pub no_resume: bool,
    /// Do not look for a GPU adapter. With an adapter, the GPU column (the
    /// f32 renderer) renders first and is written after the oracle outputs,
    /// as <stem>.gpu.png and <stem>.gpu.probes.json; a run without one
    /// removes the GPU column an earlier run left there (other files with
    /// those names are kept). Software adapters need WARP_SIM_SOFTWARE_GPU=1.
    #[arg(long, conflicts_with = "gpu_only")]
    pub oracle_only: bool,
    /// Render only the fast GPU f32 column (skip the CPU f64 oracle) and write
    /// the PNG directly to `-o`. Ideal for rapid iterative exploration.
    #[arg(long, conflicts_with = "oracle_only")]
    pub gpu_only: bool,
    /// Override anti-aliasing sample count on desert/voyage/telescope GPU
    /// scenes (1 for fast previews, 16 for final stills).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=64))]
    pub samples: Option<u32>,
    /// Also measure the flat-space baseline (warp entities stripped) to report
    /// `hull_visible_fraction_vs_flat` in JSON diagnostics.
    #[arg(long)]
    pub compare_flat: bool,
    /// Emit a structured JSON render & optical-diagnostics report on stdout.
    #[arg(long)]
    pub json: bool,
    #[command(flatten)]
    pub overrides: SceneOverrides,
}

const DEFAULT_TILE_SIZE: u32 = 32;
/// The largest image the GPU column renders, 64 Mpx (8192×8192): about
/// 0.6 GiB of image texture and staging on the GPU and 0.25 GiB of colours
/// in host memory; larger stills are rendered by the oracle only.
pub use server::MAX_GPU_COLUMN_PIXELS;
/// Every tile is its own checkpoint file: below 8 pixels the file system,
/// not the oracle, sets the pace (about 6× slower at 2, and millions of files
/// for a full-HD still at 1).
const MIN_TILE_SIZE: u32 = 8;

/// What the environment contributes: test hooks and the build identity.
#[derive(Clone, Debug)]
pub struct Env {
    /// `WARP_SIM_NO_ADAPTER=1`: behave as if there were no GPU adapter.
    pub no_adapter: bool,
    /// `WARP_SIM_SOFTWARE_GPU=1`: render the GPU column on a software
    /// adapter too.
    pub software_gpu: bool,
    /// `WARP_SIM_TEST_ABORT_AFTER_TILES=N`: exit 1 after N checkpointed
    /// tiles (simulates a kill).
    pub abort_after: Option<usize>,
    /// See `job::build_identity`.
    pub build: [u8; 32],
}

impl Env {
    pub fn from_process() -> Result<Self, CliError> {
        let no_adapter = std::env::var_os("WARP_SIM_NO_ADAPTER").is_some_and(|v| v == "1");
        let software_gpu = std::env::var_os(adapter::SOFTWARE_GPU_VAR).is_some_and(|v| v == "1");
        let abort_after = match std::env::var("WARP_SIM_TEST_ABORT_AFTER_TILES") {
            Ok(value) if !value.is_empty() => Some(value.parse().map_err(|_| {
                CliError::Usage(format!(
                    "WARP_SIM_TEST_ABORT_AFTER_TILES must be a tile count, got {value:?}"
                ))
            })?),
            _ => None,
        };
        Ok(Self {
            no_adapter,
            software_gpu,
            abort_after,
            build: job::build_identity(),
        })
    }
}

/// Output locations after applying the defaults.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    pub png: PathBuf,
    pub probes: PathBuf,
    /// The GPU column's still and probe dump, `<png-stem>.gpu.png` and
    /// `<png-stem>.gpu.probes.json` next to the PNG.
    pub gpu_png: PathBuf,
    pub gpu_probes: PathBuf,
    pub checkpoint_dir: PathBuf,
    /// The PNG's output lock file (`files::lock_path`), deleted after the
    /// render.
    pub lock: PathBuf,
}

impl Paths {
    /// The PNG's file name, which its GPU column records as the file it
    /// belongs beside.
    pub(crate) fn beside(&self) -> String {
        self.png
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    }

    pub fn resolve(args: &RenderArgs) -> Result<Self, CliError> {
        let png = args.output.clone().unwrap_or_else(|| {
            let stem = args.scene.file_stem().unwrap_or("render".as_ref());
            let mut name = stem.to_owned();
            name.push(".png");
            PathBuf::from(name)
        });
        let sibling = |suffix: &str| {
            let mut name = png.file_stem().unwrap_or("render".as_ref()).to_owned();
            name.push(suffix);
            png.with_file_name(name)
        };
        let probes = args
            .probes
            .clone()
            .unwrap_or_else(|| sibling(".probes.json"));
        let gpu_png = sibling(".gpu.png");
        let gpu_probes = sibling(".gpu.probes.json");
        let checkpoint_dir = args.checkpoint_dir.clone().unwrap_or_else(|| {
            let mut dir = OsString::from(png.as_os_str());
            dir.push(".tiles");
            PathBuf::from(dir)
        });
        // Every output is written only after its render (by renaming a
        // temporary file over it), so a path that can never hold a regular
        // file is refused before any work.
        for (option, path) in [
            ("-o", &png),
            ("--probes", &probes),
            ("the GPU PNG", &gpu_png),
            ("the GPU probe dump", &gpu_probes),
        ] {
            // The last segment as typed: `Path` drops a trailing `.` or
            // separator, which still makes the path name a directory.
            let raw = path.as_os_str().to_string_lossy();
            let last = raw.rsplit(std::path::is_separator).next().unwrap_or("");
            if matches!(last, "" | "." | "..") || path.is_dir() {
                return Err(CliError::Usage(format!(
                    "{option} {} must name a file, not a directory",
                    shown(path)
                )));
            }
            if fs::metadata(path).is_ok_and(|meta| !meta.is_file()) {
                return Err(CliError::Usage(format!(
                    "{option} {} exists and is not a regular file",
                    shown(path)
                )));
            }
        }
        let lock = files::lock_path(&png).map_err(|err| CliError::Usage(err.to_string()))?;
        let paths = Self {
            png,
            probes,
            gpu_png,
            gpu_probes,
            checkpoint_dir,
            lock,
        };
        paths.ensure_distinct(&args.scene, "")?;
        Ok(paths)
    }

    /// Refuses two of the scene, the PNG, the probe dump, the GPU column's
    /// PNG and probe dump, the checkpoint directory and the lock file that
    /// name the same file, however the
    /// paths are spelled; `note` ends the message. Neither path needs to
    /// exist yet (outputs are created after the first check): each is
    /// resolved component by component, and the part below its deepest
    /// existing directory is compared lexically and case-folded, because the
    /// default file systems of macOS and Windows ignore case. Two new names
    /// differing only in case therefore count as the same file even where
    /// the file system would keep them apart.
    fn ensure_distinct(&self, scene: &Path, note: &str) -> Result<(), CliError> {
        let named = [
            ("the scene", scene),
            ("the PNG", &self.png),
            ("the probe dump", &self.probes),
            ("the GPU PNG", &self.gpu_png),
            ("the GPU probe dump", &self.gpu_probes),
            ("the checkpoint directory", &self.checkpoint_dir),
            ("the PNG's lock file", &self.lock),
        ];
        let keys = named.map(|(_, path)| FileKey::of(path));
        for (i, (a_name, a)) in named.iter().enumerate() {
            for (j, (b_name, b)) in named.iter().enumerate().skip(i + 1) {
                let same = match (&keys[i], &keys[j]) {
                    (Some(a), Some(b)) => a == b,
                    _ => std::path::absolute(a).ok() == std::path::absolute(b).ok(),
                };
                if same {
                    return Err(CliError::Usage(format!(
                        "{a_name} and {b_name} would both be {}{note}",
                        shown(b)
                    )));
                }
            }
        }
        Ok(())
    }
}

/// A path's deepest existing file or directory and the components below it
/// still to be created, case-folded (none for an existing path).
#[derive(Debug, PartialEq, Eq)]
struct FileKey(Node, Vec<String>);

/// A file system object: device and inode on unix, the case-folded
/// canonical path elsewhere.
#[cfg(unix)]
type Node = (u64, u64);
#[cfg(not(unix))]
type Node = String;

#[cfg(unix)]
fn node(canonical: &Path) -> Option<Node> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::metadata(canonical).ok()?;
    Some((meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
fn node(canonical: &Path) -> Option<Node> {
    Some(canonical.to_string_lossy().to_lowercase())
}

impl FileKey {
    fn of(path: &Path) -> Option<Self> {
        use std::path::Component;
        let mut existing = PathBuf::new();
        let mut rest: Vec<String> = Vec::new();
        for component in std::path::absolute(path).ok()?.components() {
            match component {
                Component::Prefix(_) | Component::RootDir => existing.push(component),
                Component::CurDir => {}
                // `existing` is canonical, so its parent is the real one; the
                // components below it do not exist and cannot be symlinks.
                Component::ParentDir => {
                    if rest.pop().is_none() {
                        existing.pop();
                    }
                }
                Component::Normal(name) => {
                    match rest
                        .is_empty()
                        .then(|| fs::canonicalize(existing.join(name)).ok())
                        .flatten()
                    {
                        Some(canonical) => existing = canonical,
                        None => rest.push(name.to_string_lossy().to_lowercase()),
                    }
                }
            }
        }
        Some(Self(node(&existing)?, rest))
    }
}

/// Runs the command with the oracle and the real GPU.
pub fn run(args: &RenderArgs, env: &Env, reporter: &Reporter) -> Result<(), CliError> {
    execute(
        args,
        env,
        reporter,
        job::oracle_job,
        adapter::open_without_panicking,
    )
}

/// The command with the tile source and the GPU injected.
pub fn execute<S: TileSource, G: GpuColumn>(
    args: &RenderArgs,
    env: &Env,
    reporter: &Reporter,
    build: impl FnOnce(&JobInputs, RevisionId) -> Result<S, Vec<scene::Issue>>,
    open_gpu: impl FnOnce() -> Result<G, RenderError>,
) -> Result<(), CliError> {
    let paths = Paths::resolve(args)?;
    let job::Loaded {
        revision,
        inputs,
        source,
    } = job::load(&args.scene, build)?;
    let scene_name = file_name(&args.scene);
    let (width, height) = (inputs.camera.width, inputs.camera.height);

    reporter.line(format_args!(
        "scene {}, revision {revision}, {width}x{height} pixels",
        scene::Escaped(&scene_name),
    ));
    if inputs.desert.is_some() {
        // An environment shares its scene with warp bubbles or nothing.
        let spacetime = match inputs.metric {
            metric::Analytic::FlatSlice(_) => "the warp bubbles' spacetime",
            _ => "flat space",
        };
        reporter.line(format_args!(
            "environment: the ground, the hull and the sky, painted by the GPU column only; the oracle traces {spacetime} to its validation sky, the numbered grid"
        ));
    } else if inputs.sky == render::Sky::Captor {
        reporter.line(
            "sky: captor (stars, and each shadow in the colour of the hole that swallowed the light), painted by the GPU column only; the oracle paints its validation sky, the numbered grid",
        );
    } else if inputs.sky == render::Sky::Stars {
        reporter.line(
            "sky: stars, painted by the GPU column only; the oracle paints its validation sky, the numbered grid",
        );
        if matches!(inputs.metric, metric::Analytic::Wormhole(_)) {
            use render::Destination;
            let far = match inputs.destination {
                Destination::Nebula => "a nebula and a spiral galaxy",
                Destination::DeepSky => "stars and two small nebulae",
                Destination::GasGiant => "a gas giant with a ring and a moon",
                Destination::BlackHole => {
                    "a black hole with its disk before stars and two small nebulae"
                }
            };
            reporter.line(format_args!(
                "wormhole: the skies on its two sides (two planets and the Milky Way; {far}) are painted, not observed; the rays that bend them are the oracle's too"
            ));
            if inputs.destination == Destination::BlackHole {
                reporter.line(
                    "destination: the black hole and its accretion disk (shifted by the Doppler effect and gravity) are the GPU column's only: beyond the mouth's surroundings it traces the rays on through the hole's Kerr metric; the oracle traces the wormhole alone",
                );
            }
        }
    } else if inputs.sky.image().is_some() {
        reporter.line(
            "sky: a picture, painted by the GPU column only; the oracle paints its validation sky, the numbered grid",
        );
    }
    if inputs.beacon.is_some() {
        reporter.line(
            "beacon: painted by the GPU column only, along rays the oracle traces too; its brightness is compressed (g^1.1 instead of g^4) and its colour stops at that of 1700 K, its place, delay and rhythm are the metric's",
        );
    }
    if let Some(disk) = &inputs.disk {
        let look = if disk.telescope.is_some() {
            "transparent radio-bright gas seen through a telescope's blur, in false colour (a toy model of the gas and of the instrument)"
        } else if disk.film_look {
            "the film look, without its Doppler and gravitational shifts (a non-GR layer)"
        } else {
            "shifted by the Doppler effect and gravity"
        };
        reporter.line(format_args!(
            "accretion disk: {look}, emission painted by the GPU column only; the oracle checks equatorial crossings and paints them flat amber"
        ));
    }
    if inputs.lattice.is_some_and(|l| l.wave.is_some()) {
        reporter.line(
            "lattice: the dot-particle cube grid moved by the far-zone wave of an orbiting pair, magnified, painted by the GPU column only (light is not bent and the holes are stand-ins); the oracle traces flat space without it",
        );
    } else if inputs.lattice.is_some() {
        reporter.line(
            "lattice: the dot-particle cube grid and its flow, painted by the GPU column only (a visual model of the river picture, not a geodesic result); the oracle traces the same rays without it",
        );
    }
    let gpu = adapter::detect(args.oracle_only, env.no_adapter, env.software_gpu, open_gpu);
    reporter.line(gpu.message());

    for path in [&paths.png, &paths.probes] {
        let parent = files::parent_dir(path);
        fs::create_dir_all(parent).map_err(|err| CliError::io("creating", parent, err))?;
    }
    let _lock = files::lock_output(&paths.png)
        .map_err(|err| CliError::io("locking", &paths.png, err))?
        .ok_or_else(|| {
            CliError::Runtime(format!(
                "another warp-sim render is writing {}; wait for it to finish",
                shown(&paths.png)
            ))
        })?;
    let settings_hash = job::settings_hash(&inputs, &env.build);
    let store = CheckpointStore::open(
        &paths.checkpoint_dir,
        *revision.as_bytes(),
        settings_hash,
        checkpoint::output_id(&paths.png),
    )
    .map_err(|err| CliError::io("opening checkpoint directory", &paths.checkpoint_dir, err))?;

    // Names the file system treats as one (Unicode normalisation, case)
    // resolve to the same directory now that it exists.
    paths.ensure_distinct(&args.scene, "")?;

    let others = store.other_renders().unwrap_or_default().len();
    if others > 0 {
        reporter.line(format_args!(
            "checkpoint directory {} also holds the tiles of {others} other render(s) \
             (another scene revision, other settings, another build or another PNG); \
             they are not reused",
            shown(store.base())
        ));
    }

    // The GPU column renders first; its files are written (or an earlier
    // run's removed) only after the oracle outputs, so an aborted or failed
    // oracle run leaves every file beside the PNG as the earlier run left it.
    let gpu_files = match &gpu {
        AdapterStatus::Found(_) if let Some(reason) = gpu_column_limit(width, height) => {
            reporter.line(format_args!(
                "warning: GPU column skipped ({reason}); oracle only"
            ));
            None
        }
        AdapterStatus::Found(gpu) => {
            match gpu_column(
                gpu,
                &inputs,
                revision,
                &scene_name,
                &paths.beside(),
                reporter,
            )? {
                Ok(files) => Some(files),
                Err(reason) => {
                    reporter.line(format_args!(
                        "warning: GPU column failed ({reason}); oracle only"
                    ));
                    None
                }
            }
        }
        _ => None,
    };

    let plan = Plan {
        width,
        height,
        tile_size: args.tile_size,
    };
    let threads = args
        .threads
        .map_or_else(rayon::current_num_threads, |n| n as usize);
    if let Some(warning) = tile_size_warning(&plan, threads) {
        reporter.line(warning);
    }
    let options = Options {
        resume: !args.no_resume,
        abort_after: env.abort_after,
    };
    let on_event = |event: Event| report_event(reporter, event);
    let render = || pipeline::render(&source, &plan, &store, &options, &on_event);
    let rendered = match args.threads {
        Some(threads) => rayon::ThreadPoolBuilder::new()
            .num_threads(threads as usize)
            .build()
            .map_err(|err| CliError::runtime("starting worker threads", err))?
            .install(render),
        None => render(),
    }
    .map_err(|err| match err {
        PipelineError::Aborted(checkpointed) => CliError::Aborted { checkpointed },
        other => CliError::Runtime(other.to_string()),
    })?;

    let png = output::png_bytes(
        &rendered.rgba,
        plan.width,
        plan.height,
        &revision,
        &scene_name,
    )
    .map_err(|err| CliError::runtime("encoding PNG", err))?;
    files::write_durable(&paths.png, &png)
        .map_err(|err| CliError::io("writing", &paths.png, err))?;
    let header = DumpHeader {
        revision: &revision,
        scene_name: &scene_name,
        width: plan.width,
        height: plan.height,
        settings: &inputs.settings,
        adapter: None,
        beside: None,
    };
    let dump = output::probe_dump_bytes(&header, &rendered.probes)
        .map_err(|err| CliError::runtime("encoding the probe dump", err))?;
    // With the PNG and its lock file on disk their identities are known: a
    // probe dump path that the file system maps onto either (Unicode
    // normalisation) is caught here, before the dump replaces it. The
    // checkpoints stay for the rerun.
    paths.ensure_distinct(&args.scene, "; wrote the PNG only")?;
    files::write_durable(&paths.probes, &dump)
        .map_err(|err| CliError::io("writing", &paths.probes, err))?;
    match gpu_files {
        Some(files) => write_gpu_column(&paths, &files, reporter)?,
        None => remove_stale_gpu_column(&paths, reporter),
    }

    // The default directory belongs to this output, so older renders of the
    // same PNG in it are pruned; an explicit one may be shared.
    let default_dir = args.checkpoint_dir.is_none();
    if let Err(err) = store.remove(default_dir) {
        reporter.line(format_args!(
            "warning: could not delete checkpoint directory {}: {err}",
            shown(&paths.checkpoint_dir)
        ));
    } else if !default_dir && others > 0 {
        reporter.line(format_args!(
            "kept the tiles of {others} other render(s) in {}",
            shown(store.base())
        ));
    }
    reporter.line(format_args!(
        "wrote {} and {}",
        shown(&paths.png),
        shown(&paths.probes)
    ));
    Ok(())
}

/// Why an image is too large for the GPU column, if it is.
fn gpu_column_limit(width: u32, height: u32) -> Option<String> {
    let pixels = u64::from(width) * u64::from(height);
    (pixels > MAX_GPU_COLUMN_PIXELS).then(|| {
        format!(
            "{width}x{height} has more pixels than the GPU column's {} Mpx (8192x8192)",
            MAX_GPU_COLUMN_PIXELS >> 20
        )
    })
}

/// What sits at one of the GPU column's paths.
#[derive(Debug, PartialEq, Eq)]
enum Existing {
    Nothing,
    /// A GPU column this command wrote for this PNG: the PNG carries the
    /// `warp-sim:column` = `gpu` chunk, the probe dump an `adapter`, and
    /// both name this PNG's file as the one they belong beside.
    GpuColumn,
    /// Anything else, such as another render's output named
    /// `<stem>.gpu.png` (guarded by that render's own lock), or a file that
    /// cannot be read: never removed or replaced.
    Other,
}

/// A GPU probe dump is a few tens of KiB; anything far larger is not one,
/// and is not parsed.
const MAX_GPU_DUMP_BYTES: u64 = 16 << 20;

fn existing(path: &Path, beside: &str) -> Existing {
    // Only regular files are opened: a FIFO or a device at the path would
    // block the open or the read.
    let meta = match fs::metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Existing::Nothing,
        Err(_) => return Existing::Other,
    };
    let is_png = path.extension().is_some_and(|e| e == "png");
    if !meta.is_file() || (!is_png && meta.len() > MAX_GPU_DUMP_BYTES) {
        return Existing::Other;
    }
    let Ok(file) = fs::File::open(path) else {
        return Existing::Other;
    };
    // Only the PNG's header chunks are read, not its image data.
    let reader = std::io::BufReader::new(file);
    let is_gpu_column = if is_png {
        png::Decoder::new(reader).read_info().is_ok_and(|reader| {
            let info = reader.info();
            let text = |key: &str| -> Option<String> {
                info.uncompressed_latin1_text
                    .iter()
                    .find(|t| t.keyword == key)
                    .map(|t| t.text.clone())
                    .or_else(|| {
                        info.utf8_text
                            .iter()
                            .find(|t| t.keyword == key)
                            .and_then(|t| t.get_text().ok())
                    })
            };
            text(output::COLUMN_KEY).as_deref() == Some("gpu")
                && text(output::BESIDE_KEY).as_deref() == Some(beside)
        })
    } else {
        serde_json::from_reader::<_, serde_json::Value>(reader).is_ok_and(|dump| {
            dump.get("adapter").is_some()
                && dump.get("beside").and_then(|b| b.as_str()) == Some(beside)
        })
    };
    if is_gpu_column {
        Existing::GpuColumn
    } else {
        Existing::Other
    }
}

/// Removes the GPU column an earlier run wrote next to the PNG, so the files
/// beside a PNG always come from one run. Runs under the output lock, after
/// the oracle outputs are written; files that are not a GPU column stay.
pub(crate) fn remove_stale_gpu_column(paths: &Paths, reporter: &Reporter) {
    for path in [&paths.gpu_png, &paths.gpu_probes] {
        match existing(path, &paths.beside()) {
            Existing::Nothing => {}
            Existing::Other => reporter.line(format_args!(
                "kept {}: it is not this PNG's GPU column (another render's output?)",
                shown(path)
            )),
            Existing::GpuColumn => {
                remove_earlier_gpu_file(path, "this run has no GPU column", reporter)
            }
        }
    }
}

fn remove_earlier_gpu_file(path: &Path, why: &str, reporter: &Reporter) {
    match fs::remove_file(path) {
        Ok(()) => reporter.line(format_args!(
            "removed {} from an earlier run: {why}",
            shown(path)
        )),
        Err(err) => reporter.line(format_args!(
            "warning: could not remove {} from an earlier run ({err}); it does not belong to this render",
            shown(path)
        )),
    }
}

/// The GPU column's encoded still and probe dump, held until the oracle
/// outputs are on disk.
struct GpuColumnFiles {
    png: Vec<u8>,
    dump: Vec<u8>,
}

/// Writes the GPU column next to the oracle outputs, unless one of its paths
/// holds a file that is not this PNG's GPU column. A write that fails removes every
/// GPU file left at the paths (this run's half and the earlier run's), so no
/// file beside the new PNG comes from another run.
fn write_gpu_column(
    paths: &Paths,
    files: &GpuColumnFiles,
    reporter: &Reporter,
) -> Result<(), CliError> {
    let targets = [
        (&paths.gpu_png, &files.png),
        (&paths.gpu_probes, &files.dump),
    ];
    let beside = paths.beside();
    // What each path holds before anything is written.
    let found = targets.map(|(path, _)| existing(path, &beside));
    if let Some(taken) = (0..targets.len()).find(|&i| found[i] == Existing::Other) {
        reporter.line(format_args!(
            "warning: GPU column not written: {} is not this PNG's GPU column (another render's output?)",
            shown(targets[taken].0)
        ));
        for ((path, _), kind) in targets.iter().zip(found) {
            if kind == Existing::GpuColumn {
                remove_earlier_gpu_file(path, "this run's GPU column is not written", reporter);
            }
        }
        return Ok(());
    }
    for (path, bytes) in &targets {
        if let Err(err) = files::write_durable(path, bytes) {
            // Looked at again: this run has written some of them.
            for (left, _) in &targets {
                if existing(left, &beside) == Existing::GpuColumn {
                    remove_earlier_gpu_file(
                        left,
                        "this run's GPU column failed to write",
                        reporter,
                    );
                }
            }
            return Err(CliError::io("writing", path, err));
        }
    }
    reporter.line(format_args!(
        "wrote {} and {}",
        shown(&paths.gpu_png),
        shown(&paths.gpu_probes)
    ));
    Ok(())
}

/// Renders the GPU column (the f32 renderer, at the step tolerance the
/// pixel size calls for, `diff::tolerance`) and encodes its still and probe
/// dump. A GPU failure is the inner error (the caller warns and goes on
/// with the oracle); failing to encode the outputs is the outer one, like
/// any output error.
fn gpu_column<G: GpuColumn>(
    gpu: &G,
    inputs: &JobInputs,
    revision: RevisionId,
    scene_name: &str,
    beside: &str,
    reporter: &Reporter,
) -> Result<Result<GpuColumnFiles, String>, CliError> {
    let (width, height) = (inputs.camera.width, inputs.camera.height);
    let (job, tolerance) = match job::chosen_gpu_job(inputs, revision) {
        Ok(chosen) => chosen,
        Err(issues) => {
            let reasons: Vec<String> = issues.iter().map(ToString::to_string).collect();
            return Ok(Err(reasons.join("; ")));
        }
    };
    let probes = oracle::probe_pixels(width, height);
    let start = std::time::Instant::now();
    let frame =
        match adapter::catching_panics("rendering the GPU column", || gpu.render(&job, &probes)) {
            Ok(frame) => frame,
            Err(err) => return Ok(Err(err.to_string())),
        };
    let elapsed = start.elapsed();
    let settings = tolerance.settings();
    if frame.probes.len() != probes.len() || frame.rgba.len() != 4 * job.pixel_count() as usize {
        return Ok(Err("the GPU returned a frame of the wrong size".to_owned()));
    }
    let mut records = Vec::with_capacity(probes.len());
    for (&(px, py), ray) in probes.iter().zip(&frame.probes) {
        match job::gpu_record(ray, inputs) {
            Ok(record) => records.push((px, py, record)),
            Err(reason) => return Ok(Err(format!("probe ({px}, {py}): {reason}"))),
        }
    }
    // Probe rays that ended in a failure class (out of steps, step
    // underflow, null drift, ...) mark parts of the GPU still as unreliable.
    let mut failed: Vec<(TerminationClass, usize)> = Vec::new();
    for (_, _, record) in &records {
        if !diff::acceptance::settled(record.class) {
            match failed.iter_mut().find(|(class, _)| *class == record.class) {
                Some((_, n)) => *n += 1,
                None => failed.push((record.class, 1)),
            }
        }
    }
    if !failed.is_empty() {
        let classes: Vec<String> = failed
            .iter()
            .map(|(class, n)| {
                let name = serde_json::to_value(class).expect("a class name");
                format!("{} {n}", name.as_str().unwrap_or("?"))
            })
            .collect();
        reporter.line(format_args!(
            "warning: {} of {} GPU probe rays ended in a failure class ({}); the GPU still is unreliable there",
            failed.iter().map(|(_, n)| n).sum::<usize>(),
            records.len(),
            classes.join(", ")
        ));
    }
    let adapter = gpu.adapter();
    let adapter_line = adapter.to_string();
    let png = output::png_bytes_with(
        &frame.rgba,
        width,
        height,
        &revision,
        scene_name,
        &[
            (output::COLUMN_KEY, "gpu"),
            (output::ADAPTER_KEY, &adapter_line),
            (output::BESIDE_KEY, beside),
        ],
    )
    .map_err(|err| CliError::runtime("encoding the GPU PNG", err))?;
    let header = DumpHeader {
        revision: &revision,
        scene_name,
        width,
        height,
        settings: &settings,
        adapter: Some(&adapter),
        beside: Some(beside),
    };
    let dump = output::probe_dump_bytes(&header, &records)
        .map_err(|err| CliError::runtime("encoding the GPU probe dump", err))?;
    reporter.line(format_args!(
        "GPU column: {width}x{height} in {elapsed:.1?} (step tolerance {:.2e})",
        settings.rtol
    ));
    if tolerance.floor_limited() {
        reporter.line(format_args!(
            "note: at this pixel size the GPU column may miss the {} px line next to the photon ring \
             (the f32 floor predicts up to {:.2} px in the frame's smallest pixels); the oracle still is the reference",
            diff::acceptance::ACCEPTANCE_LINE_PX,
            tolerance.predicted_px
        ));
    }
    Ok(Ok(GpuColumnFiles { png, dump }))
}

/// Tiles are the only unit of parallelism: warns when the tile size leaves
/// worker threads idle and the default tile size would give more tiles.
fn tile_size_warning(plan: &Plan, threads: usize) -> Option<String> {
    let count = |size| oracle::tiles(plan.width, plan.height, size).len();
    let tiles = count(plan.tile_size);
    (tiles < threads && tiles < count(DEFAULT_TILE_SIZE)).then(|| {
        format!(
            "warning: --tile-size {} gives {tiles} tile(s) for {threads} worker threads; \
             each tile renders on one thread, so a smaller tile size renders faster",
            plan.tile_size
        )
    })
}

fn report_event(reporter: &Reporter, event: Event) {
    match event {
        Event::Resumed {
            resumed,
            total,
            ignored,
            first_reason,
        } => {
            reporter.line(format_args!("resumed {resumed} of {total} tiles"));
            if let Some(reason) = first_reason {
                reporter.line(format_args!(
                    "ignored {ignored} unusable checkpoint tile(s), first: {reason}"
                ));
            }
        }
        Event::TileDone { done, total } => reporter.progress(done, total),
        Event::CheckpointFailed(reason) => reporter.line(format_args!(
            "warning: cannot write tile checkpoints ({reason}); continuing without"
        )),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report;
    use crate::test_support::{FakeGpu, FakeSource, TempDir, fixture, gpu_colour, tile_files};

    /// Writes the 32×18 Schwarzschild fixture, edited, to `dir/tiny.json`.
    fn tiny_scene(dir: &Path, edit: impl FnOnce(&mut serde_json::Value)) -> PathBuf {
        let text = fs::read_to_string(fixture("schwarzschild-tiny.json")).unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
        edit(&mut value);
        let path = dir.join("tiny.json");
        fs::write(&path, value.to_string()).unwrap();
        path
    }

    fn args(dir: &Path, scene: PathBuf) -> RenderArgs {
        RenderArgs {
            scene,
            output: Some(dir.join("out/tiny.png")),
            probes: None,
            tile_size: 8,
            checkpoint_dir: None,
            threads: Some(2),
            no_resume: false,
            oracle_only: false,
            gpu_only: false,
            samples: None,
            compare_flat: false,
            json: false,
            overrides: SceneOverrides::default(),
        }
    }

    fn env() -> Env {
        Env {
            no_adapter: true,
            software_gpu: false,
            abort_after: None,
            build: [1; 32],
        }
    }

    fn fake(_: &JobInputs, revision: RevisionId) -> Result<FakeSource, Vec<scene::Issue>> {
        Ok(FakeSource::new(*revision.as_bytes()))
    }

    fn no_gpu() -> Result<FakeGpu, RenderError> {
        panic!("the GPU must not be opened in tests")
    }

    /// Runs the command with the fake source; returns its status lines.
    #[track_caller]
    fn run(a: &RenderArgs, env: &Env) -> String {
        let (reporter, buffer) = Reporter::buffer();
        execute(a, env, &reporter, fake, no_gpu).unwrap();
        report::text(&buffer)
    }

    /// Runs the command with the fake source; returns its error.
    #[track_caller]
    fn run_err(a: &RenderArgs, env: &Env) -> CliError {
        let (reporter, _) = Reporter::buffer();
        execute(a, env, &reporter, fake, no_gpu).unwrap_err()
    }

    #[test]
    fn default_paths() {
        let mut a = args(Path::new("x"), PathBuf::from("scenes/bh.json"));
        a.output = None;
        let paths = Paths::resolve(&a).unwrap();
        assert_eq!(paths.png, PathBuf::from("bh.png"));
        assert_eq!(paths.probes, PathBuf::from("bh.probes.json"));
        assert_eq!(paths.gpu_png, PathBuf::from("bh.gpu.png"));
        assert_eq!(paths.gpu_probes, PathBuf::from("bh.gpu.probes.json"));
        assert_eq!(paths.checkpoint_dir, PathBuf::from("bh.png.tiles"));

        a.output = Some(PathBuf::from("renders/still.png"));
        let paths = Paths::resolve(&a).unwrap();
        assert_eq!(paths.probes, PathBuf::from("renders/still.probes.json"));
        assert_eq!(paths.gpu_png, PathBuf::from("renders/still.gpu.png"));
        assert_eq!(
            paths.checkpoint_dir,
            PathBuf::from("renders/still.png.tiles")
        );

        a.probes = Some(PathBuf::from("renders/still.png"));
        assert!(matches!(Paths::resolve(&a), Err(CliError::Usage(_))));

        for output in ["renders/", ".", "..", "/", "out.png/.", "new/dir/.", "x/.."] {
            a.output = Some(PathBuf::from(output));
            a.probes = None;
            match Paths::resolve(&a) {
                Err(CliError::Usage(message)) => {
                    assert!(message.contains("must name a file"), "{output}: {message}")
                }
                other => panic!("{output}: {other:?}"),
            }
        }
    }

    /// The PNG's lock file is deleted after the render, so neither the scene
    /// nor the probe dump may be it.
    #[test]
    fn the_lock_file_is_neither_the_scene_nor_the_probe_dump() {
        let mut a = args(Path::new("x"), PathBuf::from("s.json"));
        a.output = Some(PathBuf::from("renders/out.png"));
        assert_eq!(
            Paths::resolve(&a).unwrap().lock,
            PathBuf::from("renders/.out.png.lock")
        );
        a.probes = Some(PathBuf::from("renders/./.out.png.lock"));
        match Paths::resolve(&a) {
            Err(CliError::Usage(message)) => assert!(
                message.contains("the probe dump and the PNG's lock file would both be"),
                "{message}"
            ),
            other => panic!("{other:?}"),
        }
        a.probes = None;
        a.scene = PathBuf::from("renders/.out.png.lock");
        match Paths::resolve(&a) {
            Err(CliError::Usage(message)) => assert!(
                message.contains("the scene and the PNG's lock file would both be"),
                "{message}"
            ),
            other => panic!("{other:?}"),
        }
    }

    /// An existing output that is not a regular file (a device, a FIFO) is
    /// refused: the final rename would replace it, or fail after the render.
    #[cfg(unix)]
    #[test]
    fn non_regular_existing_outputs_are_refused() {
        let mut a = args(Path::new("x"), PathBuf::from("s.json"));
        for (output, probes) in [(Some("/dev/null"), None), (None, Some("/dev/null"))] {
            a.output = output.map(PathBuf::from);
            a.probes = probes.map(PathBuf::from);
            match Paths::resolve(&a) {
                Err(CliError::Usage(message)) => {
                    assert!(message.contains("not a regular file"), "{message}")
                }
                other => panic!("{output:?} {probes:?}: {other:?}"),
            }
        }
    }

    #[test]
    fn large_tiles_that_idle_threads_are_warned_about() {
        let plan = |width, height, tile_size| Plan {
            width,
            height,
            tile_size,
        };
        let warning = tile_size_warning(&plan(960, 540, 2048), 18).expect("one tile, 18 threads");
        assert!(
            warning.contains("gives 1 tile(s) for 18 worker threads"),
            "{warning}"
        );
        assert!(tile_size_warning(&plan(1920, 1080, 512), 18).is_some());
        // Enough tiles, or no more at the default size: no warning.
        assert_eq!(tile_size_warning(&plan(960, 540, 32), 18), None);
        assert_eq!(tile_size_warning(&plan(960, 540, 2048), 1), None);
        assert_eq!(tile_size_warning(&plan(32, 18, 64), 18), None);
    }

    /// A second render of the same PNG refuses to start while the first holds
    /// the output lock, and touches neither the outputs nor the checkpoints.
    #[cfg(unix)]
    #[test]
    fn a_render_of_a_locked_output_refuses_to_start() {
        let dir = TempDir::new("cmd-locked");
        let a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        fs::create_dir_all(dir.path().join("out")).unwrap();
        let held = files::lock_output(a.output.as_ref().unwrap())
            .unwrap()
            .unwrap();
        let err = run_err(&a, &env());
        assert_eq!(err.exit_code(), 1, "{err}");
        assert!(err.to_string().contains("another warp-sim render"), "{err}");
        assert!(!dir.path().join("out/tiny.png.tiles").exists());
        drop(held);
        run(&a, &env());
        assert!(!dir.path().join("out/.tiny.png.lock").exists());
    }

    /// `execute` reports the warning with the thread count it renders with.
    #[test]
    fn execute_warns_when_tiles_leave_threads_idle() {
        let dir = TempDir::new("cmd-tile-warning");
        let scene = tiny_scene(dir.path(), |v| {
            v["camera"]["width"] = 64.into();
            v["camera"]["height"] = 36.into();
        });
        let mut a = args(dir.path(), scene);
        a.tile_size = 64;
        a.threads = Some(4);
        let log = run(&a, &env());
        assert!(
            log.contains("warning: --tile-size 64 gives 1 tile(s) for 4 worker threads"),
            "{log}"
        );
    }

    /// Renders of one scene into two PNGs keep their tiles apart in a shared
    /// checkpoint directory: finishing one leaves the other's tiles for its
    /// resume.
    #[test]
    fn renders_into_other_pngs_keep_their_tiles_in_a_shared_directory() {
        let dir = TempDir::new("cmd-shared-dir");
        let mut a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        a.checkpoint_dir = Some(dir.path().join("ck"));
        let mut b = a.clone();
        b.output = Some(dir.path().join("out/other.png"));
        let aborting = Env {
            abort_after: Some(5),
            ..env()
        };
        run_err(&a, &aborting);

        let log = run(&b, &env());
        assert!(log.contains("resumed 0 of 12 tiles"), "{log}");
        assert!(log.contains("kept the tiles of 1 other render(s)"), "{log}");

        let log = run(&a, &env());
        assert!(log.contains("resumed 5 of 12 tiles"), "{log}");
    }

    /// A failed output write at the end of a render keeps every checkpointed
    /// tile, so the rerun resumes instead of starting over.
    #[cfg(unix)]
    #[test]
    fn failed_output_write_keeps_checkpoints() {
        use std::os::unix::fs::PermissionsExt;

        // SAFETY: geteuid has no preconditions and cannot fail.
        if unsafe { libc::geteuid() } == 0 {
            return; // root writes into read-only directories
        }
        let dir = TempDir::new("cmd-write-fails");
        let mut a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        let locked = dir.path().join("locked");
        fs::create_dir(&locked).unwrap();
        a.probes = Some(locked.join("tiny.probes.json"));
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
        let err = run_err(&a, &env());
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(err.exit_code(), 1, "{err}");
        assert_eq!(tile_files(&dir.path().join("out/tiny.png.tiles")), 12);

        let log = run(&a, &env());
        assert!(log.contains("resumed 12 of 12 tiles"), "{log}");
    }

    #[test]
    fn renders_outputs_and_removes_checkpoints() {
        let dir = TempDir::new("cmd-render");
        let a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        let log = run(&a, &env());
        assert!(log.contains("no adapter, oracle only"), "{log}");
        assert!(log.contains("resumed 0 of 12 tiles"), "{log}");

        let png = fs::read(dir.path().join("out/tiny.png")).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        let dump: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.path().join("out/tiny.probes.json")).unwrap())
                .unwrap();
        assert_eq!(dump["scene"], "tiny.json");
        assert_eq!(dump["width"], 32);
        assert_eq!(dump["probes"].as_array().unwrap().len(), 257);
        let revision = scene::revision_id(&fs::read_to_string(&a.scene).unwrap()).unwrap();
        assert_eq!(dump["revision"], revision.to_string());
        assert!(!dir.path().join("out/tiny.png.tiles").exists());
    }

    #[test]
    fn resume_after_abort_writes_identical_bytes() {
        let dir = TempDir::new("cmd-resume");
        let scene = tiny_scene(dir.path(), |_| {});
        let a = args(dir.path(), scene);
        run(&a, &env());
        let png = fs::read(dir.path().join("out/tiny.png")).unwrap();
        let dump = fs::read(dir.path().join("out/tiny.probes.json")).unwrap();
        fs::remove_dir_all(dir.path().join("out")).unwrap();

        let aborting = Env {
            abort_after: Some(5),
            ..env()
        };
        let err = run_err(&a, &aborting);
        assert!(
            matches!(err, CliError::Aborted { checkpointed: 5 }),
            "{err}"
        );
        assert_eq!(err.exit_code(), 1);
        assert!(!dir.path().join("out/tiny.png").exists());
        let saved = tile_files(&dir.path().join("out/tiny.png.tiles"));
        assert_eq!(saved, 5);

        let log = run(&a, &env());
        assert!(
            log.contains(&format!("resumed {saved} of 12 tiles")),
            "{log}"
        );
        assert_eq!(fs::read(dir.path().join("out/tiny.png")).unwrap(), png);
        assert_eq!(
            fs::read(dir.path().join("out/tiny.probes.json")).unwrap(),
            dump
        );
    }

    /// A scene file name (which may come from an untrusted download) reaches
    /// the status lines escaped, never as raw control or bidi characters.
    #[test]
    fn scene_file_name_is_escaped_in_status_lines() {
        let dir = TempDir::new("cmd-escape");
        let scene = tiny_scene(dir.path(), |_| {});
        let named = dir.path().join("a\u{7}b\u{202e}.json");
        fs::rename(&scene, &named).unwrap();
        let a = args(dir.path(), named);
        let log = run(&a, &env());
        assert!(
            !log.contains('\u{7}') && !log.contains('\u{202e}'),
            "{log:?}"
        );
        assert!(log.contains("scene a\\u{7}b\\u{202e}.json"), "{log}");

        // A newline in the name cannot start a fake status line.
        let dir = TempDir::new("cmd-escape-newline");
        let scene = tiny_scene(dir.path(), |_| {});
        let named = dir.path().join("x\nwarp-sim: wrote fake.png.json");
        fs::rename(&scene, &named).unwrap();
        let a = args(dir.path(), named);
        let log = run(&a, &env());
        assert!(
            !log.lines()
                .any(|line| line.starts_with("warp-sim: wrote fake")),
            "{log}"
        );
        assert!(
            log.contains("scene x\\nwarp-sim: wrote fake.png.json"),
            "{log}"
        );
    }

    /// A disk scene says that only the GPU column paints the disk, and in
    /// which look; a scene without one says nothing about a disk.
    // Value: protects=the honesty note that the disk is the GPU column's alone and
    // which look it has; fails_when=a disk scene renders without the note or the film
    // look is not named as such; why_new=the disk is new; seam=render_cmd::run;
    // no_claim=the disk's pixels.
    #[test]
    fn an_accretion_disk_is_noted_as_the_gpu_columns() {
        let note = "accretion disk: the film look";
        let dir = TempDir::new("cmd-disk");
        let film = tiny_scene(dir.path(), |v| {
            v["entities"][0]["disk"] =
                serde_json::json!({"outer_radius": 12.0, "temperature": 4500.0, "film_look": true});
        });
        let log = run(&args(dir.path(), film), &env());
        assert!(log.contains(note), "{log}");
        assert!(log.contains("painted by the GPU column only"), "{log}");
        // Value: protects=the note naming the physical look (the default) as shifted; fails_when=the look branch is inverted or the physical disk is called the film look; why_new=only the film look's note was checked; seam=render_cmd::run; no_claim=the shifts' pixels
        let shifted = TempDir::new("cmd-disk-shifted");
        let physical = tiny_scene(shifted.path(), |v| {
            v["entities"][0]["disk"] =
                serde_json::json!({"outer_radius": 12.0, "temperature": 4500.0});
        });
        let log = run(&args(shifted.path(), physical), &env());
        assert!(
            log.contains("accretion disk: shifted by the Doppler effect and gravity"),
            "{log}"
        );
        assert!(!log.contains("film look"), "{log}");
        let grid = TempDir::new("cmd-no-disk");
        let log = run(&args(grid.path(), tiny_scene(grid.path(), |_| {})), &env());
        assert!(!log.contains("accretion disk"), "{log}");
    }

    /// A lattice scene says that only the GPU column paints the lattice; a
    /// scene without one says nothing about a lattice.
    // Value: protects=the honesty note that the oracle never checks the lattice's
    // pixels; fails_when=a lattice scene renders without the note, or a scene without
    // a lattice gets it; why_new=the lattice is new and render had no note for it
    // (the agent CLI's note comes from server::scene_honesty); seam=render_cmd::run;
    // no_claim=the lattice's pixels.
    #[test]
    fn a_lattice_is_noted_as_the_gpu_columns() {
        let note =
            "lattice: the dot-particle cube grid and its flow, painted by the GPU column only";
        let dir = TempDir::new("cmd-lattice");
        let lattice = tiny_scene(dir.path(), |v| {
            v["entities"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({"kind": "lattice", "spacing": 4.0, "extent": 12.0}));
        });
        let log = run(&args(dir.path(), lattice), &env());
        assert!(log.contains(note), "{log}");
        let grid = TempDir::new("cmd-no-lattice");
        let log = run(&args(grid.path(), tiny_scene(grid.path(), |_| {})), &env());
        assert!(!log.contains("lattice:"), "{log}");
    }

    /// A wormhole scene under star skies says that they are paintings; under
    /// the numbered grids, which both columns paint, it says nothing.
    #[test]
    fn a_wormholes_skies_are_noted_as_painted() {
        let wormhole = |pattern: &'static str| {
            move |v: &mut serde_json::Value| {
                v["entities"] = serde_json::json!([
                    {"kind": "wormhole", "shape": "ellis", "throat_radius": 1.0}
                ]);
                v["sky"]["pattern"] = pattern.into();
            }
        };
        let note = "wormhole: the skies on its two sides";
        let dir = TempDir::new("cmd-wormhole");
        let log = run(
            &args(dir.path(), tiny_scene(dir.path(), wormhole("stars"))),
            &env(),
        );
        assert!(log.contains(note), "{log}");
        assert!(!log.contains("destination:"), "{log}");
        // The black hole beyond it is in the GPU column's spacetime only.
        let hole = TempDir::new("cmd-wormhole-hole");
        let scene = tiny_scene(hole.path(), |v| {
            wormhole("stars")(v);
            v["entities"][0]["destination"] = "black_hole".into();
        });
        let log = run(&args(hole.path(), scene), &env());
        assert!(
            log.contains("destination: the black hole and its accretion disk"),
            "{log}"
        );
        let grid = TempDir::new("cmd-wormhole-grid");
        let log = run(
            &args(
                grid.path(),
                tiny_scene(grid.path(), wormhole("numbered_grid")),
            ),
            &env(),
        );
        assert!(!log.contains(note), "{log}");
    }

    /// A star-sky scene says that only the GPU column paints the stars; a
    /// numbered-grid scene says nothing about its sky.
    #[test]
    fn a_star_sky_is_noted_as_the_gpu_columns() {
        let dir = TempDir::new("cmd-stars");
        let note = "sky: stars, painted by the GPU column only";
        let stars = tiny_scene(dir.path(), |v| v["sky"]["pattern"] = "stars".into());
        assert!(run(&args(dir.path(), stars), &env()).contains(note));
        let grid = TempDir::new("cmd-grid");
        let log = run(&args(grid.path(), tiny_scene(grid.path(), |_| {})), &env());
        assert!(!log.contains("sky:"), "{log}");
    }

    /// A desert scene says that only the GPU column paints its ground, hull
    /// and sky, so an oracle-only still of plain sky is no surprise, and
    /// which spacetime the oracle traces there.
    #[test]
    fn a_desert_is_noted_as_the_gpu_columns() {
        let dir = TempDir::new("cmd-desert");
        let desert = tiny_scene(dir.path(), |v| {
            v["entities"] = serde_json::json!([{
                "kind": "environment",
                "site": "arizona",
                "sun": { "elevation_deg": 35.0, "azimuth_deg": 220.0 },
            }]);
            v["sky"]["pattern"] = "stars".into();
            // Beyond the procedural ground's reach.
            v["sky"]["r_sky"] = 2e5.into();
        });
        let log = run(&args(dir.path(), desert), &env());
        assert!(
            log.contains(
                "environment: the ground, the hull and the sky, painted by the GPU column only; the oracle traces flat space"
            ),
            "{log}"
        );
        assert!(!log.contains("sky: stars"), "{log}");
        // Beside a warp bubble the oracle traces the bubble's spacetime.
        let dir = TempDir::new("cmd-desert-bubble");
        let bubble = tiny_scene(dir.path(), |v| {
            v["entities"] = serde_json::json!([
                {
                    "kind": "environment",
                    "site": "arizona",
                    "sun": { "elevation_deg": 35.0, "azimuth_deg": 220.0 },
                },
                {
                    "kind": "warp_bubble", "centre": [0.0, 0.0, 20.0], "radius": 5.0, "wall": 1.0,
                    "speed": 0.5, "direction": [0.0, 0.0, -1.0], "clock_rate": 1.0
                },
            ]);
            v["sky"]["r_sky"] = 2e5.into();
        });
        let log = run(&args(dir.path(), bubble), &env());
        assert!(
            log.contains("the oracle traces the warp bubbles' spacetime to its validation sky"),
            "{log}"
        );
    }

    #[test]
    fn invalid_scene_reports_every_path() {
        let dir = TempDir::new("cmd-invalid");
        let scene = tiny_scene(dir.path(), |v| {
            v["entities"][0]["mass"] = (-1.0).into();
            v["camera"]["vertical_fov_deg"] = 0.0.into();
        });
        let err = run_err(&args(dir.path(), scene), &env());
        assert_eq!(err.exit_code(), 2);
        let message = err.to_string();
        assert!(
            message.contains("entities[0] (bh).mass: must be finite and > 0"),
            "{message}"
        );
        assert!(message.contains("camera.vertical_fov_deg"), "{message}");
    }

    #[test]
    fn job_errors_are_scene_errors() {
        let dir = TempDir::new("cmd-joberr");
        let scene = tiny_scene(dir.path(), |_| {});
        let (reporter, _) = Reporter::buffer();
        let reject = |_: &JobInputs, _: RevisionId| -> Result<FakeSource, _> {
            Err(vec![scene::Issue {
                path: "camera".into(),
                message: "rejected by the oracle: no".into(),
            }])
        };
        let err = execute(&args(dir.path(), scene), &env(), &reporter, reject, no_gpu).unwrap_err();
        assert_eq!(err.exit_code(), 2);
        assert!(err.to_string().contains("camera: rejected by the oracle"));
    }

    #[test]
    fn missing_scene_file_is_a_runtime_error() {
        let dir = TempDir::new("cmd-missing");
        let err = run_err(&args(dir.path(), dir.path().join("nope.json")), &env());
        assert_eq!(err.exit_code(), 1);
        assert!(err.to_string().contains("nope.json"));
    }

    /// Runs the command with the fake source and `gpu`; returns its status
    /// lines.
    #[track_caller]
    fn run_with_gpu(a: &RenderArgs, gpu: FakeGpu) -> String {
        let (reporter, buffer) = Reporter::buffer();
        let env = Env {
            no_adapter: false,
            ..env()
        };
        execute(a, &env, &reporter, fake, || Ok(gpu)).unwrap();
        report::text(&buffer)
    }

    // Value: protects=the GPU column's tolerance follows the pixel size (TODOS.md P1): a zoomed frame's small pixels get the smallest tolerance, the probe dump records it, and the CLI says when the f32 floor may reach the line; fails_when=gpu_column renders at GpuSettings::default() or drops the note; why_new=the tolerance policy is new; seam=FakeGpu; no_claim=that a real GPU meets the prediction (the atlas measures that)
    #[test]
    fn gpu_tolerance_follows_the_pixel_size() {
        let dir = TempDir::new("cmd-gpu-tolerance");
        let zoomed = tiny_scene(dir.path(), |v| {
            v["camera"]["vertical_fov_deg"] = 0.1.into();
        });
        let log = run_with_gpu(&args(dir.path(), zoomed), FakeGpu::default());
        assert!(
            log.contains("note: at this pixel size the GPU column may miss the 0.5 px line"),
            "{log}"
        );
        let dump: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.path().join("out/tiny.gpu.probes.json")).unwrap())
                .unwrap();
        assert_eq!(dump["settings"]["rtol"], render::MIN_TOLERANCE);
        assert_eq!(dump["settings"]["atol"], render::MIN_TOLERANCE);
    }

    /// With a GPU, the GPU column is rendered first and written next to the
    /// PNG: its pixels, its column and adapter chunks, and a probe dump in
    /// the oracle's format with the GPU settings and the adapter.
    #[test]
    fn gpu_column_is_written_next_to_the_png() {
        let dir = TempDir::new("cmd-gpu");
        let a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        let log = run_with_gpu(&a, FakeGpu::default());
        assert!(
            log.contains("adapter: Test GPU (Metal, IntegratedGpu)"),
            "{log}"
        );
        let gpu_line = log.find("GPU column: 32x18 in").expect("GPU line");
        assert!(
            gpu_line < log.find("resumed 0 of 12 tiles").unwrap(),
            "{log}"
        );

        let png = fs::read(dir.path().join("out/tiny.gpu.png")).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(&png))
            .read_info()
            .unwrap();
        let texts: Vec<(String, String)> = reader
            .info()
            .uncompressed_latin1_text
            .iter()
            .map(|t| (t.keyword.clone(), t.text.clone()))
            .collect();
        assert!(
            texts.contains(&(output::COLUMN_KEY.into(), "gpu".into())),
            "{texts:?}"
        );
        assert!(texts.contains(&(
            output::ADAPTER_KEY.into(),
            "Test GPU (Metal, IntegratedGpu)".into()
        )));
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(&pixels[4 * (32 + 5)..4 * (32 + 6)], gpu_colour(5, 1));

        let dump: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.path().join("out/tiny.gpu.probes.json")).unwrap())
                .unwrap();
        assert_eq!(dump["adapter"]["name"], "Test GPU");
        // A 32×18 frame's pixels are large: the loosest tolerance, no note.
        assert_eq!(dump["settings"]["rtol"], 1e-6);
        assert!(log.contains("(step tolerance 1.00e-6)"), "{log}");
        assert!(!log.contains("note: at this pixel size"), "{log}");
        let probes = dump["probes"].as_array().unwrap();
        assert_eq!(probes.len(), 257);
        assert_eq!(probes[0]["class"], "SKY");
        assert_eq!(
            probes[0]["exit_direction"],
            serde_json::json!([0.0, 1.0, 0.0])
        );
        assert_eq!(probes[0]["travel_time"], 1e4);
        // The oracle outputs are written as before, without an adapter.
        let oracle_dump: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.path().join("out/tiny.probes.json")).unwrap())
                .unwrap();
        assert!(oracle_dump.get("adapter").is_none());
        assert!(dir.path().join("out/tiny.png").exists());
    }

    /// A GPU that fails is a warning: the oracle still renders, the command
    /// succeeds, and no GPU output is written.
    #[test]
    fn a_failing_gpu_column_falls_back_to_the_oracle() {
        let dir = TempDir::new("cmd-gpu-fails");
        let a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        let gpu = FakeGpu {
            fail: Some(RenderError::Device("device lost".into())),
            ..FakeGpu::default()
        };
        let log = run_with_gpu(&a, gpu);
        assert!(
            log.contains("warning: GPU column failed (GPU device: device lost); oracle only"),
            "{log}"
        );
        assert!(dir.path().join("out/tiny.png").exists());
        assert!(!dir.path().join("out/tiny.gpu.png").exists());
    }

    // Value: protects=the files next to a PNG come from one run: a run without a GPU column (--oracle-only, a failed GPU, no adapter, an unopenable device) removes the GPU still and probe dump an earlier run wrote, and says so; fails_when=the removal is skipped on one of those paths or removes anything else; why_new=D1 A of the ship review (QA reproduced a stale tiny.gpu.png beside a re-rendered tiny.png); seam=none; no_claim=a removal the file system refuses (only warned about)
    #[test]
    fn a_run_without_a_gpu_column_removes_the_earlier_one() {
        let gpu_png = |dir: &Path| dir.join("out/tiny.gpu.png");
        let gpu_probes = |dir: &Path| dir.join("out/tiny.gpu.probes.json");
        let failing = || {
            Ok(FakeGpu {
                fail: Some(RenderError::Device("device lost".into())),
                ..FakeGpu::default()
            })
        };
        type Open = fn() -> Result<FakeGpu, RenderError>;
        let cases: [(&str, bool, bool, Open); 4] = [
            ("oracle only", true, false, || Ok(FakeGpu::default())),
            ("GPU failure", false, false, failing),
            ("no adapter", false, true, || Ok(FakeGpu::default())),
            ("unavailable", false, false, || {
                Err(RenderError::Device("no device".into()))
            }),
        ];
        for (case, oracle_only, no_adapter, open) in cases {
            let dir = TempDir::new("cmd-gpu-stale");
            let mut a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
            run_with_gpu(&a, FakeGpu::default());
            assert!(gpu_png(dir.path()).exists() && gpu_probes(dir.path()).exists());

            // The scene is edited and rendered again without a GPU column.
            a.scene = tiny_scene(dir.path(), |v| {
                v["camera"]["vertical_fov_deg"] = 50.0.into()
            });
            a.oracle_only = oracle_only;
            let (reporter, buffer) = Reporter::buffer();
            let env = Env {
                no_adapter,
                ..env()
            };
            execute(&a, &env, &reporter, fake, open).unwrap();
            let log = report::text(&buffer);
            assert!(!gpu_png(dir.path()).exists(), "{case}: {log}");
            assert!(!gpu_probes(dir.path()).exists(), "{case}: {log}");
            for name in ["tiny.gpu.png", "tiny.gpu.probes.json"] {
                let line = format!("{name} from an earlier run: this run has no GPU column");
                assert!(log.contains(&line), "{case}: {log}");
            }
            assert!(dir.path().join("out/tiny.png").exists(), "{case}");
            assert!(dir.path().join("out/tiny.probes.json").exists(), "{case}");
            assert!(dir.path().join("tiny.json").exists(), "{case}");
        }
    }

    /// The scene revision recorded in a probe dump.
    fn dump_revision(path: &Path) -> String {
        let dump: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        dump["revision"].as_str().expect("a revision").to_owned()
    }

    // Value: protects=an oracle run that is aborted (or fails) after the GPU column rendered leaves every file beside the PNG as the earlier run left it: the GPU column is written, and an earlier one removed, only after the oracle outputs; fails_when=the GPU files are written or removed before the oracle render finishes; why_new=cycle-2 review and QA (checkpoints 002/004) found this run's GPU column beside the earlier run's PNG after an abort; seam=none; no_claim=a process killed between the oracle and the GPU writes
    #[test]
    fn an_aborted_oracle_run_keeps_the_earlier_files_together() {
        for oracle_only in [false, true] {
            let dir = TempDir::new("cmd-gpu-abort");
            let mut a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
            run_with_gpu(&a, FakeGpu::default());
            let earlier = dump_revision(&dir.path().join("out/tiny.probes.json"));

            a.scene = tiny_scene(dir.path(), |v| {
                v["camera"]["vertical_fov_deg"] = 50.0.into()
            });
            a.oracle_only = oracle_only;
            let (reporter, _) = Reporter::buffer();
            let env = Env {
                no_adapter: false,
                abort_after: Some(1),
                ..env()
            };
            let err = execute(&a, &env, &reporter, fake, || Ok(FakeGpu::default())).unwrap_err();
            assert!(matches!(err, CliError::Aborted { .. }), "{err}");
            for name in ["tiny.probes.json", "tiny.gpu.probes.json"] {
                let path = dir.path().join("out").join(name);
                assert_eq!(
                    dump_revision(&path),
                    earlier,
                    "{name}, oracle only {oracle_only}"
                );
            }
            assert!(dir.path().join("out/tiny.gpu.png").exists());
        }
    }

    // Value: protects=another render's outputs that happen to be named <stem>.gpu.png and <stem>.gpu.probes.json (scene x.gpu.json, or -o x.gpu.png) are neither removed nor overwritten by this output's GPU column; fails_when=the stale removal or the GPU write picks files by name only; why_new=the cycle-2 red team and QA (checkpoints 006/008) showed an oracle-only run deleting another render's PNG and probe dump; seam=none; no_claim=a third render writing those files between the check and the write
    #[test]
    fn another_renders_gpu_named_outputs_are_left_alone() {
        let dir = TempDir::new("cmd-gpu-other");
        let scene = tiny_scene(dir.path(), |_| {});
        // An unrelated oracle render whose output is out/tiny.gpu.png.
        let mut other = args(dir.path(), scene.clone());
        other.output = Some(dir.path().join("out/tiny.gpu.png"));
        other.oracle_only = true;
        run_with_gpu(&other, FakeGpu::default());
        let png = fs::read(dir.path().join("out/tiny.gpu.png")).unwrap();
        let dump = fs::read(dir.path().join("out/tiny.gpu.probes.json")).unwrap();

        let mut a = args(dir.path(), scene);
        a.oracle_only = true;
        let log = run_with_gpu(&a, FakeGpu::default());
        assert!(
            log.contains(
                "tiny.gpu.png: it is not this PNG's GPU column (another render's output?)"
            ),
            "{log}"
        );
        a.oracle_only = false;
        let log = run_with_gpu(&a, FakeGpu::default());
        assert!(
            log.contains("warning: GPU column not written: ")
                && log.contains("tiny.gpu.png is not this PNG's GPU column"),
            "{log}"
        );
        assert_eq!(fs::read(dir.path().join("out/tiny.gpu.png")).unwrap(), png);
        assert_eq!(
            fs::read(dir.path().join("out/tiny.gpu.probes.json")).unwrap(),
            dump
        );
        assert!(dir.path().join("out/tiny.png").exists());
    }

    // Value: protects=the everyday edit-and-rerun case: a GPU rerun replaces the earlier GPU column, so the PNG and both GPU files share the new revision, with no warning or removal line; fails_when=write_gpu_column refuses or removes an earlier GPU column instead of replacing it (the mutation `existing(path) != Existing::Nothing` survived every other test); why_new=cycle-3 testing and state-machines reviews; seam=none; no_claim=a real GPU (FakeGpu stands in)
    #[test]
    fn a_gpu_rerun_replaces_the_earlier_gpu_column() {
        let dir = TempDir::new("cmd-gpu-rerun");
        let mut a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        run_with_gpu(&a, FakeGpu::default());
        let earlier = dump_revision(&dir.path().join("out/tiny.gpu.probes.json"));
        a.scene = tiny_scene(dir.path(), |v| {
            v["camera"]["vertical_fov_deg"] = 50.0.into()
        });
        let log = run_with_gpu(&a, FakeGpu::default());
        let now = dump_revision(&dir.path().join("out/tiny.probes.json"));
        assert_ne!(now, earlier);
        assert_eq!(
            dump_revision(&dir.path().join("out/tiny.gpu.probes.json")),
            now,
            "{log}"
        );
        let png = fs::read(dir.path().join("out/tiny.gpu.png")).unwrap();
        let reader = png::Decoder::new(std::io::Cursor::new(&png))
            .read_info()
            .unwrap();
        assert!(
            reader
                .info()
                .uncompressed_latin1_text
                .iter()
                .any(|t| t.keyword == output::REVISION_KEY && t.text == now),
            "{log}"
        );
        assert!(
            !log.contains("not written") && !log.contains("from an earlier run"),
            "{log}"
        );
    }

    // Value: protects=when one GPU path holds another render's file, the GPU column is not written and the earlier run's GPU file at the other path is removed, the foreign file kept; fails_when=the cleanup in write_gpu_column is dropped (a mutation survived every other test) or removes the foreign file; why_new=cycle-3 testing and state-machines reviews (the existing test has both paths foreign); seam=none; no_claim=a third render writing between the check and the write
    #[test]
    fn an_earlier_gpu_file_beside_a_foreign_one_is_removed() {
        let dir = TempDir::new("cmd-gpu-mixed");
        let scene = tiny_scene(dir.path(), |_| {});
        let a = args(dir.path(), scene.clone());
        run_with_gpu(&a, FakeGpu::default());
        // Another render's probe dump lands on out/tiny.gpu.probes.json.
        let mut other = args(dir.path(), scene);
        other.output = Some(dir.path().join("out/other.png"));
        other.probes = Some(dir.path().join("out/tiny.gpu.probes.json"));
        other.oracle_only = true;
        run_with_gpu(&other, FakeGpu::default());
        let foreign = fs::read(dir.path().join("out/tiny.gpu.probes.json")).unwrap();
        let log = run_with_gpu(&a, FakeGpu::default());
        assert!(
            log.contains("tiny.gpu.probes.json is not this PNG's GPU column"),
            "{log}"
        );
        assert!(log.contains("tiny.gpu.png from an earlier run"), "{log}");
        assert!(!dir.path().join("out/tiny.gpu.png").exists(), "{log}");
        assert_eq!(
            fs::read(dir.path().join("out/tiny.gpu.probes.json")).unwrap(),
            foreign
        );
    }

    // Value: protects=a GPU column that fails to write after the oracle outputs leaves no earlier run's GPU file beside the new PNG (it removes what it can and says so); fails_when=the failure path removes only this run's half (QA checkpoints 005/007 of cycle 3: the earlier dump stayed); why_new=cycle-3 state-machines review and QA; seam=none; no_claim=other platforms (macOS only: an immutable file cannot be renamed over)
    #[cfg(target_os = "macos")]
    #[test]
    fn a_failed_gpu_write_leaves_no_earlier_gpu_file_beside_the_new_png() {
        let dir = TempDir::new("cmd-gpu-write-fails");
        let mut a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        run_with_gpu(&a, FakeGpu::default());
        let locked = dir.path().join("out/tiny.gpu.png");
        let chflags = |flag: &str| {
            std::process::Command::new("chflags")
                .arg(flag)
                .arg(&locked)
                .status()
                .unwrap()
        };
        assert!(chflags("uchg").success());
        a.scene = tiny_scene(dir.path(), |v| {
            v["camera"]["vertical_fov_deg"] = 50.0.into()
        });
        let (reporter, buffer) = Reporter::buffer();
        let env = Env {
            no_adapter: false,
            ..env()
        };
        let result = execute(&a, &env, &reporter, fake, || Ok(FakeGpu::default()));
        chflags("nouchg");
        let err = result.unwrap_err();
        assert!(err.to_string().contains("tiny.gpu.png"), "{err}");
        let log = report::text(&buffer);
        let now = dump_revision(&dir.path().join("out/tiny.probes.json"));
        let gpu_dump = dir.path().join("out/tiny.gpu.probes.json");
        assert!(
            !gpu_dump.exists() || dump_revision(&gpu_dump) == now,
            "the earlier run's GPU probe dump sits beside this run's PNG: {log}"
        );
        // The immutable file itself could not be removed, and says so.
        assert!(log.contains("could not remove"), "{log}");
    }

    // Value: protects=the GPU column's 64 Mpx cap (D4 A of the ship review): 8192×8192 renders, one pixel more is skipped with the reason; fails_when=the cap moves or its comparison becomes inclusive; why_new=no test reached a size the GPU column refuses; seam=gpu_column_limit; no_claim=the memory a real adapter needs at the cap
    #[test]
    fn the_gpu_column_stops_at_64_megapixels() {
        assert_eq!(gpu_column_limit(8192, 8192), None);
        assert_eq!(gpu_column_limit(1, 1 << 26), None);
        assert_eq!(
            gpu_column_limit(8193, 8192).as_deref(),
            Some("8193x8192 has more pixels than the GPU column's 64 Mpx (8192x8192)")
        );
        assert_eq!(
            gpu_column_limit(16384, 16384).as_deref(),
            Some("16384x16384 has more pixels than the GPU column's 64 Mpx (8192x8192)")
        );
    }

    // Value: protects=a GPU still whose probe rays end in failure classes is written but flagged: the CLI warns with the count per class; fails_when=the failure-class count is dropped or counts settled classes; why_new=adversarial review at /ship (distant cameras end GPU shadow rays STEP_UNDERFLOW with no warning), D14 A; seam=none; no_claim=failures between the probes (only probe rays are counted)
    #[test]
    fn failed_gpu_probe_rays_are_reported() {
        let dir = TempDir::new("cmd-gpu-failed-probes");
        let a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        let gpu = FakeGpu {
            probe_status: Some(TerminationClass::StepUnderflow.code()),
            ..FakeGpu::default()
        };
        let log = run_with_gpu(&a, gpu);
        assert!(
            log.contains(
                "warning: 257 of 257 GPU probe rays ended in a failure class (STEP_UNDERFLOW 257); the GPU still is unreliable there"
            ),
            "{log}"
        );
        assert!(dir.path().join("out/tiny.gpu.png").exists());
        let log = run_with_gpu(&a, FakeGpu::default());
        assert!(!log.contains("failure class"), "{log}");
    }

    // Value: protects=two outputs whose names differ only by extension (`-o x` and `-o x.png`, both `x.gpu.*`) never take each other's GPU column: each GPU file names the PNG it belongs beside; fails_when=existing() accepts any GPU column, not only this PNG's; why_new=adversarial review at /ship (an oracle-only render of `-o d/out.png` deleted the GPU column of `-o d/out`), D15 A; seam=none; no_claim=concurrent renders (TODO)
    #[test]
    fn a_gpu_column_belongs_to_one_png() {
        let dir = TempDir::new("cmd-gpu-beside");
        let mut bare = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        bare.output = Some(dir.path().join("out/tiny"));
        bare.probes = Some(dir.path().join("out/bare.probes.json"));
        run_with_gpu(&bare, FakeGpu::default());
        let png = fs::read(dir.path().join("out/tiny.gpu.png")).unwrap();
        let mut a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        a.oracle_only = true;
        let log = run_with_gpu(&a, FakeGpu::default());
        assert!(
            log.contains("tiny.gpu.png: it is not this PNG's GPU column"),
            "{log}"
        );
        assert_eq!(fs::read(dir.path().join("out/tiny.gpu.png")).unwrap(), png);
        // Its own GPU column, written and then replaced, is recognised.
        bare.oracle_only = true;
        let log = run_with_gpu(&bare, FakeGpu::default());
        assert!(
            log.contains("tiny.gpu.png from an earlier run: this run has no GPU column"),
            "{log}"
        );
    }

    // Value: protects=a panic while rendering the GPU column (wgpu, a driver, an internal invariant) is a warning and the oracle still renders, as main.rs promises; fails_when=the render call is not wrapped in catching_panics; why_new=adversarial review at /ship, D15 A; seam=adapter::catching_panics; no_claim=a panic inside the oracle
    #[test]
    fn a_panicking_gpu_render_falls_back_to_the_oracle() {
        let dir = TempDir::new("cmd-gpu-panics");
        let a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        let gpu = FakeGpu {
            panic: true,
            ..FakeGpu::default()
        };
        let log = run_with_gpu(&a, gpu);
        assert!(
            log.contains(
                "warning: GPU column failed (GPU device: wgpu panicked rendering the GPU column); oracle only"
            ),
            "{log}"
        );
        assert!(dir.path().join("out/tiny.png").exists());
        assert!(!dir.path().join("out/tiny.gpu.png").exists());
    }

    // Value: protects=a GPU frame the CLI cannot use (one pixel short, or a probe with an unknown class code) is a warning, the oracle still renders and no GPU output is written; fails_when=the size check or the gpu_record error stops being handled; why_new=FakeGpu could only fail as a whole; seam=none; no_claim=what makes a real GPU return such a frame
    #[test]
    fn an_unusable_gpu_frame_falls_back_to_the_oracle() {
        let cases = [
            (
                FakeGpu {
                    short_frame: true,
                    ..FakeGpu::default()
                },
                "the GPU returned a frame of the wrong size",
            ),
            (
                FakeGpu {
                    probe_status: Some(0x77),
                    ..FakeGpu::default()
                },
                "unknown termination class code 119",
            ),
        ];
        for (gpu, reason) in cases {
            let dir = TempDir::new("cmd-gpu-unusable");
            let a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
            let log = run_with_gpu(&a, gpu);
            assert!(log.contains("warning: GPU column failed ("), "{log}");
            assert!(
                log.contains(reason) && log.contains("; oracle only"),
                "{log}"
            );
            assert!(dir.path().join("out/tiny.png").exists());
            assert!(!dir.path().join("out/tiny.gpu.png").exists());
            assert!(!dir.path().join("out/tiny.gpu.probes.json").exists());
        }
    }

    /// An unopenable device is reported and the render goes on.
    #[test]
    fn an_unavailable_gpu_is_reported() {
        let dir = TempDir::new("cmd-gpu-unavailable");
        let a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        let (reporter, buffer) = Reporter::buffer();
        let env = Env {
            no_adapter: false,
            ..env()
        };
        execute(&a, &env, &reporter, fake, || {
            Err::<FakeGpu, _>(RenderError::Device("no device".into()))
        })
        .unwrap();
        let log = report::text(&buffer);
        assert!(
            log.contains("GPU unavailable (GPU device: no device), oracle only"),
            "{log}"
        );
        assert!(!dir.path().join("out/tiny.gpu.png").exists());
    }

    /// The GPU outputs take part in the collision checks.
    #[test]
    fn gpu_outputs_cannot_collide_with_other_paths() {
        let mut a = args(Path::new("x"), PathBuf::from("s.json"));
        a.output = Some(PathBuf::from("renders/out.png"));
        a.probes = Some(PathBuf::from("renders/out.gpu.png"));
        match Paths::resolve(&a) {
            Err(CliError::Usage(message)) => assert!(
                message.contains("the probe dump and the GPU PNG would both be"),
                "{message}"
            ),
            other => panic!("{other:?}"),
        }
        a.probes = None;
        a.scene = PathBuf::from("renders/out.gpu.probes.json");
        match Paths::resolve(&a) {
            Err(CliError::Usage(message)) => assert!(
                message.contains("the scene and the GPU probe dump would both be"),
                "{message}"
            ),
            other => panic!("{other:?}"),
        }
    }

    /// An existing directory where a GPU output goes is refused up front.
    #[test]
    fn a_directory_in_place_of_a_gpu_output_is_refused() {
        let dir = TempDir::new("cmd-gpu-dir");
        let mut a = args(dir.path(), PathBuf::from("s.json"));
        a.output = Some(dir.path().join("out.png"));
        fs::create_dir_all(dir.path().join("out.gpu.png")).unwrap();
        match Paths::resolve(&a) {
            Err(CliError::Usage(message)) => assert!(
                message.contains("the GPU PNG") && message.contains("must name a file"),
                "{message}"
            ),
            other => panic!("{other:?}"),
        }
    }
}
