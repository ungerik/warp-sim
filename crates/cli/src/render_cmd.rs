//! `warp-sim render`: scene file in, PNG still and probe-ray dump out.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Args;
use render::AdapterSummary;
use scene::RevisionId;

use crate::adapter;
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
    /// Do not look for a GPU adapter.
    #[arg(long)]
    pub oracle_only: bool,
}

const DEFAULT_TILE_SIZE: u32 = 32;
/// Every tile is its own checkpoint file: below 8 pixels the file system,
/// not the oracle, sets the pace (about 6× slower at 2, and millions of files
/// for a full-HD still at 1).
const MIN_TILE_SIZE: u32 = 8;

/// What the environment contributes: test hooks and the build identity.
#[derive(Clone, Debug)]
pub struct Env {
    /// `WARP_SIM_NO_ADAPTER=1`: behave as if there were no GPU adapter.
    pub no_adapter: bool,
    /// `WARP_SIM_TEST_ABORT_AFTER_TILES=N`: exit 1 after N checkpointed
    /// tiles (simulates a kill).
    pub abort_after: Option<usize>,
    /// See `job::build_identity`.
    pub build: [u8; 32],
}

impl Env {
    pub fn from_process() -> Result<Self, CliError> {
        let no_adapter = std::env::var_os("WARP_SIM_NO_ADAPTER").is_some_and(|v| v == "1");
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
    pub checkpoint_dir: PathBuf,
    /// The PNG's output lock file (`files::lock_path`), deleted after the
    /// render.
    pub lock: PathBuf,
}

impl Paths {
    pub fn resolve(args: &RenderArgs) -> Result<Self, CliError> {
        let png = args.output.clone().unwrap_or_else(|| {
            let stem = args.scene.file_stem().unwrap_or("render".as_ref());
            let mut name = stem.to_owned();
            name.push(".png");
            PathBuf::from(name)
        });
        let probes = args.probes.clone().unwrap_or_else(|| {
            let mut name = png.file_stem().unwrap_or("render".as_ref()).to_owned();
            name.push(".probes.json");
            png.with_file_name(name)
        });
        let checkpoint_dir = args.checkpoint_dir.clone().unwrap_or_else(|| {
            let mut dir = OsString::from(png.as_os_str());
            dir.push(".tiles");
            PathBuf::from(dir)
        });
        // Both outputs are written only after the render (by renaming a
        // temporary file over them), so a path that can never hold a regular
        // file is refused before any work.
        for (option, path) in [("-o", &png), ("--probes", &probes)] {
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
        // No two of the scene, the PNG, the probe dump, the checkpoint
        // directory and the lock file may name the same file, however the
        // paths are spelled.
        let named = [
            ("the scene", &args.scene),
            ("the PNG", &png),
            ("the probe dump", &probes),
            ("the checkpoint directory", &checkpoint_dir),
            ("the PNG's lock file", &lock),
        ];
        for (i, (a_name, a)) in named.iter().enumerate() {
            for (b_name, b) in &named[i + 1..] {
                if same_path(a, b) {
                    return Err(CliError::Usage(format!(
                        "{a_name} and {b_name} would both be {}",
                        shown(b)
                    )));
                }
            }
        }
        Ok(Self {
            png,
            probes,
            checkpoint_dir,
            lock,
        })
    }
}

/// Whether two paths name the same file, however they are spelled. Neither
/// path needs to exist yet (outputs are created after the check): each is
/// resolved component by component, and the part below its deepest existing
/// directory is compared lexically and case-folded, because the default file
/// systems of macOS and Windows ignore case. Two new names differing only in
/// case therefore count as the same file even where the file system would
/// keep them apart.
fn same_path(a: &Path, b: &Path) -> bool {
    match (FileKey::of(a), FileKey::of(b)) {
        (Some(a), Some(b)) => a == b,
        _ => std::path::absolute(a).ok() == std::path::absolute(b).ok(),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum FileKey {
    /// An existing file or directory.
    Existing(Node),
    /// A path still to be created: its deepest existing directory and the
    /// remaining components, case-folded.
    New(Node, Vec<String>),
}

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
        let node = node(&existing)?;
        Some(if rest.is_empty() {
            Self::Existing(node)
        } else {
            Self::New(node, rest)
        })
    }
}

/// Runs the command with the oracle and the real adapter probe.
pub fn run(args: &RenderArgs, env: &Env, reporter: &Reporter) -> Result<(), CliError> {
    execute(
        args,
        env,
        reporter,
        job::build,
        adapter::probe_without_panicking,
    )
}

/// The command with the tile source and the adapter probe injected.
pub fn execute<S: TileSource>(
    args: &RenderArgs,
    env: &Env,
    reporter: &Reporter,
    build: impl FnOnce(&JobInputs, RevisionId) -> Result<S, Vec<scene::Issue>>,
    probe: impl FnOnce() -> Option<AdapterSummary>,
) -> Result<(), CliError> {
    let paths = Paths::resolve(args)?;
    let job::Loaded {
        scene,
        revision,
        inputs,
        source,
    } = job::load(&args.scene, build)?;
    let scene_name = file_name(&args.scene);

    reporter.line(format_args!(
        "scene {}, revision {revision}, {}x{} pixels",
        scene::Escaped(&scene_name),
        scene.camera.width,
        scene.camera.height
    ));
    reporter.line(adapter::detect(args.oracle_only, env.no_adapter, probe).message());

    for path in [&paths.png, &paths.probes] {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|err| {
                CliError::runtime(format_args!("creating {}", shown(parent)), err)
            })?;
        }
    }
    let _lock = files::lock_output(&paths.png)
        .map_err(|err| CliError::runtime(format_args!("locking {}", shown(&paths.png)), err))?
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
    .map_err(|err| {
        CliError::runtime(
            format_args!(
                "opening checkpoint directory {}",
                shown(&paths.checkpoint_dir)
            ),
            err,
        )
    })?;

    // Names the file system treats as one (Unicode normalisation, case)
    // resolve to the same directory now that it exists.
    for (name, path) in [("the PNG", &paths.png), ("the probe dump", &paths.probes)] {
        if same_path(path, &paths.checkpoint_dir) {
            return Err(CliError::Usage(format!(
                "{name} and the checkpoint directory would both be {}",
                shown(path)
            )));
        }
    }

    let others = store.other_renders().unwrap_or_default().len();
    if others > 0 {
        reporter.line(format_args!(
            "checkpoint directory {} also holds the tiles of {others} other render(s) \
             (another scene revision, other settings, another build or another PNG); \
             they are not reused",
            shown(store.base())
        ));
    }

    let plan = Plan {
        width: scene.camera.width,
        height: scene.camera.height,
        tile_size: args.tile_size,
        revision: *revision.as_bytes(),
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
        .map_err(|err| CliError::runtime(format_args!("writing {}", shown(&paths.png)), err))?;
    let header = DumpHeader {
        revision: &revision,
        scene_name: &scene_name,
        width: plan.width,
        height: plan.height,
        settings: &inputs.settings,
    };
    let dump = output::probe_dump_bytes(&header, &rendered.probes)
        .map_err(|err| CliError::runtime("encoding the probe dump", err))?;
    // With the PNG and its lock file on disk their identities are known: a
    // probe dump path that the file system maps onto either (Unicode
    // normalisation) is caught here, before the dump replaces it. The
    // checkpoints stay for the rerun.
    for (name, path) in [
        ("the PNG", &paths.png),
        ("the PNG's lock file", &paths.lock),
    ] {
        if same_path(path, &paths.probes) {
            return Err(CliError::Usage(format!(
                "{name} and the probe dump would both be {}; wrote the PNG only",
                shown(path)
            )));
        }
    }
    files::write_durable(&paths.probes, &dump)
        .map_err(|err| CliError::runtime(format_args!("writing {}", shown(&paths.probes)), err))?;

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
    use crate::test_support::{FakeSource, TempDir, tile_files};

    fn tiny_scene(dir: &Path, edit: impl FnOnce(&mut serde_json::Value)) -> PathBuf {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/scenes/schwarzschild-default.json");
        let mut value: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(fixture).unwrap()).unwrap();
        value["camera"]["width"] = 32.into();
        value["camera"]["height"] = 18.into();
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
        }
    }

    fn env() -> Env {
        Env {
            no_adapter: true,
            abort_after: None,
            build: [1; 32],
        }
    }

    fn fake(_: &JobInputs, revision: RevisionId) -> Result<FakeSource, Vec<scene::Issue>> {
        Ok(FakeSource::new(*revision.as_bytes()))
    }

    fn no_probe() -> Option<AdapterSummary> {
        panic!("the adapter must not be probed in tests")
    }

    #[test]
    fn default_paths() {
        let mut a = args(Path::new("x"), PathBuf::from("scenes/bh.json"));
        a.output = None;
        let paths = Paths::resolve(&a).unwrap();
        assert_eq!(paths.png, PathBuf::from("bh.png"));
        assert_eq!(paths.probes, PathBuf::from("bh.probes.json"));
        assert_eq!(paths.checkpoint_dir, PathBuf::from("bh.png.tiles"));

        a.output = Some(PathBuf::from("renders/still.png"));
        let paths = Paths::resolve(&a).unwrap();
        assert_eq!(paths.probes, PathBuf::from("renders/still.probes.json"));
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
            revision: [0; 32],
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
        let (reporter, _) = Reporter::buffer();
        let err = execute(&a, &env(), &reporter, fake, no_probe).unwrap_err();
        assert_eq!(err.exit_code(), 1, "{err}");
        assert!(err.to_string().contains("another warp-sim render"), "{err}");
        assert!(!dir.path().join("out/tiny.png.tiles").exists());
        drop(held);
        execute(&a, &env(), &reporter, fake, no_probe).unwrap();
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
        let (reporter, buffer) = Reporter::buffer();
        execute(&a, &env(), &reporter, fake, no_probe).unwrap();
        let log = report::text(&buffer);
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
        let (reporter, _) = Reporter::buffer();
        execute(&a, &aborting, &reporter, fake, no_probe).unwrap_err();

        let (reporter, buffer) = Reporter::buffer();
        execute(&b, &env(), &reporter, fake, no_probe).unwrap();
        let log = report::text(&buffer);
        assert!(log.contains("resumed 0 of 12 tiles"), "{log}");
        assert!(log.contains("kept the tiles of 1 other render(s)"), "{log}");

        let (reporter, buffer) = Reporter::buffer();
        execute(&a, &env(), &reporter, fake, no_probe).unwrap();
        let log = report::text(&buffer);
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
        let (reporter, _) = Reporter::buffer();
        let err = execute(&a, &env(), &reporter, fake, no_probe).unwrap_err();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(err.exit_code(), 1, "{err}");
        assert_eq!(tile_files(&dir.path().join("out/tiny.png.tiles")), 12);

        let (reporter, buffer) = Reporter::buffer();
        execute(&a, &env(), &reporter, fake, no_probe).unwrap();
        let log = report::text(&buffer);
        assert!(log.contains("resumed 12 of 12 tiles"), "{log}");
    }

    #[test]
    fn renders_outputs_and_removes_checkpoints() {
        let dir = TempDir::new("cmd-render");
        let a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        let (reporter, buffer) = Reporter::buffer();
        execute(&a, &env(), &reporter, fake, no_probe).unwrap();
        let log = report::text(&buffer);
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
        let (reporter, _) = Reporter::buffer();
        execute(&a, &env(), &reporter, fake, no_probe).unwrap();
        let png = fs::read(dir.path().join("out/tiny.png")).unwrap();
        let dump = fs::read(dir.path().join("out/tiny.probes.json")).unwrap();
        fs::remove_dir_all(dir.path().join("out")).unwrap();

        let aborting = Env {
            abort_after: Some(5),
            ..env()
        };
        let err = execute(&a, &aborting, &reporter, fake, no_probe).unwrap_err();
        assert!(
            matches!(err, CliError::Aborted { checkpointed: 5 }),
            "{err}"
        );
        assert_eq!(err.exit_code(), 1);
        assert!(!dir.path().join("out/tiny.png").exists());
        let saved = tile_files(&dir.path().join("out/tiny.png.tiles"));
        assert_eq!(saved, 5);

        let (reporter, buffer) = Reporter::buffer();
        execute(&a, &env(), &reporter, fake, no_probe).unwrap();
        let log = report::text(&buffer);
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
        let (reporter, buffer) = Reporter::buffer();
        execute(&a, &env(), &reporter, fake, no_probe).unwrap();
        let log = report::text(&buffer);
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
        let (reporter, buffer) = Reporter::buffer();
        execute(&a, &env(), &reporter, fake, no_probe).unwrap();
        let log = report::text(&buffer);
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

    #[test]
    fn invalid_scene_reports_every_path() {
        let dir = TempDir::new("cmd-invalid");
        let scene = tiny_scene(dir.path(), |v| {
            v["entities"][0]["mass"] = (-1.0).into();
            v["camera"]["vertical_fov_deg"] = 0.0.into();
        });
        let (reporter, _) = Reporter::buffer();
        let err = execute(&args(dir.path(), scene), &env(), &reporter, fake, no_probe).unwrap_err();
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
        let err = execute(
            &args(dir.path(), scene),
            &env(),
            &reporter,
            reject,
            no_probe,
        )
        .unwrap_err();
        assert_eq!(err.exit_code(), 2);
        assert!(err.to_string().contains("camera: rejected by the oracle"));
    }

    #[test]
    fn missing_scene_file_is_a_runtime_error() {
        let dir = TempDir::new("cmd-missing");
        let (reporter, _) = Reporter::buffer();
        let err = execute(
            &args(dir.path(), dir.path().join("nope.json")),
            &env(),
            &reporter,
            fake,
            no_probe,
        )
        .unwrap_err();
        assert_eq!(err.exit_code(), 1);
        assert!(err.to_string().contains("nope.json"));
    }

    #[test]
    fn adapter_found_is_reported() {
        let dir = TempDir::new("cmd-adapter");
        let a = args(dir.path(), tiny_scene(dir.path(), |_| {}));
        let (reporter, buffer) = Reporter::buffer();
        let found = || {
            Some(AdapterSummary {
                name: "Test GPU".into(),
                backend: "Metal".into(),
                device_type: "IntegratedGpu".into(),
            })
        };
        let env = Env {
            no_adapter: false,
            ..env()
        };
        execute(&a, &env, &reporter, fake, found).unwrap();
        let log = report::text(&buffer);
        assert!(log.contains("adapter: Test GPU"), "{log}");
        assert!(log.contains("task T4"), "{log}");
    }
}
